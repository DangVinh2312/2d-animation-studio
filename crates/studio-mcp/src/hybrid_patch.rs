//! Lệnh bản vá và revision của `studio-mcp hybrid` (M3): `propose-patch`, `diff`, `apply`,
//! `revert`, `revisions`.
//!
//! Module con của [`super`] (khai báo trong `hybrid.rs`), dùng chung nạp dự án, lỗi có mã, kiểm
//! đường ghi và quy ước JSON. Nghiệp vụ nằm trong `studio_hybrid::patch` (áp, xem trước) và
//! `studio_hybrid::revision` (revision bất biến, khóa một writer); ở đây chỉ phân tích tùy chọn và
//! dựng JSON.
//!
//! - `propose-patch` dựng bản vá (từ `--patch <tệp>` nháp hoặc `--take/--range/--op`), ghim
//!   `baseHash` theo trạng thái hiện hành nếu còn trống, xem trước và ghi bản vá vào
//!   `cache/hybrid/patches/<id>.json`. Không đổi dự án.
//! - `diff` xem trước một bản vá đã có: phạm vi phụ thuộc, khung biên, thực thể bị đổi, những gì có
//!   thể lan, số đo trước/sau và xung đột. Không ghi gì.
//! - `apply` áp bản vá và ghi revision mới (giữ khóa ghi của dự án). Bị từ chối → mã thoát 2,
//!   `status = REJECTED`, `error` là lỗi chặn đầu tiên, manifest giữ nguyên.
//! - `revert` tạo revision mới quay về trạng thái trước (hoặc trạng thái sau `--to <revision>`).
//! - `revisions` liệt kê lịch sử từ revision hiện hành lùi về gốc.
//!
//! Thời điểm của revision lấy từ `--at` (ISO-8601); bỏ trống thì CLI đọc đồng hồ hệ thống (UTC) —
//! crate `studio-hybrid` không đọc đồng hồ.
use super::{cli_codes, ensure_work_path, load, shown, write_json, Failure, Outcome, Res};
use super::{EXIT_BLOCKED, EXIT_OK};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use studio_hybrid::canon;
use studio_hybrid::clock::TickRange;
use studio_hybrid::ids::{path_segment_problem, Digest, DocRef};
use studio_hybrid::issue::{codes, Issue};
use studio_hybrid::library::Bundle;
use studio_hybrid::model::{Patch, PatchBase, PatchOp};
use studio_hybrid::patch::{preview_patch, resolve_target, PatchPreview};
use studio_hybrid::revision::{self, ApplyError, RevisionEntry, RevisionMeta};

/// Các lệnh con của module này.
pub const OPERATIONS: [&str; 5] = ["propose-patch", "diff", "apply", "revert", "revisions"];

/// Thư mục (tương đối với dự án) chứa bản vá do `propose-patch` ghi.
pub const PATCH_DIR: &str = "cache/hybrid/patches";

/// Mô tả các lệnh, gộp vào `hybrid help`.
pub fn help_commands() -> Value {
    json!({
        "propose-patch": "(--patch <tệp.json> | --take <id@version> --range A:B --op '<PatchOp JSON>') [--id <id>] [--author <tên>] [--targets a,b] [--protect '<LockTarget[] JSON>'] [--issue <id>] [--out <tệp dưới cache/hybrid/>]. Dựng bản vá, ghim baseHash theo trạng thái hiện hành nếu còn trống, xem trước (như diff) và ghi bản vá (mặc định cache/hybrid/patches/<id>.json). Không đổi dự án. Mã thoát 2 khi bản vá có lỗi chặn (tệp vẫn được ghi để sửa).",
        "diff": "--patch <tệp.json>. Xem trước: phạm vi phụ thuộc thực tế (giải lại take trước/sau, so từng khung), khung biên, thực thể bị đổi, những gì có thể lan, số đo trước/sau, xung đột (base cũ, lan vào khóa, lan ra ngoài phạm vi, lỗi chặn mới). Không ghi gì.",
        "apply": "--patch <tệp.json> [--author <tên>] [--at <ISO-8601>] [--note <ghi chú>]. Áp bản vá và ghi revision bất biến mới; giữ khóa ghi của dự án (người thứ hai nhận PROJECT_LOCKED). Bị từ chối → mã thoát 2, status REJECTED, manifest giữ nguyên.",
        "revert": "[--to <revision>] [--author <tên>] [--at <ISO-8601>] [--note <ghi chú>]. Tạo revision MỚI quay về trạng thái trước revision hiện hành, hoặc trạng thái sau revision --to. Không xóa lịch sử.",
        "revisions": "[--limit N]. Liệt kê lịch sử từ revision hiện hành lùi về gốc.",
    })
}

