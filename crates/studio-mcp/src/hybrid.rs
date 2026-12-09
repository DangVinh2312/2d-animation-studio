//! Nghiệp vụ headless của chế độ hybrid (M1, M2 bước I–III): `inspect`, `validate`, `solve`,
//! `preview`, `export-landmarks`, `fixture`, `import-drawing`, `drawing-request` và `render`.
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
    t01_with, t02_with, t03_with, ElbowOptions, HandoffOptions, Proportions, WalkOptions,
};
use studio_hybrid::art::artset::{apply_import, plan_import, ArtSource, ImportPlan};
use studio_hybrid::art::plan::{plan_start_frame, plan_view_raw, record_plan, ViewPlan};
use studio_hybrid::art::request::build_requests;
use studio_hybrid::art::select::{RenderPurpose, SelectOptions};
use studio_hybrid::contract::DrawingRequestContract;
use studio_hybrid::canon;
use studio_hybrid::fixture::art::{
    dress_character, dress_prop, test_art, write_artset, ArtFaults, ArtLook, CastMember,
};
use studio_hybrid::ids::{path_segment_problem, DocRef, Pin};
use studio_hybrid::issue::{codes, Issue, Severity, ValidationReport};
use studio_hybrid::library::{Bundle, Library};
use studio_hybrid::model::{
    ActionAxis, Approval, AxisSide, BodySide, Character, HybridManifest, HybridScene, HybridShot,
    ImageSize, RightPurpose, StagePoint, Take, V5Link, ViewFrame, ViewSpace,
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
use studio_renderer::hybrid_final as final_render;

/// Lệnh bản vá và revision (M3): `propose-patch`, `diff`, `apply`, `revert`, `revisions`.
#[path = "hybrid_patch.rs"]
pub mod patch;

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
    /// T02: khuỷu từ duỗi tới gập sâu, bàn tay đi qua mặt; mỗi góc máy một cảnh.
    T02,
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
    /// T03: camera của shot s02 nâng lên 60° (ngoài miền pitch của tranh thử → `NEED_DRAWING`).
    HighCamera,
    /// T02: pole tay phải trỏ ra trước–lên, khuỷu gập ngược phía tranh.
    PoleFlip,
    /// T02: thêm cảnh `elbow-back` nhìn từ sau lưng (ngoài miền góc của bộ tranh thử).
    BackCamera,
    /// T03: máy của shot s02 xoay 30° quanh trục đứng và nâng 15° (SPEC 833: hai shot không cùng
    /// hướng nhìn). Hai diễn viên đối mặt nhau nên một máy không thể thấy CẢ HAI ở 3/4 trước:
    /// ở 30° cả hai vẫn trong miền `side` (rộng tới 55°/−125°); xoay ≥ 40° thì Lan sang `.q`
    /// nhưng Minh sang 3/4 sau (bộ tranh thử chưa có) → NEED_DRAWING.
    QCamera,
}

impl FixtureVariant {
    pub const ALL: [(&'static str, FixtureVariant); 7] = [
        ("clean", FixtureVariant::Clean),
        ("copy-tall-layout", FixtureVariant::CopyTallLayout),
        ("sink", FixtureVariant::Sink),
        ("high-camera", FixtureVariant::HighCamera),
        ("pole-flip", FixtureVariant::PoleFlip),
        ("back-camera", FixtureVariant::BackCamera),
        ("q-camera", FixtureVariant::QCamera),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, v)| *v == self)
            .map_or("", |(n, _)| n)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixtureRequest {
    pub case: FixtureCase,
    pub tall: bool,
    pub variant: FixtureVariant,
    pub force: bool,
}

/// Biến thể lỗi của bộ tranh thử (`fixture --with-art --variant …`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtVariant {
    AlphaHole,
    JointRing,
    HairOverHand,
    UndeclaredGap,
    GripCorrective,
    RightsUnknown,
    ExposedJoint,
}

impl ArtVariant {
    pub const ALL: [(&'static str, ArtVariant); 7] = [
        ("alpha-hole", ArtVariant::AlphaHole),
        ("joint-ring", ArtVariant::JointRing),
        ("hair-over-hand", ArtVariant::HairOverHand),
        ("undeclared-gap", ArtVariant::UndeclaredGap),
        ("grip-corrective", ArtVariant::GripCorrective),
        ("rights-unknown", ArtVariant::RightsUnknown),
        ("exposed-joint", ArtVariant::ExposedJoint),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, v)| *v == self)
            .map_or("", |(n, _)| n)
    }

    fn faults(self) -> ArtFaults {
        let mut f = ArtFaults::default();
        match self {
            ArtVariant::AlphaHole => f.alpha_hole = true,
            ArtVariant::JointRing => f.joint_ring = true,
            ArtVariant::HairOverHand => f.hair_over_hand = true,
            ArtVariant::UndeclaredGap => f.undeclared_gap = true,
            ArtVariant::GripCorrective => f.grip_corrective = true,
            ArtVariant::RightsUnknown => f.rights_unknown = true,
            ArtVariant::ExposedJoint => f.exposed_joint = true,
        }
        f
    }
}

/// Bộ tranh thử đi kèm `fixture` (`--with-art`): T03 (Lan, Minh, hộp) và T02 (Lan).
#[derive(Debug, Clone, PartialEq)]
pub struct FixtureArt {
    pub variant: Option<ArtVariant>,
}

