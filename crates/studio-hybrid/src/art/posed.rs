//! Một khung đã đặt tranh (M2 bước III): mọi vùng được chọn trong kế hoạch ([`super::plan`]) được
//! biến dạng theo khung đã chiếu, rồi đo các phép kiểm vector trên hình cuối (lật/gập/giãn, liền
//! nét tại mối, khớp lộ, rung nét, điểm nắm trên hình, nét quá mảnh ở cỡ 25%).
//!
//! Phần vector luôn chạy lại (rẻ); phần điểm ảnh nằm ở `studio_renderer::hybrid_final`.
//!
//! Quy ước `Issue`: `ids = [take@v, shot, thực thể, vùng, tranh@v, chi tiết…]`; mỗi khung một vi
//! phạm, [`super::check::render_results`] gộp các khung liên tiếp.
use std::collections::BTreeMap;

use super::check::{exempt, RenderLedger};
use super::curve::P2;
use super::deform::{deform, pose_drawing, DeformedDrawing, DrawingPose, Prepared, STRETCH_RANGE};
use super::ink::{boil, joint_crossings, measure_joins};
use super::plan::PlanFrame;
use crate::ids::DocRef;
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::model::{Drawing, JoinKind, Style, StrokeRole, Take};
use crate::projection::ShotFrame;
use crate::validate::checks;

/// Bán kính dải khớp trên ảnh, theo `h` của diễn viên.
pub const JOINT_BAND_RATIO_H: f64 = 0.04;
/// Bề rộng nét tối thiểu (pixel) khi xem ở cỡ 25%.
pub const MIN_INK_PX_AT_25: f64 = 0.5;

/// Một vùng đã đặt tranh.
#[derive(Debug, Clone, PartialEq)]
pub struct PosedRegion {
    pub entity: String,
    pub region: String,
    /// `id@version` của tranh.
    pub drawing: String,
    pub mirrored: bool,
    pub pose: DrawingPose,
    pub deformed: DeformedDrawing,
    /// Độ sâu hình học của vùng (mét): trung bình độ sâu hai đầu mọi khung (không cộng
    /// `depthBiasM`); đạo cụ: tâm hộp.
    pub depth_m: Option<f64>,
    /// `h` của diễn viên (pixel); đạo cụ: `None`.
    pub height_px: Option<f64>,
}

/// Một khung đã đặt tranh.
#[derive(Debug, Clone, PartialEq)]
pub struct PosedFrame {
    pub frame: i64,
    pub shot: String,
    pub regions: Vec<PosedRegion>,
    /// Vùng không đặt được (mốc không chiếu được, thiếu lưới…).
    pub issues: Vec<Issue>,
}

impl PosedFrame {
    pub fn region(&self, entity: &str, region: &str) -> Option<&PosedRegion> {
        self.regions
            .iter()
            .find(|r| r.entity == entity && r.region == region)
    }
}

/// Tranh của một `id@version` trong thư viện.
pub fn drawing_of<'a>(lib: &'a Library, id: &str) -> Option<&'a Drawing> {
    DocRef::parse(id).and_then(|r| lib.drawing(&r))
}

/// Nét được vẽ: mọi nét trừ nét `inner` có nhóm không thuộc `Style.innerAllowed` (SPEC 444).
pub fn stroke_drawn(style: Option<&Style>, role: StrokeRole, class: Option<&str>) -> bool {
    role != StrokeRole::Inner
        || style.is_none_or(|s| s.inner_allowed.iter().any(|c| Some(c.as_str()) == class))
}

