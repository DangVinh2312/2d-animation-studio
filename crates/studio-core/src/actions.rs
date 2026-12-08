//! Thư viện hành động thủ tục: mỗi hành động là hàm (t giây, u tiến độ 0..1) → tư thế.
//! Tay: đích IK tính từ vai, đơn vị = chiều dài cả cánh tay. Chân: lệch khỏi vị trí đứng, đơn vị = chiều dài chân.
//! Trục y hướng xuống; "trước mặt" là +x (lật bằng flipX). Vì đích IK chuẩn hóa nên mọi hành động dùng chung cho mọi tỉ lệ rig.
use crate::math::*;
use crate::schema::*;
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose { pub hip: V, pub lean: f64, pub head: f64, pub hl: V, pub hr: V, pub fl: V, pub fr: V, pub expr: Expression, pub mouth: f64, pub tears: bool }
pub const REST: Pose = Pose { hip: [0.0, 0.0], lean: 0.0, head: 0.0, hl: [-0.22, 0.9], hr: [0.22, 0.9], fl: [0.0, 0.0], fr: [0.0, 0.0], expr: Expression::Neutral, mouth: 0.0, tears: false };

/// (tên, nhãn tiếng Việt)
pub const ACTIONS: &[(&str, &str)] = &[("idle", "Đứng yên"), ("talk", "Đứng nói"), ("walk", "Đi bộ"), ("run", "Chạy"), ("jump", "Nhảy"), ("wave", "Vẫy tay"), ("point", "Chỉ tay"), ("cheer", "Reo hò"), ("clap", "Vỗ tay"), ("cry", "Khóc"), ("startled", "Giật mình"), ("laugh", "Cười lớn"), ("think", "Suy nghĩ"), ("sit", "Ngồi"), ("bow", "Cúi chào"), ("pull_rope", "Kéo dây"), ("badminton_smash", "Đập cầu"), ("badminton_smash_miss", "Đập cầu hụt"), ("fall", "Ngã"), ("nod", "Gật đầu"), ("shake_head", "Lắc đầu"), ("stomp", "Giậm chân tức giận"), ("dance", "Nhảy múa"), ("punch", "Đấm thẳng"), ("knocked_back", "Bị đánh văng (dán vào tường)"), ("pray", "Chắp tay ước"), ("ride", "Ngồi lái xe"), ("carry", "Bưng bằng hai tay"), ("peek", "Chống tay nhìn xuống")];

fn c01(v: f64) -> f64 { v.clamp(0.0, 1.0) }
/// Nội suy theo mốc (u, giá trị)
fn keys(u: f64, ks: &[(f64, V)]) -> V {
    for i in 1..ks.len() { if u <= ks[i].0 { return arc_v(ks[i - 1].1, ks[i].1, ease(Easing::EaseInOut, (u - ks[i - 1].0) / (ks[i].0 - ks[i - 1].0))); } }
    ks[ks.len() - 1].1
}
fn swing(u: f64) -> V { keys(u, &[(0.0, [0.2, 0.8]), (0.4, [-0.35, -0.9]), (0.58, [0.9, -0.25]), (0.75, [0.5, 0.65]), (1.0, [0.3, 0.8])]) }

