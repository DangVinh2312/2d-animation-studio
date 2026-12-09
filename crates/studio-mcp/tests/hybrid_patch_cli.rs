//! Test tích hợp các lệnh bản vá và revision của `studio-mcp hybrid` (M3): `propose-patch`,
//! `diff`, `apply`, `revert`, `revisions`, chạy đúng binary thật. Mỗi lệnh là một tiến trình mới
//! nên mọi bước sau `apply` đều đọc lại dự án từ đĩa (như sau khi mở lại).
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_studio-mcp");
const TAKE: &str = "t03-ink_tall@1";
const RAISE: &str = r#"{"kind":"offset_prop_arc","prop":"box","axis":[0,0,1],"delta":0.05}"#;

fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("hybrid-patch-cli")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn parse_output(out: std::process::Output) -> (i32, Value) {
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "stdout phải là một dòng JSON: {stdout}");
    let json: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout không phải JSON ({e}): {stdout}"));
    let code = out.status.code().unwrap();
    assert_eq!(json["exitCode"], code, "{json}");
    assert_eq!(json["ok"], code == 0);
    (code, json)
}

fn command(project: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(BIN);
    c.arg("--project").arg(project).arg("hybrid").args(args);
    c
}

fn hybrid(project: &Path, args: &[&str]) -> (i32, Value) {
    parse_output(command(project, args).output().unwrap())
}

fn ok(project: &Path, args: &[&str]) -> Value {
    let (code, json) = hybrid(project, args);
    assert_eq!(code, 0, "hybrid {args:?}: {json}");
    json
}

fn fixture(name: &str) -> PathBuf {
    let project = workdir(name).join("phim.studio");
    ok(&project, &["fixture", "--case", "t03", "--proportion", "tall"]);
    project
}

fn manifest(project: &Path) -> Vec<u8> {
    std::fs::read(project.join("hybrid/project.json")).unwrap()
}

/// Đề xuất bản vá nâng hộp 5 cm trên `[a, b)`; trả JSON và đường dẫn tệp bản vá.
fn propose(project: &Path, range: &str, id: &str) -> (i32, Value, String) {
    let (code, json) = hybrid(
        project,
        &[
            "propose-patch", "--take", TAKE, "--range", range, "--op", RAISE, "--id", id,
            "--author", "agent-test",
        ],
    );
    let file = json["patchFile"].as_str().unwrap_or("").to_string();
    (code, json, file)
}

/// Lời giải cả take (đọc lại tệp `solution.json`).
fn solve(project: &Path) -> (Value, Vec<u8>) {
    let s = ok(project, &["solve", "--take", TAKE]);
    let bytes = std::fs::read(project.join(s["outputs"]["solution"].as_str().unwrap())).unwrap();
    (s, bytes)
}