struct Opts {
    values: BTreeMap<String, String>,
}

fn parse(op: &str, args: &[String], allowed: &[&str]) -> Res<Opts> {
    let mut values = BTreeMap::new();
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
        let Some(v) = args.get(i + 1) else {
            return Err(Failure::usage(cli_codes::USAGE, format!("{a} cần một giá trị")));
        };
        if values.insert(a.to_string(), v.clone()).is_some() {
            return Err(Failure::usage(cli_codes::USAGE, format!("{a} bị lặp")));
        }
        i += 2;
    }
    Ok(Opts { values })
}

impl Opts {
    fn get(&self, k: &str) -> Option<&str> {
        self.values.get(k).map(String::as_str)
    }

    fn require(&self, k: &str, what: &str) -> Res<&str> {
        self.get(k)
            .ok_or_else(|| Failure::usage(cli_codes::USAGE, format!("Thiếu {k} <{what}>")))
    }
}

fn resolve(dir: &Path, p: &str) -> PathBuf {
    let p = PathBuf::from(p);
    if p.is_absolute() {
        p
    } else {
        dir.join(p)
    }
}

fn json_arg(what: &str, s: &str) -> Res<Value> {
    canon::parse_strict(s).map_err(|e| {
        Failure::usage(cli_codes::USAGE, format!("{what} không phải JSON hợp lệ"))
            .with(|i| i.evidence(e.to_issue().message))
    })
}

fn read_patch_value(dir: &Path, file: &str) -> Res<Value> {
    let path = resolve(dir, file);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        Failure::usage(codes::IO_ERROR, format!("Không đọc được tệp bản vá: {e}"))
            .with(|i| i.evidence(path.display().to_string()))
    })?;
    canon::parse_strict(&text).map_err(|e| Failure::blocked(e.to_issue().id(file.to_string())))
}

fn strict_patch(v: Value, what: &str) -> Res<Patch> {
    canon::from_value_strict::<Patch>(v)
        .map_err(|e| Failure::blocked(e.to_issue().id(what.to_string())))
}

/// Digest hiện hành của tài liệu mà bản vá sửa (để ghim `baseHash`).
fn current_base(bundle: &Bundle, patch: &Patch) -> Option<Digest> {
    let target = resolve_target(bundle, patch).ok()?;
    match (patch.op.base()?, &patch.op) {
        (PatchBase::Take, _) => Some(target.scene.take.digest.clone()),
        (PatchBase::Scene, _) => canon::digest_of(target.scene).ok(),
        (PatchBase::Drawing, PatchOp::ReplaceDrawing { from, .. }) => {
            canon::digest_of(bundle.library.drawing(from)?).ok()
        }
        _ => None,
    }
}

/// UTC hiện tại dạng `YYYY-MM-DDTHH:MM:SSZ` (thuật toán ngày dân dụng của Howard Hinnant).
fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn meta(o: &Opts, default_author: &str) -> RevisionMeta {
    RevisionMeta {
        author: o
            .get("--author")
            .map(str::to_string)
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| default_author.to_string()),
        at: o.get("--at").map_or_else(now_utc, str::to_string),
        note: o.get("--note").unwrap_or("").to_string(),
    }
}

fn revision_json(e: &RevisionEntry) -> Value {
    let mut v = serde_json::to_value(&e.record).unwrap_or(Value::Null);
    if let Value::Object(m) = &mut v {
        m.insert("id".into(), json!(e.id));
    }
    v
}