fn eval(name: &str, t: f64, len: f64) -> Pose {
    use Expression::*;
    let u = c01(t / len.max(1e-3));
    let (s, c) = (f64::sin, f64::cos);
    let r = REST;
    match name {
        "talk" => Pose { hr: [0.5 + 0.1 * s(t * 3.0), 0.25 + 0.15 * s(t * 2.3)], head: 0.05 * s(t * 2.0), mouth: 0.25 + 0.6 * (s(t * 9.0) * s(t * 2.1)).abs(), ..r },
        "walk" => { let f = t * 9.0; Pose { fl: [0.25 * s(f), -0.16 * c(f).max(0.0)], fr: [-0.25 * s(f), -0.16 * (-c(f)).max(0.0)], hl: [-0.15 - 0.3 * s(f), 0.85], hr: [0.15 + 0.3 * s(f), 0.85], hip: [0.0, 0.03 * s(f).abs()], lean: 0.05, ..r } }
        "run" => { let f = t * 15.0; Pose { fl: [0.42 * s(f), -0.3 * c(f).max(0.0)], fr: [-0.42 * s(f), -0.3 * (-c(f)).max(0.0)], hl: [-0.45 * s(f), 0.5], hr: [0.45 * s(f), 0.5], hip: [0.0, 0.05 * s(f).abs()], lean: 0.22, ..r } }
        "jump" => { let cr = if u < 0.2 { s(PI * u / 0.2) * 0.25 } else { 0.0 }; let a = if u >= 0.2 { s(PI * (u - 0.2) / 0.8) } else { 0.0 }; Pose { hip: [0.0, cr - a], fl: [-0.05, -a * 1.12], fr: [0.05, -a * 1.12], hl: [lerp(-0.22, -0.5, a), lerp(0.9, -0.7, a)], hr: [lerp(0.22, 0.5, a), lerp(0.9, -0.7, a)], expr: Happy, ..r } }
        "wave" => Pose { hr: [0.5 + 0.2 * s(t * 8.0), -0.75], head: 0.08, expr: Happy, ..r },
        "point" => Pose { hr: [0.97, -0.12], lean: 0.06, ..r },
        "cheer" => { let b = -0.06 * s(t * 6.0).abs(); Pose { hl: [-0.45, -0.85 + 0.08 * s(t * 10.0)], hr: [0.45, -0.85 - 0.08 * s(t * 10.0)], hip: [0.0, b], fl: [0.0, b], fr: [0.0, b], expr: Happy, mouth: 0.7, ..r } }
        "clap" => { let k = 0.15 * s(t * 9.0).abs(); Pose { hl: [0.32 - k, 0.3], hr: [-0.32 + k, 0.3], expr: Happy, ..r } }
        "cry" => Pose { hl: [0.18, -0.2], hr: [-0.18, -0.2], head: 0.12, hip: [0.012 * s(t * 22.0), 0.04], tears: true, expr: Sad, mouth: 0.5, ..r },
        "startled" => { let k = (-4.0 * t).exp(); Pose { hip: [0.0, -0.15 * k], fl: [-0.08, -0.15 * k], fr: [0.08, -0.15 * k], hl: [-0.8, -0.3], hr: [0.8, -0.3], lean: -0.12, expr: Shocked, ..r } }
        "laugh" => Pose { head: -0.15, hip: [0.0, 0.03 * s(t * 16.0)], hl: [0.3, 0.5], hr: [-0.3, 0.5], expr: Happy, mouth: 0.9, ..r },
        "think" => Pose { hr: [-0.18, -0.12], hl: [0.42, 0.42], head: 0.1 + 0.02 * s(t * 1.5), ..r },
        "sit" => Pose { hip: [0.0, 0.5], hl: [-0.1, 0.75], hr: [0.1, 0.75], ..r },
        "bow" => { let k = s(PI * c01(u * 1.2)); Pose { lean: 0.65 * k, head: 0.2 * k, hl: [-0.1, 0.9], hr: [0.1, 0.9], ..r } }
        "pull_rope" => { let k = s(t * 5.0); Pose { lean: -0.32 - 0.05 * k, hip: [-0.06 - 0.04 * k, 0.12], hl: [0.75, 0.25], hr: [0.45, 0.3], fl: [0.3, 0.0], fr: [-0.12, 0.0], expr: Angry, ..r } }
        "badminton_smash" => { let a = s(PI * c01(u / 0.8)) * 0.5; Pose { hr: swing(u), hl: [-0.5, lerp(0.2, 0.8, u)], hip: [0.0, -a], fl: [-0.1, -a * 1.1], fr: [0.12, -a * 1.1], lean: lerp(-0.2, 0.25, c01(u * 2.0)), expr: Angry, ..r } }
        "badminton_smash_miss" => { let k = c01((u - 0.6) / 0.4); Pose { hr: swing(u), hl: [-0.5 - 0.3 * k, 0.4 - 0.6 * k], lean: lerp(-0.2, 0.55, c01(u * 1.6)) + 0.05 * k * s(t * 18.0), hip: [0.15 * k, 0.1 * k], fl: [-0.1, -0.3 * k], expr: if u > 0.55 { ComicImpact } else { Angry }, ..r } }
        "fall" => { let k = ease(Easing::CubicOut, u); Pose { lean: -1.45 * k, hip: [-0.5 * k, 0.78 * k], hl: [-0.7, -0.5 + k], hr: [0.3, -0.7 + k], fl: [0.2 * k, 0.0], fr: [0.5 * k, -0.1 * k], expr: Shocked, ..r } }
        "nod" => Pose { head: 0.14 * s(t * 7.0).max(0.0), hip: [0.0, 0.01 * s(t * 7.0)], ..r },
        "shake_head" => Pose { head: 0.2 * s(t * 10.0), expr: Sad, ..r },
        "stomp" => Pose { fr: [0.05, -0.28 * s(t * 9.0).max(0.0)], hl: [-0.32, 0.72], hr: [0.32, 0.72], lean: 0.06, expr: Angry, ..r },
        // Đấm: lấy đà (anticipation) → tung tay hết cỡ ở 35% → giữ
        "punch" => { let k = if u < 0.25 { -0.6 * s(PI * u / 0.5) } else { ease(Easing::CubicOut, c01((u - 0.25) / 0.12)) }; Pose { hr: [lerp(0.1, 1.0, k.max(0.0)) + k.min(0.0) * 0.5, lerp(0.2, -0.05, k.max(0.0))], hl: [-0.2, 0.25], lean: 0.3 * k, hip: [0.12 * k.max(0.0), 0.0], fr: [0.3 * k.max(0.0), 0.0], expr: Angry, mouth: 0.6, ..r } }
        "knocked_back" => { let k = ease(Easing::CubicOut, c01(u * 3.0)); Pose { lean: -0.5 * k, hip: [0.0, 0.42 * k], hl: [-0.85, -0.35 * k + 0.3], hr: [0.85, -0.35 * k + 0.3], fl: [-0.45 * k, 0.0], fr: [0.45 * k, 0.0], head: 0.25 * k, expr: ComicImpact, ..r } }
        "pray" => Pose { hl: [0.2, 0.18 + 0.01 * s(t * 2.0)], hr: [-0.2, 0.18 + 0.01 * s(t * 2.0)], head: 0.18, expr: Serene, ..r },
        "ride" => Pose { hip: [-0.1, 0.42], hl: [0.75, 0.42], hr: [0.75, 0.42], fl: [0.35, -0.12], fr: [0.35, -0.12], lean: 0.12, ..r },
        "carry" => Pose { hl: [0.62, 0.42 + 0.01 * s(t * 3.0)], hr: [0.62, 0.42 + 0.01 * s(t * 3.0)], lean: 0.05, expr: Happy, ..r },
        "peek" => Pose { hl: [0.3, 0.55], hr: [0.45, 0.55], lean: 0.3, head: 0.2, ..r },
        "dance" => Pose { hip: [0.1 * s(t * 4.0), 0.04 * s(t * 8.0).abs()], hl: [-0.5, -0.5 * s(t * 4.0)], hr: [0.5, 0.5 * s(t * 4.0)], fl: [0.0, -0.1 * s(t * 8.0).max(0.0)], fr: [0.0, -0.1 * (-s(t * 8.0)).max(0.0)], head: 0.1 * s(t * 4.0), expr: Happy, ..r },
        _ => Pose { hl: [-0.22 + 0.02 * s(t * 1.5), 0.9], hr: [0.22 - 0.02 * s(t * 1.5), 0.9], ..r }, // idle
    }
}
fn mix(a: Pose, b: Pose, k: f64) -> Pose {
    Pose { hip: lerp_v(a.hip, b.hip, k), lean: lerp(a.lean, b.lean, k), head: lerp(a.head, b.head, k), hl: arc_v(a.hl, b.hl, k), hr: arc_v(a.hr, b.hr, k), fl: lerp_v(a.fl, b.fl, k), fr: lerp_v(a.fr, b.fr, k), mouth: lerp(a.mouth, b.mouth, k), ..if k < 0.5 { a } else { b } }
}

