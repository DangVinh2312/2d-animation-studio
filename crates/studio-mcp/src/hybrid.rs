//! Nghiệp vụ headless của chế độ hybrid (M1): `inspect`, `validate`, `solve`, `preview`,
//! `export-landmarks` và `fixture`.
//!
//! Mọi hàm ở đây là hàm thuần nhận thư mục dự án `.studio` và một yêu cầu đã phân tích, trả một tài
//! liệu JSON và mã thoát. Không đi qua `Studio::open` (hàm đó ghi lại `project.json`): `project.json`
//! v5 chỉ được ĐỌC (bởi `HybridStore::read_v5_snapshot`), manifest hybrid chỉ được đọc; mọi đầu ra
//! nằm trong thư mục công việc `<dự án>/cache/hybrid/` ([`WORK_DIR`]). `--out` chỉ nhận đường dẫn
//! TƯƠNG ĐỐI với dự án nằm dưới `cache/hybrid/` (hoặc đường dẫn tuyệt đối trỏ vào đúng chỗ đó),
//! không có `..`; ID take/cảnh/shot đi vào đường dẫn phải là một thành phần an toàn
//! (`ids::path_segment_problem`). Riêng `fixture` ghi một dự án mẫu mới và từ chối ghi đè khi không
//! có `--force`. M4 sẽ bọc các hàm này cho MCP/Tauri.
//!
//! Mã thoát: [`EXIT_OK`] khi không có lỗi chặn, [`EXIT_BLOCKED`] khi có lỗi chặn hoặc `INFEASIBLE`,
//! [`EXIT_USAGE`] khi dùng sai (cú pháp, take/shot/khoảng không tồn tại). Tài liệu JSON luôn có
//! `command`, `ok` (= mã thoát 0), `exitCode`; khi lỗi có `error {code, message, ids, evidence}`.
//! Đầu ra tất định: cùng dự án, cùng lệnh cho cùng JSON và cùng PNG theo byte.
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use studio_hybrid::clock::{Fps, TickRange};
use studio_hybrid::fixture::scenes::{
    t01_with, t03_with, HandoffOptions, Proportions, WalkOptions,
};
use studio_hybrid::canon;
use studio_hybrid::ids::{path_segment_problem, DocRef, Pin};
use studio_hybrid::issue::{codes, Issue, Severity, ValidationReport};
use studio_hybrid::library::{Bundle, Library};
use studio_hybrid::model::{
    ActionAxis, Approval, AxisSide, Character, HybridManifest, HybridScene, HybridShot, ImageSize,
    StagePoint, Take, V5Link, ViewFrame, ViewSpace,
};
use studio_hybrid::projection::{
    self, project_frame, project_shots, record_projection, ProjectOptions, ShotFrame,
};
use studio_hybrid::solve::{
    chain_name, record_solution, solve_take_with, CheckConfig, Metric, SolutionChecks,
    SolveOptions, TakeSolution, WorldFrame, SOLVER_VERSION,
};
use studio_hybrid::store::{write_atomic, HybridStore, CACHE_DIR, MANIFEST_PATH, V5_PROJECT_PATH};
use studio_renderer::hybrid as diagram;

/// Không có lỗi chặn.
pub const EXIT_OK: i32 = 0;
/// Dùng sai: cú pháp, tùy chọn lạ, take/shot/khoảng không tồn tại.
pub const EXIT_USAGE: i32 = 1;
/// Có lỗi chặn hoặc `INFEASIBLE` (kể cả manifest không đọc được).
pub const EXIT_BLOCKED: i32 = 2;

/// Mã lỗi riêng của CLI (ngoài `issue::codes`).
pub mod cli_codes {
    /// Cú pháp lệnh sai hoặc thiếu tùy chọn bắt buộc.
    pub const USAGE: &str = "USAGE";
    /// `fixture` không ghi đè dự án đã có khi thiếu `--force`.
    pub const TARGET_EXISTS: &str = "TARGET_EXISTS";
}

/// Tên lược đồ của tệp lời giải mà `solve` ghi: `{schema, inputs, inputsDigest, ...TakeSolution}`
/// (trường của `TakeSolution` ở mức gốc, camelCase); đọc lại bằng [`read_solution`].
pub const SOLUTION_SCHEMA: &str = "studio-hybrid/solution@2";

/// Thư mục công việc (tương đối với dự án): mọi tệp mà `solve`/`preview`/`export-landmarks` ghi.
pub const WORK_DIR: &str = CACHE_DIR;

/// Kết quả một lệnh: tài liệu JSON và mã thoát.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub exit: i32,
    pub json: Value,
}

/// Lỗi của một lệnh: mã thoát và lỗi có mã.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub exit: i32,
    pub issue: Issue,
}

impl Failure {
    fn usage(code: &str, message: impl Into<String>) -> Failure {
        Failure {
            exit: EXIT_USAGE,
            issue: Issue::block(code, message),
        }
    }

    fn blocked(issue: Issue) -> Failure {
        Failure {
            exit: EXIT_BLOCKED,
            issue,
        }
    }

    fn with(mut self, f: impl FnOnce(Issue) -> Issue) -> Failure {
        self.issue = f(self.issue);
        self
    }
}

type Res<T> = Result<T, Failure>;

// =============================================================================================
// Yêu cầu

