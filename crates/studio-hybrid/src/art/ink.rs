//! Kiểm nét vector trên hình đã biến dạng (M2 bước III, E07): liền nét tại mối, nét cắt qua khớp
//! (khớp lộ, viền vòng) và rung nét giữa hai khung sau bù chuyển động.
//!
//! - **Mối** ([`measure_joins`]): hai đầu nét `e_a`, `e_b`; `w` = trung bình bề rộng hai đầu (như
//!   phép đo trên hình nghỉ của `validate`); hở `|e_a − e_b|/w`; lệch tiếp tuyến giữa hướng ra
//!   ngoài của `a` và hướng ngược của `b`; nhảy bề rộng `|w_a − w_b|/max`. Mối có `open` hợp lệ
//!   (tên đầu hở có trong `Stroke.openEnds` của nét `a` và `Style.openAllowed`) là ngoại lệ phong
//!   cách: chỉ ghi chú.
//! - **Khớp** ([`joint_crossings`]): khớp trong của tranh là mốc vừa là `axis` của một khung vừa là
//!   `origin` của khung khác (khuỷu, gối). Trục chi trong dải khớp là hai đoạn từ khớp về phía hai
//!   khung, mỗi đoạn dài tối đa `R`. Nét `outer`/`occlusion` cắt một trong hai đoạn ở gần khớp
//!   (cách khớp ≤ [`SEAM_NEAR_RATIO`]`·R`) với góc cắt ≥ [`SEAM_MIN_ANGLE_DEG`] là khớp lộ (đường
//!   nối hai mảnh lộ ngang tay). Đường viền mặt trong của chi gập sâu cũng cắt trục của xương kia,
//!   nhưng cách khớp cỡ bán kính chi trở lên nên không bị tính;
//!   nét kín nhỏ (đường chéo hộp bao ≤ `4R`) có số quấn khác 0 quanh khớp là viền vòng khi phong
//!   cách cấm `joint_ring`. Nét `inner` (nếp gấp được phép) không bị xét.
//! - **Rung** ([`boil`]): với mỗi nét có cùng số mẫu ở hai khung, nhóm các mẫu "cứng" theo khung
//!   chi phối, khớp affine bình phương tối thiểu khung trước → khung sau cho từng nhóm (bù chuyển
//!   động cứng và co ngắn), rồi đo phần dư theo pháp tuyến chia bề rộng. Mẫu trong dải khớp (không
//!   cứng: biến dạng ở đó không phải một affine) được bù bằng affine CỤC BỘ khớp trên
//!   [`BOIL_WINDOW`] mẫu kề mỗi bên (bỏ chính mẫu đang đo): biến dạng trơn gần như affine trong
//!   cửa sổ nhỏ nên phần dư nhỏ, còn rung từng mẫu thì không bị cửa sổ hấp thụ.
use std::collections::BTreeMap;

use super::curve::{self, P2};
use super::deform::{Affine2, DeformedDrawing, DeformedStroke};
use crate::model::{Drawing, EndKind, JoinKind, StrokeRole, Style};

/// Số đo của một mối nét tại một khung.
#[derive(Debug, Clone, PartialEq)]
pub struct JoinMeasure {
    pub join: String,
    pub kind: JoinKind,
    pub gap_px: f64,
    pub w_px: f64,
    pub tangent_deg: f64,
    pub width_jump: f64,
    /// Tên đầu hở có chủ đích đã được phong cách chấp nhận.
    pub open: Option<String>,
    pub at: P2,
    /// Hở trên hình nghỉ (canvas) chia bề rộng, cho mối hở có chủ đích (đo độ nới do biến dạng).
    pub rest_gap_w: Option<f64>,
}

