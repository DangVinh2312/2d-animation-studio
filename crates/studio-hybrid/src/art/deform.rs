//! Biến dạng tranh theo khung đã chiếu (M2 bước III, E07): khung xương 2D, LBS 2D trên lưới, hình
//! bù, nét đi cùng lưới tô, và các số đo lật/gập/giãn.
//!
//! # Ánh xạ khung xương 2D
//!
//! Với khung `i` của tranh: trên canvas `o_i` (mốc `origin`), `x_i` (mốc `axis`),
//! `u_i = (x_i − o_i)/|x_i − o_i|`, `n_i = J(u_i)`; trên ảnh `O_i`, `X_i` là ảnh chiếu của
//! khớp/socket (đạo cụ: tâm, góc hộp, socket), `U_i = (X_i − O_i)/|X_i − O_i|`, `N_i = m·J(U_i)`,
//! `m = −1` khi lật gương:
//!
//! ```text
//! a_i    = |X_i − O_i| / |x_i − o_i|          (tỷ lệ dọc trục: mang co ngắn phối cảnh)
//! s      = pxPerM(origin) · H / referenceHeightPx   (tỷ lệ ngang)
//! A_i(v) = O_i + a_i ((v − o_i)·u_i) U_i + s ((v − o_i)·n_i) N_i
//! ρ_i    = a_i / s                            (độ giãn so với tranh vẽ ở cùng tỷ lệ)
//! ```
//!
//! `A_i` đưa `o_i ↦ O_i`, `x_i ↦ X_i` đúng tuyệt đối, nên mốc khớp và mốc nắm làm `axis` khớp đích
//! chiếu tới sai số dấu phẩy động. Khung suy biến (`|X_i − O_i| < 0,5 px`) dùng hướng `U_i` của
//! khung trước trong shot.
//!
//! Đạo cụ là vật cứng: một phép affine bình phương tối thiểu từ mọi mốc của tranh (tâm, 8 góc hộp,
//! socket) sang ảnh chiếu của chúng; lật gương nằm sẵn trong dấu định thức.
//!
//! # LBS 2D
//!
//! `ṽ = v + Σ_c k_c(θ) δ_c(v)` (hình bù cộng vào tọa độ nghỉ, SPEC 477), rồi
//! `v' = Σ_i w_i(v) A_i(ṽ)` (SPEC 462 với `B_i R_i⁻¹ = A_i`). Mẫu nét và mốc gắn vào tam giác của
//! lưới nghỉ một lần ([`super::mesh::bind`]) nên nét đi cùng lưới tô. Bề rộng nét ra
//! `w' = w · s · Π(1 + k(θ)(widthScale − 1))` (không dùng định thức tam giác để bề rộng không phập
//! phồng ở dải khớp). Độ sâu một điểm dọc khung nội suy tuyến tính giữa độ sâu của `O_i` và `X_i`.
use std::collections::BTreeMap;

use super::curve::{self, P2};
use super::mesh::{self, MeshBinding, MeshPoint};
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::model::{
    signed_area2, Drawing, DrawingCorrective, Landmark, Projection, StrokeRole, Take,
    PROP_CENTER_LANDMARK,
};
use crate::projection::{CameraView, ShotFrame};

/// Miền độ giãn chấp nhận `ρ = a/s` của một khung xương 2D.
pub const STRETCH_RANGE: [f64; 2] = [0.6, 1.4];
/// Tỷ lệ diện tích dưới mức này (nhưng không âm) là tam giác bị ép (`MESH_COLLAPSE`).
pub const COLLAPSE_RATIO: f64 = 0.1;
/// Khung có ảnh ngắn hơn mức này (pixel) là suy biến.
pub const DEGENERATE_PX: f64 = 0.5;
/// Trọng số coi là "cứng" (một khung chi phối hoàn toàn) khi đo rung nét.
pub const RIGID_WEIGHT: f64 = 0.999;

/// Phép affine 2D `p ↦ M p + t`, lưu dạng `[[m00, m01, t0], [m10, m11, t1]]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine2 {
    pub m: [[f64; 3]; 2],
}

impl Affine2 {
    pub const IDENTITY: Affine2 = Affine2 {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    };