pub struct ActorPose { pub x: f64, pub y: f64, pub pose: Pose, pub action: String }

/// Tư thế + vị trí của diễn viên tại thời điểm t (giây trong cảnh).
pub fn actor_pose(actor: &Actor, t: f64) -> ActorPose {
    let mut clips: Vec<&ActionClip> = actor.actions.iter().collect();
    clips.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
    let (mut x, mut y, mut cur) = (actor.x, actor.y, None);
    for (i, cl) in clips.iter().enumerate() {
        if t < cl.start_time { continue; }
        let e = if cl.easing == Easing::ElasticOut { Easing::EaseInOut } else { cl.easing };
        let k = ease(e, (t - cl.start_time) / (cl.end_time - cl.start_time).max(1e-3));
        x += cl.dx.unwrap_or(0.0) * k;
        y += cl.dy.unwrap_or(0.0) * k;
        if t < cl.end_time { cur = Some(i); }
    }
    let end_pose = |cl: &ActionClip| eval(&cl.action_name, cl.end_time - cl.start_time, cl.end_time - cl.start_time);
    let (mut pose, mut action) = (eval("idle", t, 1.0), "idle".to_string());
    match cur {
        // Giữa các clip: đứng yên, chuyển mượt từ clip vừa kết thúc
        None => if let Some(prev) = clips.iter().filter(|c| c.end_time <= t).last() {
            if t - prev.end_time < 0.25 { pose = mix(end_pose(prev), pose, ease(Easing::EaseInOut, (t - prev.end_time) / 0.25)); }
        },
        Some(i) => {
            let cl = clips[i];
            let (len, lt) = (cl.end_time - cl.start_time, t - cl.start_time);
            let b = (len / 2.0).min(0.25);
            action = cl.action_name.clone();
            let mut p = eval(&cl.action_name, lt, len);
            if let Some(e) = cl.expression { p.expr = e; }
            if lt < b {
                let from = match i.checked_sub(1).map(|j| clips[j]) { Some(prev) if cl.start_time - prev.end_time < 0.05 => end_pose(prev), _ => pose };
                p = mix(from, p, ease(cl.easing, lt / b)); // easing của clip điều khiển nhịp vào tư thế (elasticOut = nảy)
            }
            pose = p;
        }
    }
    // Keyframe thủ công ghi đè đích IK
    for bone in [Bone::HL, Bone::HR, Bone::FL, Bone::FR, Bone::Hip, Bone::Lean, Bone::Head] {
        let mut ks: Vec<&BoneKeyframe> = actor.custom_keyframes.iter().filter(|k| k.bone == bone).collect();
        if ks.is_empty() { continue; }
        ks.sort_by(|a, b| a.time.total_cmp(&b.time));
        let v = match ks.iter().position(|k| k.time > t) {
            Some(0) => [ks[0].x, ks[0].y],
            None => { let k = ks[ks.len() - 1]; [k.x, k.y] }
            Some(j) => lerp_v([ks[j - 1].x, ks[j - 1].y], [ks[j].x, ks[j].y], ease(Easing::EaseInOut, (t - ks[j - 1].time) / (ks[j].time - ks[j - 1].time))),
        };
        match bone { Bone::HL => pose.hl = v, Bone::HR => pose.hr = v, Bone::FL => pose.fl = v, Bone::FR => pose.fr = v, Bone::Hip => pose.hip = v, Bone::Lean => pose.lean = v[0], Bone::Head => pose.head = v[0] }
    }
    // Face/Meme Layer Swapping: cắt 1 frame, không nội suy
    if let Some(sw) = actor.face_swaps.iter().filter(|s| s.time <= t).max_by(|a, b| a.time.total_cmp(&b.time)) { if let Some(e) = sw.expression { pose.expr = e; } }
    ActorPose { x, y, pose, action }
}