fn preview_json(p: &PatchPreview) -> Value {
    serde_json::to_value(p).unwrap_or(Value::Null)
}

fn exit_of(p: &PatchPreview) -> i32 {
    if p.applicable {
        EXIT_OK
    } else {
        EXIT_BLOCKED
    }
}

fn first_block(p: &PatchPreview) -> Option<Issue> {
    p.issues
        .iter()
        .find(|i| i.severity == studio_hybrid::issue::Severity::Block)
        .cloned()
}

/// Thêm các trường của bản xem trước vào tài liệu trả về.
fn with_preview(mut doc: Map<String, Value>, p: &PatchPreview) -> Value {
    if let Value::Object(fields) = preview_json(p) {
        for (k, v) in fields {
            doc.entry(k).or_insert(v);
        }
    }
    if let Some(e) = first_block(p) {
        doc.insert("error".into(), json!(e));
    }
    Value::Object(doc)
}

fn propose(dir: &Path, rest: &[String]) -> Res<Outcome> {
    let o = parse(
        "propose-patch",
        rest,
        &[
            "--patch", "--take", "--range", "--op", "--id", "--author", "--targets", "--protect",
            "--issue", "--out",
        ],
    )?;
    let l = load(dir)?;
    let bundle = &l.bundle;
    let mut v = match (o.get("--patch"), o.get("--op")) {
        (Some(_), Some(_)) => {
            return Err(Failure::usage(
                cli_codes::USAGE,
                "Chỉ dùng một trong --patch và --op",
            ))
        }
        (Some(file), None) => read_patch_value(dir, file)?,
        (None, Some(op)) => {
            let take = o.require("--take", "id@version")?;
            let r = DocRef::parse(take).ok_or_else(|| {
                Failure::usage(
                    cli_codes::USAGE,
                    format!("--take phải có dạng id@version (nhận: {take})"),
                )
            })?;
            let t = bundle.take(&r).ok_or_else(|| {
                Failure::usage(codes::BAD_REFERENCE, format!("Take {r} không có trong dự án"))
            })?;
            let range = o.require("--range", "A:B")?;
            let (a, b) = range
                .split_once(':')
                .and_then(|(a, b)| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?)))
                .ok_or_else(|| {
                    Failure::usage(cli_codes::USAGE, format!("--range phải là A:B (nhận: {range})"))
                })?;
            let range = TickRange::try_from_frames(t.fps, a, b).map_err(|e| {
                Failure::usage(codes::BAD_RANGE, format!("--range không hợp lệ: {e}"))
            })?;
            json!({"take": r, "range": range, "op": json_arg("--op", op)?})
        }
        (None, None) => {
            return Err(Failure::usage(
                cli_codes::USAGE,
                "Thiếu --patch <tệp> hoặc --take/--range/--op",
            ))
        }
    };
    let Value::Object(m) = &mut v else {
        return Err(Failure::blocked(Issue::block(
            codes::SCHEMA_MISMATCH,
            "Bản vá phải là một object JSON",
        )));
    };
    // Điền mặc định cho bản nháp.
    if let Some(id) = o.get("--id") {
        m.insert("id".into(), json!(id));
    }
    m.entry("id").or_insert_with(|| json!("patch"));
    if let Some(a) = o.get("--author") {
        m.insert("author".into(), json!(a));
    }
    m.entry("author").or_insert_with(|| json!("cli"));
    if let Some(t) = o.get("--targets") {
        let list: Vec<&str> = t.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
        m.insert("targets".into(), json!(list));
    }
    if let Some(p) = o.get("--protect") {
        m.insert("protect".into(), json_arg("--protect", p)?);
    }
    if let Some(i) = o.get("--issue") {
        m.insert("issue".into(), json!(i));
    }
    m.entry("tests").or_insert_with(|| {
        json!([
            "So từng khung ngoài phạm vi với bản gốc",
            "Kiểm khóa, tiếp xúc và lỗi chặn mới sau khi giải lại"
        ])
    });
    m.entry("rollback")
        .or_insert_with(|| json!("hybrid revert: tạo revision mới quay về trạng thái trước"));
    m.entry("status").or_insert_with(|| json!("proposed"));
    if !m.contains_key("targets") {
        // Đích mặc định: các ID mà phép đổi chạm.
        if let Ok(op) = canon::from_value_strict::<PatchOp>(m.get("op").cloned().unwrap_or(Value::Null)) {
            let ids: Vec<String> = op.touched_ids().into_iter().map(str::to_string).collect();
            m.insert("targets".into(), json!(ids));
        }
    }
    let mut patch = strict_patch(v, "patch")?;
    let pinned_now = patch.base_hash.is_none();
    if pinned_now {
        patch.base_hash = current_base(bundle, &patch);
    }
    if let Some(why) = path_segment_problem(&patch.id) {
        return Err(Failure::blocked(
            Issue::block(codes::BAD_ID, format!("ID bản vá không dùng được làm tên tệp: {why}"))
                .id(&patch.id),
        ));
    }
    let v5 = l.store.read_v5_snapshot().ok();
    let preview = preview_patch(bundle, &patch, v5.as_ref());
    let out = match o.get("--out") {
        Some(p) => resolve(dir, p),
        None => dir.join(PATCH_DIR).join(format!("{}.json", patch.id)),
    };
    let out = ensure_work_path(dir, &out)?;
    write_json(&out, &serde_json::to_value(&patch).unwrap_or(Value::Null))?;
    let mut doc = Map::new();
    doc.insert("status".into(), json!(preview.status));
    doc.insert("patchFile".into(), json!(shown(dir, &out)));
    doc.insert("baseHashPinned".into(), json!(pinned_now));
    doc.insert("patchDigest".into(), json!(canon::digest_of(&patch).ok()));
    doc.insert("patchDoc".into(), serde_json::to_value(&patch).unwrap_or(Value::Null));
    Ok(Outcome {
        exit: exit_of(&preview),
        json: with_preview(doc, &preview),
    })
}

