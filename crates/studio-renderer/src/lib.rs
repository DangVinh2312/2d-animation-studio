//! studio-renderer: dựng khung hình tất định bằng CPU (tiny-skia). `render(project, T)` chỉ phụ thuộc dữ liệu + thời gian ảo T,
//! nên xem trước và xuất video cho cùng một hình.
// ponytail: chỉ CPU (tiny-skia), chưa có nhánh GPU wgpu+vello — vài nhân vật vector ở 1080p vẫn đủ nhanh cho xem trước/xuất. Thêm backend vello khi cần 4K hoặc mesh nặng.
mod canvas;
mod draw;
/// Sơ đồ xem trước của chế độ hybrid (vẽ từ khung đã chiếu của `studio-hybrid`).
pub mod hybrid;
/// Hình cuối của chế độ hybrid: biến dạng tranh, ghép lớp, xuất ảnh và phép kiểm trên điểm ảnh.
pub mod hybrid_final;
mod ink;
mod solid;
mod pen;
pub use tiny_skia::Pixmap;

use canvas::*;
use draw::*;
use pen::*;
use std::collections::HashMap;
use std::path::Path;
use studio_core::actions::{actor_facing, actor_pose, rig, shape_rig, solve_rig, Joints, Pose, Rig};
use studio_core::math::{ease, hash, is_blinking, lerp, mouth_shape, parabola, Rng};
use studio_core::*;
use tiny_skia::{BlendMode, Color, FillRule, FilterQuality, Mask, PixmapPaint, Transform};

#[derive(Debug, Clone, Copy)]
pub struct Opts { pub subtitles: bool, /** Onion skin (bóng mờ tư thế trước/sau) — chỉ ở chế độ sketch */ pub onion: bool }
impl Default for Opts { fn default() -> Self { Self { subtitles: true, onion: false } } }

/// Dual-rate clock: nhân vật giữ hình theo `steppedFps` (vẽ tay on twos/threes); máy quay, bokeh, vật bay dùng t mượt.
fn hold(s: &Settings, t: f64) -> f64 { if s.stepped_fps == 0 { t } else { let f = s.stepped_fps as f64; (t * f + 1e-6).floor() / f } }
fn gag(a: &Actor, t: f64) -> Option<GagForm> { a.gags.iter().rev().find(|g| t >= g.start_time && t < g.end_time).map(|g| g.form) }
fn veil(pm: &mut Pixmap, c: Color, a: f64) {
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(Color::from_rgba(c.red(), c.green(), c.blue(), a.clamp(0.0, 1.0) as f32).unwrap());
    if let Some(r) = tiny_skia::Rect::from_xywh(0.0, 0.0, pm.width() as f32, pm.height() as f32) { pm.fill_rect(r, &paint, Transform::identity(), None); }
}
/// Box blur 3 lượt (≈ Gaussian) trên RGBA nhân sẵn alpha; r = bán kính ô (px).
fn blur(pm: &mut Pixmap, r: usize) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    if r == 0 || w < 2 || h < 2 { return; }
    let mut buf = pm.data().to_vec();
    for _ in 0..3 { for horiz in [true, false] {
        let src = buf.clone();
        let (n, lines, step, stride) = if horiz { (w, h, 4, w * 4) } else { (h, w, w * 4, 4) };
        for l in 0..lines { for c in 0..4 {
            let at = |i: usize| src[l * stride + i * step + c] as u32;
            let mut sum: u32 = (0..=r.min(n - 1)).map(at).sum();
            for i in 0..n {
                buf[l * stride + i * step + c] = (sum / ((i + r).min(n - 1) - i.saturating_sub(r) + 1) as u32) as u8; // chia theo số ô thật trong cửa sổ, kẻo mép khung bị tối thành viền
                if i + r + 1 < n { sum += at(i + r + 1); }
                if i >= r { sum -= at(i - r); }
            }
        } }
    } }
    pm.data_mut().copy_from_slice(&buf);
}
/// outer_white_halo: alpha của lớp nhân vật → thu nhỏ 1/4 → làm mờ → khuếch đại (giãn biên) → tô trắng dưới lớp nhân vật.
fn halo(dst: &mut Pixmap, layer: &Pixmap, radius: f64) {
    if radius < 0.5 { return; }
    let Some(mut sm) = Pixmap::new(layer.width().div_ceil(4), layer.height().div_ceil(4)) else { return };
    let bil = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    sm.draw_pixmap(0, 0, layer.as_ref(), &bil, Transform::from_scale(0.25, 0.25), None);
    blur(&mut sm, ((radius / 8.0).round() as usize).max(1));
    for px in sm.data_mut().chunks_exact_mut(4) { let a = (px[3] as u32 * 27 / 10).min(255) as u8; px.copy_from_slice(&[a, a, a, a]); }
    dst.draw_pixmap(0, 0, sm.as_ref(), &bil, Transform::from_scale(4.0, 4.0), None);
}

pub fn camera_at(scene: &Scene, t: f64, s: &Settings) -> (f64, f64, f64) {
    let (c, fps) = (&scene.camera, s.fps);
    let k = ease(c.easing, t / scene.duration.max(1e-3));
    let (mut x, mut y, mut zoom) = (lerp(c.x, c.to_x.unwrap_or(c.x), k), lerp(c.y, c.to_y.unwrap_or(c.y), k), lerp(c.zoom, c.to_zoom.unwrap_or(c.zoom), k));
    if let Some(a) = c.follow.as_ref().and_then(|id| scene.actors.iter().find(|a| &a.id == id)) { let th = hold(s, t); x += actor_pose(a, th).x - a.x; y += actor_pose(a, th).y - a.y; } // bám theo nhịp giữ hình của nhân vật để khung không trượt
    for sh in &c.shakes {
        if t < sh.time || t > sh.time + sh.duration { continue; }
        let d = 1.0 - (t - sh.time) / sh.duration;
        let mut r = Rng::new(((t * fps as f64).floor() as u32).wrapping_mul(7919).wrapping_add(1));
        x += r.sym() * sh.intensity * d; y += r.sym() * sh.intensity * d; zoom *= 1.0 + 0.03 * d;
    }
    (x, y, zoom)
}