// ---- Khung xương ----
#[derive(Debug, Clone, Copy)]
pub struct Rig { /** Đoạn cổ lộ ra giữa vai và đầu (0 = đầu ngồi sát vai kiểu chibi) */ pub neck: f64, pub head: f64, pub torso_h: f64, pub torso_w: f64, pub arm: f64, pub leg: f64, pub limb_w: f64, pub shoulder: f64, pub hip_w: f64 }
/// Nắn khung theo dáng người của nhân vật. `quirk` = thêm độ lệch riêng theo seed (±6%) để không ai giống hệt ai — chỉ dùng cho nét vẽ tay.
pub fn shape_rig(r: &mut Rig, build: Build, seed: u32, quirk: bool) {
    let m: [f64; 7] = match build { // torso_w, torso_h, leg, arm, limb_w, shoulder, head
        Build::Normal => [1.0; 7],
        Build::Slim => [0.8, 1.04, 1.06, 1.04, 0.84, 0.86, 0.97],
        Build::Chubby => [1.34, 1.04, 0.9, 0.96, 1.18, 1.2, 1.03],
        Build::Tall => [1.04, 1.14, 1.3, 1.16, 1.0, 1.06, 0.93],
        Build::Small => [0.9, 0.82, 0.74, 0.84, 0.95, 0.9, 1.04],
        Build::Broad => [1.3, 1.16, 1.14, 1.12, 1.12, 1.32, 0.92],
    };
    let mut q = crate::math::Rng::new(seed ^ 0xb0d7);
    let mut k = |i: usize| m[i] * if quirk { 1.0 + (q.next() - 0.5) * 0.12 } else { 1.0 };
    r.torso_w *= k(0); r.torso_h *= k(1); r.leg *= k(2); r.arm *= k(3); r.limb_w *= k(4); r.shoulder *= m[5]; r.head *= k(6);
}
pub fn rig(style: ArtStyle) -> Rig {
    use ArtStyle::*;
    match style {
        // Chibi: đầu:thân ≈ 1:1.3
        ChibiBold | FlatCartoon | PaperCutout | GouacheStorybook | WoodcutFolk | PixelSprite | RisographPrint => Rig { neck: 0.0, head: 58.0, torso_h: 76.0, torso_w: 76.0, arm: 33.0, leg: 29.0, limb_w: 21.0, shoulder: 31.0, hip_w: 17.0 },
        // Dáng cao kiểu anime / truyện tranh
        AnimeCel | SlapstickInk | MangaScreentone | VintageComic | HalftonePrint | EngravingCopper | InkWashSumie | Silhouette | LineArt => Rig { neck: 0.0, head: 34.0, torso_h: 100.0, torso_w: 62.0, arm: 50.0, leg: 64.0, limb_w: 19.0, shoulder: 29.0, hip_w: 14.0 },
        // Animatic vẽ tay: đầu to ~38% chiều cao, vai hẹp, tay chân ống mảnh
        AnimaticInk => Rig { neck: 9.0, head: 39.0, torso_h: 78.0, torso_w: 63.0, arm: 39.0, leg: 39.0, limb_w: 14.5, shoulder: 28.0, hip_w: 13.0 }, // cùng chiều cao cũ nhưng đầu nhỏ lại, thân vai rộng hơn — gần tỷ lệ video mẫu hơn dáng chibi
        RubberHose => Rig { neck: 0.0, head: 50.0, torso_h: 70.0, torso_w: 64.0, arm: 44.0, leg: 40.0, limb_w: 13.0, shoulder: 27.0, hip_w: 15.0 },
        // Doodle: đầu tròn to, thân nhỏ, tay chân mảnh
        DoodleCrayon | StorytimeMinimal | WhiteboardSketch | ChalkboardSketch | WatercolorWash => Rig { neck: 0.0, head: 50.0, torso_h: 66.0, torso_w: 62.0, arm: 34.0, leg: 32.0, limb_w: 14.0, shoulder: 26.0, hip_w: 14.0 },
    }
}
impl Rig { pub fn height(&self) -> f64 { self.leg * 2.0 + self.torso_h + self.head * 1.9 + self.neck } }