#[test]
fn propose_diff_apply_and_revert_round_trip_through_the_disk() {
    let project = fixture("round-trip");
    let help = ok(&project, &["help"]);
    for c in ["propose-patch", "diff", "apply", "revert", "revisions"] {
        assert!(help["commands"][c].is_string(), "help thiếu {c}");
    }
    // Chưa có lịch sử: không có gì để hoàn tác.
    let start = ok(&project, &["revisions"]);
    assert_eq!(start["count"], 0);
    assert_eq!(start["drift"], true);
    let original_state = start["state"].clone();
    let (code, err) = hybrid(&project, &["revert", "--at", "2026-12-09T09:00:00Z"]);
    assert_eq!(code, 2);
    assert_eq!(err["error"]["code"], "REVISION_NOT_FOUND");
    let (before_solve, before_bytes) = solve(&project);
    let before: Value = serde_json::from_slice(&before_bytes).unwrap();

    let (code, proposal, file) = propose(&project, "12:36", "nang-hop");
    assert_eq!(code, 0, "{proposal}");
    assert_eq!(file, "cache/hybrid/patches/nang-hop.json");
    assert_eq!(proposal["status"], "VALIDATED");
    assert_eq!(proposal["baseHashPinned"], true);
    assert_eq!(proposal["patchDoc"]["author"], "agent-test");
    assert_eq!(proposal["patchDoc"]["targets"], json!(["box"]));
    let dep = &proposal["dependency"];
    assert_eq!(dep["measured"], true);
    assert_eq!(dep["patchFrames"], json!([12, 36]));
    assert_eq!(dep["frames"], json!([13, 35]));
    assert_eq!(dep["boundaryFrames"], json!([12, 35]));
    assert_eq!(dep["outsideFrames"], json!([]));
    assert_eq!(dep["shots"], json!(["s01"]));
    let mid = proposal["measures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "prop.box.position")
        .unwrap();
    assert_eq!(mid["frame"], 23);
    assert!((mid["delta"].as_f64().unwrap() - 0.05).abs() < 0.001, "{mid}");
    // Đề xuất không đổi dự án.
    assert_eq!(ok(&project, &["revisions"])["state"], original_state);

    let diff = ok(&project, &["diff", "--patch", &file]);
    assert_eq!(diff["dependency"], proposal["dependency"]);
    assert_eq!(diff["measures"], proposal["measures"]);

    let applied = ok(
        &project,
        &["apply", "--patch", &file, "--at", "2026-12-09T10:00:00Z", "--note", "nâng hộp 5 cm"],
    );
    assert_eq!(applied["status"], "APPLIED");
    assert_eq!(applied["snapshot"]["seq"], 1);
    assert_eq!(applied["snapshot"]["kind"], "snapshot");
    assert_eq!(applied["snapshot"]["after"], original_state);
    let rev = &applied["revision"];
    assert_eq!((rev["seq"].clone(), rev["kind"].clone()), (json!(2), json!("patch")));
    assert_eq!(rev["patchId"], "nang-hop");
    assert_eq!(rev["author"], "agent-test");
    assert_eq!(rev["at"], "2026-12-09T10:00:00Z");
    assert_eq!(rev["before"], original_state);
    let patched_state = rev["after"].clone();
    assert_ne!(patched_state, original_state);

    // Dữ liệu take sau khi áp: khung ngoài [13, 35) giống hệt, khung giữa nâng đúng cung.
    let (after_solve, after_bytes) = solve(&project);
    assert_ne!(after_solve["inputsDigest"], before_solve["inputsDigest"]);
    let after: Value = serde_json::from_slice(&after_bytes).unwrap();
    let (fa, fb) = (before["frames"].as_array().unwrap(), after["frames"].as_array().unwrap());
    assert_eq!(fa.len(), 96);
    for f in 0..96 {
        if (13..35).contains(&f) {
            assert_ne!(fa[f], fb[f], "khung {f} trong cung phải đổi");
        } else {
            assert_eq!(fa[f], fb[f], "khung {f} ngoài phạm vi phải giữ nguyên");
        }
    }
    let z = |v: &Value| v["props"]["box"]["transform"]["translation"][2].as_f64().unwrap();
    let want = 0.05 * (std::f64::consts::PI * 11.0 / 23.0).sin().powi(2);
    assert!((z(&fb[23]) - z(&fa[23]) - want).abs() < 1e-9);

    let list = ok(&project, &["revisions"]);
    assert_eq!(list["count"], 2);
    assert_eq!(list["drift"], false);
    assert_eq!(list["state"], patched_state);
    assert_eq!(list["head"], rev["id"]);

    // Hoàn tác ở một tiến trình mới (đọc lại từ đĩa): về đúng digest ban đầu.
    let reverted = ok(&project, &["revert", "--at", "2026-12-09T10:05:00Z"]);
    assert_eq!(reverted["status"], "REVERTED");
    assert_eq!(reverted["revision"]["kind"], "revert");
    assert_eq!(reverted["revision"]["after"], original_state);
    assert_eq!(reverted["revision"]["restores"], applied["snapshot"]["id"]);
    let list = ok(&project, &["revisions"]);
    assert_eq!(list["state"], original_state);
    assert_eq!(list["count"], 3, "lịch sử không bị xóa");
    let kinds: Vec<&str> = list["revisions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["revert", "patch", "snapshot"]);
    let (_, again) = solve(&project);
    assert_eq!(again, before_bytes, "lời giải sau hoàn tác trùng byte với bản gốc");
    // Lấy lại đích danh trạng thái sau bản vá.
    let redo = ok(
        &project,
        &["revert", "--to", rev["id"].as_str().unwrap(), "--at", "2026-12-09T10:06:00Z"],
    );
    assert_eq!(redo["revision"]["after"], patched_state);
    assert_eq!(ok(&project, &["validate"])["exitCode"], 0);
}

#[test]
fn stale_and_locked_patches_are_rejected_and_the_revision_is_kept() {
    let project = fixture("stale-locked");
    let (_, _, file) = propose(&project, "12:36", "nang-hop");
    ok(&project, &["apply", "--patch", &file, "--at", "2026-12-09T10:00:00Z"]);
    let kept = manifest(&project);
    // Cùng bản vá lần nữa: base đã cũ.
    let (code, json) = hybrid(&project, &["apply", "--patch", &file, "--at", "t2"]);
    assert_eq!(code, 2);
    assert_eq!(json["status"], "REJECTED");
    assert_eq!(json["error"]["code"], "PATCH_STALE");
    assert_eq!(manifest(&project), kept);
    let (code, json) = hybrid(&project, &["diff", "--patch", &file]);
    assert_eq!((code, json["error"]["code"].clone()), (2, json!("PATCH_STALE")));
    // Chạm khóa [0, 12) của đường hộp: đề xuất bị đánh dấu, áp bị từ chối.
    let (code, json, locked) = propose(&project, "10:17", "cham-khoa");
    assert_eq!(code, 2);
    assert_eq!(json["status"], "FAILED");
    assert_eq!(json["error"]["code"], "PATCH_LOCKED");
    assert_eq!(json["error"]["range"]["start"], 20_000);
    let (code, json) = hybrid(&project, &["apply", "--patch", &locked, "--at", "t3"]);
    assert_eq!(code, 2);
    assert_eq!(json["error"]["code"], "PATCH_LOCKED");
    assert_eq!(manifest(&project), kept);
    assert_eq!(ok(&project, &["revisions"])["count"], 2);
}

#[test]
fn two_competing_processes_exactly_one_write_wins() {
    for round in 0..2 {
        let project = fixture(&format!("race-{round}"));
        let (_, _, file) = propose(&project, "12:36", "nang-hop");
        let children: Vec<_> = (0..2)
            .map(|k| {
                command(&project, &["apply", "--patch", &file, "--at", &format!("t{k}")])
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        let results: Vec<(i32, Value)> = children
            .into_iter()
            .map(|c| parse_output(c.wait_with_output().unwrap()))
            .collect();
        let wins = results.iter().filter(|(c, _)| *c == 0).count();
        assert_eq!(wins, 1, "vòng {round}: {results:?}");
        let (code, lost) = results.iter().find(|(c, _)| *c != 0).unwrap();
        assert_eq!(*code, 2);
        let why = lost["error"]["code"].as_str().unwrap();
        assert!(["PATCH_STALE", "PROJECT_LOCKED"].contains(&why), "{lost}");
        let list = ok(&project, &["revisions"]);
        assert_eq!(list["count"], 2, "snapshot + đúng một bản vá");
        assert_eq!(list["drift"], false);
    }
}

#[test]
fn deleting_the_cache_rebuilds_the_same_results() {
    let project = fixture("cache");
    let (_, _, file) = propose(&project, "12:36", "nang-hop");
    ok(&project, &["apply", "--patch", &file, "--at", "2026-12-09T10:00:00Z"]);
    let preview_args = [
        "preview", "--take", TAKE, "--frames", "12,23,35,40", "--size", "480x270",
    ];
    let (s1, sol1) = solve(&project);
    let p1 = ok(&project, &preview_args);
    let pngs = |p: &Value| -> Vec<Vec<u8>> {
        p["outputs"]["frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| std::fs::read(project.join(f["png"].as_str().unwrap())).unwrap())
            .collect()
    };
    let img1 = pngs(&p1);
    std::fs::remove_dir_all(project.join("cache/hybrid")).unwrap();
    let (s2, sol2) = solve(&project);
    let p2 = ok(&project, &preview_args);
    assert_eq!(s1["inputsDigest"], s2["inputsDigest"]);
    assert_eq!(sol1, sol2, "lời giải dựng lại trùng byte");
    assert_eq!(img1, pngs(&p2), "ảnh xem trước dựng lại trùng byte");
    // Revision và kho đối tượng không nằm trong cache: lịch sử còn nguyên, hoàn tác vẫn được.
    assert_eq!(ok(&project, &["revisions"])["count"], 2);
    ok(&project, &["revert", "--at", "2026-12-09T10:05:00Z"]);
}