/// Đặt mọi vùng có tranh của kế hoạch khung `plan` vào khung đã chiếu `frame`. `prepared` theo
/// `id@version`; `prev` là khung trước của cùng shot (cho khung xương suy biến).
pub fn pose_frame(
    lib: &Library,
    take: &Take,
    frame: &ShotFrame,
    plan: &PlanFrame,
    prepared: &BTreeMap<String, Prepared>,
    prev: Option<&PosedFrame>,
) -> PosedFrame {
    let take_id = take.doc_ref().to_string();
    let prev = prev.filter(|p| p.shot == frame.shot && p.frame + 1 == frame.frame);
    let mut regions = Vec::new();
    let mut issues = Vec::new();
    for r in &plan.regions {
        let Some(id) = &r.drawing else {
            continue;
        };
        let ids = [take_id.clone(), frame.shot.clone(), r.entity.clone(), r.region.clone(), id.clone()];
        let (Some(d), Some(prep)) = (drawing_of(lib, id), prepared.get(id)) else {
            issues.push(
                Issue::block(codes::OBJECT_MISSING, "Tranh đã chọn không nạp được để dựng")
                    .ids(ids)
                    .frame(frame.frame),
            );
            continue;
        };
        let prev_pose = prev
            .and_then(|p| p.region(&r.entity, &r.region))
            .filter(|p| p.drawing == *id)
            .map(|p| &p.pose);
        let pose = match pose_drawing(
            lib,
            take,
            frame,
            &r.entity,
            d,
            r.mirrored,
            prev_pose,
            Some(&r.correctives),
        ) {
            Ok(p) => p,
            Err(e) => {
                issues.push(e.ids(ids).frame(frame.frame));
                continue;
            }
        };
        let deformed = deform(d, prep, &pose);
        let depth_m = match frame.prop(&r.entity) {
            Some(p) => p.center.depth,
            None => {
                let v: Vec<f64> = pose
                    .frames
                    .iter()
                    .flat_map(|f| [f.depth_o, f.depth_x])
                    .flatten()
                    .collect();
                (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
            }
        };
        regions.push(PosedRegion {
            entity: r.entity.clone(),
            region: r.region.clone(),
            drawing: id.clone(),
            mirrored: r.mirrored,
            height_px: frame.actor(&r.entity).and_then(|a| a.height_px),
            pose,
            deformed,
            depth_m,
        });
    }
    PosedFrame {
        frame: frame.frame,
        shot: frame.shot.clone(),
        regions,
        issues,
    }
}

/// Các mốc của tranh dùng trong khung xương 2D (gốc và trục) trên hình: `(ID, vị trí)`. Vị trí là
/// điểm XA đích hơn trong hai cách đặt (xem [`anchor_points`]).
pub fn frame_landmarks(d: &Drawing, dd: &DeformedDrawing) -> Vec<(String, P2)> {
    let mut out: Vec<(String, P2)> = Vec::new();
    for f in &d.frames {
        for id in [&f.origin, &f.axis] {
            if out.iter().any(|(k, _)| k == id) {
                continue;
            }
            if let Some(p) = dd.mesh_landmarks.get(id).or_else(|| dd.landmarks.get(id)) {
                out.push((id.clone(), *p));
            }
        }
    }
    out
}

/// Hai vị trí trên hình của một mốc: theo lưới đã biến dạng (nơi điểm ảnh của tranh thật sự nằm,
/// gồm độ dời đỉnh của hình bù) và theo LBS giải tích (gồm độ dời mốc khai trong hình bù). Mốc
/// khung khớp đích theo cách dựng ở cách thứ hai, nên phép kiểm lấy sai số LỚN HƠN của hai cách:
/// tranh bị hình bù kéo lệch khỏi mốc, hoặc mốc bị hình bù dời khỏi tranh, đều bị bắt.
pub fn anchor_points(dd: &DeformedDrawing, id: &str) -> Vec<P2> {
    dd.mesh_landmarks
        .get(id)
        .into_iter()
        .chain(dd.landmarks.get(id))
        .copied()
        .collect()
}

fn anchor_error(dd: &DeformedDrawing, id: &str, goal: P2) -> Option<f64> {
    anchor_points(dd, id)
        .into_iter()
        .map(|p| super::curve::dist(p, goal))
        .reduce(|a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) })
}

