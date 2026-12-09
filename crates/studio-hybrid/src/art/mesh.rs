//! Lưới biến dạng của tranh: lưới ô vuông tự sinh, trọng số theo chuỗi khung xương 2D và gắn mẫu
//! nét/mốc vào tam giác của lưới nghỉ.
//!
//! - Lưới tự động: ô vuông cạnh `c` phủ hộp của (alpha ≥ 1 mọi lớp ∪ mọi nét ∪ mọi mốc) nới 2 ô;
//!   giữ ô có alpha > 0 hoặc có nét/mốc đi qua trong lân cận 1 ô ("vẽ dư", SPEC 438). Mỗi ô hai
//!   tam giác, đường chéo cố định ↘, thứ tự đỉnh cho diện tích dương (Y xuống). Đỉnh dùng chung;
//!   `uv = rest / canvas`; `region = Drawing.region`.
//! - Trọng số (SPEC 462 với khung 2D): khung có đoạn `[o_i, x_i]` gần điểm nhất nhận trọng số 1;
//!   trong dải khớp của mối nối `J` giữa hai khung liên tiếp (`axis` của khung này là `origin` của
//!   khung kia), bề rộng dải `b = 0,3·min(|x_i − o_i|, |x_j − o_j|)`, trọng số trộn
//!   `w_j = smoothstep((s + b)/(2b))`, `w_i = 1 − w_j`, với `s` là khoảng có dấu từ `J` dọc phân
//!   giác của hai trục. Ngoài dải, điểm mà điểm gần nhất trên đoạn của khung gần nhất chính là `J`
//!   (điểm nằm "quá đầu khớp", như góc ngoài của khuỷu đang gập) lấy theo phía của phân giác thay
//!   vì theo khoảng cách, để trọng số liên tục qua phân giác. Tổng luôn bằng 1, không âm.
//!
//!   M2 bước III đổi `0,15 → 0,3` và thêm luật phía phân giác: với `0,15` dải khớp hẹp hơn bề dày
//!   tay áo nên LBS lật tam giác ở mặt trong khuỷu từ khi gập ~45° trên ảnh, và tranh vẽ sẵn gập
//!   (125°) bị đứt trọng số ở góc ngoài khuỷu (`MESH_FLIP` trên T02 sạch).
use super::curve::{self, P2};
use super::png::Rgba8;
use crate::issue::{codes, Issue};
use crate::model::{BoneWeight, DeformMesh, Drawing, MeshVertex};

/// Tỷ lệ bề rộng dải khớp so với đoạn khung ngắn hơn.
pub const JOINT_BAND_RATIO: f64 = 0.3;
/// Dải khớp tối thiểu theo bề dày chi ở khớp: `b ≥ κ·r` (I1). Smoothstep dốc nhất `1,5/(2b)` nên
/// mép lõm cách khớp `r` gấp khi `tan(θ/2) > b/(1,5·r)`: chỉ tỷ lệ theo độ dài xương thì chi mập
/// (chibi, `r/b ≈ 1`) gấp từ ~65° gập trên ảnh (chẩn đoán T02 (d)).
pub const JOINT_BAND_RADIUS_K: f64 = 2.0;
/// Trần của dải khớp (phần đoạn khung ngắn hơn), để dải không phủ quá nửa xương.
pub const JOINT_BAND_MAX_RATIO: f64 = 0.5;

/// Dải khớp bị chặn theo khoảng cách tới khớp (I1): trong `JOINT_BAND_REACH[0]·b` trộn đầy đủ,
/// ngoài `JOINT_BAND_REACH[1]·b` về trọng số cứng của khung gần nhất, giữa hai mức chuyển
/// smoothstep. Dải song song `|s| < b` không chặn thì ở tranh vẽ sẵn gập sâu (phân giác gần vuông
/// góc cẳng tay) phủ gần hết cẳng tay, kéo cả mốc cổ tay theo trộn hai affine (chẩn đoán A2).
/// `b ≤ 0,5·L` nên `2b ≤ L`: mốc ở đầu kia của xương luôn ngoài dải.
pub const JOINT_BAND_REACH: [f64; 2] = [1.2, 2.0];