fn load_patch(dir: &Path, o: &Opts) -> Res<Patch> {
    let file = o.require("--patch", "tệp.json")?;
    let v = read_patch_value(dir, file)?;
    strict_patch(v, file)
}

fn diff(dir: &Path, rest: &[String]) -> Res<Outcome> {
    let o = parse("diff", rest, &["--patch"])?;
    let patch = load_patch(dir, &o)?;
    let l = load(dir)?;
    let v5 = l.store.read_v5_snapshot().ok();
    let preview = preview_patch(&l.bundle, &patch, v5.as_ref());
    let mut doc = Map::new();
    doc.insert("status".into(), json!(preview.status));
    Ok(Outcome {
        exit: exit_of(&preview),
        json: with_preview(doc, &preview),
    })
}

fn apply(dir: &Path, rest: &[String]) -> Res<Outcome> {
    let o = parse("apply", rest, &["--patch", "--author", "--at", "--note"])?;
    let patch = load_patch(dir, &o)?;
    super::require_dir(dir)?;
    let store = studio_hybrid::store::HybridStore::new(dir);
    let author = if patch.author.trim().is_empty() {
        "cli".to_string()
    } else {
        patch.author.clone()
    };
    match revision::apply(&store, &patch, &meta(&o, &author)) {
        Ok((c, preview)) => {
            let mut doc = Map::new();
            doc.insert("status".into(), json!("APPLIED"));
            doc.insert("revision".into(), revision_json(&c.revision));
            if let Some(s) = &c.snapshot {
                doc.insert("snapshot".into(), revision_json(s));
            }
            doc.insert("preview".into(), preview_json(&preview));
            Ok(Outcome {
                exit: EXIT_OK,
                json: Value::Object(doc),
            })
        }
        Err(ApplyError::Rejected(preview)) => {
            let mut doc = Map::new();
            doc.insert("status".into(), json!("REJECTED"));
            doc.insert("preview".into(), preview_json(&preview));
            if let Some(e) = first_block(&preview) {
                doc.insert("error".into(), json!(e));
            }
            Ok(Outcome {
                exit: EXIT_BLOCKED,
                json: Value::Object(doc),
            })
        }
        Err(ApplyError::Failed(issue)) => Err(Failure::blocked(issue)),
    }
}