/// Đo các phép kiểm vector của khung `posed` vào sổ đo. `prev` là khung đã đặt liền trước (mọi
/// shot); rung nét chỉ so khi cùng shot, cùng tranh, khung liền nhau.
pub fn vector_checks(
    lib: &Library,
    take: &Take,
    frame: &ShotFrame,
    posed: &PosedFrame,
    prepared: &BTreeMap<String, Prepared>,
    prev: Option<&PosedFrame>,
    ledger: &mut RenderLedger,
) {
    let take_id = take.doc_ref().to_string();
    let f = frame.frame;
    let tick = frame.tick;
    for p in &posed.issues {
        ledger.finding(checks::DEFORMATION, f, 1.0, p.clone());
    }
    let prev = prev.filter(|p| p.shot == posed.shot && p.frame + 1 == f);
    for r in &posed.regions {
        let Some(d) = drawing_of(lib, &r.drawing) else {
            continue;
        };
        let style = lib.style(&d.style);
        let tol = style.map(|s| s.tolerances.clone()).unwrap_or_default();
        let ids = |extra: &[&str]| {
            let mut v = vec![
                take_id.clone(),
                posed.shot.clone(),
                r.entity.clone(),
                r.region.clone(),
                r.drawing.clone(),
            ];
            v.extend(extra.iter().map(|s| s.to_string()));
            v
        };
        let dd = &r.deformed;

        // Lật/gập/giãn.
        ledger.examine(checks::DEFORMATION, 1);
        let visible = prepared.get(&r.drawing).map(|p| p.visible.as_slice()).unwrap_or(&[]);
        let (mut flipped, mut collapsed, mut min_ratio, mut worst_t) = (0usize, 0usize, f64::INFINITY, 0usize);
        let (iw, ih) = (frame.image.width as f64, frame.image.height as f64);
        // Tam giác thấy được = phủ tranh (xem `Prepared::visible`) VÀ có ít nhất một đỉnh trong
        // khung hình: phần lưới nằm hẳn ngoài khung (chân bị cắt) không làm hỏng hình.
        let on_screen = |t: usize| {
            d.mesh
                .as_ref()
                .and_then(|m| m.triangles.get(t))
                .is_none_or(|tri| {
                    tri.iter().any(|k| {
                        dd.vertices.get(*k as usize).is_some_and(|v| {
                            v[0] >= 0.0 && v[1] >= 0.0 && v[0] <= iw && v[1] <= ih
                        })
                    })
                })
        };
        for (t, ratio) in dd.area_ratio.iter().enumerate() {
            if !visible.get(t).copied().unwrap_or(true) || !on_screen(t) {
                continue;
            }
            if *ratio < min_ratio {
                min_ratio = *ratio;
                worst_t = t;
            }
            if *ratio < 0.0 {
                flipped += 1;
            } else if *ratio < super::deform::COLLAPSE_RATIO {
                collapsed += 1;
            }
        }
        if min_ratio.is_finite() {
            ledger.sample(checks::DEFORMATION, "deform.areaLoss", "ratio", Some(1.0 - super::deform::COLLAPSE_RATIO), f, 1.0 - min_ratio);
        }
        ledger.sample(checks::DEFORMATION, "deform.flipped", "triangles", Some(0.0), f, flipped as f64);
        // Trọng tâm (điểm ảnh) của tam giác tệ nhất, để tìm trên hình cuối.
        let at = d
            .mesh
            .as_ref()
            .and_then(|m| m.triangles.get(worst_t))
            .map(|tri| {
                let p = tri.map(|k| dd.vertices.get(k as usize).copied().unwrap_or([0.0, 0.0]));
                [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0]
            })
            .unwrap_or([0.0, 0.0]);
        if flipped > 0 {
            // SPEC 464: "Đảo dấu ngoài chuyển hình được phép là lỗi" → chặn (review M2, đúng đắn 3);
            // ngoại lệ có người duyệt (`exempt`) hạ về ghi chú.
            let issue = Issue::block(codes::MESH_FLIP, "Tam giác thấy được của lưới bị lật sau biến dạng")
                .ids(ids(&[]))
                .evidence(format!(
                    "flipped={flipped} minRatio={min_ratio:.4} triangle={worst_t} at={:.1},{:.1}",
                    at[0], at[1]
                ));
            ledger.finding(checks::DEFORMATION, f, flipped as f64, exempt(d, checks::DEFORMATION, tick, issue));
        } else if collapsed > 0 {
            let issue = Issue::review(codes::MESH_COLLAPSE, "Tam giác thấy được của lưới bị ép gần mất diện tích")
                .ids(ids(&[]))
                .evidence(format!(
                    "collapsed={collapsed} minRatio={min_ratio:.4} threshold={} triangle={worst_t} at={:.1},{:.1}",
                    super::deform::COLLAPSE_RATIO,
                    at[0],
                    at[1]
                ));
            ledger.finding(checks::DEFORMATION, f, 1.0 - min_ratio, exempt(d, checks::DEFORMATION, tick, issue));
        }
        if !r.pose.rigid_prop {
            for m in &r.pose.frames {
                ledger.sample(checks::DEFORMATION, "deform.stretch", "ratio", Some(STRETCH_RANGE[1]), f, m.stretch);
                ledger.sample(
                    checks::DEFORMATION,
                    "deform.shrink",
                    "1/ratio",
                    Some(1.0 / STRETCH_RANGE[0]),
                    f,
                    1.0 / m.stretch.max(1e-9),
                );
                if !(m.stretch >= STRETCH_RANGE[0] && m.stretch <= STRETCH_RANGE[1]) {
                    let issue = Issue::review(codes::DEFORM_STRETCH, "Khung xương 2D giãn/co ngoài miền chấp nhận")
                        .ids(ids(&[&m.bone]))
                        .evidence(format!(
                            "rho={:.3} range=[{}, {}] along={:.4} perp={:.4} degenerate={}",
                            m.stretch, STRETCH_RANGE[0], STRETCH_RANGE[1], m.along, m.perp, m.degenerate
                        ));
                    let v = (m.stretch.max(1e-9)).ln().abs();
                    ledger.finding(checks::DEFORMATION, f, v, exempt(d, checks::DEFORMATION, tick, issue));
                }
            }
        }

        // Mốc khung trên hình cuối so với ảnh chiếu của khớp/socket (SPEC 704).
        let tol_px = frame
            .actor(&r.entity)
            .map(|a| a.tolerance_px)
            .unwrap_or_else(|| crate::projection::landmark_tolerance_px(None));
        for (id, _) in frame_landmarks(d, dd) {
            let Some(l) = d.landmark(&id) else {
                continue;
            };
            let Some((goal, _, _)) = super::deform::image_point(frame, &r.entity, l) else {
                continue;
            };
            let Some(err) = anchor_error(dd, &id, goal) else {
                continue;
            };
            ledger.examine(checks::IMAGE_ANCHOR, 1);
            ledger.sample(checks::IMAGE_ANCHOR, "landmark.imagePx", "px", Some(tol_px), f, err);
            if !(err <= tol_px) {
                let issue = Issue::block(
                    codes::IMAGE_ANCHOR_ERROR,
                    "Mốc khung trên hình cuối lệch ảnh chiếu quá max(1 px, 0,003h)",
                )
                .ids(ids(&[&id]))
                .evidence(format!("px={err:.3} tol={tol_px:.3}"));
                ledger.finding(checks::IMAGE_ANCHOR, f, err, issue);
            }
        }

        // Liền nét tại mối: mối trong tranh và mối chéo vùng (đầu kia ở tranh của vùng khác cùng
        // thực thể, đã đặt trong cùng khung).
        let mut joins = measure_joins(d, style, dd);
        for j in d.joins.iter().filter(|j| {
            [&j.a, &j.b]
                .iter()
                .any(|e| e.region.as_ref().is_some_and(|x| *x != d.region))
        }) {
            let side = |e: &crate::model::StrokeEnd| -> Result<&super::deform::DeformedStroke, String> {
                let dd2 = match e.region.as_ref().filter(|x| **x != d.region) {
                    None => dd,
                    Some(other) => {
                        &posed
                            .region(&r.entity, other)
                            .ok_or_else(|| format!("vùng {other} không có tranh ở khung"))?
                            .deformed
                    }
                };
                dd2.strokes
                    .iter()
                    .find(|s| s.id == e.stroke)
                    .ok_or_else(|| format!("không thấy nét {}", e.stroke))
            };
            match (side(&j.a), side(&j.b)) {
                (Ok(sa), Ok(sb)) => {
                    let tips = (
                        super::ink::deformed_tip(sa, j.a.end == crate::model::EndKind::End),
                        super::ink::deformed_tip(sb, j.b.end == crate::model::EndKind::End),
                    );
                    if let (Some(a), Some(b)) = tips {
                        joins.push(super::ink::JoinMeasure {
                            join: j.id.clone(),
                            kind: j.kind,
                            gap_px: super::curve::dist(a.0, b.0),
                            w_px: 0.5 * (a.1 + b.1),
                            tangent_deg: super::curve::angle_deg(a.2, super::curve::scale(b.2, -1.0)),
                            width_jump: (a.1 - b.1).abs() / a.1.max(b.1).max(1e-12),
                            open: None,
                            at: super::curve::scale(super::curve::add(a.0, b.0), 0.5),
                            rest_gap_w: None,
                        });
                    }
                }
                (Err(why), _) | (_, Err(why)) => ledger.note(
                    checks::INK_CONTINUITY,
                    format!("mối chéo vùng {} của {} không đo được ({why})", j.id, r.drawing),
                ),
            }
        }
        ledger.examine(checks::INK_CONTINUITY, joins.len());
        for j in &joins {
            let at = format!("at={:.2},{:.2}", j.at[0], j.at[1]);
            if let Some(name) = &j.open {
                let ratio = j.gap_px / j.w_px.max(1e-9);
                ledger.sample(checks::INK_CONTINUITY, "ink.openGapW", "w", None, f, ratio);
                // Khe hở có chủ đích không được bị biến dạng nới rộng quá `gapW` so với hình nghỉ.
                let rest = j.rest_gap_w.unwrap_or(ratio);
                ledger.sample(
                    checks::INK_CONTINUITY,
                    "ink.openGrowthW",
                    "w",
                    Some(tol.gap_w),
                    f,
                    ratio - rest,
                );
                if !(ratio - rest <= tol.gap_w) {
                    let issue = Issue::review(
                        codes::INK_OPEN_TOO_WIDE,
                        "Mối hở có chủ đích bị biến dạng nới rộng quá ngưỡng so với hình nghỉ",
                    )
                    .ids(ids(&[&j.join]))
                    .evidence(format!(
                        "open={name} ratio={ratio:.3} rest={rest:.3} growth={:.3} threshold={}",
                        ratio - rest,
                        tol.gap_w
                    ))
                    .evidence(at.clone());
                    ledger.finding(
                        checks::INK_CONTINUITY,
                        f,
                        ratio - rest,
                        exempt(d, checks::INK_CONTINUITY, tick, issue),
                    );
                    continue;
                }
                let issue = Issue::note(codes::INK_OPEN_ALLOWED, "Mối nét hở có chủ đích theo phong cách")
                    .ids(ids(&[&j.join]))
                    .evidence(format!(
                        "open={name} style={} gap={:.3} w={:.3}",
                        d.style, j.gap_px, j.w_px
                    ));
                ledger.finding(checks::INK_CONTINUITY, f, 0.0, issue);
                continue;
            }
            let ratio = j.gap_px / j.w_px.max(1e-9);
            ledger.sample(checks::INK_CONTINUITY, "ink.gapW", "w", Some(tol.gap_w), f, ratio);
            ledger.sample(checks::INK_CONTINUITY, "ink.widthJump", "ratio", Some(tol.width_jump), f, j.width_jump);
            if j.kind == JoinKind::Smooth {
                ledger.sample(checks::INK_CONTINUITY, "ink.tangentDeg", "deg", Some(tol.tangent_deg), f, j.tangent_deg);
            }
            if !(ratio <= tol.gap_w) {
                let issue = Issue::review(codes::INK_GAP, "Mối nét phải liền bị hở trên hình cuối")
                    .ids(ids(&[&j.join]))
                    .evidence(format!(
                        "gap={:.3} w={:.3} ratio={ratio:.3} threshold={} unit=px",
                        j.gap_px, j.w_px, tol.gap_w
                    ))
                    .evidence(at.clone());
                ledger.finding(checks::INK_CONTINUITY, f, ratio, exempt(d, checks::INK_CONTINUITY, tick, issue));
            }
            if j.kind == JoinKind::Smooth && !(j.tangent_deg <= tol.tangent_deg) {
                let issue = Issue::review(codes::INK_TANGENT, "Mối nét trơn bị gãy tiếp tuyến trên hình cuối")
                    .ids(ids(&[&j.join]))
                    .evidence(format!("deg={:.2} threshold={}", j.tangent_deg, tol.tangent_deg))
                    .evidence(at.clone());
                ledger.finding(checks::INK_CONTINUITY, f, j.tangent_deg, exempt(d, checks::INK_CONTINUITY, tick, issue));
            }
            if !(j.width_jump <= tol.width_jump) {
                let issue = Issue::review(codes::INK_WIDTH_JUMP, "Bề rộng nét nhảy tại mối trên hình cuối")
                    .ids(ids(&[&j.join]))
                    .evidence(format!("jump={:.3} threshold={}", j.width_jump, tol.width_jump))
                    .evidence(at);
                ledger.finding(checks::INK_CONTINUITY, f, j.width_jump, exempt(d, checks::INK_CONTINUITY, tick, issue));
            }
        }

        // Khớp lộ và viền vòng.
        if let Some(h) = r.height_px {
            let band = JOINT_BAND_RATIO_H * h;
            let inner = super::ink::inner_joints(d).len();
            ledger.examine(checks::JOINT_EXPOSURE, inner);
            let crossings = joint_crossings(d, style, dd, band);
            if inner > 0 {
                ledger.sample(checks::JOINT_EXPOSURE, "joint.seams", "strokes", Some(0.0), f, crossings.len() as f64);
            }
            for c in crossings {
                let (code, msg) = if c.ring {
                    (codes::JOINT_RING, "Nét kín bao quanh khớp; phong cách cấm viền vòng")
                } else {
                    (codes::JOINT_SEAM, "Nét viền cắt ngang trục chi trong dải khớp (khớp lộ)")
                };
                let issue = Issue::review(code, msg)
                    .ids(ids(&[&c.stroke, &c.joint]))
                    .evidence(format!("band={band:.2}px at={:.2},{:.2}", c.at[0], c.at[1]));
                ledger.finding(checks::JOINT_EXPOSURE, f, 1.0, exempt(d, checks::JOINT_EXPOSURE, tick, issue));
            }
        }

        // Rung nét.
        if let Some(pr) = prev
            .and_then(|p| p.region(&r.entity, &r.region))
            .filter(|p| p.drawing == r.drawing && p.mirrored == r.mirrored)
        {
            ledger.examine(checks::INK_STABILITY, 1);
            for (stroke, v, at) in boil(&pr.deformed, dd) {
                let drawn = dd
                    .strokes
                    .iter()
                    .find(|s| s.id == stroke)
                    .is_some_and(|s| stroke_drawn(style, s.role, s.class.as_deref()));
                if !drawn {
                    continue;
                }
                ledger.sample(checks::INK_STABILITY, "ink.boilW", "w", Some(tol.boil_w), f, v);
                if !(v <= tol.boil_w) {
                    let issue = Issue::review(codes::INK_BOIL, "Nét rung giữa hai khung sau bù chuyển động")
                        .ids(ids(&[&stroke]))
                        .evidence(format!("boil={v:.3}w threshold={} at={:.2},{:.2}", tol.boil_w, at[0], at[1]));
                    ledger.finding(checks::INK_STABILITY, f, v, exempt(d, checks::INK_STABILITY, tick, issue));
                }
            }
        }

        // Nét ở cỡ 25%.
        let min_w = dd
            .strokes
            .iter()
            .filter(|s| stroke_drawn(style, s.role, s.class.as_deref()))
            .flat_map(|s| s.widths.iter().copied())
            .fold(f64::INFINITY, f64::min);
        if min_w.is_finite() {
            ledger.examine(checks::PRESENTATION, 1);
            // Số đo cận dưới được ghi dưới dạng THIẾU HỤT (`0,5 − w25`) để max/khung tệ nhất chỉ
            // đúng nét mảnh nhất (review M2, M7); ≤ 0 là đạt.
            ledger.sample(
                checks::PRESENTATION,
                "sheet.inkDeficitPx25",
                "px",
                Some(0.0),
                f,
                MIN_INK_PX_AT_25 - min_w * 0.25,
            );
            if !(min_w * 0.25 >= MIN_INK_PX_AT_25) {
                let issue = Issue::note(codes::INK_TOO_THIN, "Nét mảnh hơn 0,5 px khi xem ở cỡ 25%")
                    .ids(ids(&[]))
                    .evidence(format!("minWidth25={:.3}px threshold={MIN_INK_PX_AT_25}", min_w * 0.25));
                ledger.finding(checks::PRESENTATION, f, MIN_INK_PX_AT_25 - min_w * 0.25, issue);
            }
        }
    }

    // Điểm nắm trên hình cuối (SPEC 479, 704).
    for c in frame.contacts.iter().filter(|c| c.mode.is_locking()) {
        // Sai số của socket trên hình: lưới đã biến dạng và LBS giải tích, lấy cái lớn hơn.
        let landmark_err = |owner: &str, socket: &str, goal: P2| -> Option<(f64, String, String)> {
            posed.regions.iter().filter(|r| r.entity == owner).find_map(|r| {
                let d = drawing_of(lib, &r.drawing)?;
                let l = d.landmarks.iter().find(|l| l.socket.as_deref() == Some(socket))?;
                Some((anchor_error(&r.deformed, &l.id, goal)?, r.region.clone(), r.drawing.clone()))
            })
        };
        let mut errors = Vec::new();
        if let Some((err, region, drawing)) = c
            .goal_at
            .px
            .and_then(|goal| landmark_err(&c.source.owner, &c.source.socket, goal))
        {
            errors.push((err, c.source.owner.clone(), region, drawing, c.source.socket.clone()));
        }
        if let Some(pv) = frame.prop(&c.target.owner) {
            if let Some((err, region, drawing)) = pv
                .sockets
                .get(&c.target.socket)
                .and_then(|l| l.px)
                .and_then(|goal| landmark_err(&c.target.owner, &c.target.socket, goal))
            {
                errors.push((err, c.target.owner.clone(), region, drawing, c.target.socket.clone()));
            }
        }
        if errors.is_empty() {
            continue;
        }
        ledger.examine(checks::IMAGE_ANCHOR, errors.len());
        let tolp = c.tolerance_px;
        for (err, owner, region, drawing, socket) in errors {
            let metric = if frame.prop(&owner).is_some() { "prop.imagePx" } else { "grip.imagePx" };
            ledger.sample(checks::IMAGE_ANCHOR, metric, "px", Some(tolp), f, err);
            ledger.sample(checks::IMAGE_ANCHOR, "anchor.ratio", "tol", Some(1.0), f, err / tolp.max(1e-9));
            if !(err <= tolp) {
                let issue = Issue::block(
                    codes::IMAGE_ANCHOR_ERROR,
                    "Mốc nắm trên hình cuối lệch đích chiếu quá max(1 px, 0,003h)",
                )
                .ids([take_id.clone(), posed.shot.clone(), owner, region, drawing, socket, c.id.clone()])
                .evidence(format!("px={err:.3} tol={tolp:.3}"));
                ledger.finding(checks::IMAGE_ANCHOR, f, err, issue);
            }
        }
    }

    hand_axis_checks(lib, take, frame, posed, ledger);
}