/// Chọn khung theo số khung của take.
#[derive(Debug, Clone, PartialEq)]
pub enum FrameSelection {
    /// Mọi khung của phạm vi mặc định (take, cảnh hoặc shot).
    All,
    /// `[first, end)`.
    Range(i64, i64),
    /// Danh sách khung (giữ thứ tự tăng dần, bỏ trùng).
    List(Vec<i64>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SolveRequest {
    pub take: DocRef,
    pub frames: FrameSelection,
    pub out: Option<PathBuf>,
    pub enforce_supports: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewRequest {
    pub take: DocRef,
    pub scene: Option<String>,
    pub shot: Option<String>,
    pub frames: FrameSelection,
    pub size: (u32, u32),
    pub png_frames: bool,
    pub sheet: bool,
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LandmarksRequest {
    pub take: DocRef,
    pub scene: Option<String>,
    pub shot: Option<String>,
    /// `None`: các khung mặc định `0/36/47/48/74/95` nằm trong cảnh.
    pub frames: Option<Vec<i64>>,
    /// `None`: kích thước tham chiếu của từng camera.
    pub size: Option<(u32, u32)>,
    pub out: Option<PathBuf>,
}

/// Cảnh thử của `fixture`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixtureCase {
    /// T01: đi tới, dừng, đi lùi có chủ đích.
    T01,
    /// T03: hai người trao hộp, hai shot trên cùng take.
    T03,
}

/// Biến thể của `fixture`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixtureVariant {
    Clean,
    /// T03 chibi dùng bố cục tọa độ của người cao (ca quá tầm: `IK_TOO_FAR`, `INFEASIBLE`).
    CopyTallLayout,
    /// T01 hạ mốc một khoảng đế 0,2 m (chân thiếu tầm vượt miền chỉnh hông).
    Sink,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixtureRequest {
    pub case: FixtureCase,
    pub tall: bool,
    pub variant: FixtureVariant,
    pub force: bool,
}

// =============================================================================================
// JSON phụ

/// Đường dẫn hiển thị: tương đối với thư mục dự án nếu nằm trong đó (phân cách `/`), ngược lại
/// nguyên văn.
fn shown(dir: &Path, path: &Path) -> String {
    match path.strip_prefix(dir) {
        Ok(rel) => rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.display().to_string(),
    }
}

fn frames_of(range: TickRange, fps: Fps) -> Value {
    match range.to_frames(fps) {
        Ok((a, b)) => json!({"start": range.start, "end": range.end, "frames": [a, b]}),
        Err(_) => json!({"start": range.start, "end": range.end, "frames": null}),
    }
}

fn metric_json(m: &Metric) -> Value {
    json!({
        "name": m.name,
        "unit": m.unit,
        "samples": m.samples,
        "max": m.max,
        "p95": m.p95,
        "worstFrame": m.worst_frame,
        "threshold": m.threshold,
    })
}

fn metrics_json(sets: &[&SolutionChecks]) -> Value {
    let mut out = Map::new();
    for set in sets {
        for r in &set.results {
            out.insert(
                r.name.to_string(),
                Value::Array(r.metrics.iter().map(metric_json).collect()),
            );
        }
    }
    Value::Object(out)
}

fn report_json(report: &ValidationReport, metrics: Value) -> Value {
    json!({
        "summary": report.summary(),
        "checks": report.checks,
        "issues": report.issues,
        "metrics": metrics,
    })
}

fn write_json(path: &Path, value: &Value) -> Res<()> {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".to_string());
    text.push('\n');
    write_atomic(path, text.as_bytes()).map_err(Failure::blocked)
}

/// Một ID dùng làm thành phần đường dẫn: lỗi `BAD_ID` (chặn) nếu không an toàn.
fn segment<'a>(what: &str, id: &'a str) -> Res<&'a str> {
    match path_segment_problem(id) {
        None => Ok(id),
        Some(why) => Err(Failure::blocked(
            Issue::block(
                codes::BAD_ID,
                format!("ID {what} '{id}' không dùng được làm tên thư mục: {why}"),
            )
            .id(id),
        )),
    }
}

/// Đường dẫn trong thư mục công việc, sau khi chặn mọi lối thoát: phải nằm (theo từ vựng) dưới
/// `<dự án>/cache/hybrid/`, và thư mục tổ tiên đã tồn tại gần nhất (sau khi giải symlink) cũng phải
/// nằm trong dự án.
fn ensure_work_path(dir: &Path, path: &Path) -> Res<PathBuf> {
    let refuse = |why: &str| {
        Failure::usage(
            cli_codes::USAGE,
            format!("Đường dẫn ghi phải nằm trong {WORK_DIR}/ của dự án: {why}"),
        )
        .with(|i| i.evidence(path.display().to_string()))
    };
    let absolute_dir = std::env::current_dir().map(|cwd| cwd.join(dir)).ok();
    let rel = path
        .strip_prefix(dir)
        .ok()
        .or_else(|| absolute_dir.as_deref().and_then(|d| path.strip_prefix(d).ok()))
        .ok_or_else(|| refuse("nằm ngoài thư mục dự án"))?;
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            std::path::Component::Normal(x) => parts.push(x.to_string_lossy().into_owned()),
            _ => return Err(refuse("có `..`, `.` hoặc gốc tuyệt đối")),
        }
    }
    let work: Vec<&str> = WORK_DIR.split('/').collect();
    if parts.len() <= work.len() || parts[..work.len()] != work[..] {
        return Err(refuse("không nằm dưới thư mục công việc"));
    }
    let clean = dir.join(parts.join("/"));
    // Symlink: tổ tiên tồn tại gần nhất phải nằm trong dự án sau khi giải.
    let root = dir.canonicalize().map_err(|e| {
        Failure::blocked(Issue::block(codes::IO_ERROR, format!("Không đọc được thư mục dự án: {e}")))
    })?;
    let mut probe = clean.as_path();
    loop {
        if probe.exists() {
            let real = probe.canonicalize().map_err(|_| refuse("không giải được symlink"))?;
            if !real.starts_with(&root) {
                return Err(refuse("đi qua symlink ra ngoài dự án"));
            }
            break;
        }
        match probe.parent() {
            Some(p) => probe = p,
            None => break,
        }
    }
    Ok(clean)
}

fn exit_of(report: &ValidationReport) -> i32 {
    if report.has_blocking() {
        EXIT_BLOCKED
    } else {
        EXIT_OK
    }
}

// =============================================================================================
// Nạp dự án, take, khoảng

struct Loaded {
    store: HybridStore,
    bundle: Bundle,
    load_issues: Vec<Issue>,
}

fn require_dir(dir: &Path) -> Res<()> {
    if dir.is_dir() {
        Ok(())
    } else {
        Err(Failure::usage(
            codes::IO_ERROR,
            "Thư mục dự án không tồn tại; dùng `hybrid fixture` để tạo dự án mẫu",
        )
        .with(|i| i.evidence(dir.display().to_string())))
    }
}

fn load(dir: &Path) -> Res<Loaded> {
    require_dir(dir)?;
    let store = HybridStore::new(dir);
    let (bundle, load_issues) = store.load_bundle().map_err(Failure::blocked)?;
    Ok(Loaded {
        store,
        bundle,
        load_issues,
    })
}

fn pinned_takes(m: &HybridManifest) -> Vec<String> {
    let mut v: Vec<String> = m.scenes.iter().map(|s| s.take.to_string()).collect();
    v.sort();
    v.dedup();
    v
}

/// Take được ghim trong manifest theo đúng `id@version`.
fn find_take<'a>(l: &'a Loaded, r: &DocRef) -> Res<(&'a Pin, &'a Take)> {
    let Some(pin) = l
        .bundle
        .manifest
        .scenes
        .iter()
        .map(|s| &s.take)
        .find(|p| p.matches(r))
    else {
        let known = pinned_takes(&l.bundle.manifest).join(", ");
        return Err(Failure::usage(
            codes::BAD_REFERENCE,
            format!("Take {r} không được ghim trong {MANIFEST_PATH}"),
        )
        .with(|i| i.id(r.to_string()).evidence(format!("pinned=[{known}]"))));
    };
    let take = l.bundle.take_by_pin(pin).ok_or_else(|| {
        let mut issue = Issue::block(
            codes::OBJECT_MISSING,
            format!("Không nạp được take {r} từ kho đối tượng"),
        )
        .id(r.to_string());
        issue.evidence.extend(
            l.load_issues
                .iter()
                .filter(|i| i.ids.first().is_some_and(|id| *id == r.to_string()))
                .map(|i| format!("{}: {}", i.code, i.message)),
        );
        Failure::blocked(issue)
    })?;
    Ok((pin, take))
}

/// Khoảng khung `[first, end)` của `range` theo fps của take.
fn frame_span(take: &Take, range: TickRange) -> Res<(i64, i64)> {
    range.to_frames(take.fps).map_err(|e| {
        Failure::blocked(
            Issue::block(e.code(), format!("Khoảng không nằm trên biên khung: {e}"))
                .id(take.doc_ref().to_string()),
        )
    })
}

/// Danh sách khung (tăng dần, không trùng) trong `[first, end)` của `within`.
fn select_frames(
    take: &Take,
    within: (i64, i64),
    what: &str,
    sel: &FrameSelection,
) -> Res<Vec<i64>> {
    let (first, end) = within;
    let out_of = |detail: String| {
        Failure::usage(
            codes::RANGE_OUT_OF_TAKE,
            format!("Khung yêu cầu nằm ngoài {what} [{first}, {end})"),
        )
        .with(|i| i.id(take.doc_ref().to_string()).evidence(detail))
    };
    let frames: Vec<i64> = match sel {
        FrameSelection::All => (first..end).collect(),
        FrameSelection::Range(a, b) => {
            if a >= b {
                return Err(Failure::usage(
                    codes::BAD_RANGE,
                    format!("Khoảng khung {a}:{b} rỗng hoặc đảo"),
                )
                .with(|i| i.id(take.doc_ref().to_string())));
            }
            if *a < first || *b > end {
                return Err(out_of(format!("range=[{a}, {b})")));
            }
            (*a..*b).collect()
        }
        FrameSelection::List(list) => {
            let mut v = list.clone();
            v.sort();
            v.dedup();
            if v.is_empty() {
                return Err(Failure::usage(cli_codes::USAGE, "Danh sách khung rỗng"));
            }
            if let Some(bad) = v.iter().find(|f| **f < first || **f >= end) {
                return Err(out_of(format!("frame={bad}")));
            }
            v
        }
    };
    if frames.is_empty() {
        return Err(out_of("không còn khung nào".to_string()));
    }
    Ok(frames)
}