    pub fn apply(&self, p: P2) -> P2 {
        let m = &self.m;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2],
        ]
    }

    /// Phần tuyến tính (không dời) áp lên vector.
    pub fn linear(&self, v: P2) -> P2 {
        let m = &self.m;
        [m[0][0] * v[0] + m[0][1] * v[1], m[1][0] * v[0] + m[1][1] * v[1]]
    }

    pub fn det(&self) -> f64 {
        self.m[0][0] * self.m[1][1] - self.m[0][1] * self.m[1][0]
    }

    pub fn inverse(&self) -> Option<Affine2> {
        let d = self.det();
        if !d.is_finite() || d.abs() < 1e-12 {
            return None;
        }
        let m = &self.m;
        let (a, b, c, e) = (m[1][1] / d, -m[0][1] / d, -m[1][0] / d, m[0][0] / d);
        Some(Affine2 {
            m: [
                [a, b, -(a * m[0][2] + b * m[1][2])],
                [c, e, -(c * m[0][2] + e * m[1][2])],
            ],
        })
    }

    /// Affine duy nhất đưa tam giác `src` sang `dst`; `None` nếu `src` suy biến.
    pub fn from_triangles(src: [P2; 3], dst: [P2; 3]) -> Option<Affine2> {
        let e1 = curve::sub(src[1], src[0]);
        let e2 = curve::sub(src[2], src[0]);
        let f1 = curve::sub(dst[1], dst[0]);
        let f2 = curve::sub(dst[2], dst[0]);
        let det = e1[0] * e2[1] - e2[0] * e1[1];
        if det.abs() < 1e-12 {
            return None;
        }
        // M · [e1 e2] = [f1 f2]  ⇒  M = [f1 f2] · [e1 e2]⁻¹.
        let inv = [[e2[1] / det, -e2[0] / det], [-e1[1] / det, e1[0] / det]];
        let m00 = f1[0] * inv[0][0] + f2[0] * inv[1][0];
        let m01 = f1[0] * inv[0][1] + f2[0] * inv[1][1];
        let m10 = f1[1] * inv[0][0] + f2[1] * inv[1][0];
        let m11 = f1[1] * inv[0][1] + f2[1] * inv[1][1];
        Some(Affine2 {
            m: [
                [m00, m01, dst[0][0] - m00 * src[0][0] - m01 * src[0][1]],
                [m10, m11, dst[0][1] - m10 * src[0][0] - m11 * src[0][1]],
            ],
        })
    }

    /// Affine bình phương tối thiểu từ `src` sang `dst` (≥ 3 điểm không thẳng hàng).
    pub fn fit(src: &[P2], dst: &[P2]) -> Option<Affine2> {
        let n = src.len().min(dst.len());
        if n < 3 {
            return None;
        }
        let mean = |pts: &[P2]| {
            let s = pts[..n].iter().fold([0.0, 0.0], |a, p| curve::add(a, *p));
            curve::scale(s, 1.0 / n as f64)
        };
        let (ms, md) = (mean(src), mean(dst));
        // Hiệp phương sai: S = Σ a aᵀ, C = Σ b aᵀ (a, b đã trừ tâm).
        let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
        let mut c = [[0.0; 2]; 2];
        for k in 0..n {
            let a = curve::sub(src[k], ms);
            let b = curve::sub(dst[k], md);
            sxx += a[0] * a[0];
            sxy += a[0] * a[1];
            syy += a[1] * a[1];
            for r in 0..2 {
                c[r][0] += b[r] * a[0];
                c[r][1] += b[r] * a[1];
            }
        }
        let det = sxx * syy - sxy * sxy;
        let scale = (sxx + syy).max(1e-300);
        if det.abs() <= 1e-12 * scale * scale {
            return None;
        }
        let inv = [[syy / det, -sxy / det], [-sxy / det, sxx / det]];
        let mut m = [[0.0; 3]; 2];
        for r in 0..2 {
            m[r][0] = c[r][0] * inv[0][0] + c[r][1] * inv[1][0];
            m[r][1] = c[r][0] * inv[0][1] + c[r][1] * inv[1][1];
            m[r][2] = md[r] - m[r][0] * ms[0] - m[r][1] * ms[1];
        }
        let out = Affine2 { m };
        out.m.iter().flatten().all(|v| v.is_finite()).then_some(out)
    }
}