#[derive(Debug, Clone, Copy)]
pub struct Joints { pub hip: V, pub neck: V, pub head_c: V, pub head_ang: f64, pub lean: f64, pub s_l: V, pub s_r: V, pub e_l: V, pub e_r: V, pub h_l: V, pub h_r: V, pub hip_l: V, pub hip_r: V, pub k_l: V, pub k_r: V, pub f_l: V, pub f_r: V }

/// Root(Hông) → Torso → Head | Shoulder → Elbow → Hand | Hip → Knee → Foot. Tọa độ cục bộ, gốc = điểm chạm đất, mặt hướng +x.
/// Khóa giải phẫu: khuỷu ≤ 148°, gối ≤ 145°, đầu nghiêng [-30°, 35°], bàn chân không lún dưới mặt đất, hông dồn trọng tâm về chân trụ.
/// Góc nhìn nghiêng / 3/4: pole vector theo hướng thân — khuỷu luôn chĩa ra sau, gối luôn chĩa ra trước.
pub fn solve_rig(r: &Rig, p: &Pose, breath: f64, view: View) -> Joints {
    let (leg, arm) = (r.leg * 2.0, r.arm * 2.0);
    let turned = matches!(view, View::Side | View::ThreeQuarter);
    let wf = match view { View::Side => 0.3, View::ThreeQuarter => 0.78, _ => 1.0 }; // vai & hông hẹp lại khi xoay người
    let (fl, fr) = ([p.fl[0], p.fl[1].min(0.0)], [p.fr[0], p.fr[1].min(0.0)]); // Foot Lock: không lún đất
    let shift = if turned { 0.0 } else { (fr[1] - fl[1]).clamp(-0.3, 0.3) }; // chân trái nhấc → trọng tâm dồn sang phải
    let hip = [p.hip[0] * leg + shift * r.hip_w * 1.4, -leg * 0.96 + p.hip[1] * leg + shift.abs() * leg * 0.03];
    let (d, n) = ([p.lean.sin(), -p.lean.cos()], [p.lean.cos(), p.lean.sin()]);
    let th = r.torso_h * breath;
    let neck = [hip[0] + d[0] * th, hip[1] + d[1] * th];
    let head_ang = p.lean + p.head.clamp(-0.52, 0.61);
    let hl = r.head * 0.88 + r.neck;
    let head_c = [neck[0] + head_ang.sin() * hl, neck[1] - head_ang.cos() * hl];
    let sh = |k: f64| [neck[0] + n[0] * r.shoulder * k * wf - d[0] * 10.0, neck[1] + n[1] * r.shoulder * k * wf - d[1] * 10.0];
    let hp = |k: f64| [hip[0] + n[0] * r.hip_w * k * wf, hip[1] + n[1] * r.hip_w * k * wf];
    let (s_l, s_r, hip_l, hip_r) = (sh(-1.0), sh(1.0), hp(-1.0), hp(1.0));
    let (ae, ke) = if turned { ([1.0, 1.0], [-1.0, -1.0]) } else { ([1.0, -1.0], [1.0, -1.0]) };
    let fw = (r.hip_w + 3.0) * wf;
    let (e_l, h_l) = ik2(s_l, [s_l[0] + p.hl[0] * arm, s_l[1] + p.hl[1] * arm], r.arm, r.arm, ae[0], 148.0);
    let (e_r, h_r) = ik2(s_r, [s_r[0] + p.hr[0] * arm, s_r[1] + p.hr[1] * arm], r.arm, r.arm, ae[1], 148.0);
    let (k_l, f_l) = ik2(hip_l, [-fw + fl[0] * leg, fl[1] * leg], r.leg, r.leg, ke[0], 145.0);
    let (k_r, f_r) = ik2(hip_r, [fw + fr[0] * leg, fr[1] * leg], r.leg, r.leg, ke[1], 145.0);
    Joints { hip, neck, head_c, head_ang, lean: p.lean, s_l, s_r, e_l, e_r, h_l, h_r, hip_l, hip_r, k_l, k_r, f_l, f_r }
}

