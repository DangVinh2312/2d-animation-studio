//! Test tích hợp M2 bước II: `hybrid drawing-request` (chọn tranh theo góc/tư thế/nắm, phiếu yêu
//! cầu vẽ), `fixture --variant high-camera`, phần `art` của `inspect`. Chạy đúng binary thật, thư
//! mục riêng theo pid dưới `CARGO_TARGET_TMPDIR/hybrid-select-cli/`. Tranh là tranh thử do dự án
//! sở hữu, chưa duyệt mỹ thuật.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use studio_hybrid::contract::DrawingRequestContract;
use studio_hybrid::Fps;

const BIN: &str = env!("CARGO_BIN_EXE_studio-mcp");

fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("hybrid-select-cli")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("phim.studio")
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

fn ok(project: &Path, args: &[&str]) -> Value {
    let (code, json) = hybrid(project, args);
    assert_eq!(code, 0, "hybrid {args:?}: {json}");
    json
}

fn status<'a>(json: &'a Value, name: &str) -> &'a Value {
    &json["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("thiếu phép kiểm {name}"))["status"]
}

fn read(project: &Path, rel: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(project.join(rel)).unwrap()).unwrap()
}

fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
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

fn ids(json: &Value) -> Vec<String> {
    json["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn clean_t03_selects_every_region_without_tickets_and_is_deterministic() {
    for (proportion, take) in [("tall", "t03-ink_tall@1"), ("chibi", "t03-chibi@1")] {
        let project = workdir(&format!("clean-{proportion}"));
        ok(&project, &["fixture", "--case", "t03", "--proportion", proportion, "--with-art"]);
        let a = ok(&project, &["drawing-request", "--take", take]);
        assert_eq!(a["status"], "VALIDATED", "{proportion}");
        assert_eq!(a["needCount"], 0);
        assert!(ids(&a).is_empty());
        assert_eq!(status(&a, "VIEW_DOMAIN_COVERAGE"), "VALIDATED");
        assert_eq!(status(&a, "LAYER_PLAN"), "VALIDATED");
        // Hình cuối chưa dựng: phép đo trên hình vẫn NOT_RUN.
        assert_eq!(status(&a, "LAYER_ORDER"), "NOT_RUN");
        let dir = format!("cache/hybrid/requests/{take}/handoff");
        assert_eq!(a["outputs"]["dir"], dir);
        let plan = read(&project, &format!("{dir}/plan.json"));
        assert_eq!(plan["schema"], "studio-hybrid/view-plan@1");
        assert_eq!(plan["frames"].as_array().unwrap().len(), 96);
        let f10 = &plan["frames"][10];
        let regions = f10["regions"].as_array().unwrap();
        let hand = regions
            .iter()
            .find(|r| r["entity"] == "lan" && r["region"] == "hand.R")
            .unwrap();
        assert_eq!(hand["drawing"], "lan.hand.R.side.grip@1");
        let layers: Vec<String> = f10["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                let part = |k: &str| l[k].as_str().unwrap().to_string();
                format!("{}/{}/{}", part("entity"), part("region"), part("layer"))
            })
            .collect();
        let at = |s: &str| layers.iter().position(|l| l == s).unwrap();
        // Lòng tay áp mặt trước hộp (phía máy): cả lòng và ngón nằm trước hộp.
        assert!(at("box/box/box") < at("lan/hand.R/palm"));
        assert!(at("box/box/box") < at("lan/hand.R/fingers"));
        assert!(f10["fingers"].as_array().is_none_or(|a| a.is_empty()));
        let before = tree(&project.join(&dir));
        let b = ok(&project, &["drawing-request", "--take", take]);
        assert_eq!(a, b);
        assert_eq!(before, tree(&project.join(&dir)));
        // inspect: tóm tắt tranh theo chủ.
        let ins = ok(&project, &["inspect"]);
        assert_eq!(ins["art"]["lan@1"]["drawings"], 18);
        assert_eq!(ins["art"]["lan@1"]["regions"]["hand.R"], 4);
        assert_eq!(ins["art"]["lan@1"]["drafts"], 1);
        assert_eq!(ins["art"]["box@1"]["approved"], 0);
    }
}

