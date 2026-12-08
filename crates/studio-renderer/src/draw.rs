//! Hình vẽ thủ tục: nhân vật (Modular Vector Rig), đạo cụ, bối cảnh, Comic VFX.
use crate::canvas::*;
use crate::pen::*;
use studio_core::actions::{Joints, Rig};
use studio_core::math::{ease, Rng};
use studio_core::*;
use std::f64::consts::PI;

macro_rules! frame { ($p:expr, $o:expr, $ang:expr, $body:block) => {{ $p.cv.save(); $p.cv.translate($o[0], $o[1]); $p.cv.rotate($ang); $body; $p.cv.restore(); }}; }

pub struct Face { pub expr: Expression, pub mouth: u8, pub blink: bool, pub tears: bool, pub t: f64, /** Biến hình hài đang bật */ pub gag: Option<GagForm>, /** Độ trễ của tóc/mũ so với đầu (secondary motion) */ pub lag: f64 }
/// Hướng thân: `turn` 0 = chính diện … 1 = nghiêng hẳn (mặt quay về +x); `look` = hướng nhìn cục bộ đã chuẩn hóa (-1..1).
pub struct Body { pub view: View, pub turn: f64, pub look: V, pub hose: bool, /** chỉ vẽ lại tay (bit 0 = trái, bit 1 = phải) đè lên bạn diễn — lượt vẽ thứ hai của tương tác */ pub arms_only: u8, /** độ cận cảnh 0..1: cận cảnh thì lược bớt chi tiết (quai ba lô) như tranh vẽ lại */ pub cu: f64 }
pub type Held<'h> = Option<&'h mut dyn FnMut(&mut Pen)>;

fn dim(c: &str, k: f32) -> String { let c = darker(color(c), k); format!("#{:02x}{:02x}{:02x}", (c.red() * 255.0) as u8, (c.green() * 255.0) as u8, (c.blue() * 255.0) as u8) }
fn lerp_v(a: V, b: V, t: f64) -> V { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] }