fn solve_frames(
    l: &Loaded,
    take: &Take,
    frames: &[i64],
    enforce_supports: bool,
) -> Res<TakeSolution> {
    let (a, b) = (frames[0], frames[frames.len() - 1] + 1);
    let range = TickRange::from_frames(take.fps, a, b);
    solve_take_with(
        &l.bundle.library,
        take,
        range,
        take.fps,
        SolveOptions { enforce_supports },
    )
    .map_err(Failure::blocked)
}

/// Báo cáo tĩnh (đọc lại từ đĩa, không ghi gì).
fn static_report(l: &Loaded) -> ValidationReport {
    l.store.check_report()
}

// =============================================================================================
// inspect

/// Đọc manifest và liệt kê cảnh, take, shot, tài sản đã ghim, phiên bản, khoảng hỗ trợ và trạng
/// thái duyệt. Không chạy phép kiểm nào (dùng `validate`).
pub fn inspect(dir: &Path) -> Res<Outcome> {
    let l = load(dir)?;
    let m = &l.bundle.manifest;
    let v5 = match l.store.read_v5_snapshot() {
        Ok(s) => json!({
            "projectId": s.project_id,
            "title": s.title,
            "fps": s.fps,
            "scenes": s.scenes.iter().map(|c| json!({
                "id": c.id, "durationSeconds": c.duration_seconds, "digest": c.digest,
            })).collect::<Vec<_>>(),
        }),
        Err(issue) => json!({"error": issue}),
    };
    let scenes: Vec<Value> = m
        .scenes
        .iter()
        .map(|s| {
            let fps = l
                .bundle
                .take_by_pin(&s.take)
                .map_or(m.link.fps, |t| t.fps);
            json!({
                "sceneId": s.scene_id,
                "take": s.take.to_string(),
                "takeDigest": s.take.digest,
                "takeRange": frames_of(s.take_range, fps),
                "approval": s.approval,
                "approvedBy": s.approved_by,
                "v5SceneDigest": s.v5_scene_digest,
                "beats": s.beats.len(),
                "shots": s.shots.iter().map(|sh| json!({
                    "id": sh.id,
                    "range": frames_of(sh.range, fps),
                    "camera": format!("{}@{}", sh.camera.id, sh.camera.version),
                    "projection": match sh.camera.projection {
                        studio_hybrid::model::Projection::Orthographic { .. } => "orthographic",
                        studio_hybrid::model::Projection::Perspective { .. } => "perspective",
                    },
                    "image": sh.camera.image,
                    "axis": sh.axis.as_ref().map(|a| a.side),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let takes: Vec<Value> = l
        .bundle
        .takes
        .iter()
        .map(|t| {
            json!({
                "ref": t.doc_ref().to_string(),
                "fps": t.fps,
                "range": frames_of(t.range, t.fps),
                "actors": t.actors.iter().map(|a| json!({
                    "id": a.id, "character": a.character.to_string(),
                })).collect::<Vec<_>>(),
                "props": t.props.iter().map(|p| json!({
                    "id": p.id, "prop": p.prop.to_string(),
                })).collect::<Vec<_>>(),
                "contacts": t.contacts.len(),
                "events": t.events.len(),
                "locks": t.locks.len(),
                "note": t.note,
            })
        })
        .collect();
    let lib = &l.bundle.library;
    let approval_of = |group: &str, pin: &Pin| -> Option<Approval> {
        let r = pin.doc_ref();
        let same = |id: &str, v: u32| id == r.id && v == r.version;
        match group {
            "characters" => lib
                .characters
                .iter()
                .find(|d| same(&d.id, d.version))
                .map(|d| d.approval),
            "props" => lib
                .props
                .iter()
                .find(|d| same(&d.id, d.version))
                .map(|d| d.approval),
            "styles" => lib
                .styles
                .iter()
                .find(|d| same(&d.id, d.version))
                .map(|d| d.approval),
            "drawings" => lib
                .drawings
                .iter()
                .find(|d| same(&d.id, d.version))
                .map(|d| d.approval),
            _ => None,
        }
    };
    let mut library = Map::new();
    for (group, pins) in m.library.groups() {
        let list: Vec<Value> = pins
            .iter()
            .map(|p| {
                json!({
                    "ref": p.to_string(),
                    "digest": p.digest,
                    "approval": approval_of(group, p),
                })
            })
            .collect();
        library.insert(group.to_string(), Value::Array(list));
    }
    let blocking = l.load_issues.iter().any(|i| i.severity == Severity::Block);
    let exit = if blocking { EXIT_BLOCKED } else { EXIT_OK };
    Ok(Outcome {
        exit,
        json: json!({
            "manifest": {
                "path": MANIFEST_PATH,
                "schemaVersion": m.schema_version,
                "supportedSchemaVersion": studio_hybrid::model::SCHEMA_VERSION,
            },
            "link": m.link,
            "v5": v5,
            "scenes": scenes,
            "takes": takes,
            "library": library,
            "loadIssues": l.load_issues,
            "supportedFps": [24, 25, 30],
            "operations": OPERATIONS,
        }),
    })
}

// =============================================================================================
// validate

/// Kiểm schema, ngữ nghĩa và liên kết v5 (báo cáo đầy đủ từng phép kiểm). Không ghi gì.
pub fn validate(dir: &Path) -> Res<Outcome> {
    require_dir(dir)?;
    let report = HybridStore::new(dir).check_report();
    Ok(Outcome {
        exit: exit_of(&report),
        json: json!({
            "status": report.badge(),
            "report": report_json(&report, json!({})),
        }),
    })
}

// =============================================================================================
// solve

/// Một khung của lời giải dạng JSON: đúng dạng serde của [`WorldFrame`] (camelCase, khóa map sắp
/// theo ID, `f64` ghi dạng ngắn nhất đọc lại đúng).
pub fn world_frame_json(w: &WorldFrame) -> Value {
    serde_json::to_value(w).unwrap_or(Value::Null)
}

/// Đọc lại `solution.json` (lược đồ [`SOLUTION_SCHEMA`]): đầu vào đã băm và lời giải trùng từng bit
/// với lời giải đã ghi. `SCHEMA_MISMATCH` nếu lược đồ khác.
pub fn read_solution(path: &Path) -> Result<(Value, TakeSolution), Issue> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        Issue::block(codes::IO_ERROR, format!("Không đọc được {}: {e}", path.display()))
    })?;
    let mut v = canon::parse_strict(&text).map_err(|e| e.to_issue())?;
    let schema = v.get("schema").and_then(Value::as_str).unwrap_or("");
    if schema != SOLUTION_SCHEMA {
        return Err(Issue::block(
            codes::SCHEMA_MISMATCH,
            format!("Tệp lời giải có lược đồ '{schema}', cần {SOLUTION_SCHEMA}"),
        ));
    }
    let obj = v.as_object_mut().ok_or_else(|| {
        Issue::block(codes::SCHEMA_MISMATCH, "Tệp lời giải phải là một object")
    })?;
    obj.remove("schema");
    obj.remove("inputsDigest");
    let inputs = obj.remove("inputs").unwrap_or(Value::Null);
    let sol = canon::from_value_strict(v).map_err(|e| e.to_issue())?;
    Ok((inputs, sol))
}

/// Đầu vào xác định lời giải: take và digest, mọi tài sản đã ghim, phiên bản bộ giải, tùy chọn và
/// khoảng khung. Digest của nó (`inputsDigest`) đổi khi bất kỳ thứ gì đổi, nên lời giải cũ trong
/// cache nhận ra được.
fn solve_inputs(l: &Loaded, pin: &Pin, sol: &TakeSolution, frames: (i64, i64)) -> Value {
    let mut library = Map::new();
    for (group, pins) in l.bundle.manifest.library.groups() {
        let list: Vec<Value> = pins
            .iter()
            .map(|p| json!({"ref": p.to_string(), "digest": p.digest}))
            .collect();
        library.insert(group.to_string(), Value::Array(list));
    }
    json!({
        "take": pin.to_string(),
        "takeDigest": pin.digest,
        "library": library,
        "solver": SOLVER_VERSION,
        "options": sol.options,
        "fps": sol.fps,
        "frames": [frames.0, frames.1],
    })
}

/// Các ràng buộc vô nghiệm gom theo (diễn viên, chi, ràng buộc, loại): khoảng khung, khung tệ
/// nhất và độ thiếu tầm lớn nhất.
fn infeasible_json(sol: &TakeSolution) -> Value {
    struct Acc {
        first: i64,
        last: i64,
        frames: usize,
        worst_frame: i64,
        shortfall: f64,
    }
    let mut acc: BTreeMap<(String, String, String, String), Acc> = BTreeMap::new();
    for w in &sol.frames {
        for (actor, a) in &w.actors {
            for (chain, l) in &a.limbs {
                let Some(i) = &l.infeasible else {
                    continue;
                };
                let key = (
                    actor.clone(),
                    chain_name(*chain).to_string(),
                    i.constraint.clone(),
                    i.kind.as_str().to_string(),
                );
                let e = acc.entry(key).or_insert(Acc {
                    first: w.frame,
                    last: w.frame,
                    frames: 0,
                    worst_frame: w.frame,
                    shortfall: i.shortfall,
                });
                e.last = w.frame;
                e.frames += 1;
                if i.shortfall > e.shortfall {
                    e.shortfall = i.shortfall;
                    e.worst_frame = w.frame;
                }
            }
        }
    }
    Value::Array(
        acc.into_iter()
            .map(|((actor, chain, constraint, kind), a)| {
                json!({
                    "actor": actor,
                    "chain": chain,
                    "constraint": constraint,
                    "kind": kind,
                    "frames": [a.first, a.last + 1],
                    "count": a.frames,
                    "worstFrame": a.worst_frame,
                    "shortfall": a.shortfall,
                })
            })
            .collect(),
    )
}

/// Giải take (đích danh `id@version`) trên khoảng khung tùy chọn; ghi `solution.json` (dữ liệu
/// khớp theo khung) và `report.json` vào thư mục công việc; JSON trả chẩn đoán và đường dẫn.
pub fn solve(dir: &Path, req: &SolveRequest) -> Res<Outcome> {
    let l = load(dir)?;
    let (pin, take) = find_take(&l, &req.take)?;
    let span = frame_span(take, take.range)?;
    let frames = select_frames(take, span, "take", &req.frames)?;
    let sol = solve_frames(&l, take, &frames, req.enforce_supports)?;
    let mut report = static_report(&l);
    let checks = record_solution(
        &mut report,
        &l.bundle.library,
        take,
        &sol,
        &CheckConfig::default(),
    );
    let (a, b) = (frames[0], frames[frames.len() - 1] + 1);
    // Khóa cache gồm cả chế độ: lời giải ép khóa và lời giải đo không ghi đè nhau.
    let mode = if req.enforce_supports { "" } else { "-measured" };
    let out = match &req.out {
        Some(o) => o.clone(),
        None => dir
            .join(CACHE_DIR)
            .join("solve")
            .join(segment("take", &take.doc_ref().to_string())?)
            .join(format!("{a}-{b}{mode}")),
    };
    let out = ensure_work_path(dir, &out)?;
    let solution_path = out.join("solution.json");
    let report_path = out.join("report.json");
    let metrics = metrics_json(&[&checks]);
    let infeasible = infeasible_json(&sol);
    let inputs = solve_inputs(&l, pin, &sol, (a, b));
    let digest = canon::digest_of(&inputs)
        .map_err(|e| Failure::blocked(e.to_issue()))?
        .to_string();
    let mut solution = serde_json::to_value(&sol).map_err(|e| {
        Failure::blocked(Issue::block(codes::IO_ERROR, format!("Không tuần tự hóa được lời giải: {e}")))
    })?;
    if let Value::Object(m) = &mut solution {
        m.insert("schema".into(), json!(SOLUTION_SCHEMA));
        m.insert("inputs".into(), inputs);
        m.insert("inputsDigest".into(), json!(digest));
    }
    write_json(&solution_path, &solution)?;
    write_json(&report_path, &report_json(&report, metrics.clone()))?;
    Ok(Outcome {
        exit: exit_of(&report),
        json: json!({
            "status": report.badge(),
            "take": take.doc_ref().to_string(),
            "fps": take.fps,
            "range": frames_of(sol.range, sol.fps),
            "frameCount": sol.frames.len(),
            "inputsDigest": digest,
            "outputs": {
                "dir": shown(dir, &out),
                "solution": shown(dir, &solution_path),
                "report": shown(dir, &report_path),
            },
            "geometry": checks.results.iter().map(|r| json!({
                "name": r.name, "status": r.status, "detail": r.detail,
                "issueCount": r.issues.len(),
            })).collect::<Vec<_>>(),
            "infeasible": infeasible,
            "metrics": metrics,
            "summary": report.summary(),
            "checks": report.checks,
            "issues": report.issues,
        }),
    })
}

// =============================================================================================
// preview và export-landmarks

/// Cảnh dùng take `r`, chọn theo `--scene` / `--shot`, và các shot được chọn.
fn pick_scene<'a>(
    l: &'a Loaded,
    r: &DocRef,
    scene: Option<&str>,
    shot: Option<&str>,
) -> Res<(&'a HybridScene, Vec<HybridShot>)> {
    let candidates: Vec<&HybridScene> = l
        .bundle
        .manifest
        .scenes
        .iter()
        .filter(|s| s.take.matches(r))
        .filter(|s| scene.is_none_or(|id| s.scene_id == id))
        .filter(|s| shot.is_none_or(|id| s.shots.iter().any(|x| x.id == id)))
        .collect();
    let chosen = match candidates.as_slice() {
        [one] => *one,
        [] => {
            let what = match (scene, shot) {
                (Some(sc), Some(sh)) => format!("cảnh {sc} với shot {sh}"),
                (Some(sc), None) => format!("cảnh {sc}"),
                (None, Some(sh)) => format!("shot {sh}"),
                (None, None) => "cảnh nào".to_string(),
            };
            return Err(Failure::usage(
                codes::BAD_REFERENCE,
                format!("Take {r} không có {what} trong {MANIFEST_PATH}"),
            )
            .with(|i| i.id(r.to_string())));
        }
        many => {
            let ids: Vec<&str> = many.iter().map(|s| s.scene_id.as_str()).collect();
            return Err(Failure::usage(
                cli_codes::USAGE,
                format!("Take {r} dùng ở nhiều cảnh; cần --scene"),
            )
            .with(|i| i.evidence(format!("scenes=[{}]", ids.join(", ")))));
        }
    };
    let shots: Vec<HybridShot> = chosen
        .shots
        .iter()
        .filter(|s| shot.is_none_or(|id| s.id == id))
        .cloned()
        .collect();
    Ok((chosen, shots))
}

/// Khoảng khung mà các shot đã chọn phủ (từ đầu shot đầu tới cuối shot cuối), cắt vào cảnh.
fn shots_span(take: &Take, scene: &HybridScene, shots: &[HybridShot]) -> Res<(i64, i64)> {
    let start = shots.iter().map(|s| s.range.start).min();
    let end = shots.iter().map(|s| s.range.end).max();
    let (Some(start), Some(end)) = (start, end) else {
        return Err(Failure::usage(
            codes::BAD_REFERENCE,
            format!("Cảnh {} không có shot nào", scene.scene_id),
        ));
    };
    let range = TickRange::new(start, end)
        .intersect(&scene.take_range)
        .and_then(|r| r.intersect(&take.range))
        .ok_or_else(|| {
            Failure::blocked(
                Issue::block(codes::RANGE_OUT_OF_TAKE, "Shot nằm ngoài take của cảnh")
                    .ids([take.doc_ref().to_string(), scene.scene_id.clone()]),
            )
        })?;
    frame_span(take, range)
}

fn project_options(size: Option<(u32, u32)>) -> ProjectOptions {
    ProjectOptions {
        image: size.map(|(width, height)| ImageSize { width, height }),
    }
}

/// Sơ đồ xem trước: giải take (đích danh), chiếu qua shot (hoặc mọi shot của cảnh), vẽ PNG từng
/// khung và/hoặc bảng sơ đồ; ghi thêm `landmarks.json` (khung đã chiếu) và `report.json`.
pub fn preview(dir: &Path, req: &PreviewRequest) -> Res<Outcome> {
    diagram::check_size(req.size.0, req.size.1)
        .map_err(|m| Failure::usage(cli_codes::USAGE, m))?;
    let l = load(dir)?;
    let (_, take) = find_take(&l, &req.take)?;
    let (scene, shots) = pick_scene(&l, &req.take, req.scene.as_deref(), req.shot.as_deref())?;
    let (w, h) = req.size;
    let out = match &req.out {
        Some(o) => o.clone(),
        None => dir
            .join(CACHE_DIR)
            .join("preview")
            .join(segment("take", &take.doc_ref().to_string())?)
            .join(segment("cảnh", &scene.scene_id)?)
            .join(match req.shot.as_deref() {
                Some(shot) => segment("shot", shot)?,
                None => "all",
            })
            .join(format!("{w}x{h}")),
    };
    let out = ensure_work_path(dir, &out)?;
    let span = shots_span(take, scene, &shots)?;
    let what = match &req.shot {
        Some(s) => format!("shot {s}"),
        None => format!("cảnh {}", scene.scene_id),
    };
    let frames = select_frames(take, span, &what, &req.frames)?;
    let sol = solve_frames(&l, take, &frames, true)?;
    let lib: &Library = &l.bundle.library;
    let opts = project_options(Some(req.size));
    // Chiếu mọi khung của đoạn liên tục để phép kiểm qua cú cắt thấy đủ khung kề nhau.
    let projected = project_shots(lib, take, &sol, &shots, &opts).map_err(Failure::blocked)?;
    let mut report = static_report(&l);
    let geometry = record_solution(&mut report, lib, take, &sol, &CheckConfig::default());
    let camera = record_projection(&mut report, take, &shots, &projected);
    let chosen: Vec<&ShotFrame> = projected
        .iter()
        .filter(|f| frames.binary_search(&f.frame).is_ok())
        .collect();
    let dopts = diagram::DiagramOptions {
        width: w,
        height: h,
        labels: true,
    };
    let mut pngs = Vec::new();
    if req.png_frames {
        for f in &chosen {
            let bytes = diagram::diagram_png(f, &dopts)
                .map_err(|m| Failure::blocked(Issue::block(codes::IO_ERROR, m)))?;
            let path = out.join(format!("frame-{:04}.png", f.frame));
            write_atomic(&path, &bytes).map_err(Failure::blocked)?;
            pngs.push(json!({"frame": f.frame, "shot": f.shot, "png": shown(dir, &path)}));
        }
    }
    let sheet = if req.sheet && !chosen.is_empty() {
        let cell = ((w / 4).max(diagram::MIN_SIDE), (h / 4).max(diagram::MIN_SIDE));
        let list: Vec<ShotFrame> = chosen.iter().map(|f| (*f).clone()).collect();
        let bytes = diagram::contact_sheet_png(&list, cell, None)
            .map_err(|m| Failure::blocked(Issue::block(codes::IO_ERROR, m)))?;
        let path = out.join("sheet.png");
        write_atomic(&path, &bytes).map_err(Failure::blocked)?;
        Some(shown(dir, &path))
    } else {
        None
    };
    let landmarks_path = out.join("landmarks.json");
    let landmarks = json!({
        "take": take.doc_ref().to_string(),
        "scene": scene.scene_id,
        "image": {"width": w, "height": h},
        "frames": chosen,
    });
    write_json(&landmarks_path, &landmarks)?;
    let report_path = out.join("report.json");
    let metrics = metrics_json(&[&geometry, &camera]);
    write_json(&report_path, &report_json(&report, metrics.clone()))?;
    let summary: Vec<Value> = chosen
        .iter()
        .map(|f| {
            json!({
                "frame": f.frame,
                "shot": f.shot,
                "camera": format!("{}@{}", f.camera.id, f.camera.version),
                "heightPx": f.actors.iter().map(|a| (a.id.clone(), json!(a.height_px)))
                    .collect::<Map<String, Value>>(),
                "tolerancePx": f.actors.iter().map(|a| (a.id.clone(), json!(a.tolerance_px)))
                    .collect::<Map<String, Value>>(),
                "views": f.actors.iter().map(|a| (a.id.clone(), json!(a.views)))
                    .collect::<Map<String, Value>>(),
                "props": f.props.iter().map(|p| json!({
                    "id": p.id, "centerPx": p.center.px, "holders": p.holders,
                    "driver": p.driver,
                })).collect::<Vec<_>>(),
                "contacts": f.contacts.iter().map(|c| json!({
                    "id": c.id, "sourcePx": c.source_at.px, "goalPx": c.goal_at.px,
                    "pixelError": c.pixel_error, "tolerancePx": c.tolerance_px,
                })).collect::<Vec<_>>(),
                "axis": f.axis.as_ref().map(|a| json!({
                    "declared": a.declared, "actual": a.actual, "bearingDeg": a.bearing_deg,
                })),
            })
        })
        .collect();
    Ok(Outcome {
        exit: exit_of(&report),
        json: json!({
            "status": report.badge(),
            "take": take.doc_ref().to_string(),
            "scene": scene.scene_id,
            "shots": shots.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            "size": {"width": w, "height": h},
            "frames": summary,
            "outputs": {
                "dir": shown(dir, &out),
                "frames": pngs,
                "sheet": sheet,
                "landmarks": shown(dir, &landmarks_path),
                "report": shown(dir, &report_path),
            },
            "metrics": metrics,
            "summary": report.summary(),
            "checks": report.checks,
            "issues": report.issues,
        }),
    })
}

/// Ghi tệp mốc trung lập `studio-hybrid/landmarks@1` (xem `studio_hybrid::projection::landmarks`)
/// cho công cụ ngoài: mỗi khung yêu cầu được chiếu qua MỌI shot đã chọn của cảnh (mặc định mọi
/// shot), kể cả khi khung nằm ngoài khoảng của shot đó, để so hai camera tại cùng tư thế.
pub fn export_landmarks(dir: &Path, req: &LandmarksRequest) -> Res<Outcome> {
    if let Some((w, h)) = req.size {
        if w == 0 || h == 0 {
            return Err(Failure::usage(cli_codes::USAGE, "--size phải lớn hơn 0"));
        }
    }
    let l = load(dir)?;
    let (_, take) = find_take(&l, &req.take)?;
    let (scene, shots) = pick_scene(&l, &req.take, req.scene.as_deref(), req.shot.as_deref())?;
    let out = match &req.out {
        Some(o) => o.clone(),
        None => dir
            .join(CACHE_DIR)
            .join("landmarks")
            .join(segment("take", &take.doc_ref().to_string())?)
            .join(format!("{}.json", segment("cảnh", &scene.scene_id)?)),
    };
    let out = ensure_work_path(dir, &out)?;
    if shots.is_empty() {
        return Err(Failure::blocked(
            Issue::block(codes::BAD_REFERENCE, "Cảnh không có shot nào để xuất mốc")
                .ids([take.doc_ref().to_string(), scene.scene_id.clone()]),
        ));
    }
    // Tệp mốc là đầu vào của công cụ ngoài (Blender, so pixel): không xuất khi báo cáo tĩnh còn lỗi
    // chặn (camera kích thước 0, ortho height 0, fx = 0, near > far, shot lệch lưới khung…).
    let report = static_report(&l);
    if let Some(first) = report.issues.iter().find(|i| i.severity == Severity::Block) {
        let mut issue = Issue::block(
            first.code.as_str(),
            format!("Báo cáo tĩnh có lỗi chặn; không xuất mốc ({})", first.message),
        )
        .ids(first.ids.clone());
        let mut seen: Vec<&str> = report
            .issues
            .iter()
            .filter(|i| i.severity == Severity::Block)
            .map(|i| i.code.as_str())
            .collect();
        seen.sort();
        seen.dedup();
        issue = issue.evidence(format!("blocking=[{}]; chạy `hybrid validate` để xem đủ", seen.join(", ")));
        return Err(Failure::blocked(issue));
    }
    let span = frame_span(take, scene.take_range)?;
    let frames = match &req.frames {
        Some(list) => select_frames(take, span, "cảnh", &FrameSelection::List(list.clone()))?,
        None => {
            let mut list: Vec<i64> = projection::DEFAULT_LANDMARK_FRAMES
                .iter()
                .copied()
                .filter(|f| *f >= span.0 && *f < span.1)
                .collect();
            // Danh sách mặc định (chọn cho T03) không trúng cảnh: dùng khung đầu, giữa, cuối.
            if list.is_empty() {
                list = vec![span.0, (span.0 + span.1 - 1) / 2, span.1 - 1];
            }
            select_frames(take, span, "cảnh", &FrameSelection::List(list))?
        }
    };
    let sol = solve_frames(&l, take, &frames, true)?;
    let opts = project_options(req.size);
    let mut views = Vec::new();
    for f in &frames {
        let Some(world) = sol.frame(*f) else {
            continue;
        };
        for shot in &shots {
            views.push(
                project_frame(&l.bundle.library, take, world, shot, &opts)
                    .map_err(Failure::blocked)?,
            );
        }
    }
    let doc = projection::export_landmarks(&views, Some(&scene.scene_id));
    write_json(&out, &doc)?;
    Ok(Outcome {
        exit: EXIT_OK,
        json: json!({
            "schema": projection::LANDMARKS_SCHEMA,
            "take": take.doc_ref().to_string(),
            "scene": scene.scene_id,
            "frames": frames,
            "cameras": shots.iter().map(|s| format!("{}@{}", s.camera.id, s.camera.version))
                .collect::<Vec<_>>(),
            "output": shown(dir, &out),
        }),
    })
}

// =============================================================================================
// fixture

/// Chuẩn bị nhân vật fixture để ghi ra đĩa: khai báo khớp hệ nhìn cho đầu và hai tay (biped của
/// fixture chỉ có hệ thân mặc định). Pole của fixture đã là vector đơn vị nên lời giải trong bộ
/// nhớ và lời giải đọc từ đĩa dùng cùng rig.
fn prepare_character(mut c: Character) -> Character {
    let mut frames = Vec::new();
    for (space, bone) in [
        (ViewSpace::Head, "head"),
        (ViewSpace::ArmLeft, "shoulder.L"),
        (ViewSpace::ArmRight, "shoulder.R"),
    ] {
        if c.bone(bone).is_some() && c.view_frame_bone(space).is_none() {
            frames.push(ViewFrame {
                space,
                bone: bone.to_string(),
            });
        }
    }
    c.view_frames.extend(frames);
    c
}

/// Ghi dự án mẫu hybrid hoàn chỉnh (project.json v5 24 fps tối thiểu + `hybrid/project.json` +
/// kho đối tượng) từ fixture T01/T03 với tỷ lệ chọn. Từ chối ghi đè dự án có sẵn khi thiếu
/// `--force`.
pub fn fixture(dir: &Path, req: &FixtureRequest) -> Res<Outcome> {
    let v5_path = dir.join(V5_PROJECT_PATH);
    let manifest_path = dir.join(MANIFEST_PATH);
    if !req.force && (v5_path.exists() || manifest_path.exists()) {
        return Err(Failure::usage(
            cli_codes::TARGET_EXISTS,
            "Thư mục đích đã có dự án; thêm --force để ghi đè",
        )
        .with(|i| i.evidence(dir.display().to_string())));
    }
    let p = if req.tall {
        Proportions::ink_tall()
    } else {
        Proportions::chibi()
    };
    let bad_variant = |m: &str| Err(Failure::usage(cli_codes::USAGE, m.to_string()));
    let (take, characters, props, style, mut shots, scene_id, title) = match req.case {
        FixtureCase::T03 => {
            let mut opt = HandoffOptions::default();
            match req.variant {
                FixtureVariant::Clean => {}
                FixtureVariant::CopyTallLayout if !req.tall => {
                    opt.layout = Some(Proportions::ink_tall())
                }
                FixtureVariant::CopyTallLayout => {
                    return bad_variant("copy-tall-layout chỉ dùng với --proportion chibi")
                }
                FixtureVariant::Sink => return bad_variant("sink chỉ dùng với --case t01"),
            }
            let s = t03_with(&p, &opt).map_err(Failure::blocked)?;
            let mut shots = s.shots.clone();
            for shot in &mut shots {
                shot.axis = Some(ActionAxis {
                    from: StagePoint::Entity { id: "lan".into() },
                    to: StagePoint::Entity { id: "minh".into() },
                    side: AxisSide::Negative,
                });
            }
            (
                s.take,
                s.characters,
                vec![s.prop],
                s.style,
                shots,
                "handoff",
                format!("Trao hộp ({})", p.name),
            )
        }
        FixtureCase::T01 => {
            let mut opt = WalkOptions::default();
            match req.variant {
                FixtureVariant::Clean => {}
                FixtureVariant::Sink => opt.sink = 0.2,
                FixtureVariant::CopyTallLayout => {
                    return bad_variant("copy-tall-layout chỉ dùng với --case t03")
                }
            }
            let s = t01_with(&p, &opt).map_err(Failure::blocked)?;
            (
                s.take,
                s.characters,
                Vec::new(),
                s.style,
                s.shots,
                "walk",
                format!("Đi tới và lùi ({})", p.name),
            )
        }
    };
    for shot in &mut shots {
        shot.note = format!("fixture {}", scene_id);
    }
    let characters: Vec<Character> = characters.into_iter().map(prepare_character).collect();
    let store = HybridStore::new(dir);
    let mut manifest = HybridManifest::new(V5Link {
        project_id: format!("hybrid-{}-{}", scene_id, p.name),
        title: title.clone(),
        fps: take.fps,
    });
    for c in &characters {
        manifest
            .library
            .characters
            .push(store.pin(c).map_err(Failure::blocked)?);
    }
    for pr in &props {
        manifest
            .library
            .props
            .push(store.pin(pr).map_err(Failure::blocked)?);
    }
    manifest
        .library
        .styles
        .push(store.pin(&style).map_err(Failure::blocked)?);
    let take_pin = store.pin(&take).map_err(Failure::blocked)?;
    manifest.scenes.push(HybridScene {
        scene_id: scene_id.to_string(),
        take: take_pin.clone(),
        take_range: take.range,
        shots: shots.clone(),
        beats: Vec::new(),
        approval: Approval::Draft,
        v5_scene_digest: None,
        approved_by: None,
    });
    store.save_manifest(&manifest).map_err(Failure::blocked)?;
    let seconds = (take.range.end.0 - take.range.start.0) as f64
        / studio_hybrid::clock::TICKS_PER_SECOND as f64;
    let settings = studio_core::Settings {
        fps: take.fps.as_u32(),
        ..Default::default()
    };
    let project = studio_core::Project {
        id: manifest.link.project_id.clone(),
        title,
        settings,
        scenes: vec![studio_core::Scene {
            id: scene_id.to_string(),
            name: format!("Cảnh hybrid {scene_id}"),
            duration: seconds,
            note: Some("Cảnh v5 giữ chỗ cho cảnh hybrid; dữ liệu ở hybrid/project.json".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let bytes = serde_json::to_vec_pretty(&project).map_err(|e| {
        Failure::blocked(Issue::block(codes::IO_ERROR, format!("Không tuần tự hóa được v5: {e}")))
    })?;
    write_atomic(&v5_path, &bytes).map_err(Failure::blocked)?;
    let span = frame_span(&take, take.range)?;
    Ok(Outcome {
        exit: EXIT_OK,
        json: json!({
            "case": match req.case { FixtureCase::T01 => "t01", FixtureCase::T03 => "t03" },
            "proportion": p.name,
            "variant": match req.variant {
                FixtureVariant::Clean => "clean",
                FixtureVariant::CopyTallLayout => "copy-tall-layout",
                FixtureVariant::Sink => "sink",
            },
            "take": take_pin.to_string(),
            "takeDigest": take_pin.digest,
            "scene": scene_id,
            "frames": [span.0, span.1],
            "shots": shots.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            "files": [V5_PROJECT_PATH, MANIFEST_PATH],
            "objects": manifest.library.groups().iter().map(|(_, p)| p.len()).sum::<usize>() + 1,
        }),
    })
}

// =============================================================================================
// CLI

/// Các lệnh con.
pub const OPERATIONS: [&str; 7] = [
    "help",
    "inspect",
    "validate",
    "solve",
    "preview",
    "export-landmarks",
    "fixture",
];

/// Tài liệu trợ giúp (cũng là một tài liệu JSON).
pub fn help() -> Value {
    json!({
        "usage": "studio-mcp --project <thư mục .studio> hybrid <lệnh> [tùy chọn]",
        "exitCodes": {"0": "không có lỗi chặn", "1": "dùng sai (cú pháp, take/shot/khoảng không tồn tại)", "2": "có lỗi chặn hoặc INFEASIBLE"},
        "frames": "Số khung của take. --range A:B là [A, B) nửa mở; --frames a,b,c là danh sách.",
        "out": "--out chỉ nhận đường dẫn tương đối với dự án nằm dưới cache/hybrid/ (hoặc đường dẫn tuyệt đối trỏ vào đó), không có `..`.",
        "commands": {
            "help": "In tài liệu này.",
            "inspect": "Đọc manifest: cảnh, take, shot, tài sản đã ghim, phiên bản, khoảng, trạng thái duyệt.",
            "validate": "Kiểm schema + ngữ nghĩa + liên kết v5; báo cáo từng phép kiểm. Không ghi gì.",
            "solve": "--take <id@version> [--range A:B | --frames a,b] [--out <thư mục>] [--measure-supports]",
            "preview": "--take <id@version> [--scene <id>] [--shot <id>] [--range A:B | --frames a,b] [--size WxH (mặc định 960x540, tối đa 1920x1080)] [--no-frames] [--no-sheet] [--out <thư mục>]",
            "export-landmarks": "--take <id@version> [--scene <id>] [--shot <id>] [--frames a,b (mặc định 0,36,47,48,74,95 trong cảnh; không trúng thì khung đầu/giữa/cuối)] [--size WxH] [--out <tệp.json>]. Từ chối (mã thoát 2) khi báo cáo tĩnh có lỗi chặn.",
            "fixture": "--case t01|t03 --proportion tall|chibi [--variant clean|copy-tall-layout|sink] [--force]",
        },
        "outputs": {
            "solve": "<dự án>/cache/hybrid/solve/<take>@<version>/<A>-<B>[-measured]/{solution.json (studio-hybrid/solution@2, có inputs + inputsDigest), report.json}",
            "preview": "<dự án>/cache/hybrid/preview/<take>@<version>/<cảnh>/<shot|all>/<W>x<H>/{frame-NNNN.png, sheet.png, landmarks.json, report.json}",
            "export-landmarks": "<dự án>/cache/hybrid/landmarks/<take>@<version>/<cảnh>.json (lược đồ studio-hybrid/landmarks@1)",
        },
    })
}

struct Args {
    values: BTreeMap<String, String>,
    flags: Vec<String>,
}

const VALUE_OPTIONS: [&str; 11] = [
    "--take",
    "--range",
    "--frames",
    "--out",
    "--scene",
    "--shot",
    "--size",
    "--case",
    "--proportion",
    "--variant",
    "--columns",
];
const FLAG_OPTIONS: [&str; 4] = ["--no-frames", "--no-sheet", "--force", "--measure-supports"];

fn parse_args(op: &str, args: &[String], allowed: &[&str]) -> Res<Args> {
    let mut values = BTreeMap::new();
    let mut flags = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if !allowed.contains(&a) {
            return Err(Failure::usage(
                cli_codes::USAGE,
                format!("Tùy chọn không hợp lệ cho `hybrid {op}`: {a}"),
            )
            .with(|i| i.evidence(format!("allowed=[{}]", allowed.join(", ")))));
        }
        if VALUE_OPTIONS.contains(&a) {
            let Some(v) = args.get(i + 1) else {
                return Err(Failure::usage(cli_codes::USAGE, format!("{a} cần một giá trị")));
            };
            if values.insert(a.to_string(), v.clone()).is_some() {
                return Err(Failure::usage(cli_codes::USAGE, format!("{a} bị lặp")));
            }
            i += 2;
        } else {
            debug_assert!(FLAG_OPTIONS.contains(&a), "tùy chọn chưa khai báo: {a}");
            flags.push(a.to_string());
            i += 1;
        }
    }
    Ok(Args { values, flags })
}

impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.values.get(k).map(String::as_str)
    }

    fn flag(&self, k: &str) -> bool {
        self.flags.iter().any(|f| f == k)
    }

    fn take(&self) -> Res<DocRef> {
        let s = self
            .get("--take")
            .ok_or_else(|| Failure::usage(cli_codes::USAGE, "Thiếu --take <id@version>"))?;
        DocRef::parse(s).ok_or_else(|| {
            Failure::usage(
                cli_codes::USAGE,
                format!("--take phải có dạng id@version (nhận: {s})"),
            )
        })
    }

    fn frames(&self) -> Res<FrameSelection> {
        match (self.get("--range"), self.get("--frames")) {
            (Some(_), Some(_)) => Err(Failure::usage(
                cli_codes::USAGE,
                "Chỉ dùng một trong --range và --frames",
            )),
            (Some(r), None) => {
                let parsed = r
                    .split_once(':')
                    .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
                let (a, b) = parsed.ok_or_else(|| {
                    Failure::usage(cli_codes::USAGE, format!("--range phải là A:B (nhận: {r})"))
                })?;
                Ok(FrameSelection::Range(a, b))
            }
            (None, Some(f)) => Ok(FrameSelection::List(parse_list(f)?)),
            (None, None) => Ok(FrameSelection::All),
        }
    }

    fn size(&self) -> Res<Option<(u32, u32)>> {
        let Some(s) = self.get("--size") else {
            return Ok(None);
        };
        let parsed = s
            .split_once(['x', 'X'])
            .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)));
        parsed.map(Some).ok_or_else(|| {
            Failure::usage(cli_codes::USAGE, format!("--size phải là WxH (nhận: {s})"))
        })
    }

    fn out(&self, dir: &Path) -> Option<PathBuf> {
        self.get("--out").map(|o| {
            let p = PathBuf::from(o);
            if p.is_absolute() {
                p
            } else {
                dir.join(p)
            }
        })
    }
}

fn parse_list(s: &str) -> Res<Vec<i64>> {
    s.split(',')
        .map(|x| {
            x.trim().parse::<i64>().map_err(|_| {
                Failure::usage(
                    cli_codes::USAGE,
                    format!("--frames phải là số khung, cách nhau bởi dấu phẩy (nhận: {s})"),
                )
            })
        })
        .collect()
}

fn dispatch(dir: &Path, op: &str, rest: &[String]) -> Res<Outcome> {
    match op {
        "help" | "--help" | "-h" => Ok(Outcome {
            exit: EXIT_OK,
            json: help(),
        }),
        "inspect" => {
            parse_args(op, rest, &[])?;
            inspect(dir)
        }
        "validate" => {
            parse_args(op, rest, &[])?;
            validate(dir)
        }
        "solve" => {
            let a = parse_args(
                op,
                rest,
                &["--take", "--range", "--frames", "--out", "--measure-supports"],
            )?;
            solve(
                dir,
                &SolveRequest {
                    take: a.take()?,
                    frames: a.frames()?,
                    out: a.out(dir),
                    enforce_supports: !a.flag("--measure-supports"),
                },
            )
        }
        "preview" => {
            let a = parse_args(
                op,
                rest,
                &[
                    "--take", "--scene", "--shot", "--range", "--frames", "--size", "--out",
                    "--no-frames", "--no-sheet",
                ],
            )?;
            let req = PreviewRequest {
                take: a.take()?,
                scene: a.get("--scene").map(str::to_string),
                shot: a.get("--shot").map(str::to_string),
                frames: a.frames()?,
                size: a.size()?.unwrap_or(diagram::DEFAULT_SIZE),
                png_frames: !a.flag("--no-frames"),
                sheet: !a.flag("--no-sheet"),
                out: a.out(dir),
            };
            preview(dir, &req)
        }
        "export-landmarks" => {
            let a = parse_args(
                op,
                rest,
                &["--take", "--scene", "--shot", "--frames", "--size", "--out"],
            )?;
            let req = LandmarksRequest {
                take: a.take()?,
                scene: a.get("--scene").map(str::to_string),
                shot: a.get("--shot").map(str::to_string),
                frames: a.get("--frames").map(parse_list).transpose()?,
                size: a.size()?,
                out: a.out(dir),
            };
            export_landmarks(dir, &req)
        }
        "fixture" => {
            let a = parse_args(op, rest, &["--case", "--proportion", "--variant", "--force"])?;
            let case = match a.get("--case") {
                Some("t01") => FixtureCase::T01,
                Some("t03") => FixtureCase::T03,
                other => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!("--case phải là t01 hoặc t03 (nhận: {})", other.unwrap_or("")),
                    ))
                }
            };
            let tall = match a.get("--proportion") {
                Some("tall") | Some("ink_tall") => true,
                Some("chibi") => false,
                other => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!(
                            "--proportion phải là tall hoặc chibi (nhận: {})",
                            other.unwrap_or("")
                        ),
                    ))
                }
            };
            let variant = match a.get("--variant") {
                None | Some("clean") => FixtureVariant::Clean,
                Some("copy-tall-layout") => FixtureVariant::CopyTallLayout,
                Some("sink") => FixtureVariant::Sink,
                Some(v) => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!("--variant phải là clean, copy-tall-layout hoặc sink (nhận: {v})"),
                    ))
                }
            };
            fixture(
                dir,
                &FixtureRequest {
                    case,
                    tall,
                    variant,
                    force: a.flag("--force"),
                },
            )
        }
        other => Err(Failure::usage(
            cli_codes::USAGE,
            format!("Lệnh hybrid không hợp lệ: `{other}`"),
        )
        .with(|i| i.evidence(format!("commands=[{}]", OPERATIONS.join(", "))))),
    }
}