impl Affine2 {
    /// Phép đồng dạng (xoay + co giãn đều + dời) bình phương tối thiểu từ `src` sang `dst`; dùng
    /// khi các điểm thẳng hàng (affine không xác định). `None` nếu mọi điểm trùng nhau.
    pub fn fit_similarity(src: &[P2], dst: &[P2]) -> Option<Affine2> {
        let n = src.len().min(dst.len());
        if n < 2 {
            return None;
        }
        let mean = |pts: &[P2]| {
            let s = pts[..n].iter().fold([0.0, 0.0], |a, p| curve::add(a, *p));
            curve::scale(s, 1.0 / n as f64)
        };
        let (ms, md) = (mean(src), mean(dst));
        let (mut re, mut im, mut norm) = (0.0, 0.0, 0.0);
        for k in 0..n {
            let a = curve::sub(src[k], ms);
            let b = curve::sub(dst[k], md);
            // conj(a)·b theo số phức.
            re += a[0] * b[0] + a[1] * b[1];
            im += a[0] * b[1] - a[1] * b[0];
            norm += a[0] * a[0] + a[1] * a[1];
        }
        if norm < 1e-18 {
            return None;
        }
        let (c, s) = (re / norm, im / norm);
        Some(Affine2 {
            m: [
                [c, -s, md[0] - c * ms[0] + s * ms[1]],
                [s, c, md[1] - s * ms[0] - c * ms[1]],
            ],
        })
    }
}

fn j(u: P2) -> P2 {
    [-u[1], u[0]]
}

fn unit(v: P2) -> Option<P2> {
    let l = curve::len(v);
    (l > 1e-12).then(|| curve::scale(v, 1.0 / l))
}

/// Affine của một khung xương 2D: `o ↦ big_o`, trục canvas `o → x` thành hướng ảnh `big_u` với tỷ
/// lệ dọc `along`, pháp tuyến với tỷ lệ `perp` (đổi chiều khi `mirrored`).
pub fn frame_affine(o: P2, x: P2, big_o: P2, big_u: P2, along: f64, perp: f64, mirrored: bool) -> Option<Affine2> {
    let u = unit(curve::sub(x, o))?;
    let big_u = unit(big_u)?;
    let n = j(u);
    let m = if mirrored { -1.0 } else { 1.0 };
    let big_n = curve::scale(j(big_u), m);
    // M = a U uᵀ + s N nᵀ.
    let mm = [
        [
            along * big_u[0] * u[0] + perp * big_n[0] * n[0],
            along * big_u[0] * u[1] + perp * big_n[0] * n[1],
        ],
        [
            along * big_u[1] * u[0] + perp * big_n[1] * n[0],
            along * big_u[1] * u[1] + perp * big_n[1] * n[1],
        ],
    ];
    Some(Affine2 {
        m: [
            [mm[0][0], mm[0][1], big_o[0] - mm[0][0] * o[0] - mm[0][1] * o[1]],
            [mm[1][0], mm[1][1], big_o[1] - mm[1][0] * o[0] - mm[1][1] * o[1]],
        ],
    })
}

/// Pixel trên một mét (theo phương đứng ảnh) ở độ sâu `depth` của camera (đã co về ảnh đầu ra).
pub fn px_per_m_at(camera: &CameraView, depth: Option<f64>) -> Option<f64> {
    match camera.projection {
        Projection::Orthographic { height, .. } => {
            (height > 0.0).then(|| camera.image.height as f64 / height)
        }
        Projection::Perspective { fy, .. } => depth.filter(|d| *d > 0.0).map(|d| fy / d),
    }
}

/// Ảnh của một mốc tranh trong khung: `(pixel, độ sâu, pixel/mét)`. Diễn viên: khớp (`bone`) hoặc
/// socket; đạo cụ: socket, `@center`, `@corner<i>`.
pub fn image_point(frame: &ShotFrame, entity: &str, lm: &Landmark) -> Option<(P2, Option<f64>, Option<f64>)> {
    if let Some(a) = frame.actor(entity) {
        if let Some(b) = lm.bone.as_ref().and_then(|b| a.bones.get(b)) {
            return Some((b.at.px?, b.at.depth, b.screen.map(|s| s.px_per_m)));
        }
        let s = lm.socket.as_ref().and_then(|s| a.sockets.get(s))?;
        let ppm = a.bones.get(&s.bone).and_then(|b| b.screen).map(|s| s.px_per_m);
        return Some((s.at.px?, s.at.depth, ppm));
    }
    let p = frame.prop(entity)?;
    let socket = lm.socket.as_deref()?;
    let at = if socket == PROP_CENTER_LANDMARK {
        p.center
    } else if let Some(i) = socket.strip_prefix("@corner") {
        *p.corners.get(i.parse::<usize>().ok()?)?
    } else {
        *p.sockets.get(socket)?
    };
    Some((at.px?, at.depth, px_per_m_at(&frame.camera, at.depth)))
}

/// Trọng số `k(θ)` của hình bù: dốc tuyến tính `[a0, a1]`, đầy ở `a1` và giữ 1 sau đó.
pub fn corrective_weight(c: &DrawingCorrective, theta: f64) -> f64 {
    let [a0, a1] = c.angle_deg;
    if a1 > a0 {
        ((theta - a0) / (a1 - a0)).clamp(0.0, 1.0)
    } else if theta >= a0 {
        1.0
    } else {
        0.0
    }
}