/// Đầu nét sau biến dạng: vị trí, bề rộng, hướng ra ngoài (lấy theo mẫu cách đầu ≥ 1 bề rộng).
pub fn deformed_tip(s: &DeformedStroke, at_end: bool) -> Option<(P2, f64, P2)> {
    let n = s.points.len();
    if n < 2 || s.closed {
        return None;
    }
    let idx = |k: usize| if at_end { n - 1 - k } else { k };
    let (p, w) = (s.points[idx(0)], s.widths[idx(0)]);
    let mut k = 1;
    while k + 1 < n && curve::dist(s.points[idx(k)], p) < w.max(1e-6) {
        k += 1;
    }
    let d = curve::sub(p, s.points[idx(k)]);
    let l = curve::len(d);
    (l > 1e-12).then(|| (p, w, curve::scale(d, 1.0 / l)))
}

/// Mối nét trong cùng tranh (đầu không ghi `region` hoặc ghi đúng vùng của tranh).
pub fn measure_joins(d: &Drawing, style: Option<&Style>, dd: &DeformedDrawing) -> Vec<JoinMeasure> {
    let find = |id: &str| dd.strokes.iter().find(|s| s.id == id);
    let mut out = Vec::new();
    for j in &d.joins {
        let local = |r: &Option<String>| r.as_ref().is_none_or(|r| *r == d.region);
        if !local(&j.a.region) || !local(&j.b.region) {
            continue;
        }
        let (Some(sa), Some(sb)) = (find(&j.a.stroke), find(&j.b.stroke)) else {
            continue;
        };
        let (Some(a), Some(b)) = (
            deformed_tip(sa, j.a.end == EndKind::End),
            deformed_tip(sb, j.b.end == EndKind::End),
        ) else {
            continue;
        };
        let open = j.open.as_ref().filter(|name| {
            d.stroke(&j.a.stroke).is_some_and(|s| s.open_ends.contains(name))
                && style.is_some_and(|st| st.open_allowed.contains(name))
        });
        let w = 0.5 * (a.1 + b.1);
        let rest_gap_w = open.and_then(|_| {
            let ta = curve::stroke_tip(d.stroke(&j.a.stroke)?, j.a.end == EndKind::End)?;
            let tb = curve::stroke_tip(d.stroke(&j.b.stroke)?, j.b.end == EndKind::End)?;
            let wr = 0.5 * (ta.width + tb.width);
            (wr > 1e-12).then(|| curve::dist(ta.position, tb.position) / wr)
        });
        out.push(JoinMeasure {
            join: j.id.clone(),
            kind: j.kind,
            gap_px: curve::dist(a.0, b.0),
            w_px: w,
            tangent_deg: curve::angle_deg(a.2, curve::scale(b.2, -1.0)),
            width_jump: (a.1 - b.1).abs() / a.1.max(b.1).max(1e-12),
            open: open.cloned(),
            at: curve::scale(curve::add(a.0, b.0), 0.5),
            rest_gap_w,
        });
    }
    out
}

/// Điểm cắt trục cách khớp tối đa bao nhiêu phần bán kính dải khớp thì là đường nối lộ.
pub const SEAM_NEAR_RATIO: f64 = 0.35;
/// Góc cắt tối thiểu giữa nét và trục chi (độ).
pub const SEAM_MIN_ANGLE_DEG: f64 = 30.0;

/// Một nét cắt qua dải khớp.
#[derive(Debug, Clone, PartialEq)]
pub struct JointCrossing {
    pub joint: String,
    pub stroke: String,
    /// Nét kín bao quanh khớp (phong cách cấm `joint_ring`).
    pub ring: bool,
    pub at: P2,
}