pub fn draw_character(p: &mut Pen, ch: &CharacterAsset, r: &Rig, j: &Joints, f: &Face, b: &Body, held_l: Held, held_r: Held) {
    if p.look.hand && !p.sketch { return crate::ink::draw_ink_character(p, ch, r, j, f, b, held_l, held_r); }
    let (rr, lw, dots, chibi, y) = (r.head, r.limb_w, p.dots(), r.head >= 55.0, b.turn);
    let (turned, back, hose) = (matches!(b.view, View::Side | View::ThreeQuarter), b.view == View::Back, b.hose);
    let ink = p.ink;
    let (rage, buff, ko) = (f.gag == Some(GagForm::SuperSaiyanRage), f.gag == Some(GagForm::BuffMemeForm), f.gag == Some(GagForm::ImpactKoFace));
    let expr = if rage { Expression::Angry } else if ko { Expression::Sad } else { f.expr };
    let hair_style = if rage { HairStyle::Spiky } else { ch.hair_style };
    let (skin, hair, top, bottom) = (ch.skin.as_str(), ch.hair.as_str(), ch.top.as_str(), ch.bottom.as_str());
    let short = matches!(ch.outfit, Outfit::Casual | Outfit::Striped | Outfit::Student) && !hose;
    // Chi phía xa tối hơn ~10% để tách lớp (Smart Mirroring: thứ tự lớp theo hướng thân, không theo trái/phải cố định)
    let leg = |p: &mut Pen, h: V, k: V, ft: V, far: bool, toe: f64| {
        p.tube(h, k, ft, [lw * 1.2, lw, lw * 0.82], &if far { dim(bottom, 0.1) } else { bottom.to_string() }, hose);
        p.shape(ell(ft[0] + toe * 5.0, ft[1] - lw * 0.3, lw * 0.8 + 3.0, lw * 0.42 + 2.0), Some(if far { "#2b2222" } else { "#3b2f2f" }), D);
    };
    let arm = |p: &mut Pen, s: V, e: V, h: V, far: bool, prop: Held| {
        let (sk, tp) = if far { (dim(skin, 0.1), dim(top, 0.1)) } else { (skin.to_string(), top.to_string()) };
        let w = lw * if buff { 1.75 } else { 0.85 };
        if short { p.tube(s, e, h, [w, w * 0.9, w * 0.75], &sk, false); p.tube(s, lerp_v(s, e, 0.42), lerp_v(s, e, 0.78), [w * 1.3, w * 1.3, w * 1.36], &tp, false); } // tay áo ngắn
        else { p.tube(s, e, h, [w * 1.1, w, w * 0.85], &tp, hose); }
        if let Some(draw) = prop { frame!(p, h, (h[1] - e[1]).atan2(h[0] - e[0]) + PI / 2.0, { draw(p) }); }
        p.shape(circle(h[0], h[1], if dots { 7.0 } else { lw * 0.52 }), Some(&sk), D);
    };
    let long_hair = |p: &mut Pen| frame!(p, j.head_c, j.head_ang + f.lag, { p.shape(rrect(-rr * 1.08, -rr * 0.7, rr * 2.16, rr * 2.15, rr * 0.6), Some(hair), D) });

    if ch.hair_style == HairStyle::Long && !back { long_hair(p); }
    let (mut held_l, mut held_r) = (held_l, held_r);
    if turned { arm(p, j.s_l, j.e_l, j.h_l, true, held_l.take()); leg(p, j.hip_l, j.k_l, j.f_l, true, 1.0); leg(p, j.hip_r, j.k_r, j.f_r, false, 1.0); }
    else { let toe = if back { 0.0 } else { 1.0 }; leg(p, j.hip_l, j.k_l, j.f_l, false, -toe); leg(p, j.hip_r, j.k_r, j.f_r, false, toe); }

    // Thân áo (hẹp dần khi xoay người)
    let hh = (j.neck[0] - j.hip[0]).hypot(j.neck[1] - j.hip[1]);
    let w = r.torso_w / 2.0 * (1.0 - 0.34 * y);
    let bw = w * if rr < 40.0 { 0.78 } else { 1.02 };
    frame!(p, j.hip, j.lean, {
        let body = Pb::new().m(-bw, 8.0).l(-w, -hh * 0.7).q(-w, -hh, -w * 0.6, -hh).l(w * 0.6, -hh).q(w, -hh, w, -hh * 0.7).l(bw, 8.0).q(0.0, 16.0, -bw, 8.0).z().end();
        p.shape(body.clone(), Some(top), D.shade());
        match ch.outfit {
            _ if buff && !back => { // cơ ngực + múi bụng cường điệu
                p.shape(Pb::new().m(-w * 0.82, -hh * 0.64).q(-w * 0.4, -hh * 0.44, 0.0, -hh * 0.62).q(w * 0.4, -hh * 0.44, w * 0.82, -hh * 0.64).end(), None, D.w(3.0));
                p.shape(line([0.0, -hh * 0.56], [0.0, -hh * 0.1]), None, D.w(2.5));
                for k in [0.4, 0.25] { p.shape(line([-w * 0.36, -hh * k], [w * 0.36, -hh * k]), None, D.w(2.5)); }
            }
            Outfit::Soldier => { p.shape(rect(-bw, -hh * 0.3, bw * 2.0, 9.0), Some("#5d4037"), D.w(2.0)); if !back { p.shape(rect(-5.0 + w * 0.5 * y, -hh * 0.3 - 1.0, 10.0, 11.0), Some("#ffca28"), D.w(2.0)); } }
            Outfit::Ancient => { if !back { p.shape(line([-w * 0.45, -hh], [w * 0.15, -hh * 0.42]), None, D.w(2.5)); p.shape(line([w * 0.45, -hh], [-w * 0.05, -hh * 0.62]), None, D.w(2.5)); } p.shape(rect(-bw, -hh * 0.36, bw * 2.0, 8.0), Some("#b23a48"), D.w(2.0)); }
            Outfit::Casual => if !back { p.shape(poly(&[[-w * 0.3 + w * 0.4 * y, -hh], [w * 0.4 * y, -hh * 0.78], [w * 0.3 + w * 0.4 * y, -hh]], false), None, D.w(2.5)) },
            Outfit::Student => if !back { for sd in [-1.0, 1.0] { p.shape(line([sd * w * 0.55, -hh * 0.98], [sd * w * 0.7, -hh * 0.45]), None, D.w(4.0)); } } else { p.shape(rrect(-w * 0.7, -hh * 0.95, w * 1.4, hh * 0.75, 8.0), Some("#607d8b"), D); },
            Outfit::Striped => if let Some(body) = &body {
                let c = if luma(color(top)) > 0.7 { "#d94f4f" } else { "#ffffff" };
                p.cv.save(); p.cv.clip(body);
                for i in 0..4 { let sy = -hh * (0.12 + 0.22 * i as f64); p.shape(Pb::new().m(-w * 1.2, sy).q(0.0, sy + 5.0, w * 1.2, sy).end(), None, D.st(c).w(hh * 0.1)); }
                p.cv.restore();
            },
        }
    });
    if turned { arm(p, j.s_r, j.e_r, j.h_r, false, held_r.take()); }
    else { arm(p, j.s_l, j.e_l, j.h_l, false, held_l.take()); arm(p, j.s_r, j.e_r, j.h_r, false, held_r.take()); }

    // Đầu
    frame!(p, j.head_c, j.head_ang, {
        if y > 0.3 && !back && !dots { p.shape(circle(rr * 0.99, rr * 0.2, rr * 0.13 * y), Some(skin), D); } // mũi nhô ra khi quay nghiêng
        p.shape(ell(0.0, 0.0, rr * 1.04, rr), Some(skin), D.shade());
        p.cv.save(); p.cv.rotate(f.lag * 0.5); p.cv.translate(-rr * 0.07 * y, 0.0);
        match hair_style {
            HairStyle::Bald => {}
            _ if back => { if ch.hair_style == HairStyle::Bun { p.shape(ell(0.0, -rr * 1.22, rr * 0.4, rr * 0.34), Some(hair), D); } p.shape(ell(0.0, -rr * 0.06, rr * 1.08, rr * 1.0), Some(hair), D.shade()); }
            HairStyle::Spiky => {
                let mut pts: Vec<V> = vec![[-rr * 1.05, -rr * 0.1]];
                for i in 0..=8 { let a = PI * (1.08 + i as f64 * 0.84 / 8.0); let q = rr * if i % 2 == 1 { if rage { 2.2 + 0.18 * ((f.t * 12.0).floor() % 2.0) } else { 1.5 } } else { 1.02 }; pts.push([a.cos() * q, a.sin() * q]); }
                pts.extend([[rr * 1.05, -rr * 0.1], [rr * 0.4, -rr * 0.6], [-rr * 0.4, -rr * 0.55]]);
                p.shape(poly(&pts, true), Some(hair), D);
            }
            _ => {
                if ch.hair_style == HairStyle::Bun { p.shape(ell(0.0, -rr * 1.22, rr * 0.4, rr * 0.34), Some(hair), D); }
                p.shape(Pb::new().m(-rr * 1.06, -rr * 0.05).c(-rr * 1.25, -rr * 1.45, rr * 1.25, -rr * 1.45, rr * 1.06, -rr * 0.05).c(rr * 0.75, -rr * 0.75, -rr * 0.2, -rr * 0.55, -rr * 0.5, -rr * 0.5).c(-rr * 0.75, -rr * 0.45, -rr * 0.95, -rr * 0.3, -rr * 1.06, -rr * 0.05).z().end(), Some(hair), D);
            }
        }
        let dome = |k: f64| Pb::new().m(-rr * 1.05, -rr * 0.45).c(-rr * 1.05, -rr * k, rr * 1.05, -rr * k, rr * 1.05, -rr * 0.45).z().end();
        match ch.hat {
            Hat::Pith => { p.shape(dome(1.6), Some("#5b7a3a"), D.shade()); p.shape(ell(0.0, -rr * 0.45, rr * 1.38, rr * 0.2), Some("#4d6a31"), D); if !back { p.shape(circle(rr * 0.5 * y, -rr * 0.85, rr * 0.2), Some("#d32f2f"), D.w(2.0)); p.shape(star(rr * 0.5 * y, -rr * 0.85, rr * 0.15), Some("#ffeb3b"), D.ns()); } }
            Hat::Khan => { p.shape(ell(0.0, -rr * 0.8, rr * 1.02, rr * 0.44), Some("#1f2a5a"), D.shade()); p.shape(Pb::new().m(-rr * 0.8, -rr * 0.75).q(0.0, -rr * 0.45, rr * 0.8, -rr * 0.75).end(), None, D.w(2.5)); }
            Hat::Cap => { p.shape(dome(1.5), Some(top), D.shade()); if !back { p.shape(ell(rr * 0.8, -rr * 0.47, rr * 0.65, rr * 0.14), Some(top), D); } }
            Hat::Non => p.shape(Pb::new().m(-rr * 1.65, -rr * 0.35).l(0.0, -rr * 1.65).l(rr * 1.65, -rr * 0.35).q(0.0, -rr * 0.1, -rr * 1.65, -rr * 0.35).z().end(), Some("#e8d59a"), D.shade()),
            Hat::Party => {
                p.shape(poly(&[[-rr * 0.55, -rr * 0.84], [rr * 0.08, -rr * 2.1], [rr * 0.62, -rr * 0.8]], true), Some("#ffd54f"), D);
                for k in [0.35, 0.68] { p.shape(line([lerp_v([-rr * 0.55, -rr * 0.84], [rr * 0.08, -rr * 2.1], k)[0], lerp_v([-rr * 0.55, -rr * 0.84], [rr * 0.08, -rr * 2.1], k)[1]], lerp_v([rr * 0.62, -rr * 0.8], [rr * 0.08, -rr * 2.1], k)), None, D.w(2.5)); }
                p.shape(circle(rr * 0.08, -rr * 2.14, rr * 0.17), Some("#ff6b81"), D.w(2.5));
            }
            Hat::Helmet => { p.shape(dome(1.66), Some("#e53935"), D.shade()); p.shape(rrect(-rr * 1.1, -rr * 0.52, rr * 2.2, rr * 0.2, rr * 0.1), Some("#b71c1c"), D.w(2.5)); if !back { p.shape(Pb::new().m(-rr * 0.9, -rr * 0.34).q(0.0, -rr * 0.2, rr * 0.9, -rr * 0.34).end(), None, D.w(2.5)); } }
            Hat::None => {}
        }
        p.cv.restore();
        if back { if ch.hair_style == HairStyle::Long { p.cv.rotate(f.lag); p.shape(rrect(-rr * 1.08, -rr * 0.7, rr * 2.16, rr * 2.15, rr * 0.6), Some(hair), D.shade()); } return p.cv.restore(); }
        if y > 0.4 && !dots { let (ex, e) = (-rr * 0.22 * y, rr * 0.13); p.shape(Pb::new().m(ex + e, rr * 0.2 - e).q(ex - e * 1.3, rr * 0.2, ex + e, rr * 0.2 + e).end(), None, D.w(2.5)); } // tai lộ ra phía sau

        // Facial Shift: ngũ quan trượt theo góc quay đầu, mắt phía xa co lại rồi khuất hẳn; lớp mặt đổi tức thì theo expr (Face Swapping)
        let (fx, ey, ex) = (rr * (0.02 + 0.42 * y) + b.look[0] * rr * 0.1, rr * 0.1 + b.look[1] * rr * 0.07, rr * 0.4 * (1.0 - 0.5 * y));
        let big = matches!(expr, Expression::Shocked | Expression::ComicImpact);
        let (erx, ery) = if dots { (rr * 0.07, rr * 0.07) } else if chibi { (rr * 0.13, rr * 0.2) } else { (rr * 0.1, rr * 0.13) };
        for sd in [-1.0, 1.0] {
            let far = sd > 0.0;
            if far && y > 0.85 { continue; }
            let (x, erx) = (fx + sd * ex, erx * if far { 1.0 - 0.45 * y } else { 1.0 });
            if ko { let e = rr * 0.15; p.shape(line([x - e, ey - e], [x + e, ey + e]), None, D.w(4.0)); p.shape(line([x - e, ey + e], [x + e, ey - e]), None, D.w(4.0)); }
            else if expr == Expression::Serene { p.shape(Pb::new().m(x - erx * 1.6, ey + erx * 0.5).q(x, ey - erx * 1.6, x + erx * 1.6, ey + erx * 0.5).end(), None, D.w(3.0)); } // mắt nhắm cong lên
            else if f.blink && !big { p.shape(Pb::new().m(x - erx * 1.3, ey).q(x, ey + erx, x + erx * 1.3, ey).end(), None, D.w(3.0)); }
            else if big { p.shape(ell(x, ey, rr * 0.2 * erx / (rr * 0.1).max(erx), rr * 0.2), Some("#ffffff"), D.w(2.5)); p.shape(circle(x + b.look[0] * rr * 0.08, ey + b.look[1] * rr * 0.08, rr * 0.05), Some(ink), D.ns()); }
            else if p.look.eyes == Eyes::Pie && !p.sketch { p.shape(ell(x, ey, erx * 1.15, ery * 1.6), Some(ink), D.ns()); p.shape(poly(&[[x, ey], [x + erx * 1.3, ey - ery * 1.1], [x + erx * 1.3, ey - ery * 0.1]], true), Some("#ffffff"), D.ns()); }
            else { p.shape(ell(x, ey, erx, ery), Some(ink), D.ns()); if !dots { p.shape(circle(x + erx * 0.3, ey - ery * 0.4, erx * 0.35), Some("#ffffff"), D.ns()); } }
            let slope = match expr { Expression::Angry => 1.0, Expression::Sad => -1.0, _ => 0.0 };
            if slope != 0.0 { p.shape(line([x - sd * rr * 0.15, ey - rr * 0.3 + slope * rr * 0.07], [x + sd * rr * 0.17, ey - rr * 0.3 - slope * rr * 0.07]), None, D.w(3.5)); }
            if p.look.blush && !p.sketch { p.shape(ell(fx + sd * rr * 0.62 * (1.0 - 0.45 * y), rr * 0.4, rr * 0.16, rr * 0.09), Some("rgba(255,110,110,0.4)"), D.ns()); }
            if f.tears { for i in 0..2 { p.shape(ell(x, ey + rr * 0.25 + ((f.t * 1.4 + i as f64 * 0.5) % 1.0) * rr * 0.9, rr * 0.07, rr * 0.12), Some("#6ec6ff"), D.w(2.0)); } }
        }
        if ko { for i in 0..3 { let sx = fx + rr * (0.45 + 0.11 * i as f64) * (1.0 - 0.4 * y); p.shape(line([sx, rr * 0.3], [sx - rr * 0.1, rr * 0.52]), None, D.w(2.5)); } } // vết xước má
        let (mx, my, a) = (fx + rr * 0.08 * y, rr * 0.52, rr * 0.2 * (1.0 - 0.45 * y));
        if f.mouth > 0 { p.shape(ell(mx, my, (rr * (0.1 + 0.035 * f.mouth as f64)) * (1.0 - 0.4 * y), rr * [0.05, 0.11, 0.19][f.mouth as usize - 1]), Some("#7a2b2b"), D.w(2.5)); }
        else if big { p.shape(ell(mx, my, rr * 0.09, rr * 0.13), Some("#7a2b2b"), D.w(2.5)); }
        else if matches!(expr, Expression::Sad | Expression::Angry) { p.shape(Pb::new().m(mx - a, my + a * 0.4).q(mx, my - a * 0.5, mx + a, my + a * 0.4).end(), None, D.w(3.0)); }
        else { p.shape(Pb::new().m(mx - a, my - a * 0.1).q(mx, my + a * if expr == Expression::Happy { 1.1 } else { 0.45 }, mx + a, my - a * 0.1).end(), None, D.w(3.0)); }

        if expr == Expression::ComicImpact { for i in 0..10 {
            let ang = i as f64 / 10.0 * PI * 2.0 + ((f.t * 8.0).floor() % 2.0) * 0.3;
            let (r1, r2) = (rr * 1.75, rr * (2.15 + (i % 2) as f64 * 0.3));
            p.shape(line([ang.cos() * r1, ang.sin() * r1], [ang.cos() * r2, ang.sin() * r2]), None, D.w(5.0));
        } }
    });
}