/// Một khung xương 2D đã đặt vào ảnh.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameMap {
    pub bone: String,
    pub origin: String,
    pub axis: String,
    pub affine: Affine2,
    /// `a`: tỷ lệ dọc trục (pixel ảnh / pixel canvas).
    pub along: f64,
    /// `s`: tỷ lệ ngang.
    pub perp: f64,
    /// `ρ = a/s`.
    pub stretch: f64,
    /// Độ dài ảnh của khung (pixel).
    pub image_len: f64,
    /// Ảnh của `origin`/`axis` suy biến (dùng hướng của khung trước).
    pub degenerate: bool,
    pub canvas_o: P2,
    pub canvas_x: P2,
    pub image_o: P2,
    pub image_u: P2,
    pub depth_o: Option<f64>,
    pub depth_x: Option<f64>,
}

impl FrameMap {
    /// Độ sâu camera tại điểm canvas `p` (nội suy dọc khung).
    pub fn depth_at(&self, p: P2) -> Option<f64> {
        match (self.depth_o, self.depth_x) {
            (Some(a), Some(b)) => {
                let ax = curve::sub(self.canvas_x, self.canvas_o);
                let t = (curve::dot(curve::sub(p, self.canvas_o), ax) / curve::dot(ax, ax)).clamp(0.0, 1.0);
                Some(a + (b - a) * t)
            }
            (a, b) => a.or(b),
        }
    }
}

/// Tư thế của một tranh trong một khung.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingPose {
    /// `id@version` của tranh.
    pub drawing: String,
    pub frames: Vec<FrameMap>,
    pub mirrored: bool,
    /// `+1`, hoặc `−1` khi hình bị lật (gương): nhân vào tỷ lệ diện tích trước khi kiểm lật.
    pub orientation: f64,
    /// `(chỉ số hình bù, k(θ))` của các hình bù đang có trọng số > 0.
    pub correctives: Vec<(usize, f64)>,
    pub width_scale: f64,
    /// Tranh của đạo cụ (một affine cứng).
    pub rigid_prop: bool,
}

fn pose_issue(d: &Drawing, message: impl Into<String>) -> Issue {
    Issue::block(codes::PROJECTION_FAILED, message).id(d.doc_ref().to_string())
}