struct St { x: f64, y: f64, pose: Pose, action: String, rig: Rig, joints: Joints, kx: f64, ky: f64, scale: f64, lag: f64, /** vận tốc góc cẳng tay [L, R] (rad/s) */ swing: [f64; 2], view: View, turn: f64, /** hướng nhìn cục bộ đã chuẩn hóa */ look: V, gag: Option<GagForm>, /** tay đang đặt lên người bạn diễn (bit 0 = trái, 1 = phải): vẽ lại trên cùng */ over: u8, over_pass: std::cell::Cell<bool> }
impl St {
    fn to_stage(&self, pt: V) -> V { [self.x + pt[0] * self.kx, self.y + pt[1] * self.ky] }
    fn height(&self) -> f64 { self.rig.height() * self.scale }
    fn half_w(&self) -> f64 { (self.rig.head * 1.1).max(self.rig.torso_w * 0.7) * self.scale }
}
/// Độ "cận cảnh" 0..1 theo zoom máy quay: tranh vẽ tay cận cảnh được vẽ lại với tỷ lệ khác (vai rộng, cổ to, đầu bớt to) chứ không phóng to hình chibi.
fn closeup(p: &Project, sc: &Scene, t: f64) -> f64 {
    if p.settings.art_style != ArtStyle::AnimaticInk { return 0.0; }
    let k = ((camera_at(sc, t, &p.settings).2 - 2.8) / 0.8).clamp(0.0, 1.0); // trung cảnh (zoom 2–2.7) còn thấy cả thân nên giữ tỷ lệ chibi; chỉ đặc tả mới vẽ lại
    k * k * (3.0 - 2.0 * k)
}
fn actor_state(p: &Project, sc: &Scene, a: &Actor, t: f64) -> St {
    let mut r = rig(p.settings.art_style);
    let cu = closeup(p, sc, t);
    // Vẽ tay thì mỗi cảnh là một lần vẽ lại: tỷ lệ xê dịch nhẹ theo từng cảnh (±3,5%) chứ không sao y một khuôn
    if p.settings.art_style == ArtStyle::AnimaticInk { let mut q = studio_core::math::Rng::new(hash(&sc.id) ^ hash(&a.character_id)); let mut v = || 1.0 + (q.next() - 0.5) * 0.07; r.torso_w *= v(); r.limb_w *= v(); r.shoulder *= v(); r.head *= 1.0 + (v() - 1.0) * 0.5; }
    r.torso_w *= 1.0 + 0.6 * cu; r.shoulder *= 1.0 + 0.3 * cu; r.arm *= 1.0 + 0.3 * cu; r.neck += 8.0 * cu; r.head *= 1.0 - 0.07 * cu; r.limb_w *= 1.0 + 0.2 * cu;
    if let Some(ch) = p.assets.characters.iter().find(|c| c.id == a.character_id) { shape_rig(&mut r, ch.build, hash(&ch.id), p.settings.art_style == ArtStyle::AnimaticInk && ch.build != Build::Normal); }
    let g = gag(a, t);
    if g == Some(GagForm::BuffMemeForm) { r.torso_w *= 1.75; r.shoulder *= 1.7; r.torso_h *= 1.12; r.arm *= 1.2; } // thân trên phình to, chân giữ nguyên
    let (view, flip, _, turn) = actor_facing(a, t);
    // Dáng đứng không ai cân như tượng: mỗi diễn viên, mỗi cảnh có một thế lệch riêng (nghiêng thân, nghiêng đầu, hai tay buông không đều) khi đứng yên/đứng nói
    let quirk: [f64; 5] = if p.settings.art_style == ArtStyle::AnimaticInk { let mut q = studio_core::math::Rng::new(hash(&sc.id) ^ hash(&a.id) ^ 0x51a7); [(q.next() - 0.5) * 0.1, (q.next() - 0.5) * 0.14, (q.next() - 0.5) * 0.16, (q.next() - 0.5) * 0.16, (q.next() - 0.5) * 0.09] /* hông tính theo chiều dài chân */ } else { [0.0; 5] };
    let solve = |t: f64| { let mut ap = actor_pose(a, t); if matches!(ap.action.as_str(), "idle" | "talk") { ap.pose.lean += quirk[0]; ap.pose.head += quirk[1]; ap.pose.hl[0] += quirk[2]; ap.pose.hr[0] += quirk[3]; ap.pose.hip[0] += quirk[4]; } let j = solve_rig(&r, &ap.pose, 1.0 + 0.015 * (t * 2.5 + (hash(&a.id) % 7) as f64).sin(), view); (ap, j) }; // nhịp thở
    let (ap, joints) = solve(t);
    let (pp, pj) = solve(t - 1.0 / 30.0);
    let wrap = |d: f64| (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let fore = |j: &Joints| [(j.h_l[1] - j.e_l[1]).atan2(j.h_l[0] - j.e_l[0]), (j.h_r[1] - j.e_r[1]).atan2(j.h_r[0] - j.e_r[0])];
    let (f0, f1) = (fore(&pj), fore(&joints));
    // Squash & Stretch: kéo giãn theo vận tốc dọc của hông, giữ nguyên diện tích; phong cách slapstick phóng đại hơn
    let amt = a.squash * look(p.settings.art_style, &p.settings.style_config).squash;
    let stretch = 1.0 + ((ap.pose.hip[1] - pp.pose.hip[1]).abs() * 30.0 * 0.035 * amt).min(0.12 * amt.max(1.0));
    St { over: 0, over_pass: std::cell::Cell::new(false), gag: g, x: ap.x, y: ap.y, pose: ap.pose, action: ap.action, rig: r, joints, kx: if flip { -1.0 } else { 1.0 } * a.scale / stretch, ky: a.scale * stretch, scale: a.scale, lag: (wrap(pj.head_ang - joints.head_ang) * 2.5).clamp(-0.35, 0.35), swing: [wrap(f1[0] - f0[0]) * 30.0, wrap(f1[1] - f0[1]) * 30.0], view, turn, look: [0.0, 0.0] }
}
pub fn prop_pos(pr: &PropInst, t: f64) -> V {
    match &pr.fly { Some(f) if t > f.start_time => parabola([pr.x, pr.y], [f.to_x, f.to_y], f.height, ((t - f.start_time) / (f.end_time - f.start_time).max(1e-3)).clamp(0.0, 1.0)), _ => [pr.x, pr.y] }
}
/// Phim tạm một cảnh để soi nhân vật như tờ "model sheet": cùng một khối 3D xoay 0°/30°/60°/90°/lưng, thêm một dáng đang bước.
/// AI xem tờ này để biết nhân vật trông ra sao ở từng góc trước khi dàn cảnh.
pub fn model_sheet(p: &Project, character_id: &str) -> Option<Project> {
    p.assets.characters.iter().find(|c| c.id == character_id)?;
    let mut q = p.clone();
    let (w, h) = (q.settings.width as f64, q.settings.height as f64);
    let mut r = rig(q.settings.art_style);
    if let Some(ch) = q.assets.characters.iter().find(|c| c.id == character_id) { shape_rig(&mut r, ch.build, hash(&ch.id), q.settings.art_style == ArtStyle::AnimaticInk && ch.build != Build::Normal); }
    let scale = h * 0.5 / r.height();
    let mut sc = Scene { id: "model_sheet".into(), name: "Model sheet".into(), background_id: "blank".into(), duration: 2.0, ..Default::default() };
    for (i, (yaw, view, walk)) in [(0.0, View::Front, false), (30.0, View::ThreeQuarter, false), (60.0, View::ThreeQuarter, false), (90.0, View::Side, false), (0.0, View::Back, false), (45.0, View::Back, false), (45.0, View::ThreeQuarter, true)].into_iter().enumerate() {
        sc.actors.push(Actor { id: format!("m{i}"), character_id: character_id.into(), x: w * (0.08 + 0.14 * i as f64), y: h * 0.82, scale, view, yaw: (view != View::Back || yaw > 0.0).then_some(yaw), actions: vec![ActionClip { id: format!("mc{i}"), action_name: if walk { "walk" } else { "idle" }.into(), start_time: 0.0, end_time: 2.0, ..Default::default() }], ..Default::default() });
    }
    q.scenes = vec![sc];
    Some(q)
}

/// Điểm mốc của một diễn viên trên sân khấu — bạn diễn dùng để với tay, chồm người tới.
#[derive(Clone, Copy)]
struct Snap { x: f64, hip: V, neck: V, head: V, s_l: V, s_r: V, r: f64 }
/// Tương tác giữa các diễn viên: sửa tư thế của người chủ động theo vị trí thật của bạn diễn rồi giải lại khung xương.
/// hold_hands / high_five là đối xứng: bạn diễn cũng tự đưa tay ra gặp ở giữa.
fn interact(sc: &Scene, m: &mut HashMap<&str, St>, t: f64) {
    use InteractKind::*;
    let mut jobs: Vec<(&str, &str, InteractKind, f64)> = vec![];
    for a in &sc.actors { for i in &a.interactions {
        if t < i.start_time || t >= i.end_time || i.target_id == a.id { continue; }
        let Some(other) = sc.actors.iter().find(|o| o.id == i.target_id) else { continue };
        let fade_out = if i.end_time < sc.duration - 0.01 { (i.end_time - t) / 0.3 } else { 1.0 }; // kéo tới hết cảnh thì giữ nguyên dáng tới lúc cắt
        let k = ease(Easing::EaseInOut, ((t - i.start_time) / 0.3).min(fade_out).clamp(0.0, 1.0));
        jobs.push((a.id.as_str(), other.id.as_str(), i.kind, if i.start_time <= 0.0 && fade_out >= 1.0 { 1.0 } else { k }));
        if matches!(i.kind, HoldHands | HighFive) && !other.interactions.iter().any(|j| j.kind == i.kind && j.target_id == a.id) { jobs.push((other.id.as_str(), a.id.as_str(), i.kind, k.max(if i.start_time <= 0.0 && fade_out >= 1.0 { 1.0 } else { 0.0 }))); }
    } }
    if jobs.is_empty() { return; }
    let snap = |st: &St| { let j = &st.joints; Snap { x: st.x, hip: st.to_stage(j.hip), neck: st.to_stage(j.neck), head: st.to_stage(j.head_c), s_l: st.to_stage(j.s_l), s_r: st.to_stage(j.s_r), r: st.rig.head * st.scale } };
    let snaps: HashMap<&str, Snap> = m.iter().map(|(k, s)| (*k, snap(s))).collect();
    for (id, other, kind, k) in jobs {
        let (me, mut o) = (snaps[id], snaps[other]);
        let st = m.get_mut(id).unwrap();
        let dir = if o.x < me.x { -1.0 } else { 1.0 };
        let sx = dir * st.kx.signum(); // phía bạn diễn trong hệ cục bộ của mình
        let loc = |st: &St, p: V| [(p[0] - st.x) / st.kx, (p[1] - st.y) / st.ky];
        if matches!(kind, Kiss | Hug) {
            if kind == Hug { // ôm: tự bước sát lại cho hai thân chạm nhau (ôm hai chiều thì mỗi người đi nửa quãng)
                let mutual = sc.actors.iter().any(|x| x.id == other && x.interactions.iter().any(|i| i.kind == Hug && i.target_id == id && t >= i.start_time && t < i.end_time));
                let excess = ((o.x - me.x).abs() - st.rig.torso_w * st.scale * 0.62).clamp(0.0, 120.0 * st.scale);
                st.x += dir * excess * k * if mutual { 0.5 } else { 1.0 };
                if mutual { let d = -dir * excess * k * 0.5; o.x += d; for v in [&mut o.hip, &mut o.neck, &mut o.head, &mut o.s_l, &mut o.s_r] { v[0] += d; } } // bạn diễn cũng đang bước lại
            }
            // Chồm cả thân: đầu mình tới sát má (thơm) hoặc vai (ôm) bạn diễn
            let tgt = if kind == Kiss { [o.head[0] - dir * (o.r * 1.06 + me.r * 1.02), o.head[1] + o.r * 0.1] } else { [o.neck[0] - dir * me.r * 1.25, o.neck[1] - me.r * 0.95] };
            let (tl, hip) = (loc(st, tgt), st.joints.hip);
            let ang = (tl[0] - hip[0]).atan2(-(tl[1] - hip[1])).clamp(-0.6, 0.6);
            st.pose.lean = lerp(st.pose.lean, ang, k);
            if kind == Kiss { st.pose.head = lerp(st.pose.head, 0.22 * sx, k); if k > 0.5 { st.pose.expr = Expression::Serene; st.pose.mouth = 0.0; } }
            st.joints = solve_rig(&st.rig, &st.pose, 1.0, st.view);
        }
        let hand = |st: &mut St, right: bool, stage: V| {
            let s = if right { st.joints.s_r } else { st.joints.s_l };
            let l = loc(st, stage);
            let arm = st.rig.arm * 2.0;
            let v = [(l[0] - s[0]) / arm, (l[1] - s[1]) / arm];
            if !matches!(kind, HoldHands | HighFive | ArmAround) { st.over |= 1 << right as u8; }
            if right { st.pose.hr = studio_core::math::lerp_v(st.pose.hr, v, k) } else { st.pose.hl = studio_core::math::lerp_v(st.pose.hl, v, k) }
        };
        let near = sx > 0.0; // tay ở phía bạn diễn
        let shoulder = |nearest: bool| if ((o.s_l[0] - me.x).abs() < (o.s_r[0] - me.x).abs()) == nearest { o.s_l } else { o.s_r };
        match kind {
            HoldHands => hand(st, near, [(me.x + o.x) / 2.0, (me.hip[1] + o.hip[1]) / 2.0 + me.r * 0.1]),
            HighFive => hand(st, near, [(me.x + o.x) / 2.0, (me.head[1] + o.head[1]) / 2.0 - me.r * 0.3]),
            PatHead => { st.rig.arm *= 1.0 + 0.16 * k; /* vẽ tay hay "ăn gian" kéo dài tay cho với tới đỉnh đầu */ st.pose.lean = lerp(st.pose.lean, 0.3 * sx, k); st.joints = solve_rig(&st.rig, &st.pose, 1.0, st.view); hand(st, near, [o.head[0] - dir * o.r * 0.55, o.head[1] - o.r * 0.9]) } // nghiêng người sang để tay với tới đỉnh đầu
            ArmAround => { // khoác vai: bước sát vai kề vai, tay vòng sau lưng, bàn tay ló ra đặt trên vai bên kia
                let excess = ((o.x - me.x).abs() - st.rig.torso_w * st.scale * 1.15).clamp(0.0, 120.0 * st.scale);
                st.x += dir * excess * k;
                let sh = shoulder(false);
                hand(st, near, [sh[0] + dir * o.r * 0.12, sh[1] + o.r * 0.1]);
                if k > 0.6 { st.over |= 4 << near as u8; }
            }
            Kiss => {} // chỉ chồm người và nghiêng đầu; tay để tự do cho hành động/keyframe khác
            Hug => { hand(st, near, [o.hip[0] + dir * o.r * 0.42, o.neck[1] + o.r * 0.75]); hand(st, !near, [o.hip[0] - dir * o.r * 0.3, o.neck[1] + o.r * 1.0]); st.over = 1 << near as u8; }
        }
        st.joints = solve_rig(&st.rig, &st.pose, 1.0, st.view);
    }
}

/// Trạng thái mọi diễn viên; lượt 2 tính hướng nhìn (look_at) vì mục tiêu có thể là diễn viên khác đang di chuyển.
fn states<'a>(p: &Project, sc: &'a Scene, t: f64) -> HashMap<&'a str, St> {
    let t = hold(&p.settings, t);
    let mut m: HashMap<&str, St> = sc.actors.iter().map(|a| (a.id.as_str(), actor_state(p, sc, a, t))).collect();
    interact(sc, &mut m, t);
    for a in &sc.actors {
        let Some(l) = actor_facing(a, t).2 else { continue };
        let by_id = l.target_id.as_deref().and_then(|id| m.get(id).map(|s| s.to_stage(s.joints.head_c)).or_else(|| sc.props.iter().find(|pr| pr.id == id).map(|pr| prop_pos(pr, t))));
        let Some(tg) = by_id.or(l.x.zip(l.y).map(|(x, y)| [x, y])) else { continue };
        let st = m.get_mut(a.id.as_str()).unwrap();
        let head = st.to_stage(st.joints.head_c);
        let (dx, dy) = (tg[0] - head[0], tg[1] - head[1]);
        let d = dx.hypot(dy);
        if d < 1.0 { continue; }
        let k = (d / 150.0).min(1.0) / d;
        st.look = [(dx * k * st.kx.signum()).max(if st.turn > 0.3 { -0.4 } else { -1.0 }), dy * k]; // đang quay nghiêng thì không liếc ngược ra sau gáy
    }
    m
}