/// Explainer Layer: đồ họa giải thích vẽ lộ nét dần (stroke-trim) trong `reveal` giây.
pub fn draw_explainer(p: &mut Pen, e: &Explainer, t: f64) {
    let k = ((t - e.start_time) / e.reveal.max(0.05)).clamp(0.0, 1.0);
    let (x, y, w, h) = (e.x, e.y, e.w, e.h);
    let tc = p.text_color(&e.color);
    p.tint = Some(color(&e.color));
    // Vẽ phần đầu của nét trong khoảng tiến độ [from, to]
    let draw = |p: &mut Pen, path: Option<tiny_skia::Path>, from: f64, to: f64, lw: f64| { let u = (k - from) / (to - from); if u > 0.0 { p.shape(path.and_then(|pa| trim(&pa, u.min(1.0))), None, D.w(lw)); } };
    let num = |v: f64| if v.fract().abs() < 1e-9 || v.abs() >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") };
    let max = e.values.iter().fold(1e-9f64, |m, v| m.max(v.abs()));
    let n = e.values.len().max(1) as f64;
    let size = (h * 0.13).clamp(26.0, 72.0);
    let f = font("Patrick Hand", false, size);
    let label = |p: &mut Pen, s: &str, cx: f64, cy: f64| text(p.cv, &f, s, cx, cy, tc, None);
    let axes = Pb::new().m(x, y).l(x, y + h).l(x + w, y + h).end();
    match e.kind {
        ExplainerKind::BarChart => {
            draw(p, axes, 0.0, 0.25, 5.0);
            for (i, v) in e.values.iter().enumerate() {
                let u = ease(Easing::CubicOut, (k - 0.2 - 0.5 * i as f64 / n) / 0.3);
                if u <= 0.0 { continue; }
                let (slot, bh) = (w / n, h * 0.86 * v.abs() / max * u);
                p.shape(rect(x + slot * (i as f64 + 0.2), y + h - bh, slot * 0.6, bh.max(1.0)), Some(&e.color), D.w(3.0).shade());
                label(p, &num(v * u), x + slot * (i as f64 + 0.5), y + h - bh - size * 0.7);
                if let Some(l) = e.labels.get(i) { label(p, l, x + slot * (i as f64 + 0.5), y + h + size * 0.8); }
            }
            if k > 0.05 { label(p, &e.text, x + w / 2.0, y - size * 0.9); }
        }
        ExplainerKind::LineChart => {
            draw(p, axes, 0.0, 0.25, 5.0);
            let pts: Vec<V> = e.values.iter().enumerate().map(|(i, v)| [x + w * (i as f64 + 0.5) / n, y + h - h * 0.86 * v / max]).collect();
            draw(p, poly(&pts, false), 0.25, 1.0, 7.0);
            for (i, pt) in pts.iter().enumerate() { if k > 0.25 + 0.75 * i as f64 / n { p.shape(circle(pt[0], pt[1], 7.0), Some(&e.color), D.w(2.5)); if let Some(l) = e.labels.get(i) { label(p, l, pt[0], y + h + size * 0.8); } } }
            if k > 0.05 { label(p, &e.text, x + w / 2.0, y - size * 0.9); }
        }
        ExplainerKind::Counter => {
            let (from, to) = (if e.values.len() > 1 { e.values[0] } else { 0.0 }, e.values.last().copied().unwrap_or(0.0));
            let v = num(from + (to - from) * ease(Easing::CubicOut, k));
            let s = if e.text.contains("{}") { e.text.replace("{}", &v) } else { format!("{v}{}", e.text) };
            text(p.cv, &font("Patrick Hand", false, h * 0.8), &s, x + w / 2.0, y + h / 2.0, tc, None);
        }
        ExplainerKind::Arrow => {
            let (a, b) = ([x, y], [x + w, y + h]);
            let len = w.hypot(h).max(1.0);
            let c = [(a[0] + b[0]) / 2.0 + h / len * len * 0.15, (a[1] + b[1]) / 2.0 - w / len * len * 0.15];
            draw(p, Pb::new().m(a[0], a[1]).q(c[0], c[1], b[0], b[1]).end(), 0.0, 0.8, 8.0);
            let ang = (b[1] - c[1]).atan2(b[0] - c[0]);
            let tip = |d: f64| [b[0] - (ang + d).cos() * len.min(260.0) * 0.16, b[1] - (ang + d).sin() * len.min(260.0) * 0.16];
            draw(p, poly(&[tip(0.5), b, tip(-0.5)], false), 0.8, 1.0, 8.0);
        }
        ExplainerKind::Circle => {
            // Vòng khoanh tay: hơn một vòng, bán kính nới dần nên hai đầu nét vắt chéo nhau
            let pts: Vec<V> = (0..=44).map(|i| { let u = i as f64 / 44.0; let a = -2.0 + u * PI * 2.25; let g = 0.94 + 0.1 * u; [x + w / 2.0 + a.cos() * w / 2.0 * g, y + h / 2.0 + a.sin() * h / 2.0 * g] }).collect();
            draw(p, poly(&pts, false), 0.0, 1.0, 7.0);
        }
        ExplainerKind::Equation => {
            let f = font("Patrick Hand", false, h * 0.7);
            let shown: String = e.text.chars().take((e.text.chars().count() as f64 * k).ceil() as usize).collect();
            text(p.cv, &f, &shown, x + w / 2.0 - f.measure(&e.text) / 2.0 + f.measure(&shown) / 2.0, y + h / 2.0, tc, None);
        }
    }
    p.tint = None;
}