/// Đặt tranh `d` của thực thể `entity` vào khung `frame`. `prev` là tư thế của cùng tranh ở khung
/// trước trong shot (cho khung suy biến). `active` là danh sách hình bù được phép áp (theo kế
/// hoạch chọn tranh, `RegionChoice.correctives`); `None` = mọi hình bù có `k(θ) > 0`.
#[allow(clippy::too_many_arguments)]
pub fn pose_drawing(
    lib: &Library,
    take: &Take,
    frame: &ShotFrame,
    entity: &str,
    d: &Drawing,
    mirrored: bool,
    prev: Option<&DrawingPose>,
    active: Option<&[String]>,
) -> Result<DrawingPose, Issue> {
    let landmark = |id: &str| {
        d.landmark(id)
            .ok_or_else(|| pose_issue(d, format!("Khung xương 2D trỏ tới mốc không có: {id}")))
    };
    let mut correctives = Vec::new();
    let mut width_scale = 1.0;
    if let Some(actor) = frame.actor(entity) {
        let c = lib.character_of(take, entity).ok_or_else(|| {
            pose_issue(d, format!("Không tìm thấy nhân vật của diễn viên {entity}"))
        })?;
        let h = c.height;
        let ref_h = d.reference_height_px.max(1e-9);
        let angles = super::select::joint_angles(c, actor);
        let mut frames = Vec::new();
        for f in &d.frames {
            let (lo, lx) = (landmark(&f.origin)?, landmark(&f.axis)?);
            let (Some((big_o, depth_o, ppm)), Some((big_x, depth_x, _))) =
                (image_point(frame, entity, lo), image_point(frame, entity, lx))
            else {
                return Err(pose_issue(d, format!("Mốc {}/{} không chiếu được", f.origin, f.axis)));
            };
            let ppm = ppm.or_else(|| actor.height_px.map(|hp| hp / h)).unwrap_or(1.0);
            let perp = ppm * h / ref_h;
            let canvas_len = curve::dist(lo.position, lx.position);
            if canvas_len < 1e-9 {
                return Err(pose_issue(d, format!("Khung {} suy biến trên canvas", f.bone)));
            }
            let image_len = curve::dist(big_o, big_x);
            let degenerate = image_len < DEGENERATE_PX;
            let big_u = if degenerate {
                prev.and_then(|p| p.frames.iter().find(|m| m.bone == f.bone))
                    .map(|m| m.image_u)
                    .or_else(|| unit(curve::sub(lx.position, lo.position)))
                    .unwrap_or([0.0, 1.0])
            } else {
                curve::scale(curve::sub(big_x, big_o), 1.0 / image_len)
            };
            let along = image_len / canvas_len;
            let affine = frame_affine(lo.position, lx.position, big_o, big_u, along, perp, mirrored)
                .ok_or_else(|| {
                    pose_issue(d, format!("Không dựng được affine của khung {}", f.bone))
                })?;
            frames.push(FrameMap {
                bone: f.bone.clone(),
                origin: f.origin.clone(),
                axis: f.axis.clone(),
                affine,
                along,
                perp,
                stretch: along / perp.max(1e-12),
                image_len,
                degenerate,
                canvas_o: lo.position,
                canvas_x: lx.position,
                image_o: big_o,
                image_u: big_u,
                depth_o,
                depth_x,
            });
        }
        for (i, c) in d.correctives.iter().enumerate() {
            if active.is_some_and(|a| !a.contains(&c.id)) {
                continue;
            }
            let Some(theta) = angles.get(&c.joint) else {
                continue;
            };
            let k = corrective_weight(c, *theta);
            if k > 0.0 && (!c.offsets.is_empty() || c.width_scale != 1.0) {
                correctives.push((i, k));
                width_scale *= 1.0 + k * (c.width_scale - 1.0);
            }
        }
        return Ok(DrawingPose {
            drawing: d.doc_ref().to_string(),
            frames,
            mirrored,
            orientation: if mirrored { -1.0 } else { 1.0 },
            correctives,
            width_scale,
            rigid_prop: false,
        });
    }
    if frame.prop(entity).is_none() {
        return Err(pose_issue(d, format!("Thực thể {entity} không có trong khung")));
    }
    // Đạo cụ: affine bình phương tối thiểu qua mọi mốc chiếu được.
    let mut src = Vec::new();
    let mut dst = Vec::new();
    let mut depths = BTreeMap::new();
    for l in &d.landmarks {
        if let Some((p, depth, _)) = image_point(frame, entity, l) {
            src.push(l.position);
            dst.push(p);
            depths.insert(l.id.clone(), depth);
        }
    }
    let affine = Affine2::fit(&src, &dst)
        .ok_or_else(|| pose_issue(d, "Không đủ mốc chiếu được để đặt tranh đạo cụ"))?;
    let orientation = if affine.det() < 0.0 { -1.0 } else { 1.0 };
    let mut frames = Vec::new();
    for f in &d.frames {
        let (lo, lx) = (landmark(&f.origin)?, landmark(&f.axis)?);
        let u = unit(curve::sub(lx.position, lo.position))
            .ok_or_else(|| pose_issue(d, format!("Khung {} suy biến trên canvas", f.bone)))?;
        let along = curve::len(affine.linear(u));
        let perp = curve::len(affine.linear(j(u)));
        let image_o = affine.apply(lo.position);
        let image_x = affine.apply(lx.position);
        frames.push(FrameMap {
            bone: f.bone.clone(),
            origin: f.origin.clone(),
            axis: f.axis.clone(),
            affine,
            along,
            perp,
            stretch: along / perp.max(1e-12),
            image_len: curve::dist(image_o, image_x),
            degenerate: false,
            canvas_o: lo.position,
            canvas_x: lx.position,
            image_o,
            image_u: unit(curve::sub(image_x, image_o)).unwrap_or([1.0, 0.0]),
            depth_o: depths.get(&f.origin).copied().flatten(),
            depth_x: depths.get(&f.axis).copied().flatten(),
        });
    }
    Ok(DrawingPose {
        drawing: d.doc_ref().to_string(),
        frames,
        mirrored,
        orientation,
        correctives,
        width_scale,
        rigid_prop: true,
    })
}

/// Dữ liệu dựng sẵn của một tranh (không đổi giữa các khung): gắn lưới, bề rộng mẫu nét, trọng số
/// theo chỉ số khung, độ dời của hình bù, tam giác thấy được.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub binding: MeshBinding,
    /// Bề rộng (canvas) của từng mẫu, cùng thứ tự với `binding.strokes`.
    pub widths: Vec<Vec<f64>>,
    /// `(chỉ số khung, trọng số)` của từng đỉnh lưới.
    pub vertex_weights: Vec<Vec<(usize, f64)>>,
    /// `(chỉ số khung, trọng số)` của từng mốc, cùng thứ tự `binding.landmarks`.
    pub landmark_weights: Vec<Vec<(usize, f64)>>,
    /// Tam giác thấy được (có điểm ảnh); mặc định mọi tam giác.
    pub visible: Vec<bool>,
}