fn revert(dir: &Path, rest: &[String]) -> Res<Outcome> {
    let o = parse("revert", rest, &["--to", "--author", "--at", "--note"])?;
    super::require_dir(dir)?;
    let to = match o.get("--to") {
        Some(s) => Some(Digest::parse(s).ok_or_else(|| {
            Failure::usage(
                cli_codes::USAGE,
                format!("--to phải là ID revision (64 ký tự hex, nhận: {s})"),
            )
        })?),
        None => None,
    };
    let store = studio_hybrid::store::HybridStore::new(dir);
    let c = revision::revert(&store, to.as_ref(), &meta(&o, "cli")).map_err(Failure::blocked)?;
    let mut doc = Map::new();
    doc.insert("status".into(), json!("REVERTED"));
    doc.insert("revision".into(), revision_json(&c.revision));
    if let Some(s) = &c.snapshot {
        doc.insert("snapshot".into(), revision_json(s));
    }
    Ok(Outcome {
        exit: EXIT_OK,
        json: Value::Object(doc),
    })
}

fn revisions(dir: &Path, rest: &[String]) -> Res<Outcome> {
    let o = parse("revisions", rest, &["--limit"])?;
    super::require_dir(dir)?;
    let limit = match o.get("--limit") {
        Some(s) => Some(s.parse::<usize>().map_err(|_| {
            Failure::usage(cli_codes::USAGE, format!("--limit phải là số nguyên (nhận: {s})"))
        })?),
        None => None,
    };
    let store = studio_hybrid::store::HybridStore::new(dir);
    let (head, list) = revision::history(&store, limit).map_err(Failure::blocked)?;
    let items: Vec<Value> = list
        .iter()
        .map(|e| {
            let mut v = revision_json(e);
            // Cảnh đã duyệt trong trạng thái sau revision (đọc lại từ kho).
            if let (Value::Object(m), Ok(state)) =
                (&mut v, revision::read_state(&store, &e.record.after))
            {
                let approved: Vec<&str> = state
                    .scenes
                    .iter()
                    .filter(|s| s.approval == studio_hybrid::model::Approval::Approved)
                    .map(|s| s.scene_id.as_str())
                    .collect();
                m.insert("approvedScenes".into(), json!(approved));
            }
            v
        })
        .collect();
    Ok(Outcome {
        exit: EXIT_OK,
        json: json!({
            "status": "OK",
            "head": head.head.as_ref().map(|h| h.id.clone()),
            "state": head.state,
            "drift": head.drift,
            "count": items.len(),
            "revisions": items,
        }),
    })
}

/// Chạy một lệnh của module; `None` nếu `op` không thuộc module này.
pub fn dispatch(dir: &Path, op: &str, rest: &[String]) -> Option<Res<Outcome>> {
    Some(match op {
        "propose-patch" => propose(dir, rest),
        "diff" => diff(dir, rest),
        "apply" => apply(dir, rest),
        "revert" => revert(dir, rest),
        "revisions" => revisions(dir, rest),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_hybrid::store::CACHE_DIR;

    #[test]
    fn utc_clock_formats_iso_8601() {
        let s = now_utc();
        assert_eq!(s.len(), 20, "{s}");
        assert!(s.ends_with('Z') && &s[4..5] == "-" && &s[10..11] == "T");
        assert!(s.as_str() >= "2024-01-01T00:00:00Z");
    }

    #[test]
    fn options_are_parsed_strictly() {
        let args = |s: &str| s.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        assert!(parse("diff", &args("--patch a.json"), &["--patch"]).is_ok());
        assert!(parse("diff", &args("--patch"), &["--patch"]).is_err());
        assert!(parse("diff", &args("--patch a --patch b"), &["--patch"]).is_err());
        assert!(parse("diff", &args("--lạ x"), &["--patch"]).is_err());
        assert_eq!(CACHE_DIR, "cache/hybrid");
        assert!(PATCH_DIR.starts_with(CACHE_DIR));
    }
}