// ---------------- Đạo cụ (gốc tọa độ = điểm cầm/tâm, hướng lên = -y) ----------------
pub fn draw_prop(p: &mut Pen, id: &str, t: f64) {
    match id {
        "racket" => {
            p.limb(&[[0.0, 12.0], [0.0, -58.0]], 7.0, "#455a64");
            p.shape(ell(0.0, -98.0, 30.0, 40.0), Some("rgba(255,255,255,0.35)"), D.st("#d32f2f").w(5.0));
            for k in [-12.0f64, 0.0, 12.0] { p.shape(line([k, -134.0 + k.abs()], [k, -62.0 - k.abs()]), None, D.w(1.2)); p.shape(line([-27.0 + k.abs() * 0.5, -98.0 + k * 1.6], [27.0 - k.abs() * 0.5, -98.0 + k * 1.6]), None, D.w(1.2)); }
        }
        "shuttle" => { p.shape(poly(&[[-6.0, -4.0], [-17.0, -36.0], [17.0, -36.0], [6.0, -4.0]], true), Some("#ffffff"), D.w(2.5)); p.shape(ell(0.0, 0.0, 9.0, 8.0), Some("#e8c170"), D.w(2.5)); }
        "rope" => { p.limb(&[[-440.0, 0.0], [-220.0, 5.0], [0.0, 0.0], [220.0, 5.0], [440.0, 0.0]], 9.0, "#b58a4c"); p.shape(rect(-6.0, -2.0, 12.0, 30.0), Some("#d32f2f"), D.w(2.0)); }
        "firecracker" => { p.shape(rrect(-13.0, -40.0, 26.0, 62.0, 5.0), Some("#d32f2f"), D.shade()); p.shape(rect(-13.0, -30.0, 26.0, 6.0), Some("#ffca28"), D.w(2.0)); p.shape(rect(-13.0, 6.0, 26.0, 6.0), Some("#ffca28"), D.w(2.0)); p.shape(Pb::new().m(0.0, -40.0).q(9.0, -55.0, 2.0, -66.0).end(), None, D.w(3.0)); p.shape(star(2.0, -68.0, 9.0 + 4.0 * (t * 30.0).sin()), Some("#ffd54f"), D.ns()); }
        "phone" => { p.shape(rrect(-19.0, -36.0, 38.0, 72.0, 7.0), Some("#263238"), D); p.shape(rrect(-15.0, -30.0, 30.0, 56.0, 3.0), Some("#80d8ff"), D.ns()); }
        "wallet" => { p.shape(rect(-25.0, -36.0, 50.0, 20.0), Some("#81c784"), D.w(2.5)); p.shape(rrect(-36.0, -24.0, 72.0, 46.0, 8.0), Some("#8d5a3b"), D.shade()); p.shape(line([-36.0, -6.0], [36.0, -6.0]), None, D.w(2.5)); p.shape(circle(24.0, 2.0, 5.0), Some("#ffca28"), D.w(2.0)); }
        "money" => { p.shape(rect(-34.0, -18.0, 68.0, 36.0), Some("#81c784"), D); p.shape(circle(0.0, 0.0, 11.0), Some("#c8e6c9"), D.w(2.0)); }
        "coffee" => {
            p.shape(poly(&[[-20.0, -34.0], [20.0, -34.0], [15.0, 30.0], [-15.0, 30.0]], true), Some("#ffffff"), D); p.shape(poly(&[[-19.0, -14.0], [19.0, -14.0], [17.0, 10.0], [-17.0, 10.0]], true), Some("#a1887f"), D.w(2.0)); p.shape(rrect(-23.0, -42.0, 46.0, 10.0, 4.0), Some("#6d4c41"), D);
            for k in [-8.0f64, 8.0] { let w = 5.0 * (t * 3.0 + k).sin(); p.shape(Pb::new().m(k, -50.0).q(k + w, -62.0, k, -72.0).q(k - w, -82.0, k, -92.0).end(), None, D.w(2.0).st("rgba(120,120,120,0.7)")); }
        }
        "ball" => { p.shape(circle(0.0, 0.0, 28.0), Some("#ffffff"), D.shade()); p.shape(star(0.0, 0.0, 13.0), Some("#333333"), D.ns()); }
        "sword" => { p.shape(poly(&[[-7.0, -22.0], [-7.0, -150.0], [0.0, -172.0], [7.0, -150.0], [7.0, -22.0]], true), Some("#cfd8dc"), D.shade()); p.limb(&[[-22.0, -20.0], [22.0, -20.0]], 7.0, "#ffca28"); p.limb(&[[0.0, -14.0], [0.0, 14.0]], 8.0, "#5d4037"); }
        "flag" => {
            let wv = |x: f64| 6.0 * (t * 5.0 + x / 24.0).sin() * (x / 130.0);
            p.limb(&[[0.0, 24.0], [0.0, -160.0]], 6.0, "#8d6e63");
            let xs = [4.0, 30.0, 56.0, 82.0, 108.0, 134.0];
            let pts: Vec<V> = xs.iter().map(|&x| [x, -156.0 + wv(x)]).chain(xs.iter().rev().map(|&x| [x, -76.0 + wv(x)])).collect();
            p.shape(poly(&pts, true), Some("#da251d"), D); p.shape(star(68.0, -116.0 + wv(68.0), 22.0), Some("#ffeb3b"), D.ns());
        }
        "stake" => { p.shape(poly(&[[-15.0, 0.0], [-15.0, -150.0], [0.0, -195.0], [15.0, -150.0], [15.0, 0.0]], true), Some("#8d6e63"), D.shade()); p.shape(line([-5.0, -20.0], [-5.0, -120.0]), None, D.w(2.0)); }
        "boat" => { p.cv.rotate(0.03 * (t * 2.0).sin()); p.limb(&[[0.0, -30.0], [0.0, -210.0]], 8.0, "#5d4037"); p.shape(poly(&[[8.0, -205.0], [118.0, -75.0], [8.0, -62.0]], true), Some("#f5e6c8"), D.shade()); p.shape(Pb::new().m(-155.0, -42.0).q(-125.0, 12.0, -80.0, 12.0).l(80.0, 12.0).q(135.0, 12.0, 165.0, -52.0).l(112.0, -30.0).l(-112.0, -30.0).z().end(), Some("#795548"), D.shade()); }
        "heart" => { let k = 1.0 + 0.08 * (t * 8.0).sin(); p.cv.scale(k, k); p.shape(Pb::new().m(0.0, 22.0).c(-40.0, -6.0, -30.0, -40.0, 0.0, -18.0).c(30.0, -40.0, 40.0, -6.0, 0.0, 22.0).z().end(), Some("#ff6b81"), D); }
        // Mũi tên tiến quân trên bản đồ: thân cong, đầu nhọn, hướng lên (-y)
        "arrow" => p.shape(Pb::new().m(-14.0, 60.0).q(-34.0, -10.0, -12.0, -70.0).l(-34.0, -70.0).l(6.0, -128.0).l(34.0, -62.0).l(14.0, -68.0).q(-4.0, -10.0, 16.0, 60.0).z().end(), Some("#c62828"), D.shade()),
        "banner" => {
            let wv = |x: f64| 5.0 * (t * 5.0 + x / 20.0).sin() * (x / 110.0);
            p.limb(&[[0.0, 24.0], [0.0, -170.0]], 6.0, "#6d4c41");
            p.shape(poly(&[[4.0, -166.0], [60.0, -158.0 + wv(60.0)], [118.0, -126.0 + wv(118.0)], [60.0, -98.0 + wv(60.0)], [4.0, -92.0]], true), Some("#c62828"), D.shade());
            p.shape(poly(&[[12.0, -156.0], [92.0, -127.0 + wv(92.0)], [12.0, -102.0]], false), None, D.st("#ffca28").w(4.0));
        }
        // Gốc ở chân bàn; mặt bàn ngang hông nhân vật ngồi
        // Nét tay: bàn là khung chữ nhật nét đơn, hai chân thẳng
        "desk" if p.look.hand => { p.shape(rect(-120.0, -92.0, 240.0, 70.0), Some("#ffffff"), D); p.shape(line([-120.0, -78.0], [120.0, -78.0]), None, D.w(2.6)); for x in [-108.0, 108.0] { p.shape(Pb::new().m(x - 6.0, -22.0).l(x - 6.0, 0.0).l(x + 6.0, 0.0).l(x + 6.0, -22.0).end(), None, D.w(3.4)); } }
        "desk" => { for x in [-58.0, 58.0] { p.limb(&[[x, -66.0], [x, 0.0]], 7.0, "#8d6e63"); } p.shape(rect(-58.0, -36.0, 116.0, 5.0), Some("#c9a27e"), D.w(2.0)); p.shape(rect(-72.0, -80.0, 144.0, 13.0), Some("#c9a27e"), D); }
        // Micro-loop: ngọn lửa nến rung rinh độc lập với nhịp nhân vật
        "cake" => {
            p.shape(ell(0.0, 4.0, 60.0, 10.0), Some("#ffffff"), D);
            p.shape(rrect(-44.0, -42.0, 88.0, 46.0, 8.0), Some("#ffe0b2"), D.shade());
            p.shape(Pb::new().m(-44.0, -34.0).q(-33.0, -14.0, -22.0, -30.0).q(-11.0, -12.0, 0.0, -30.0).q(11.0, -12.0, 22.0, -30.0).q(33.0, -14.0, 44.0, -34.0).end(), None, D.w(2.5));
            for (i, x) in [-24.0f64, 0.0, 24.0].into_iter().enumerate() {
                p.shape(rect(x - 3.0, -64.0, 6.0, 22.0), Some("#ff8fab"), D.w(2.0));
                let k = 1.0 + 0.22 * (t * 19.0 + i as f64 * 2.1).sin(); let sw = 2.5 * (t * 13.0 + i as f64).sin();
                p.shape(Pb::new().m(x, -64.0).q(x - 7.0, -72.0, x + sw, -68.0 - 14.0 * k).q(x + 7.0, -72.0, x, -64.0).z().end(), Some("#ffb300"), D.w(2.0));
            }
        }
        // Nhìn ngang, đầu xe về +x; bánh chạm đất tại y = 0
        "motorbike" => {
            for x in [-78.0, 82.0] { p.shape(circle(x, -34.0, 34.0), Some("#262626"), D); p.shape(circle(x, -34.0, 15.0), Some("#ffffff"), D.w(2.5)); }
            p.limb(&[[82.0, -34.0], [58.0, -112.0]], 8.0, "#607d8b"); // phuộc trước
            p.shape(Pb::new().m(-100.0, -70.0).q(-60.0, -96.0, -8.0, -84.0).l(34.0, -92.0).q(60.0, -78.0, 46.0, -46.0).l(-40.0, -40.0).q(-86.0, -44.0, -100.0, -70.0).z().end(), Some("#e53935"), D.shade());
            p.shape(rrect(-78.0, -102.0, 78.0, 18.0, 9.0), Some("#263238"), D); // yên
            p.limb(&[[58.0, -112.0], [40.0, -126.0]], 6.0, "#263238"); // tay lái
            p.shape(circle(72.0, -104.0, 12.0), Some("#fff3c4"), D.w(3.0)); // đèn pha
        }
        "flower" if p.look.hand => { // bông hoa năm cánh chỉ nét
            let mut pb = Pb::new();
            for i in 0..=40 { let a = i as f64 / 40.0 * PI * 2.0; let q = 30.0 * (1.0 + 0.3 * (a * 5.0).cos()); pb = if i == 0 { pb.m(a.cos() * q, -70.0 + a.sin() * q) } else { pb.l(a.cos() * q, -70.0 + a.sin() * q) }; }
            p.shape(pb.z().end(), Some("#ffffff"), D); p.shape(ell(0.0, -70.0, 9.0, 7.0), None, D.w(3.4));
        }
        "flower" => {
            let sx = 6.0 * (t * 2.2).sin();
            p.shape(Pb::new().m(0.0, 0.0).q(-6.0, -40.0, sx, -78.0).end(), None, D.st("#4f9d5a").w(5.0));
            p.shape(Pb::new().m(-2.0, -30.0).q(-26.0, -44.0, -30.0, -26.0).q(-14.0, -22.0, -2.0, -30.0).z().end(), Some("#7fcf88"), D.w(2.5));
            for i in 0..5 { let a = i as f64 / 5.0 * PI * 2.0 - PI / 2.0; p.shape(circle(sx + a.cos() * 15.0, -86.0 + a.sin() * 15.0, 11.0), Some("#ff8fab"), D.w(2.5)); }
            p.shape(circle(sx, -86.0, 8.0), Some("#ffd54f"), D.w(2.5));
        }
        "broom" => { p.limb(&[[0.0, 10.0], [0.0, -150.0]], 6.0, "#8d6e63"); p.shape(poly(&[[-20.0, 8.0], [20.0, 8.0], [32.0, 66.0], [-32.0, 66.0]], true), Some("#e8c170"), D); for x in [-12.0, 0.0, 12.0] { p.shape(line([x, 20.0], [x * 1.5, 62.0]), None, D.w(2.0)); } }
        "balloon" => { let sx = 8.0 * (t * 1.7).sin(); p.shape(Pb::new().m(0.0, 0.0).q(-10.0, -40.0, sx, -80.0).end(), None, D.w(2.0)); p.shape(ell(sx, -122.0, 34.0, 42.0), Some("#ff6b81"), D.shade()); p.shape(poly(&[[sx - 6.0, -76.0], [sx, -84.0], [sx + 6.0, -76.0]], true), Some("#ff6b81"), D.w(2.0)); }
        _ => p.shape(star(0.0, 0.0, 34.0), Some("#ffd54f"), D),
    }
}