/// Dựng [`Prepared`] cho tranh có lưới và khung xương 2D.
pub fn prepare(d: &Drawing) -> Result<Prepared, Vec<Issue>> {
    let binding = mesh::bind(d)?;
    let doc = d.doc_ref().to_string();
    let mesh = d.mesh.as_ref().ok_or_else(|| {
        vec![Issue::block(codes::STROKE_OUTSIDE_MESH, "Tranh chưa có lưới").id(doc.clone())]
    })?;
    let frame_of = |bone: &str| d.frames.iter().position(|f| f.bone == bone);
    let map_weights = |w: &[crate::model::BoneWeight]| -> Result<Vec<(usize, f64)>, Issue> {
        w.iter()
            .map(|b| {
                frame_of(&b.bone).map(|i| (i, b.weight)).ok_or_else(|| {
                    Issue::block(codes::BAD_REFERENCE, "Trọng số lưới trỏ tới khung không có")
                        .ids([doc.clone(), b.bone.clone()])
                })
            })
            .collect()
    };
    let mut vertex_weights = Vec::with_capacity(mesh.vertices.len());
    for v in &mesh.vertices {
        vertex_weights.push(map_weights(&v.weights).map_err(|e| vec![e])?);
    }
    let step = mesh::sample_step(d);
    let mut widths = Vec::new();
    for (id, pts) in &binding.strokes {
        let s = d.stroke(id).ok_or_else(|| {
            vec![Issue::block(codes::BAD_REFERENCE, "Nét đã gắn không còn trong tranh").ids([doc.clone(), id.clone()])]
        })?;
        let w = curve::sample_stroke(s, step).widths;
        if w.len() != pts.len() {
            return Err(vec![Issue::block(codes::BAD_VALUE, "Số mẫu nét lệch số mẫu đã gắn")
                .ids([doc.clone(), id.clone()])]);
        }
        widths.push(w);
    }
    let mut landmark_weights = Vec::new();
    for (id, _) in &binding.landmarks {
        let p = d.landmark(id).map(|l| l.position).unwrap_or([0.0, 0.0]);
        let w = mesh::frame_weights(d, p).map_err(|e| vec![e])?;
        landmark_weights.push(map_weights(&w).map_err(|e| vec![e])?);
    }
    Ok(Prepared {
        binding,
        widths,
        vertex_weights,
        landmark_weights,
        visible: vec![true; mesh.triangles.len()],
    })
}

/// Nét sau biến dạng.
#[derive(Debug, Clone, PartialEq)]
pub struct DeformedStroke {
    pub id: String,
    pub layer: String,
    pub role: StrokeRole,
    pub class: Option<String>,
    pub closed: bool,
    pub points: Vec<P2>,
    /// Bề rộng ở độ phân giải xuất (pixel).
    pub widths: Vec<f64>,
    /// Mẫu nằm trọn trong vùng một khung chi phối (trọng số ≥ 0,999): dùng đo rung.
    pub rigid: Vec<bool>,
    /// Khung chi phối của mẫu.
    pub frame_of: Vec<usize>,
}

/// Tranh sau biến dạng.
#[derive(Debug, Clone, PartialEq)]
pub struct DeformedDrawing {
    pub vertices: Vec<P2>,
    /// Độ sâu camera (mét) của đỉnh; `NaN` khi không biết.
    pub depths: Vec<f64>,
    /// Mốc theo LBS giải tích (khung xương 2D, cộng độ dời mốc của hình bù): dùng làm cấu trúc
    /// (dải khớp, trục chi). KHÔNG dùng để đo mốc trên hình: mốc khung khớp đích theo cách dựng.
    pub landmarks: BTreeMap<String, P2>,
    /// Mốc đo trên lưới đã biến dạng: nội suy trọng tâm trong tam giác nghỉ chứa mốc
    /// (`MeshBinding.landmarks`) với các đỉnh đã biến dạng — đúng chỗ điểm ảnh của tranh nằm.
    /// Đây là đại lượng của phép kiểm `IMAGE_ANCHOR`.
    pub mesh_landmarks: BTreeMap<String, P2>,
    pub strokes: Vec<DeformedStroke>,
    /// `area'/area · orientation` của từng tam giác.
    pub area_ratio: Vec<f64>,
    pub orientation: f64,
}