/// Bề rộng dải khớp `b` từ độ dài hai khung kề và bề dày chi `r` ở khớp (nếu đo được):
/// `min(max(0,3·L, κ·r), 0,5·L)`, `L` là đoạn ngắn hơn.
pub fn joint_band(li: f64, lj: f64, r: Option<f64>) -> f64 {
    let l = li.min(lj);
    let base = JOINT_BAND_RATIO * l;
    match r {
        Some(r) if r.is_finite() && r > 0.0 => base.max(JOINT_BAND_RADIUS_K * r).min(JOINT_BAND_MAX_RATIO * l),
        _ => base,
    }
}

/// Bề dày chi ở mốc `p` của tranh: khoảng từ `p` tới mẫu nét ngoài gần nhất (`None` khi tranh
/// không có nét ngoài).
pub fn limb_radius(d: &Drawing, p: P2) -> Option<f64> {
    let step = sample_step(d);
    let r = d
        .strokes
        .iter()
        .filter(|s| s.role == crate::model::StrokeRole::Outer)
        .flat_map(|s| curve::sample_stroke(s, step).points)
        .map(|q| curve::dist(q, p))
        .fold(f64::INFINITY, f64::min);
    r.is_finite().then_some(r)
}

struct FrameSeg {
    bone: String,
    origin_id: String,
    axis_id: String,
    o: P2,
    x: P2,
    /// Bề dày chi ở mốc trục (khớp nối sang khung sau), xem [`limb_radius`].
    axis_r: Option<f64>,
}