/// Bố cục khung hình cho UI (chọn/kéo thả, tay nắm IK) + cảnh báo bố cục. Tay nắm: đích chuẩn hóa = (điểm sân khấu − origin) / unit, trục x nhân `flip`.
pub fn layout(p: &Project, time: f64) -> serde_json::Value {
    let (index, t, start) = p.locate(time);
    let Some(sc) = p.scenes.get(index) else { return serde_json::Value::Null };
    let (cx, cy, zoom) = camera_at(sc, t, &p.settings);
    let states = states(p, sc, t);
    let actors: Vec<_> = sc.actors.iter().map(|a| {
        let st = &states[a.id.as_str()];
        let (j, r) = (&st.joints, &st.rig);
        let fw = (r.hip_w + 3.0) * match st.view { View::Side => 0.3, View::ThreeQuarter => 0.78, _ => 1.0 };
        let h = |pos: V, origin: V, unit: f64| serde_json::json!({ "pos": st.to_stage(pos), "origin": st.to_stage(origin), "unit": unit * a.scale });
        serde_json::json!({ "id": a.id, "x": st.x, "y": st.y, "z": a.z_index, "height": st.height(), "halfW": st.half_w(), "flip": st.kx.signum(), "view": st.view, "head": st.to_stage(j.head_c),
            "handles": { "hL": h(j.h_l, j.s_l, r.arm * 2.0), "hR": h(j.h_r, j.s_r, r.arm * 2.0), "fL": h(j.f_l, [-fw, 0.0], r.leg * 2.0), "fR": h(j.f_r, [fw, 0.0], r.leg * 2.0) } })
    }).collect();
    let props: Vec<_> = sc.props.iter().filter(|pr| pr.attach.is_none()).map(|pr| { let [x, y] = prop_pos(pr, t); serde_json::json!({ "id": pr.id, "x": x, "y": y - 40.0 * pr.scale, "r": 90.0 * pr.scale, "z": pr.z_index }) }).collect();
    let explainers: Vec<_> = sc.explainers.iter().filter(|e| t >= e.start_time && t < e.end_time).map(|e| serde_json::json!({ "id": e.id, "x": e.x.min(e.x + e.w), "y": e.y.min(e.y + e.h), "w": e.w.abs(), "h": e.h.abs() })).collect();
    serde_json::json!({ "sceneIndex": index, "sceneId": sc.id, "t": t, "sceneStart": start, "camera": { "x": cx, "y": cy, "zoom": zoom, "roll": sc.camera.roll }, "actors": actors, "props": props, "explainers": explainers, "lint": lint(p, time) })
}

/// Composition Linter: soát lỗi bố cục điện ảnh của khung hình tại `time`. Mỗi cảnh báo: { rule, actorId?, message }.
pub fn lint(p: &Project, time: f64) -> Vec<serde_json::Value> {
    let (index, t, _) = p.locate(time);
    let Some(sc) = p.scenes.get(index) else { return vec![] };
    let (w, h) = (p.settings.width as f64, p.settings.height as f64);
    let (cx, cy, zoom) = camera_at(sc, t, &p.settings);
    let (left, right, top, bot) = (cx - w / 2.0 / zoom, cx + w / 2.0 / zoom, cy - h / 2.0 / zoom, cy + h / 2.0 / zoom);
    let mut out = vec![];
    let mut warn = |rule: &str, actor: Option<&str>, message: String| out.push(serde_json::json!({ "rule": rule, "actorId": actor, "message": message }));
    let states = states(p, sc, t);
    let subs: Vec<f64> = sc.subtitles.iter().filter(|c| c.kind == TextKind::Subtitle && t >= c.start_time && t < c.end_time).map(|c| c.y.unwrap_or(h * if h > w { 0.8 } else { 0.9 })).collect();
    for a in sc.actors.iter().filter(|a| !a.foreground) {
        let (st, id) = (&states[a.id.as_str()], Some(a.id.as_str()));
        let (head, hr) = (st.to_stage(st.joints.head_c), st.rig.head * st.scale);
        if head[0] < left || head[0] > right || head[1] < top || head[1] > bot { warn("out_of_frame", id, format!("Đầu của {} nằm ngoài khung hình", a.id)); continue; }
        if top > head[1] - hr * 0.5 { warn("head_cut", id, format!("Mép trên khung cắt ngang đầu {} — chừa headroom hoặc cận hẳn vào mặt", a.id)); }
        let y_of = |pt: V| st.to_stage(pt)[1];
        // Không cắt khung đúng khớp: cổ, đầu gối, mắt cá
        for (name, y) in [("cổ", y_of(st.joints.neck)), ("đầu gối", (y_of(st.joints.k_l) + y_of(st.joints.k_r)) / 2.0), ("mắt cá chân", st.y - 8.0 * st.scale)] {
            if (bot - y).abs() < (bot - top) * 0.03 { warn("joint_crop", id, format!("Mép dưới khung cắt đúng {name} của {} — nhích máy để cắt ở giữa đùi, eo hoặc ngực", a.id)); }
        }
        if st.turn > 0.3 {
            let front = if st.kx > 0.0 { right - head[0] } else { head[0] - left };
            if front < (right - left - front) * 0.6 { warn("lead_room", id, format!("{} nhìn sát mép khung — chừa khoảng trống (lead room) phía trước mặt", a.id)); }
        }
        let (sy, sr) = ((head[1] - cy) * zoom + h / 2.0, hr * zoom);
        if subs.iter().any(|y| sy + sr * 0.7 > y - h * 0.05 && sy - sr < y + h * 0.05) { warn("subtitle_overlap", id, format!("Phụ đề đè lên mặt {}", a.id)); }
    }
    // Trục 180°: hai nhân vật không được đổi bên trái/phải giữa hai cảnh liền nhau
    if let Some(prev) = index.checked_sub(1).and_then(|i| p.scenes.get(i)) {
        let was = |ch: &str| prev.actors.iter().find(|a| a.character_id == ch).map(|a| a.x);
        'axis: for (i, a) in sc.actors.iter().enumerate() { for b in &sc.actors[i + 1..] {
            if a.character_id == b.character_id { continue; }
            if let (Some(pa), Some(pb)) = (was(&a.character_id), was(&b.character_id)) { if (a.x - b.x) * (pa - pb) < 0.0 { warn("axis_180", None, format!("{} và {} đổi bên so với cảnh trước (vượt trục 180°) — người xem sẽ mất phương hướng", a.id, b.id)); break 'axis; } }
        } }
    }
    out
}

type Images = HashMap<String, Option<Pixmap>>;
fn load_image(path: &Path) -> Option<Pixmap> {
    let img = image::open(path).ok()?.thumbnail(2048, 2048).to_rgba8();
    let (w, h) = img.dimensions();
    let mut data = img.into_raw();
    for px in data.chunks_exact_mut(4) { let a = px[3] as u16; for c in &mut px[..3] { *c = (*c as u16 * a / 255) as u8; } } // tiny-skia cần alpha nhân sẵn
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
}

fn draw_prop_any(pen: &mut Pen, images: &Images, p: &Project, pr: &PropInst, t: f64) {
    match p.assets.props.iter().find(|a| a.id == pr.prop_id) {
        Some(asset) => if let Some(Some(im)) = images.get(&asset.image_file) { let (w, h) = (180.0, 180.0 * im.height() as f64 / im.width() as f64); pen.cv.image(im, -w / 2.0, -h, w, h); },
        None => draw_prop(pen, &pr.prop_id, t),
    }
}
fn draw_actor(pen: &mut Pen, images: &Images, p: &Project, sc: &Scene, a: &Actor, st: &St, t: f64) {
    let Some(ch) = p.assets.characters.iter().find(|c| c.id == a.character_id) else { return };
    let speaking = match &sc.audio.speaker_id { Some(id) => id == &a.id, None => st.action == "talk" };
    let mut amp = if st.action == "talk" { 0.0 } else { st.pose.mouth };
    let zcr = if speaking { sc.audio.lip_sync_zcr.as_ref().and_then(|z| z.get((t * LIPSYNC_RATE) as usize).copied()).unwrap_or(0.0) } else { 0.0 };
    if speaking { amp = match &sc.audio.lip_sync_frames { Some(ls) if !ls.is_empty() => ls.get((t * LIPSYNC_RATE) as usize).copied().unwrap_or(0.0), _ => 0.25 + 0.6 * ((t * 9.0).sin() * (t * 2.1).sin()).abs() }; }
    // Đạo cụ cầm tay xoay theo cẳng tay; tự uốn ngược chiều vung (Bendable Props)
    let held = |hand: Hand| sc.props.iter().find(|pr| pr.attach.as_ref().is_some_and(|at| at.actor_id == a.id && at.hand == hand) && !prop_fixed(&pr.prop_id)).map(|pr| {
        let bend = (pr.bend - st.swing[(hand == Hand::R) as usize] * 0.035).clamp(-1.2, 1.2);
        move |pen: &mut Pen| { pen.cv.rotate(pr.rotation.to_radians()); pen.cv.scale(pr.scale, pr.scale); pen.bend = if bend.abs() < 0.03 { 0.0 } else { bend }; draw_prop_any(pen, images, p, pr, t); pen.bend = 0.0; }
    });
    let (mut l, mut r) = (held(Hand::L), held(Hand::R));
    pen.cv.save(); pen.cv.translate(st.x, st.y); pen.cv.scale(st.kx, st.ky);
    if st.gag == Some(GagForm::SuperSaiyanRage) { // aura_flame_loop: vòng lửa răng cưa đổi dáng mỗi 2 nhịp
        let (hh, hw, n) = (st.rig.height(), st.rig.torso_w, 26);
        let mut r = Rng::new(hash(&a.id) ^ ((t * 12.0).floor() as u32 / 2).wrapping_mul(2654435761));
        let pts: Vec<V> = (0..n).map(|i| { let ang = i as f64 / n as f64 * std::f64::consts::TAU; let k = if i % 2 == 0 { 1.0 } else { 1.3 + r.next() * 0.3 }; [ang.cos() * hw * 1.5 * k, -hh * 0.52 + ang.sin() * hh * 0.62 * k] }).collect();
        pen.shape(poly(&pts, true), Some("#fff3c4"), D.w(3.0));
    }
    // Âm xát/gió (ZCR cao: s, x, ch…) → khép môi dù âm lượng lớn
    let mouth = if zcr > 0.3 { mouth_shape(amp).min(1) } else { mouth_shape(amp) };
    let body = Body { view: st.view, turn: st.turn, look: st.look, hose: a.limb_mode.map(|m| m == LimbMode::RubberHose).unwrap_or(pen.look.hose), arms_only: if st.over_pass.get() { st.over } else { 0 }, cu: closeup(p, sc, t) };
    draw_character(pen, ch, &st.rig, &st.joints, &Face { expr: st.pose.expr, mouth, blink: is_blinking(hash(&a.id), t), tears: st.pose.tears, t, gag: st.gag, lag: st.lag }, &body, l.as_mut().map(|f| f as &mut dyn FnMut(&mut Pen)), r.as_mut().map(|f| f as &mut dyn FnMut(&mut Pen)));
    pen.cv.restore();
}