/// Hệ số tối thiểu của độ dài bàn tay trên hình so với dung sai mốc để góc cổ tay đo được: bàn tay
/// nhìn gần dọc trục thì góc trên hình không xác định.
pub const HAND_AXIS_MIN_LENGTH_TOL: f64 = 8.0;

/// Góc cẳng tay–bàn tay trên hình cuối so với góc chiếu từ khớp 3D.
///
/// Với mỗi tay (chi `arm_*` của rig) có cả tranh tay (khung từ khớp giữa tới đầu mút) và tranh
/// bàn tay (khung gốc ở đầu mút) trong khung: `θ_img` là góc có dấu giữa (cổ tay − khuỷu) lấy từ
/// mốc tranh tay đã biến dạng và (trục bàn tay − cổ tay) lấy từ mốc tranh bàn tay đã biến dạng;
/// `θ_proj` là góc tương ứng giữa ảnh chiếu của chính các khớp/socket đó. Ngưỡng suy từ dung sai
/// mốc: `2·atan(tol / L)` với `L` là độ dài bàn tay chiếu trên hình; bàn tay ngắn hơn
/// `8·tol` (nhìn dọc trục) không đo. Lệch quá ngưỡng là `HAND_AXIS_MISMATCH` (chặn): tranh bàn tay
/// (hình bù, khung xương, lật gương) không theo hướng bàn tay 3D. Góc chiếu `wrist.screenDeg`
/// được ghi để người xem đối chiếu với góc cổ tay 3D của lời giải.
pub fn hand_axis_checks(
    lib: &Library,
    take: &Take,
    frame: &ShotFrame,
    posed: &PosedFrame,
    ledger: &mut RenderLedger,
) {
    use crate::model::LimbChain;
    let take_id = take.doc_ref().to_string();
    let f = frame.frame;
    let signed = |a: P2, b: P2| -> f64 {
        (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).to_degrees()
    };
    let wrap = |d: f64| -> f64 {
        let mut d = d % 360.0;
        if d > 180.0 {
            d -= 360.0;
        } else if d <= -180.0 {
            d += 360.0;
        }
        d
    };
    let sub = |a: P2, b: P2| [a[0] - b[0], a[1] - b[1]];
    for actor in &take.actors {
        let Some(c) = lib.character_of(take, &actor.id) else {
            continue;
        };
        let Some(a) = frame.actor(&actor.id) else {
            continue;
        };
        for limb in c
            .limbs
            .iter()
            .filter(|l| matches!(l.chain, LimbChain::ArmLeft | LimbChain::ArmRight))
        {
            let (mid, end) = (&limb.joints[1], &limb.joints[2]);
            let bone_of = |d: &Drawing, id: &str| d.landmark(id).and_then(|l| l.bone.clone());
            // (vùng, tranh, mốc gốc, mốc trục) của tranh tay và tranh bàn tay.
            let mut arm = None;
            let mut hand = None;
            for r in posed.regions.iter().filter(|r| r.entity == actor.id) {
                let Some(d) = drawing_of(lib, &r.drawing) else {
                    continue;
                };
                for fr in &d.frames {
                    let (o, x) = (bone_of(d, &fr.origin), bone_of(d, &fr.axis));
                    if o.as_deref() == Some(mid.as_str()) && x.as_deref() == Some(end.as_str()) {
                        arm.get_or_insert((r, d, fr.origin.clone(), fr.axis.clone()));
                    } else if o.as_deref() == Some(end.as_str()) {
                        hand.get_or_insert((r, d, fr.origin.clone(), fr.axis.clone()));
                    }
                }
            }
            let (Some((ra, da, ea, wa)), Some((rh, dh, wh, gh))) = (arm, hand) else {
                continue;
            };
            let deformed = |r: &PosedRegion, id: &str| {
                r.deformed
                    .mesh_landmarks
                    .get(id)
                    .or_else(|| r.deformed.landmarks.get(id))
                    .copied()
            };
            let projected = |d: &Drawing, id: &str| {
                d.landmark(id)
                    .and_then(|l| super::deform::image_point(frame, &actor.id, l))
                    .map(|p| p.0)
            };
            let (Some(e_img), Some(w_img), Some(w2_img), Some(g_img)) = (
                deformed(ra, &ea),
                deformed(ra, &wa),
                deformed(rh, &wh),
                deformed(rh, &gh),
            ) else {
                continue;
            };
            let (Some(e_p), Some(w_p), Some(g_p)) =
                (projected(da, &ea), projected(da, &wa), projected(dh, &gh))
            else {
                continue;
            };
            let tol = a.tolerance_px;
            let hand_px = super::curve::dist(g_p, w_p);
            let fore_px = super::curve::dist(w_p, e_p);
            if !(hand_px >= HAND_AXIS_MIN_LENGTH_TOL * tol && fore_px >= HAND_AXIS_MIN_LENGTH_TOL * tol) {
                ledger.note(
                    checks::IMAGE_ANCHOR,
                    format!(
                        "khung {f}: {}.{end} nhìn gần dọc trục (bàn tay {hand_px:.2} px, cẳng tay {fore_px:.2} px < {}·{tol:.2}); không đo góc cổ tay trên hình",
                        actor.id, HAND_AXIS_MIN_LENGTH_TOL
                    ),
                );
                continue;
            }
            let img = signed(sub(w_img, e_img), sub(g_img, w2_img));
            let proj = signed(sub(w_p, e_p), sub(g_p, w_p));
            let delta = wrap(img - proj).abs();
            let limit = 2.0 * (tol / hand_px).atan().to_degrees();
            ledger.examine(checks::IMAGE_ANCHOR, 1);
            ledger.sample(checks::IMAGE_ANCHOR, "wrist.screenDeg", "deg", None, f, proj.abs());
            ledger.sample(checks::IMAGE_ANCHOR, "wrist.screenDeltaRatio", "tol", Some(1.0), f, delta / limit.max(1e-9));
            if !(delta <= limit) {
                let issue = Issue::block(
                    codes::HAND_AXIS_MISMATCH,
                    "Góc cẳng tay–bàn tay trên hình cuối lệch góc chiếu từ khớp 3D",
                )
                .ids([
                    take_id.clone(),
                    posed.shot.clone(),
                    actor.id.clone(),
                    rh.region.clone(),
                    rh.drawing.clone(),
                    end.clone(),
                ])
                .evidence(format!(
                    "imageDeg={img:.2} projectedDeg={proj:.2} deltaDeg={delta:.2} limitDeg={limit:.2} handPx={hand_px:.2} tol={tol:.3}"
                ));
                ledger.finding(checks::IMAGE_ANCHOR, f, delta, issue);
            }
        }
    }
}