// ---------------- Bối cảnh (mặt đất ở ~80% chiều cao) ----------------
fn clouds(p: &mut Pen, w: f64, h: f64, t: f64) {
    for i in 0..3 {
        let i = i as f64;
        let (x, y, s) = (((i * 0.41 * w + t * 10.0 * (i + 1.0)) % (w * 1.3)) - w * 0.15, h * (0.1 + i * 0.07), h * 0.035);
        p.shape(Pb::new().ell(x, y, s * 2.2, s).ell(x + s * 1.5, y - s * 0.5, s * 1.4, s).ell(x - s * 1.4, y + s * 0.2, s * 1.3, s * 0.8).end(), Some("#ffffff"), F);
    }
}
pub fn draw_bg(p: &mut Pen, id: &str, w: f64, h: f64, t: f64) {
    let gy = h * 0.8;
    let sky = |p: &mut Pen, c: &str| p.shape(rect(0.0, 0.0, w, h), Some(c), F);
    match id {
        "split" => { sky(p, "#fffdf7"); p.shape(rrect(w * 0.05, h * 0.05, w * 0.4, h * 0.09, 24.0), Some("#ffd6e0"), D.flat()); p.shape(rrect(w * 0.55, h * 0.05, w * 0.4, h * 0.09, 24.0), Some("#cfe8ff"), D.flat()); p.limb(&[[w / 2.0, h * 0.04], [w / 2.0 + 4.0, h * 0.5], [w / 2.0, h * 0.96]], 5.0, "#777777"); }
        "field" => {
            sky(p, "#aee3ff"); p.shape(circle(w * 0.85, h * 0.17, h * 0.07), Some("#ffe066"), D.flat().st("#f4b400").w(3.0)); clouds(p, w, h, t);
            p.shape(Pb::new().m(0.0, gy).q(w * 0.25, gy - h * 0.3, w * 0.55, gy).z().end(), Some("#8fd694"), F);
            p.shape(Pb::new().m(w * 0.4, gy).q(w * 0.75, gy - h * 0.22, w, gy - h * 0.05).l(w, gy).z().end(), Some("#7fcf88"), F);
            p.shape(rect(0.0, gy - h * 0.03, w, h), Some("#6cc070"), F);
        }
        "village" => {
            sky(p, "#cdeeff"); clouds(p, w, h, t);
            p.shape(Pb::new().m(0.0, gy).q(w * 0.5, gy - h * 0.2, w, gy).z().end(), Some("#9ccc9c"), F);
            for (x, s) in [(w * 0.16, 1.0), (w * 0.78, 0.8)] {
                let (hw, hh, y) = (h * 0.26 * s, h * 0.17 * s, gy - h * 0.04);
                p.shape(rect(x - hw / 2.0, y - hh, hw, hh), Some("#e9d8a6"), D.flat()); p.shape(poly(&[[x - hw * 0.65, y - hh], [x, y - hh * 1.75], [x + hw * 0.65, y - hh]], true), Some("#b08968"), D.flat()); p.shape(rect(x - hw * 0.1, y - hh * 0.6, hw * 0.2, hh * 0.6), Some("#7f5539"), D.flat());
            }
            for x in [0.36, 0.4, 0.93] { p.limb(&[[w * x, gy - h * 0.03], [w * x + 10.0, gy - h * 0.4]], 8.0, "#6a994e"); p.shape(ell(w * x + 12.0, gy - h * 0.42, h * 0.05, h * 0.03), Some("#6a994e"), D.flat()); }
            p.shape(rect(0.0, gy - h * 0.04, w, h), Some("#d9b382"), F);
        }
        "river" => {
            sky(p, "#bfe9ff"); clouds(p, w, h, t);
            p.shape(poly(&[[0.0, h * 0.55], [w * 0.18, h * 0.3], [w * 0.36, h * 0.5], [w * 0.55, h * 0.26], [w * 0.8, h * 0.5], [w, h * 0.36], [w, h * 0.56], [0.0, h * 0.56]], true), Some("#7fa99b"), F);
            p.shape(rect(0.0, h * 0.55, w, h), Some("#4fa3d1"), F);
            for i in 0..7 { let (y, x) = (h * (0.6 + i as f64 * 0.055), ((i as f64 * 137.0 + t * 40.0 * (1 + i % 3) as f64) % (w + 200.0)) - 100.0); p.shape(Pb::new().m(x, y).q(x + 18.0, y - 10.0, x + 36.0, y).q(x + 54.0, y + 10.0, x + 72.0, y).q(x + 90.0, y - 10.0, x + 108.0, y).end(), None, D.st("#d6f1ff").w(4.0)); }
        }
        "room" => { sky(p, "#f3e9dc"); p.shape(rrect(w * 0.6, h * 0.16, w * 0.24, h * 0.3, 8.0), Some("#bfe9ff"), D.flat().w(5.0)); p.shape(line([w * 0.72, h * 0.16], [w * 0.72, h * 0.46]), None, D.w(5.0)); p.shape(rect(w * 0.14, h * 0.2, w * 0.16, h * 0.18), Some("#ffe0b2"), D.flat().w(5.0)); p.shape(rect(0.0, gy - h * 0.06, w, h), Some("#c9a27e"), F); p.shape(line([0.0, gy - h * 0.06], [w, gy - h * 0.06]), None, D.w(4.0)); }
        "court" => { sky(p, "#dfe7ee"); p.shape(rect(0.0, h * 0.62, w, h), Some("#3f9b6b"), F); p.shape(poly(&[[w * 0.12, h * 0.68], [w * 0.88, h * 0.68], [w * 0.98, h * 0.95], [w * 0.02, h * 0.95]], true), None, D.st("#ffffff").w(6.0)); p.limb(&[[w / 2.0, gy + h * 0.02], [w / 2.0, gy - h * 0.3]], 8.0, "#eeeeee"); p.shape(rect(w / 2.0 - 14.0, gy - h * 0.3, 28.0, h * 0.14), Some("rgba(255,255,255,0.55)"), D.w(2.0)); }
        "street" => {
            let mut r = Rng::new(11);
            sky(p, "#cfe8ff"); clouds(p, w, h, t);
            let mut x = 0.0;
            while x < w {
                let (bw, bh, c) = (w * (0.12 + r.next() * 0.1), h * (0.25 + r.next() * 0.3), ["#ffcdb2", "#b5e2fa", "#e2ece9", "#fde2a7", "#d7c0ff"][(r.next() * 5.0) as usize % 5]);
                p.shape(rect(x, gy - bh, bw, bh), Some(c), D.flat());
                let mut wy = gy - bh + 30.0;
                while wy < gy - 70.0 { let mut wx = x + 22.0; while wx < x + bw - 40.0 { p.shape(rect(wx, wy, 30.0, 36.0), Some("#ffffff"), D.flat().w(2.0)); wx += 60.0; } wy += 70.0; }
                x += bw;
            }
            p.shape(rect(0.0, gy - h * 0.03, w, h), Some("#6b6b6b"), F);
            let mut x = 30.0;
            while x < w { p.shape(rect(x, gy + h * 0.08, 90.0, 10.0), Some("#ffffff"), F); x += 180.0; }
        }
        "night" => {
            let mut r = Rng::new(7);
            sky(p, "#1b2440");
            for i in 0..45 { let (x, y) = (r.next() * w, r.next() * h * 0.7); let a = p.cv.alpha; p.cv.alpha = a * (0.5 + 0.5 * (t * 2.0 + i as f64).sin()) as f32; p.shape(circle(x, y, 2.0 + r.next() * 2.5), Some("#fff8d6"), F); p.cv.alpha = a; }
            p.shape(circle(w * 0.8, h * 0.2, h * 0.075), Some("#fff3b0"), F); p.shape(rect(0.0, h * 0.77, w, h), Some("#2d3b2d"), F);
        }
        // Bản đồ giấy da: mảng đất, sông, đường biên đứt nét, la bàn — nền cho mũi tên tiến quân & cờ hiệu
        "map" => {
            let mut r = Rng::new(23);
            sky(p, "#e8d5a8");
            for (cx, cy, s) in [(0.3, 0.42, 0.34), (0.72, 0.6, 0.3), (0.62, 0.22, 0.16)] {
                let pts: Vec<V> = (0..11).map(|i| { let a = i as f64 / 11.0 * PI * 2.0; let q = h * s * (0.75 + r.next() * 0.5); [w * cx + a.cos() * q * 1.5, h * cy + a.sin() * q] }).collect();
                p.shape(smooth(&pts), Some("#d6bd84"), D.flat().w(3.0));
            }
            p.shape(Pb::new().m(w * 0.08, h * 0.12).c(w * 0.3, h * 0.3, w * 0.36, h * 0.6, w * 0.55, h * 0.66).c(w * 0.7, h * 0.72, w * 0.8, h * 0.86, w * 0.95, h * 0.9).end(), None, D.st("#6fa8c7").w(9.0));
            for i in 0..14 { let u = i as f64 / 14.0; p.shape(line([w * (0.12 + u * 0.8), h * (0.78 - 0.5 * u + 0.05 * (u * 9.0).sin())], [w * (0.12 + (u + 0.035) * 0.8), h * (0.78 - 0.5 * (u + 0.035) + 0.05 * ((u + 0.035) * 9.0).sin())]), None, D.st("#8a6f47").w(3.0)); }
            let (cx, cy, q) = (w * 0.9, h * 0.16, h * 0.07);
            p.shape(circle(cx, cy, q), None, D.st("#8a6f47").w(3.0));
            p.shape(poly(&star_pts(cx, cy, q * 1.25, 4, 0.25, 0.0), true), Some("#b23a48"), D.w(2.0));
            p.shape(rect(w * 0.02, h * 0.03, w * 0.96, h * 0.94), None, D.st("#8a6f47").w(6.0));
        }
        // Lớp học: tường sau + sàn phối cảnh 1 điểm tụ, bảng đen, cửa sổ, đồng hồ (bàn ghế là đạo cụ "desk")
        "classroom" => {
            let fy = gy - h * 0.1;
            sky(p, "#f6f1e6"); p.shape(rect(0.0, fy, w, h - fy), Some("#e3d3b8"), F); p.shape(line([0.0, fy], [w, fy]), None, D.w(4.0));
            for k in [-1.5, -0.9, -0.4, 0.0, 0.4, 0.9, 1.5] { p.shape(line([w * (0.5 + k * 0.24), fy], [w * (0.5 + k * 0.62), h]), None, D.w(1.5)); }
            p.shape(rect(w * 0.1, h * 0.15, w * 0.44, h * 0.3), Some("#2f4f3f"), D.w(6.0)); p.shape(rect(w * 0.1, h * 0.45, w * 0.44, h * 0.018), Some("#c9a27e"), D.w(2.5));
            for (i, y) in [0.24, 0.31, 0.37].into_iter().enumerate() { p.shape(Pb::new().m(w * 0.14, h * y).q(w * 0.2, h * (y - 0.015), w * (0.3 + 0.05 * i as f64), h * y).end(), None, D.st("#e8e8e0").w(3.0)); }
            p.lit(rect(w * 0.68, h * 0.13, w * 0.22, h * 0.34), "#d6efff"); p.shape(line([w * 0.79, h * 0.13], [w * 0.79, h * 0.47]), None, D.w(4.0)); p.shape(line([w * 0.68, h * 0.3], [w * 0.9, h * 0.3]), None, D.w(4.0));
            p.shape(circle(w * 0.61, h * 0.12, h * 0.035), Some("#ffffff"), D.w(3.0)); p.shape(poly(&[[w * 0.61, h * 0.1], [w * 0.61, h * 0.12], [w * 0.622, h * 0.128]], false), None, D.w(2.5));
        }
        // Con ngõ phối cảnh 1 điểm tụ: hai dãy tường khép về cuối ngõ, cửa + ô sáng, dây điện, đèn đường
        "alley" => {
            sky(p, "#dfe6ee");
            let wall = |u: f64, v: f64, right: bool| { let x = w * 0.38 * u; let (top, bot) = (h * 0.22 * u, h * (0.95 - 0.33 * u)); [if right { w - x } else { x }, top + (bot - top) * v] };
            for right in [false, true] {
                let q = |u0: f64, u1: f64, v0: f64, v1: f64| poly(&[wall(u0, v0, right), wall(u1, v0, right), wall(u1, v1, right), wall(u0, v1, right)], true);
                p.shape(q(0.0, 1.0, 0.0, 1.0), Some(if right { "#c4b8a2" } else { "#cfc4b0" }), D.flat());
                p.shape(q(0.3, 0.52, 0.52, 1.0), Some("#8d6e63"), D.flat().w(3.0)); // cửa
                p.lit(q(0.08, 0.22, 0.3, 0.52), if right { "#fff3c4" } else { "#d6efff" }); p.lit(q(0.62, 0.76, 0.3, 0.5), if right { "#d6efff" } else { "#fff3c4" });
                for v in [0.14, 0.86] { p.shape(line(wall(0.0, v, right), wall(1.0, v, right)), None, D.w(1.5)); }
            }
            p.shape(poly(&[[0.0, h * 0.95], [w * 0.38, h * 0.62], [w * 0.62, h * 0.62], [w, h * 0.95], [w, h], [0.0, h]], true), Some("#9a958c"), F);
            p.shape(line([w * 0.38, h * 0.62], [w * 0.62, h * 0.62]), None, D.w(2.5));
            p.shape(Pb::new().m(0.0, h * 0.1).q(w * 0.5, h * 0.3, w, h * 0.06).end(), None, D.w(1.5)); // dây điện
            p.limb(&[[w * 0.3, h * 0.69], [w * 0.3, h * 0.3], [w * 0.335, h * 0.28]], 6.0, "#607d8b"); p.lit(circle(w * 0.34, h * 0.295, h * 0.016), "#fff3c4");
        }
        // Mặt tiền nhà: ban công tầng 2 (đặt nhân vật ở y ≈ 0.47h để đứng trên ban công), ô cửa sáng, cổng tầng trệt
        "balcony" => {
            sky(p, "#dfe6ee");
            p.shape(rect(w * 0.16, h * 0.04, w * 0.68, gy - h * 0.04), Some("#e9e0cf"), D.flat());
            p.lit(rect(w * 0.41, h * 0.13, w * 0.18, h * 0.34), "#fff3c4"); p.shape(line([w * 0.5, h * 0.13], [w * 0.5, h * 0.47]), None, D.w(3.0));
            p.shape(rect(w * 0.22, h * 0.47, w * 0.56, h * 0.03), Some("#bdb3a0"), D);
            p.shape(line([w * 0.22, h * 0.36], [w * 0.78, h * 0.36]), None, D.w(4.0));
            for i in 0..=14 { let x = w * (0.22 + 0.04 * i as f64); p.shape(line([x, h * 0.36], [x, h * 0.47]), None, D.w(2.0)); }
            p.shape(rect(w * 0.4, h * 0.56, w * 0.2, gy - h * 0.56), Some("#8d6e63"), D.flat()); p.shape(line([w * 0.5, h * 0.56], [w * 0.5, gy]), None, D.w(2.5));
            p.shape(rect(0.0, gy - h * 0.02, w, h), Some("#9a958c"), F);
        }
        _ => sky(p, "#fffdf7"), // paper, blank
    }
}