#[test]
fn high_camera_writes_contract_tickets_for_the_raised_shot() {
    let project = workdir("high");
    let fx = ok(
        &project,
        &["fixture", "--case", "t03", "--proportion", "chibi", "--variant", "high-camera", "--with-art"],
    );
    assert_eq!(fx["variant"], "high-camera");
    let all = ok(&project, &["drawing-request", "--take", "t03-chibi@1"]);
    assert_eq!(all["status"], "NEED_DRAWING");
    assert_eq!(status(&all, "VIEW_DOMAIN_COVERAGE"), "NEED_DRAWING");
    let mut want: Vec<String> = ["lan", "minh"]
        .iter()
        .flat_map(|a| ["head", "leg.L", "leg.R", "torso"].map(|r| format!("need-{a}-{r}-view-0040-0095")))
        .collect();
    // Tranh hộp chỉ phủ pitch [−15°, 15°] (vẽ ngang tầm): máy cao 60° cũng cần tranh hộp, thay vì
    // dùng tranh nhìn ngang lệch góc hộp ~87 px (review M2, đúng đắn 13).
    want.push("need-box-box-view-0040-0095".to_string());
    want.sort();
    let mut got = ids(&all);
    got.sort();
    assert_eq!(got, want);
    let dir = "cache/hybrid/requests/t03-chibi@1/handoff";
    let index = read(&project, &format!("{dir}/index.json"));
    assert_eq!(index["requests"].as_array().unwrap().len(), 7);
    for r in index["requests"].as_array().unwrap() {
        let text = std::fs::read_to_string(project.join(r["request"].as_str().unwrap())).unwrap();
        let contract: DrawingRequestContract = serde_json::from_str(&text).unwrap();
        assert_eq!(contract.span, [40, 96]);
        let back = contract.to_request(Fps::F24).unwrap();
        assert_eq!(back.id, r["id"].as_str().unwrap());
        assert!(contract.view.contains("pitch 55…65°"), "{}", contract.view);
        let runtime = read(&project, r["runtime"].as_str().unwrap());
        assert_eq!(runtime["domain"]["pitchDeg"], serde_json::json!([55.0, 65.0]));
        // Hộp đổi hướng khi được trao nên phiếu hộp có thêm khung mẫu giữa đoạn.
        let frames = runtime["frames"].as_array().unwrap().clone();
        if r["id"] == "need-box-box-view-0040-0095" {
            assert_eq!(frames.first(), Some(&serde_json::json!(40)));
            assert_eq!(frames.last(), Some(&serde_json::json!(95)));
        } else {
            assert_eq!(frames, serde_json::json!([40, 67, 95]).as_array().unwrap().clone());
        }
        for png in r["pngs"].as_array().unwrap() {
            let bytes = std::fs::read(project.join(png.as_str().unwrap())).unwrap();
            assert_eq!(&bytes[1..4], b"PNG");
        }
        let lm = read(&project, r["landmarks"].as_str().unwrap());
        assert_eq!(lm["frames"].as_array().unwrap().len(), frames.len());
    }
    let issue = all["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["code"] == "NEED_DRAWING" && i["ids"][1] == "lan" && i["ids"][2] == "torso")
        .unwrap();
    assert_eq!(issue["worstFrame"], 40);
    assert_eq!(issue["check"], "VIEW_DOMAIN_COVERAGE");
    let full_plan = read(&project, &format!("{dir}/plan.json"));

    // Đoạn con giữa shot s02: giải lại từ đầu shot (40), kế hoạch khung 50..60 trùng lần chạy cả
    // take; phiếu cũ bị thay bằng phiếu của đoạn con.
    let sub = ok(&project, &["drawing-request", "--take", "t03-chibi@1", "--range", "50:60"]);
    assert_eq!(sub["frames"]["solvedFrom"], 40);
    assert!(ids(&sub).iter().all(|id| id.ends_with("-0050-0059")));
    assert_eq!(ids(&sub).len(), 7);
    let sub_plan = read(&project, &format!("{dir}/plan.json"));
    let sub_frames = sub_plan["frames"].as_array().unwrap();
    assert_eq!(sub_frames.len(), 10);
    for f in sub_frames {
        let n = f["frame"].as_i64().unwrap() as usize;
        assert_eq!(f, &full_plan["frames"][n], "khung {n}");
    }
    let left: Vec<String> = std::fs::read_dir(project.join(dir).join("requests"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.iter().all(|n| n.ends_with("-0050-0059")), "{left:?}");

    // Xuất: tranh thử còn ở mức nháp → mọi vùng bị loại khỏi lần dựng xuất.
    let export = ok(
        &project,
        &["drawing-request", "--take", "t03-chibi@1", "--shot", "s01", "--purpose", "export"],
    );
    assert_eq!(export["status"], "NEED_DRAWING");
    assert!(ids(&export).iter().any(|id| id == "need-box-box-excluded-0000-0039"));
}

#[test]
fn project_without_art_gets_one_ticket_per_actor() {
    let project = workdir("no-art");
    ok(&project, &["fixture", "--case", "t01", "--proportion", "chibi"]);
    let ins = ok(&project, &["inspect"]);
    let take = ins["takes"][0]["ref"].as_str().unwrap().to_string();
    let r = ok(&project, &["drawing-request", "--take", &take]);
    assert_eq!(r["status"], "NEED_DRAWING");
    assert!(!ids(&r).is_empty());
    assert!(ids(&r).iter().all(|id| id.contains("-all-view-")), "{:?}", ids(&r));
}

#[test]
fn drawing_request_usage_errors() {
    let project = workdir("usage");
    ok(&project, &["fixture", "--case", "t03", "--proportion", "tall", "--with-art"]);
    let (code, j) = hybrid(&project, &["drawing-request", "--take", "t03-ink_tall@1", "--purpose", "film"]);
    assert_eq!(code, 1, "{j}");
    let (code, j) = hybrid(&project, &["drawing-request", "--take", "t03-ink_tall@1", "--range", "90:120"]);
    assert_eq!(code, 1);
    assert_eq!(j["error"]["code"], "RANGE_OUT_OF_TAKE");
    let (code, _) = hybrid(&project, &["drawing-request"]);
    assert_eq!(code, 1);
    let (code, _) = hybrid(&project, &["drawing-request", "--take", "t03-ink_tall@1", "--out", "../x"]);
    assert_eq!(code, 1);
    let other = workdir("usage-t01");
    let (code, j) = hybrid(&other, &["fixture", "--case", "t01", "--proportion", "tall", "--variant", "high-camera"]);
    assert_eq!(code, 1, "{j}");
    let help = ok(&project, &["help"]);
    assert!(help["commands"]["drawing-request"].as_str().unwrap().contains("--purpose"));
}

#[test]
fn q_camera_gives_the_second_shot_a_different_view_direction() {
    // Review M2 (đặc tả, SPEC 833): shot s02 nhìn từ hướng khác s01 (xoay 30°, nâng 15°).
    let project = workdir("qcam");
    let fx = ok(
        &project,
        &["fixture", "--case", "t03", "--proportion", "tall", "--variant", "q-camera", "--with-art"],
    );
    assert_eq!(fx["variant"], "q-camera");
    let all = ok(&project, &["drawing-request", "--take", "t03-ink_tall@1"]);
    assert_eq!(all["status"], "VALIDATED", "{all}");
    let plan = read(&project, "cache/hybrid/requests/t03-ink_tall@1/handoff/plan.json");
    let torso = |frame: i64, who: &str| -> (f64, f64) {
        let f = plan["frames"].as_array().unwrap().iter().find(|f| f["frame"] == frame).unwrap();
        let r = f["regions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["entity"] == who && r["region"] == "torso")
            .unwrap();
        (r["yawDeg"].as_f64().unwrap(), r["pitchDeg"].as_f64().unwrap())
    };
    let (y1, p1) = torso(10, "lan");
    let (y2, p2) = torso(60, "lan");
    assert!((y1 - y2).abs() > 25.0 && (p2 - p1) > 10.0, "{y1} {p1} → {y2} {p2}");
}
