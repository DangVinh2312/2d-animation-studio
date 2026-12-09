//! Bản A — đường cơ sở M0: dựng cảnh "Lan trao hộp cho Minh" (96 khung, 24 fps, 1920×1080)
//! CHỈ bằng bộ lệnh v5 hiện có (`studio_core::Command` qua `Studio::exec`), rồi đo thời gian đợi,
//! đếm lệnh/tham số, đo hình học qua `studio_renderer::layout` và áp bốn yêu cầu sửa chuẩn.
//!
//! Chạy: `cargo run --release -p studio-exporter --example baseline_a`
//!
//! Kết quả tất định (ảnh, số đo hình học, dự án đã chuẩn hóa ID) ghi vào `docs/nghiem-thu/baseline-A/`;
//! số đo thời gian (phụ thuộc máy) ghi vào `target/baseline-A/timing.json`.
//!
//! Vì sao là HAI cảnh nối bằng cut: trong v5 `attach` của đạo cụ là cố định cho cả cảnh, `fly` chỉ có một
//! đoạn, đạo cụ không có khoảng hiện/ẩn — nên không thể đổi chủ hộp trong một cảnh. Cách gần nhất là
//! cảnh 1 (hộp gắn tay Lan) cắt sang cảnh 2 (hộp gắn tay Minh) trong lúc hai tay cùng ở điểm gặp.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use studio_core::{new_project, parse_project, ArtStyle, Command, Project, Studio};
use studio_renderer::{layout, Opts, Pixmap, Renderer};

const FPS: u32 = 24;
const FRAMES: u32 = 96;
/// Khung đầu của cảnh 2 = lúc hộp đổi từ `attach` tay Lan sang `attach` tay Minh.
const CUT: u32 = 40;
/// Minh chạm hộp (hai tay cùng giữ trong `[TOUCH, RELEASE)`).
const TOUCH: u32 = 36;
/// Lan bắt đầu nhả hộp.
const RELEASE: u32 = 48;
/// Minh bắt đầu kéo hộp về phía mình.
const PULL: u32 = 56;
/// Thời gian trộn vào/ra CỐ ĐỊNH của `set_interaction` trong renderer (giây) — không có tham số.
const BLEND: f64 = 0.3;
const KEY_FRAMES: [u32; 6] = [0, 36, 47, 48, 74, 95];
const GROUND: f64 = 864.0;
/// Khoảng cách hai người (px sân khấu). Đổi bằng biến môi trường BASELINE_A_GAP khi dò dàn dựng.
const GAP: f64 = 190.0;
/// Bù tay cho hold_hands: điểm gặp nằm ngang hông (hằng số của renderer) nên người cao không với tới
/// nếu không tự khuỵu gối và chúi người. Đơn vị: hông theo chiều dài chân, ngả thân theo radian.
const MINH_CROUCH: f64 = 0.14;
const MINH_LEAN: f64 = 0.22;
const LAN_LEAN: f64 = 0.18;
/// Độ ngả thân sẵn có của dáng `carry`.
const CARRY_LEAN: f64 = 0.05;
/// Camera trung hai người (cùng một khung cho cả hai cảnh).
const CAM: (f64, f64, f64) = (960.0, 668.0, 2.3);

fn env_f64(key: &str, default: f64) -> f64 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn gap() -> f64 {
    env_f64("BASELINE_A_GAP", GAP)
}

fn minh_crouch() -> f64 {
    env_f64("BASELINE_A_CROUCH", MINH_CROUCH)
}

fn minh_lean() -> f64 {
    env_f64("BASELINE_A_MINH_LEAN", MINH_LEAN)
}

fn lan_lean() -> f64 {
    env_f64("BASELINE_A_LAN_LEAN", LAN_LEAN)
}

const REST_L: [f64; 2] = [-0.22, 0.9];
const REST_R: [f64; 2] = [0.22, 0.9];
const CARRY: [f64; 2] = [0.62, 0.42];

fn pose_key(
    se: &mut Session,
    ph: &'static str,
    scene: &str,
    actor: &str,
    time: f64,
    bone: &str,
    v: [f64; 2],
) {
    se.run(
        ph,
        "set_rig_pose",
        json!({ "sceneId": scene, "actorId": actor, "time": time, "bone": bone, "x": v[0], "y": v[1] }),
    );
}