fn offset_target(target: &str) -> Option<usize> {
    target.strip_prefix("vertex:")?.parse().ok()
}

fn blend(pose: &DrawingPose, weights: &[(usize, f64)], p: P2) -> P2 {
    let mut out = [0.0, 0.0];
    for (i, w) in weights {
        if let Some(f) = pose.frames.get(*i) {
            out = curve::add(out, curve::scale(f.affine.apply(p), *w));
        }
    }
    out
}

/// Biến dạng tranh theo tư thế.
pub fn deform(d: &Drawing, prep: &Prepared, pose: &DrawingPose) -> DeformedDrawing {
    let empty = crate::model::DeformMesh {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    let mesh = d.mesh.as_ref().unwrap_or(&empty);
    let mut rest: Vec<P2> = mesh.vertices.iter().map(|v| v.rest).collect();
    let mut lm_offset: BTreeMap<&str, P2> = BTreeMap::new();
    for (ci, k) in &pose.correctives {
        let Some(c) = d.correctives.get(*ci) else {
            continue;
        };
        for o in &c.offsets {
            let delta = curve::scale(o.delta, *k);
            match offset_target(&o.target) {
                Some(i) if i < rest.len() => rest[i] = curve::add(rest[i], delta),
                Some(_) => {}
                None => {
                    let e = lm_offset.entry(o.target.as_str()).or_insert([0.0, 0.0]);
                    *e = curve::add(*e, delta);
                }
            }
        }
    }
    let mut vertices = Vec::with_capacity(rest.len());
    let mut depths = Vec::with_capacity(rest.len());
    for (i, p) in rest.iter().enumerate() {
        let w = prep.vertex_weights.get(i).map(Vec::as_slice).unwrap_or(&[]);
        vertices.push(blend(pose, w, *p));
        let mut z = 0.0;
        let mut known = true;
        for (fi, wi) in w {
            match pose.frames.get(*fi).and_then(|f| f.depth_at(*p)) {
                Some(dz) => z += wi * dz,
                None => known = false,
            }
        }
        depths.push(if known && !w.is_empty() { z } else { f64::NAN });
    }
    let dominant = |v: usize| -> (usize, f64) {
        prep.vertex_weights
            .get(v)
            .and_then(|w| w.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))))
            .unwrap_or((0, 0.0))
    };
    let perp_of = |v: usize| -> f64 {
        prep.vertex_weights
            .get(v)
            .map(|w| {
                w.iter()
                    .map(|(i, wi)| wi * pose.frames.get(*i).map_or(1.0, |f| f.perp))
                    .sum()
            })
            .unwrap_or(1.0)
    };
    let at = |mp: &MeshPoint| -> (P2, f64, bool, usize) {
        let (t, bary) = mp;
        let tri = mesh.triangles[*t as usize];
        let mut p = [0.0, 0.0];
        let mut perp = 0.0;
        let mut frame_w: BTreeMap<usize, f64> = BTreeMap::new();
        let mut rigid = true;
        let mut first: Option<usize> = None;
        for k in 0..3 {
            let v = tri[k] as usize;
            p = curve::add(p, curve::scale(vertices[v], bary[k]));
            perp += bary[k] * perp_of(v);
            let (fi, w) = dominant(v);
            if w < RIGID_WEIGHT || first.is_some_and(|f| f != fi) {
                rigid = false;
            }
            first.get_or_insert(fi);
            for (i, wi) in prep.vertex_weights.get(v).map(Vec::as_slice).unwrap_or(&[]) {
                *frame_w.entry(*i).or_insert(0.0) += bary[k] * wi;
            }
        }
        let dom = frame_w
            .iter()
            .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
            .map_or(0, |(i, _)| *i);
        (p, perp, rigid, dom)
    };
    let mut strokes = Vec::with_capacity(prep.binding.strokes.len());
    for (si, (id, pts)) in prep.binding.strokes.iter().enumerate() {
        let Some(s) = d.stroke(id) else {
            continue;
        };
        let mut points = Vec::with_capacity(pts.len());
        let mut widths = Vec::with_capacity(pts.len());
        let mut rigid = Vec::with_capacity(pts.len());
        let mut frame_of = Vec::with_capacity(pts.len());
        for (k, mp) in pts.iter().enumerate() {
            let (p, perp, r, dom) = at(mp);
            points.push(p);
            let w0 = prep.widths.get(si).and_then(|w| w.get(k)).copied().unwrap_or(1.0);
            widths.push(w0 * perp * pose.width_scale);
            rigid.push(r);
            frame_of.push(dom);
        }
        strokes.push(DeformedStroke {
            id: id.clone(),
            layer: s.layer.clone(),
            role: s.role,
            class: s.class.clone(),
            closed: s.closed,
            points,
            widths,
            rigid,
            frame_of,
        });
    }
    let mut landmarks = BTreeMap::new();
    let mut mesh_landmarks = BTreeMap::new();
    for (li, (id, mp)) in prep.binding.landmarks.iter().enumerate() {
        let Some(l) = d.landmark(id) else {
            continue;
        };
        let p = curve::add(l.position, lm_offset.get(id.as_str()).copied().unwrap_or([0.0, 0.0]));
        let w = prep.landmark_weights.get(li).map(Vec::as_slice).unwrap_or(&[]);
        landmarks.insert(id.clone(), blend(pose, w, p));
        mesh_landmarks.insert(id.clone(), at(mp).0);
    }
    let mut area_ratio = Vec::with_capacity(mesh.triangles.len());
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| i as usize);
        let r0 = signed_area2(mesh.vertices[a].rest, mesh.vertices[b].rest, mesh.vertices[c].rest);
        let r1 = signed_area2(vertices[a], vertices[b], vertices[c]);
        area_ratio.push(if r0.abs() > 1e-12 {
            r1 / r0 * pose.orientation
        } else {
            1.0
        });
    }
    DeformedDrawing {
        vertices,
        depths,
        landmarks,
        mesh_landmarks,
        strokes,
        area_ratio,
        orientation: pose.orientation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_map_hits_origin_and_axis_exactly() {
        let (o, x) = ([10.0, 20.0], [10.0, 80.0]);
        let (big_o, big_x) = ([300.25, 140.5], [352.0, 171.75]);
        let len = curve::dist(big_o, big_x);
        let u = curve::scale(curve::sub(big_x, big_o), 1.0 / len);
        let a = frame_affine(o, x, big_o, u, len / 60.0, 0.73, false).unwrap();
        assert!(curve::dist(a.apply(o), big_o) < 1e-12);
        assert!(curve::dist(a.apply(x), big_x) < 1e-12);
        // Pháp tuyến giữ chiều J (không lật) và co theo `perp`.
        // Canvas: u = (0, 1), n = J(u) = (−1, 0) ↦ 0,73·J(U).
        let side = a.linear([-1.0, 0.0]);
        assert!(curve::dist(side, curve::scale(j(u), 0.73)) < 1e-12);
        let m = frame_affine(o, x, big_o, u, len / 60.0, 0.73, true).unwrap();
        assert!(a.det() * m.det() < 0.0, "gương đổi dấu định thức");
        assert!(curve::dist(m.apply(x), big_x) < 1e-12);
    }

    #[test]
    fn affine_fit_and_inverse_round_trip() {
        let t = Affine2 {
            m: [[0.8, -0.3, 12.0], [0.25, 1.1, -4.0]],
        };
        let src = [[0.0, 0.0], [10.0, 0.0], [0.0, 7.0], [5.0, 5.0], [-3.0, 2.0]];
        let dst: Vec<P2> = src.iter().map(|p| t.apply(*p)).collect();
        let f = Affine2::fit(&src, &dst).unwrap();
        for r in 0..2 {
            for c in 0..3 {
                assert!((f.m[r][c] - t.m[r][c]).abs() < 1e-9);
            }
        }
        let inv = t.inverse().unwrap();
        assert!(curve::dist(inv.apply(t.apply([3.0, -2.0])), [3.0, -2.0]) < 1e-12);
        let tri = Affine2::from_triangles([src[0], src[1], src[2]], [dst[0], dst[1], dst[2]]).unwrap();
        assert!(curve::dist(tri.apply(src[3]), dst[3]) < 1e-9);
        assert!(Affine2::fit(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]], &dst[..3]).is_none());
    }

    #[test]
    fn corrective_ramp_weights() {
        let c = DrawingCorrective {
            id: "c".into(),
            joint: "elbow.R".into(),
            angle_deg: [45.0, 95.0],
            offsets: vec![],
            width_scale: 1.5,
            replacement: None,
            approved: false,
        };
        assert_eq!(corrective_weight(&c, 10.0), 0.0);
        assert_eq!(corrective_weight(&c, 70.0), 0.5);
        assert_eq!(corrective_weight(&c, 95.0), 1.0);
        assert_eq!(corrective_weight(&c, 140.0), 1.0);
        let step = DrawingCorrective {
            angle_deg: [60.0, 60.0],
            ..c
        };
        assert_eq!(corrective_weight(&step, 59.0), 0.0);
        assert_eq!(corrective_weight(&step, 60.0), 1.0);
    }
}