/// Chạy `hybrid <lệnh> [tùy chọn]` trên dự án `dir`: trả mã thoát và MỘT tài liệu JSON. Không in.
pub fn run(dir: &Path, args: &[String]) -> Outcome {
    let op = args.first().map(String::as_str).unwrap_or("help");
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    let result = dispatch(dir, op, rest);
    let (exit, body, error) = match result {
        Ok(o) => (o.exit, o.json, None),
        Err(f) => (f.exit, json!({}), Some(f.issue)),
    };
    let mut doc = Map::new();
    doc.insert("command".into(), json!(op));
    doc.insert("ok".into(), json!(exit == EXIT_OK));
    doc.insert("exitCode".into(), json!(exit));
    doc.insert("project".into(), json!(dir.display().to_string()));
    if let Value::Object(fields) = body {
        for (k, v) in fields {
            doc.insert(k, v);
        }
    }
    if let Some(e) = error {
        doc.insert("error".into(), json!(e));
    }
    Outcome {
        exit,
        json: Value::Object(doc),
    }
}

/// Điểm vào của binary: chạy, in JSON (một dòng) ra stdout, log ngắn ra stderr, trả mã thoát.
pub fn main(dir: &Path, args: &[String]) -> i32 {
    use std::io::Write;
    let out = run(dir, args);
    let text = serde_json::to_string(&out.json).unwrap_or_else(|_| "{}".to_string());
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{text}");
    let _ = stdout.flush();
    let status = out
        .json
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("-");
    eprintln!(
        "studio-mcp hybrid {}: mã thoát {} (trạng thái {status})",
        args.first().map(String::as_str).unwrap_or("help"),
        out.exit
    );
    out.exit
}

