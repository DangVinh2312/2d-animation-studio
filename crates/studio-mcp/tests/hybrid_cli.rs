//! Test tích hợp của `studio-mcp --project <dir> hybrid ...` chạy đúng binary thật.
//!
//! Mỗi test dùng thư mục riêng dưới `CARGO_TARGET_TMPDIR/hybrid-cli/<pid>-<tên>` (xóa trước khi
//! chạy) nên chạy song song an toàn và tất định, kể cả khi hai tiến trình test (hai agent, smoke
//! script cùng `cargo test`) chạy cùng lúc trên một repo.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_studio-mcp");

fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("hybrid-cli")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Chạy `hybrid <args>`: trả (mã thoát, JSON đã đọc, stdout thô). Stdout phải là ĐÚNG một tài
/// liệu JSON.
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
    let json: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout không phải JSON ({e}): {stdout}"));
    let code = out.status.code().unwrap();
    assert_eq!(json["exitCode"], code, "{json}");
    assert_eq!(json["ok"], code == 0);
    (code, json, stdout)
}

fn ok(project: &Path, args: &[&str]) -> Value {
    let (code, json, _) = hybrid(project, args);
    assert_eq!(code, 0, "hybrid {args:?}: {json}");
    json
}

fn read(project: &Path, rel: &Value) -> Vec<u8> {
    std::fs::read(project.join(rel.as_str().unwrap())).unwrap()
}

fn read_json(project: &Path, rel: &Value) -> Value {
    serde_json::from_slice(&read(project, rel)).unwrap()
}

fn check<'a>(json: &'a Value, name: &str) -> &'a Value {
    json["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("thiếu phép kiểm {name}"))
}