/// Vị trí sân khấu của đạo cụ (theo tay người cầm nếu đang gắn).
fn prop_stage(states: &HashMap<&str, St>, pr: &PropInst, t: f64) -> (V, f64) {
    match pr.attach.as_ref().and_then(|at| states.get(at.actor_id.as_str()).map(|st| (st, at.hand))) { Some((st, hand)) => (st.to_stage(if hand == Hand::L { st.joints.h_l } else { st.joints.h_r }), pr.scale * st.scale), None => (prop_pos(pr, t), pr.scale) }
}

/// Lớp ánh sáng đêm (bokeh + chóp/quầng sáng): vẽ ở 1/8 độ phân giải rồi phóng to nên tự mờ, hòa trộn Screen lên nền. Dùng t mượt.
fn lights(cv: &mut Canvas, sc: &Scene, states: &HashMap<&str, St>, t: f64, base: Transform, cam: Transform, w: f64, h: f64) {
    const Q: f32 = 8.0;
    let mut sm = Canvas::new(cv.pm.width().div_ceil(8), cv.pm.height().div_ceil(8), base.post_scale(1.0 / Q, 1.0 / Q));
    let mut r = Rng::new(hash(&sc.id) | 1);
    let dot = |sm: &mut Canvas, path: Option<tiny_skia::Path>, c: &str, a: f64| { sm.alpha = a.clamp(0.0, 1.0) as f32; if let Some(p) = path { sm.fill(&p, color(c)); } };
    match sc.lighting.bokeh {
        Bokeh::BokehParty => {
            for i in 0..13 { // đốm sáng ngoài nét: ô-van to và vệt dọc, trắng đơn sắc
                let (x, y, rad, ph) = (r.next() * w, r.next() * h * 0.85, h * (0.05 + r.next() * 0.07), r.next() * 6.28);
                let (x, y) = (x + (t * 0.3 + ph).sin() * h * 0.012, y + (t * 0.23 + ph).cos() * h * 0.012);
                let shape = if i % 3 == 0 { rrect(x - rad * 0.45, y - rad * 2.2, rad * 0.9, rad * 4.4, rad * 0.45) } else { ell(x, y, rad * 0.85, rad) };
                dot(&mut sm, shape, "#ffffff", 0.5 + 0.4 * (0.5 + 0.5 * (t * 1.3 + ph).sin()));
            }
            for k in 0..2 { for i in 0..=14 { let u = i as f64 / 14.0; dot(&mut sm, circle(w * (u * 1.1 - 0.05), h * (0.1 + 0.2 * k as f64 + 0.16 * (u - 0.3 - 0.4 * k as f64).powi(2) + 0.05 * u), h * 0.02), "#ffffff", 0.75 + 0.25 * (t * 3.0 + i as f64 * 1.7).sin()); } } // hai dây đèn võng chéo
        }
        Bokeh::SpeedStreaks => for i in 0..14 { // đèn phố trôi ngược chiều xe: cột sáng dọc + đốm tròn, mờ nhòe
            let (y, len, sp, off, a) = (r.next() * h * 0.6, h * (0.15 + r.next() * 0.35), w * (0.35 + r.next() * 0.5), r.next() * w * 2.0, 0.5 + r.next() * 0.4);
            let (x, wd) = (w * 1.5 - (t * sp + off) % (w * 2.0), h * (0.05 + r.next() * 0.06));
            dot(&mut sm, if i % 3 == 0 { ell(x, y + len * 0.5, wd, wd * 1.1) } else { rrect(x, y, wd, len, wd * 0.5) }, "#ffffff", a);
        },
        Bokeh::Stars => for i in 0..70 { let (x, y, q) = (r.next() * w, r.next() * h * 0.75, h * (0.004 + r.next() * 0.005)); dot(&mut sm, circle(x, y, q), "#ffffff", 0.45 + 0.4 * (t * 2.0 + i as f64).sin()); },
        Bokeh::None => {}
    }
    sm.ts = cam.post_scale(1.0 / Q, 1.0 / Q);
    for c in &sc.lighting.cones {
        let id = c.target_id.as_deref();
        let pos = id.and_then(|id| states.get(id).map(|st| st.to_stage(st.joints.head_c)).or_else(|| sc.props.iter().find(|pr| pr.id == id).map(|pr| { let (pt, k) = prop_stage(states, pr, t); [pt[0], pt[1] - 60.0 * k] }))).unwrap_or([c.x, c.y]);
        let rad = c.radius * if c.flicker { 1.0 + 0.07 * (t * 23.0).sin() + 0.05 * (t * 37.0).sin() } else { 1.0 };
        for i in 0..6 {
            let q = rad * (1.0 - i as f64 / 6.0);
            let shape = match c.angle { None => circle(pos[0], pos[1], q), Some(a) => { let a = a.to_radians(); let pt = |d: f64, l: f64| [pos[0] + (a + d).cos() * l, pos[1] + (a + d).sin() * l]; poly(&[pos, pt(-0.34, q), pt(0.0, q * 1.06), pt(0.34, q)], true) } };
            dot(&mut sm, shape, "#ffffff", 0.1);
        }
    }
    blur(&mut sm.pm, 2);
    cv.pm.draw_pixmap(0, 0, sm.pm.as_ref(), &PixmapPaint { blend_mode: BlendMode::Screen, quality: FilterQuality::Bilinear, ..Default::default() }, Transform::from_scale(Q, Q), None);
}