/// Có lệnh `hybrid` trong dòng lệnh không: trả chỉ số của từ `hybrid` (bỏ qua giá trị của
/// `--project` và `--http`). Lệnh serve MCP cũ không có đối số vị trí nên không bị ảnh hưởng.
pub fn find_subcommand(args: &[String]) -> Option<usize> {
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--project" | "--http" => i += 2,
            "hybrid" => return Some(i),
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn subcommand_is_found_only_as_a_positional_word() {
        assert_eq!(find_subcommand(&args("studio-mcp --project a.studio")), None);
        assert_eq!(find_subcommand(&args("studio-mcp --project a --http 4777")), None);
        assert_eq!(find_subcommand(&args("studio-mcp --project hybrid")), None);
        assert_eq!(
            find_subcommand(&args("studio-mcp --project hybrid hybrid inspect")),
            Some(3)
        );
        assert_eq!(find_subcommand(&args("studio-mcp hybrid help")), Some(1));
    }

    #[test]
    fn frame_options_are_parsed_strictly() {
        let a = parse_args("solve", &args("--range 3:9"), &["--range", "--frames"]).unwrap();
        assert_eq!(a.frames().unwrap(), FrameSelection::Range(3, 9));
        let a = parse_args("solve", &args("--frames 5,1,5"), &["--range", "--frames"]).unwrap();
        assert_eq!(a.frames().unwrap(), FrameSelection::List(vec![5, 1, 5]));
        let both = parse_args("solve", &args("--range 1:2 --frames 1"), &["--range", "--frames"]);
        assert!(both.unwrap().frames().is_err());
        assert!(parse_args("solve", &args("--range"), &["--range"]).is_err());
        assert!(parse_args("solve", &args("--range 1:2 --range 2:3"), &["--range"]).is_err());
        let a = parse_args("preview", &args("--size 640x360"), &["--size"]).unwrap();
        assert_eq!(a.size().unwrap(), Some((640, 360)));
        let a = parse_args("preview", &args("--size 640"), &["--size"]).unwrap();
        assert!(a.size().is_err());
    }

    #[test]
    fn run_wraps_every_outcome_in_one_document() {
        let out = run(Path::new("/khong/ton/tai"), &args("inspect"));
        assert_eq!(out.exit, EXIT_USAGE);
        assert_eq!(out.json["command"], "inspect");
        assert_eq!(out.json["ok"], false);
        assert_eq!(out.json["error"]["code"], codes::IO_ERROR);
        let help = run(Path::new("."), &[]);
        assert_eq!(help.exit, EXIT_OK);
        assert_eq!(help.json["command"], "help");
    }
}