/// Hướng của diễn viên tại t: (góc nhìn, lật trái/phải, điểm nhìn, độ xoay thân 0 = chính diện … 1 = nghiêng hẳn — chuyển mượt 0.25s quanh mỗi Turn).
pub fn actor_facing(a: &Actor, t: f64) -> (View, bool, Option<&LookAt>, f64) {
    let yaw = |v: View| match v { View::Front | View::Back => 0.0, View::ThreeQuarter => 0.5, View::Side => 1.0 };
    let (mut view, mut flip, mut look, mut turn) = (a.view, a.flip_x, a.look_at.as_ref(), a.yaw.map(|d| d / 90.0).unwrap_or(yaw(a.view)));
    let mut turns: Vec<&Turn> = a.turns.iter().filter(|k| k.time <= t).collect();
    turns.sort_by(|x, y| x.time.total_cmp(&y.time));
    for k in turns {
        let from = turn;
        if let Some(v) = k.view { view = v; }
        if let Some(f) = k.flip_x { flip = f; }
        if k.look_at.is_some() { look = k.look_at.as_ref(); }
        let to = match k.yaw { Some(d) => d / 90.0, None if k.view.is_some() => yaw(view), None => from };
        turn = lerp(from, to, ease(Easing::EaseInOut, (t - k.time) / 0.25));
    }
    (view, flip, look, turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_action_gives_finite_joints_and_face_swap_cuts() {
        for style in [ArtStyle::ChibiBold, ArtStyle::AnimeCel, ArtStyle::DoodleCrayon, ArtStyle::RubberHose] {
            for (name, _) in ACTIONS { for i in 0..40 {
                for view in [View::Front, View::Side] {
                let j = solve_rig(&rig(style), &eval(name, i as f64 * 0.05, 2.0), 1.0, view);
                assert!([j.h_l, j.h_r, j.f_l, j.f_r, j.e_l, j.k_r, j.head_c].iter().flatten().all(|v| v.is_finite()), "{name}");
                assert!(j.f_l[1] <= 1e-6 && j.f_r[1] <= 1e-6, "{name}: chân lún đất");
                // Nhìn nghiêng: gối không bao giờ nằm sau đường hông–bàn chân (không gập ngược)
                if view == View::Side { for (h, k, f) in [(j.hip_l, j.k_l, j.f_l), (j.hip_r, j.k_r, j.f_r)] { assert!((f[0] - h[0]) * (k[1] - h[1]) - (f[1] - h[1]) * (k[0] - h[0]) <= 1e-6, "{name}: gối gập ngược"); } }
            } } }
        }
        let a = Actor { actions: vec![ActionClip { action_name: "run".into(), start_time: 0.0, end_time: 2.0, dx: Some(100.0), easing: Easing::Linear, ..Default::default() }], face_swaps: vec![FaceSwap { time: 1.0, expression: Some(Expression::ComicImpact) }], ..Default::default() };
        assert_eq!(actor_pose(&a, 0.99).pose.expr, Expression::Neutral);
        assert_eq!(actor_pose(&a, 1.0).pose.expr, Expression::ComicImpact);
        assert!((actor_pose(&a, 1.0).x - (a.x + 50.0)).abs() < 1e-9);
        // Tư thế tự do: keyframe hông/ngả thân/đầu ghi đè hành động
        let c = Actor { custom_keyframes: vec![BoneKeyframe { time: 0.0, bone: Bone::Lean, x: 0.4, y: 0.0 }, BoneKeyframe { time: 0.0, bone: Bone::Hip, x: 0.1, y: 0.3 }, BoneKeyframe { time: 0.0, bone: Bone::Head, x: -0.2, y: 0.0 }], ..Default::default() };
        let cp = actor_pose(&c, 1.0).pose;
        assert_eq!((cp.lean, cp.hip, cp.head), (0.4, [0.1, 0.3], -0.2));
        let b = Actor { turns: vec![Turn { time: 1.0, view: Some(View::Side), flip_x: Some(true), ..Default::default() }], ..Default::default() };
        assert_eq!((actor_facing(&b, 0.5).0, actor_facing(&b, 0.5).1), (View::Front, false));
        let f = actor_facing(&b, 1.1);
        assert!(f.0 == View::Side && f.1 && f.3 > 0.0 && f.3 < 1.0 && actor_facing(&b, 2.0).3 == 1.0);
    }
}