/// Khớp trong của tranh: `(khớp, mốc khung trước, mốc khung sau)`.
pub fn inner_joints(d: &Drawing) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for fi in &d.frames {
        for fj in &d.frames {
            if fi.bone != fj.bone && fi.axis == fj.origin {
                out.push((fi.axis.clone(), fi.origin.clone(), fj.axis.clone()));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn seg_intersection(p: P2, p2: P2, q: P2, q2: P2) -> Option<P2> {
    let r = curve::sub(p2, p);
    let s = curve::sub(q2, q);
    let den = curve::cross(r, s);
    if den.abs() < 1e-12 {
        return None;
    }
    let qp = curve::sub(q, p);
    let t = curve::cross(qp, s) / den;
    let u = curve::cross(qp, r) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| curve::add(p, curve::scale(r, t)))
}

/// Số quấn của đa giác kín `poly` quanh `c`.
pub fn winding(poly: &[P2], c: P2) -> i32 {
    let mut wn = 0;
    for k in 0..poly.len() {
        let a = poly[k];
        let b = poly[(k + 1) % poly.len()];
        let side = curve::cross(curve::sub(b, a), curve::sub(c, a));
        if a[1] <= c[1] {
            if b[1] > c[1] && side > 0.0 {
                wn += 1;
            }
        } else if b[1] <= c[1] && side < 0.0 {
            wn -= 1;
        }
    }
    wn
}

/// Nét viền cắt trục chi trong dải khớp bán kính `band_px` (pixel ảnh).
pub fn joint_crossings(
    d: &Drawing,
    style: Option<&Style>,
    dd: &DeformedDrawing,
    band_px: f64,
) -> Vec<JointCrossing> {
    let ring_forbidden = style.is_some_and(|s| s.forbidden.iter().any(|f| f == "joint_ring"));
    let mut out = Vec::new();
    for (joint, prev, next) in inner_joints(d) {
        let (Some(c), Some(a), Some(b)) = (
            dd.landmarks.get(&joint),
            dd.landmarks.get(&prev),
            dd.landmarks.get(&next),
        ) else {
            continue;
        };
        let arm = |to: P2| {
            let v = curve::sub(to, *c);
            let l = curve::len(v);
            if l < 1e-9 {
                *c
            } else {
                curve::add(*c, curve::scale(v, band_px.min(l) / l))
            }
        };
        let axis = [(*c, arm(*a)), (*c, arm(*b))];
        for s in &dd.strokes {
            if !matches!(s.role, StrokeRole::Outer | StrokeRole::Occlusion) || s.points.len() < 2 {
                continue;
            }
            let n = s.points.len();
            let segs = if s.closed { n } else { n - 1 };
            let mut hit = None;
            'outer: for k in 0..segs {
                let (p, q) = (s.points[k], s.points[(k + 1) % n]);
                for (u, v) in axis {
                    let Some(x) = seg_intersection(p, q, u, v) else {
                        continue;
                    };
                    let a = curve::angle_deg(curve::sub(q, p), curve::sub(v, u));
                    let crossing = a.min(180.0 - a);
                    if curve::dist(x, *c) <= SEAM_NEAR_RATIO * band_px
                        && crossing >= SEAM_MIN_ANGLE_DEG
                    {
                        hit = Some(x);
                        break 'outer;
                    }
                }
            }
            let ring = ring_forbidden && s.closed && winding(&s.points, *c) != 0 && {
                let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                for p in &s.points {
                    for i in 0..2 {
                        lo[i] = lo[i].min(p[i]);
                        hi[i] = hi[i].max(p[i]);
                    }
                }
                curve::dist(lo, hi) <= 4.0 * band_px
            };
            if hit.is_some() || ring {
                out.push(JointCrossing {
                    joint: joint.clone(),
                    stroke: s.id.clone(),
                    ring,
                    at: hit.unwrap_or(*c),
                });
            }
        }
    }
    out
}

/// Số mẫu kề mỗi bên dùng để bù chuyển động cục bộ cho mẫu trong dải khớp.
pub const BOIL_WINDOW: usize = 3;

fn normal_residual(s: &DeformedStroke, k: usize, predicted: P2) -> Option<f64> {
    let n = s.points.len();
    let a = s.points[k.saturating_sub(1)];
    let b = s.points[(k + 1).min(n - 1)];
    let tan = curve::sub(b, a);
    let l = curve::len(tan);
    if l < 1e-9 {
        return None;
    }
    let normal = [-tan[1] / l, tan[0] / l];
    let r = curve::sub(s.points[k], predicted);
    Some(curve::dot(r, normal).abs() / s.widths[k].max(1e-9))
}

/// Rung của một nét giữa hai khung: `(ID nét, max |dư pháp tuyến|/w, mẫu tệ nhất)`.
pub fn boil(prev: &DeformedDrawing, cur: &DeformedDrawing) -> Vec<(String, f64, P2)> {
    let mut out = Vec::new();
    for s in &cur.strokes {
        let Some(p) = prev.strokes.iter().find(|x| x.id == s.id) else {
            continue;
        };
        if p.points.len() != s.points.len() || s.points.len() < 3 {
            continue;
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut loose: Vec<usize> = Vec::new();
        for k in 0..s.points.len() {
            if s.rigid[k] && p.rigid[k] && s.frame_of[k] == p.frame_of[k] {
                groups.entry(s.frame_of[k]).or_default().push(k);
            } else {
                loose.push(k);
            }
        }
        let mut worst: Option<(f64, P2)> = None;
        // Dải khớp: affine cục bộ trên các mẫu kề (bỏ mẫu đang đo).
        let n = s.points.len();
        for &k in &loose {
            let mut idx = Vec::with_capacity(2 * BOIL_WINDOW);
            for d in 1..=BOIL_WINDOW {
                for j in [k as i64 - d as i64, k as i64 + d as i64] {
                    let j = if s.closed { j.rem_euclid(n as i64) } else { j };
                    if j >= 0 && (j as usize) < n && j as usize != k {
                        idx.push(j as usize);
                    }
                }
            }
            if idx.len() < 4 {
                continue;
            }
            let src: Vec<P2> = idx.iter().map(|j| p.points[*j]).collect();
            let dst: Vec<P2> = idx.iter().map(|j| s.points[*j]).collect();
            let Some(t) = Affine2::fit(&src, &dst).or_else(|| Affine2::fit_similarity(&src, &dst))
            else {
                continue;
            };
            if let Some(v) = normal_residual(s, k, t.apply(p.points[k])) {
                if worst.is_none_or(|(w, _)| v > w || v.is_nan()) {
                    worst = Some((v, s.points[k]));
                }
            }
        }
        for idx in groups.values() {
            if idx.len() < 4 {
                continue;
            }
            let src: Vec<P2> = idx.iter().map(|k| p.points[*k]).collect();
            let dst: Vec<P2> = idx.iter().map(|k| s.points[*k]).collect();
            let Some(t) = Affine2::fit(&src, &dst).or_else(|| Affine2::fit_similarity(&src, &dst))
            else {
                continue;
            };
            for k in idx {
                let Some(v) = normal_residual(s, *k, t.apply(p.points[*k])) else {
                    continue;
                };
                if worst.is_none_or(|(w, _)| v > w || v.is_nan()) {
                    worst = Some((v, s.points[*k]));
                }
            }
        }
        if let Some((v, at)) = worst {
            out.push((s.id.clone(), v, at));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(id: &str, role: StrokeRole, points: Vec<P2>, closed: bool) -> DeformedStroke {
        let n = points.len();
        DeformedStroke {
            id: id.into(),
            layer: "l".into(),
            role,
            class: None,
            closed,
            points,
            widths: vec![2.0; n],
            rigid: vec![true; n],
            frame_of: vec![0; n],
        }
    }

    fn line(a: P2, b: P2, n: usize) -> Vec<P2> {
        (0..=n)
            .map(|k| curve::add(a, curve::scale(curve::sub(b, a), k as f64 / n as f64)))
            .collect()
    }

    #[test]
    fn boil_zero_for_rigid_motion_and_flags_jitter() {
        // Nét cong nhẹ (affine xác định) và nét thẳng (rơi về phép đồng dạng).
        let mut pts = line([0.0, 0.0], [40.0, 10.0], 20);
        for (k, p) in pts.iter_mut().enumerate() {
            p[1] += 0.02 * (k as f64 - 10.0).powi(2);
        }
        let straight = line([0.0, 0.0], [40.0, 10.0], 20);
        let rot = Affine2 {
            m: [[0.96, -0.28, 4.0], [0.28, 0.96, -2.0]],
        };
        let mut a0 = DeformedDrawing {
            vertices: vec![],
            depths: vec![],
            landmarks: BTreeMap::new(),
            mesh_landmarks: BTreeMap::new(),
            strokes: vec![stroke("t", StrokeRole::Outer, straight.clone(), false)],
            area_ratio: vec![],
            orientation: 1.0,
        };
        let mut b0 = a0.clone();
        b0.strokes[0].points = straight.iter().map(|p| rot.apply(*p)).collect();
        assert!(boil(&a0, &b0)[0].1 < 1e-9);
        a0.strokes[0].rigid[3] = false;
        assert!(boil(&a0, &b0)[0].1 < 1e-9);
        let a = DeformedDrawing {
            vertices: vec![],
            depths: vec![],
            landmarks: BTreeMap::new(),
            mesh_landmarks: BTreeMap::new(),
            strokes: vec![stroke("s", StrokeRole::Outer, pts.clone(), false)],
            area_ratio: vec![],
            orientation: 1.0,
        };
        let t = Affine2 {
            m: [[0.9, -0.2, 5.0], [0.2, 0.7, 3.0]],
        };
        let mut b = a.clone();
        b.strokes[0].points = pts.iter().map(|p| t.apply(*p)).collect();
        let r = boil(&a, &b);
        assert!(r[0].1 < 1e-9, "{r:?}");
        // Rung: một mẫu lệch 1,5 px theo pháp tuyến (w = 2) → 0,75w.
        let mut c = b.clone();
        let tan = curve::sub(c.strokes[0].points[11], c.strokes[0].points[9]);
        let nrm = curve::scale([-tan[1], tan[0]], 1.0 / curve::len(tan));
        c.strokes[0].points[10] = curve::add(c.strokes[0].points[10], curve::scale(nrm, 1.5));
        let r = boil(&a, &c);
        assert!(r[0].1 > 0.5, "{r:?}");
    }

    #[test]
    fn boil_measures_joint_band_samples_with_local_affine() {
        // Nét qua dải khớp: nửa đầu cứng theo khung 0, nửa sau không cứng. Biến dạng trơn (uốn
        // cong dần) không rung; rung ±1,5 px (w = 2) xen kẽ trên mẫu không cứng phải bị bắt.
        let pts = line([0.0, 0.0], [60.0, 0.0], 30);
        let mut a = DeformedDrawing {
            vertices: vec![],
            depths: vec![],
            landmarks: BTreeMap::new(),
            mesh_landmarks: BTreeMap::new(),
            strokes: vec![stroke("arm", StrokeRole::Outer, pts.clone(), false)],
            area_ratio: vec![],
            orientation: 1.0,
        };
        for k in 15..pts.len() {
            a.strokes[0].rigid[k] = false;
        }
        let bend = |p: P2, deg: f64| {
            // Quay quanh (30, 0) một góc tăng dần theo x > 30 (uốn trơn).
            let t = ((p[0] - 30.0) / 30.0).clamp(0.0, 1.0) * deg.to_radians();
            let (c, s) = (t.cos(), t.sin());
            let d = curve::sub(p, [30.0, 0.0]);
            curve::add([30.0, 0.0], [c * d[0] - s * d[1], s * d[0] + c * d[1]])
        };
        let mut b0 = a.clone();
        b0.strokes[0].points = pts.iter().map(|p| bend(*p, 20.0)).collect();
        let mut b1 = a.clone();
        b1.strokes[0].points = pts.iter().map(|p| bend(*p, 23.0)).collect();
        let smooth = boil(&b0, &b1);
        assert!(smooth[0].1 < 0.25, "{smooth:?}");
        let mut jit = b1.clone();
        for k in 15..pts.len() {
            let sgn = if k % 2 == 0 { 1.5 } else { -1.5 };
            jit.strokes[0].points[k][1] += sgn;
        }
        let r = boil(&b0, &jit);
        assert!(r[0].1 > 0.5, "{r:?}");
    }

    #[test]
    fn winding_counts_loops() {
        let sq = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_ne!(winding(&sq, [5.0, 5.0]), 0);
        assert_eq!(winding(&sq, [15.0, 5.0]), 0);
        assert!(seg_intersection([0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]).is_some());
        assert!(seg_intersection([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]).is_none());
    }
}