fn frame_segments(d: &Drawing) -> Result<Vec<FrameSeg>, Issue> {
    let doc = d.doc_ref().to_string();
    if d.frames.is_empty() {
        return Err(Issue::block(
            codes::BAD_VALUE,
            "Tranh chưa khai báo khung xương 2D (frames) nên không dựng được trọng số lưới",
        )
        .ids([doc, "frames".to_string()]));
    }
    let mut out = Vec::new();
    for f in &d.frames {
        let (Some(o), Some(x)) = (d.landmark(&f.origin), d.landmark(&f.axis)) else {
            // ids nêu đúng mốc thiếu (review M2), không chỉ tên khung.
            let missing: Vec<String> = [&f.origin, &f.axis]
                .into_iter()
                .filter(|m| d.landmark(m).is_none())
                .cloned()
                .collect();
            return Err(Issue::block(
                codes::BAD_REFERENCE,
                "Khung xương 2D trỏ tới mốc không có trong tranh",
            )
            .ids([doc, f.bone.clone()].into_iter().chain(missing))
            .evidence(format!("origin={} axis={}", f.origin, f.axis)));
        };
        if curve::dist(o.position, x.position) < 1e-6 {
            return Err(Issue::block(
                codes::BAD_VALUE,
                "Khung xương 2D suy biến: mốc gốc trùng mốc trục trên canvas",
            )
            .ids([doc, f.bone.clone()]));
        }
        out.push(FrameSeg {
            bone: f.bone.clone(),
            origin_id: f.origin.clone(),
            axis_id: f.axis.clone(),
            o: o.position,
            x: x.position,
            axis_r: limb_radius(d, x.position),
        });
    }
    Ok(out)
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn weights_with(frames: &[FrameSeg], p: P2) -> Vec<BoneWeight> {
    // (khoảng cách, chỉ số, tham số chiếu đã kẹp).
    let mut best = (f64::INFINITY, 0usize, 0.0);
    for (i, f) in frames.iter().enumerate() {
        let ax = curve::sub(f.x, f.o);
        let t = (curve::dot(curve::sub(p, f.o), ax) / curve::dot(ax, ax)).clamp(0.0, 1.0);
        let q = curve::add(f.o, curve::scale(ax, t));
        let d = curve::dist(p, q);
        if d < best.0 {
            best = (d, i, t);
        }
    }
    let star = best.1;
    let star_t = best.2;
    // Dải khớp: các cặp khung liên tiếp có chứa khung gần nhất.
    let mut blend: Option<(f64, usize, usize, f64)> = None;
    let mut side: Option<usize> = None;
    for (i, fi) in frames.iter().enumerate() {
        for (j, fj) in frames.iter().enumerate() {
            if i == j || fi.axis_id != fj.origin_id || (star != i && star != j) {
                continue;
            }
            let joint = fi.x;
            let (li, lj) = (curve::dist(fi.x, fi.o), curve::dist(fj.x, fj.o));
            let b = joint_band(li, lj, fi.axis_r);
            let ui = curve::scale(curve::sub(fi.x, fi.o), 1.0 / li);
            let uj = curve::scale(curve::sub(fj.x, fj.o), 1.0 / lj);
            let bis = curve::add(ui, uj);
            let dir = if curve::len(bis) > 1e-6 {
                curve::scale(bis, 1.0 / curve::len(bis))
            } else {
                uj
            };
            let s = curve::dot(curve::sub(p, joint), dir);
            let reach = curve::dist(p, joint) / b;
            if s.abs() < b
                && reach < JOINT_BAND_REACH[1]
                && blend.is_none_or(|(bs, ..)| s.abs() < bs.abs())
            {
                blend = Some((s, i, j, b));
            }
            // Quá đầu khớp của khung gần nhất: lấy theo phía phân giác.
            let past_joint = (star == i && star_t >= 1.0) || (star == j && star_t <= 0.0);
            if s.abs() >= b && past_joint && side.is_none() {
                side = Some(if s > 0.0 { j } else { i });
            }
        }
    }
    if blend.is_none() {
        if let Some(k) = side {
            return vec![BoneWeight {
                bone: frames[k].bone.clone(),
                weight: 1.0,
            }];
        }
    }
    match blend {
        Some((s, i, j, b)) => {
            let mut wj = smoothstep((s + b) / (2.0 * b));
            // Chặn theo khoảng cách tới khớp: về trọng số cứng của khung gần nhất.
            let joint = frames[i].x;
            let reach = curve::dist(p, joint) / b;
            let keep = 1.0
                - smoothstep((reach - JOINT_BAND_REACH[0]) / (JOINT_BAND_REACH[1] - JOINT_BAND_REACH[0]));
            let hard = if star == j { 1.0 } else { 0.0 };
            wj = hard + (wj - hard) * keep;
            let wi = 1.0 - wj;
            let mut out = Vec::new();
            if frames[i].bone == frames[j].bone {
                out.push(BoneWeight {
                    bone: frames[i].bone.clone(),
                    weight: 1.0,
                });
                return out;
            }
            for (k, w) in [(i, wi), (j, wj)] {
                if w > 0.0 {
                    out.push(BoneWeight {
                        bone: frames[k].bone.clone(),
                        weight: w,
                    });
                }
            }
            out
        }
        None => vec![BoneWeight {
            bone: frames[star].bone.clone(),
            weight: 1.0,
        }],
    }
}

/// Trọng số của điểm `p` (canvas) theo chuỗi khung của tranh.
pub fn frame_weights(d: &Drawing, p: [f64; 2]) -> Result<Vec<BoneWeight>, Issue> {
    Ok(weights_with(&frame_segments(d)?, p))
}

/// Bước lấy mẫu nét để gắn lưới (pixel canvas).
pub fn sample_step(d: &Drawing) -> f64 {
    let w = d
        .strokes
        .iter()
        .flat_map(|s| s.points.iter().map(|p| p.width))
        .fold(f64::INFINITY, f64::min);
    if w.is_finite() {
        (w / 2.0).max(0.5)
    } else {
        2.0
    }
}

/// Lưới ô vuông tự động. `layers` là ảnh của mọi lớp (ID, ảnh), cùng kích thước canvas.
pub fn auto_mesh(d: &Drawing, layers: &[(&str, &Rgba8)], cell: f64) -> Result<DeformMesh, Issue> {
    let doc = d.doc_ref().to_string();
    if !(cell >= 2.0 && cell <= 256.0) {
        return Err(Issue::block(
            codes::BAD_VALUE,
            "Cạnh ô của lưới tự động phải trong [2, 256] pixel",
        )
        .ids([doc, "mesh.cellPx".to_string()])
        .evidence(format!("cellPx={cell}")));
    }
    let frames = frame_segments(d)?;
    // Hộp phủ: alpha ≥ 1 mọi lớp, mọi mẫu nét (kèm nửa bề rộng), mọi mốc.
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut grow = |x: f64, y: f64, r: f64| {
        x0 = x0.min(x - r);
        y0 = y0.min(y - r);
        x1 = x1.max(x + r);
        y1 = y1.max(y + r);
    };
    for (_, img) in layers {
        if let Some([a, b, c, e]) = super::png::alpha_bbox(img, 1) {
            grow(a as f64, b as f64, 0.0);
            grow(c as f64, e as f64, 0.0);
        }
    }
    let step = sample_step(d);
    let mut stroke_pts: Vec<(P2, f64)> = Vec::new();
    for s in &d.strokes {
        let m = curve::sample_stroke(s, step);
        for (p, w) in m.points.iter().zip(&m.widths) {
            grow(p[0], p[1], w / 2.0);
            stroke_pts.push((*p, w / 2.0));
        }
    }
    for l in &d.landmarks {
        grow(l.position[0], l.position[1], 0.0);
        stroke_pts.push((l.position, 0.0));
    }
    if !x0.is_finite() {
        return Err(Issue::block(
            codes::BAD_VALUE,
            "Tranh không có điểm ảnh, nét hay mốc nào để dựng lưới",
        )
        .id(doc));
    }
    let gx = ((x0 / cell).floor() - 2.0) * cell;
    let gy = ((y0 / cell).floor() - 2.0) * cell;
    let nx = (((x1 - gx) / cell).ceil() as usize) + 2;
    let ny = (((y1 - gy) / cell).ceil() as usize) + 2;
    if nx * ny > 4_000_000 {
        return Err(Issue::block(codes::BAD_VALUE, "Lưới tự động quá lớn; tăng cellPx").id(doc));
    }
    let mut occ = vec![false; nx * ny];
    let cell_of = |x: f64, y: f64| -> Option<(usize, usize)> {
        let i = ((x - gx) / cell).floor();
        let j = ((y - gy) / cell).floor();
        (i >= 0.0 && j >= 0.0 && (i as usize) < nx && (j as usize) < ny)
            .then_some((i as usize, j as usize))
    };
    for (_, img) in layers {
        for y in 0..img.height {
            for x in 0..img.width {
                if img.pixel(x, y)[3] > 0 {
                    if let Some((i, j)) = cell_of(x as f64 + 0.5, y as f64 + 0.5) {
                        occ[j * nx + i] = true;
                    }
                }
            }
        }
    }
    for (p, r) in &stroke_pts {
        for (dx, dy) in [(0.0, 0.0), (-r, 0.0), (*r, 0.0), (0.0, -r), (0.0, *r)] {
            if let Some((i, j)) = cell_of(p[0] + dx, p[1] + dy) {
                occ[j * nx + i] = true;
            }
        }
    }
    // Giãn 1 ô.
    let mut keep = vec![false; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            if !occ[j * nx + i] {
                continue;
            }
            for dj in -1i64..=1 {
                for di in -1i64..=1 {
                    let (a, b) = (i as i64 + di, j as i64 + dj);
                    if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny {
                        keep[b as usize * nx + a as usize] = true;
                    }
                }
            }
        }
    }
    let (cw, ch) = (d.canvas.width.max(1) as f64, d.canvas.height.max(1) as f64);
    let mut index = vec![u32::MAX; (nx + 1) * (ny + 1)];
    let mut vertices = Vec::new();
    let corner = |i: usize, j: usize| j * (nx + 1) + i;
    for j in 0..=ny {
        for i in 0..=nx {
            let used = [(i, j), (i.wrapping_sub(1), j), (i, j.wrapping_sub(1)), (i.wrapping_sub(1), j.wrapping_sub(1))]
                .iter()
                .any(|(a, b)| *a < nx && *b < ny && keep[b * nx + a]);
            if used {
                let rest = [gx + i as f64 * cell, gy + j as f64 * cell];
                index[corner(i, j)] = vertices.len() as u32;
                vertices.push(MeshVertex {
                    rest,
                    uv: [rest[0] / cw, rest[1] / ch],
                    region: d.region.clone(),
                    weights: weights_with(&frames, rest),
                });
            }
        }
    }
    let mut triangles = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            if !keep[j * nx + i] {
                continue;
            }
            let a = index[corner(i, j)];
            let b = index[corner(i + 1, j)];
            let c = index[corner(i + 1, j + 1)];
            let e = index[corner(i, j + 1)];
            triangles.push([a, b, c]);
            triangles.push([a, c, e]);
        }
    }
    Ok(DeformMesh {
        vertices,
        triangles,
    })
}