// ---------------- Procedural Comic VFX ----------------
/// pos: tâm hiệu ứng (sân khấu). dir: hướng bay của vật thể (speed lines bám theo). unit: cỡ tham chiếu (px). size: khung hình.
pub fn draw_vfx(p: &mut Pen, v: &Vfx, t: f64, fps: u32, pos: V, dir: Option<V>, unit: f64, size: V) {
    let lt = t - v.start_time;
    let frame = (t * fps as f64).floor() as u32;
    let mut r = Rng::new(studio_core::math::hash(&v.id) ^ (frame / 2).wrapping_mul(2654435761)); // đổi nét 2 frame/lần
    let ink = p.ink;
    let u = unit * v.scale;
    // Vệt nhọn: đa giác tam giác từ gốc rộng `w` tới ngọn
    let streak = |a: V, b: V, w: f64| { let (dx, dy) = (b[0] - a[0], b[1] - a[1]); let l = dx.hypot(dy).max(1e-6); poly(&[[a[0] - dy / l * w, a[1] + dx / l * w], [a[0] + dy / l * w, a[1] - dx / l * w], b], true) };
    match v.kind {
        VfxKind::SpeedLines => match dir {
            Some(d) => for i in 0..7 { // vệt kéo đuôi phía sau vật thể đang bay
                let off = (i as f64 - 3.0) * u * 0.22 + r.sym() * u * 0.08;
                let a = [pos[0] - d[0] * u * (0.5 + r.next() * 0.4) - d[1] * off, pos[1] - d[1] * u * (0.5 + r.next() * 0.4) + d[0] * off];
                let len = u * (1.6 + r.next() * 2.2);
                p.shape(streak(a, [a[0] - d[0] * len, a[1] - d[1] * len], u * 0.045), Some(ink), D.ns());
            },
            None => { // tia tập trung kiểu manga quanh tâm
                let far = size[0].hypot(size[1]);
                for i in 0..36 { let ang = i as f64 / 36.0 * PI * 2.0 + r.sym() * 0.06; let inner = u * (3.2 + r.next() * 1.6); p.shape(streak([pos[0] + ang.cos() * far, pos[1] + ang.sin() * far], [pos[0] + ang.cos() * inner, pos[1] + ang.sin() * inner], far * 0.012 * (0.5 + r.next())), Some(ink), D.ns()); }
            }
        },
        VfxKind::Impact => {
            let k = ease(Easing::ElasticOut, lt / 0.3);
            let a = p.cv.alpha; p.cv.alpha = a * ((v.end_time - t) / 0.15).clamp(0.0, 1.0) as f32;
            let rot = r.sym() * 0.08;
            p.shape(poly(&star_pts(pos[0], pos[1], u * 1.5 * k, 11, 0.55, rot), true), Some("#fff176"), D);
            p.shape(poly(&star_pts(pos[0], pos[1], u * 0.8 * k, 9, 0.5, -rot), true), Some("#ffffff"), D.ns());
            for i in 0..8 { let ang = i as f64 / 8.0 * PI * 2.0 + 0.2; p.shape(line([pos[0] + ang.cos() * u * 1.8 * k, pos[1] + ang.sin() * u * 1.8 * k], [pos[0] + ang.cos() * u * (2.3 + r.next() * 0.4) * k, pos[1] + ang.sin() * u * (2.3 + r.next() * 0.4) * k]), None, D.w(5.0)); }
            p.cv.alpha = a;
        }
        VfxKind::Sweat => for i in 0..3 {
            let s = (lt * 1.6 + i as f64 / 3.0) % 1.0;
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            p.shape(Pb::new().m(0.0, -u * 0.22).q(u * 0.14, u * 0.02, 0.0, u * 0.12).q(-u * 0.14, u * 0.02, 0.0, -u * 0.22).z().end().and_then(|d| d.transform(tiny_skia::Transform::from_translate((pos[0] + side * u * (0.9 + 0.7 * s)) as f32, (pos[1] - u * (0.3 + 0.9 * s) + u * 1.5 * s * s) as f32))), Some("#6ec6ff"), D.w(2.0));
        },
        VfxKind::AngerVein => { // dấu 井 tức giận phập phồng cạnh thái dương
            let (cx, cy, q) = (pos[0] + u * 0.78, pos[1] - u * 0.82, u * 0.3 * (1.0 + 0.14 * (frame / 3 % 2) as f64));
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] { p.shape(Pb::new().m(cx + sx * q * 0.28, cy + sy * q).q(cx + sx * q * 0.28, cy + sy * q * 0.28, cx + sx * q, cy + sy * q * 0.28).end(), None, D.st("#e53935").w(5.0)); }
        }
        VfxKind::Bump => {
            let (cx, cy, k) = (pos[0], pos[1] - u * 1.02, ease(Easing::ElasticOut, lt / 0.4));
            p.shape(ell(cx, cy, u * 0.36, u * 0.34 * k), Some("#ffb3a7"), D.w(3.0));
            p.shape(Pb::new().m(cx - u * 0.16, cy - u * 0.12 * k).q(cx - u * 0.04, cy - u * 0.24 * k, cx + u * 0.1, cy - u * 0.16 * k).end(), None, D.w(2.0));
            for sd in [-1.0, 1.0] { p.shape(line([cx + sd * u * 0.5, cy - u * 0.2], [cx + sd * u * 0.72, cy - u * 0.38]), None, D.w(3.0)); }
        }
        // Trái tim nổi lên cạnh đầu, hai nhịp so le
        VfxKind::Heart => for i in 0..2 {
            let k = (lt * 0.7 + i as f64 * 0.5) % 1.0;
            let (cx, cy, s) = (pos[0] + u * (1.0 + 0.45 * i as f64), pos[1] - u * (1.0 + 0.9 * k), u * 0.3 * (0.4 + 0.6 * ease(Easing::ElasticOut, (k / 0.3).min(1.0))) * (1.0 - 0.6 * ((k - 0.7) / 0.3).max(0.0)));
            p.shape(Pb::new().m(cx, cy + s).c(cx - s * 1.6, cy - s * 0.2, cx - s * 0.7, cy - s * 1.3, cx, cy - s * 0.45).c(cx + s * 0.7, cy - s * 1.3, cx + s * 1.6, cy - s * 0.2, cx, cy + s).z().end(), Some("#ffffff"), D.w(3.2));
        },
        VfxKind::Question => {
            let (k, cx, cy) = (ease(Easing::ElasticOut, lt / 0.4), pos[0] + u * 1.15, pos[1] - u * 1.5);
            p.shape(circle(cx - u * 0.62, cy + u * 0.72, u * 0.09), Some("#ffffff"), D.w(2.5)); p.shape(circle(cx - u * 0.42, cy + u * 0.5, u * 0.14), Some("#ffffff"), D.w(2.5));
            p.shape(ell(cx, cy, u * 0.62 * k, u * 0.55 * k), Some("#ffffff"), D);
            text(p.cv, &font("Patrick Hand", true, u * 0.85 * k.max(0.05)), "?", cx, cy, color("#181818"), None);
        }
        // Vết nứt tỏa nhánh, seed theo id (không đổi theo frame) nên đứng yên trên tường; lan ra trong 0.15s
        VfxKind::WallCrack => {
            let (mut cr, g) = (Rng::new(studio_core::math::hash(&v.id)), (lt / 0.15).clamp(0.05, 1.0));
            for i in 0..7 {
                let (mut a, mut pt) = (i as f64 / 7.0 * PI * 2.0 + cr.sym() * 0.3, pos);
                let mut pts = vec![pt];
                for _ in 0..4 {
                    a += cr.sym() * 0.7;
                    let len = u * (0.8 + cr.next() * 0.9) * g;
                    pt = [pt[0] + a.cos() * len, pt[1] + a.sin() * len]; pts.push(pt);
                    let (b, bl) = (a + cr.sym() * 1.3, u * (0.4 + cr.next() * 0.6) * g);
                    if cr.next() < 0.55 { p.shape(line(pt, [pt[0] + b.cos() * bl, pt[1] + b.sin() * bl]), None, D.w(2.5)); }
                }
                p.shape(poly(&pts, false), None, D.w(5.0));
            }
        }
        VfxKind::ImpactStar => {
            let k = ease(Easing::ElasticOut, lt / 0.25);
            p.shape(poly(&star_pts(pos[0], pos[1], u * 1.7 * k, 8, 0.42, 0.2 + r.sym() * 0.06), true), Some("#ffffff"), D);
            for (dx, dy, q) in [(1.9, -1.2, 0.4), (-1.7, -1.5, 0.3), (1.5, 1.4, 0.26)] { p.shape(star(pos[0] + dx * u * k, pos[1] + dy * u * k, u * q), Some("#fff176"), D.w(2.5)); }
        }
        VfxKind::Shock => if frame / 3 % 2 == 0 || lt < 0.2 { for i in 0..5 {
            let ang = -PI * (0.18 + 0.16 * i as f64);
            let (c, s) = (ang.cos(), ang.sin());
            let pt = |d: f64, off: f64| [pos[0] + c * u * d - s * u * off, pos[1] + s * u * d + c * u * off];
            p.shape(poly(&[pt(1.35, 0.0), pt(1.6, 0.1), pt(1.8, -0.1), pt(2.15, 0.0)], false), None, D.w(5.0));
        } },
    }
}
