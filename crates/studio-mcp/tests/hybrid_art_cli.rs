//! Test tích hợp M2 bước I: `hybrid fixture --with-art`, `hybrid import-drawing`,
//! `hybrid validate --purpose`, chạy đúng binary thật. Thư mục riêng theo pid dưới
//! `CARGO_TARGET_TMPDIR/hybrid-art-cli/`.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_studio-mcp");

fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("hybrid-art-cli")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hybrid(project: &Path, args: &[&str]) -> (i32, Value, String) {
    let out = Command::new(BIN)
        .arg("--project")
        .arg(project)
        .arg("hybrid")
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "stdout phải là một dòng JSON: {stdout}");
    let json: Value = serde_json::from_str(&stdout).unwrap();
    let code = out.status.code().unwrap();
    assert_eq!(json["exitCode"], code, "{json}");
    (code, json, stdout)
}

fn ok(project: &Path, args: &[&str]) -> Value {
    let (code, json, _) = hybrid(project, args);
    assert_eq!(code, 0, "hybrid {args:?}: {json}");
    json
}

fn check<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("thiếu phép kiểm {name}"))
}

fn issue_codes(report: &Value) -> Vec<String> {
    let mut v: Vec<String> = report["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["code"].as_str().unwrap().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Mọi tệp dưới `dir` (đường dẫn tương đối, byte), theo thứ tự.
fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// Chép bộ tranh `set` sang `copy` và nâng phiên bản tài sản, mọi tranh (và tham chiếu giữa chúng)
/// lên `version`.
fn bump(set: &Path, copy: &Path, version: u32) {
    for (rel, bytes) in tree(set) {
        let p = copy.join(&rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }
    let manifest = copy.join("artset.json");
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
    for d in doc["drawings"].as_array_mut().unwrap() {
        d["version"] = version.into();
        if let Some(c) = d.get_mut("correctiveOf") {
            c["base"]["version"] = version.into();
        }
        for c in d["correctives"].as_array_mut().unwrap() {
            if let Some(r) = c.get_mut("replacement") {
                r["version"] = version.into();
            }
        }
    }
    doc["asset"]["version"] = version.into();
    std::fs::write(&manifest, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
}

#[test]
fn fixture_with_art_then_validate_runs_drawing_checks() {
    for (proportion, asset) in [("tall", "tranh-thu.ink_tall"), ("chibi", "tranh-thu.chibi")] {
        let project = workdir(&format!("art-{proportion}")).join("phim.studio");
        let fx = ok(
            &project,
            &["fixture", "--case", "t03", "--proportion", proportion, "--with-art"],
        );
        let art = &fx["art"];
        assert_eq!(art["asset"], format!("{asset}@1"));
        assert_eq!(art["set"], format!("cache/hybrid/artset/{asset}"));
        assert_eq!(art["drawings"], 38);
        assert_eq!(art["summary"]["blocking"], 0);
        assert_eq!(art["note"], "Tranh thử do dự án sở hữu, chưa duyệt mỹ thuật");
        let v = ok(&project, &["validate"]);
        let report = &v["report"];
        assert_eq!(report["summary"]["blocking"], 0, "{report}");
        for name in ["DRAWING_DATA", "ART_OBJECTS", "RIGHTS_DATA", "VIEW_SET"] {
            assert_ne!(check(report, name)["status"], "NOT_RUN", "{proportion} {name}");
        }
        // Chưa có renderer hybrid: các phép trên hình cuối vẫn là NOT_RUN.
        for name in ["INK_CONTINUITY", "JOINT_EXPOSURE", "DEFORMATION", "LAYER_ORDER"] {
            assert_eq!(check(report, name)["status"], "NOT_RUN", "{proportion} {name}");
        }
        assert!(issue_codes(report).contains(&"DRAWING_DRAFT".to_string()));
        // Xuất: tài sản còn ở mức nháp nên cổng quyền chặn (NOT_APPROVED), không coi là đạt.
        let (code, export, _) = hybrid(&project, &["validate", "--purpose", "export"]);
        assert_eq!(code, 2);
        let gate = check(&export["report"], "RIGHTS_PURPOSE");
        assert_eq!(gate["status"], "FAILED");
        assert!(issue_codes(&export["report"]).contains(&"NOT_APPROVED".to_string()));
    }
}

#[test]
fn import_drawing_writes_only_objects_and_manifest() {
    let base = workdir("import");
    let project = base.join("phim.studio");
    ok(
        &project,
        &["fixture", "--case", "t03", "--proportion", "tall", "--with-art"],
    );
    // Dự án thứ hai không có tranh (cùng nhân vật đã khoác góc tranh): nhập bộ tranh của dự án đầu.
    let other = base.join("khac.studio");
    ok(
        &other,
        &["fixture", "--case", "t03", "--proportion", "tall", "--with-art", "--variant", "joint-ring"],
    );
    let set = project.join("cache/hybrid/artset/tranh-thu.ink_tall");
    let v5 = std::fs::read(other.join("project.json")).unwrap();
    // Cùng id@version, khác nội dung (bộ tranh có nét vòng khuỷu) → PIN_CONFLICT, không ghi gì.
    let before = tree(&other.join("hybrid"));
    let (code, json, _) = hybrid(&other, &["import-drawing", "--set", set.to_str().unwrap()]);
    assert_eq!(code, 2, "{json}");
    assert!(issue_codes(&json).contains(&"PIN_CONFLICT".to_string()));
    assert_eq!(json["pinned"], serde_json::json!([]));
    assert_eq!(tree(&other.join("hybrid")), before);
    // Nhập lại đúng bộ của chính nó: không có gì mới, manifest trùng byte.
    let own = "cache/hybrid/artset/tranh-thu.ink_tall";
    let again = ok(&other, &["import-drawing", "--set", own]);
    assert_eq!(again["pinned"], serde_json::json!([]));
    assert!(!again["unchanged"].as_array().unwrap().is_empty());
    assert_eq!(tree(&other.join("hybrid")), before);
    assert_eq!(std::fs::read(other.join("project.json")).unwrap(), v5);
    // Bộ tranh khác phiên bản (version 2): chỉ thêm đối tượng và ghim, project.json v5 không đổi.
    let copy = base.join("v2");
    bump(&set, &copy, 2);
    let (code, json, _) = hybrid(&other, &["import-drawing", "--set", copy.to_str().unwrap()]);
    // Góc tranh của nhân vật vẫn trỏ tài sản @1, tranh @2 trỏ tài sản @2: nhập được.
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["asset"], "tranh-thu.ink_tall@2");
    assert!(json["pinned"].as_array().unwrap().len() >= 38);
    let after = tree(&other);
    let changed: Vec<&String> = after
        .iter()
        .filter(|(rel, bytes)| {
            // `project.json` v5 được so riêng (trùng byte) ở dưới.
            !rel.starts_with("cache/")
                && *rel != "project.json"
                && before
                    .iter()
                    .find(|(r, _)| format!("hybrid/{r}") == **rel)
                    .is_none_or(|(_, b)| b != bytes)
        })
        .map(|(rel, _)| rel)
        .collect();
    assert!(changed.iter().all(|r| r.starts_with("hybrid/objects/") || *r == "hybrid/project.json"), "{changed:?}");
    assert_eq!(std::fs::read(other.join("project.json")).unwrap(), v5);
}

#[test]
fn import_dry_run_writes_nothing() {
    let base = workdir("dry");
    let project = base.join("phim.studio");
    ok(
        &project,
        &["fixture", "--case", "t03", "--proportion", "chibi", "--with-art"],
    );
    let set = project.join("cache/hybrid/artset/tranh-thu.chibi");
    let copy = base.join("v3");
    bump(&set, &copy, 3);
    let before = tree(&project);
    let dry = ok(
        &project,
        &["import-drawing", "--set", copy.to_str().unwrap(), "--dry-run"],
    );
    assert_eq!(dry["dryRun"], true);
    assert_eq!(dry["objectsWritten"], 0);
    // Tài sản, tranh và bản nháp @3 đều mới.
    let pinned = dry["pinned"].as_array().unwrap();
    assert!(pinned.iter().any(|p| p == "tranh-thu.chibi@3"));
    assert!(pinned.iter().any(|p| p == "lan.flat.front@3"));
    assert_eq!(tree(&project), before);
    // Thiếu --set là lỗi cú pháp; thư mục không tồn tại là lỗi dùng.
    let (code, _, _) = hybrid(&project, &["import-drawing"]);
    assert_eq!(code, 1);
    let (code, json, _) = hybrid(&project, &["import-drawing", "--set", "khong-co"]);
    assert_eq!(code, 1, "{json}");
    assert_eq!(json["error"]["code"], "IO_ERROR");
}

#[test]
fn art_variants_need_with_art_and_report_expected_codes() {
    let base = workdir("variants");
    let (code, json, _) = hybrid(
        &base.join("a.studio"),
        &["fixture", "--case", "t03", "--proportion", "tall", "--variant", "alpha-hole"],
    );
    assert_eq!(code, 1);
    assert_eq!(json["error"]["code"], "USAGE");
    let (code, _, _) = hybrid(
        &base.join("b.studio"),
        &["fixture", "--case", "t01", "--proportion", "tall", "--with-art"],
    );
    assert_eq!(code, 1);
    for (variant, want) in [
        ("alpha-hole", "ART_ALPHA_HOLE"),
        ("undeclared-gap", "INK_GAP"),
        ("rights-unknown", "RIGHTS_UNKNOWN"),
    ] {
        let project = base.join(format!("{variant}.studio"));
        let fx = ok(
            &project,
            &["fixture", "--case", "t03", "--proportion", "tall", "--with-art", "--variant", variant],
        );
        assert_eq!(fx["art"]["variant"], variant);
        assert!(issue_codes(&fx["art"]).contains(&want.to_string()), "{variant}: {}", fx["art"]);
    }
}

#[test]
fn fixture_without_art_is_unchanged() {
    // Không có --with-art: không có khóa `art`, không có thư mục bộ tranh, manifest không có ghim
    // tranh hay bản nháp (hành vi M1).
    let project = workdir("plain").join("phim.studio");
    let fx = ok(&project, &["fixture", "--case", "t03", "--proportion", "tall"]);
    assert!(fx.get("art").is_none());
    assert_eq!(fx["files"], serde_json::json!(["project.json", "hybrid/project.json"]));
    assert!(!project.join("cache/hybrid/artset").exists());
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(project.join("hybrid/project.json")).unwrap())
            .unwrap();
    assert!(manifest.get("drafts").is_none());
    assert_eq!(manifest["library"]["drawings"], serde_json::json!([]));
    assert_eq!(manifest["library"]["assets"], serde_json::json!([]));
    let v = ok(&project, &["validate"]);
    assert_eq!(check(&v["report"], "ART_OBJECTS")["status"], "NOT_RUN");
    assert_eq!(check(&v["report"], "DRAWING_DATA")["status"], "NOT_RUN");
}