fn codes(json: &Value) -> Vec<String> {
    let mut v: Vec<String> = json["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["severity"] != "note")
        .map(|i| i["code"].as_str().unwrap().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

fn fixture(name: &str, args: &[&str]) -> PathBuf {
    let project = workdir(name).join("phim.studio");
    let mut all = vec!["fixture"];
    all.extend_from_slice(args);
    let json = ok(&project, &all);
    assert_eq!(json["files"][0], "project.json");
    project
}

#[test]
fn full_flow_on_both_proportions_never_rewrites_the_v5_project() {
    for (proportion, take) in [("tall", "t03-ink_tall@1"), ("chibi", "t03-chibi@1")] {
        let project = fixture(
            &format!("flow-{proportion}"),
            &["--case", "t03", "--proportion", proportion],
        );
        let v5 = std::fs::read(project.join("project.json")).unwrap();
        let manifest = std::fs::read(project.join("hybrid/project.json")).unwrap();
        let v5_json: Value = serde_json::from_slice(&v5).unwrap();
        assert_eq!(v5_json["version"], "5.0");
        assert_eq!(v5_json["settings"]["fps"], 24);
        assert_eq!(v5_json["scenes"][0]["duration"], 4.0);

        let inspect = ok(&project, &["inspect"]);
        assert_eq!(inspect["scenes"][0]["take"], take);
        assert_eq!(inspect["scenes"][0]["takeRange"]["frames"], serde_json::json!([0, 96]));
        assert_eq!(inspect["scenes"][0]["shots"].as_array().unwrap().len(), 2);
        assert_eq!(inspect["scenes"][0]["approval"], "draft");
        assert_eq!(inspect["library"]["characters"].as_array().unwrap().len(), 2);
        assert_eq!(inspect["library"]["props"][0]["ref"], "box@1");
        assert_eq!(inspect["v5"]["fps"], 24);

        let validate = ok(&project, &["validate"]);
        let report = &validate["report"];
        assert_eq!(check(report, "V5_LINK")["status"], "VALIDATED");
        assert_eq!(check(report, "UNIT_VECTORS")["status"], "VALIDATED");
        assert_eq!(check(report, "PROJECTION")["status"], "NOT_RUN");

        let solve = ok(&project, &["solve", "--take", take]);
        assert_eq!(solve["frameCount"], 96);
        assert!(solve["infeasible"].as_array().unwrap().is_empty());
        for name in ["IK_REACH", "FOOT_LOCK", "CONTACT_RESIDUAL", "NON_PENETRATION"] {
            assert_eq!(check(&solve, name)["status"], "VALIDATED", "{proportion} {name}");
        }
        // Hai người đứng yên: không có gì để so hướng đi → NOT_RUN, không phải VALIDATED.
        assert_eq!(check(&solve, "TRAVEL_DIRECTION")["status"], "NOT_RUN");
        let bone = solve["metrics"]["IK_REACH"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == "boneLengthRel")
            .unwrap();
        assert!(bone["max"].as_f64().unwrap() <= 0.005 && bone["p95"].is_number());
        assert!(bone["worstFrame"].is_number());
        let dir = solve["outputs"]["dir"].as_str().unwrap();
        assert_eq!(dir, format!("cache/hybrid/solve/{take}/0-96"));
        let solution = read_json(&project, &solve["outputs"]["solution"]);
        assert_eq!(solution["schema"], "studio-hybrid/solution@2");
        assert_eq!(solution["frames"].as_array().unwrap().len(), 96);
        assert!(solution["frames"][36]["actors"]["lan"]["bones"]["wrist.R"]["translation"]
            .is_array());
        assert_eq!(solution["inputsDigest"], solve["inputsDigest"]);
        assert_eq!(solution["inputs"]["take"], take);
        // Đọc lại được thành `TakeSolution` (M3 dùng lại cache).
        let path = project.join(solve["outputs"]["solution"].as_str().unwrap());
        let (inputs, back) = studio_mcp::hybrid::read_solution(&path).unwrap();
        assert_eq!(inputs["solver"], studio_hybrid::solve::SOLVER_VERSION);
        assert_eq!(back.frames.len(), 96);
        assert_eq!(back.frames[36].frame, 36);

        let preview = ok(
            &project,
            &["preview", "--take", take, "--frames", "0,36,47,48,74,95"],
        );
        for name in ["PROJECTION", "AXIS_SIDE", "CUT_CONTINUITY"] {
            assert_eq!(check(&preview, name)["status"], "VALIDATED", "{proportion} {name}");
        }
        let pngs = preview["outputs"]["frames"].as_array().unwrap();
        assert_eq!(pngs.len(), 6);
        assert_eq!(pngs[2]["shot"], "s02");
        for p in pngs {
            assert!(read(&project, &p["png"]).starts_with(b"\x89PNG\r\n\x1a\n"));
        }
        assert!(read(&project, &preview["outputs"]["sheet"]).starts_with(b"\x89PNG"));
        let f36 = &preview["frames"][1];
        assert_eq!(f36["frame"], 36);
        assert_eq!(f36["axis"]["declared"], "negative");
        assert!(f36["contacts"][0]["pixelError"].as_f64().unwrap() < 1e-6);

        let marks = ok(&project, &["export-landmarks", "--take", take]);
        assert_eq!(marks["frames"], serde_json::json!([0, 36, 47, 48, 74, 95]));
        let doc = read_json(&project, &marks["output"]);
        assert_eq!(doc["schema"], "studio-hybrid/landmarks@1");
        assert_eq!(doc["cameras"].as_array().unwrap().len(), 2);
        assert_eq!(doc["frames"][0]["views"].as_array().unwrap().len(), 2);

        assert_eq!(std::fs::read(project.join("project.json")).unwrap(), v5);
        assert_eq!(std::fs::read(project.join("hybrid/project.json")).unwrap(), manifest);
    }
}

#[test]
fn two_runs_give_identical_json_and_png_bytes() {
    let a = fixture("det-a", &["--case", "t03", "--proportion", "chibi"]);
    let b = fixture("det-b", &["--case", "t03", "--proportion", "chibi"]);
    for rel in ["project.json", "hybrid/project.json"] {
        assert_eq!(
            std::fs::read(a.join(rel)).unwrap(),
            std::fs::read(b.join(rel)).unwrap(),
            "{rel}"
        );
    }
    let args = ["preview", "--take", "t03-chibi@1", "--range", "34:44", "--size", "480x270"];
    let (_, first, out1) = hybrid(&a, &args);
    let (_, _, out2) = hybrid(&a, &args);
    assert_eq!(out1, out2);
    let (_, other, _) = hybrid(&b, &args);
    // Khác dự án chỉ khác trường `project`.
    let strip = |mut v: Value| {
        v.as_object_mut().unwrap().remove("project");
        serde_json::to_string(&v).unwrap()
    };
    assert_eq!(strip(first.clone()), strip(other.clone()));
    let frames = first["outputs"]["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 10);
    for (f, g) in frames.iter().zip(other["outputs"]["frames"].as_array().unwrap()) {
        assert_eq!(read(&a, &f["png"]), read(&b, &g["png"]));
    }
    assert_eq!(read(&a, &first["outputs"]["sheet"]), read(&b, &other["outputs"]["sheet"]));
    let solve = ["solve", "--take", "t03-chibi@1"];
    let (_, s1, o1) = hybrid(&a, &solve);
    let bytes1 = read(&a, &s1["outputs"]["solution"]);
    let (_, _, o2) = hybrid(&a, &solve);
    assert_eq!(o1, o2);
    assert_eq!(bytes1, read(&a, &s1["outputs"]["solution"]));
}

#[test]
fn a_sub_range_matches_the_same_frames_of_the_full_take() {
    let project = fixture("subrange", &["--case", "t03", "--proportion", "tall"]);
    let full = ok(&project, &["solve", "--take", "t03-ink_tall@1"]);
    let part = ok(&project, &["solve", "--take", "t03-ink_tall@1", "--range", "30:50"]);
    assert_eq!(part["outputs"]["dir"], "cache/hybrid/solve/t03-ink_tall@1/30-50");
    assert_eq!(part["frameCount"], 20);
    let full = read_json(&project, &full["outputs"]["solution"]);
    let part = read_json(&project, &part["outputs"]["solution"]);
    let full_frames = full["frames"].as_array().unwrap();
    let part_frames = part["frames"].as_array().unwrap();
    assert_eq!(part_frames[0]["frame"], 30);
    for f in part_frames {
        let i = f["frame"].as_u64().unwrap() as usize;
        assert_eq!(f, &full_frames[i], "khung {i}");
    }
    // Danh sách khung lẻ của preview cũng khớp mốc ảnh của khoảng liền.
    let one = ok(
        &project,
        &["preview", "--take", "t03-ink_tall@1", "--frames", "47", "--no-sheet"],
    );
    let many = ok(
        &project,
        &["preview", "--take", "t03-ink_tall@1", "--range", "40:50", "--no-sheet", "--no-frames"],
    );
    let f47 = many["frames"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["frame"] == 47)
        .unwrap();
    assert_eq!(&one["frames"][0], f47);
    assert!(many["outputs"]["frames"].as_array().unwrap().is_empty());
    assert!(many["outputs"]["sheet"].is_null());
}

#[test]
fn wrong_take_version_range_or_option_is_a_usage_error() {
    let project = fixture("errors", &["--case", "t03", "--proportion", "chibi"]);
    let v5 = std::fs::read(project.join("project.json")).unwrap();
    let cases: [(&[&str], &str); 10] = [
        (&["solve", "--take", "t03-tall@1"], "BAD_REFERENCE"),
        (&["solve", "--take", "t03-chibi@2"], "BAD_REFERENCE"),
        (&["solve", "--take", "t03-chibi"], "USAGE"),
        (&["solve"], "USAGE"),
        (&["solve", "--take", "t03-chibi@1", "--range", "90:97"], "RANGE_OUT_OF_TAKE"),
        (&["solve", "--take", "t03-chibi@1", "--range", "-1:3"], "RANGE_OUT_OF_TAKE"),
        (&["solve", "--take", "t03-chibi@1", "--range", "9:9"], "BAD_RANGE"),
        (
            &["preview", "--take", "t03-chibi@1", "--shot", "s01", "--frames", "40"],
            "RANGE_OUT_OF_TAKE",
        ),
        (&["preview", "--take", "t03-chibi@1", "--size", "2000x1000"], "USAGE"),
        (&["solve", "--take", "t03-chibi@1", "--frobnicate"], "USAGE"),
    ];
    for (args, code) in cases {
        let (exit, json, _) = hybrid(&project, args);
        assert_eq!(exit, 1, "{args:?}: {json}");
        assert_eq!(json["error"]["code"], code, "{args:?}: {json}");
        assert!(!json["error"]["message"].as_str().unwrap().is_empty());
    }
    let (exit, json, _) = hybrid(&project, &["teleport"]);
    assert_eq!((exit, json["error"]["code"].as_str()), (1, Some("USAGE")));
    // Không ghi đè dự án đã có khi thiếu --force.
    let (exit, json, _) = hybrid(&project, &["fixture", "--case", "t03", "--proportion", "tall"]);
    assert_eq!((exit, json["error"]["code"].as_str()), (1, Some("TARGET_EXISTS")));
    assert_eq!(std::fs::read(project.join("project.json")).unwrap(), v5);
    // Dự án không tồn tại.
    let missing = project.with_file_name("khong-co.studio");
    let (exit, json, _) = hybrid(&missing, &["inspect"]);
    assert_eq!((exit, json["error"]["code"].as_str()), (1, Some("IO_ERROR")));
    assert!(!missing.exists());
    // Trợ giúp.
    let help = ok(&project, &["help"]);
    assert!(help["commands"]["solve"].as_str().unwrap().contains("--take"));
}

#[test]
fn over_reach_copied_layout_exits_2_with_infeasible() {
    let project = fixture(
        "over-reach",
        &["--case", "t03", "--proportion", "chibi", "--variant", "copy-tall-layout"],
    );
    let (exit, json, _) = hybrid(&project, &["validate"]);
    assert_eq!(exit, 0, "lỗi tầm với chỉ lộ ra khi giải: {json}");
    let (exit, solve, _) = hybrid(&project, &["solve", "--take", "t03-chibi@1"]);
    assert_eq!(exit, 2, "{solve}");
    assert_eq!(solve["status"], "FAILED");
    assert_eq!(check(&solve, "IK_REACH")["status"], "INFEASIBLE");
    assert!(codes(&solve).contains(&"IK_TOO_FAR".to_string()), "{:?}", codes(&solve));
    let infeasible = solve["infeasible"].as_array().unwrap();
    let grip = infeasible
        .iter()
        .find(|i| i["constraint"] == "grip.A")
        .expect("grip.A phải vô nghiệm");
    assert_eq!(grip["kind"], "TOO_FAR");
    assert_eq!(grip["actor"], "lan");
    assert!(grip["shortfall"].as_f64().unwrap() > 0.1);
    assert!(grip["worstFrame"].is_number());
    // Lời giải vẫn được ghi để chẩn đoán.
    assert!(project.join(solve["outputs"]["solution"].as_str().unwrap()).is_file());
    let (exit, preview, _) = hybrid(
        &project,
        &["preview", "--take", "t03-chibi@1", "--frames", "36", "--no-sheet"],
    );
    assert_eq!(exit, 2);
    assert_eq!(check(&preview, "PROJECTION")["status"], "FAILED");
    assert!(codes(&preview).contains(&"LANDMARK_PIXEL_ERROR".to_string()));
}

#[test]
fn walk_fixture_solves_and_sinking_feet_block() {
    let clean = fixture("walk", &["--case", "t01", "--proportion", "tall"]);
    let v5: Value =
        serde_json::from_slice(&std::fs::read(clean.join("project.json")).unwrap()).unwrap();
    assert!((v5["scenes"][0]["duration"].as_f64().unwrap() - 124.0 / 24.0).abs() < 1e-12);
    ok(&clean, &["validate"]);
    let solve = ok(&clean, &["solve", "--take", "t01-ink_tall@1"]);
    assert_eq!(solve["frameCount"], 124);
    assert_eq!(check(&solve, "FOOT_LOCK")["status"], "VALIDATED");
    let sink = fixture(
        "walk-sink",
        &["--case", "t01", "--proportion", "chibi", "--variant", "sink"],
    );
    let (exit, json, _) = hybrid(&sink, &["solve", "--take", "t01-chibi@1"]);
    assert_eq!(exit, 2, "{json}");
    assert_eq!(check(&json, "IK_REACH")["status"], "INFEASIBLE");
    let (exit, json, _) = hybrid(
        &sink,
        &["fixture", "--case", "t03", "--proportion", "chibi", "--variant", "sink", "--force"],
    );
    assert_eq!((exit, json["error"]["code"].as_str()), (1, Some("USAGE")));
}

// ---------------------------------------------------------------------------------------------
// Hồi quy cho các phát hiện review M1.

/// `--out` không được thoát khỏi thư mục công việc: không ghi đè `project.json` v5, manifest hay
/// thứ gì ngoài dự án.
#[test]
fn out_paths_cannot_escape_the_work_directory() {
    let project = fixture("out-escape", &["--case", "t03", "--proportion", "tall"]);
    let v5 = std::fs::read(project.join("project.json")).unwrap();
    let manifest = std::fs::read(project.join("hybrid/project.json")).unwrap();
    let outside = project.parent().unwrap().join("escaped-out");
    let abs_v5 = project.join("project.json");
    let cases: Vec<Vec<String>> = vec![
        vec!["export-landmarks".into(), "--out".into(), "project.json".into()],
        vec!["export-landmarks".into(), "--out".into(), "hybrid/project.json".into()],
        vec!["export-landmarks".into(), "--out".into(), abs_v5.display().to_string()],
        vec!["solve".into(), "--out".into(), "../escaped-out".into()],
        vec!["solve".into(), "--out".into(), outside.display().to_string()],
        vec!["solve".into(), "--out".into(), "cache/hybrid/../../hybrid".into()],
        vec!["preview".into(), "--out".into(), "hybrid".into(), "--frames".into(), "0".into()],
    ];
    for mut args in cases {
        args.splice(1..1, ["--take".to_string(), "t03-ink_tall@1".to_string()]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (exit, json, _) = hybrid(&project, &refs);
        assert_eq!(exit, 1, "{args:?}: {json}");
        assert_eq!(json["error"]["code"], "USAGE", "{args:?}");
    }
    assert!(!outside.exists());
    assert_eq!(std::fs::read(project.join("project.json")).unwrap(), v5);
    assert_eq!(std::fs::read(project.join("hybrid/project.json")).unwrap(), manifest);
    // Trong thư mục công việc thì được, kể cả đường dẫn tuyệt đối trỏ vào đó.
    let json = ok(
        &project,
        &["solve", "--take", "t03-ink_tall@1", "--range", "0:2", "--out", "cache/hybrid/mine"],
    );
    assert_eq!(json["outputs"]["dir"], "cache/hybrid/mine");
    let abs = project.join("cache/hybrid/abs.json");
    let json = ok(
        &project,
        &["export-landmarks", "--take", "t03-ink_tall@1", "--out", abs.to_str().unwrap()],
    );
    assert_eq!(json["output"], "cache/hybrid/abs.json");
}

/// ID cảnh/shot sửa tay trong manifest (không bị băm) không được dẫn đường ghi ra ngoài cache.
#[test]
fn scene_and_shot_ids_cannot_traverse_paths() {
    let project = fixture("id-traversal", &["--case", "t03", "--proportion", "tall"]);
    let v5 = std::fs::read(project.join("project.json")).unwrap();
    let path = project.join("hybrid/project.json");
    let mut m: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    m["scenes"][0]["sceneId"] = "../../../../project".into();
    std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    let (exit, json, _) = hybrid(&project, &["validate"]);
    assert_eq!(exit, 2, "{json}");
    assert!(codes(&json["report"]).contains(&"BAD_ID".to_string()), "{json}");
    for args in [
        &["export-landmarks", "--take", "t03-ink_tall@1"][..],
        &["preview", "--take", "t03-ink_tall@1", "--frames", "0", "--no-sheet"][..],
    ] {
        let (exit, json, _) = hybrid(&project, args);
        assert_eq!(exit, 2, "{args:?}: {json}");
        assert_eq!(json["error"]["code"], "BAD_ID", "{args:?}: {json}");
    }
    assert_eq!(std::fs::read(project.join("project.json")).unwrap(), v5);
    // ID shot có ký tự không hợp lệ trên Windows.
    m["scenes"][0]["sceneId"] = "handoff".into();
    m["scenes"][0]["shots"][0]["id"] = "s01:ads".into();
    std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    let (exit, json, _) = hybrid(&project, &["validate"]);
    assert_eq!(exit, 2, "{json}");
    assert!(codes(&json["report"]).contains(&"BAD_ID".to_string()));
}

/// `export-landmarks` không xuất tệp mốc vô nghĩa khi camera/shot hỏng (cùng các ca mà
/// `validate`/`preview` đã chặn), và không ghi tệp nào.
#[test]
fn export_landmarks_refuses_broken_cameras() {
    let base = fixture("landmarks-cam", &["--case", "t03", "--proportion", "tall"]);
    let path = base.join("hybrid/project.json");
    let original: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let cases: [(&str, fn(&mut Value)); 5] = [
        ("ortho-h0", |m| m["scenes"][0]["shots"][0]["camera"]["projection"]["height"] = 0.into()),
        ("img-w0", |m| m["scenes"][0]["shots"][0]["camera"]["image"]["width"] = 0.into()),
        ("near-gt-far", |m| {
            m["scenes"][0]["shots"][0]["camera"]["projection"]["near"] = 50.0.into();
            m["scenes"][0]["shots"][0]["camera"]["projection"]["far"] = 1.0.into();
        }),
        ("persp-f0", |m| {
            m["scenes"][0]["shots"][0]["camera"]["projection"] = serde_json::json!({
                "kind": "perspective", "near": 0.1, "far": 30.0,
                "fx": 0.0, "fy": 0.0, "cx": 960.0, "cy": 540.0
            })
        }),
        ("shots-empty", |m| m["scenes"][0]["shots"] = serde_json::json!([])),
    ];
    for (name, f) in cases {
        let mut m = original.clone();
        f(&mut m);
        std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(base.join("cache"));
        let (exit, json, _) = hybrid(&base, &["export-landmarks", "--take", "t03-ink_tall@1"]);
        assert_eq!(exit, 2, "{name}: {json}");
        assert!(json["error"]["code"].is_string(), "{name}: {json}");
        assert!(!base.join("cache").exists(), "{name}: không được ghi tệp");
    }
}

/// Không có `--frames`: danh sách mặc định (chọn cho T03) không trúng cảnh thì dùng khung đầu,
/// giữa, cuối của cảnh thay vì báo `USAGE` khó hiểu.
#[test]
fn landmark_default_frames_fall_back_to_the_scene() {
    let project = fixture("landmarks-default", &["--case", "t01", "--proportion", "chibi"]);
    let path = project.join("hybrid/project.json");
    let mut m: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    // Cảnh và shot chỉ còn khung 100–124 (tick 200000–248000).
    m["scenes"][0]["takeRange"] = serde_json::json!({"start": 200000, "end": 248000});
    m["scenes"][0]["shots"][0]["range"] = serde_json::json!({"start": 200000, "end": 248000});
    std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    // Cảnh v5 liên kết phải dài đúng 24 khung (1 s) để báo cáo tĩnh không chặn.
    let v5_path = project.join("project.json");
    let mut v5: Value = serde_json::from_slice(&std::fs::read(&v5_path).unwrap()).unwrap();
    v5["scenes"][0]["duration"] = 1.0.into();
    std::fs::write(&v5_path, serde_json::to_vec_pretty(&v5).unwrap()).unwrap();
    let json = ok(&project, &["export-landmarks", "--take", "t01-chibi@1"]);
    assert_eq!(json["frames"], serde_json::json!([100, 111, 123]));
}

/// Hai chế độ giải không ghi đè cache của nhau; digest đầu vào đổi khi tùy chọn đổi.
#[test]
fn solve_cache_key_separates_modes_and_digests_inputs() {
    let project = fixture("cache-key", &["--case", "t01", "--proportion", "tall"]);
    let enforced = ok(&project, &["solve", "--take", "t01-ink_tall@1", "--range", "0:30"]);
    let measured = ok(
        &project,
        &["solve", "--take", "t01-ink_tall@1", "--range", "0:30", "--measure-supports"],
    );
    assert_eq!(enforced["outputs"]["dir"], "cache/hybrid/solve/t01-ink_tall@1/0-30");
    assert_eq!(measured["outputs"]["dir"], "cache/hybrid/solve/t01-ink_tall@1/0-30-measured");
    assert_ne!(enforced["inputsDigest"], measured["inputsDigest"]);
    let a = read_json(&project, &enforced["outputs"]["solution"]);
    let b = read_json(&project, &measured["outputs"]["solution"]);
    assert_eq!(a["options"]["enforceSupports"], true);
    assert_eq!(b["options"]["enforceSupports"], false);
}

