//! Test tích hợp M2 bước III: `hybrid fixture --case t02 --with-art` và `hybrid render`, chạy
//! đúng binary thật. Thư mục riêng theo pid dưới `CARGO_TARGET_TMPDIR/hybrid-render-cli/`.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_studio-mcp");

fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("hybrid-render-cli")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hybrid(project: &Path, args: &[&str]) -> (i32, Value) {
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
    (code, json)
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

fn codes_of(json: &Value) -> Vec<String> {
    let mut v: Vec<String> = json["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["code"].as_str().unwrap().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

fn render_check<'a>(json: &'a Value, name: &str) -> &'a Value {
    json["renderChecks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("thiếu {name}: {json}"))
}

fn fixture(dir: &Path, args: &[&str]) -> Value {
    let mut all = vec!["fixture"];
    all.extend_from_slice(args);
    let (code, json) = hybrid(dir, &all);
    assert_eq!(code, 0, "{json}");
    json
}

#[test]
fn t02_fixture_with_art_has_two_cameras_and_renders_deterministically() {
    let dir = workdir("t02");
    let fx = fixture(&dir, &["--case", "t02", "--proportion", "chibi", "--with-art"]);
    assert_eq!(fx["scenes"], serde_json::json!(["elbow-3q", "elbow-side"]));
    let args = [
        "render",
        "--take",
        "t02-chibi@1",
        "--scene",
        "elbow-3q",
        "--frames",
        "0,27,28,47",
        "--size",
        "480x270",
    ];
    let (code, json) = hybrid(&dir, &args);
    // Mốc đo trên lưới đã biến dạng: chibi gập sâu lệch mốc khuỷu 1–2 px ở khung 27–28 (lưới lật,
    // giới hạn đã biết của tranh thử chibi) → lỗi chặn IMAGE_ANCHOR_ERROR, trạng thái FAILED (không
    // phải NEED_DRAWING), `next` nêu lỗi chặn khác thiếu tranh (review M2, đặc tả M2).
    assert_eq!(code, 2, "{json}");
    assert_eq!(json["status"], "FAILED", "{json}");
    assert!(json["next"].as_str().unwrap().contains("IMAGE_ANCHOR_ERROR"), "{json}");
    let blocks: Vec<&str> = json["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["severity"] == "block")
        .map(|i| i["code"].as_str().unwrap())
        .collect();
    // Lật tam giác là lỗi chặn (SPEC 464) — cũng ở khung 28 của chibi.
    assert!(
        blocks.iter().all(|c| *c == "IMAGE_ANCHOR_ERROR" || *c == "MESH_FLIP"),
        "{blocks:?}"
    );
    assert_eq!(json["cache"]["rendered"], 4);
    assert_eq!(json["frames"]["count"], 4);
    // Trả về đường dẫn và kết quả phép kiểm; không có thời gian khi không xin `--timing`.
    assert!(json.get("timingMs").is_none());
    let frames = json["outputs"]["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 4);
    for f in frames {
        for layer in ["final", "ink", "alpha", "region", "depth"] {
            let p = f["files"][layer].as_str().unwrap();
            assert!(p.starts_with("cache/hybrid/render/t02-chibi@1/elbow-3q/all/480x270-preview/"), "{p}");
            assert!(dir.join(p).is_file(), "{p}");
        }
    }
    for sheet in ["sheet-light", "sheet-dark", "sheet-25"] {
        assert!(dir.join(json["outputs"]["sheets"][sheet].as_str().unwrap()).is_file());
    }
    for name in ["LAYER_ORDER", "JOINT_EXPOSURE"] {
        assert_eq!(render_check(&json, name)["status"], "VALIDATED", "{name}: {json}");
    }
    assert_eq!(render_check(&json, "IMAGE_ANCHOR")["status"], "FAILED");
    assert_eq!(render_check(&json, "EXPOSURE_ANCHOR")["status"], "NOT_RUN");
    let out = dir.join(json["outputs"]["dir"].as_str().unwrap());
    let index: Value =
        serde_json::from_slice(&std::fs::read(out.join("render.json")).unwrap()).unwrap();
    assert_eq!(index["schema"], "studio-hybrid/render@1");
    assert!(index["depthEncoding"].as_str().unwrap().contains("16 bit"));
    assert!(index["note"].as_str().unwrap().contains("chưa duyệt mỹ thuật"));
    let first = tree(&out);

    // Lần hai trúng cache; lần ba bỏ cache: cùng từng byte.
    let (_, again) = hybrid(&dir, &args);
    assert_eq!(again["cache"]["hits"], 4);
    assert_eq!(tree(&out), first, "trúng cache phải cho cùng byte");
    let mut fresh = args.to_vec();
    fresh.push("--no-cache");
    let (_, json3) = hybrid(&dir, &fresh);
    assert_eq!(json3["cache"]["rendered"], 4);
    assert_eq!(tree(&out), first, "dựng lại phải cho cùng byte");
    assert_eq!(json3["issues"], json["issues"]);
}

#[test]
fn render_layers_option_limits_outputs_and_rejects_unknown_layers() {
    let dir = workdir("layers");
    fixture(&dir, &["--case", "t02", "--proportion", "tall", "--with-art"]);
    let (code, json) = hybrid(
        &dir,
        &[
            "render", "--take", "t02-ink_tall@1", "--scene", "elbow-side", "--frames", "10",
            "--size", "480x270", "--layers", "final,depth", "--no-sheet",
        ],
    );
    assert!(code == 0 || code == 2, "{json}");
    let f = &json["outputs"]["frames"][0]["files"];
    assert!(f["final"].is_string() && f["depth"].is_string());
    assert!(f.get("ink").is_none() && f.get("region").is_none());
    assert!(json["outputs"]["sheets"].as_object().unwrap().is_empty());
    let (code, json) = hybrid(
        &dir,
        &["render", "--take", "t02-ink_tall@1", "--scene", "elbow-3q", "--layers", "final,normal"],
    );
    assert_eq!(code, 1, "{json}");
}

#[test]
fn back_camera_render_reports_need_drawing_and_placeholders() {
    let dir = workdir("back");
    fixture(&dir, &["--case", "t02", "--proportion", "tall", "--variant", "back-camera", "--with-art"]);
    let (code, json) = hybrid(
        &dir,
        &[
            "render", "--take", "t02-ink_tall@1", "--scene", "elbow-back", "--frames", "40",
            "--size", "480x270", "--no-sheet",
        ],
    );
    // Thiếu tranh là lỗi chặn của hình cuối: mã thoát 2 nhưng ảnh (có chỗ giữ) vẫn được ghi.
    assert_eq!(code, 2, "{json}");
    assert_eq!(json["status"], "NEED_DRAWING");
    assert!(json["needCount"].as_u64().unwrap() > 0);
    assert!(codes_of(&json).contains(&"NEED_DRAWING".to_string()));
    assert!(json["next"].as_str().unwrap().contains("drawing-request"));
    let p = json["outputs"]["frames"][0]["files"]["final"].as_str().unwrap();
    assert!(dir.join(p).is_file());
}

#[test]
fn render_refuses_static_blockers_without_writing_and_rejects_bad_usage() {
    let dir = workdir("refuse");
    fixture(&dir, &["--case", "t02", "--proportion", "tall", "--with-art"]);
    // Hỏng manifest: hai shot cùng camera id@version nhưng khác nội dung → PIN_CONFLICT (chặn).
    let path = dir.join("hybrid/project.json");
    let mut m: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let scenes = m["scenes"].as_array_mut().unwrap();
    let cam = scenes[0]["shots"][0]["camera"]["id"].clone();
    scenes[1]["shots"][0]["camera"]["id"] = cam;
    std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    let (code, json) = hybrid(&dir, &["render", "--take", "t02-ink_tall@1", "--scene", "elbow-3q"]);
    assert_eq!(code, 2, "{json}");
    assert!(json["refused"].is_string());
    assert!(!dir.join("cache/hybrid/render").exists(), "từ chối thì không ghi gì");

    let dir = workdir("usage");
    fixture(&dir, &["--case", "t02", "--proportion", "tall", "--with-art"]);
    for bad in [
        vec!["render", "--take", "t02-ink_tall@1", "--scene", "elbow-3q", "--size", "4000x4000"],
        vec!["render", "--take", "t02-ink_tall@1", "--scene", "nope"],
        vec!["render", "--take", "t02-ink_tall@1", "--scene", "elbow-3q", "--sheet", "--no-sheet"],
        vec!["render", "--take", "t02-ink_tall@1", "--scene", "elbow-3q", "--purpose", "final"],
        vec!["render", "--take", "t02-ink_tall@1", "--scene", "elbow-3q", "--range", "40:99"],
    ] {
        let (code, json) = hybrid(&dir, &bad);
        assert_eq!(code, 1, "{bad:?}: {json}");
    }
    assert!(!dir.join("cache/hybrid/render").exists());
}

#[test]
fn t03_render_measures_grip_after_deformation_on_both_shots() {
    let dir = workdir("t03");
    fixture(&dir, &["--case", "t03", "--proportion", "tall", "--with-art"]);
    for (shot, frames) in [("s01", "20,26,30"), ("s02", "40,53,60")] {
        let (code, json) = hybrid(
            &dir,
            &[
                "render", "--take", "t03-ink_tall@1", "--shot", shot, "--frames", frames,
                "--size", "480x270", "--no-sheet",
            ],
        );
        assert_eq!(code, 0, "{shot}: {json}");
        let anchor = render_check(&json, "IMAGE_ANCHOR");
        assert_eq!(anchor["status"], "VALIDATED", "{shot}: {anchor}");
        let names: Vec<&str> = anchor["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"grip.imagePx"), "{shot}: {names:?}");
    }
}

fn check_of<'a>(json: &'a Value, name: &str) -> &'a Value {
    json["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("thiếu {name}: {json}"))
}

/// Hồi quy review M2: báo cáo dựng gồm kiểm hình học (IK_REACH…, đặc tả M1), `--purpose export`
/// chạy cổng quyền (đặc tả m2), `--out` không xóa thư mục lạ (đúng đắn 11), cache bị sửa thì
/// dựng lại (đối kháng C7), dựng một khung lẻ cho cùng byte như dựng cả shot (đúng đắn 5).
#[test]
fn review_m2_render_gates_out_guard_cache_and_subrange() {
    let dir = workdir("gates");
    fixture(&dir, &["--case", "t02", "--proportion", "tall", "--with-art"]);
    let base = [
        "render", "--take", "t02-ink_tall@1", "--scene", "elbow-3q", "--size", "480x270",
        "--no-sheet",
    ];
    let with = |extra: &[&str]| -> Vec<String> {
        base.iter().chain(extra.iter()).map(|s| s.to_string()).collect()
    };
    let run = |args: &[String]| {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        hybrid(&dir, &a)
    };

    // Dựng cả shot (48 khung) rồi chỉ khung 28: cùng byte (tư thế suy biến + rung nét được làm
    // nóng từ đầu shot).
    let (code, full) = run(&with(&["--out", "cache/hybrid/out-full"]));
    assert_eq!(code, 0, "{full}");
    for name in ["IK_REACH", "FOOT_LOCK", "PROJECTION"] {
        assert_ne!(check_of(&full, name)["status"], "NOT_RUN", "{name}: {full}");
    }
    let (code, one) = run(&with(&["--frames", "28", "--out", "cache/hybrid/out-one", "--no-cache"]));
    assert_eq!(code, 0, "{one}");
    let pick = |dirname: &str| {
        std::fs::read(dir.join(format!("cache/hybrid/{dirname}/frame-0028/final.png"))).unwrap()
    };
    assert_eq!(pick("out-full"), pick("out-one"), "khung lẻ phải trùng byte khung trong lần dựng cả shot");

    // Cache bị sửa: digest lệch → dựng lại khung đó, đầu ra vẫn đúng byte.
    let cache = dir.join("cache/hybrid/render-cache");
    let mut victims: Vec<PathBuf> = std::fs::read_dir(&cache)
        .unwrap()
        .map(|e| e.unwrap().path().join("final.png"))
        .filter(|p| p.is_file())
        .collect();
    victims.sort();
    let victim = &victims[0];
    let mut bytes = std::fs::read(victim).unwrap();
    let n = bytes.len();
    bytes[n / 2] ^= 0x55;
    std::fs::write(victim, &bytes).unwrap();
    let before = tree(&dir.join("cache/hybrid/out-full"));
    let (_, again) = run(&with(&["--out", "cache/hybrid/out-full"]));
    assert_eq!(again["cache"]["rendered"], 1, "{}", again["cache"]);
    assert_eq!(again["cache"]["hits"], 47);
    assert_eq!(tree(&dir.join("cache/hybrid/out-full")), before);

    // --out vào thư mục dành riêng hay thư mục lạ: từ chối, không xóa gì.
    let artset = tree(&dir.join("cache/hybrid/artset"));
    let (code, json) = run(&with(&["--frames", "0", "--out", "cache/hybrid/artset"]));
    assert_eq!(code, 1, "{json}");
    assert_eq!(tree(&dir.join("cache/hybrid/artset")), artset);
    let stranger = dir.join("cache/hybrid/ghi-chu");
    std::fs::create_dir_all(&stranger).unwrap();
    std::fs::write(stranger.join("quan-trong.txt"), b"x").unwrap();
    let (code, json) = run(&with(&["--frames", "0", "--out", "cache/hybrid/ghi-chu"]));
    assert_eq!(code, 1, "{json}");
    assert!(stranger.join("quan-trong.txt").is_file());

    // Xuất: tài sản tranh thử chưa duyệt, quyền chưa đủ → cổng RIGHTS_PURPOSE từ chối dựng.
    let (code, json) = run(&with(&["--frames", "0", "--purpose", "export"]));
    assert_eq!(code, 2, "{json}");
    assert!(json["refused"].is_string(), "{json}");
    let rights: Vec<&Value> = json["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["check"] == "RIGHTS_PURPOSE" && i["severity"] == "block")
        .collect();
    assert!(!rights.is_empty(), "{json}");
    assert!(!dir.join("cache/hybrid/render/t02-ink_tall@1/elbow-3q/all/480x270-export").exists());
}