/// Yêu cầu `drawing-request`.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingRequestRequest {
    pub take: DocRef,
    pub scene: Option<String>,
    pub shot: Option<String>,
    pub frames: FrameSelection,
    pub size: Option<(u32, u32)>,
    pub purpose: RenderPurpose,
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportRequest {
    /// Thư mục bộ tranh (tương đối thì tính từ thư mục dự án).
    pub set: PathBuf,
    pub dry_run: bool,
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

fn value_of<T: serde::Serialize>(v: &T) -> Res<Value> {
    serde_json::to_value(v).map_err(|e| {
        Failure::blocked(Issue::block(codes::IO_ERROR, format!("Không tuần tự hóa được JSON: {e}")))
    })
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
    // Tranh theo chủ: số tranh theo vùng và theo góc, số đã duyệt, số bản nháp (M2 bước II).
    let mut art: BTreeMap<String, Value> = BTreeMap::new();
    let mut owners: Vec<String> = lib.drawings.iter().map(|d| d.owner.to_string()).collect();
    owners.extend(l.bundle.drafts.iter().map(|d| d.owner.to_string()));
    owners.sort();
    owners.dedup();
    for owner in owners {
        let mut regions: BTreeMap<&str, u32> = BTreeMap::new();
        let mut views: BTreeMap<&str, u32> = BTreeMap::new();
        let mut approved = 0;
        let mut correctives = 0;
        let mine: Vec<_> = lib.drawings.iter().filter(|d| d.owner.to_string() == owner).collect();
        for d in &mine {
            *regions.entry(d.region.as_str()).or_default() += 1;
            *views.entry(d.view.as_str()).or_default() += 1;
            approved += u32::from(d.approval == Approval::Approved);
            correctives += d.correctives.len();
        }
        let drafts = l.bundle.drafts.iter().filter(|d| d.owner.to_string() == owner).count();
        art.insert(
            owner,
            json!({
                "drawings": mine.len(),
                "approved": approved,
                "correctives": correctives,
                "regions": regions,
                "views": views,
                "drafts": drafts,
            }),
        );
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
            "art": art,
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
    validate_for(dir, None)
}

/// Như [`validate`]; `purpose = Some(commercial_film)` (`--purpose export`) chạy thêm cổng quyền
/// `RIGHTS_PURPOSE` (quyền `no`/`unknown` hoặc tài sản chưa duyệt đều chặn).
pub fn validate_for(dir: &Path, purpose: Option<RightPurpose>) -> Res<Outcome> {
    require_dir(dir)?;
    let report = HybridStore::new(dir).check_report_for(purpose);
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

// =============================================================================================
// drawing-request

/// Chọn tranh theo góc/tư thế/nắm trên các khung yêu cầu và xuất phiếu yêu cầu vẽ cho các dải
/// `NEED_DRAWING`. Trễ cần lịch sử từ đầu shot, nên lời giải và kế hoạch bắt đầu ở đầu shot chứa
/// khung đầu; đầu ra chỉ giữ các khung yêu cầu. Thư mục `requests/` được dựng lại mỗi lần chạy.
pub fn drawing_request(dir: &Path, req: &DrawingRequestRequest) -> Res<Outcome> {
    if let Some((w, h)) = req.size {
        diagram::check_size(w, h).map_err(|m| Failure::usage(cli_codes::USAGE, m))?;
    }
    let l = load(dir)?;
    let (_, take) = find_take(&l, &req.take)?;
    let (scene, shots) = pick_scene(&l, &req.take, req.scene.as_deref(), req.shot.as_deref())?;
    let out = match &req.out {
        Some(o) => o.clone(),
        None => dir
            .join(CACHE_DIR)
            .join("requests")
            .join(segment("take", &take.doc_ref().to_string())?)
            .join(segment("cảnh", &scene.scene_id)?),
    };
    let out = ensure_work_path(dir, &out)?;
    let span = shots_span(take, scene, &shots)?;
    let what = match &req.shot {
        Some(s) => format!("shot {s}"),
        None => format!("cảnh {}", scene.scene_id),
    };
    let frames = select_frames(take, span, &what, &req.frames)?;
    let fps = take.fps;
    let start = plan_start_frame(&shots, fps, frames[0]).max(span.0);
    let last = frames[frames.len() - 1];
    let solved: Vec<i64> = (start..=last).collect();
    let sol = solve_frames(&l, take, &solved, true)?;
    let lib: &Library = &l.bundle.library;
    let opts = project_options(req.size);
    let projected = project_shots(lib, take, &sol, &shots, &opts).map_err(Failure::blocked)?;
    let select = SelectOptions {
        purpose: req.purpose,
    };
    let (full, raw) = plan_view_raw(lib, take, &shots, &projected, None, &select);
    let plan: ViewPlan = full.restricted(&frames, fps, &raw);
    let requests = build_requests(lib, take, &plan.needs);

    let mut report = static_report(&l);
    let static_blocking = report.issues.iter().any(|i| i.severity == Severity::Block);
    let plan_checks = record_plan(&mut report, &plan);

    // Phiếu: hợp đồng snake_case + dạng runtime + mốc của các khung đại diện + sơ đồ.
    let req_root = out.join("requests");
    if req_root.exists() {
        std::fs::remove_dir_all(&req_root).map_err(|e| {
            Failure::blocked(
                Issue::block(codes::IO_ERROR, format!("Không xóa được phiếu cũ: {e}"))
                    .evidence(shown(dir, &req_root)),
            )
        })?;
    }
    let (w, h) = req.size.unwrap_or(diagram::DEFAULT_SIZE);
    let dopts = diagram::DiagramOptions {
        width: w,
        height: h,
        labels: true,
    };
    let mut index = Vec::new();
    for r in &requests {
        let contract = DrawingRequestContract::from_request(r, fps)
            .map_err(|mut e| Failure::blocked(e.remove(0)))?;
        let rdir = req_root.join(segment("phiếu", &r.id)?);
        let contract_path = rdir.join("request.json");
        let runtime_path = rdir.join("request.runtime.json");
        let landmarks_path = rdir.join("landmarks.json");
        write_json(&contract_path, &value_of(&contract)?)?;
        write_json(&runtime_path, &value_of(r)?)?;
        let shown_frames: Vec<&ShotFrame> = projected
            .iter()
            .filter(|f| r.frames.contains(&f.frame))
            .collect();
        write_json(
            &landmarks_path,
            &json!({
                "take": take.doc_ref().to_string(),
                "scene": scene.scene_id,
                "request": r.id,
                "frames": shown_frames,
            }),
        )?;
        let mut pngs = Vec::new();
        for f in &shown_frames {
            let bytes = diagram::diagram_png(f, &dopts)
                .map_err(|m| Failure::blocked(Issue::block(codes::IO_ERROR, m)))?;
            let path = rdir.join(format!("frame-{:04}.png", f.frame));
            write_atomic(&path, &bytes).map_err(Failure::blocked)?;
            pngs.push(shown(dir, &path));
        }
        index.push(json!({
            "id": r.id,
            "owner": r.character.to_string(),
            "span": contract.span,
            "view": r.view,
            "frames": r.frames,
            "dir": shown(dir, &rdir),
            "request": shown(dir, &contract_path),
            "runtime": shown(dir, &runtime_path),
            "landmarks": shown(dir, &landmarks_path),
            "pngs": pngs,
        }));
    }
    let index_path = out.join("index.json");
    write_json(
        &index_path,
        &json!({
            "take": take.doc_ref().to_string(),
            "scene": scene.scene_id,
            "purpose": req.purpose.as_str(),
            "requests": index,
        }),
    )?;
    let plan_path = out.join("plan.json");
    write_json(&plan_path, &value_of(&plan)?)?;
    let report_path = out.join("report.json");
    let metrics: Vec<Value> = plan_checks
        .iter()
        .flat_map(|c| c.metrics.iter().map(move |m| (c.name, m)))
        .map(|(name, m)| {
            let mut v = metric_json(m);
            if let Value::Object(o) = &mut v {
                o.insert("check".into(), json!(name));
            }
            v
        })
        .collect();
    write_json(&report_path, &report_json(&report, json!(metrics)))?;
    let status = if requests.is_empty() {
        json!(report.badge())
    } else {
        json!("NEED_DRAWING")
    };
    Ok(Outcome {
        exit: if static_blocking { EXIT_BLOCKED } else { EXIT_OK },
        json: json!({
            "status": status,
            "take": take.doc_ref().to_string(),
            "scene": scene.scene_id,
            "shots": shots.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            "purpose": req.purpose.as_str(),
            "frames": {"first": frames[0], "last": last, "count": frames.len(), "solvedFrom": start},
            "requests": index,
            "needCount": plan.needs.len(),
            "outputs": {
                "dir": shown(dir, &out),
                "index": shown(dir, &index_path),
                "plan": shown(dir, &plan_path),
                "report": shown(dir, &report_path),
            },
            "metrics": metrics,
            "summary": report.summary(),
            "checks": report.checks,
            "issues": report.issues,
        }),
    })
}

// =============================================================================================
// render

/// Yêu cầu `render` (hình cuối).
#[derive(Debug, Clone, PartialEq)]
pub struct RenderRequest {
    pub take: DocRef,
    pub scene: Option<String>,
    pub shot: Option<String>,
    pub frames: FrameSelection,
    pub size: (u32, u32),
    pub purpose: RenderPurpose,
    pub outputs: final_render::Outputs,
    pub sheet: bool,
    pub out: Option<PathBuf>,
    /// In thời gian chạy (mili giây) vào JSON trả về (không bao giờ vào tệp).
    pub timing: bool,
    /// Bỏ qua cache khung (vẫn ghi cache mới).
    pub no_cache: bool,
}

/// Lược đồ của `render.json`.
pub const RENDER_SCHEMA: &str = "studio-hybrid/render@1";

/// Phiên bản logic đo của bộ dựng (đi vào khóa cache cùng `FINAL_RENDER_VERSION`): tăng mỗi khi
/// phép đo trên điểm ảnh đổi, để sự kiện cũ trong cache không che phát hiện mới. `@3`: thêm
/// `FILL_EDGE_UNINKED` (mép tô không nét) và `HAND_AXIS_MISMATCH` (góc cổ tay trên hình).
pub const RENDER_CHECK_LOGIC: &str = "render-checks@3";

/// Khóa cache của một khung: digest của phiên bản bộ dựng + logic đo, khung đã chiếu, kế hoạch
/// khung, hướng của các khung xương suy biến đã dùng (phụ thuộc cả chuỗi khung trước trong shot),
/// luật thứ tự lớp của shot và digest nội dung của mọi tranh + phong cách mà khung dùng.
fn frame_cache_key(
    lib: &Library,
    frame: &ShotFrame,
    plan: &studio_hybrid::art::plan::PlanFrame,
    posed: &studio_hybrid::art::posed::PosedFrame,
    shot: Option<&HybridShot>,
    memo: &mut BTreeMap<String, (Value, Option<(String, Value)>)>,
) -> Res<String> {
    let mut drawings = Vec::new();
    let mut styles = BTreeMap::new();
    for r in &plan.regions {
        let Some(id) = &r.drawing else {
            continue;
        };
        if !memo.contains_key(id) {
            let Some(d) = studio_hybrid::art::posed::drawing_of(lib, id) else {
                continue;
            };
            let dg = canon::digest_of(d).map_err(|e| Failure::blocked(e.to_issue()))?;
            let st = match lib.style(&d.style) {
                Some(st) => Some((
                    d.style.to_string(),
                    json!(canon::digest_of(st).map_err(|e| Failure::blocked(e.to_issue()))?),
                )),
                None => None,
            };
            memo.insert(id.clone(), (json!(dg), st));
        }
        let (dg, st) = &memo[id];
        drawings.push(json!([id, dg]));
        if let Some((name, sg)) = st {
            styles.insert(name.clone(), sg.clone());
        }
    }
    // Chỗ giữ NEED_DRAWING vẽ theo khung của một tranh bất kỳ cùng vùng: khóa gồm cả danh sách
    // mọi tranh của thư viện.
    let all: Vec<String> = lib.drawings.iter().map(|d| d.doc_ref().to_string()).collect();
    let library = canon::digest_of(&all).map_err(|e| Failure::blocked(e.to_issue()))?;
    let degenerate: Vec<Value> = posed
        .regions
        .iter()
        .flat_map(|r| {
            r.pose
                .frames
                .iter()
                .filter(|m| m.degenerate)
                .map(move |m| json!([r.entity, r.region, m.bone, m.image_u]))
        })
        .collect();
    let key = json!({
        "version": final_render::FINAL_RENDER_VERSION,
        "logic": RENDER_CHECK_LOGIC,
        "frame": value_of(frame)?,
        "degenerate": degenerate,
        "layerOrder": shot.map(|s| value_of(&s.layer_order)).transpose()?,
        "plan": value_of(plan)?,
        "drawings": drawings,
        "styles": styles,
        "library": library,
    });
    let bytes = canon::canonical_bytes(&key).map_err(|e| Failure::blocked(e.to_issue()))?;
    Ok(canon::digest_bytes(&bytes).as_str().to_string())
}

/// Tên tệp mọi ảnh trong cache khung (luôn đủ năm ảnh).
const CACHE_FILES: [&str; 5] = ["final.png", "ink.png", "alpha.png", "region.png", "depth.png"];

/// Đọc một khung từ cache: `(tệp → byte, sự kiện đo)`; `None` nếu thiếu hay hỏng.
/// Ảnh (tên tệp → byte) và sự kiện đo của một khung trong cache.
type CachedFrame = (BTreeMap<String, Vec<u8>>, Vec<final_render::PixelEvent>);

/// Tệp digest của một khung trong cache: SHA-256 của `events.json` và của từng ảnh, đúng byte
/// trên đĩa.
const CACHE_DIGESTS: &str = "digests.json";

/// Đọc một khung từ cache. Mọi tệp (`events.json` và ảnh) được so digest SHA-256 trong
/// [`CACHE_DIGESTS`] TRƯỚC khi dùng; lệch bất kỳ digest nào (cache bị sửa hay hỏng) → coi như
/// trượt cache và dựng lại (review M2, đối kháng C7).
fn read_frame_cache(dir: &Path) -> Option<CachedFrame> {
    let dg: Value = serde_json::from_slice(&std::fs::read(dir.join(CACHE_DIGESTS)).ok()?).ok()?;
    let dg = dg.as_object()?;
    let read = |name: &str| -> Option<Vec<u8>> {
        let bytes = std::fs::read(dir.join(name)).ok()?;
        (dg.get(name)?.as_str()? == canon::digest_bytes(&bytes).as_str()).then_some(bytes)
    };
    let v: Value = serde_json::from_slice(&read("events.json")?).ok()?;
    let events = v
        .get("events")?
        .as_array()?
        .iter()
        .map(final_render::PixelEvent::from_json)
        .collect::<Option<Vec<_>>>()?;
    let mut files = BTreeMap::new();
    for f in CACHE_FILES {
        files.insert(f.to_string(), read(f)?);
    }
    Some((files, events))
}

/// `FrameImages` (chỉ màu) dựng lại từ `final.png` để làm bảng xem.
fn images_from_final(frame: i64, shot: &str, bytes: &[u8]) -> Res<final_render::FrameImages> {
    let img = studio_hybrid::art::png::decode_rgba8(bytes).map_err(Failure::blocked)?;
    let n = img.width as usize * img.height as usize;
    let mut color = Vec::with_capacity(n);
    for px in img.data.chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        color.push([
            px[0] as f32 / 255.0 * a,
            px[1] as f32 / 255.0 * a,
            px[2] as f32 / 255.0 * a,
            a,
        ]);
    }
    Ok(final_render::FrameImages {
        frame,
        shot: shot.to_string(),
        width: img.width,
        height: img.height,
        color,
        ink: Vec::new(),
        region: Vec::new(),
        depth: Vec::new(),
    })
}

/// Từ chối xóa `out` nếu nó không phải đầu ra dựng cũ: thư mục dành riêng của `cache/hybrid/`
/// (bộ tranh, cache khung, lời giải, phiếu…), hoặc thư mục không rỗng thiếu `render.json` lược đồ
/// [`RENDER_SCHEMA`].
fn refuse_out_dir(dir: &Path, out: &Path) -> Res<()> {
    let refuse = |why: &str| {
        Err(Failure::usage(
            cli_codes::USAGE,
            format!("--out không được trỏ vào {why}; không xóa gì"),
        )
        .with(|i| i.evidence(shown(dir, out))))
    };
    let root = dir.join(CACHE_DIR);
    let reserved = ["artset", "render-cache", "solve", "requests", "preview", "render"];
    if out == root || reserved.iter().any(|r| out == root.join(r)) {
        return refuse("thư mục dành riêng của cache/hybrid");
    }
    if !out.is_dir() {
        return refuse("một tệp");
    }
    let empty = std::fs::read_dir(out).map(|mut d| d.next().is_none()).unwrap_or(false);
    let is_render = std::fs::read_to_string(out.join("render.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v.get("schema").and_then(Value::as_str) == Some(RENDER_SCHEMA));
    if !(empty || is_render) {
        return refuse("thư mục không phải đầu ra dựng cũ (thiếu render.json render@1)");
    }
    Ok(())
}

/// Ghi tệp dẫn xuất (ảnh dựng, cache khung) bằng tệp tạm + đổi tên, KHÔNG `fsync`: dữ liệu dựng lại
/// được từ dự án nên không cần bền vững khi mất điện, còn `fsync` từng tệp trên macOS (F_FULLFSYNC)
/// tốn ~20 ms/tệp — đo được ~5 s cho 48 khung × 5 lớp.
fn write_derived(path: &Path, bytes: &[u8]) -> Result<(), Issue> {
    let fail = |e: std::io::Error| {
        Issue::block(codes::IO_ERROR, format!("Không ghi được tệp dẫn xuất: {e}"))
            .evidence(path.display().to_string())
    };
    let parent = path.parent().ok_or_else(|| {
        Issue::block(codes::IO_ERROR, "Đường dẫn ghi không có thư mục cha")
            .evidence(path.display().to_string())
    })?;
    std::fs::create_dir_all(parent).map_err(fail)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("tep");
    let tmp = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

/// Dựng hình cuối: giải take (từ đầu shot chứa khung đầu, để trễ chọn tranh đúng), chiếu, chọn
/// tranh, biến dạng, ghép lớp, xuất `final/ink/alpha/region/depth` và chạy các phép kiểm trên hình
/// cuối. Ghi dưới `cache/hybrid/render/<take>/<cảnh>/<shot|all>/<W>x<H>-<mục đích>/`; ảnh từng khung
/// được cache theo nội dung ở `cache/hybrid/render-cache/<khóa>/`. Báo cáo tĩnh có lỗi chặn → từ
/// chối (mã thoát 2, không ghi gì). Lỗi chặn của hình cuối → mã thoát 2 nhưng ảnh vẫn được ghi để
/// xem. Tệp ghi ra không chứa thời gian chạy nên hai lần chạy cho cùng byte.
pub fn render(dir: &Path, req: &RenderRequest) -> Res<Outcome> {
    let started = std::time::Instant::now();
    diagram::check_size(req.size.0, req.size.1).map_err(|m| Failure::usage(cli_codes::USAGE, m))?;
    let l = load(dir)?;
    let (_, take) = find_take(&l, &req.take)?;
    let (scene, shots) = pick_scene(&l, &req.take, req.scene.as_deref(), req.shot.as_deref())?;
    let (w, h) = req.size;
    let out = match &req.out {
        Some(o) => o.clone(),
        None => dir
            .join(CACHE_DIR)
            .join("render")
            .join(segment("take", &take.doc_ref().to_string())?)
            .join(segment("cảnh", &scene.scene_id)?)
            .join(match req.shot.as_deref() {
                Some(shot) => segment("shot", shot)?,
                None => "all",
            })
            .join(format!("{w}x{h}-{}", req.purpose.as_str())),
    };
    let out = ensure_work_path(dir, &out)?;
    let cache_root = ensure_work_path(dir, &dir.join(CACHE_DIR).join("render-cache"))?;
    let span = shots_span(take, scene, &shots)?;
    let what = match &req.shot {
        Some(s) => format!("shot {s}"),
        None => format!("cảnh {}", scene.scene_id),
    };
    let frames = select_frames(take, span, &what, &req.frames)?;
    let fps = take.fps;
    // Dựng để xuất chạy cổng quyền RIGHTS_PURPOSE như `validate --purpose export` (review M2, m2):
    // quyền chưa rõ hay tài sản chưa duyệt là lỗi quyền, không phải "thiếu tranh".
    let mut report = match req.purpose {
        RenderPurpose::Export => l.store.check_report_for(Some(RightPurpose::CommercialFilm)),
        RenderPurpose::Preview => static_report(&l),
    };
    if report.has_blocking() {
        return Ok(Outcome {
            exit: EXIT_BLOCKED,
            json: json!({
                "status": report.badge(),
                "refused": "Báo cáo tĩnh có lỗi chặn; không dựng hình cuối",
                "take": take.doc_ref().to_string(),
                "scene": scene.scene_id,
                "summary": report.summary(),
                "issues": report.issues,
            }),
        });
    }
    let start = plan_start_frame(&shots, fps, frames[0]).max(span.0);
    let last = frames[frames.len() - 1];
    let solved: Vec<i64> = (start..=last).collect();
    let sol = solve_frames(&l, take, &solved, true)?;
    let lib: &Library = &l.bundle.library;
    let projected = project_shots(lib, take, &sol, &shots, &project_options(Some(req.size)))
        .map_err(Failure::blocked)?;
    // Hình cuối kết hợp E04–E06: kiểm của lời giải và của phép chiếu vào cùng báo cáo, nên badge
    // của lần dựng gồm cả hình học (review M2, đặc tả M1).
    let geometry = record_solution(&mut report, lib, take, &sol, &CheckConfig::default());
    let camera = record_projection(&mut report, take, &shots, &projected);
    let select = SelectOptions {
        purpose: req.purpose,
    };
    let (full, raw) = plan_view_raw(lib, take, &shots, &projected, None, &select);
    let plan: ViewPlan = full.restricted(&frames, fps, &raw);
    let plan_checks = record_plan(&mut report, &plan);

    // Khung được dựng: đúng các khung yêu cầu, theo thứ tự.
    let mut items: Vec<(&ShotFrame, &studio_hybrid::art::plan::PlanFrame)> = Vec::new();
    for f in &frames {
        if let (Some(sf), Some(pf)) = (projected.iter().find(|x| x.frame == *f), plan.frame(*f)) {
            items.push((sf, pf));
        }
    }
    let ids: std::collections::BTreeSet<String> = items
        .iter()
        .flat_map(|(_, p)| p.regions.iter().filter_map(|r| r.drawing.clone()))
        .collect();
    let store = &l.store;
    let legend = final_render::Legend::of(lib, take);
    // Khung từ đầu shot tới trước khung yêu cầu đầu: đặt trước (không đo) để tư thế suy biến và
    // rung nét của đoạn con trùng lần dựng cả take.
    let mut warmup: Vec<(&ShotFrame, &studio_hybrid::art::plan::PlanFrame)> = Vec::new();
    if let Some((first, _)) = items.first() {
        for f in start..first.frame {
            if let (Some(sf), Some(pf)) =
                (projected.iter().find(|x| x.frame == f), full.frame(f))
            {
                if sf.shot == first.shot {
                    warmup.push((sf, pf));
                }
            }
        }
    }
    let ids: std::collections::BTreeSet<String> = ids
        .into_iter()
        .chain(
            warmup
                .iter()
                .flat_map(|(_, p)| p.regions.iter().filter_map(|r| r.drawing.clone())),
        )
        .collect();
    let art = final_render::prepare_art(lib, &ids, &|d| store.get_object(d));
    let (posed, mut ledger) = final_render::pose_frames_from(lib, take, &warmup, &items, &art);
    // Tranh không dựng sẵn được (thiếu lưới, PNG hỏng) là lỗi biến dạng ở khung đầu.
    for i in &art.issues {
        ledger.finding(
            studio_hybrid::validate::checks::DEFORMATION,
            frames[0],
            1.0,
            i.clone(),
        );
    }
    let posed_at = std::time::Instant::now();

    // Cache khung.
    let mut keys = Vec::with_capacity(items.len());
    let mut memo = BTreeMap::new();
    for (i, (f, p)) in items.iter().enumerate() {
        let shot = shots.iter().find(|s| s.id == f.shot);
        keys.push(frame_cache_key(lib, f, p, &posed[i], shot, &mut memo)?);
    }
    let mut cached: Vec<Option<CachedFrame>> = keys
        .iter()
        .map(|k| {
            if req.no_cache {
                None
            } else {
                read_frame_cache(&cache_root.join(k))
            }
        })
        .collect();
    let todo: Vec<usize> = (0..items.len()).filter(|i| cached[*i].is_none()).collect();
    let work: Vec<_> = todo
        .iter()
        .map(|i| (items[*i].0, items[*i].1, &posed[*i]))
        .collect();
    let rendered = final_render::render_many(
        lib,
        take,
        &shots,
        &work,
        &art,
        &legend,
        final_render::default_threads(),
    );
    for (k, (img, events)) in todo.iter().zip(rendered) {
        let encoded = img.encode(final_render::Outputs::ALL).map_err(Failure::blocked)?;
        let cdir = cache_root.join(&keys[*k]);
        let mut files = BTreeMap::new();
        for (name, bytes) in encoded {
            write_derived(&cdir.join(&name), &bytes).map_err(Failure::blocked)?;
            files.insert(name, bytes);
        }
        let ev: Vec<Value> = events.iter().map(final_render::PixelEvent::to_json).collect();
        let mut text = serde_json::to_string_pretty(&json!({"frame": img.frame, "events": ev}))
            .unwrap_or_else(|_| "null".to_string());
        text.push('\n');
        // events.json ghi trước, digests.json ghi SAU CÙNG: khung chỉ được coi là có trong cache
        // khi mọi tệp đã ghi xong và khớp digest.
        write_derived(&cdir.join("events.json"), text.as_bytes()).map_err(Failure::blocked)?;
        let mut digests = Map::new();
        digests.insert(
            "events.json".into(),
            json!(canon::digest_bytes(text.as_bytes()).as_str()),
        );
        for (name, bytes) in &files {
            digests.insert(name.clone(), json!(canon::digest_bytes(bytes).as_str()));
        }
        write_json(&cdir.join(CACHE_DIGESTS), &Value::Object(digests))?;
        cached[*k] = Some((files, events));
    }
    let rendered_at = std::time::Instant::now();

    // Ghi đầu ra: thư mục khung được dựng lại mỗi lần. Chỉ xóa thư mục là đầu ra dựng cũ (có
    // `render.json` lược đồ render@1) hoặc rỗng; không bao giờ xóa thư mục dành riêng của
    // `cache/hybrid/` (review M2, đúng đắn 11).
    if out.exists() {
        refuse_out_dir(dir, &out)?;
        std::fs::remove_dir_all(&out).map_err(|e| {
            Failure::blocked(
                Issue::block(codes::IO_ERROR, format!("Không xóa được đầu ra cũ: {e}"))
                    .evidence(shown(dir, &out)),
            )
        })?;
    }
    let wanted: Vec<String> = req.outputs.names().iter().map(|n| format!("{n}.png")).collect();
    let mut frame_index = Vec::new();
    for (i, (f, _)) in items.iter().enumerate() {
        let Some((files, events)) = &cached[i] else {
            continue;
        };
        final_render::apply_events(&mut ledger, f.frame, events);
        let fdir = out.join(format!("frame-{:04}", f.frame));
        let mut written = Map::new();
        for name in &wanted {
            if let Some(bytes) = files.get(name) {
                let path = fdir.join(name);
                write_derived(&path, bytes).map_err(Failure::blocked)?;
                written.insert(name.trim_end_matches(".png").to_string(), json!(shown(dir, &path)));
            }
        }
        frame_index.push(json!({"frame": f.frame, "shot": f.shot, "files": written}));
    }
    let results = studio_hybrid::art::check::render_results(&ledger, fps);
    studio_hybrid::art::check::record_render(&mut report, &results);

    // Bảng xem: luôn dựng từ `final.png` đã mã hóa (8 bit) để trúng hay trượt cache cho cùng byte.
    let mut sheets = Map::new();
    if req.sheet && !items.is_empty() {
        let mut imgs = Vec::new();
        for (i, (f, _)) in items.iter().enumerate() {
            let bytes = cached[i]
                .as_ref()
                .and_then(|(files, _)| files.get("final.png"))
                .ok_or_else(|| {
                    Failure::blocked(Issue::block(codes::IO_ERROR, "Thiếu final.png trong cache"))
                })?;
            imgs.push(images_from_final(f.frame, &f.shot, bytes)?);
        }
        let refs: Vec<&final_render::FrameImages> = imgs.iter().collect();
        let cols = final_render::sheet_columns(refs.len());
        for (name, k, bg) in [
            ("sheet-light.png", 2, final_render::SheetBackground::Light),
            ("sheet-dark.png", 2, final_render::SheetBackground::Dark),
            ("sheet-25.png", 4, final_render::SheetBackground::Checker),
        ] {
            let img = final_render::sheet(&refs, k, cols, bg).map_err(Failure::blocked)?;
            let bytes =
                studio_hybrid::art::png::encode_rgba8(&img, true).map_err(Failure::blocked)?;
            let path = out.join(name);
            write_derived(&path, &bytes).map_err(Failure::blocked)?;
            sheets.insert(name.trim_end_matches(".png").to_string(), json!(shown(dir, &path)));
        }
    }

    // Tệp chỉ mục, kế hoạch, chú giải, báo cáo.
    let legend_path = out.join("regions.json");
    write_json(&legend_path, &legend.to_json())?;
    let plan_path = out.join("plan.json");
    write_json(&plan_path, &value_of(&plan)?)?;
    let mut metrics: Vec<Value> = Vec::new();
    for c in geometry
        .results
        .iter()
        .chain(camera.results.iter())
        .chain(plan_checks.iter())
        .chain(results.iter())
    {
        for m in &c.metrics {
            let mut v = metric_json(m);
            if let Value::Object(o) = &mut v {
                o.insert("check".into(), json!(c.name));
            }
            metrics.push(v);
        }
    }
    let report_path = out.join("report.json");
    write_json(&report_path, &report_json(&report, json!(metrics)))?;
    let needs: Vec<Value> = plan
        .needs
        .iter()
        .map(|n| json!({"frame": n.frame, "shot": n.shot, "entity": n.entity, "region": n.region, "kind": n.kind}))
        .collect();
    let checks_json: Vec<Value> = results
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "status": c.status,
                "detail": c.detail,
                "metrics": c.metrics.iter().map(metric_json).collect::<Vec<_>>(),
                "issues": c.issues.len(),
            })
        })
        .collect();
    let index = json!({
        "schema": RENDER_SCHEMA,
        "renderer": final_render::FINAL_RENDER_VERSION,
        "take": take.doc_ref().to_string(),
        "scene": scene.scene_id,
        "shots": shots.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
        "purpose": req.purpose.as_str(),
        "size": [w, h],
        "layers": req.outputs.names(),
        "depthEncoding": "depth.png: xám 16 bit, milimét độ sâu camera, 0 = không có dữ liệu",
        "frames": frame_index,
        "sheets": sheets,
        "needs": needs,
        "note": studio_hybrid::fixture::art::TEST_ART_NOTE,
    });
    let index_path = out.join("render.json");
    write_json(&index_path, &index)?;
    let blocking = report.has_blocking();
    // NEED_DRAWING chỉ khi lỗi chặn duy nhất là thiếu tranh (cùng quy tắc VIEW_DOMAIN_COVERAGE);
    // có lỗi chặn khác thì FAILED thắng (review M2, đặc tả M2).
    let need_codes = [codes::NEED_DRAWING, codes::MIRROR_FORBIDDEN];
    let other_blockers: Vec<&Issue> = report
        .issues
        .iter()
        .filter(|i| i.severity == Severity::Block && !need_codes.contains(&i.code.as_str()))
        .collect();
    let status = if !plan.needs.is_empty() && other_blockers.is_empty() {
        json!("NEED_DRAWING")
    } else {
        json!(report.badge())
    };
    let mut doc = json!({
        "status": status,
        "take": take.doc_ref().to_string(),
        "scene": scene.scene_id,
        "shots": shots.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
        "purpose": req.purpose.as_str(),
        "size": [w, h],
        "layers": req.outputs.names(),
        "frames": {"first": frames[0], "last": last, "count": items.len(), "solvedFrom": start},
        "outputs": {
            "dir": shown(dir, &out),
            "index": shown(dir, &index_path),
            "plan": shown(dir, &plan_path),
            "regions": shown(dir, &legend_path),
            "report": shown(dir, &report_path),
            "frames": frame_index,
            "sheets": sheets,
        },
        "cache": {"hits": items.len() - todo.len(), "rendered": todo.len()},
        "needCount": plan.needs.len(),
        "renderChecks": checks_json,
        "summary": report.summary(),
        "checks": report.checks,
        "issues": report.issues,
    });
    let mut next = Vec::new();
    if !plan.needs.is_empty() {
        next.push(format!(
            "Thiếu tranh: chạy `hybrid drawing-request --take {} --scene {}` để ra phiếu yêu cầu vẽ",
            take.doc_ref(),
            scene.scene_id
        ));
    }
    if !other_blockers.is_empty() {
        let mut codes_seen: Vec<&str> = other_blockers.iter().map(|i| i.code.as_str()).collect();
        codes_seen.sort();
        codes_seen.dedup();
        next.push(format!(
            "Lỗi chặn khác thiếu tranh (phiếu yêu cầu vẽ KHÔNG sửa được): [{}]",
            codes_seen.join(", ")
        ));
    }
    if !next.is_empty() {
        doc["next"] = json!(next.join(" | "));
    }
    if req.timing {
        doc["timingMs"] = json!({
            "total": started.elapsed().as_millis() as u64,
            "solveProjectPlanPose": (posed_at - started).as_millis() as u64,
            "pixels": (rendered_at - posed_at).as_millis() as u64,
        });
    }
    Ok(Outcome {
        exit: if blocking { EXIT_BLOCKED } else { EXIT_OK },
        json: doc,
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
    fixture_with(dir, req, None)
}

/// Như [`fixture`]; với `art` (chỉ T03) nhân vật và hộp được khoác góc tranh + phong cách của bộ
/// tranh thử, bộ tranh được ghi ra `cache/hybrid/artset/<asset>/` như của họa sĩ rồi nhập bằng
/// CHÍNH đường nhập (`plan_import` + `apply_import`). Không có `art`: hành vi M1 giữ nguyên byte.
pub fn fixture_with(dir: &Path, req: &FixtureRequest, art: Option<&FixtureArt>) -> Res<Outcome> {
    if art.is_some() && req.case == FixtureCase::T01 {
        return Err(Failure::usage(
            cli_codes::USAGE,
            "--with-art chỉ dùng với --case t02 hoặc t03",
        ));
    }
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
    let wrong = |v: FixtureVariant, case: &str| {
        Err(Failure::usage(
            cli_codes::USAGE,
            format!("--variant {} không dùng với --case {case}", v.name()),
        ))
    };
    let (take, characters, props, style, mut scenes, project_key, title) = match req.case {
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
                FixtureVariant::HighCamera | FixtureVariant::QCamera => {}
                v @ (FixtureVariant::PoleFlip | FixtureVariant::BackCamera) => {
                    return wrong(v, "t03")
                }
            }
            let s = t03_with(&p, &opt).map_err(Failure::blocked)?;
            let mut shots = s.shots.clone();
            if let Some(s02) = shots.iter_mut().find(|s| s.id == "s02") {
                match req.variant {
                    FixtureVariant::HighCamera => raise_camera(s02, 60.0),
                    FixtureVariant::QCamera => orbit_camera(s02, 30.0, 15.0),
                    _ => {}
                }
            }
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
                vec![("handoff".to_string(), shots)],
                "handoff",
                format!("Trao hộp ({})", p.name),
            )
        }
        FixtureCase::T02 => {
            let mut opt = ElbowOptions::default();
            match req.variant {
                FixtureVariant::Clean => {}
                FixtureVariant::PoleFlip => opt.pole_flip = true,
                FixtureVariant::BackCamera => opt.back_camera = true,
                v => return wrong(v, "t02"),
            }
            let s = t02_with(&p, &opt).map_err(Failure::blocked)?;
            (
                s.take,
                s.characters,
                Vec::new(),
                s.style,
                s.scenes.into_iter().map(|(id, shot)| (id, vec![shot])).collect(),
                "elbow",
                format!("Khuỷu gập sâu ({})", p.name),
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
                FixtureVariant::HighCamera | FixtureVariant::QCamera => {
                    return bad_variant("high-camera/q-camera chỉ dùng với --case t03")
                }
                v @ (FixtureVariant::PoleFlip | FixtureVariant::BackCamera) => {
                    return wrong(v, "t01")
                }
            }
            let s = t01_with(&p, &opt).map_err(Failure::blocked)?;
            (
                s.take,
                s.characters,
                Vec::new(),
                s.style,
                vec![("walk".to_string(), s.shots)],
                "walk",
                format!("Đi tới và lùi ({})", p.name),
            )
        }
    };
    for (scene_id, shots) in &mut scenes {
        for shot in shots {
            shot.note = format!("fixture {scene_id}");
        }
    }
    let look = ArtLook::of(&p);
    let characters: Vec<Character> = characters
        .into_iter()
        .map(prepare_character)
        .map(|c| match art {
            None => c,
            Some(_) => {
                let side = if c.id == "minh" {
                    BodySide::Left
                } else {
                    BodySide::Right
                };
                dress_character(&c, side, look)
            }
        })
        .collect();
    let props: Vec<_> = match art {
        None => props,
        Some(_) => props.iter().map(|pr| dress_prop(pr, look)).collect(),
    };
    let store = HybridStore::new(dir);
    let mut manifest = HybridManifest::new(V5Link {
        project_id: format!("hybrid-{}-{}", project_key, p.name),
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
    for (scene_id, shots) in &scenes {
        manifest.scenes.push(HybridScene {
            scene_id: scene_id.clone(),
            take: take_pin.clone(),
            take_range: take.range,
            shots: shots.clone(),
            beats: Vec::new(),
            approval: Approval::Draft,
            v5_scene_digest: None,
            approved_by: None,
        });
    }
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
        scenes: scenes
            .iter()
            .map(|(scene_id, _)| studio_core::Scene {
                id: scene_id.clone(),
                name: format!("Cảnh hybrid {scene_id}"),
                duration: seconds,
                note: Some("Cảnh v5 giữ chỗ cho cảnh hybrid; dữ liệu ở hybrid/project.json".into()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let bytes = serde_json::to_vec_pretty(&project).map_err(|e| {
        Failure::blocked(Issue::block(codes::IO_ERROR, format!("Không tuần tự hóa được v5: {e}")))
    })?;
    write_atomic(&v5_path, &bytes).map_err(Failure::blocked)?;
    let span = frame_span(&take, take.range)?;
    let art_json = match art {
        None => None,
        Some(a) => Some(fixture_art(dir, &store, &p, &characters, &props, a)?),
    };
    let mut doc = json!({
            "case": match req.case {
                FixtureCase::T01 => "t01",
                FixtureCase::T02 => "t02",
                FixtureCase::T03 => "t03",
            },
            "proportion": p.name,
            "variant": req.variant.name(),
            "take": take_pin.to_string(),
            "takeDigest": take_pin.digest,
            "scene": scenes[0].0,
            "scenes": scenes.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
            "frames": [span.0, span.1],
            "shots": scenes[0].1.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            "files": [V5_PROJECT_PATH, MANIFEST_PATH],
            "objects": manifest.library.groups().iter().map(|(_, p)| p.len()).sum::<usize>() + 1,
    });
    let mut exit = EXIT_OK;
    if let (Some((art_value, art_exit)), Value::Object(fields)) = (art_json, &mut doc) {
        exit = art_exit;
        fields.insert("art".into(), art_value);
    }
    Ok(Outcome { exit, json: doc })
}

/// Nâng camera (khóa đầu) của shot lên `elevation_deg` quanh điểm nhìn cách 5 m, giữ phương ngang.
fn raise_camera(shot: &mut HybridShot, elevation_deg: f64) {
    orbit_camera(shot, 0.0, elevation_deg);
}

/// Quay máy của shot quanh điểm nhìn (5 m trước máy): `yaw_deg` quanh trục đứng Z, rồi nâng
/// `elevation_deg` so với mặt ngang (giữ nguyên khoảng cách 5 m và phép chiếu).
fn orbit_camera(shot: &mut HybridShot, yaw_deg: f64, elevation_deg: f64) {
    use studio_hybrid::{Transform, Vec3};
    let Some(key) = shot.camera.keys.first_mut() else {
        return;
    };
    let t = key.transform.clone();
    let forward = t.rotation.rotate(Vec3::new(0.0, 0.0, -1.0));
    let target = t.translation + forward * 5.0;
    let flat = Vec3::new(-forward.x, -forward.y, 0.0)
        .normalized()
        .unwrap_or(Vec3::new(0.0, -1.0, 0.0));
    let (c, sn) = (yaw_deg.to_radians().cos(), yaw_deg.to_radians().sin());
    let flat = Vec3::new(c * flat.x - sn * flat.y, sn * flat.x + c * flat.y, 0.0);
    let e = elevation_deg.to_radians();
    let eye = target + (flat * e.cos() + Vec3::Z * e.sin()) * 5.0;
    if let Some(look) = Transform::look_at(eye, target, Vec3::Z) {
        key.transform = look;
    }
}

/// Thư mục bộ tranh thử của fixture (tương đối với dự án).
pub fn fixture_artset_dir(look: ArtLook) -> String {
    format!("{WORK_DIR}/artset/{}", look.asset_id())
}

/// Sinh, ghi và nhập bộ tranh thử của T03. Trả JSON tóm tắt và mã thoát (2 nếu nhập bị chặn).
fn fixture_art(
    dir: &Path,
    store: &HybridStore,
    p: &Proportions,
    characters: &[Character],
    props: &[studio_hybrid::model::Prop],
    art: &FixtureArt,
) -> Res<(Value, i32)> {
    let look = ArtLook::of(p);
    let faults = art.variant.map(ArtVariant::faults).unwrap_or_default();
    let cast: Vec<CastMember> = characters
        .iter()
        .map(|c| CastMember {
            character: c,
            camera_side: if c.id == "minh" {
                BodySide::Left
            } else {
                BodySide::Right
            },
        })
        .collect();
    let set = test_art(look, p, &cast, props.first(), &faults).map_err(Failure::blocked)?;
    let rel = fixture_artset_dir(look);
    let set_dir = dir.join(&rel);
    write_artset(&set, &set_dir).map_err(Failure::blocked)?;
    let (bundle, _) = store.load_bundle().map_err(Failure::blocked)?;
    let src = ArtSource::open(&set_dir).map_err(Failure::blocked)?;
    let (plan, report) = plan_import(&src, &bundle);
    let mut value = import_json(&report, plan.as_ref());
    let Some(plan) = plan else {
        value["set"] = json!(rel);
        return Ok((value, EXIT_BLOCKED));
    };
    let outcome = apply_import(store, bundle.manifest, &plan).map_err(Failure::blocked)?;
    value["set"] = json!(rel);
    value["variant"] = json!(art.variant.map_or("clean", ArtVariant::name));
    value["drawings"] = json!(plan.drawings.len());
    value["pinned"] = json!(outcome.pinned.iter().map(|(_, p)| p.to_string()).collect::<Vec<_>>());
    value["objectsWritten"] = json!(outcome.objects_written);
    value["note"] = json!(studio_hybrid::fixture::art::TEST_ART_NOTE);
    Ok((value, exit_of(&report)))
}

/// JSON của một lần lập kế hoạch nhập: trạng thái, tài sản, bản nháp và báo cáo.
fn import_json(report: &ValidationReport, plan: Option<&ImportPlan>) -> Value {
    json!({
        "status": report.badge(),
        "asset": plan.map(|p| p.asset.doc_ref().to_string()),
        "drafts": plan.map_or(Vec::new(), |p| p.drafts.iter().map(|d| d.doc_ref().to_string()).collect()),
        "summary": report.summary(),
        "checks": report.checks,
        "issues": report.issues,
    })
}

// =============================================================================================
// import-drawing

/// Nhập bộ tranh: chỉ ghi `hybrid/objects/` và `hybrid/project.json` (không bao giờ đụng
/// `project.json` v5). `--dry-run` không ghi gì. Lỗi chặn → mã thoát 2, manifest giữ nguyên.
pub fn import_drawing(dir: &Path, req: &ImportRequest) -> Res<Outcome> {
    let l = load(dir)?;
    let set_dir = if req.set.is_absolute() {
        req.set.clone()
    } else {
        dir.join(&req.set)
    };
    let src = ArtSource::open(&set_dir).map_err(|issue| Failure {
        exit: EXIT_USAGE,
        issue,
    })?;
    let (plan, report) = plan_import(&src, &l.bundle);
    let mut value = import_json(&report, plan.as_ref());
    value["dryRun"] = json!(req.dry_run);
    let Some(plan) = plan else {
        value["pinned"] = json!([]);
        value["unchanged"] = json!([]);
        value["objectsWritten"] = json!(0);
        return Ok(Outcome {
            exit: EXIT_BLOCKED,
            json: value,
        });
    };
    if req.dry_run {
        // Ghim sẽ thêm (so với manifest hiện tại), không ghi gì.
        let m = &l.bundle.manifest;
        let existing: Vec<&Pin> = m
            .library
            .groups()
            .iter()
            .flat_map(|(_, pins)| pins.iter())
            .chain(m.drafts.iter())
            .collect();
        let mut would = Vec::new();
        let mut unchanged = Vec::new();
        let mut docs: Vec<(DocRef, studio_hybrid::ids::Digest)> = Vec::new();
        let digest = |v: Result<studio_hybrid::ids::Digest, canon::CanonError>| {
            v.map_err(|e| Failure::blocked(e.to_issue()))
        };
        docs.push((plan.asset.doc_ref(), digest(canon::digest_of(&plan.asset))?));
        if let Some(st) = &plan.style {
            docs.push((st.doc_ref(), digest(canon::digest_of(st))?));
        }
        for d in &plan.drawings {
            docs.push((d.doc_ref(), digest(canon::digest_of(d))?));
        }
        for d in &plan.drafts {
            docs.push((d.doc_ref(), digest(canon::digest_of(d))?));
        }
        for (r, dg) in docs {
            if existing.iter().any(|p| p.matches(&r) && p.digest == dg) {
                unchanged.push(r.to_string());
            } else {
                would.push(r.to_string());
            }
        }
        value["pinned"] = json!(would);
        value["unchanged"] = json!(unchanged);
        value["objectsWritten"] = json!(0);
        return Ok(Outcome {
            exit: exit_of(&report),
            json: value,
        });
    }
    let outcome =
        apply_import(&l.store, l.bundle.manifest.clone(), &plan).map_err(Failure::blocked)?;
    value["pinned"] = json!(outcome.pinned.iter().map(|(_, p)| p.to_string()).collect::<Vec<_>>());
    value["unchanged"] = json!(outcome.unchanged.iter().map(|p| p.to_string()).collect::<Vec<_>>());
    value["objectsWritten"] = json!(outcome.objects_written);
    Ok(Outcome {
        exit: exit_of(&report),
        json: value,
    })
}

// =============================================================================================
// CLI

/// Các lệnh con.
pub const OPERATIONS: [&str; 15] = [
    "propose-patch",
    "diff",
    "apply",
    "revert",
    "revisions",
    "help",
    "inspect",
    "validate",
    "solve",
    "preview",
    "export-landmarks",
    "fixture",
    "import-drawing",
    "drawing-request",
    "render",
];

/// Tài liệu trợ giúp (cũng là một tài liệu JSON).
pub fn help() -> Value {
    let mut doc = json!({
        "usage": "studio-mcp --project <thư mục .studio> hybrid <lệnh> [tùy chọn]",
        "exitCodes": {"0": "không có lỗi chặn", "1": "dùng sai (cú pháp, take/shot/khoảng không tồn tại)", "2": "có lỗi chặn hoặc INFEASIBLE"},
        "frames": "Số khung của take. --range A:B là [A, B) nửa mở; --frames a,b,c là danh sách.",
        "out": "--out chỉ nhận đường dẫn tương đối với dự án nằm dưới cache/hybrid/ (hoặc đường dẫn tuyệt đối trỏ vào đó), không có `..`.",
        "commands": {
            "help": "In tài liệu này.",
            "inspect": "Đọc manifest: cảnh, take, shot, tài sản đã ghim, phiên bản, khoảng, trạng thái duyệt.",
            "validate": "[--purpose preview|export] Kiểm schema + ngữ nghĩa + liên kết v5; báo cáo từng phép kiểm. --purpose export chạy thêm cổng quyền RIGHTS_PURPOSE (commercial_film). Không ghi gì.",
            "solve": "--take <id@version> [--range A:B | --frames a,b] [--out <thư mục>] [--measure-supports]",
            "preview": "--take <id@version> [--scene <id>] [--shot <id>] [--range A:B | --frames a,b] [--size WxH (mặc định 960x540, tối đa 1920x1080)] [--no-frames] [--no-sheet] [--out <thư mục>]",
            "export-landmarks": "--take <id@version> [--scene <id>] [--shot <id>] [--frames a,b (mặc định 0,36,47,48,74,95 trong cảnh; không trúng thì khung đầu/giữa/cuối)] [--size WxH] [--out <tệp.json>]. Từ chối (mã thoát 2) khi báo cáo tĩnh có lỗi chặn.",
            "fixture": "--case t01|t02|t03 --proportion tall|chibi [--variant clean|copy-tall-layout|sink|high-camera|q-camera|pole-flip|back-camera] [--with-art [--variant alpha-hole|joint-ring|hair-over-hand|undeclared-gap|grip-corrective|rights-unknown|exposed-joint]] [--force]. --with-art (t02, t03): sinh bộ tranh thử (do dự án sở hữu, chưa duyệt mỹ thuật) vào cache/hybrid/artset/<tài sản>/ rồi nhập bằng chính đường import-drawing.",
            "import-drawing": "--set <thư mục bộ tranh (tương đối thì tính từ dự án)> [--dry-run]. Chỉ ghi hybrid/objects/ và hybrid/project.json; --dry-run không ghi gì; lỗi chặn → mã thoát 2, manifest giữ nguyên.",
            "render": "--take <id@version> [--scene <id>] [--shot <id>] [--range A:B | --frames a,b] [--size WxH (mặc định 960x540, tối đa 1920x1080)] [--purpose preview|export] [--layers final,ink,alpha,region,depth] [--sheet | --no-sheet] [--out <thư mục>] [--timing] [--no-cache]. Hình cuối: biến dạng tranh theo khung đã chiếu, ghép lớp, xuất ảnh từng khung + bảng xem (nền sáng/tối 50%, bàn cờ 25%) và chạy phép kiểm hình cuối (DEFORMATION, JOINT_EXPOSURE, INK_CONTINUITY, INK_STABILITY, LAYER_ORDER, IMAGE_ANCHOR, EXPOSURE_ANCHOR, PRESENTATION). Tất định; ảnh từng khung cache theo nội dung. Mã thoát 2 khi báo cáo tĩnh có lỗi chặn (không ghi gì) hoặc hình cuối có lỗi chặn (ảnh vẫn được ghi).",
            "drawing-request": "--take <id@version> [--scene <id>] [--shot <id>] [--range A:B | --frames a,b] [--size WxH] [--purpose preview|export] [--out <thư mục>]. Giải take, chiếu, chọn tranh theo góc/tư thế/nắm (giải lại từ đầu shot chứa khung đầu để trễ đúng), ghi kế hoạch chọn (view-plan@1) và một phiếu yêu cầu vẽ cho mỗi dải khung NEED_DRAWING. Mã thoát 0 khi chạy xong (status NEED_DRAWING nếu có phiếu), 2 khi báo cáo tĩnh có lỗi chặn.",
        },
        "outputs": {
            "solve": "<dự án>/cache/hybrid/solve/<take>@<version>/<A>-<B>[-measured]/{solution.json (studio-hybrid/solution@2, có inputs + inputsDigest), report.json}",
            "preview": "<dự án>/cache/hybrid/preview/<take>@<version>/<cảnh>/<shot|all>/<W>x<H>/{frame-NNNN.png, sheet.png, landmarks.json, report.json}",
            "export-landmarks": "<dự án>/cache/hybrid/landmarks/<take>@<version>/<cảnh>.json (lược đồ studio-hybrid/landmarks@1)",
            "render": "<dự án>/cache/hybrid/render/<take>@<version>/<cảnh>/<shot|all>/<W>x<H>-<mục đích>/{render.json (studio-hybrid/render@1), plan.json, regions.json, report.json, sheet-light.png, sheet-dark.png, sheet-25.png, frame-NNNN/{final.png, ink.png, alpha.png, region.png, depth.png (xám 16 bit, mm)}}; cache khung ở <dự án>/cache/hybrid/render-cache/<khóa>/",
            "drawing-request": "<dự án>/cache/hybrid/requests/<take>@<version>/<cảnh>/{index.json, plan.json, report.json, requests/<id>/{request.json (hợp đồng drawing-request), request.runtime.json, landmarks.json, frame-NNNN.png}}",
        },
    });
    if let (Some(Value::Object(c)), Value::Object(more)) =
        (doc.get_mut("commands"), patch::help_commands())
    {
        c.extend(more);
    }
    doc
}

struct Args {
    values: BTreeMap<String, String>,
    flags: Vec<String>,
}

const VALUE_OPTIONS: [&str; 14] = [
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
    "--set",
    "--purpose",
    "--layers",
];
const FLAG_OPTIONS: [&str; 9] = [
    "--no-frames",
    "--no-sheet",
    "--force",
    "--measure-supports",
    "--dry-run",
    "--with-art",
    "--sheet",
    "--timing",
    "--no-cache",
];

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
    if let Some(done) = patch::dispatch(dir, op, rest) {
        return done;
    }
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
            let a = parse_args(op, rest, &["--purpose"])?;
            let purpose = match a.get("--purpose") {
                None | Some("preview") => None,
                Some("export") => Some(RightPurpose::CommercialFilm),
                Some(other) => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!("--purpose phải là preview hoặc export (nhận: {other})"),
                    ))
                }
            };
            validate_for(dir, purpose)
        }
        "import-drawing" => {
            let a = parse_args(op, rest, &["--set", "--dry-run"])?;
            let set = a
                .get("--set")
                .ok_or_else(|| Failure::usage(cli_codes::USAGE, "Thiếu --set <thư mục bộ tranh>"))?;
            import_drawing(
                dir,
                &ImportRequest {
                    set: PathBuf::from(set),
                    dry_run: a.flag("--dry-run"),
                },
            )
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
            let a = parse_args(
                op,
                rest,
                &["--case", "--proportion", "--variant", "--force", "--with-art"],
            )?;
            let with_art = a.flag("--with-art");
            let case = match a.get("--case") {
                Some("t01") => FixtureCase::T01,
                Some("t02") => FixtureCase::T02,
                Some("t03") => FixtureCase::T03,
                other => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!("--case phải là t01, t02 hoặc t03 (nhận: {})", other.unwrap_or("")),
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
            let art_variant = a
                .get("--variant")
                .and_then(|v| ArtVariant::ALL.iter().find(|(n, _)| *n == v))
                .map(|(_, v)| *v);
            if art_variant.is_some() && !with_art {
                return Err(Failure::usage(
                    cli_codes::USAGE,
                    "Biến thể của bộ tranh thử cần --with-art",
                ));
            }
            let named = a
                .get("--variant")
                .and_then(|v| FixtureVariant::ALL.iter().find(|(n, _)| *n == v))
                .map(|(_, v)| *v);
            let variant = match (a.get("--variant"), named) {
                (None, _) => FixtureVariant::Clean,
                (Some(_), Some(v)) => v,
                (Some(_), None) if art_variant.is_some() => FixtureVariant::Clean,
                (Some(v), None) => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!(
                            "--variant phải là {} hoặc (với --with-art) {} (nhận: {v})",
                            FixtureVariant::ALL.map(|(n, _)| n).join(", "),
                            ArtVariant::ALL.map(|(n, _)| n).join(", ")
                        ),
                    ))
                }
            };
            let art = with_art.then_some(FixtureArt {
                variant: art_variant,
            });
            fixture_with(
                dir,
                &FixtureRequest {
                    case,
                    tall,
                    variant,
                    force: a.flag("--force"),
                },
                art.as_ref(),
            )
        }
        "drawing-request" => {
            let a = parse_args(
                op,
                rest,
                &[
                    "--take", "--scene", "--shot", "--range", "--frames", "--size", "--purpose",
                    "--out",
                ],
            )?;
            let purpose = match a.get("--purpose") {
                None | Some("preview") => RenderPurpose::Preview,
                Some("export") => RenderPurpose::Export,
                Some(other) => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!("--purpose phải là preview hoặc export (nhận: {other})"),
                    ))
                }
            };
            let req = DrawingRequestRequest {
                take: a.take()?,
                scene: a.get("--scene").map(str::to_string),
                shot: a.get("--shot").map(str::to_string),
                frames: a.frames()?,
                size: a.size()?,
                purpose,
                out: a.out(dir),
            };
            drawing_request(dir, &req)
        }
        "render" => {
            let a = parse_args(
                op,
                rest,
                &[
                    "--take", "--scene", "--shot", "--range", "--frames", "--size", "--purpose",
                    "--layers", "--sheet", "--no-sheet", "--out", "--timing", "--no-cache",
                ],
            )?;
            let purpose = match a.get("--purpose") {
                None | Some("preview") => RenderPurpose::Preview,
                Some("export") => RenderPurpose::Export,
                Some(other) => {
                    return Err(Failure::usage(
                        cli_codes::USAGE,
                        format!("--purpose phải là preview hoặc export (nhận: {other})"),
                    ))
                }
            };
            let outputs = match a.get("--layers") {
                None => final_render::Outputs::ALL,
                Some(s) => final_render::Outputs::parse(s)
                    .map_err(|m| Failure::usage(cli_codes::USAGE, m))?,
            };
            if a.flag("--sheet") && a.flag("--no-sheet") {
                return Err(Failure::usage(cli_codes::USAGE, "--sheet và --no-sheet loại trừ nhau"));
            }
            let req = RenderRequest {
                take: a.take()?,
                scene: a.get("--scene").map(str::to_string),
                shot: a.get("--shot").map(str::to_string),
                frames: a.frames()?,
                size: a.size()?.unwrap_or(diagram::DEFAULT_SIZE),
                purpose,
                outputs,
                sheet: !a.flag("--no-sheet"),
                out: a.out(dir),
                timing: a.flag("--timing"),
                no_cache: a.flag("--no-cache"),
            };
            render(dir, &req)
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