fn t_of(frame: u32) -> f64 {
    frame as f64 / FPS as f64
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// ---------------------------------------------------------------------------------------------
// Phiên lệnh: mọi thay đổi đi qua Studio::exec và được ghi sổ (tool, số tham số, thời gian máy)
// ---------------------------------------------------------------------------------------------

struct Call {
    phase: &'static str,
    tool: String,
    params: usize,
    payload_bytes: usize,
    micros: f64,
}

struct Session {
    studio: Studio,
    log: Vec<Call>,
}

impl Session {
    /// Tương đương tool host `new_project` (phim trắng, một cảnh rỗng) — tính là một lệnh 4 tham số.
    fn new_blank(title: &str) -> Self {
        let t = Instant::now();
        let mut p = new_project(ArtStyle::AnimaticInk, 1920, 1080, title);
        p.scenes[0].actors.clear();
        p.assets.characters.clear();
        let call = Call {
            phase: "khoi-tao",
            tool: "new_project (host)".into(),
            params: 4,
            payload_bytes: 0,
            micros: t.elapsed().as_secs_f64() * 1e6,
        };
        Self { studio: Studio::new(p), log: vec![call] }
    }

    fn fork(&self) -> Self {
        Self { studio: Studio::new(self.studio.project.clone()), log: vec![] }
    }

    fn run(&mut self, phase: &'static str, tool: &str, args: Value) -> Value {
        let params = args.as_object().map_or(0, |o| o.len());
        let payload_bytes = args.to_string().len();
        let cmd: Command = serde_json::from_value(json!({ "tool": tool, "args": args }))
            .unwrap_or_else(|e| panic!("{tool}: tham số không hợp lệ: {e}"));
        let t = Instant::now();
        let out = self.studio.exec(cmd).unwrap_or_else(|e| panic!("{tool}: lệnh bị từ chối: {e}"));
        let micros = t.elapsed().as_secs_f64() * 1e6;
        self.log.push(Call { phase, tool: tool.into(), params, payload_bytes, micros });
        out
    }
}

fn id_of(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_else(|| panic!("thiếu trường {key} trong kết quả lệnh")).to_string()
}

struct Ids {
    s1: String,
    s2: String,
    lan1: String,
    minh1: String,
    lan2: String,
    minh2: String,
}

/// Dựng bản A. Trả về ID thô (do `uid()` sinh theo đồng hồ) để các yêu cầu sửa gọi lệnh tiếp.
fn build(se: &mut Session) -> Ids {
    // v5 không có lệnh đổi fps: phải thay cả dự án bằng set_project (đường của UI).
    let mut pj = serde_json::to_value(&se.studio.project).expect("dự án không tuần tự hóa được");
    pj["settings"]["fps"] = json!(FPS);
    se.run("khoi-tao", "set_project", json!({ "project": pj, "checkpoint": true }));
    let first = se.studio.project.scenes[0].id.clone();
    let (d1, d2) = (t_of(CUT), t_of(FRAMES - CUT));
    let (white, black) = ("#ffffff", "#111111");
    let (lan_x, minh_x) = (CAM.0 - gap() / 2.0, CAM.0 + gap() / 2.0);

    // ---- Cảnh 1 [0, CUT): Lan bưng hộp, đưa ra; Minh với tay tới, chạm ở khung TOUCH ----
    let ph = "canh-1";
    let s1 = id_of(
        &se.run(
            ph,
            "create_scene",
            json!({ "name": "Lan đưa hộp", "backgroundId": "blank", "duration": d1, "transition": "cut" }),
        ),
        "sceneId",
    );
    let lan = se.run(
        ph,
        "spawn_character",
        json!({ "sceneId": s1, "name": "Lan", "hair": black, "hairStyle": "long", "build": "slim",
            "top": white, "bottom": black, "x": lan_x, "y": GROUND }),
    );
    let minh = se.run(
        ph,
        "spawn_character",
        json!({ "sceneId": s1, "name": "Minh", "hair": black, "hairStyle": "short", "build": "tall",
            "top": white, "bottom": white, "x": minh_x, "y": GROUND, "flipX": true }),
    );
    let (lan1, minh1) = (id_of(&lan, "actorId"), id_of(&minh, "actorId"));
    let (lan_ch, minh_ch) = (id_of(&lan, "characterId"), id_of(&minh, "characterId"));
    // Không có đạo cụ "hộp": gần nhất là "cake" (khối chữ nhật bo góc trên đĩa, có nến) — "hộp bánh".
    let box1 = id_of(
        &se.run(
            ph,
            "spawn_prop",
            json!({ "sceneId": s1, "propId": "cake", "attachToActorId": lan1, "hand": "R", "scale": 0.6 }),
        ),
        "propInstId",
    );
    se.run(
        ph,
        "set_character_orientation",
        json!({ "sceneId": s1, "actorId": lan1, "view": "three_quarter", "lookAtTargetId": minh1 }),
    );
    se.run(
        ph,
        "set_character_orientation",
        json!({ "sceneId": s1, "actorId": minh1, "view": "three_quarter", "lookAtTargetId": box1 }),
    );
    se.run(
        ph,
        "play_action",
        json!({ "sceneId": s1, "actorId": lan1, "actionName": "carry", "startTime": 0.0,
            "endTime": d1, "expression": "happy" }),
    );
    // Minh đứng chờ. Dùng `carry` + keyframe hai tay buông thay cho `idle`: renderer cộng một độ lệch
    // dáng ngẫu nhiên THEO CẢNH cho idle/talk, làm đầu và tay giật 8–11 px ở cú cắt (đã đo, xem tài liệu).
    se.run(
        ph,
        "play_action",
        json!({ "sceneId": s1, "actorId": minh1, "actionName": "carry", "startTime": 0.0,
            "endTime": d1, "expression": "neutral" }),
    );
    pose_key(se, ph, &s1, &minh1, 0.0, "hL", REST_L);
    pose_key(se, ph, &s1, &minh1, 0.0, "hR", REST_R);
    // "Đưa–nhận" không có trong InteractKind: gần nhất là hold_hands (hai tay gặp nhau ở giữa).
    // Khai báo riêng cho từng người để chỉnh được thời điểm của từng tay.
    let arrive = t_of(TOUCH) - BLEND;
    se.run(
        ph,
        "set_interaction",
        json!({ "sceneId": s1, "actorId": lan1, "targetActorId": minh1, "kind": "hold_hands",
            "startTime": arrive, "endTime": d1 }),
    );
    se.run(
        ph,
        "set_interaction",
        json!({ "sceneId": s1, "actorId": minh1, "targetActorId": lan1, "kind": "hold_hands",
            "startTime": arrive, "endTime": d1 }),
    );
    // Bù tay để hai bàn tay gặp được nhau: Minh khuỵu gối + chúi người, Lan chúi nhẹ.
    pose_key(se, ph, &s1, &minh1, arrive, "hip", [0.0, 0.0]);
    pose_key(se, ph, &s1, &minh1, t_of(TOUCH), "hip", [0.0, minh_crouch()]);
    pose_key(se, ph, &s1, &minh1, arrive, "lean", [0.0, 0.0]);
    pose_key(se, ph, &s1, &minh1, t_of(TOUCH), "lean", [minh_lean(), 0.0]);
    pose_key(se, ph, &s1, &lan1, arrive, "lean", [CARRY_LEAN, 0.0]);
    pose_key(se, ph, &s1, &lan1, t_of(TOUCH), "lean", [lan_lean(), 0.0]);
    se.run(ph, "set_camera", json!({ "sceneId": s1, "x": CAM.0, "y": CAM.1, "zoom": CAM.2 }));

    // ---- Cảnh 2 [CUT, 96): hộp gắn tay Minh; Lan nhả ở RELEASE, Minh kéo hộp về ở PULL ----
    let ph = "canh-2";
    let s2 = id_of(
        &se.run(
            ph,
            "create_scene",
            json!({ "name": "Minh nhận hộp", "backgroundId": "blank", "duration": d2, "transition": "cut" }),
        ),
        "sceneId",
    );
    let lan2 = id_of(
        &se.run(
            ph,
            "spawn_character",
            json!({ "sceneId": s2, "characterId": lan_ch, "x": lan_x, "y": GROUND }),
        ),
        "actorId",
    );
    let minh2 = id_of(
        &se.run(
            ph,
            "spawn_character",
            json!({ "sceneId": s2, "characterId": minh_ch, "x": minh_x, "y": GROUND, "flipX": true }),
        ),
        "actorId",
    );
    let box2 = id_of(
        &se.run(
            ph,
            "spawn_prop",
            json!({ "sceneId": s2, "propId": "cake", "attachToActorId": minh2, "hand": "R", "scale": 0.6 }),
        ),
        "propInstId",
    );
    se.run(
        ph,
        "set_character_orientation",
        json!({ "sceneId": s2, "actorId": lan2, "view": "three_quarter", "lookAtTargetId": minh2 }),
    );
    se.run(
        ph,
        "set_character_orientation",
        json!({ "sceneId": s2, "actorId": minh2, "view": "three_quarter", "lookAtTargetId": box2 }),
    );
    se.run(
        ph,
        "play_action",
        json!({ "sceneId": s2, "actorId": minh2, "actionName": "carry", "startTime": 0.0,
            "endTime": d2, "expression": "happy" }),
    );
    // Lan: vẫn `carry` (tránh độ lệch dáng của idle), tay trái giữ dáng bưng tới lúc nhả rồi buông,
    // tay phải về dáng buông khi tương tác tắt dần.
    se.run(
        ph,
        "play_action",
        json!({ "sceneId": s2, "actorId": lan2, "actionName": "carry", "startTime": 0.0,
            "endTime": d2, "expression": "happy" }),
    );
    let (rel, pull) = (t_of(RELEASE - CUT), t_of(PULL - CUT));
    for (time, v) in [(0.0, CARRY), (rel, CARRY), (rel + 0.5, REST_L)] {
        pose_key(se, ph, &s2, &lan2, time, "hL", v);
    }
    pose_key(se, ph, &s2, &lan2, 0.0, "hR", REST_R);
    // Giữ dáng bù tay qua cú cắt rồi trả về dáng đứng.
    for (time, on) in [(0.0, true), (pull, true), (pull + BLEND, false)] {
        let (c, l) = if on { (minh_crouch(), minh_lean()) } else { (0.0, CARRY_LEAN) };
        pose_key(se, ph, &s2, &minh2, time, "hip", [0.0, c]);
        pose_key(se, ph, &s2, &minh2, time, "lean", [l, 0.0]);
    }
    for (time, on) in [(0.0, true), (rel, true), (rel + BLEND, false)] {
        pose_key(se, ph, &s2, &lan2, time, "lean", [if on { lan_lean() } else { 0.0 }, 0.0]);
    }
    se.run(
        ph,
        "set_interaction",
        json!({ "sceneId": s2, "actorId": lan2, "targetActorId": minh2, "kind": "hold_hands",
            "startTime": 0.0, "endTime": rel + BLEND }),
    );
    se.run(
        ph,
        "set_interaction",
        json!({ "sceneId": s2, "actorId": minh2, "targetActorId": lan2, "kind": "hold_hands",
            "startTime": 0.0, "endTime": pull + BLEND }),
    );
    se.run(ph, "set_camera", json!({ "sceneId": s2, "x": CAM.0, "y": CAM.1, "zoom": CAM.2 }));
    // Cảnh rỗng mặc định của phim trắng không rút ngắn được (không có lệnh đổi thời lượng) → xóa.
    se.run("khoi-tao", "remove", json!({ "sceneId": first }));
    Ids { s1, s2, lan1, minh1, lan2, minh2 }
}

/// `uid()` của v5 sinh ID theo đồng hồ hệ thống, mà renderer lại gieo ngẫu nhiên theo ID (chớp mắt,
/// nhịp thở, độ lệch dáng, tỷ lệ theo cảnh). Để ảnh tất định giữa các lần chạy, đổi mọi ID sang tên ổn
/// định theo thứ tự xuất hiện trước khi dựng hình. Đây là bước NGOÀI bộ lệnh v5.
fn normalize(p: &Project) -> Project {
    let mut map: Vec<(String, String)> = vec![(p.id.clone(), "film_baseline_a".into())];
    for (i, c) in p.assets.characters.iter().enumerate() {
        map.push((c.id.clone(), format!("ch{}", i + 1)));
    }
    let (mut na, mut nc, mut np, mut nv, mut nt, mut ne) = (0, 0, 0, 0, 0, 0);
    let next = |n: &mut u32, prefix: &str| {
        *n += 1;
        format!("{prefix}{n}")
    };
    for (i, sc) in p.scenes.iter().enumerate() {
        map.push((sc.id.clone(), format!("s{}", i + 1)));
        for a in &sc.actors {
            map.push((a.id.clone(), next(&mut na, "a")));
            for c in &a.actions {
                map.push((c.id.clone(), next(&mut nc, "ac")));
            }
        }
        for x in &sc.props {
            map.push((x.id.clone(), next(&mut np, "p")));
        }
        for x in &sc.vfx {
            map.push((x.id.clone(), next(&mut nv, "v")));
        }
        for x in &sc.subtitles {
            map.push((x.id.clone(), next(&mut nt, "t")));
        }
        for x in &sc.explainers {
            map.push((x.id.clone(), next(&mut ne, "e")));
        }
    }
    let mut s = serde_json::to_string(p).expect("dự án không tuần tự hóa được");
    // Hai lượt (cũ → tạm → mới) để ID mới không bao giờ bị thay nhầm lần nữa.
    for (i, (old, _)) in map.iter().enumerate() {
        s = s.replace(&format!("\"{old}\""), &format!("\"\\u0001{i}\\u0001\""));
    }
    for (i, (_, new)) in map.iter().enumerate() {
        s = s.replace(&format!("\"\\u0001{i}\\u0001\""), &format!("\"{new}\""));
    }
    parse_project(&s).expect("dự án sau khi chuẩn hóa ID không hợp lệ")
}

// ---------------------------------------------------------------------------------------------
// Bốn yêu cầu sửa chuẩn — làm theo cách engine v5 cho phép
// ---------------------------------------------------------------------------------------------

/// 1. Minh chạm hộp trễ 4 khung (36 → 40). Ý định: chỉ Minh đổi; hộp và Lan giữ nguyên.
/// Một lệnh dời tương tác; nhưng dáng bù tay (khuỵu gối, chúi người) là keyframe, mà v5 không có lệnh
/// xóa/dời keyframe — phải chèn mốc giữ, ghi đè mốc cũ bằng giá trị nội suy tính tay, thêm mốc cuối.
fn edit_delay_4f(se: &mut Session, ids: &Ids) {
    let ph = "sua-1";
    let (old_touch, new_touch) = (t_of(TOUCH), t_of(TOUCH + 4));
    let start = new_touch - BLEND;
    se.run(
        ph,
        "set_interaction",
        json!({ "sceneId": ids.s1, "actorId": ids.minh1, "targetActorId": ids.lan1,
            "kind": "hold_hands", "startTime": start, "endTime": t_of(CUT) }),
    );
    // Giá trị ease-in-out tại mốc cũ trên đoạn dốc mới [start, new_touch].
    let u = (old_touch - start) / BLEND;
    let k = if u < 0.5 { 2.0 * u * u } else { 1.0 - (2.0 - 2.0 * u).powi(2) / 2.0 };
    for (bone, full) in [("hip", [0.0, minh_crouch()]), ("lean", [minh_lean(), 0.0])] {
        pose_key(se, ph, &ids.s1, &ids.minh1, start, bone, [0.0, 0.0]);
        pose_key(se, ph, &ids.s1, &ids.minh1, old_touch, bone, [full[0] * k, full[1] * k]);
        pose_key(se, ph, &ids.s1, &ids.minh1, new_touch, bone, full);
    }
}

/// 2. Nâng hộp ~5 cm lúc trao. Điểm gặp của hold_hands là hằng số trong renderer (ngang hông), đạo cụ
/// đang `attach` không có độ lệch, và interaction ghi đè keyframe tay — đường duy nhất còn lại là nâng
/// HÔNG của cả hai người (điểm gặp = trung bình cao độ hai hông). Trả về độ nâng đã yêu cầu (px sân khấu).
fn edit_raise_5cm(se: &mut Session, ids: &Ids, base: &[Sample]) -> f64 {
    // Quy ước: Lan cao 1,60 m ⇒ 5 cm = H_Lan / 32.
    let rise = base[0].lan.height / 32.0;
    let (rel, pull) = (t_of(RELEASE - CUT), t_of(PULL - CUT));
    let (lan_up, minh_up) = (rise / base[0].lan.leg, rise / base[0].minh.leg);
    let ph = "sua-2";
    // Lan: thêm keyframe hông mới (cảnh 1: 2 mốc, cảnh 2: 3 mốc).
    pose_key(se, ph, &ids.s1, &ids.lan1, t_of(TOUCH) - BLEND, "hip", [0.0, 0.0]);
    pose_key(se, ph, &ids.s1, &ids.lan1, t_of(TOUCH), "hip", [0.0, -lan_up]);
    pose_key(se, ph, &ids.s2, &ids.lan2, 0.0, "hip", [0.0, -lan_up]);
    pose_key(se, ph, &ids.s2, &ids.lan2, rel, "hip", [0.0, -lan_up]);
    pose_key(se, ph, &ids.s2, &ids.lan2, rel + BLEND, "hip", [0.0, 0.0]);
    // Minh: ghi đè ba mốc khuỵu gối đã có (khuỵu ít đi đúng bằng độ nâng).
    let crouch = minh_crouch() - minh_up;
    pose_key(se, ph, &ids.s1, &ids.minh1, t_of(TOUCH), "hip", [0.0, crouch]);
    pose_key(se, ph, &ids.s2, &ids.minh2, 0.0, "hip", [0.0, crouch]);
    pose_key(se, ph, &ids.s2, &ids.minh2, pull, "hip", [0.0, crouch]);
    rise
}

/// 3. Thêm góc cao. v5 chỉ có một camera 2D cho mỗi cảnh; `high_angle` là khung rộng nhích lên + nghiêng
/// 3° (xem chú thích "ponytail" ở set_camera_framing). Áp cho cảnh 2 để phim có hai "góc" trên cùng hành động.
fn edit_high_angle(se: &mut Session, ids: &Ids) {
    se.run(
        "sua-3",
        "set_camera_framing",
        json!({ "sceneId": ids.s2, "shotType": "high_angle", "targetActorId": ids.minh2 }),
    );
}

/// 4. Đổi riêng tay áo của Minh. v5 không có lớp tay áo (áo + hai tay áo là một nhóm tô theo `top` của
/// CharacterAsset) và không có lệnh sửa nhân vật đã tạo — phải thay cả dự án bằng set_project.
fn edit_sleeve_only(se: &mut Session) {
    let mut pj = serde_json::to_value(&se.studio.project).expect("dự án không tuần tự hóa được");
    let chars = pj["assets"]["characters"].as_array_mut().expect("thiếu danh sách nhân vật");
    let minh = chars.iter_mut().find(|c| c["name"] == "Minh").expect("không thấy nhân vật Minh");
    minh["top"] = json!("#1f2a44");
    se.run("sua-4", "set_project", json!({ "project": pj, "checkpoint": true }));
}

// ---------------------------------------------------------------------------------------------
// Đo hình học từ layout() — cùng đường tính với hình vẽ (kể cả nhịp giữ hình và tương tác)
// ---------------------------------------------------------------------------------------------

type P2 = [f64; 2];

#[derive(Clone)]
struct Body {
    root: P2,
    head: P2,
    hl: P2,
    hr: P2,
    fl: P2,
    fr: P2,
    height: f64,
    /// Chiều dài cả cánh tay / cả chân trên sân khấu (px) — đơn vị của tay nắm IK.
    arm: f64,
    leg: f64,
}

#[derive(Clone)]
struct Sample {
    frame: u32,
    scene: usize,
    lan: Body,
    minh: Body,
}

impl Sample {
    /// Điểm cầm của hộp = bàn tay phải của người đang được `attach`.
    fn grip(&self) -> P2 {
        if self.scene == 0 {
            self.lan.hr
        } else {
            self.minh.hr
        }
    }
}

fn f64_of(v: &Value) -> f64 {
    v.as_f64().expect("layout trả về số không hợp lệ")
}

fn p2(v: &Value) -> P2 {
    [f64_of(&v[0]), f64_of(&v[1])]
}

fn sample(p: &Project, frame: u32) -> Sample {
    let l = layout(p, t_of(frame));
    let body = |i: usize| {
        let a = &l["actors"][i];
        let h = &a["handles"];
        Body {
            root: [f64_of(&a["x"]), f64_of(&a["y"])],
            head: p2(&a["head"]),
            hl: p2(&h["hL"]["pos"]),
            hr: p2(&h["hR"]["pos"]),
            fl: p2(&h["fL"]["pos"]),
            fr: p2(&h["fR"]["pos"]),
            height: f64_of(&a["height"]),
            arm: f64_of(&h["hR"]["unit"]),
            leg: f64_of(&h["fL"]["unit"]),
        }
    };
    let scene = l["sceneIndex"].as_u64().expect("layout thiếu sceneIndex") as usize;
    Sample { frame, scene, lan: body(0), minh: body(1) }
}

fn samples(p: &Project) -> Vec<Sample> {
    (0..FRAMES).map(|f| sample(p, f)).collect()
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Giá trị tối đa, phân vị 95 (nearest-rank) và khung tệ nhất.
fn stat(vals: &[(u32, f64)], h: f64) -> Value {
    if vals.is_empty() {
        return json!({ "n": 0 });
    }
    let (worst, max) = vals.iter().fold((0, f64::MIN), |m, v| if v.1 > m.1 { *v } else { m });
    let mut sorted: Vec<f64> = vals.iter().map(|v| v.1).collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p95 = sorted[((0.95 * sorted.len() as f64).ceil() as usize).max(1) - 1];
    json!({ "n": vals.len(), "maxPx": r3(max), "p95Px": r3(p95), "worstFrame": worst,
        "maxOverH": r3(max / h), "p95OverH": r3(p95 / h) })
}

fn geometry(s: &[Sample]) -> Value {
    // H = chiều cao đứng của rig thấp hơn (Lan) — ngưỡng chặt hơn cho cả hai.
    let h = s[0].lan.height.min(s[0].minh.height);
    let hand_gap: Vec<(u32, f64)> = s.iter().map(|x| (x.frame, dist(x.lan.hr, x.minh.hr))).collect();
    let in_window = |a: u32, b: u32| -> Vec<(u32, f64)> {
        hand_gap.iter().copied().filter(|v| v.0 >= a && v.0 < b).collect()
    };
    let first_contact = hand_gap.iter().find(|v| v.1 <= 0.005 * h).map(|v| v.0);
    let steps: Vec<(u32, f64)> =
        s.windows(2).map(|w| (w[1].frame, dist(w[0].grip(), w[1].grip()))).collect();
    let foot = |get: fn(&Sample) -> P2| -> Vec<(u32, f64)> {
        s.iter().map(|x| (x.frame, dist(get(x), get(&s[0])))).collect()
    };
    let (a, b) = (&s[(CUT - 1) as usize], &s[CUT as usize]);
    let pct = |x: f64, y: f64| r3((y - x) / x * 100.0);
    let pop = |x: &Body, y: &Body| {
        json!({ "headPx": r3(dist(x.head, y.head)), "rootPx": r3(dist(x.root, y.root)),
            "leftHandPx": r3(dist(x.hl, y.hl)), "rightHandPx": r3(dist(x.hr, y.hr)),
            "heightPct": pct(x.height, y.height), "armLengthPct": pct(x.arm, y.arm),
            "legLengthPct": pct(x.leg, y.leg) })
    };
    let arm_drift = |get: fn(&Sample) -> f64| -> f64 {
        s.iter().map(|x| ((get(x) - get(&s[0])) / get(&s[0])).abs()).fold(0.0, f64::max) * 100.0
    };
    let at = |f: u32| r3(hand_gap[f as usize].1);
    json!({
        "unit": "px sân khấu (nhân zoom camera để ra px trên ảnh)",
        "cameraZoom": CAM.2,
        "H": { "lanPx": r3(s[0].lan.height), "minhPx": r3(s[0].minh.height), "usedPx": r3(h),
            "threshold0_005H": r3(0.005 * h), "threshold0_003H": r3(0.003 * h) },
        "gripError_touchToRelease": stat(&in_window(TOUCH, RELEASE), h),
        "gripError_touchToCut": stat(&in_window(TOUCH, CUT), h),
        "handGapAtFrames": { "30": at(30), "34": at(34), "36": at(36), "39": at(39), "40": at(40),
            "47": at(47), "48": at(48), "52": at(52), "56": at(56), "60": at(60), "74": at(74) },
        "firstFrameHandsWithin0_005H": first_contact,
        "boxStepPerFrame": stat(&steps, h),
        "boxStepAtCut": r3(dist(a.grip(), b.grip())),
        "footSlip": {
            "lanLeft": stat(&foot(|x| x.lan.fl), h), "lanRight": stat(&foot(|x| x.lan.fr), h),
            "minhLeft": stat(&foot(|x| x.minh.fl), h), "minhRight": stat(&foot(|x| x.minh.fr), h),
        },
        "popAtCut": { "frames": [CUT - 1, CUT], "lan": pop(&a.lan, &b.lan), "minh": pop(&a.minh, &b.minh) },
        "armLengthDriftPct": { "lan": r3(arm_drift(|x| x.lan.arm)), "minh": r3(arm_drift(|x| x.minh.arm)) },
    })
}

/// Các mốc đã dịch chuyển giữa bản gốc và bản sửa: độ lệch tối đa + khoảng khung bị lệch.
fn moved_points(base: &[Sample], edit: &[Sample]) -> Value {
    type Get = fn(&Sample) -> P2;
    let points: [(&str, Get); 13] = [
        ("hộp (điểm cầm)", |x| x.grip()),
        ("Lan: gốc", |x| x.lan.root),
        ("Lan: đầu", |x| x.lan.head),
        ("Lan: tay phải", |x| x.lan.hr),
        ("Lan: tay trái", |x| x.lan.hl),
        ("Lan: chân trái", |x| x.lan.fl),
        ("Lan: chân phải", |x| x.lan.fr),
        ("Minh: gốc", |x| x.minh.root),
        ("Minh: đầu", |x| x.minh.head),
        ("Minh: tay phải", |x| x.minh.hr),
        ("Minh: tay trái", |x| x.minh.hl),
        ("Minh: chân trái", |x| x.minh.fl),
        ("Minh: chân phải", |x| x.minh.fr),
    ];
    let mut out = vec![];
    for (name, get) in points {
        let d: Vec<(u32, f64)> =
            base.iter().zip(edit).map(|(a, b)| (a.frame, dist(get(a), get(b)))).collect();
        let moved: Vec<u32> = d.iter().filter(|v| v.1 > 0.05).map(|v| v.0).collect();
        if moved.is_empty() {
            continue;
        }
        let (worst, max) = d.iter().fold((0, 0.0), |m, v| if v.1 > m.1 { *v } else { m });
        out.push(json!({ "point": name, "maxPx": r3(max), "worstFrame": worst,
            "frames": ranges(&moved) }));
    }
    Value::Array(out)
}

fn ranges(frames: &[u32]) -> String {
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < frames.len() {
        let mut j = i;
        while j + 1 < frames.len() && frames[j + 1] == frames[j] + 1 {
            j += 1;
        }
        out.push(if i == j {
            frames[i].to_string()
        } else {
            format!("{}–{}", frames[i], frames[j])
        });
        i = j + 1;
    }
    if out.is_empty() {
        "không".into()
    } else {
        out.join(", ")
    }
}

// ---------------------------------------------------------------------------------------------
// Dựng hình, đo thời gian, so điểm ảnh
// ---------------------------------------------------------------------------------------------

fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(8)
}

/// Dựng 96 khung theo lô song song như `export_mp4` (mỗi luồng một Renderer). Trả (khung, ms tường).
fn render_parallel(p: &Project, width: u32, keep: bool) -> (Vec<Pixmap>, f64) {
    let mut renderers: Vec<Renderer> = (0..threads()).map(|_| Renderer::new()).collect();
    let (mut frames, mut frame) = (vec![], 0u32);
    let t = Instant::now();
    while frame < FRAMES {
        let batch: Vec<Pixmap> = std::thread::scope(|s| {
            let jobs: Vec<_> = renderers
                .iter_mut()
                .enumerate()
                .filter(|(i, _)| frame + (*i as u32) < FRAMES)
                .map(|(i, r)| {
                    s.spawn(move || r.render(p, None, t_of(frame + i as u32), width, Opts::default()))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().expect("luồng dựng hình bị lỗi")).collect()
        });
        frame += batch.len() as u32;
        if keep {
            frames.extend(batch);
        }
    }
    (frames, t.elapsed().as_secs_f64() * 1e3)
}

/// Dựng tuần tự một luồng, trả ms của từng khung (khung 0 là lần dựng nguội).
fn render_serial_ms(p: &Project, width: u32) -> Vec<f64> {
    let mut r = Renderer::new();
    (0..FRAMES)
        .map(|f| {
            let t = Instant::now();
            let pm = r.render(p, None, t_of(f), width, Opts::default());
            std::hint::black_box(&pm);
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect()
}

fn ms_stats(ms: &[f64]) -> Value {
    let mut s = ms.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let q = |k: f64| s[((k * s.len() as f64).ceil() as usize).max(1) - 1];
    json!({ "n": s.len(), "minMs": r3(s[0]), "medianMs": r3(q(0.5)), "p95Ms": r3(q(0.95)),
        "maxMs": r3(s[s.len() - 1]), "totalMs": r3(ms.iter().sum::<f64>()), "firstFrameMs": r3(ms[0]) })
}

/// So điểm ảnh từng khung (cùng kích thước). bbox quy về tọa độ 1920×1080.
fn pixel_diff(base: &[Pixmap], edit: &[Pixmap]) -> Value {
    let (w, h) = (base[0].width() as usize, base[0].height() as usize);
    let k = 1920.0 / w as f64;
    let (mut changed, mut worst, mut total) = (vec![], (0u32, 0usize), 0usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for (f, (a, b)) in base.iter().zip(edit).enumerate() {
        let mut n = 0usize;
        for (i, (pa, pb)) in a.data().chunks_exact(4).zip(b.data().chunks_exact(4)).enumerate() {
            if pa != pb {
                n += 1;
                let (x, y) = (i % w, i / w);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        if n > 0 {
            changed.push(f as u32);
            total += n;
            if n > worst.1 {
                worst = (f as u32, n);
            }
        }
    }
    let px = (w * h) as f64;
    let bbox = if changed.is_empty() {
        Value::Null
    } else {
        let s = |v: usize| (v as f64 * k).round() as u32;
        json!({ "x0": s(x0), "y0": s(y0), "x1": s(x1 + 1), "y1": s(y1 + 1),
            "shareOfFrame": r3(((x1 + 1 - x0) * (y1 + 1 - y0)) as f64 / px) })
    };
    json!({
        "comparedAt": format!("{w}×{h}"),
        "framesChanged": changed.len(),
        "frames": ranges(&changed),
        "worstFrame": worst.0,
        "worstFrameChangedShare": r3(worst.1 as f64 / px),
        "meanChangedShareOverChangedFrames":
            if changed.is_empty() { 0.0 } else { r3(total as f64 / changed.len() as f64 / px) },
        "unionBBox1080p": bbox,
    })
}

fn save(pm: &Pixmap, path: &Path) {
    pm.save_png(path).unwrap_or_else(|e| panic!("không ghi được {}: {e}", path.display()));
}

/// Xếp hai ảnh cùng bề ngang: trên = trước, dưới = sau.
fn stack(top: &Pixmap, bottom: &Pixmap) -> Pixmap {
    assert_eq!(top.width(), bottom.width(), "hai bảng phải cùng bề ngang");
    let mut out = Pixmap::new(top.width(), top.height() + bottom.height()).expect("ảnh rỗng");
    let n = top.data().len();
    out.data_mut()[..n].copy_from_slice(top.data());
    out.data_mut()[n..].copy_from_slice(bottom.data());
    out
}

/// Chiếu một điểm sân khấu ra ảnh 1920×1080 theo đúng phép biến đổi camera của `draw_scene`
/// (dời về tâm → xoay roll → nhân zoom → trừ tâm camera).
fn to_image(p: &Project, frame: u32, pt: P2) -> P2 {
    let l = layout(p, t_of(frame));
    let cam = &l["camera"];
    let (cx, cy, zoom) = (f64_of(&cam["x"]), f64_of(&cam["y"]), f64_of(&cam["zoom"]));
    let roll = f64_of(&cam["roll"]).to_radians();
    let k = 1920.0 / p.settings.width as f64;
    let (dx, dy) = ((pt[0] - cx) * zoom, (pt[1] - cy) * zoom);
    let (rx, ry) = (dx * roll.cos() - dy * roll.sin(), dx * roll.sin() + dy * roll.cos());
    [(p.settings.width as f64 / 2.0 + rx) * k, (p.settings.height as f64 / 2.0 + ry) * k]
}

/// Ảnh kiểm mốc: khung 1080p + vòng tròn tại vị trí bàn tay mà `layout()` báo (đỏ = Lan, xanh = Minh;
/// vòng đặc = tay phải `hR`, vòng rỗng = tay trái `hL`). Dùng để đối chiếu số đo hình học với hình vẽ thật.
fn marked_frame(p: &Project, frame: u32) -> Pixmap {
    let mut pm = Renderer::new().render(p, None, t_of(frame), 1920, Opts::default());
    let s = sample(p, frame);
    let marks = [
        (s.lan.hr, [220u8, 30, 30], true),
        (s.lan.hl, [220, 30, 30], false),
        (s.minh.hr, [20, 90, 230], true),
        (s.minh.hl, [20, 90, 230], false),
    ];
    for (pt, c, solid) in marks {
        let [x, y] = to_image(p, frame, pt);
        let Some(circle) = tiny_skia::PathBuilder::from_circle(x as f32, y as f32, 14.0) else { continue };
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(c[0], c[1], c[2], if solid { 150 } else { 255 });
        paint.anti_alias = true;
        let id = tiny_skia::Transform::identity();
        if solid {
            pm.fill_path(&circle, &paint, tiny_skia::FillRule::Winding, id, None);
        } else {
            let st = tiny_skia::Stroke { width: 5.0, ..Default::default() };
            pm.stroke_path(&circle, &paint, &st, id, None);
        }
    }
    pm
}

/// Vị trí tay theo `layout()` đã chiếu ra px ảnh 1080p cho các khung kiểm mốc.
fn marks_json(p: &Project, frames: &[u32]) -> Value {
    let r1 = |v: f64| (v * 10.0).round() / 10.0;
    let px = |f: u32, pt: P2| {
        let [x, y] = to_image(p, f, pt);
        json!([r1(x), r1(y)])
    };
    let rows: Vec<Value> = frames
        .iter()
        .map(|&f| {
            let s = sample(p, f);
            json!({ "frame": f, "lanHR": px(f, s.lan.hr), "lanHL": px(f, s.lan.hl),
                "minhHR": px(f, s.minh.hr), "minhHL": px(f, s.minh.hl),
                "handGapImagePx": r1(dist(s.lan.hr, s.minh.hr) * CAM.2) })
        })
        .collect();
    Value::Array(rows)
}

fn sheet(p: &Project, frames: &[u32], cell_w: u32) -> Pixmap {
    let times: Vec<f64> = frames.iter().map(|f| t_of(*f)).collect();
    Renderer::new().contact_sheet(p, None, &times, cell_w)
}

fn log_summary(log: &[Call]) -> Value {
    let mut phases: Vec<&str> = vec![];
    for c in log {
        if !phases.contains(&c.phase) {
            phases.push(c.phase);
        }
    }
    let per_phase: Vec<Value> = phases
        .iter()
        .map(|ph| {
            let cs: Vec<&Call> = log.iter().filter(|c| c.phase == *ph).collect();
            json!({ "phase": ph, "commands": cs.len(),
                "params": cs.iter().map(|c| c.params).sum::<usize>(),
                "payloadBytes": cs.iter().map(|c| c.payload_bytes).sum::<usize>() })
        })
        .collect();
    let mut tools: Vec<(String, usize)> = vec![];
    for c in log {
        match tools.iter_mut().find(|t| t.0 == c.tool) {
            Some(t) => t.1 += 1,
            None => tools.push((c.tool.clone(), 1)),
        }
    }
    json!({
        "commands": log.len(),
        "params": log.iter().map(|c| c.params).sum::<usize>(),
        "payloadBytes": log.iter().map(|c| c.payload_bytes).sum::<usize>(),
        "perPhase": per_phase,
        "perTool": tools.into_iter().map(|(t, n)| json!({ "tool": t, "count": n })).collect::<Vec<_>>(),
    })
}

fn exec_micros(log: &[Call]) -> f64 {
    r3(log.iter().map(|c| c.micros).sum::<f64>())
}

fn sysctl(key: &str) -> String {
    std::process::Command::new("sysctl")
        .args(["-n", key])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "không rõ".into())
}

fn write_json(path: &Path, v: &Value) {
    let mut s = serde_json::to_string_pretty(v).expect("JSON không tuần tự hóa được");
    s.push('\n');
    std::fs::write(path, s).unwrap_or_else(|e| panic!("không ghi được {}: {e}", path.display()));
}

fn main() {
    let root = repo_root();
    let docs = root.join("docs/nghiem-thu/baseline-A");
    let out = root.join("target/baseline-A");
    for d in [&docs, &out] {
        std::fs::create_dir_all(d).unwrap_or_else(|e| panic!("không tạo được {}: {e}", d.display()));
    }

    // ---- Dựng bản A bằng lệnh ----
    let mut se = Session::new_blank("Bản A — Lan trao hộp cho Minh");
    let ids = build(&mut se);
    let base = normalize(&se.studio.project);
    assert_eq!(base.settings.fps, FPS);
    let total = (base.total_duration() * FPS as f64).round() as u32;
    assert_eq!(total, FRAMES, "phim phải dài đúng {FRAMES} khung");
    write_json(&docs.join("baseline_a.project.json"), &serde_json::to_value(&base).unwrap());
    let base_samples = samples(&base);

    // ---- Ảnh 1080p tại các khung mốc + contact sheet ----
    let mut r = Renderer::new();
    for f in KEY_FRAMES {
        let pm = r.render(&base, None, t_of(f), 1920, Opts::default());
        assert_eq!((pm.width(), pm.height()), (1920, 1080));
        save(&pm, &docs.join(format!("A_khung_{f:03}.png")));
    }
    save(&sheet(&base, &KEY_FRAMES, 640), &docs.join("A_contact_sheet.png"));
    let handoff: Vec<u32> = (28..=62).step_by(2).collect();
    save(&sheet(&base, &handoff, 480), &docs.join("A_sheet_trao_28-62.png"));
    let cut: Vec<u32> = vec![38, 39, 40, 41];
    save(&sheet(&base, &cut, 960), &docs.join("A_sheet_cut_38-41.png"));
    // Đối chiếu mốc tay của layout() với hình vẽ thật.
    let mark_frames: [u32; 4] = [36, 39, 40, 47];
    for f in mark_frames {
        save(&marked_frame(&base, f), &docs.join(format!("A_moc_layout_khung_{f:03}.png")));
    }
    write_json(&docs.join("moc-layout-ban-A.json"), &marks_json(&base, &mark_frames));
    // Chế độ soát nhanh khi chỉnh dàn dựng: chỉ ảnh + số đo hình học của bản gốc.
    if std::env::var_os("BASELINE_A_QUICK").is_some() {
        println!("{}", serde_json::to_string_pretty(&geometry(&base_samples)).unwrap());
        return;
    }

    // ---- Thời gian đợi ----
    eprintln!("Đo thời gian dựng 96 khung 1080p (một luồng)…");
    let serial_1080 = render_serial_ms(&base, 1920);
    let serial_540 = render_serial_ms(&base, 960);
    let (_, parallel_1080) = render_parallel(&base, 1920, false);
    let (base_small, parallel_540) = render_parallel(&base, 960, true);
    let mut r540 = Renderer::new();
    let warm = Instant::now();
    for f in TOUCH..TOUCH + 48 {
        std::hint::black_box(r540.render(&base, None, t_of(f), 960, Opts::default()));
    }
    let review_2s_540 = warm.elapsed().as_secs_f64() * 1e3;
    let ffmpeg = studio_exporter::find_ffmpeg(&root.join("target/ffmpeg"));
    let export = match &ffmpeg {
        Some(bin) => {
            let mp4 = out.join("baseline_a.mp4");
            let t = Instant::now();
            let res = studio_exporter::export_mp4(&base, None, &mp4, bin, &AtomicBool::new(false), |_, _| {});
            match res {
                Ok(()) => json!({ "status": "ok", "wallMs": r3(t.elapsed().as_secs_f64() * 1e3),
                    "file": mp4.display().to_string() }),
                Err(e) => json!({ "status": "error", "message": e }),
            }
        }
        None => json!({ "status": "NOT_RUN", "reason": "không tìm thấy FFmpeg" }),
    };

    // ---- Bốn yêu cầu sửa ----
    let mut edits_det = vec![];
    let mut edits_time = vec![];
    let mut run_edit = |name: &str, intent: &str, verdict: &str, file: &str, frames: &[u32],
                        apply: &mut dyn FnMut(&mut Session)| {
        eprintln!("Yêu cầu sửa: {name}…");
        let mut fork = se.fork();
        apply(&mut fork);
        let edited = normalize(&fork.studio.project);
        let es = samples(&edited);
        let (_, wall_1080) = render_parallel(&edited, 1920, false);
        let (small, _) = render_parallel(&edited, 960, true);
        save(&stack(&sheet(&base, frames, 480), &sheet(&edited, frames, 480)), &docs.join(file));
        edits_det.push(json!({
            "name": name,
            "intent": intent,
            "verdict": verdict,
            "commands": log_summary(&fork.log),
            "geometryAfter": geometry(&es),
            "movedPoints": moved_points(&base_samples, &es),
            "pixelDiff": pixel_diff(&base_small, &small),
            "sheet": format!("docs/nghiem-thu/baseline-A/{file}"),
            "sheetFrames": frames,
        }));
        edits_time.push(json!({ "name": name, "execMicros": exec_micros(&fork.log),
            "rerender96Frames1080pParallelMs": r3(wall_1080) }));
        es
    };
    run_edit(
        "cham-tre-4-khung",
        "Chỉ tay phải của Minh tới hộp trễ 4 khung (36→40); hộp, Lan và mọi thứ khác giữ nguyên.",
        "LÀM ĐƯỢC (một lệnh) nhờ đã khai báo tương tác riêng cho từng người",
        "A_sua1_cham-tre-4-khung.png",
        &[32, 34, 36, 38, 39, 40, 42, 48],
        &mut |s| edit_delay_4f(s, &ids),
    );
    let mut rise = 0.0;
    let raised = run_edit(
        "nang-hop-5cm",
        "Chỉ hộp và hai bàn tay đang giữ hộp cao thêm ~5 cm trong lúc trao; thân, đầu, chân giữ nguyên.",
        "LÀM ĐƯỢC MỘT PHẦN: hộp lên nhưng phải nâng hông cả hai người",
        "A_sua2_nang-hop-5cm.png",
        &[30, 36, 40, 47, 48, 56, 62, 74],
        &mut |s| rise = edit_raise_5cm(s, &ids, &base_samples),
    );
    let rise_got: Vec<(u32, f64)> = (TOUCH..RELEASE)
        .map(|f| (f, base_samples[f as usize].grip()[1] - raised[f as usize].grip()[1]))
        .collect();
    run_edit(
        "them-goc-cao",
        "Thêm một góc máy cao nhìn xuống trên cùng hành động; chuyển động và tiếp xúc giữ nguyên.",
        "KHÔNG LÀM ĐƯỢC: chỉ đổi khung 2D (rộng hơn, nhích lên, nghiêng 3°), không có phối cảnh nhìn xuống",
        "A_sua3_them-goc-cao.png",
        &[36, 39, 40, 47, 48, 56, 74, 95],
        &mut |s| edit_high_angle(s, &ids),
    );
    run_edit(
        "doi-rieng-tay-ao",
        "Chỉ hai tay áo của Minh đổi màu; thân áo, Lan, hộp và chuyển động giữ nguyên.",
        "KHÔNG LÀM ĐƯỢC: không có lớp tay áo; gần nhất là đổi cả áo (`top`) bằng set_project",
        "A_sua4_doi-rieng-tay-ao.png",
        &[0, 36, 40, 47, 48, 56, 74, 95],
        &mut |s| edit_sleeve_only(s),
    );

    // ---- Ghi kết quả ----
    let deterministic = json!({
        "scene": "Lan trao hộp cho Minh",
        "engine": "v5 2D (studio-core Command + studio-renderer), phong cách animatic_ink",
        "frames": FRAMES, "fps": FPS, "size": [1920, 1080],
        "timeline": { "sceneCutAtFrame": CUT, "touchFrame": TOUCH, "releaseFrame": RELEASE,
            "pullFrame": PULL, "interactionBlendSeconds": BLEND, "steppedFps": base.settings.stepped_fps },
        "buildCommands": log_summary(&se.log),
        "geometry": geometry(&base_samples),
        "raiseRequestedPx": r3(rise),
        "raiseAchieved": stat(&rise_got, base_samples[0].lan.height),
        "raiseAchievedMinPx": r3(rise_got.iter().map(|v| v.1).fold(f64::MAX, f64::min)),
        "edits": edits_det,
    });
    write_json(&docs.join("so-do-ban-A.json"), &deterministic);
    let timing = json!({
        "machine": { "cpu": sysctl("machdep.cpu.brand_string"), "logicalCores": sysctl("hw.ncpu"),
            "physicalCores": sysctl("hw.physicalcpu"), "memBytes": sysctl("hw.memsize"),
            "os": format!("{} {}", std::env::consts::OS, sysctl("kern.osproductversion")),
            "arch": std::env::consts::ARCH,
            "profile": if cfg!(debug_assertions) { "dev" } else { "release" },
            "renderThreads": threads() },
        "buildExecMicros": exec_micros(&se.log),
        "render1080pSerial": ms_stats(&serial_1080),
        "render540pSerial": ms_stats(&serial_540),
        "render1080pParallel96FramesMs": r3(parallel_1080),
        "render540pParallel96FramesMs": r3(parallel_540),
        "review2Seconds540pWarmSerialMs": r3(review_2s_540),
        "exportMp4": export,
        "edits": edits_time,
    });
    write_json(&out.join("timing.json"), &timing);
    println!("{}", serde_json::to_string_pretty(&timing).unwrap());
    println!("Ảnh + số đo tất định: {}", docs.display());
    println!("Thời gian: {}", out.join("timing.json").display());
}
