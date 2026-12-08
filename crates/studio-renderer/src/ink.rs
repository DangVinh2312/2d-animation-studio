//! Nhân vật vẽ tay kiểu Animatic Storytime (FlipaClip): đầu tròn to, tóc mảng mực lởm chởm hoặc tóc sáng chỉ nét,
//! mắt ô-van đặc, áo phông liền nét, tay chân ống mảnh. Dùng chung khung xương (Joints) với rig thường — chỉ khác lớp vẽ.
use crate::canvas::*;
use crate::draw::{Body, Face, Held};
use crate::pen::*;
use crate::solid::{prim, Group, Prim};
use studio_core::actions::{Joints, Rig};
use studio_core::math::{hash, Rng};
use studio_core::*;
use std::f64::consts::PI;

macro_rules! frame { ($p:expr, $o:expr, $ang:expr, $body:block) => {{ $p.cv.save(); $p.cv.translate($o[0], $o[1]); $p.cv.rotate($ang); $body; $p.cv.restore(); }}; }
fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
fn lerp_v(a: V, b: V, t: f64) -> V { [lerp(a[0], b[0], t), lerp(a[1], b[1], t)] }
const SKIN: &str = "#ffffff";

/// Mảng tóc ngắn lởm chởm: các chỏm răng cưa nghiêng về một phía chạy qua đỉnh đầu + mái zíc-zắc ngang trán.
/// `y` = độ xoay đầu (mặt về +x), `spike` = độ nhô của chỏm.
const HAIR_N: usize = 10;
/// Bo mềm góc nhọn (Chaikin một lượt): mảng tóc trông như tô bằng đầu bút tròn chứ không phải cắt giấy.
fn soft(pts: &[V]) -> Vec<V> { let cut = |pts: &[V], k: f64| -> Vec<V> { let n = pts.len(); (0..n).flat_map(|i| { let (a, b) = (pts[i], pts[(i + 1) % n]); [lerp_v(a, b, k), lerp_v(a, b, 1.0 - k)] }).collect() }; cut(&cut(pts, 0.22), 0.25) } // hai lượt cắt góc: mép tóc mềm cả khi cận cảnh
fn messy_hair(rr: f64, y: f64, spike: f64, seed: u32) -> Vec<V> {
    let mut r = Rng::new(seed);
    let (back, front) = (lerp(-0.02, 0.5, y), lerp(-0.02, -0.3, y)); // nghiêng: gáy phủ thấp, phía mặt hở trán
    let mut pts: Vec<V> = vec![[-rr * 1.03, rr * back]];
    let n = HAIR_N;
    for i in 0..n {
        let (u0, u1) = (i as f64 / n as f64, (i as f64 + 1.0) / n as f64);
        let top = (PI * (u0 + u1) / 2.0).sin(); // chỏm cao ở đỉnh, thấp dần về hai thái dương
        let h = 1.08 + top * (0.06 + spike * (0.2 + 1.3 * r.next()));
        let (a0, a1) = (PI * (1.02 + 0.96 * u0), PI * (1.02 + 0.96 * (u0 + (u1 - u0) * (0.75 + 0.5 * r.next()))));
        let base = rr * (1.05 + 0.07 * top);
        pts.push([a0.cos() * base - rr * 0.1 * y, a0.sin() * base]);
        pts.push([a1.cos() * rr * h - rr * 0.1 * y, a1.sin() * rr * h]); // đỉnh chỏm lệch về phía trước
    }
    pts.push([rr * 1.03, rr * front]);
    let teeth = 5;
    for i in 0..=teeth { // mái: răng cưa từ thái dương phải về trái, giữa trán cao hơn hai bên
        let u = i as f64 / teeth as f64;
        let x = lerp(rr * 0.9, -rr * 0.93, u);
        let arch = -0.5 + 0.22 * (2.0 * u - 1.0).powi(2);
        let base = lerp(lerp(arch, -0.52, y), lerp(arch, 0.25, y), u) * rr;
        pts.push([x, base + if i % 2 == 0 { rr * (0.1 + 0.12 * r.next()) } else { -rr * 0.08 * r.next() }]);
    }
    pts
}
pub fn draw_ink_character(p: &mut Pen, ch: &CharacterAsset, r: &Rig, j: &Joints, f: &Face, b: &Body, held_l: Held, held_r: Held) {
    let (rr, lw, y) = (r.head, r.limb_w, b.turn);
    let (turned, back) = (matches!(b.view, View::Side | View::ThreeQuarter), b.view == View::Back);
    let (rage, buff, ko) = (f.gag == Some(GagForm::SuperSaiyanRage), f.gag == Some(GagForm::BuffMemeForm), f.gag == Some(GagForm::ImpactKoFace));
    let expr = if rage { Expression::Angry } else if ko { Expression::Sad } else { f.expr };
    let (hair, top, bottom) = (ch.hair.as_str(), ch.top.as_str(), ch.bottom.as_str());
    let seed = hash(&ch.id);
    let ink = p.ink;
    let long = ch.hair_style == HairStyle::Long;

    // Tóc dài: mảng sau lưng rủ quá vai
    let hair_back = |p: &mut Pen| frame!(p, j.head_c, j.head_ang + f.lag, {
        p.shape(Pb::new().m(-rr * 1.1, -rr * 0.2).c(-rr * 1.3, -rr * 1.5, rr * 1.3, -rr * 1.5, rr * 1.1, -rr * 0.2).c(rr * 1.22, rr * 0.5, rr * 1.3, rr * 1.2, rr * 1.12, rr * 1.62).q(rr * 0.5, rr * 1.8, 0.0, rr * 1.66).q(-rr * 0.6, rr * 1.82, -rr * 1.12, rr * 1.62).c(-rr * 1.3, rr * 1.2, -rr * 1.22, rr * 0.5, -rr * 1.1, -rr * 0.2).z().end(), Some(hair), D);
    });
    if long && !back && b.arms_only == 0 { hair_back(p); }

    // ── Thân: dựng khối 3D trong không gian nhìn (x, y lấy từ khung xương; z = chiều sâu suy từ góc xoay) rồi ép về nét 2D liền mạch ──
    let (sn, cs) = ((y * PI / 2.0).sin(), (y * PI / 2.0).cos());
    let w0 = r.torso_w / 2.0 * if buff { 1.25 } else { 1.0 };
    let (wx, wz) = (w0 * (cs * cs + 0.36 * sn * sn).sqrt(), w0 * (sn * sn + 0.36 * cs * cs).sqrt()); // thân dẹt: bề ngang/bề dày đổi theo góc xoay
    let p3 = |v: V, z: f64| [v[0], v[1], z];
    let ax = { let d = [j.neck[0] - j.hip[0], j.neck[1] - j.hip[1]]; let l = d[0].hypot(d[1]).max(1e-6); [d[0] / l, d[1] / l] }; // trục thân, hướng lên cổ
    let hh = (j.neck[0] - j.hip[0]).hypot(j.neck[1] - j.hip[1]);
    // Tay buông hai bên nằm ngang thân; tay đưa vào trước ngực / giơ cao thì ở phía trước (nhìn lưng thì ngược lại)
    let front = |h: V| (h[0] - j.hip[0]).abs() < r.torso_w * 0.52 && h[1] < j.hip[1] + 4.0 || h[1] < j.neck[1] + 6.0;
    let zf = (wz + lw * 1.3) * if back { -1.0 } else { 1.0 };
    let side_z = sn * (wz + lw * 0.6); // nghiêng người: tay/chân phải ở gần mắt, trái ở xa
    let arm_z = |sd: f64, h: V| if turned { [sd * side_z; 3] } else if front(h) { [0.0, zf * 0.6, zf] } else { [0.0; 3] };
    let (kb, hand_r) = (if buff { 2.0 } else { 1.0 }, lw * if rage || buff { 0.8 } else { 0.44 });
    // Tay chân là "ống mềm": uốn theo đường cong Bézier qua gần khuỷu/gối thay vì gập hai đoạn thẳng → không còn nét khớp, không còn cục gối.
    let hose = |a: V, c: V, b: V, z: [f64; 3], ra: f64, rb: f64| -> Vec<Prim> {
        let m = lerp_v(a, b, 0.5);
        let (c, n) = ([c[0] + (c[0] - m[0]) * 0.35, c[1] + (c[1] - m[1]) * 0.35], 5);
        let at = |t: f64| { let u = 1.0 - t; ([u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1]], u * u * z[0] + 2.0 * u * t * z[1] + t * t * z[2]) };
        (0..n).map(|i| { let (t0, t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64); let ((p0, z0), (p1, z1)) = (at(t0), at(t1)); prim(p3(p0, z0), p3(p1, z1), lerp(ra, rb, t0), lerp(ra, rb, t1)) }).collect()
    };
    let arm = |s: V, e: V, h: V, z: [f64; 3], sd: f64| {
        let d = { let v = [h[0] - e[0], h[1] - e[1]]; let l = v[0].hypot(v[1]).max(1e-6); [v[0] / l, v[1] / l] };
        let tip = [h[0] + d[0] * lw * 0.3, h[1] + d[1] * lw * 0.3];
        let mut prims = hose(s, e, h, z, lw * 0.4 * kb, lw * 0.25) /* thuôn dần về cổ tay, không còn là ống đều */;
        prims.push(prim(p3(h, z[2]), p3(tip, z[2]), hand_r, hand_r * 0.92));
        // Ngón cái: một mấu nhỏ chìa về phía thân → bàn tay thành "găng hở ngón" chứ không còn là đầu que tròn
        let th = [h[0] - d[1] * sd * hand_r * 1.05 + d[0] * hand_r * 0.1, h[1] + d[0] * sd * hand_r * 1.05 + d[1] * hand_r * 0.1];
        prims.push(prim(p3(h, z[2]), p3(th, z[2]), hand_r * 0.5, hand_r * 0.36));
        Group { prims, k: 0.8 }
    };
    let leg = |hp: V, k: V, ft: V, z: f64| Group { prims: hose(hp, k, [ft[0], ft[1] - lw * 0.3], [z; 3], lw * 0.45, lw * 0.27), k: 0.0 };
    let shoe = |ft: V, z: f64, toe: V| Group { prims: vec![Prim { zs: 0.9, ..prim([ft[0] - toe[0] * lw * 0.25, ft[1] - lw * 0.36, z], [ft[0] + toe[0] * lw * 0.95, ft[1] - lw * 0.32, z + toe[1] * lw], lw * 0.5, lw * 0.42) }], k: 0.0 };
    let sleeve = |s: V, e: V, z: [f64; 3]| Prim { cut: true, ..prim(p3(lerp_v(s, e, -0.05), z[0]), p3(lerp_v(s, e, 0.5), lerp(z[0], z[1], 0.5)), lw * 0.62 * kb, lw * 0.82 * kb) };
    let thigh = |hp: V, k: V, z: f64| Prim { cut: true, ..prim(p3(hp, z), p3(lerp_v(hp, k, 0.8), z), lw * 0.66, lw * 0.8) };
    let (zl, zr) = (arm_z(-1.0, j.h_l), arm_z(1.0, j.h_r));
    let (lzl, lzr) = (-sn * r.hip_w, sn * r.hip_w);
    let toe = |sd: f64| if turned { [0.95, 0.0] } else if back { [sd * 0.3, -0.5] } else { [sd * 0.7, 0.5] };
    let chest = [j.neck[0] - ax[0] * wx * 0.82, j.neck[1] - ax[1] * wx * 0.82];
    let hem = [j.hip[0] - ax[0] * 7.0, j.hip[1] - ax[1] * 7.0];
    // Bất đối xứng: mỗi nhân vật một bên vai xệ hơn (theo seed); người mập có bụng tròn nhô về phía mặt quay
    let slope = (Rng::new(seed ^ 0x5a).next() - 0.5) * lw * 0.5;
    let (sl, sr) = ([j.s_l[0], j.s_l[1] + slope], [j.s_r[0], j.s_r[1] - slope]);
    let belly = (ch.build == Build::Chubby).then(|| { let c = lerp_v(j.hip, j.neck, 0.36); Prim { zs: 0.8, ..prim([c[0] + wx * 0.34 * y, c[1], if back { -wz * 0.3 } else { wz * 0.3 }], [c[0] + wx * 0.34 * y, c[1] + 2.0, if back { -wz * 0.3 } else { wz * 0.3 }], wx * 1.02, wx * 1.04) } });
    // Thứ tự nhóm: 0 chân trái, 1 chân phải, 2 quần, 3 cổ, 4 áo (thân + hai tay áo), 5 tay trái, 6 tay phải, 7–8 giày
    let groups = [
        leg(j.hip_l, j.k_l, j.f_l, lzl), leg(j.hip_r, j.k_r, j.f_r, lzr),
        Group { prims: vec![Prim { zs: 0.8, ..prim(p3(j.hip_l, lzl), p3(j.hip_r, lzr), lw * 0.75, lw * 0.75) }, thigh(j.hip_l, j.k_l, lzl), thigh(j.hip_r, j.k_r, lzr)], k: 3.0 },
        Group { prims: vec![prim(p3(j.neck, 0.0), p3(lerp_v(j.neck, j.head_c, 0.5), 0.0), (wx * 0.3).max(rr * 0.19), (wx * 0.27).max(rr * 0.19))], k: 0.0 },
        Group { prims: vec![Prim { zs: wz / wx, cut: true, ..prim(p3(chest, 0.0), p3(hem, 0.0), wx * 0.93, wx) }, sleeve(sl, j.e_l, zl), sleeve(sr, j.e_r, zr)].into_iter().chain(belly).collect(), k: 5.0 },
        arm(sl, j.e_l, j.h_l, zl, -1.0), arm(sr, j.e_r, j.h_r, zr, 1.0),
        shoe(j.f_l, lzl, toe(-1.0)), shoe(j.f_r, lzr, toe(1.0)),
    ];
    if b.arms_only != 0 { // lượt vẽ đè: chỉ cánh tay đang đặt lên bạn diễn
        let [_, _, _, _, _, al, ar, _, _] = groups;
        // bit 0/1 = cả cánh tay; bit 2/3 = chỉ bàn tay (khoác vai: cánh tay vòng sau lưng bạn, bàn tay ló ra ở vai bên kia)
        let sel: Vec<Group> = [al, ar].into_iter().enumerate().filter_map(|(i, g)| if b.arms_only >> i & 1 == 1 { Some(g) } else if b.arms_only >> (i + 2) & 1 == 1 { let n = g.prims.len(); Some(Group { prims: g.prims[n - 2..].to_vec(), k: g.k }) } else { None }).collect();
        let o = crate::solid::project(&sel, 0.8);
        for (_, loops) in &o.fills { let mut pb = Pb::new(); for l in loops { for (i, v) in l.iter().enumerate() { pb = if i == 0 { pb.m(v[0], v[1]) } else { pb.l(v[0], v[1]) }; } pb = pb.z(); } p.shape(pb.end(), Some(SKIN), D.ns()); }
        for (pts, closed) in &o.lines { p.shape(poly(pts, *closed), None, D); }
        return;
    }
    let fills = [SKIN, SKIN, bottom, SKIN, top, SKIN, SKIN, SKIN, SKIN];
    let student = ch.outfit == Outfit::Student && (back || b.cu < 0.5);
    if student && !back && y > 0.3 { frame!(p, j.hip, j.lean, { p.shape(rrect(-wx - 26.0 * y, -hh * 0.98, wx * 0.9 + 26.0 * y, hh * 0.78, 9.0), Some(SKIN), D); }); } // ba lô sau lưng khi quay nghiêng
    let body = crate::solid::project(&groups, 0.8);
    for (g, loops) in &body.fills {
        let mut pb = Pb::new();
        for l in loops { for (i, v) in l.iter().enumerate() { pb = if i == 0 { pb.m(v[0], v[1]) } else { pb.l(v[0], v[1]) }; } pb = pb.z(); }
        p.shape(pb.end(), Some(fills[*g]), D.ns());
    }
    for (pts, closed) in &body.lines { p.shape(poly(pts, *closed), None, D); }
    // Đặc tả: bàn tay đủ to để thấy ngón → thêm hai nét kẽ ngón ở đầu bàn tay (cỡ toàn thân thì bỏ, kẻo thành vết bẩn)
    if !back { for (e, h, sh) in [(j.e_l, j.h_l, j.s_l), (j.e_r, j.h_r, j.s_r)] {
        if b.cu <= 0.3 && h[1] > sh[1] - lw * 0.5 { continue; } // toàn thân: chỉ bàn tay giơ cao quá vai (vẫy, đập tay, xoa đầu) mới xòe ngón
        let v = [h[0] - e[0], h[1] - e[1]]; let l = v[0].hypot(v[1]).max(1e-6); let (d, n) = ([v[0] / l, v[1] / l], [-v[1] / l, v[0] / l]);
        for k in [-0.42, 0.0, 0.42] { let o = [h[0] + n[0] * hand_r * k, h[1] + n[1] * hand_r * k]; let f = [d[0] + n[0] * k * 0.5, d[1] + n[1] * k * 0.5]; p.shape(Pb::new().m(o[0] + f[0] * hand_r * 0.3, o[1] + f[1] * hand_r * 0.3).l(o[0] + f[0] * hand_r * 1.15, o[1] + f[1] * hand_r * 1.15).end(), None, D.w(2.6)); } // ba kẽ ngón xòe hình quạt
    } }
    frame!(p, j.hip, j.lean, {
        let (w, nw) = (wx, rr * 0.3 * (1.0 - 0.3 * y));
        if !back { p.shape(Pb::new().m(-nw * 1.05 + w * 0.3 * y, -hh * 1.0).q(w * 0.3 * y, -hh * 0.84, nw * 1.05 + w * 0.3 * y, -hh * 1.0).end(), None, D.w(4.2)); } // cổ áo
        if student {
            if back { p.shape(rrect(-w * 0.72, -hh * 0.98, w * 1.44, hh * 0.8, 10.0), Some(SKIN), D); p.shape(Pb::new().m(-w * 0.45, -hh * 0.5).q(0.0, -hh * 0.42, w * 0.45, -hh * 0.5).end(), None, D.w(3.4)); }
            else { for sd in [-1.0, 1.0] { if y > 0.55 { continue; } let sx = sd * w * 0.7 + w * 0.2 * y; p.shape(Pb::new().m(sx, -hh * 1.0).q(sx + sd * 4.0, -hh * 0.76, sx + sd * w * 0.2, -hh * 0.54).end(), None, D); p.shape(Pb::new().m(sx - sd * 9.0, -hh * 0.99).q(sx - sd * 5.0, -hh * 0.75, sx + sd * w * 0.08, -hh * 0.5).end(), None, D); } } // quai ba lô
        }
        if buff && !back { // cơ ngực + múi bụng cường điệu
            p.shape(Pb::new().m(-w * 0.82, -hh * 0.66).q(-w * 0.4, -hh * 0.44, 0.0, -hh * 0.62).q(w * 0.4, -hh * 0.44, w * 0.82, -hh * 0.66).end(), None, D.w(3.9));
            p.shape(line([0.0, -hh * 0.56], [0.0, -hh * 0.08]), None, D.w(3.4));
            for k in [0.4, 0.24] { p.shape(Pb::new().m(-w * 0.4, -hh * k).q(0.0, -hh * k + 4.0, w * 0.4, -hh * k).end(), None, D.w(3.4)); }
        }
    });
    if let Some(draw) = held_l { let (h, e) = (j.h_l, j.e_l); frame!(p, h, (h[1] - e[1]).atan2(h[0] - e[0]) + PI / 2.0, { draw(p) }); }
    if let Some(draw) = held_r { let (h, e) = (j.h_r, j.e_r); frame!(p, h, (h[1] - e[1]).atan2(h[0] - e[0]) + PI / 2.0, { draw(p) }); }

    // Đầu
    frame!(p, j.head_c, j.head_ang, {
        if !back && !turned { for sd in [-1.0, 1.0] { p.shape(ell(sd * rr * 1.0, rr * 0.16, rr * 0.16, rr * 0.22), Some(SKIN), D); } } // tai
        // Đầu không tròn compa: má phính lệch, cằm trôi về phía mặt quay, mỗi nhân vật méo một kiểu (theo seed)
        let (ha, hb, cx) = { let mut q = Rng::new(seed ^ 0x51); ((q.next() - 0.5) * 0.1, (q.next() - 0.5) * 0.1, rr * (0.1 * y + (q.next() - 0.5) * 0.08)) };
        p.shape(Pb::new().m(-rr * 1.03, -rr * 0.08).c(-rr * (1.03 + ha), -rr * 1.28, rr * (1.0 + hb), -rr * (1.3 + ha), rr * 1.03, -rr * 0.08).c(rr * (1.09 + hb), rr * 0.84, rr * 0.5 + cx, rr * (1.0 + hb * 0.5), cx, rr * 1.0).c(-rr * 0.5 + cx, rr * (1.0 - ha * 0.5), -rr * (1.09 - ha), rr * 0.82, -rr * 1.03, -rr * 0.08).z().end(), Some(SKIN), D);
        if y > 0.45 && !back { p.shape(Pb::new().m(rr * 1.0, rr * 0.12).q(rr * 1.13, rr * 0.25, rr * 0.99, rr * 0.36).end(), None, D); } // mũi nhô khi quay nghiêng

        // Ngũ quan (trượt theo góc quay đầu)
        if !back {
            let (fx, ey, ex) = (rr * (0.0 + 0.44 * y) + b.look[0] * rr * 0.08, rr * 0.2 + b.look[1] * rr * 0.06, rr * 0.38 * (1.0 - 0.5 * y));
            let big = matches!(expr, Expression::Shocked | Expression::ComicImpact);
            let (erx, ery) = (rr * 0.095 * if big { 1.15 } else { 1.0 }, rr * 0.165 * if big { 1.2 } else { 1.0 });
            for sd in [-1.0, 1.0] {
                let far = sd > 0.0;
                if far && y > 0.85 { continue; }
                let (x, erx) = (fx + sd * ex, erx * if far { 1.0 - 0.4 * y } else { 1.0 });
                if ko { let e = rr * 0.13; p.shape(line([x - e, ey - e], [x + e, ey + e]), None, D.w(4.0)); p.shape(line([x - e, ey + e], [x + e, ey - e]), None, D.w(4.0)); }
                else if rage { p.shape(poly(&[[x - sd * rr * 0.22, ey - rr * 0.02], [x + sd * rr * 0.26, ey - rr * 0.2], [x + sd * rr * 0.2, ey + rr * 0.1]], true), Some(ink), D.w(3.2)); } // mắt hình lưỡi dao
                else if expr == Expression::Serene { p.shape(Pb::new().m(x - erx * 2.2, ey - erx * 0.3).q(x, ey + erx * 2.0, x + erx * 2.2, ey - erx * 0.3).end(), None, D.w(4.2)); } // mắt nhắm, cong xuống
                else if f.blink && !big { p.shape(line([x - erx * 1.6, ey], [x + erx * 1.6, ey]), None, D.w(4.2)); }
                else { p.shape(ell(x, ey, erx, ery), Some(ink), D.ns()); p.shape(circle(x + erx * 0.25, ey - ery * 0.45, erx * 0.3), Some("#ffffff"), D.ns()); }
                // Lông mày: cung ngắn; nhướng cao khi sốc, xếch khi giận, chùng khi buồn
                let (by, tilt) = (ey - rr * if big { 0.5 } else { 0.36 }, match expr { Expression::Angry => 0.14, Expression::Sad => -0.1, _ => 0.0 } * rr);
                if !rage { p.shape(Pb::new().m(x - sd * rr * 0.16, by + tilt).q(x, by - rr * 0.07, x + sd * rr * 0.15, by - tilt).end(), None, D.w(if expr == Expression::Angry { 4.2 } else { 3.0 })); }
                if matches!(expr, Expression::Serene | Expression::Happy) && !far { for i in 0..3 { let bx = fx + sd * rr * 0.6 * (1.0 - 0.45 * y) + (i as f64 - 1.0) * rr * 0.08; p.shape(line([bx + rr * 0.04, rr * 0.36], [bx - rr * 0.04, rr * 0.48]), None, D.w(2.3)); } } // má hồng gạch chéo
                if expr == Expression::Sad && !f.tears && !ko && (sd < 0.0 || y > 0.3) { // mắt rưng rưng: một giọt đọng ở khóe
                    let (tx, ty) = (x - sd * erx * 0.2, ey + ery * 1.25);
                    p.shape(Pb::new().m(tx, ty - rr * 0.07).q(tx + rr * 0.07, ty + rr * 0.05, tx, ty + rr * 0.07).q(tx - rr * 0.07, ty + rr * 0.05, tx, ty - rr * 0.07).z().end(), Some("#ffffff"), D.w(2.9));
                }
                if f.tears {
                    p.shape(Pb::new().m(x - erx * 1.5, ey + ery * 0.9).q(x, ey + ery * 1.7, x + erx * 1.5, ey + ery * 0.9).end(), None, D.w(3.1));
                    let k = (f.t * 1.2 + if far { 0.5 } else { 0.0 }) % 1.0;
                    let ty = ey + rr * 0.3 + k * rr * 0.75;
                    p.shape(Pb::new().m(x, ty - rr * 0.13).q(x + rr * 0.1, ty + rr * 0.05, x, ty + rr * 0.07).q(x - rr * 0.1, ty + rr * 0.05, x, ty - rr * 0.13).z().end(), Some("#ffffff"), D.w(3.1));
                }
            }
            if ko { let sx = fx + rr * 0.56 * (1.0 - 0.4 * y); for i in 0..3 { let d = (i as f64 - 1.0) * rr * 0.09; p.shape(line([sx + d + rr * 0.05, rr * 0.3], [sx + d - rr * 0.05, rr * 0.62]), None, D.w(2.9)); p.shape(line([sx - rr * 0.16, rr * 0.4 + d], [sx + rr * 0.16, rr * 0.5 + d]), None, D.w(2.9)); } } // vết xước má dạng #
            if y < 0.5 && !ko { p.shape(circle(fx, ey + rr * 0.3, rr * 0.03), Some(ink), D.ns()); } // chấm mũi
            let (mx, my, a) = (fx + rr * 0.1 * y, rr * 0.68, rr * 0.15 * (1.0 - 0.4 * y));
            if f.mouth > 0 { p.shape(ell(mx, my, rr * (0.07 + 0.025 * f.mouth as f64) * (1.0 - 0.4 * y), rr * [0.04, 0.09, 0.14][f.mouth as usize - 1]), Some(ink), D.w(2.6)); }
            else if big { p.shape(ell(mx, my + rr * 0.02, rr * 0.07, rr * 0.11), Some(ink), D.w(2.6)); }
            else if rage { p.shape(Pb::new().m(mx - a * 1.4, my).l(mx - a * 0.5, my - a * 0.5).l(mx + a * 0.4, my + a * 0.1).l(mx + a * 1.4, my - a * 0.4).end(), None, D.w(3.9)); }
            else if matches!(expr, Expression::Sad | Expression::Angry) { p.shape(Pb::new().m(mx - a, my + a * 0.35).q(mx, my - a * 0.5, mx + a, my + a * 0.35).end(), None, D.w(3.9)); }
            else if expr == Expression::Serene { p.shape(line([mx - a * 0.4, my], [mx + a * 0.4, my]), None, D.w(3.9)); }
            else { p.shape(Pb::new().m(mx - a, my - a * 0.15).q(mx, my + a * if expr == Expression::Happy { 1.2 } else { 0.5 }, mx + a, my - a * 0.15).end(), None, D.w(3.9)); }
        }

        // Tóc
        p.cv.save(); p.cv.rotate(f.lag * 0.5);
        // Sợi tóc bung: vài nét cong thò khỏi mảng tóc, như nét bút quệt vội
        let fly = |p: &mut Pen| { if ch.hat != Hat::None { return; } let mut q = Rng::new(seed ^ 0x9d); for i in 0..6 { let a = PI * (1.24 + 0.085 * (i as f64 + q.next())); let (r0, r1, bend) = (rr * 1.02, rr * (1.14 + 0.16 * q.next()), 0.3 * (q.next() - 0.3)); p.shape(Pb::new().m(a.cos() * r0, a.sin() * r0).q((a + bend).cos() * (r0 + r1) / 2.0, (a + bend).sin() * (r0 + r1) / 2.0, (a + bend * 1.6).cos() * r1, (a + bend * 1.6).sin() * r1).end(), None, D.w(4.7)); } };
        let strands = |p: &mut Pen| { let mut q = Rng::new(seed ^ 77); for _ in 0..5 { let a = PI * (1.2 + 0.6 * q.next()); let (r0, r1) = (rr * (0.55 + 0.2 * q.next()), rr * 0.98); p.shape(line([a.cos() * r0, a.sin() * r0], [a.cos() * r1, a.sin() * r1]), None, D.w(2.6)); } };
        match ch.hair_style {
            _ if rage => { // tóc dựng chỉ nét, giật 2 nhịp
                let k = ((f.t * 12.0).floor() % 2.0) * 0.2;
                let mut pts: Vec<V> = vec![[-rr * 1.08, rr * 0.05]];
                for i in 0..=14 { let a = PI * (1.0 + i as f64 / 14.0); let q = rr * if i % 2 == 1 { 1.95 + k + 0.25 * ((i * 7 % 5) as f64 / 5.0) } else { 1.12 }; pts.push([a.cos() * q, a.sin() * q]); }
                pts.extend([[rr * 1.08, rr * 0.05], [rr * 0.6, -rr * 0.5], [rr * 0.2, -rr * 0.28], [-rr * 0.2, -rr * 0.52], [-rr * 0.62, -rr * 0.3]]);
                p.shape(poly(&pts, true), Some(if back { hair } else { "#ffffff" }), D);
            }
            HairStyle::Bald => {}
            _ if back => { frame!(p, [-rr * 0.3 * y, 0.0], 0.0, { // lưng 3/4: mảng tóc gáy trôi về phía sau, hở má + tai bên mặt quay
                if ch.hair_style == HairStyle::Bun { p.shape(circle(0.0, -rr * 1.2, rr * 0.36), Some(hair), D); }
                if long { p.shape(Pb::new().m(-rr * 1.1, -rr * 0.2).c(-rr * 1.3, -rr * 1.5, rr * 1.3, -rr * 1.5, rr * 1.1, -rr * 0.2).c(rr * 1.22, rr * 0.5, rr * 1.3, rr * 1.2, rr * 1.12, rr * 1.62).q(rr * 0.5, rr * 1.8, 0.0, rr * 1.66).q(-rr * 0.6, rr * 1.82, -rr * 1.12, rr * 1.62).c(-rr * 1.3, rr * 1.2, -rr * 1.22, rr * 0.5, -rr * 1.1, -rr * 0.2).z().end(), Some(hair), D); for k in [-0.4, 0.1, 0.5] { p.shape(Pb::new().m(rr * k, -rr * 0.9).q(rr * (k * 1.3 + 0.1), rr * 0.3, rr * k * 1.2, rr * 1.5).end(), None, D.w(2.6)); } }
                else { let mut pts = messy_hair(rr, 0.0, if ch.hair_style == HairStyle::Spiky { 0.5 } else { 0.2 }, seed); pts.truncate(2 * HAIR_N + 2); pts.extend([[rr * 1.0, rr * 0.5], [rr * 0.5, rr * 0.72], [0.0, rr * 0.6], [-rr * 0.5, rr * 0.74], [-rr * 1.0, rr * 0.5]]); p.shape(poly(&soft(&pts), true), Some(hair), D); fly(p); if luma(color(hair)) >= 0.3 { strands(p); } }
            }); if y > 0.15 { p.shape(Pb::new().m(rr * (0.98 - 0.42 * y), rr * 0.08).q(rr * (1.2 - 0.42 * y), rr * 0.2, rr * (0.98 - 0.42 * y), rr * 0.36).end(), None, D.w(3.4)); } }
            HairStyle::Long => {
                // Mái rẽ ngôi + hai lọn ôm má
                let s = rr * 0.25 * y;
                p.shape(Pb::new().m(-rr * 1.1, -rr * 0.2).c(-rr * 1.3, -rr * 1.5, rr * 1.3, -rr * 1.5, rr * 1.1, -rr * 0.2).l(rr * 1.04, rr * 0.1).q(rr * 1.0, -rr * 0.5, rr * 0.3 + s, -rr * 0.72).q(rr * 0.05 + s, -rr * 0.3, -rr * 0.5 + s, -rr * 0.42).q(-rr * 0.95, -rr * 0.4, -rr * 1.04, rr * 0.1).z().end(), Some(hair), D.ns());
                p.shape(Pb::new().m(-rr * 1.1, -rr * 0.2).c(-rr * 1.3, -rr * 1.5, rr * 1.3, -rr * 1.5, rr * 1.1, -rr * 0.2).end(), None, D);
                p.shape(Pb::new().m(rr * 1.04, rr * 0.1).q(rr * 1.0, -rr * 0.5, rr * 0.3 + s, -rr * 0.72).q(rr * 0.05 + s, -rr * 0.3, -rr * 0.5 + s, -rr * 0.42).q(-rr * 0.95, -rr * 0.4, -rr * 1.04, rr * 0.1).end(), None, D.w(4.4));
                p.shape(Pb::new().m(rr * 0.3 + s, -rr * 0.72).q(rr * 0.2 + s, -rr * 1.0, rr * 0.34 + s, -rr * 1.2).end(), None, D.w(2.9));
                for sd in [-1.0, 1.0] { if sd > 0.0 && y > 0.6 { continue; } p.shape(Pb::new().m(sd * rr * 1.06, rr * 0.05).q(sd * rr * 0.86, rr * 0.5, sd * rr * 0.98, rr * 1.0).end(), None, D.w(3.4)); }
            }
            st => {
                if st == HairStyle::Bun { p.shape(circle(-rr * 0.2 * y, -rr * 1.26, rr * 0.36), Some(hair), D); }
                p.shape(poly(&soft(&messy_hair(rr, y, if st == HairStyle::Spiky { 0.55 } else { 0.2 }, seed)), true), Some(hair), D);
                fly(p);
                if luma(color(hair)) >= 0.3 { strands(p); }
            }
        }
        // Mũ (trắng, chỉ nét)
        let dome = |k: f64| Pb::new().m(-rr * 1.12, -rr * 0.3).c(-rr * 1.16, -rr * k, rr * 1.16, -rr * k, rr * 1.12, -rr * 0.3).q(0.0, -rr * 0.52, -rr * 1.12, -rr * 0.3).z().end();
        match ch.hat {
            Hat::None => {}
            Hat::Party => p.shape(Pb::new().m(-rr * 0.82, -rr * 0.6).l(rr * 0.04, -rr * 2.5).l(rr * 0.84, -rr * 0.56).q(0.0, -rr * 0.22, -rr * 0.82, -rr * 0.6).z().end(), Some("#ffffff"), D),
            Hat::Helmet => {
                p.shape(dome(1.8), Some("#ffffff"), D);
                if !back { p.shape(Pb::new().m(rr * 0.5, -rr * 0.38).q(rr * 1.3, -rr * 0.36, rr * 1.42, -rr * 0.16).q(rr * 1.0, -rr * 0.2, rr * 0.6, -rr * 0.3).z().end(), Some("#ffffff"), D.w(3.9)); if !turned { for sd in [-1.0, 1.0] { p.shape(Pb::new().m(sd * rr * 0.9, -rr * 0.3).q(sd * rr * 0.86, rr * 0.5, sd * rr * 0.34, rr * 0.97).end(), None, D.w(3.4)); } } }
            }
            Hat::Non => p.shape(Pb::new().m(-rr * 1.7, -rr * 0.35).l(0.0, -rr * 1.7).l(rr * 1.7, -rr * 0.35).q(0.0, -rr * 0.1, -rr * 1.7, -rr * 0.35).z().end(), Some("#ffffff"), D),
            Hat::Khan => p.shape(Pb::new().m(-rr * 1.04, -rr * 0.5).c(-rr * 1.1, -rr * 1.35, rr * 1.1, -rr * 1.35, rr * 1.04, -rr * 0.5).q(0.0, -rr * 0.8, -rr * 1.04, -rr * 0.5).z().end(), Some("#222222"), D),
            Hat::Cap | Hat::Pith => { p.shape(dome(1.62), Some("#ffffff"), D); if !back { p.shape(ell(rr * if ch.hat == Hat::Cap { 0.85 } else { 0.0 }, -rr * 0.36, rr * if ch.hat == Hat::Cap { 0.7 } else { 1.4 }, rr * 0.14), Some("#ffffff"), D.w(3.9)); } }
        }
        p.cv.restore();
        if y > 0.4 && !back { let (ex, e) = (-rr * (1.5 - 1.15 * y), rr * 0.13); p.shape(Pb::new().m(ex + e, rr * 0.16 - e).q(ex - e * 1.3, rr * 0.16, ex + e, rr * 0.16 + e).end(), None, D.w(3.4)); } // tai khi quay nghiêng
        if expr == Expression::ComicImpact { for i in 0..10 {
            let ang = i as f64 / 10.0 * PI * 2.0 + ((f.t * 8.0).floor() % 2.0) * 0.3;
            let (r1, r2) = (rr * 1.75, rr * (2.15 + (i % 2) as f64 * 0.3));
            p.shape(line([ang.cos() * r1, ang.sin() * r1], [ang.cos() * r2, ang.sin() * r2]), None, D.w(4.0));
        } }
    });
}