/// Vị trí trong lưới nghỉ: chỉ số tam giác và tọa độ trọng tâm.
pub type MeshPoint = (u32, [f64; 3]);

/// Mẫu nét và mốc đã gắn vào tam giác của lưới nghỉ (gắn một lần; ảnh của chúng là tổ hợp trọng
/// tâm của các đỉnh đã biến dạng, nên nét đi cùng lưới tô).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshBinding {
    /// `(ID nét, mẫu)` theo thứ tự nét của tranh.
    pub strokes: Vec<(String, Vec<MeshPoint>)>,
    /// `(ID mốc, vị trí)` theo thứ tự mốc của tranh.
    pub landmarks: Vec<(String, MeshPoint)>,
}

struct Locator<'a> {
    mesh: &'a DeformMesh,
    origin: P2,
    size: f64,
    nx: usize,
    ny: usize,
    buckets: Vec<Vec<u32>>,
}

impl<'a> Locator<'a> {
    fn new(mesh: &'a DeformMesh) -> Locator<'a> {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for v in &mesh.vertices {
            x0 = x0.min(v.rest[0]);
            y0 = y0.min(v.rest[1]);
            x1 = x1.max(v.rest[0]);
            y1 = y1.max(v.rest[1]);
        }
        if !x0.is_finite() {
            return Locator {
                mesh,
                origin: [0.0, 0.0],
                size: 1.0,
                nx: 0,
                ny: 0,
                buckets: Vec::new(),
            };
        }
        let side = (x1 - x0).max(y1 - y0).max(1.0);
        let size = side / 64.0;
        let nx = ((x1 - x0) / size).floor() as usize + 1;
        let ny = ((y1 - y0) / size).floor() as usize + 1;
        let mut buckets = vec![Vec::new(); nx * ny];
        for (t, tri) in mesh.triangles.iter().enumerate() {
            if tri.iter().any(|v| *v as usize >= mesh.vertices.len()) {
                continue;
            }
            let ps = tri.map(|v| mesh.vertices[v as usize].rest);
            let lo = |k: usize| ps.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            let hi = |k: usize| ps.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
            let (i0, i1) = (((lo(0) - x0) / size).floor() as usize, ((hi(0) - x0) / size).floor() as usize);
            let (j0, j1) = (((lo(1) - y0) / size).floor() as usize, ((hi(1) - y0) / size).floor() as usize);
            for j in j0..=j1.min(ny - 1) {
                for i in i0..=i1.min(nx - 1) {
                    buckets[j * nx + i].push(t as u32);
                }
            }
        }
        Locator {
            mesh,
            origin: [x0, y0],
            size,
            nx,
            ny,
            buckets,
        }
    }

    fn locate(&self, p: P2) -> Option<MeshPoint> {
        let i = ((p[0] - self.origin[0]) / self.size).floor();
        let j = ((p[1] - self.origin[1]) / self.size).floor();
        if i < 0.0 || j < 0.0 || i as usize >= self.nx || j as usize >= self.ny {
            return None;
        }
        for t in &self.buckets[j as usize * self.nx + i as usize] {
            let tri = self.mesh.triangles[*t as usize];
            let [a, b, c] = tri.map(|v| self.mesh.vertices[v as usize].rest);
            let area = crate::model::signed_area2(a, b, c);
            if area == 0.0 {
                continue;
            }
            let l0 = crate::model::signed_area2(p, b, c) / area;
            let l1 = crate::model::signed_area2(a, p, c) / area;
            let l2 = 1.0 - l0 - l1;
            let eps = -1e-9;
            if l0 >= eps && l1 >= eps && l2 >= eps {
                return Some((*t, [l0, l1, l2]));
            }
        }
        None
    }
}

/// Gắn mọi mẫu nét và mọi mốc vào lưới nghỉ. Điểm nằm ngoài mọi tam giác cho
/// `STROKE_OUTSIDE_MESH` (một lỗi cho mỗi nét hoặc mốc, kèm điểm đầu tiên ra ngoài).
pub fn bind(d: &Drawing) -> Result<MeshBinding, Vec<Issue>> {
    let doc = d.doc_ref().to_string();
    let Some(mesh) = &d.mesh else {
        return Err(vec![Issue::block(
            codes::STROKE_OUTSIDE_MESH,
            "Tranh chưa có lưới nên nét và mốc không gắn được",
        )
        .ids([doc, "mesh".to_string()])]);
    };
    let loc = Locator::new(mesh);
    let mut issues = Vec::new();
    let outside = |what: &str, id: &str, p: P2| {
        Issue::block(
            codes::STROKE_OUTSIDE_MESH,
            format!("{what} nằm ngoài mọi tam giác của lưới nghỉ"),
        )
        .ids([doc.clone(), id.to_string()])
        .evidence(format!("point=[{}, {}]", p[0], p[1]))
    };
    let step = sample_step(d);
    let mut strokes = Vec::new();
    for s in &d.strokes {
        let m = curve::sample_stroke(s, step);
        let mut pts = Vec::with_capacity(m.points.len());
        let mut failed = None;
        for p in &m.points {
            match loc.locate(*p) {
                Some(mp) => pts.push(mp),
                None => {
                    failed.get_or_insert(*p);
                }
            }
        }
        match failed {
            Some(p) => issues.push(outside("Mẫu nét", &s.id, p)),
            None => strokes.push((s.id.clone(), pts)),
        }
    }
    let mut landmarks = Vec::new();
    for l in &d.landmarks {
        match loc.locate(l.position) {
            Some(mp) => landmarks.push((l.id.clone(), mp)),
            None => issues.push(outside("Mốc", &l.id, l.position)),
        }
    }
    if issues.is_empty() {
        Ok(MeshBinding { strokes, landmarks })
    } else {
        Err(issues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Approval, DrawingDomain, DrawingFrame, ImageSize, Landmark, MirrorPolicy, Stroke,
        StrokePoint, StrokeRole,
    };

    fn drawing() -> (Drawing, Rgba8) {
        let mark = |id: &str, x: f64, y: f64| Landmark {
            id: id.into(),
            position: [x, y],
            bone: Some(id.into()),
            socket: None,
        };
        let frame = |b: &str, o: &str, a: &str| DrawingFrame {
            bone: b.into(),
            origin: o.into(),
            axis: a.into(),
        };
        let mut img = Rgba8::transparent(80, 160);
        crate::art::raster::fill_polygon(
            &mut img,
            &[[30.0, 20.0], [50.0, 20.0], [50.0, 140.0], [30.0, 140.0]],
            [10, 10, 10],
        );
        let p = |x: f64, y: f64| StrokePoint {
            position: [x, y],
            width: 3.0,
            handle_in: None,
            handle_out: None,
        };
        let d = Drawing {
            id: "arm".into(),
            version: 1,
            owner: crate::ids::DocRef::new("lan", 1),
            view: "v".into(),
            region: "arm.R".into(),
            asset: crate::ids::DocRef::new("a", 1),
            style: crate::ids::DocRef::new("s", 1),
            canvas: ImageSize {
                width: 80,
                height: 160,
            },
            reference_height_px: 800.0,
            layers: vec![],
            strokes: vec![Stroke {
                id: "edge".into(),
                layer: "l".into(),
                role: StrokeRole::Outer,
                points: vec![p(30.0, 20.0), p(30.0, 140.0)],
                closed: false,
                open_ends: vec![],
                corners: vec![],
                anchors: vec![],
                class: None,
            }],
            landmarks: vec![
                mark("shoulder.R", 40.0, 20.0),
                mark("elbow.R", 40.0, 80.0),
                mark("wrist.R", 40.0, 140.0),
            ],
            masks: vec![],
            mesh: None,
            domain: DrawingDomain {
                yaw_deg: [0.0, 10.0],
                pitch_deg: [0.0, 10.0],
                poses: vec![],
                grips: vec![],
            },
            mirror_policy: MirrorPolicy::Forbid,
            correctives: vec![],
            exceptions: vec![],
            approval: Approval::Draft,
            frames: vec![
                frame("shoulder.R", "shoulder.R", "elbow.R"),
                frame("elbow.R", "elbow.R", "wrist.R"),
            ],
            joins: vec![],
            corrective_of: None,
        };
        (d, img)
    }

    #[test]
    fn auto_mesh_weights_sum_to_one_and_cover_strokes() {
        let (mut d, img) = drawing();
        let mesh = auto_mesh(&d, &[("l", &img)], 8.0).unwrap();
        assert!(!mesh.triangles.is_empty());
        for v in &mesh.vertices {
            let sum: f64 = v.weights.iter().map(|w| w.weight).sum();
            assert!((sum - 1.0).abs() < 1e-12 && v.weights.iter().all(|w| w.weight >= 0.0));
            assert_eq!(v.region, "arm.R");
        }
        // Gần khuỷu: trộn hai khung; xa khuỷu: một khung.
        let at = |y: f64| frame_weights(&d, [40.0, y]).unwrap();
        assert_eq!(at(30.0).len(), 1);
        assert_eq!(at(80.0).len(), 2);
        assert!((at(80.0)[0].weight - 0.5).abs() < 1e-12);
        d.mesh = Some(mesh);
        let b = bind(&d).unwrap();
        assert_eq!(b.strokes.len(), 1);
        assert_eq!(b.landmarks.len(), 3);
        // Nét ra ngoài lưới bị bắt.
        d.strokes[0].points[1].position = [79.0, 159.0];
        let err = bind(&d).unwrap_err();
        assert_eq!(err[0].code, codes::STROKE_OUTSIDE_MESH);
        assert_eq!(err[0].ids, vec!["arm@1".to_string(), "edge".to_string()]);
    }

    #[test]
    fn auto_mesh_orientation_is_consistent() {
        let (d, img) = drawing();
        let mesh = auto_mesh(&d, &[("l", &img)], 8.0).unwrap();
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| mesh.vertices[i as usize].rest);
            assert!(crate::model::signed_area2(a, b, c) > 0.0);
        }
        let mut d2 = d.clone();
        d2.mesh = Some(mesh);
        let issues = crate::validate::validate_drawing(&d2, None);
        assert!(
            !issues.iter().any(|i| i.code.starts_with("MESH_")),
            "{issues:#?}"
        );
        // Không có khung: không dựng được trọng số.
        let mut none = d.clone();
        none.frames.clear();
        assert_eq!(auto_mesh(&none, &[("l", &img)], 8.0).unwrap_err().code, codes::BAD_VALUE);
        assert_eq!(auto_mesh(&d, &[("l", &img)], 1.0).unwrap_err().code, codes::BAD_VALUE);
    }
}