/// Compositing: nền → (đêm: ánh sáng → hào quang) → nhân vật/đạo cụ/hiệu ứng.
fn draw_scene(cv: &mut Canvas, images: &Images, p: &Project, sc: &Scene, t: f64, o: Opts) {
    let s = &p.settings;
    let (w, h, sketch) = (s.width as f64, s.height as f64, s.render_mode == RenderMode::Sketch);
    let night = sc.lighting.mode == LightMode::NightHaloBokeh && !sketch;
    let (cx, cy, zoom) = camera_at(sc, t, s);
    let states = states(p, sc, t);
    let base = cv.ts;
    cv.save(); cv.translate(w / 2.0, h / 2.0); cv.rotate(sc.camera.roll.to_radians()); cv.scale(zoom, zoom); cv.translate(-cx, -cy);
    let cam = cv.ts;
    {
        let mut pen = Pen::new(cv, s.art_style, &s.style_config, sketch, t);
        pen.dim = night; pen.base = base.sx as f64;
        match p.assets.backgrounds.iter().find(|b| b.id == sc.background_id) {
            Some(bg) => {
                if sketch || night { pen.shape(rect(0.0, 0.0, w, h), Some("#ffffff"), F); pen.cv.alpha = 0.3; }
                if let Some(Some(im)) = images.get(&bg.image_file) { let k = (w / im.width() as f64).max(h / im.height() as f64); pen.cv.image(im, (w - im.width() as f64 * k) / 2.0, (h - im.height() as f64 * k) / 2.0, im.width() as f64 * k, im.height() as f64 * k); }
                pen.cv.alpha = 1.0;
            }
            None => draw_bg(&mut pen, &sc.background_id, w, h, t),
        }
        // Decal bề mặt nằm trên nền, dưới nhân vật. ponytail: decal thuộc về một cảnh, chưa tự giữ sang cảnh sau — agent thêm lại ở cảnh kế nếu cần
        for v in sc.vfx.iter().filter(|v| v.kind == VfxKind::WallCrack && t >= v.start_time && t < v.end_time) { draw_vfx(&mut pen, v, t, s.fps, [v.x, v.y], None, w.min(h) * 0.055, [w, h]); }
    }
    cv.restore();
    if night {
        lights(cv, sc, &states, t, base, cam, w, h);
        let mut layer = Canvas::new(cv.pm.width(), cv.pm.height(), base);
        draw_fg(&mut layer, images, p, sc, &states, t, o, cam);
        halo(&mut cv.pm, &layer.pm, sc.lighting.halo_radius * base.sx as f64);
        cv.pm.draw_pixmap(0, 0, layer.pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    } else { draw_fg(cv, images, p, sc, &states, t, o, cam); }
}

fn draw_fg(cv: &mut Canvas, images: &Images, p: &Project, sc: &Scene, states: &HashMap<&str, St>, t: f64, o: Opts, cam: Transform) {
    let s = &p.settings;
    let (w, h, sketch) = (s.width as f64, s.height as f64, s.render_mode == RenderMode::Sketch);
    let (unit, th) = (w.min(h), hold(s, t));
    let mut pen = Pen::new(cv, s.art_style, &s.style_config, sketch, t);
    pen.cv.save(); pen.cv.ts = cam;
    if sketch && o.onion { for dt in [-0.2, 0.2] { for a in &sc.actors { pen.cv.alpha = 0.2; draw_actor(&mut pen, images, p, sc, a, &actor_state(p, sc, a, (t + dt).clamp(0.0, sc.duration)), t + dt); pen.cv.alpha = 1.0; } } }

    enum Item<'a> { Actor(&'a Actor), Prop(&'a PropInst) }
    let mut items: Vec<(f64, Item)> = sc.actors.iter().map(|a| (if a.foreground { 1e6 } else { a.z_index }, Item::Actor(a))).collect();
    for pr in &sc.props {
        let holder = pr.attach.as_ref().and_then(|at| sc.actors.iter().find(|a| a.id == at.actor_id));
        if pr.attach.is_some() && (holder.is_none() || !prop_fixed(&pr.prop_id)) { continue; } // đạo cụ cầm tay đã vẽ cùng nhân vật
        items.push((holder.map(|a| a.z_index + 0.5).unwrap_or(pr.z_index), Item::Prop(pr)));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, item) in &items {
        match item {
            Item::Actor(a) => {
                let st = &states[a.id.as_str()];
                // Afterimage Rush: lao ngang nhanh → 2 bóng mờ phía sau + sọc tốc độ. 
                let vx = (st.x - actor_pose(a, th - 0.1).x) / 0.1;
                if vx.abs() > 700.0 && !a.foreground && !sketch {
                    for (dt, al) in [(0.14, 0.2), (0.07, 0.4)] { pen.cv.alpha = al; draw_actor(&mut pen, images, p, sc, a, &actor_state(p, sc, a, th - dt), th - dt); }
                    pen.cv.alpha = 1.0;
                    let (hh, d) = (st.height(), -vx.signum());
                    for i in 0..5 { let (y, x0) = (st.y - hh * (0.15 + 0.17 * i as f64), st.x + d * st.half_w() * 1.3); pen.shape(line([x0, y], [x0 + d * hh * (0.9 + 0.35 * ((i * 7) % 3) as f64), y]), None, D.w(3.0)); }
                }
                draw_actor(&mut pen, images, p, sc, a, st, th);
                // Smear: cổ tay vung nhanh giữa hai hình vẽ liền nhau → vài nét quẹt chồng từ vị trí cũ tới vị trí mới (thay cho hình trung gian)
                if !sketch && !a.foreground && s.stepped_fps > 0 {
                    let prev_all = crate::states(p, sc, t - 1.0 / s.stepped_fps as f64); // cùng đường tính với hình hiện tại (kể cả tương tác) để không sinh vệt giả
                    let prev = &prev_all[a.id.as_str()];
                    for (h0, h1) in [(prev.to_stage(prev.joints.h_l), st.to_stage(st.joints.h_l)), (prev.to_stage(prev.joints.h_r), st.to_stage(st.joints.h_r))] {
                        let (dx, dy) = (h1[0] - h0[0] - (st.x - prev.x), h1[1] - h0[1] - (st.y - prev.y)); // chỉ tính chuyển động của tay so với thân
                        let d = dx.hypot(dy);
                        if d < st.height() * 0.3 { continue; }
                        let (nx, ny, mut r) = (-dy / d, dx / d, Rng::new(hash(&a.id) ^ (th * 97.0) as u32));
                        for i in 0..5 { let o = (i as f64 - 2.0) * st.height() * 0.035; let (a0, a1, bow) = (0.1 * r.next(), 0.75 + 0.2 * r.next(), (r.next() - 0.5) * d * 0.25);
                            pen.shape(Pb::new().m(h1[0] - dx * (1.0 - a0) + nx * o, h1[1] - dy * (1.0 - a0) + ny * o).q(h1[0] - dx * 0.5 + nx * (o + bow), h1[1] - dy * 0.5 + ny * (o + bow), h1[0] - dx * (1.0 - a1) + nx * o, h1[1] - dy * (1.0 - a1) + ny * o).end(), None, D.w(2.4)); }
                    }
                }
            }
            Item::Prop(pr) => {
                let ([x, y], k) = prop_stage(states, pr, t);
                pen.cv.save(); pen.cv.translate(x, y); pen.cv.rotate(pr.rotation.to_radians()); pen.cv.scale(k, k);
                pen.bend = pr.bend; draw_prop_any(&mut pen, images, p, pr, t); pen.bend = 0.0;
                pen.cv.restore();
            }
        }
    }
    // Tương tác: cánh tay đặt lên bạn diễn được vẽ lại sau cùng để luôn nằm trên người kia (ôm, xoa đầu, thơm)
    for a in sc.actors.iter().filter(|a| !a.interactions.is_empty()) { let st = &states[a.id.as_str()]; if st.over != 0 && !sketch { st.over_pass.set(true); draw_actor(&mut pen, images, p, sc, a, st, th); st.over_pass.set(false); } }
    for e in sc.explainers.iter().filter(|e| t >= e.start_time && t < e.end_time) { draw_explainer(&mut pen, e, t); }

    for v in sc.vfx.iter().filter(|v| v.kind != VfxKind::WallCrack && t >= v.start_time && t < v.end_time) {
        let actor = v.actor_id.as_deref().and_then(|id| states.get(id));
        let prop = v.prop_id.as_deref().and_then(|id| sc.props.iter().find(|pr| pr.id == id));
        let (pos, dir, u) = match (actor, prop) {
            (Some(st), _) => (st.to_stage(st.joints.head_c), None, st.rig.head * st.scale),
            (_, Some(pr)) => { let (a, b) = (prop_pos(pr, t - 1.0 / 30.0), prop_pos(pr, t)); let l = (b[0] - a[0]).hypot(b[1] - a[1]); if l < 0.5 { continue; } (b, Some([(b[0] - a[0]) / l, (b[1] - a[1]) / l]), 60.0 * pr.scale) } // đứng yên thì không có vạch tốc độ
            _ => ([v.x, v.y], None, unit * 0.055),
        };
        draw_vfx(&mut pen, v, t, s.fps, pos, dir, u, [w, h]);
    }
    pen.cv.restore();
}

/// Lớp chữ (bong bóng thoại, tiêu đề, thẻ chương, phụ đề) — vẽ sau hậu kỳ nên luôn sắc nét, kể cả ở phong cách pixel.
fn draw_overlay(cv: &mut Canvas, p: &Project, sc: &Scene, t: f64, o: Opts) {
    let s = &p.settings;
    let (w, h, sketch) = (s.width as f64, s.height as f64, s.render_mode == RenderMode::Sketch);
    let unit = w.min(h);
    let (cx, cy, zoom) = camera_at(sc, t, s);
    let active = |c: &&TextClip| t >= c.start_time && t < c.end_time;
    let lk = look(s.art_style, &s.style_config);
    let mut pen = Pen::new(cv, s.art_style, &s.style_config, sketch, t);
    pen.cv.aa = true;
    if sc.subtitles.iter().any(|c| c.kind == TextKind::Bubble && active(&c)) {
        let states = states(p, sc, t);
        pen.cv.save();
        pen.cv.translate(w / 2.0, h / 2.0); pen.cv.rotate(sc.camera.roll.to_radians()); pen.cv.scale(zoom, zoom); pen.cv.translate(-cx, -cy);
        // Bong bóng thoại bám theo nhân vật, nằm trong không gian sân khấu
        for c in sc.subtitles.iter().filter(|c| c.kind == TextKind::Bubble).filter(active) {
            let st = c.actor_id.as_deref().and_then(|id| states.get(id));
            let size = unit * 0.04;
            let f = font(&s.font, false, size);
            let lines = f.wrap(&c.text, unit * 0.36);
            let (bw, bh) = (lines.iter().map(|l| f.measure(l)).fold(0.0, f64::max) + size * 1.4, lines.len() as f64 * size * 1.25 + size);
            let head = st.map(|st| st.to_stage(st.joints.head_c)).unwrap_or([w / 2.0, h / 2.0]);
            let (ax, ay) = (c.x.unwrap_or(head[0]), c.y.unwrap_or(head[1] - st.map(|st| st.rig.head * 1.5 * st.scale).unwrap_or(0.0)));
            let (bx, by) = ((ax - bw / 2.0).clamp(10.0, (w - bw - 10.0).max(10.0)), ay - bh - size * 0.8);
            let pop = ease(Easing::ElasticOut, (t - c.start_time) / 0.45);
            pen.cv.save(); pen.cv.translate(ax, ay); pen.cv.scale(pop, pop); pen.cv.translate(-ax, -ay);
            pen.shape(rrect(bx, by, bw, bh, size * 0.7), Some("#ffffff"), D.flat());
            pen.shape(poly(&[[ax - size * 0.4, by + bh - 2.0], [ax, by + bh + size * 0.7], [ax + size * 0.4, by + bh - 2.0]], false), Some("#ffffff"), D.flat());
            let tc = if lk.fill == Fill::Mono && !sketch { color("#222222") } else { pen.text_color("#222222") };
            for (i, l) in lines.iter().enumerate() { text(pen.cv, &f, l, bx + bw / 2.0, by + size * 1.125 + i as f64 * size * 1.25, tc, None); }
            pen.cv.restore();
        }
        pen.cv.restore();
    }

    // Không gian màn hình: thẻ chương (che toàn khung), tiêu đề, phụ đề
    let night = sc.lighting.mode == LightMode::NightHaloBokeh && !sketch;
    let dark = (lk.dark_text || sketch) && !night;
    let (paper, ink) = if sketch { (color("#ffffff"), color("#2a2a2a")) } else if night { (color(NIGHT), color("#f4f4ee")) } else { (color(lk.paper), color(lk.ink)) };
    for c in sc.subtitles.iter().filter(|c| c.kind == TextKind::Chapter).filter(active) {
        let size = unit * if night { 0.13 } else { 0.085 };
        let f = font(if night { "Patrick Hand" } else { &s.font }, !night, size); // thẻ tiêu đề viết tay trên nền đen
        let lines = f.wrap(&c.text, w * 0.76);
        let (tw, th) = (lines.iter().map(|l| f.measure(l)).fold(0.0, f64::max), lines.len() as f64 * size * 1.2);
        cv.save();
        cv.alpha = ((t - c.start_time) / 0.3).min((c.end_time - t) / 0.3).clamp(0.0, 1.0) as f32;
        if let Some(r) = rect(0.0, 0.0, w, h) { cv.fill(&r, paper); }
        let mut jr = Rng::new((t * 6.0).floor() as u32 + 1);
        let boil = if night || lk.boil > 0.0 { size * 0.012 } else { 0.0 }; // chữ rung nhẹ như vẽ tay
        let (x, y) = (c.x.unwrap_or(w / 2.0) + jr.sym() * boil, c.y.unwrap_or(h / 2.0) + jr.sym() * boil);
        // Nét trang trí trên/dưới vẽ lộ dần
        let grow = ease(Easing::CubicOut, (t - c.start_time) / 0.6) * (tw / 2.0 + size);
        if !night { for dy in [-th / 2.0 - size * 0.5, th / 2.0 + size * 0.3] { if let Some(l) = line([x - grow, y + dy], [x + grow, y + dy]) { cv.stroke(&l, ink, size * 0.06); } if let Some(d) = poly(&star_pts(x, y + dy, size * 0.16, 4, 0.5, 0.0), true) { cv.fill(&d, ink); } } }
        for (i, l) in lines.iter().enumerate() { text(cv, &f, l, x, y - th / 2.0 + size * 0.6 + i as f64 * size * 1.2, ink, None); }
        cv.restore();
    }
    for c in sc.subtitles.iter().filter(|c| c.kind == TextKind::Title).filter(active) {
        let size = unit * 0.075;
        let f = font(&s.font, true, size);
        let pop = ease(Easing::ElasticOut, (t - c.start_time) / 0.5);
        cv.save(); cv.translate(c.x.unwrap_or(w / 2.0), c.y.unwrap_or(h * 0.12)); cv.scale(pop, pop);
        for (i, l) in f.wrap(&c.text, w * 0.86).iter().enumerate() { text(cv, &f, l, 0.0, i as f64 * size * 1.2, if dark { ink } else { color("#ffffff") }, (!dark).then_some(("#1c1c1c", size * 0.2))); }
        cv.restore();
    }
    if o.subtitles { for c in sc.subtitles.iter().filter(|c| c.kind == TextKind::Subtitle).filter(active) {
        let size = unit * 0.042;
        let f = font(&s.font, true, size);
        let (lines, lh) = (f.wrap(&c.text, w * 0.84), size * 1.3);
        let (bw, bh) = (lines.iter().map(|l| f.measure(l)).fold(0.0, f64::max) + size * 1.2, lines.len() as f64 * lh + size * 0.5);
        let (x, y) = (c.x.unwrap_or(w / 2.0), c.y.unwrap_or(h * if h > w { 0.8 } else { 0.9 }) - bh / 2.0);
        if let Some(bg) = rrect(x - bw / 2.0, y, bw, bh, size * 0.4) { cv.fill(&bg, color(&s.subtitle_bg)); }
        for (i, l) in lines.iter().enumerate() { text(cv, &f, l, x, y + size * 0.25 + lh * (i as f64 + 0.5), color("#ffffff"), Some(("rgba(0,0,0,0.85)", size * 0.14))); }
    } }
}

/// Một khung hình hoàn chỉnh của một cảnh: hình → hậu kỳ (pixel hóa, vân giấy, lệch bản in) → chữ.
fn frame(images: &Images, p: &Project, sc: &Scene, t: f64, o: Opts, out_w: u32, out_h: u32) -> Pixmap {
    let s = &p.settings;
    let (w, h, sketch) = (s.width as f64, s.height as f64, s.render_mode == RenderMode::Sketch);
    let lk = look(s.art_style, &s.style_config);
    let k = out_w as f64 / w;
    let mut cv = Canvas::new(out_w, out_h, Transform::from_scale(k as f32, k as f32));
    cv.pm.fill(color("#111111"));
    if lk.post == Post::Pixel && !sketch {
        // 8-bit: dựng ở lưới pixel thô không khử răng cưa, giới hạn bảng màu, rồi phóng nearest-neighbor
        let (sw, sh) = ((w / PIXEL).round() as u32, (h / PIXEL).round() as u32);
        let mut small = Canvas::new(sw, sh, Transform::from_scale(1.0 / PIXEL as f32, 1.0 / PIXEL as f32));
        draw_scene(&mut small, images, p, sc, t, o);
        quantize(&mut small.pm);
        cv.pm.draw_pixmap(0, 0, small.pm.as_ref(), &PixmapPaint { quality: FilterQuality::Nearest, ..Default::default() }, Transform::from_scale(out_w as f32 / sw as f32, out_h as f32 / sh as f32), None);
    } else { draw_scene(&mut cv, images, p, sc, t, o); }
    if !sketch && lk.hand { blur(&mut cv.pm, k.round() as usize); } // cọ vẽ tay: mép nét mềm, hơi nhòe như cọ số chứ không sắc như vector
    if !sketch { post(&mut cv.pm, &lk, t, k); }
    // Biến hình hài: chớp trắng 2 frame lúc đổi hình thái
    if !sketch && sc.actors.iter().any(|a| a.gags.iter().any(|g| t >= g.start_time && t < g.start_time + 2.0 / s.fps as f64)) { veil(&mut cv.pm, Color::WHITE, 0.9); }
    draw_overlay(&mut cv, p, sc, t, o);
    cv.pm
}

#[derive(Default)]
pub struct Renderer { images: Images }
impl Renderer {
    pub fn new() -> Self { Self::default() }
    /// Quên ảnh đã nạp (gọi khi đổi dự án).
    pub fn clear(&mut self) { self.images.clear(); }
    fn load(&mut self, p: &Project, dir: Option<&Path>) {
        for asset in p.assets.backgrounds.iter().chain(&p.assets.props) {
            if !self.images.contains_key(&asset.image_file) { let img = dir.and_then(|d| safe_join(d, &asset.image_file)).and_then(|f| load_image(&f)); self.images.insert(asset.image_file.clone(), img); }
        }
    }
    /// Vẽ khung hình tại thời gian phim `time` (giây), rộng `out_w` px (cao theo tỉ lệ, làm chẵn). `dir` = thư mục `.studio` để nạp ảnh.
    pub fn render(&mut self, p: &Project, dir: Option<&Path>, time: f64, out_w: u32, o: Opts) -> Pixmap {
        self.load(p, dir);
        let out_w = out_w.clamp(2, 4096);
        let out_h = (((p.settings.height as f64 * out_w as f64 / p.settings.width as f64).round() as u32) / 2 * 2).max(2);
        let (index, t, _) = p.locate(time);
        let Some(sc) = p.scenes.get(index) else { let mut pm = Pixmap::new(out_w, out_h).unwrap(); pm.fill(color("#111111")); return pm };
        let cur = frame(&self.images, p, sc, t, o, out_w, out_h);
        let td = sc.transition_duration.max(0.05);
        if sc.transition == Transition::Cut || index == 0 || t >= td { return cur; }
        let (prev, k) = (&p.scenes[index - 1], t / td);
        if sc.transition == Transition::FlashWhite { let mut out = cur; veil(&mut out, Color::WHITE, 1.0 - k * k); return out; }
        if matches!(sc.transition, Transition::FadeBlack | Transition::InkDrip) {
            // Nửa đầu: cảnh cũ chìm vào đen (tối dần, hoặc mực chảy từ mép trên); nửa sau: cảnh mới hiện ra từ đen
            if k >= 0.5 { let mut out = cur; veil(&mut out, color(NIGHT), (1.0 - k) * 2.0); return out; }
            let mut out = frame(&self.images, p, prev, prev.duration, o, out_w, out_h);
            if sc.transition == Transition::FadeBlack { veil(&mut out, color(NIGHT), k * 2.0); return out; }
            let (fw, fh, n, mut r) = (out_w as f64, out_h as f64, 18, Rng::new(hash(&sc.id) | 1));
            let ys: Vec<f64> = (0..=n).map(|_| fh * (k * 2.0 * 1.5 - 0.45 * r.next())).collect();
            let mut pb = Pb::new().m(0.0, 0.0).l(0.0, ys[0]);
            for i in 0..n { let (x0, x1) = (fw * i as f64 / n as f64, fw * (i + 1) as f64 / n as f64); pb = pb.q((x0 + x1) / 2.0, ys[i].max(ys[i + 1]) + fh * 0.12, x1, ys[i + 1]); } // mép dưới phồng thành giọt
            if let Some(path) = pb.l(fw, 0.0).z().end() { let mut paint = tiny_skia::Paint::default(); paint.set_color(color(NIGHT)); out.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None); }
            return out;
        }
        let mut out = frame(&self.images, p, prev, prev.duration, o, out_w, out_h);
        let (fw, fh) = (out_w as f64, out_h as f64);
        // Mặt nạ lộ cảnh mới: wipe = màn kéo ngang; engrave = các đường khắc chéo dày dần tới khi kín khung
        let reveal = match sc.transition {
            Transition::Wipe => rect(0.0, 0.0, fw * k, fh),
            Transition::Engrave => {
                let gap = (30.0 * fw / p.settings.width as f64 / sc.transition_density.max(0.1)).max(3.0);
                let (bw, mut x, mut pb) = (gap * k * 1.02, 0.0, Pb::new());
                while x < fw + fh { pb = pb.poly(&[[x, 0.0], [x + bw, 0.0], [x + bw - fh, fh], [x - fh, fh]], true); x += gap; }
                pb.end()
            }
            _ => None,
        };
        let mask = reveal.and_then(|path| { let mut m = Mask::new(out_w, out_h)?; m.fill_path(&path, FillRule::Winding, true, Transform::identity()); Some(m) });
        let opacity = if mask.is_some() { 1.0 } else { k as f32 }; // fade: hòa trộn nguyên khung, không lộ nét chồng
        out.draw_pixmap(0, 0, cur.as_ref(), &PixmapPaint { opacity, ..Default::default() }, Transform::identity(), mask.as_ref());
        out
    }
    /// Bảng khung hình liên tiếp (đánh số thời gian) để AI tự duyệt chuyển động / chuyển cảnh mà không cần xem video.
    pub fn contact_sheet(&mut self, p: &Project, dir: Option<&Path>, times: &[f64], cell_w: u32) -> Pixmap {
        let cols = (times.len() as f64).sqrt().ceil().max(1.0) as usize;
        let ch = (((p.settings.height as f64 * cell_w as f64 / p.settings.width as f64).round() as u32) / 2 * 2).max(2);
        let mut cv = Canvas::new(cell_w * cols as u32, ch * times.len().div_ceil(cols).max(1) as u32, Transform::identity());
        let f = font("Be Vietnam Pro", true, 18.0);
        for (i, &t) in times.iter().enumerate() {
            let (x, y) = ((i % cols) as u32 * cell_w, (i / cols) as u32 * ch);
            let shot = self.render(p, dir, t, cell_w, Opts::default());
            cv.pm.draw_pixmap(x as i32, y as i32, shot.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            let label = format!("{t:.2}s");
            text(&mut cv, &f, &label, x as f64 + f.measure(&label) / 2.0 + 8.0, y as f64 + 16.0, color("#ffffff"), Some(("#000000", 4.0)));
        }
        cv.pm
    }
    /// Storyboard Sheet: lưới khung giữa mỗi cảnh kèm số thứ tự, tên, thời lượng và lời thoại — để duyệt bố cục trước khi xuất.
    pub fn storyboard(&mut self, p: &Project, dir: Option<&Path>) -> Pixmap {
        let (tw, pad, cap) = (480u32, 24.0, 96.0);
        let th = tw as f64 * p.settings.height as f64 / p.settings.width as f64;
        let cols = if p.settings.height > p.settings.width { 4 } else { 3 }.min(p.scenes.len().max(1));
        let rows = p.scenes.len().max(1).div_ceil(cols);
        let mut cv = Canvas::new((pad + cols as f64 * (tw as f64 + pad)) as u32, (pad + rows as f64 * (th + cap + pad)) as u32, Transform::identity());
        cv.pm.fill(color("#fbf8f1"));
        let (bold, small) = (font("Be Vietnam Pro", true, 20.0), font("Be Vietnam Pro", false, 16.0));
        let mut start = 0.0;
        for (i, sc) in p.scenes.iter().enumerate() {
            let (x, y) = (pad + (i % cols) as f64 * (tw as f64 + pad), pad + (i / cols) as f64 * (th + cap + pad));
            let shot = self.render(p, dir, start + sc.duration * 0.5, tw, Opts::default());
            cv.pm.draw_pixmap(x as i32, y as i32, shot.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            if let Some(r) = rect(x, y, tw as f64, shot.height() as f64) { cv.stroke(&r, color("#222222"), 2.0); }
            let title = format!("{}. {} · {:.1}s", i + 1, sc.name, sc.duration);
            text(&mut cv, &bold, &title, x + bold.measure(&title) / 2.0, y + th + 22.0, color("#222222"), None);
            for (n, l) in small.wrap(&sc.audio.text, tw as f64).iter().take(3).enumerate() { text(&mut cv, &small, l, x + small.measure(l) / 2.0, y + th + 46.0 + n as f64 * 20.0, color("#555555"), None); }
            start += sc.duration;
        }
        cv.pm
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn out_dir() -> std::path::PathBuf { let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots"); std::fs::create_dir_all(&d).unwrap(); d }
    /// Animatic ngày/đêm: bảng khung hình để soi bằng mắt + kiểm hào quang, nền đêm, chớp trắng, nhịp giữ hình.
    /// Bảng mẫu nhân vật nét tay: 2 nhân vật × (góc nhìn, biểu cảm, gag, mũ) — để soi bằng mắt.
    #[test]
    fn ink_model_sheet() {
        let mut p = new_project(ArtStyle::AnimaticInk, 1920, 1080, "mẫu");
        p.assets.characters = vec![
            CharacterAsset { id: "boy".into(), name: "Nam".into(), hair: "#111111".into(), hair_style: HairStyle::Short, hat: Hat::None, outfit: Outfit::Casual, top: "#ffffff".into(), bottom: "#ffffff".into(), ..Default::default() },
            CharacterAsset { id: "girl".into(), name: "Vy".into(), hair: "#f2ead8".into(), hair_style: HairStyle::Long, hat: Hat::None, outfit: Outfit::Casual, top: "#ffffff".into(), bottom: "#ffffff".into(), ..Default::default() },
        ];
        let sc = p.scenes[0].clone();
        p.scenes.clear();
        let scale = 560.0 / actions::rig(ArtStyle::AnimaticInk).height();
        let rows: [(View, Expression, Option<GagForm>, Hat); 6] = [(View::Front, Expression::Neutral, None, Hat::None), (View::ThreeQuarter, Expression::Happy, None, Hat::None), (View::Side, Expression::Shocked, None, Hat::Helmet), (View::Back, Expression::Neutral, None, Hat::None), (View::Front, Expression::Serene, Some(GagForm::ImpactKoFace), Hat::Party), (View::Front, Expression::Sad, Some(GagForm::SuperSaiyanRage), Hat::None)];
        for (k, who) in ["boy", "girl"].iter().enumerate() {
            let mut s = Scene { id: format!("s{k}"), background_id: "blank".into(), duration: 2.0, transition: Transition::Cut, ..sc.clone() };
            for (i, (view, expr, gag, hat)) in rows.iter().enumerate() {
                let cid = format!("{who}{i}");
                let base = p.assets.characters[k].clone();
                p.assets.characters.push(CharacterAsset { id: cid.clone(), hat: *hat, ..base });
                let (expr, gag) = if k == 1 && i >= 4 { (if i == 4 { Expression::Serene } else { Expression::Sad }, None) } else { (*expr, *gag) };
                s.actors.push(Actor { id: format!("a{k}{i}"), character_id: cid, x: 170.0 + i as f64 * 315.0, y: 900.0, scale, view: *view, actions: vec![ActionClip { id: format!("c{i}"), action_name: if i == 5 && k == 1 { "cry".into() } else { "idle".into() }, start_time: 0.0, end_time: 2.0, expression: Some(expr), ..Default::default() }], gags: gag.map(|form| Gag { form, start_time: 0.0, end_time: 2.0 }).into_iter().collect(), ..Default::default() });
            }
            p.scenes.push(s);
        }
        let mut r = Renderer::new();
        for k in 0..2 { r.render(&p, None, k as f64 * 2.0 + 1.0, 1920, Opts::default()).save_png(out_dir().join(format!("ink-model-{k}.png"))).unwrap(); }
    }
    /// Model sheet: góc xoay liên tục phải làm thân hẹp dần đều từ chính diện tới nghiêng (không nhảy bậc theo 4 hướng cũ).
    #[test]
    fn ink_model_sheet_yaw_is_continuous() {
        let mut p = new_project(ArtStyle::AnimaticInk, 1920, 1080, "sheet");
        p.assets.characters = vec![CharacterAsset { id: "c".into(), hair: "#111111".into(), top: "#ffffff".into(), bottom: "#ffffff".into(), outfit: Outfit::Student, ..Default::default() }];
        let q = model_sheet(&p, "c").unwrap();
        assert!(model_sheet(&p, "khong-co").is_none());
        let turns: Vec<f64> = q.scenes[0].actors.iter().take(4).map(|a| actor_facing(a, 0.5).3).collect();
        assert!(turns.windows(2).all(|w| w[1] > w[0] + 0.2), "yaw 0/30/60/90 phải cho độ xoay tăng dần: {turns:?}");
        Renderer::new().render(&q, None, 0.5, 1920, Opts::default()).save_png(out_dir().join("ink-turnaround.png")).unwrap();
    }
    /// Dáng người: sáu kiểu phải cho sáu bóng dáng khác nhau (cao/thấp, rộng/hẹp), và hai bên vai không đối xứng tuyệt đối.
    #[test]
    fn ink_builds_sheet() {
        let mut p = new_project(ArtStyle::AnimaticInk, 1920, 1080, "dáng");
        let builds = [Build::Normal, Build::Slim, Build::Chubby, Build::Tall, Build::Small, Build::Broad];
        p.assets.characters = builds.iter().enumerate().map(|(i, b)| CharacterAsset { id: format!("c{i}"), hair: if i % 2 == 0 { "#111111" } else { "#f2ead8" }.into(), hair_style: if i % 2 == 0 { HairStyle::Short } else { HairStyle::Long }, top: "#ffffff".into(), bottom: "#ffffff".into(), build: *b, ..Default::default() }).collect();
        let mut s = Scene { id: "s".into(), background_id: "blank".into(), duration: 2.0, transition: Transition::Cut, ..p.scenes[0].clone() };
        for i in 0..6 { for (k, view) in [View::Front, View::ThreeQuarter].into_iter().enumerate() { s.actors.push(Actor { id: format!("a{i}{k}"), character_id: format!("c{i}"), x: 130.0 + i as f64 * 310.0 + k as f64 * 150.0, y: 880.0, scale: 1.55, view, ..Default::default() }); } }
        p.scenes = vec![s];
        let st = states(&p, &p.scenes[0], 1.0);
        let h = |i: usize| st[format!("a{i}0").as_str()].height();
        assert!(h(3) > h(0) * 1.1 && h(4) < h(0) * 0.92, "tall phải cao hơn, small phải thấp hơn hẳn dáng thường");
        assert!(st["a20"].rig.torso_w > st["a10"].rig.torso_w * 1.4, "chubby phải rộng hơn slim rõ rệt");
        Renderer::new().render(&p, None, 1.0, 1920, Opts::default()).save_png(out_dir().join("ink-builds.png")).unwrap();
    }
    /// Tương tác: nắm tay thì hai bàn tay phải gặp nhau; thơm thì hai đầu phải chạm nhau. Xuất bảng 6 kiểu để soi hình.
    #[test]
    fn ink_interactions_sheet() {
        let mut p = new_project(ArtStyle::AnimaticInk, 1920, 1080, "tương tác");
        p.assets.characters = vec![
            CharacterAsset { id: "boy".into(), name: "Nam".into(), hair: "#111111".into(), hair_style: HairStyle::Short, top: "#ffffff".into(), bottom: "#ffffff".into(), ..Default::default() },
            CharacterAsset { id: "girl".into(), name: "Vy".into(), hair: "#f2ead8".into(), hair_style: HairStyle::Long, top: "#ffffff".into(), bottom: "#ffffff".into(), ..Default::default() },
        ];
        let mut s = Scene { id: "s".into(), background_id: "blank".into(), duration: 2.0, transition: Transition::Cut, ..p.scenes[0].clone() };
        let scale = 330.0 / actions::rig(ArtStyle::AnimaticInk).height();
        use InteractKind::*;
        for (i, (kind, gap, bview, gview)) in [(HoldHands, 85.0, View::Front, View::Front), (Kiss, 52.0, View::Side, View::Front), (Hug, 50.0, View::Side, View::Side), (PatHead, 70.0, View::ThreeQuarter, View::Front), (HighFive, 80.0, View::Side, View::Side), (ArmAround, 56.0, View::Front, View::Front), (HoldHands, 85.0, View::Back, View::Back)].into_iter().enumerate() {
            let c = 140.0 + i as f64 * 272.0;
            s.actors.push(Actor { id: format!("b{i}"), character_id: "boy".into(), x: c - gap, y: 800.0, scale, view: bview, interactions: vec![Interaction { kind, target_id: format!("g{i}"), start_time: 0.0, end_time: 2.0 }], ..Default::default() });
            s.actors.push(Actor { id: format!("g{i}"), character_id: "girl".into(), x: c + gap, y: 800.0, scale, view: gview, flip_x: gview == View::Side, interactions: if kind == Hug { vec![Interaction { kind, target_id: format!("b{i}"), start_time: 0.0, end_time: 2.0 }] } else { vec![] }, ..Default::default() });
        }
        s.vfx.push(Vfx { id: "h".into(), kind: VfxKind::Heart, actor_id: Some("g1".into()), start_time: 0.0, end_time: 2.0, ..Default::default() });
        p.scenes = vec![s];
        let st = states(&p, &p.scenes[0], 1.0);
        let d = |a: V, b: V| (a[0] - b[0]).hypot(a[1] - b[1]);
        let (b0, g0) = (&st["b0"], &st["g0"]);
        assert!(d(b0.to_stage(b0.joints.h_r), g0.to_stage(g0.joints.h_l)) < 14.0, "nắm tay: hai bàn tay chưa gặp nhau");
        let (b1, g1) = (&st["b1"], &st["g1"]);
        let r = b1.rig.head * b1.scale;
        assert!(d(b1.to_stage(b1.joints.head_c), g1.to_stage(g1.joints.head_c)) < r * 2.25, "thơm: hai đầu chưa chạm nhau");
        Renderer::new().render(&p, None, 1.0, 1920, Opts::default()).save_png(out_dir().join("ink-interact.png")).unwrap();
    }
    /// Soi một khung cỡ đầy đủ của phim mẫu: PROBE="cảnh:giây" cargo test -p studio-renderer probe_frame → target/snapshots/probe.png
    #[test]
    fn probe_frame() {
        let Ok(v) = std::env::var("PROBE") else { return };
        let (i, dt) = v.split_once(':').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<f64>().unwrap())).unwrap();
        let p = sample(3).unwrap();
        let t0: f64 = p.scenes[..i].iter().map(|s| s.duration).sum();
        Renderer::new().render(&p, None, t0 + dt, 1920, Opts::default()).save_png(out_dir().join("probe.png")).unwrap();
    }
    #[test]
    fn animatic_day_night_compositing() {
        let p = sample(3).unwrap();
        let mut r = Renderer::new();
        // Bảng soi: 2 khung mỗi cảnh (30% và 75% thời lượng)
        let mut starts = vec![0.0]; for sc in &p.scenes { starts.push(starts.last().unwrap() + sc.duration); }
        let times: Vec<f64> = p.scenes.iter().enumerate().flat_map(|(i, sc)| [starts[i] + sc.duration * 0.3, starts[i] + sc.duration * 0.75]).collect();
        for (n, chunk) in times.chunks(9).enumerate() {
            let mut sheet = Pixmap::new(640 * 3, 360 * 3).unwrap();
            for (i, &t) in chunk.iter().enumerate() { let f = r.render(&p, None, t, 640, Opts::default()); sheet.draw_pixmap((i % 3 * 640) as i32, (i / 3 * 360) as i32, f.as_ref(), &PixmapPaint::default(), Transform::identity(), None); }
            sheet.save_png(out_dir().join(format!("animatic-sheet-{n}.png"))).unwrap();
        }
        let (tn, tf) = (starts[9] + 3.0, starts[5]); // giữa cảnh bánh sinh nhật (đêm); đầu cảnh cú đấm
        let px = |pm: &Pixmap, x: u32, y: u32| { let c = pm.pixel(x, y).unwrap(); c.red() as u32 + c.green() as u32 + c.blue() as u32 };
        // Đêm: góc khung tối, quanh nhân vật có hào quang sáng hơn nền
        let night = r.render(&p, None, tn, 640, Opts::default());
        let dark = r.render(&p, None, starts[12] + 1.0, 640, Opts::default()); // cảnh đêm không bokeh
        assert!(px(&dark, 5, 300) < 120, "nền đêm phải tối: {}", px(&dark, 5, 300));
        let mut q = p.clone(); for sc in &mut q.scenes { sc.lighting.halo_radius = 0.0; }
        let flat = r.render(&q, None, tn, 640, Opts::default());
        let lum = |pm: &Pixmap| pm.pixels().iter().map(|c| c.red() as u64).sum::<u64>();
        assert!(lum(&night) > lum(&flat) + 20_000, "hào quang phải làm sáng vùng quanh nhân vật");
        // Chớp trắng ngay đầu cảnh cú đấm
        let flash = r.render(&p, None, tf + 0.01, 640, Opts::default());
        assert!(px(&flash, 320, 20) > 720, "flash_white phải gần trắng");
        // Dual-rate: trong cùng một nhịp 1/12s nhân vật đứng hình (khung giống hệt khi không có thành phần mượt)
        let mut d = sample(3).unwrap(); d.settings.style_config.grain = Some(0.0); d.settings.style_config.boil = Some(0.0);
        assert_eq!(r.render(&d, None, 1.0 + 0.005, 640, Opts::default()).data(), r.render(&d, None, 1.0 + 0.07, 640, Opts::default()).data(), "nhân vật phải giữ hình trong một nhịp 12 FPS");
        assert_ne!(r.render(&d, None, 1.0, 640, Opts::default()).data(), r.render(&d, None, 1.2, 640, Opts::default()).data());
    }
    /// Dựng thử mọi phim mẫu: tất định (2 lần render giống hệt), có nội dung; lưu PNG vào target/snapshots để xem bằng mắt.
    #[test]
    fn samples_render_deterministically() {
        let out = out_dir();
        let mut r = Renderer::new();
        for i in 0..SAMPLES.len() {
            let mut p = sample(i).unwrap();
            for (n, time) in [0.3, 1.9, 4.6, 6.2, 9.0, 12.5].into_iter().enumerate() {
                if n == 5 { p.settings.render_mode = RenderMode::Sketch; }
                let o = Opts { subtitles: true, onion: n == 5 };
                let a = r.render(&p, None, time, 640, o);
                assert_eq!(a.data(), r.render(&p, None, time, 640, o).data(), "không tất định: mẫu {i} t={time}");
                let first = &a.data()[..4];
                assert!(a.data().chunks_exact(4).any(|px| px != first), "khung hình trống: mẫu {i} t={time}");
                a.save_png(out.join(format!("s{i}_{n}.png"))).unwrap();
            }
            assert!(layout(&p, 2.0)["actors"].is_array());
            r.storyboard(&p, None).save_png(out.join(format!("board{i}.png"))).unwrap();
        }
    }
    /// Cảnh trình diễn: 4 góc nhìn (3/4, chính diện, nghiêng, lưng), áo sọc, nhìn theo mục tiêu, biểu đồ nét tay.
    fn showcase() -> (Project, f64) {
        let mut p = (0..SAMPLES.len()).filter_map(|i| sample(i).ok()).find(|p| p.scenes.iter().any(|sc| sc.actors.len() >= 3)).unwrap();
        p.scenes.retain(|sc| sc.actors.len() >= 3);
        p.scenes.truncate(1);
        p.assets.characters[0].outfit = Outfit::Striped;
        let sc = &mut p.scenes[0];
        let back = Actor { id: "lung".into(), view: View::Back, x: 1500.0, ..sc.actors[1].clone() };
        for (a, (view, x)) in sc.actors.iter_mut().zip([(View::ThreeQuarter, 330.0), (View::Front, 700.0), (View::Side, 1080.0)]) { a.view = view; a.x = x; a.flip_x = false; }
        sc.actors[1].look_at = Some(LookAt { target_id: Some(sc.actors[0].id.clone()), ..Default::default() });
        sc.actors.push(back);
        sc.explainers.push(Explainer { id: "ex".into(), x: 1280.0, y: 150.0, w: 520.0, h: 300.0, values: vec![3.0, 5.0, 9.0], labels: vec!["938".into(), "981".into(), "1288".into()], text: "Cọc gỗ".into(), start_time: 0.0, end_time: 99.0, ..Default::default() });
        (p, 2.6)
    }
    /// Cùng một cảnh qua cả 22 phong cách: không panic, khung hình khác nhau; lưu sheet_*.png (6 phong cách/tờ) để so với tranh mẫu.
    #[test]
    fn every_style_renders() {
        let out = out_dir();
        let mut r = Renderer::new();
        let (mut p, t) = showcase();
        let mut seen = std::collections::HashSet::new();
        let label = font("Be Vietnam Pro", true, 26.0);
        for (n, group) in STYLES.chunks(6).enumerate() {
            let mut sheet = Canvas::new(1280, 1080, Transform::identity());
            for (i, (id, ..)) in group.iter().enumerate() {
                p.settings.art_style = serde_json::from_value(serde_json::json!(id)).unwrap();
                p.settings.style_config = Default::default();
                let a = r.render(&p, None, t, 640, Opts::default());
                assert!(seen.insert(a.data().to_vec()), "phong cách {id} cho hình trùng phong cách khác");
                let (x, y) = ((i % 2) as i32 * 640, (i / 2) as i32 * 360);
                sheet.pm.draw_pixmap(x, y, a.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                text(&mut sheet, &label, id, x as f64 + 320.0, y as f64 + 24.0, color("#ff2d55"), Some(("#ffffff", 5.0)));
            }
            sheet.pm.save_png(out.join(format!("sheet_{n}.png"))).unwrap();
        }
        // Tốc độ dựng 1080p (in ra khi chạy với --nocapture)
        for (id, ..) in STYLES {
            p.settings.art_style = serde_json::from_value(serde_json::json!(id)).unwrap();
            let t0 = std::time::Instant::now();
            for i in 0..5 { r.render(&p, None, t + i as f64 / 30.0, 1920, Opts::default()); }
            println!("1080p {id}: {:.0} ms/khung", t0.elapsed().as_secs_f64() * 200.0);
        }
    }
    #[test]
    fn lint_flags_bad_framing() {
        let mut p = sample(0).unwrap();
        p.scenes.retain(|sc| !sc.actors.is_empty());
        p.scenes.truncate(1);
        let sc = &mut p.scenes[0];
        sc.subtitles.clear();
        sc.camera = Camera { x: p.settings.width as f64 / 2.0, y: p.settings.height as f64 / 2.0, zoom: 1.0, to_x: None, to_y: None, to_zoom: None, ..sc.camera.clone() };
        let rules = |p: &Project| lint(p, 0.5).iter().map(|w| w["rule"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert!(!rules(&p).iter().any(|r| r == "joint_crop" || r == "out_of_frame"), "{:?}", rules(&p));
        // Hạ mép dưới khung xuống đúng cổ diễn viên đầu tiên
        let a = p.scenes[0].actors[0].clone();
        let st = actor_state(&p, &p.scenes[0], &a, 0.5);
        let neck = st.to_stage(st.joints.neck);
        let c = &mut p.scenes[0].camera;
        c.zoom = 2.0; c.x = neck[0]; c.y = neck[1] - p.settings.height as f64 / 4.0;
        assert!(rules(&p).iter().any(|r| r == "joint_crop"), "{:?}", rules(&p));
        // Diễn viên quay nghiêng nhìn sát mép khung
        p.scenes[0].actors[0].view = View::Side;
        let c = &mut p.scenes[0].camera;
        c.x = neck[0] + if a.flip_x { 1.0 } else { -1.0 } * p.settings.width as f64 * 0.2; c.y = neck[1];
        assert!(rules(&p).iter().any(|r| r == "lead_room"), "{:?}", rules(&p));
    }
}
