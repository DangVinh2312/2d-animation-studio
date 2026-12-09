//! Tranh thử sinh bằng mã (M2 bước I): hai nhân vật (Lan, Minh) × hai góc (3/4, nghiêng) và hộp,
//! đủ để thử đường nhập E02 và các bước sau.
//!
//! **Đây là tranh thử do dự án sở hữu, chưa duyệt mỹ thuật.** Nó được dựng tất định từ rig: đặt rig
//! ở tư thế chuẩn của tranh (nghỉ, hoặc khuỷu gập 125° quanh trục bản lề +X), chạy FK, chiếu trực
//! giao qua camera chuẩn của góc ([`ArtCamera`]) rồi vẽ hình tô và nét quanh các mốc chiếu. Mốc
//! của tranh vì vậy là ảnh chiếu đúng của khớp/socket rig.
//!
//! Tranh thử KHÔNG đi tắt vào kho: [`write_artset`] ghi PNG + SVG + `artset.json` ra thư mục như
//! một bộ tranh của họa sĩ, rồi người gọi chạy đúng `art::artset::plan_import` + `apply_import`.
//!
//! Mỗi góc có 9 tranh: `torso`, `legs`, `head`, tay gần duỗi (`elbow [0, 100]`) và gập sâu
//! (`[85, 150]`, `correctiveOf` bản duỗi, vẽ ở 125°), bàn tay gần mở và nắm (lớp `palm` + lớp
//! `fingers` bề mặt `fingers.front`), tay xa duỗi (`[0, 60]`) và bàn tay xa mở. Hộp có hai tranh.
use super::scenes::Proportions;
use crate::art::curve::{self, P2};
use crate::art::png::{encode_rgba8, Rgba8};
use crate::art::{mesh, raster, svg, ARTSET_FILE};
use crate::canon;
use crate::ids::DocRef;
use crate::issue::{codes, Issue};
use crate::math::{Quat, Transform, Vec3};
use crate::model::{
    Approval, ArtSetAsset, ArtSetDrawing, ArtSetFlat, ArtSetLayer, ArtSetManifest, ArtSetMesh,
    BodySide, Character, CorrectiveOf, Drawing, DrawingCorrective, DrawingDomain, DrawingFrame,
    DrawingLayer, EndKind, GripCondition, ImageSize, InkTolerances, JoinKind, Landmark,
    LandmarkOffset, LayerKind, Mask, MirrorPolicy, PoseDomain, Prop, Provenance, ReplaceReason,
    RightState, Rights, Stroke, StrokeEnd, StrokeJoin, StrokePoint, StrokeRole, Style,
    StrokeWidths, ViewSpace, ViewSpec, ARTSET_SCHEMA,
};
use crate::solve::fk::{solve_fk, Pose};
use crate::store::write_atomic;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Hệ số tay nắm Bézier của cung phần tư.
const KAPPA: f64 = 0.552_284_749_830_793_4;
/// Lề quanh hình trên canvas (pixel).
const MARGIN: f64 = 40.0;
/// Góc gập khuỷu của tranh gập sâu (độ).
pub const BENT_ELBOW_DEG: f64 = 125.0;
/// Góc gập khuỷu của tranh gập vừa (độ). Tranh duỗi chỉ phủ `[0, 55]`: LBS gấp mép lõm của khuỷu
/// khi tranh duỗi bị ép gập quá xa (chẩn đoán T02 (d)), nên mức "gập vừa" (SPEC: khuỷu duỗi, gập
/// vừa, gập sâu) phủ `[45, 105]`.
pub const MID_ELBOW_DEG: f64 = 65.0;
/// Yaw tâm của góc 3/4 và góc nghiêng (độ, phía máy bên phải cơ thể; bên trái đổi dấu).
pub const Q_YAW_DEG: f64 = 35.0;
pub const SIDE_YAW_DEG: f64 = 90.0;
/// Cạnh ô lưới tự động của bộ tranh thử (pixel canvas). 12 → 6 (I1): dải khớp theo bề dày chi
/// rộng hơn, mốc khớp nội suy tuyến tính trong một ô 12 px giữa hai affine lệch nhau lệch tới
/// 2–4 px; sai số tỷ lệ với bình phương cạnh ô (chẩn đoán T02 (b3): ô 6 → ~0,5 px).
pub const MESH_CELL_PX: f64 = 6.0;
/// Đầu ống tay áo lùi khỏi cổ tay (phần của chiều dài cẳng tay).
pub const CUFF_BACK: f64 = 0.12;
/// Ghi chú chung của tranh thử.
pub const TEST_ART_NOTE: &str = "Tranh thử do dự án sở hữu, chưa duyệt mỹ thuật";

/// Diện mạo của bộ tranh thử.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtLook {
    /// Người cao nét mực (`ink-pilot@1`): có đầu hở có chủ đích `fold.end`.
    InkTall,
    /// Chibi nét riêng (`chibi-pilot@1`): biên kín, không đầu hở.
    Chibi,
}

impl ArtLook {
    /// Chọn theo tỷ lệ: chibi → `Chibi`, còn lại `InkTall`.
    pub fn of(p: &Proportions) -> ArtLook {
        if p.name == "chibi" {
            ArtLook::Chibi
        } else {
            ArtLook::InkTall
        }
    }

    /// ID tài sản của bộ tranh (cũng là tên thư mục bộ tranh).
    pub fn asset_id(self) -> &'static str {
        match self {
            ArtLook::InkTall => "tranh-thu.ink_tall",
            ArtLook::Chibi => "tranh-thu.chibi",
        }
    }

    fn outer_w(self) -> f64 {
        match self {
            ArtLook::InkTall => 4.0,
            ArtLook::Chibi => 5.0,
        }
    }

    fn inner_w(self) -> f64 {
        match self {
            ArtLook::InkTall => 2.0,
            ArtLook::Chibi => 2.5,
        }
    }

    /// Hệ số bán kính chi so với người cao (chibi tay chân mập hơn).
    fn girth(self) -> f64 {
        match self {
            ArtLook::InkTall => 1.0,
            ArtLook::Chibi => 1.25,
        }
    }
}

/// Lỗi cố ý của bộ tranh thử (mặc định: không lỗi).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtFaults {
    /// Elip trong suốt 10×7 px canvas trong lớp `sleeve` ở khuỷu của tay gần duỗi
    /// (`ART_ALPHA_HOLE` trên hình nghỉ, `ALPHA_HOLE` trên hình cuối). Đủ lớn để còn thấy ở 540p.
    pub alpha_hole: bool,
    /// Nét `outer` kín bán kính 0,8·bán kính tay quanh khuỷu (phong cách cấm `joint_ring`).
    pub joint_ring: bool,
    /// Bỏ `open` khỏi mối `fold` và để nếp cách mép 2w (`INK_GAP` trên hình nghỉ).
    pub undeclared_gap: bool,
    /// `hair.front.depthBiasM = −0,25·H/1,65` (tóc đè tay khi xếp lớp).
    pub hair_over_hand: bool,
    /// Hình bù trên tranh nắm dời mốc `grip` 6 px.
    pub grip_corrective: bool,
    /// `adapt` và `commercialFilm` = `unknown`.
    pub rights_unknown: bool,
    /// Nét `outer` `sleeve.seam` cắt ngang tay áo ngay tại khuỷu của tay gần duỗi (khớp lộ:
    /// `JOINT_SEAM` trên hình cuối).
    pub exposed_joint: bool,
    /// Dữ liệu ống tay cũ (trước sửa I1): mảng tô tay áo chạy tới tận cổ tay và khép bằng cạnh
    /// thẳng không có nét, nét `cuff` là nét trong lùi vào; lòng bàn tay không chìm tới cổ tay áo.
    /// Màu áo lộ ra ngoài nét ở đầu ống (`FILL_EDGE_UNINKED` trên hình cuối).
    pub open_cuff: bool,
}

/// Một nhân vật trong bộ tranh và phía của máy so với cơ thể.
#[derive(Debug, Clone, Copy)]
pub struct CastMember<'a> {
    pub character: &'a Character,
    pub camera_side: BodySide,
}

/// Một hình tô (đa giác pixel canvas). `clear` xóa alpha thay vì tô.
#[derive(Debug, Clone, PartialEq)]
pub struct PaintShape {
    pub polygon: Vec<[f64; 2]>,
    pub color: String,
    pub clear: bool,
}

/// Camera trực giao chuẩn của một tranh: yaw trong hệ chủ, pitch 0, tỷ lệ `scale` pixel/mét,
/// dời `offset` pixel; kèm tư thế rig đã dùng.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtCamera {
    pub yaw_deg: f64,
    pub scale: f64,
    pub offset: [f64; 2],
    pub pose: Pose,
}

impl ArtCamera {
    /// Chiếu điểm hệ chủ lên canvas: phải màn hình là `(−cos yaw, sin yaw, 0)`, Y xuống.
    pub fn project(&self, p: Vec3) -> [f64; 2] {
        let y = self.yaw_deg.to_radians();
        let (rx, ry) = (-y.cos(), y.sin());
        [
            (p.x * rx + p.y * ry) * self.scale + self.offset[0],
            -p.z * self.scale + self.offset[1],
        ]
    }

    /// Hướng (không dời) trên canvas của vector hệ chủ.
    fn direction(&self, v: Vec3) -> [f64; 2] {
        let y = self.yaw_deg.to_radians();
        let (rx, ry) = (-y.cos(), y.sin());
        [(v.x * rx + v.y * ry) * self.scale, -v.z * self.scale]
    }

    /// Thành phần hướng về máy của vector hệ chủ.
    fn toward(&self, v: Vec3) -> f64 {
        let y = self.yaw_deg.to_radians();
        v.x * y.sin() + v.y * y.cos()
    }
}

/// Bộ tranh thử đã dựng (vector + điểm ảnh), chưa ghi ra đĩa.
#[derive(Debug, Clone)]
pub struct TestArt {
    pub manifest: ArtSetManifest,
    pub style: Style,
    /// (ID tranh, ID lớp) → hình tô.
    pub paints: BTreeMap<(String, String), Vec<PaintShape>>,
    /// ID tranh → nét (đã chuẩn hóa theo SVG tập con).
    pub strokes: BTreeMap<String, Vec<Stroke>>,
    /// ID nhân vật/đạo cụ → góc tranh khai báo.
    pub views: BTreeMap<String, Vec<ViewSpec>>,
    /// ID tranh (và ID ảnh phẳng) → camera chuẩn đã dùng.
    pub cameras: BTreeMap<String, ArtCamera>,
    /// Đường dẫn tương đối của mọi PNG → ảnh.
    pub images: BTreeMap<String, Rgba8>,
}

/// Phong cách của bộ tranh thử (bản nháp; ID khác `ink@1` của lab để không `PIN_CONFLICT`).
pub fn art_style(look: ArtLook) -> Style {
    let (id, ref_h, outer, inner, open, ink) = match look {
        ArtLook::InkTall => ("ink-pilot", 800.0, [3.0, 5.0], [1.0, 3.0], vec!["fold.end"], "#1c1c1c"),
        ArtLook::Chibi => ("chibi-pilot", 640.0, [4.0, 6.0], [2.0, 3.0], vec![], "#4b2e2a"),
    };
    Style {
        id: id.to_string(),
        version: 1,
        reference_height_px: ref_h,
        width_px: StrokeWidths { outer, inner },
        open_allowed: open.into_iter().map(str::to_string).collect(),
        forbidden: vec!["joint_ring".into(), "double_face".into()],
        identity_exceptions: Vec::new(),
        exposure_frames: vec![1, 2, 3, 6],
        tolerances: InkTolerances::default(),
        approval: Approval::Draft,
        ink_color: Some(ink.to_string()),
        inner_allowed: vec!["fold".into(), "cuff".into(), "face".into()],
    }
}

fn side_sign(s: BodySide) -> f64 {
    s.sign()
}

/// Miền yaw theo phía máy: miền khai báo cho phía phải, phía trái đổi dấu và đảo đầu mút.
fn yaw_for(side: BodySide, d: [f64; 2]) -> [f64; 2] {
    if side == BodySide::Right {
        d
    } else {
        [-d[1], -d[0]]
    }
}

/// Góc tranh của nhân vật theo phía máy: thân/đầu `q` `[15, 55]`, `side` `[55, 125]`, pitch
/// `[−25, 35]`; hai tay `q` `[−40, 55]`, `side` `[55, 150]`, pitch `[−75, 75]` (phía trái đổi
/// dấu). Trễ 5°, chưa duyệt, `art` là tài sản của bộ tranh.
pub fn art_views(c: &Character, camera_side: BodySide, asset: &DocRef) -> Vec<ViewSpec> {
    let _ = c;
    let view = |id: &str, space: ViewSpace, yaw: [f64; 2], pitch: [f64; 2], visible: &[&str]| {
        ViewSpec {
            id: id.to_string(),
            space,
            yaw_deg: yaw_for(camera_side, yaw),
            pitch_deg: pitch,
            art: asset.clone(),
            approved: false,
            visible: visible.iter().map(|s| s.to_string()).collect(),
            missing: Vec::new(),
            mirror_of: None,
            hysteresis_deg: 5.0,
        }
    };
    let body = [-25.0, 35.0];
    let arm = [-75.0, 75.0];
    vec![
        view("body.q", ViewSpace::Body, [15.0, 55.0], body, &["leg.L", "leg.R", "torso"]),
        view("body.side", ViewSpace::Body, [55.0, 125.0], body, &["leg.L", "leg.R", "torso"]),
        view("head.q", ViewSpace::Head, [15.0, 55.0], body, &["head"]),
        view("head.side", ViewSpace::Head, [55.0, 125.0], body, &["head"]),
        view("arm.R.q", ViewSpace::ArmRight, [-40.0, 55.0], arm, &["arm.R", "hand.R"]),
        view("arm.R.side", ViewSpace::ArmRight, [55.0, 150.0], arm, &["arm.R", "hand.R"]),
        view("arm.L.q", ViewSpace::ArmLeft, [-40.0, 55.0], arm, &["arm.L", "hand.L"]),
        view("arm.L.side", ViewSpace::ArmLeft, [55.0, 150.0], arm, &["arm.L", "hand.L"]),
    ]
}

/// Chuẩn bị nhân vật để dùng bộ tranh thử: khai báo khớp hệ nhìn cho đầu và hai tay (nếu chưa
/// có), góc tranh theo phía máy ([`art_views`]) và phong cách của bộ tranh.
pub fn dress_character(c: &Character, camera_side: BodySide, look: ArtLook) -> Character {
    let mut c = c.clone();
    for (space, bone) in [
        (ViewSpace::Head, "head"),
        (ViewSpace::ArmLeft, "shoulder.L"),
        (ViewSpace::ArmRight, "shoulder.R"),
    ] {
        if c.bone(bone).is_some() && c.view_frame_bone(space).is_none() {
            c.view_frames.push(crate::model::ViewFrame {
                space,
                bone: bone.to_string(),
            });
        }
    }
    c.views = art_views(&c, camera_side, &DocRef::new(look.asset_id(), 1));
    c.style = art_style(look).doc_ref();
    c
}

/// Hộp có góc tranh của bộ tranh thử.
pub fn dress_prop(p: &Prop, look: ArtLook) -> Prop {
    let mut p = p.clone();
    p.views = box_views(&DocRef::new(look.asset_id(), 1));
    p
}

/// Góc tranh của hộp theo quy ước yaw của hệ đạo cụ (+Y của hệ là yaw 0). Mặt `front` của hộp là
/// −Y nên `box.front` là yaw `[120, 240]`; `box.side` `[60, 120]`; `box.back` và `box.side.L` là
/// góc lật gương.
pub fn box_views(asset: &DocRef) -> Vec<ViewSpec> {
    let view = |id: &str, yaw: [f64; 2], mirror: Option<&str>| ViewSpec {
        id: id.to_string(),
        space: ViewSpace::Prop,
        yaw_deg: yaw,
        // Tranh hộp vẽ ở pitch 0: một phép affine cứng chỉ khớp 8 góc hộp khi nhìn gần ngang.
        // Miền cũ [−60°, 60°] để máy cao 60° dùng tranh nhìn ngang và lệch góc hộp 87 px (review
        // M2, đúng đắn 13); ngoài [−15°, 15°] bộ chọn trả NEED_DRAWING.
        pitch_deg: [-15.0, 15.0],
        art: asset.clone(),
        approved: false,
        visible: vec!["box".to_string()],
        missing: Vec::new(),
        mirror_of: mirror.map(str::to_string),
        hysteresis_deg: 5.0,
    };
    vec![
        view("box.front", [120.0, 240.0], None),
        view("box.side", [60.0, 120.0], None),
        view("box.back", [-60.0, 60.0], Some("box.front")),
        view("box.side.L", [-120.0, -60.0], Some("box.side")),
    ]
}

// ---------------------------------------------------------------------------------------------
// Hình học 2D

fn j(u: P2) -> P2 {
    [-u[1], u[0]]
}

fn unit(v: P2) -> P2 {
    let l = curve::len(v);
    if l < 1e-12 {
        [1.0, 0.0]
    } else {
        curve::scale(v, 1.0 / l)
    }
}

fn add(a: P2, b: P2) -> P2 {
    curve::add(a, b)
}

fn mul(a: P2, k: f64) -> P2 {
    curve::scale(a, k)
}

fn sub(a: P2, b: P2) -> P2 {
    curve::sub(a, b)
}

fn pt(p: P2, w: f64) -> StrokePoint {
    StrokePoint {
        position: p,
        width: w,
        handle_in: None,
        handle_out: None,
    }
}

fn stroke(id: &str, layer: &str, role: StrokeRole, points: Vec<StrokePoint>, closed: bool) -> Stroke {
    Stroke {
        id: id.to_string(),
        layer: layer.to_string(),
        role,
        points,
        closed,
        open_ends: Vec::new(),
        corners: Vec::new(),
        anchors: Vec::new(),
        class: None,
    }
}

fn polyline(id: &str, layer: &str, pts: &[P2], w: f64, closed: bool) -> Stroke {
    stroke(
        id,
        layer,
        StrokeRole::Outer,
        pts.iter().map(|p| pt(*p, w)).collect(),
        closed,
    )
}

fn circle(c: P2, r: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

fn ellipse(c: P2, rx: f64, ry: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            [c[0] + rx * a.cos(), c[1] + ry * a.sin()]
        })
        .collect()
}

/// Bao lồi (chuỗi đơn điệu), thứ tự cố định.
fn hull(points: &[P2]) -> Vec<P2> {
    let mut p: Vec<P2> = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: P2, a: P2, b: P2| curve::cross(sub(a, o), sub(b, o));
    let mut lower: Vec<P2> = Vec::new();
    for q in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *q) <= 0.0 {
            lower.pop();
        }
        lower.push(*q);
    }
    let mut upper: Vec<P2> = Vec::new();
    for q in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *q) <= 0.0 {
            upper.pop();
        }
        upper.push(*q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Đa giác của các mẫu nét (đường bao kín ghép từ nhiều nét).
fn samples(s: &Stroke) -> Vec<P2> {
    curve::sample_stroke(s, 2.0).points
}

/// Giảm số đỉnh của đa giác mặt nạ (tối đa `max` đỉnh, giữ thứ tự).
fn thin(poly: &[P2], max: usize) -> Vec<P2> {
    if poly.len() <= max {
        return poly.to_vec();
    }
    let step = poly.len().div_ceil(max);
    poly.iter().step_by(step).copied().collect()
}

fn box_corners(center: Vec3, half: Vec3) -> Vec<Vec3> {
    (0..8)
        .map(|i| {
            let s = |bit: usize| if i & bit != 0 { 1.0 } else { -1.0 };
            Vec3::new(
                center.x + s(1) * half.x,
                center.y + s(2) * half.y,
                center.z + s(4) * half.z,
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Một tranh trước khi ghi

struct LayerArt {
    id: String,
    surface: String,
    order: i32,
    depth_bias_m: Option<f64>,
    shapes: Vec<PaintShape>,
    mask: Option<Vec<P2>>,
}

impl LayerArt {
    fn fill(id: &str, surface: &str, order: i32) -> LayerArt {
        LayerArt {
            id: id.to_string(),
            surface: surface.to_string(),
            order,
            depth_bias_m: None,
            shapes: Vec::new(),
            mask: None,
        }
    }

    fn paint(&mut self, polygon: Vec<P2>, color: &str) {
        self.shapes.push(PaintShape {
            polygon,
            color: color.to_string(),
            clear: false,
        });
    }
}

#[derive(Default)]
struct RegionArt {
    layers: Vec<LayerArt>,
    strokes: Vec<Stroke>,
    landmarks: Vec<Landmark>,
    frames: Vec<DrawingFrame>,
    joins: Vec<StrokeJoin>,
}

impl RegionArt {
    fn layer(&mut self, id: &str) -> &mut LayerArt {
        let i = self
            .layers
            .iter()
            .position(|l| l.id == id)
            .expect("lớp đã khai báo");
        &mut self.layers[i]
    }

    fn frame(&mut self, bone: &str, origin: &str, axis: &str) {
        self.frames.push(DrawingFrame {
            bone: bone.to_string(),
            origin: origin.to_string(),
            axis: axis.to_string(),
        });
    }

    fn join(&mut self, id: &str, a: (&str, EndKind), b: (&str, EndKind), kind: JoinKind) {
        let end = |(s, e): (&str, EndKind)| StrokeEnd {
            region: None,
            stroke: s.to_string(),
            end: e,
        };
        self.joins.push(StrokeJoin {
            id: id.to_string(),
            a: end(a),
            b: end(b),
            kind,
            open: None,
        });
    }

    /// Hộp bao (pixel) của mọi hình, nét (kèm nửa bề rộng) và mốc.
    fn bbox(&self) -> [f64; 4] {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut grow = |p: P2, r: f64| {
            b[0] = b[0].min(p[0] - r);
            b[1] = b[1].min(p[1] - r);
            b[2] = b[2].max(p[0] + r);
            b[3] = b[3].max(p[1] + r);
        };
        for l in &self.layers {
            for s in &l.shapes {
                for p in &s.polygon {
                    grow(*p, 0.0);
                }
            }
        }
        for s in &self.strokes {
            for p in &s.points {
                grow(p.position, p.width);
                for h in [p.handle_in, p.handle_out].into_iter().flatten() {
                    grow(h, p.width);
                }
            }
        }
        for l in &self.landmarks {
            grow(l.position, 0.0);
        }
        b
    }

    fn translate(&mut self, off: P2) {
        let mv = |p: &mut P2| {
            p[0] += off[0];
            p[1] += off[1];
        };
        for l in &mut self.layers {
            for s in &mut l.shapes {
                s.polygon.iter_mut().for_each(mv);
            }
            if let Some(m) = &mut l.mask {
                m.iter_mut().for_each(mv);
            }
        }
        for s in &mut self.strokes {
            for p in &mut s.points {
                mv(&mut p.position);
                if let Some(h) = &mut p.handle_in {
                    mv(h);
                }
                if let Some(h) = &mut p.handle_out {
                    mv(h);
                }
            }
        }
        for l in &mut self.landmarks {
            mv(&mut l.position);
        }
    }

    /// Đặt mọi thứ vào canvas có lề; trả kích thước canvas và độ dời (số nguyên).
    fn place(&mut self) -> (ImageSize, P2) {
        let b = self.bbox();
        let off = [MARGIN - b[0].floor(), MARGIN - b[1].floor()];
        self.translate(off);
        let size = ImageSize {
            width: (b[2] + off[0] + MARGIN).ceil() as u32,
            height: (b[3] + off[1] + MARGIN).ceil() as u32,
        };
        (size, off)
    }
}

// ---------------------------------------------------------------------------------------------
// Dựng vùng

struct Ctx<'a> {
    c: &'a Character,
    positions: BTreeMap<String, Vec3>,
    cam: ArtCamera,
    look: ArtLook,
    /// `H / 1,65`.
    s: f64,
    faults: &'a ArtFaults,
}

impl Ctx<'_> {
    fn p3(&self, id: &str) -> Result<Vec3, Issue> {
        self.positions.get(id).copied().ok_or_else(|| {
            Issue::block(codes::BAD_REFERENCE, "Rig thiếu khớp hoặc socket cho tranh thử")
                .ids([self.c.doc_ref().to_string(), id.to_string()])
        })
    }

    fn p(&self, id: &str) -> Result<P2, Issue> {
        Ok(self.cam.project(self.p3(id)?))
    }

    fn bone_mark(&self, id: &str) -> Result<Landmark, Issue> {
        Ok(Landmark {
            id: id.to_string(),
            position: self.p(id)?,
            bone: Some(id.to_string()),
            socket: None,
        })
    }

    fn socket_mark(&self, id: &str) -> Result<Landmark, Issue> {
        Ok(Landmark {
            id: id.to_string(),
            position: self.p(id)?,
            bone: None,
            socket: Some(id.to_string()),
        })
    }

    fn k(&self) -> f64 {
        self.cam.scale
    }
}

fn colors(owner: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    // (áo, quần, tóc, da)
    if owner == "minh" {
        ("#b0503f", "#3a4a3a", "#5a3a1a", "#e8b98f")
    } else {
        ("#3f6fb0", "#3a3a48", "#2b1d14", "#f1c9a5")
    }
}

/// Tay (vai → khuỷu → cổ tay) bọc tay áo: hai cạnh mỗi cạnh hai nét nối trơn ở khuỷu, nắp vai,
/// cổ tay áo (nét trong `cuff`) và nếp gấp (nét trong `fold`).
fn arm_region(x: &Ctx, side: BodySide, near_straight: bool) -> Result<RegionArt, Issue> {
    let sx = side.suffix();
    let (sh, el, wr) = (
        format!("shoulder.{sx}"),
        format!("elbow.{sx}"),
        format!("wrist.{sx}"),
    );
    let (s, e, w) = (x.p(&sh)?, x.p(&el)?, x.p(&wr)?);
    let k = x.k();
    let ru = 0.05 * x.s * x.look.girth() * k;
    let rf = 0.042 * x.s * x.look.girth() * k;
    let re = 0.5 * (ru + rf);
    let (u1, u2) = (unit(sub(e, s)), unit(sub(w, e)));
    let (n1, n2) = (j(u1), j(u2));
    let nsum = add(n1, n2);
    let nb = if curve::len(nsum) > 1e-9 { unit(nsum) } else { n1 };
    let te = [nb[1], -nb[0]];
    let fwd = x.cam.direction(Vec3::Y);
    let plus_front = curve::dot(n1, fwd) >= 0.0;
    let wo = x.look.outer_w();
    let wi = x.look.inner_w();
    let (shirt, _, _, _) = colors(&x.c.id);
    let mut r = RegionArt::default();
    r.layers.push(LayerArt::fill("sleeve", &format!("sleeve.{sx}"), 1));
    let name = |sgn: f64| if (sgn > 0.0) == plus_front { "front" } else { "back" };
    let mut sides: BTreeMap<i32, (Stroke, Stroke)> = BTreeMap::new();
    // Cổ tay áo: đầu ống lùi 0,12·|cổ tay − khuỷu| khỏi cổ tay (phần cổ tay giữa ống và lòng bàn
    // tay thuộc tranh bàn tay). Dữ liệu cũ (`open_cuff`) cho mảng tô chạy tới tận cổ tay.
    let cw = sub(w, mul(u2, CUFF_BACK * curve::dist(w, e)));
    let open_cuff = x.faults.open_cuff;
    let end = if open_cuff { w } else { cw };
    for sgn in [1.0, -1.0] {
        let a0 = add(s, mul(n1, ru * sgn));
        let a1 = add(e, mul(nb, re * sgn));
        let a2 = add(end, mul(n2, rf * sgn));
        let l1 = curve::dist(a0, a1);
        let l2 = curve::dist(a1, a2);
        let mut upper = stroke(
            &format!("sleeve.{}.upper", name(sgn)),
            "sleeve",
            StrokeRole::Outer,
            vec![
                StrokePoint {
                    handle_out: Some(add(a0, mul(u1, l1 / 3.0))),
                    ..pt(a0, wo)
                },
                StrokePoint {
                    handle_in: Some(sub(a1, mul(te, l1 / 3.0))),
                    ..pt(a1, wo)
                },
            ],
            false,
        );
        upper.anchors = vec![sh.clone(), el.clone()];
        let mut lower = stroke(
            &format!("sleeve.{}.lower", name(sgn)),
            "sleeve",
            StrokeRole::Outer,
            vec![
                StrokePoint {
                    handle_out: Some(add(a1, mul(te, l2 / 3.0))),
                    ..pt(a1, wo)
                },
                StrokePoint {
                    handle_in: Some(sub(a2, mul(u2, l2 / 3.0))),
                    ..pt(a2, wo)
                },
            ],
            false,
        );
        lower.anchors = vec![el.clone(), wr.clone()];
        sides.insert(sgn as i32, (upper, lower));
    }
    // Nắp vai: hai cung phần tư từ cạnh âm qua đỉnh vai tới cạnh dương.
    let b0 = sub(s, mul(n1, ru));
    let top = sub(s, mul(u1, ru));
    let a0 = add(s, mul(n1, ru));
    let kap = KAPPA * ru;
    let cap = stroke(
        "sleeve.cap",
        "sleeve",
        StrokeRole::Outer,
        vec![
            StrokePoint {
                handle_out: Some(sub(b0, mul(u1, kap))),
                ..pt(b0, wo)
            },
            StrokePoint {
                handle_in: Some(sub(top, mul(n1, kap))),
                handle_out: Some(add(top, mul(n1, kap))),
                ..pt(top, wo)
            },
            StrokePoint {
                handle_in: Some(sub(a0, mul(u1, kap))),
                ..pt(a0, wo)
            },
        ],
        false,
    );
    // Đầu ống tay: nét ngoài khép từ cạnh dương sang cạnh âm, hơi phồng về phía bàn tay; mảng tô
    // dừng đúng ở nét này (biên kín, SPEC 424). Dữ liệu cũ: nét trong lùi vào, mép tô không nét.
    let cuff = if open_cuff {
        let mut c = stroke(
            "cuff",
            "sleeve",
            StrokeRole::Inner,
            vec![
                pt(add(cw, mul(n2, rf * 0.92)), wi),
                pt(add(cw, mul(u2, rf * 0.15)), wi),
                pt(sub(cw, mul(n2, rf * 0.92)), wi),
            ],
            false,
        );
        c.class = Some("cuff".into());
        c
    } else {
        let (cp, cm) = (add(cw, mul(n2, rf)), sub(cw, mul(n2, rf)));
        let mid = add(cw, mul(u2, rf * 0.15));
        let mut c = stroke(
            "cuff",
            "sleeve",
            StrokeRole::Outer,
            vec![
                StrokePoint {
                    handle_out: Some(add(cp, mul(u2, rf * 0.1))),
                    ..pt(cp, wo)
                },
                StrokePoint {
                    handle_in: Some(add(mid, mul(n2, rf * 0.5))),
                    handle_out: Some(sub(mid, mul(n2, rf * 0.5))),
                    ..pt(mid, wo)
                },
                StrokePoint {
                    handle_in: Some(add(cm, mul(u2, rf * 0.1))),
                    ..pt(cm, wo)
                },
            ],
            false,
        );
        c.anchors = vec![wr.clone()];
        c
    };
    // Hình tô: nắp → cạnh dương → (đầu ống) → cạnh âm ngược.
    let (pu, pl) = &sides[&1];
    let (mu, ml) = &sides[&-1];
    let mut poly = samples(&cap);
    poly.extend(samples(pu));
    poly.extend(samples(pl));
    if !open_cuff {
        poly.extend(samples(&cuff));
    }
    let mut back: Vec<P2> = samples(mu);
    back.extend(samples(ml));
    back.reverse();
    poly.extend(back);
    r.layer("sleeve").paint(poly.clone(), shirt);
    r.layer("sleeve").mask = Some(thin(&poly, 64));
    if near_straight && x.faults.alpha_hole {
        r.layer("sleeve").shapes.push(PaintShape {
            polygon: ellipse(e, 5.0, 3.5, 24),
            color: "#000000".into(),
            clear: true,
        });
    }
    // Nối: nắp ↔ hai cạnh, cạnh trên ↔ cạnh dưới (trơn tại khuỷu).
    let (np, nm) = (name(1.0), name(-1.0));
    r.join(
        &format!("cap.{np}"),
        ("sleeve.cap", EndKind::End),
        (&pu.id, EndKind::Start),
        JoinKind::Smooth,
    );
    r.join(
        &format!("cap.{nm}"),
        ("sleeve.cap", EndKind::Start),
        (&mu.id, EndKind::Start),
        JoinKind::Smooth,
    );
    for (u, l) in [(pu, pl), (mu, ml)] {
        let side_name = if u.id.contains("front") { "front" } else { "back" };
        r.join(
            &format!("elbow.{side_name}"),
            (&u.id, EndKind::End),
            (&l.id, EndKind::Start),
            JoinKind::Smooth,
        );
    }
    if !open_cuff {
        // Góc nhọn có chủ ý giữa cạnh ống tay và nét đầu ống.
        r.join("cuff.plus", (&pl.id, EndKind::End), ("cuff", EndKind::Start), JoinKind::Corner);
        r.join("cuff.minus", (&ml.id, EndKind::End), ("cuff", EndKind::End), JoinKind::Corner);
    }
    // Nếp gấp ở mặt sau khuỷu.
    let sb = if plus_front { -1.0 } else { 1.0 };
    let pb1 = add(e, mul(nb, re * sb));
    let inward = mul(nb, -sb);
    let open = x.look == ArtLook::InkTall && !x.faults.undeclared_gap;
    let gapped = x.look == ArtLook::InkTall || x.faults.undeclared_gap;
    let f0 = if gapped { add(pb1, mul(inward, 2.0 * wo)) } else { pb1 };
    let f1 = add(add(f0, mul(inward, 0.3 * re)), mul(te, 0.08 * re));
    let f2 = add(add(f0, mul(inward, 0.55 * re)), mul(te, 0.25 * re));
    let mut fold = stroke(
        "fold",
        "sleeve",
        StrokeRole::Inner,
        vec![pt(f0, wo), pt(f1, 0.5 * (wo + wi)), pt(f2, wi)],
        false,
    );
    fold.class = Some("fold".into());
    if x.look == ArtLook::InkTall {
        fold.open_ends = vec!["fold.end".into()];
    }
    let back_upper = if pu.id.contains("back") { pu.id.clone() } else { mu.id.clone() };
    r.join(
        "fold.open",
        ("fold", EndKind::Start),
        (&back_upper, EndKind::End),
        JoinKind::Corner,
    );
    if open {
        if let Some(jn) = r.joins.last_mut() {
            jn.open = Some("fold.end".into());
        }
    }
    let mut strokes = vec![cap, pu.clone(), pl.clone(), mu.clone(), ml.clone(), cuff, fold];
    if near_straight && x.faults.joint_ring {
        strokes.push(polyline("elbow.ring", "sleeve", &circle(e, 0.8 * re, 24), wo, true));
    }
    if near_straight && x.faults.exposed_joint {
        let seam = [add(e, mul(nb, 0.9 * re)), sub(e, mul(nb, 0.9 * re))];
        strokes.push(polyline("sleeve.seam", "sleeve", &seam, wo, false));
    }
    r.strokes = strokes;
    r.landmarks = vec![x.bone_mark(&sh)?, x.bone_mark(&el)?, x.bone_mark(&wr)?];
    r.frame(&sh, &sh, &el);
    r.frame(&el, &el, &wr);
    Ok(r)
}

/// Bàn tay ở tư thế nghỉ: lớp `palm` và lớp `fingers` (bề mặt `fingers.front`); mở hoặc nắm.
fn hand_region(x: &Ctx, side: BodySide, grip: bool) -> Result<RegionArt, Issue> {
    let sx = side.suffix();
    let (wr, gr) = (format!("wrist.{sx}"), format!("grip.{sx}"));
    let (w, g) = (x.p(&wr)?, x.p(&gr)?);
    let u = unit(sub(g, w));
    let n = j(u);
    let h = curve::dist(w, g).max(1.0);
    let pw = 0.42 * h * x.look.girth();
    // Cổ tay lộ giữa đầu ống tay áo và lòng bàn tay: lòng bàn tay kéo về tới đúng đầu ống (lùi
    // `CUFF_BACK`·cẳng tay; dữ liệu cũ dừng ở −0,05·h), có viền, nên chỗ nối không lộ nền.
    let fore = curve::dist(w, x.p(&format!("elbow.{sx}"))?);
    let back = if x.faults.open_cuff { -0.05 } else { -(CUFF_BACK * fore) / h };
    let half = 0.7;
    let wo = x.look.outer_w();
    let (_, _, _, skin) = colors(&x.c.id);
    let mut r = RegionArt::default();
    r.layers.push(LayerArt::fill("palm", "palm", 1));
    r.layers.push(LayerArt::fill("fingers", "fingers.front", 2));
    let at = |a: f64, b: f64| add(add(w, mul(u, a * h)), mul(n, b * pw));
    let palm = vec![
        at(back, half),
        at(0.35, 0.95),
        at(1.15, 1.0),
        at(1.2, 0.0),
        at(1.15, -1.0),
        at(0.35, -0.95),
        at(back, -half),
    ];
    r.layer("palm").paint(palm.clone(), skin);
    r.layer("palm").mask = Some(palm.clone());
    r.strokes.push(polyline("palm.outline", "palm", &palm, wo, true));
    let mut fingers: Vec<(String, Vec<P2>)> = Vec::new();
    if grip {
        fingers.push((
            "fingers.outline".into(),
            vec![
                at(0.7, 1.1),
                at(1.55, 1.12),
                at(1.65, 0.0),
                at(1.55, -1.12),
                at(0.7, -1.1),
                at(0.62, 0.0),
            ],
        ));
        fingers.push((
            "thumb".into(),
            vec![at(0.45, 0.9), at(0.95, 0.75), at(1.0, 0.35), at(0.5, 0.55)],
        ));
    } else {
        for (i, c) in [-0.72, -0.24, 0.24, 0.72].iter().enumerate() {
            let len = if i == 0 || i == 3 { 0.6 } else { 0.75 };
            fingers.push((
                format!("finger.{i}"),
                vec![
                    at(1.1, c - 0.2),
                    at(1.1 + len, c - 0.18),
                    at(1.15 + len, *c),
                    at(1.1 + len, c + 0.18),
                    at(1.1, c + 0.2),
                ],
            ));
        }
        fingers.push((
            "thumb".into(),
            vec![at(0.35, 0.9), at(0.75, 1.45), at(0.85, 1.35), at(0.6, 0.8)],
        ));
    }
    let mut all = Vec::new();
    for (id, poly) in fingers {
        r.layer("fingers").paint(poly.clone(), skin);
        all.extend(poly.iter().copied());
        r.strokes.push(polyline(&id, "fingers", &poly, wo, true));
    }
    r.layer("fingers").mask = Some(hull(&all));
    r.landmarks = vec![x.bone_mark(&wr)?, x.socket_mark(&gr)?];
    r.frame(&wr, &wr, &gr);
    Ok(r)
}

fn torso_region(x: &Ctx) -> Result<RegionArt, Issue> {
    let s = x.s;
    let sh = x.p3("shoulder.R")?.z;
    let hip = x.p3("hips")?.z;
    let half_top = x.p3("shoulder.R")?.x.abs() + 0.035 * s * x.look.girth();
    let half_bot = x.p3("hip.R")?.x.abs() + 0.07 * s * x.look.girth();
    let mut pts = box_corners(
        Vec3::new(0.0, 0.0, sh + 0.03 * s),
        Vec3::new(half_top, 0.1 * s, 0.0),
    );
    pts.extend(box_corners(
        Vec3::new(0.0, 0.0, hip - 0.06 * s),
        Vec3::new(half_bot, 0.09 * s, 0.0),
    ));
    let poly = hull(&pts.iter().map(|p| x.cam.project(*p)).collect::<Vec<_>>());
    let (shirt, ..) = colors(&x.c.id);
    let mut r = RegionArt::default();
    r.layers.push(LayerArt::fill("shirt", "shirt", 1));
    r.layer("shirt").paint(poly.clone(), shirt);
    r.layer("shirt").mask = Some(poly.clone());
    r.strokes
        .push(polyline("torso.outline", "shirt", &poly, x.look.outer_w(), true));
    r.landmarks = vec![
        x.bone_mark("hips")?,
        x.bone_mark("chest")?,
        x.bone_mark("shoulder.L")?,
        x.bone_mark("shoulder.R")?,
    ];
    r.frame("chest", "hips", "chest");
    Ok(r)
}

/// Một chân (hông → gối → cổ chân, bàn chân theo khung gối): lớp `pants`, nét `leg.X.outline`,
/// khung của chính chân đó.
fn leg_region(x: &Ctx, side: BodySide) -> Result<RegionArt, Issue> {
    let s = x.s * x.look.girth();
    let (_, pants, ..) = colors(&x.c.id);
    let mut r = RegionArt::default();
    r.layers.push(LayerArt::fill("pants", "pants", 1));
    let mut all = Vec::new();
    {
        let sx = side.suffix();
        let mut pts = Vec::new();
        for (j, half) in [("hip", 0.075), ("knee", 0.055), ("ankle", 0.045)] {
            let c = x.p3(&format!("{j}.{sx}"))?;
            pts.extend(box_corners(c, Vec3::new(half * s, half * s, 0.0)));
        }
        for sock in ["heel", "toe"] {
            let c = x.p3(&format!("{sock}.{sx}"))?;
            pts.extend(box_corners(c, Vec3::new(0.04 * s, 0.02 * s, 0.0)));
        }
        let poly = hull(&pts.iter().map(|p| x.cam.project(*p)).collect::<Vec<_>>());
        r.layer("pants").paint(poly.clone(), pants);
        all.extend(poly.iter().copied());
        r.strokes.push(polyline(
            &format!("leg.{sx}.outline"),
            "pants",
            &poly,
            x.look.outer_w(),
            true,
        ));
    }
    r.layer("pants").mask = Some(hull(&all));
    let side = side.suffix();
    for j in ["hip", "knee", "ankle"] {
        r.landmarks.push(x.bone_mark(&format!("{j}.{side}"))?);
    }
    r.landmarks.push(x.socket_mark(&format!("toe.{side}"))?);
    r.frame(&format!("hip.{side}"), &format!("hip.{side}"), &format!("knee.{side}"));
    r.frame(&format!("knee.{side}"), &format!("knee.{side}"), &format!("ankle.{side}"));
    Ok(r)
}

/// Đầu: tóc sau, mặt, tóc trước (ngôi tóc lệch về bên cơ thể của nhân vật — dấu nhận dạng, nên
/// tranh hai phía không phải ảnh lật của nhau).
fn head_region(x: &Ctx, part_side: BodySide) -> Result<RegionArt, Issue> {
    let head = x.p3("head")?;
    let h = x.c.height;
    let rh = (h - head.z) / 2.1 * if x.look == ArtLook::Chibi { 1.1 } else { 1.0 };
    let center = Vec3::new(head.x, head.y, h - rh);
    let c2 = x.cam.project(center);
    let k = x.k();
    let (_, _, hair, skin) = colors(&x.c.id);
    let wo = x.look.outer_w();
    let wi = x.look.inner_w();
    let s = x.s;
    let mut r = RegionArt::default();
    let mut back = LayerArt::fill("hair.back", "hair.back", 0);
    back.depth_bias_m = Some(0.06 * s);
    let mut front = LayerArt::fill("hair.front", "hair.front", 2);
    front.depth_bias_m = Some(if x.faults.hair_over_hand { -0.25 * s } else { -0.02 * s });
    r.layers.push(back);
    r.layers.push(LayerArt::fill("face", "skin.face", 1));
    r.layers.push(front);
    // Tóc sau: tròn lớn hơn, lệch về phía sau đầu.
    let back_c = add(c2, x.cam.direction(Vec3::new(0.0, -0.18 * rh, 0.06 * rh)));
    let hb = circle(back_c, 1.08 * rh * k, 48);
    r.layer("hair.back").paint(hb.clone(), hair);
    r.layer("hair.back").mask = Some(thin(&hb, 48));
    r.strokes.push(polyline("hair.back.outline", "hair.back", &hb, wo, true));
    // Cổ: từ mép trên của thân (vai + 0,03·s, như `torso_region`) lên tới tâm đầu, cùng lớp da
    // mặt, có nét hai bên. Dữ liệu cũ bắt đầu từ mốc ngực (đè mép trên của áo) và không có nét.
    let chest = x.p("chest")?;
    let neck_base = x.cam.project(Vec3::new(head.x, head.y, x.p3("shoulder.R")?.z + 0.03 * s));
    let nw = 0.32 * rh * k;
    r.layer("face").paint(
        vec![
            [neck_base[0] - nw, neck_base[1]],
            [neck_base[0] + nw, neck_base[1]],
            [c2[0] + nw, c2[1]],
            [c2[0] - nw, c2[1]],
        ],
        skin,
    );
    let rr = rh * k;
    let chin = (rr * rr - nw * nw).max(0.0).sqrt();
    for (id, sg) in [("neck.left", -1.0), ("neck.right", 1.0)] {
        let pts = [
            [neck_base[0] + sg * nw, neck_base[1]],
            [c2[0] + sg * nw, c2[1] + chin],
        ];
        r.strokes.push(polyline(id, "face", &pts, wo, false));
    }
    let face = circle(c2, rh * k, 48);
    r.layer("face").paint(face.clone(), skin);
    let mut skin_pts = face.clone();
    skin_pts.extend([[neck_base[0] - nw, neck_base[1]], [neck_base[0] + nw, neck_base[1]]]);
    r.layer("face").mask = Some(thin(&hull(&skin_pts), 48));
    r.strokes.push(polyline("face.outline", "face", &face, wo, true));
    // Tóc trước: chỏm trên của mặt, cắt ở 0,2·rh trên tâm, ngôi tóc khoét ở phía `part_side`.
    let cut = c2[1] - 0.2 * rh * k;
    let mut fr: Vec<P2> = circle(c2, 1.03 * rh * k, 64)
        .into_iter()
        .filter(|p| p[1] <= cut)
        .collect();
    fr.sort_by(|a, b| {
        let aa = (a[1] - c2[1]).atan2(a[0] - c2[0]);
        let bb = (b[1] - c2[1]).atan2(b[0] - c2[0]);
        aa.total_cmp(&bb)
    });
    let part3 = Vec3::new(side_sign(part_side) * 0.45 * rh, 0.55 * rh, 0.7 * rh);
    let part = x.cam.project(center + part3);
    let mut fringe = fr.clone();
    if x.cam.toward(part3) > 0.0 && fr.len() >= 2 {
        // Khoét chữ V ở ngôi tóc: chèn điểm thấp hơn vào đúng vị trí theo X.
        let pos = fringe
            .iter()
            .position(|p| p[0] > part[0])
            .unwrap_or(fringe.len());
        let _ = pos;
        let notch = [part[0], part[1] + 0.12 * rh * k];
        // Chân tóc mái đi từ đầu phải sang trái qua ngôi tóc.
        fringe.push([fr[fr.len() - 1][0], cut + 0.08 * rh * k]);
        fringe.push(notch);
        fringe.push([fr[0][0], cut + 0.08 * rh * k]);
        r.layer("hair.front").paint(fringe.clone(), hair);
        let slit = vec![
            [part[0] - 0.05 * rh * k, cut - 0.1 * rh * k],
            [part[0] + 0.05 * rh * k, cut - 0.1 * rh * k],
            [part[0], part[1] - 0.25 * rh * k],
        ];
        r.layer("hair.front").shapes.push(PaintShape {
            polygon: slit.clone(),
            color: "#000000".into(),
            clear: true,
        });
        // Khe ngôi tóc có viền (mép tóc quanh khe trước không có nét).
        r.strokes.push(polyline("hair.part", "hair.front", &slit, wi, true));
    } else {
        r.layer("hair.front").paint(fringe.clone(), hair);
    }
    // Lỗi cài `hair_over_hand`: thêm lọn tóc dài từ đầu xuống quá ngực ở lớp tóc trước (vốn bị
    // đẩy lên trước bằng `depthBiasM`), để ở cả hai tỷ lệ tóc thật sự chồng tay/cánh tay trên ảnh
    // (chibi tay ngắn không bao giờ chạm tóc mái; review M2, đặc tả M6).
    let mut fringe_pts = fringe.clone();
    if x.faults.hair_over_hand {
        let below = chest[1] + 0.6 * (chest[1] - c2[1]).abs();
        let half = 0.55 * rh * k;
        let lock = vec![
            [c2[0] - half, c2[1]],
            [c2[0] + half, c2[1]],
            [c2[0] + half, below],
            [c2[0] - half, below],
        ];
        r.layer("hair.front").paint(lock.clone(), hair);
        r.strokes
            .push(polyline("hair.lock.outline", "hair.front", &lock, wo, true));
        fringe_pts.extend(lock);
    }
    // Nét viền theo chính đa giác tóc mái (lõm, có khía ngôi); dữ liệu cũ vẽ theo bao lồi nên một
    // dây cung cắt ngang trán và mép tóc mái không có nét. Mặt nạ vẫn là bao lồi.
    r.layer("hair.front").mask = Some(thin(&hull(&fringe_pts), 48));
    r.strokes
        .push(polyline("hair.front.outline", "hair.front", &fringe, wo, true));
    // Mắt và miệng (nét trong `face`) — chỉ khi quay về phía máy.
    for (id, v) in [
        ("eye.L", Vec3::new(-0.35, 0.85, 0.05)),
        ("eye.R", Vec3::new(0.35, 0.85, 0.05)),
        ("mouth", Vec3::new(0.0, 0.88, -0.45)),
    ] {
        let d = v.normalized().unwrap_or(Vec3::Y);
        if x.cam.toward(d) < 0.2 {
            continue;
        }
        let p = x.cam.project(center + d * rh);
        let l = if id == "mouth" { 0.14 } else { 0.1 } * rh * k;
        let mut st = stroke(
            id,
            "face",
            StrokeRole::Inner,
            vec![
                pt([p[0] - l, p[1]], wi),
                pt([p[0], p[1] + if id == "mouth" { 0.25 } else { -0.2 } * l], wi),
                pt([p[0] + l, p[1]], wi),
            ],
            false,
        );
        st.class = Some("face".into());
        r.strokes.push(st);
    }
    r.landmarks = vec![x.bone_mark("chest")?, x.bone_mark("head")?];
    r.frame("head", "chest", "head");
    Ok(r)
}

fn box_region(prop: &Prop, cam: &ArtCamera, look: ArtLook) -> RegionArt {
    let c = prop.collision.center;
    let half = prop.collision.half_extents;
    let corners = box_corners(c, half);
    let poly = hull(&corners.iter().map(|p| cam.project(*p)).collect::<Vec<_>>());
    let mut r = RegionArt::default();
    r.layers.push(LayerArt::fill("box", "box", 1));
    r.layer("box").paint(poly.clone(), "#c8a165");
    r.layer("box").mask = Some(poly.clone());
    r.strokes
        .push(polyline("box.outline", "box", &poly, look.outer_w(), true));
    let mark = |id: &str, p: Vec3| Landmark {
        id: id.to_string(),
        position: cam.project(p),
        bone: None,
        socket: Some(id.to_string()),
    };
    r.landmarks.push(mark(crate::model::PROP_CENTER_LANDMARK, c));
    for (i, p) in corners.iter().enumerate() {
        r.landmarks.push(mark(&format!("@corner{i}"), *p));
    }
    for s in &prop.sockets {
        r.landmarks.push(mark(&s.id, c + s.offset));
    }
    r.frame("box", crate::model::PROP_CENTER_LANDMARK, "@corner7");
    r
}

// ---------------------------------------------------------------------------------------------
// Ghép bộ tranh

fn rasterize_layer(size: &ImageSize, shapes: &[PaintShape]) -> Result<Rgba8, Issue> {
    let mut img = Rgba8::transparent(size.width, size.height);
    for s in shapes {
        if s.clear {
            raster::clear_polygon(&mut img, &s.polygon);
        } else {
            let rgb = raster::parse_hex(&s.color).ok_or_else(|| {
                Issue::block(codes::BAD_VALUE, "Màu tô của tranh thử không phải #rrggbb")
                    .evidence(s.color.clone())
            })?;
            raster::fill_polygon(&mut img, &s.polygon, rgb);
        }
    }
    Ok(img)
}

struct Builder<'a> {
    style: Style,
    asset: DocRef,
    faults: &'a ArtFaults,
    drawings: Vec<ArtSetDrawing>,
    paints: BTreeMap<(String, String), Vec<PaintShape>>,
    strokes: BTreeMap<String, Vec<Stroke>>,
    cameras: BTreeMap<String, ArtCamera>,
    images: BTreeMap<String, Rgba8>,
}

struct Spec {
    id: String,
    owner: DocRef,
    view: String,
    space: ViewSpace,
    region: String,
    domain: DrawingDomain,
    mirror: MirrorPolicy,
    corrective_of: Option<CorrectiveOf>,
}

impl Builder<'_> {
    /// Đặt vùng vào canvas, raster hóa, và thêm tranh vào bộ. Trả (canvas, tranh tạm để dựng
    /// lưới) cho người gọi cần chọn đỉnh lưới.
    fn add(&mut self, spec: Spec, mut r: RegionArt, mut cam: ArtCamera) -> Result<Drawing, Issue> {
        let (canvas, off) = r.place();
        cam.offset = off;
        let strokes: Vec<Stroke> = r.strokes.iter().map(svg::normalize_stroke).collect();
        let mut layers = Vec::new();
        let mut dlayers = Vec::new();
        let mut masks = Vec::new();
        for l in &r.layers {
            let file = format!("{}/{}.png", spec.id, l.id);
            let img = rasterize_layer(&canvas, &l.shapes)?;
            self.images.insert(file.clone(), img);
            self.paints
                .insert((spec.id.clone(), l.id.clone()), l.shapes.clone());
            layers.push(ArtSetLayer {
                id: l.id.clone(),
                surface: l.surface.clone(),
                kind: LayerKind::Fill,
                order: l.order,
                file,
                parent: None,
                depth_bias_m: l.depth_bias_m,
            });
            dlayers.push(DrawingLayer {
                id: l.id.clone(),
                surface: l.surface.clone(),
                kind: LayerKind::Fill,
                order: l.order,
                parent: None,
                pixels: None,
                depth_bias_m: l.depth_bias_m,
            });
            if let Some(m) = &l.mask {
                masks.push(Mask {
                    id: format!("{}.mask", l.id),
                    layer: l.id.clone(),
                    surface: l.surface.clone(),
                    polygon: m.clone(),
                    pixels: None,
                });
            }
        }
        let ref_h = self.style.reference_height_px;
        let ad = ArtSetDrawing {
            id: spec.id.clone(),
            version: 1,
            owner: spec.owner.clone(),
            view: spec.view.clone(),
            space: spec.space,
            region: spec.region.clone(),
            canvas: canvas.clone(),
            reference_height_px: ref_h,
            layers,
            strokes: Some(format!("{}/strokes.svg", spec.id)),
            landmarks: r.landmarks.clone(),
            frames: r.frames.clone(),
            masks: masks.clone(),
            mesh: ArtSetMesh::Auto { cell_px: MESH_CELL_PX },
            domain: spec.domain.clone(),
            mirror_policy: spec.mirror,
            correctives: Vec::new(),
            joins: r.joins.clone(),
            exceptions: Vec::new(),
            corrective_of: spec.corrective_of.clone(),
            approval: Approval::Draft,
        };
        let temp = Drawing {
            id: spec.id.clone(),
            version: 1,
            owner: spec.owner,
            view: spec.view,
            region: spec.region,
            asset: self.asset.clone(),
            style: self.style.doc_ref(),
            canvas,
            reference_height_px: ref_h,
            layers: dlayers,
            strokes: strokes.clone(),
            landmarks: r.landmarks,
            masks,
            mesh: None,
            domain: spec.domain,
            mirror_policy: spec.mirror,
            correctives: Vec::new(),
            exceptions: Vec::new(),
            approval: Approval::Draft,
            frames: r.frames,
            joins: r.joins,
            corrective_of: spec.corrective_of,
        };
        self.strokes.insert(spec.id.clone(), strokes);
        self.cameras.insert(spec.id.clone(), cam);
        self.drawings.push(ad);
        Ok(temp)
    }

    /// Lưới tự động của tranh vừa thêm, dựng y như lúc nhập (cùng ảnh, nét, mốc, cạnh ô).
    fn mesh_of(&self, d: &Drawing) -> Result<crate::model::DeformMesh, Issue> {
        let imgs: Vec<(&str, &Rgba8)> = d
            .layers
            .iter()
            .filter_map(|l| {
                self.images
                    .get(&format!("{}/{}.png", d.id, l.id))
                    .map(|i| (l.id.as_str(), i))
            })
            .collect();
        mesh::auto_mesh(d, &imgs, MESH_CELL_PX)
    }
}

fn fk_positions(c: &Character, pose: &Pose) -> Result<BTreeMap<String, Vec3>, Issue> {
    let fk = solve_fk(c, &Transform::IDENTITY, pose)?;
    let mut out = fk.positions();
    for s in &c.sockets {
        if let Some(p) = fk.socket(&s.id) {
            out.insert(s.id.clone(), p.translation);
        }
    }
    Ok(out)
}

fn bent_pose(side: BodySide) -> Result<Pose, Issue> {
    elbow_pose(side, BENT_ELBOW_DEG)
}

fn elbow_pose(side: BodySide, deg: f64) -> Result<Pose, Issue> {
    let q = Quat::from_axis_angle(Vec3::X, deg.to_radians())
        .ok_or_else(|| Issue::block(codes::BAD_VALUE, "Không dựng được quaternion gập khuỷu"))?;
    let mut pose = Pose::new();
    pose.insert(format!("elbow.{}", side.suffix()), q);
    Ok(pose)
}

/// Chiều gập trên canvas của khuỷu `side` dưới camera `cam` (gập thử 60°).
fn bend_sign(c: &Character, side: BodySide, cam: &ArtCamera) -> Result<i8, Issue> {
    let q = Quat::from_axis_angle(Vec3::X, 60f64.to_radians())
        .ok_or_else(|| Issue::block(codes::BAD_VALUE, "Không dựng được quaternion gập khuỷu"))?;
    let mut pose = Pose::new();
    pose.insert(format!("elbow.{}", side.suffix()), q);
    let pos = fk_positions(c, &pose)?;
    let sx = side.suffix();
    let get = |id: String| pos.get(&id).map(|p| cam.project(*p));
    let (Some(s), Some(e), Some(w)) = (
        get(format!("shoulder.{sx}")),
        get(format!("elbow.{sx}")),
        get(format!("wrist.{sx}")),
    ) else {
        return Err(Issue::block(codes::BAD_REFERENCE, "Rig thiếu khớp tay cho tranh thử"));
    };
    Ok(if curve::cross(sub(e, s), sub(w, e)) >= 0.0 { 1 } else { -1 })
}

fn base_asset(look: ArtLook, faults: &ArtFaults) -> ArtSetAsset {
    let unknown = faults.rights_unknown;
    ArtSetAsset {
        id: look.asset_id().to_string(),
        version: 1,
        author: "fixture::art (sinh bằng mã trong repo)".into(),
        rights_holder: "Dự án 2D Animation Studio".into(),
        license: "project-owned".into(),
        license_evidence: "Sinh tất định bằng mã trong repo; không dùng nguồn ngoài".into(),
        attribution: TEST_ART_NOTE.into(),
        acquired: None,
        provenance: Provenance::ProjectGenerated,
        rights: Rights {
            adapt: if unknown { RightState::Unknown } else { RightState::Yes },
            commercial_film: if unknown { RightState::Unknown } else { RightState::Yes },
            redistribute_source: RightState::Yes,
            external_inference: RightState::No,
            train: RightState::No,
        },
        approval: Approval::Draft,
        tags: vec!["tranh-thu".into(), "chua-duyet-my-thuat".into()],
        sources: Vec::new(),
    }
}

/// Dựng bộ tranh thử cho `cast` (và hộp nếu có `prop`). Tất định: cùng đầu vào cho cùng byte.
pub fn test_art(
    look: ArtLook,
    p: &Proportions,
    cast: &[CastMember],
    prop: Option<&Prop>,
    faults: &ArtFaults,
) -> Result<TestArt, Issue> {
    let style = art_style(look);
    let asset = DocRef::new(look.asset_id(), 1);
    let mut b = Builder {
        style: style.clone(),
        asset: asset.clone(),
        faults,
        drawings: Vec::new(),
        paints: BTreeMap::new(),
        strokes: BTreeMap::new(),
        cameras: BTreeMap::new(),
        images: BTreeMap::new(),
    };
    let mut views = BTreeMap::new();
    let mut flats = Vec::new();
    for m in cast {
        let c = m.character;
        let k = style.reference_height_px / c.height;
        let s = c.height / 1.65;
        let cs = m.camera_side;
        let near = cs;
        let far = cs.opposite();
        let owner = c.doc_ref();
        let vlist = art_views(c, cs, &asset);
        let vdom = |id: &str| -> Result<ViewSpec, Issue> {
            vlist.iter().find(|v| v.id == id).cloned().ok_or_else(|| {
                Issue::block(codes::BAD_REFERENCE, "Thiếu góc tranh thử").id(id.to_string())
            })
        };
        for (vname, yaw) in [("q", Q_YAW_DEG), ("side", SIDE_YAW_DEG)] {
            let yaw = side_sign(cs) * yaw;
            let cam0 = |pose: Pose| ArtCamera {
                yaw_deg: yaw,
                scale: k,
                offset: [0.0, 0.0],
                pose,
            };
            let ctx = |pose: Pose| -> Result<Ctx, Issue> {
                Ok(Ctx {
                    c,
                    positions: fk_positions(c, &pose)?,
                    cam: cam0(pose),
                    look,
                    s,
                    faults,
                })
            };
            let rest = ctx(Pose::new())?;
            let spec = |id: String, view: &ViewSpec, region: &str, poses, grips| Spec {
                id,
                owner: owner.clone(),
                view: view.id.clone(),
                space: view.space,
                region: region.to_string(),
                domain: DrawingDomain {
                    yaw_deg: view.yaw_deg,
                    pitch_deg: view.pitch_deg,
                    poses,
                    grips,
                },
                mirror: MirrorPolicy::Forbid,
                corrective_of: None,
            };
            // Thân, chân, đầu.
            let body = vdom(&format!("body.{vname}"))?;
            let head = vdom(&format!("head.{vname}"))?;
            b.add(
                spec(format!("{}.torso.{vname}", c.id), &body, "torso", vec![], vec![]),
                torso_region(&rest)?,
                rest.cam.clone(),
            )?;
            // Mỗi chân một tranh vùng riêng (một lưới, một chuỗi khung): hai chuỗi khung không nối
            // nhau trong một lưới liền làm tam giác bắc qua khe hai chân bị lộn khi máy xoay khỏi
            // góc đã vẽ (MESH_FLIP chân ở máy side, chẩn đoán T02 (a)).
            for side in [BodySide::Left, BodySide::Right] {
                let sx = side.suffix();
                b.add(
                    spec(format!("{}.leg.{sx}.{vname}", c.id), &body, &format!("leg.{sx}"), vec![], vec![]),
                    leg_region(&rest, side)?,
                    rest.cam.clone(),
                )?;
            }
            let part = c.handedness.unwrap_or(BodySide::Right);
            b.add(
                spec(format!("{}.head.{vname}", c.id), &head, "head", vec![], vec![]),
                head_region(&rest, part)?,
                rest.cam.clone(),
            )?;
            // Tay gần: duỗi và gập sâu.
            let ns = near.suffix();
            let arm_near = vdom(&format!("arm.{ns}.{vname}"))?;
            let sign = bend_sign(c, near, &rest.cam)?;
            let pose_dom = |range: [f64; 2], side: BodySide, sign: i8| PoseDomain {
                joint: format!("elbow.{}", side.suffix()),
                angle_deg: range,
                bend_sign: Some(sign),
            };
            let straight_id = format!("{}.arm.{ns}.{vname}.straight", c.id);
            let mid_id = format!("{}.arm.{ns}.{vname}.mid", c.id);
            let bent_id = format!("{}.arm.{ns}.{vname}.bent", c.id);
            let region = format!("arm.{ns}");
            let straight = b.add(
                spec(
                    straight_id.clone(),
                    &arm_near,
                    &region,
                    vec![pose_dom([0.0, 55.0], near, sign)],
                    vec![],
                ),
                arm_region(&rest, near, true)?,
                rest.cam.clone(),
            )?;
            // Hình bù phồng khuỷu: dời các đỉnh lưới phía ngoài khuỷu ra 0,15 bán kính.
            let mesh = b.mesh_of(&straight)?;
            let e = straight
                .landmark(&format!("elbow.{ns}"))
                .map(|l| l.position)
                .unwrap_or([0.0, 0.0]);
            let sp = straight.landmark(&format!("shoulder.{ns}")).map(|l| l.position);
            let wp = straight.landmark(&format!("wrist.{ns}")).map(|l| l.position);
            let mut offsets = Vec::new();
            if let (Some(sp), Some(wp)) = (sp, wp) {
                let u = unit(sub(wp, sp));
                let n = j(u);
                let fwd = rest.cam.direction(Vec3::Y);
                // Mặt sau của khuỷu (ngoài chiều gập) ngược phía trước.
                let out = if curve::dot(n, fwd) >= 0.0 { mul(n, -1.0) } else { n };
                let re = 0.046 * s * look.girth() * k;
                for (i, v) in mesh.vertices.iter().enumerate() {
                    let d = sub(v.rest, e);
                    if curve::len(d) < 1.3 * re && curve::dot(d, out) > 0.4 * re {
                        offsets.push(LandmarkOffset {
                            target: format!("vertex:{i}"),
                            delta: mul(out, 0.15 * re),
                        });
                    }
                }
            }
            if let Some(d) = b.drawings.last_mut() {
                d.correctives = vec![
                    DrawingCorrective {
                        id: "elbow.bulge".into(),
                        joint: format!("elbow.{ns}"),
                        angle_deg: [45.0, 95.0],
                        offsets,
                        width_scale: 1.0,
                        replacement: None,
                        approved: false,
                    },
                    DrawingCorrective {
                        id: "elbow.mid".into(),
                        joint: format!("elbow.{ns}"),
                        angle_deg: [45.0, 105.0],
                        offsets: Vec::new(),
                        width_scale: 1.0,
                        replacement: Some(DocRef::new(mid_id.clone(), 1)),
                        approved: false,
                    },
                ];
            }
            // Gập vừa: vẽ ở `MID_ELBOW_DEG`, thay tranh duỗi khi gập vừa; hình bù thay thế trỏ tiếp
            // sang tranh gập sâu.
            let mid_ctx = ctx(elbow_pose(near, MID_ELBOW_DEG)?)?;
            let mut mid_spec = spec(
                mid_id.clone(),
                &arm_near,
                &region,
                vec![pose_dom([45.0, 105.0], near, sign)],
                vec![],
            );
            mid_spec.corrective_of = Some(CorrectiveOf {
                base: DocRef::new(straight_id.clone(), 1),
                reason: ReplaceReason::Topology,
            });
            b.add(
                mid_spec,
                arm_region(&mid_ctx, near, false)?,
                mid_ctx.cam.clone(),
            )?;
            if let Some(d) = b.drawings.last_mut() {
                d.correctives = vec![DrawingCorrective {
                    id: "elbow.deep".into(),
                    joint: format!("elbow.{ns}"),
                    angle_deg: [85.0, 150.0],
                    offsets: Vec::new(),
                    width_scale: 1.0,
                    replacement: Some(DocRef::new(bent_id.clone(), 1)),
                    approved: false,
                }];
            }
            let bent_ctx = ctx(bent_pose(near)?)?;
            let mut bent_spec = spec(
                bent_id.clone(),
                &arm_near,
                &region,
                vec![pose_dom([85.0, 150.0], near, sign)],
                vec![],
            );
            bent_spec.corrective_of = Some(CorrectiveOf {
                base: DocRef::new(mid_id, 1),
                reason: ReplaceReason::DeepFlex,
            });
            b.add(
                bent_spec,
                arm_region(&bent_ctx, near, false)?,
                bent_ctx.cam.clone(),
            )?;
            // Bàn tay gần: mở và nắm.
            let grip = |on: bool| {
                vec![GripCondition {
                    socket: format!("grip.{ns}"),
                    gripping: on,
                }]
            };
            b.add(
                spec(
                    format!("{}.hand.{ns}.{vname}.open", c.id),
                    &arm_near,
                    &format!("hand.{ns}"),
                    vec![],
                    grip(false),
                ),
                hand_region(&rest, near, false)?,
                rest.cam.clone(),
            )?;
            b.add(
                spec(
                    format!("{}.hand.{ns}.{vname}.grip", c.id),
                    &arm_near,
                    &format!("hand.{ns}"),
                    vec![],
                    grip(true),
                ),
                hand_region(&rest, near, true)?,
                rest.cam.clone(),
            )?;
            if faults.grip_corrective {
                if let Some(d) = b.drawings.last_mut() {
                    d.correctives.push(DrawingCorrective {
                        id: "grip.shift".into(),
                        joint: format!("elbow.{ns}"),
                        angle_deg: [0.0, 150.0],
                        offsets: vec![LandmarkOffset {
                            target: format!("grip.{ns}"),
                            delta: [6.0, 0.0],
                        }],
                        width_scale: 1.0,
                        replacement: None,
                        approved: false,
                    });
                }
            }
            // Tay xa: duỗi, bàn tay mở.
            let fs = far.suffix();
            let arm_far = vdom(&format!("arm.{fs}.{vname}"))?;
            let far_sign = bend_sign(c, far, &rest.cam)?;
            b.add(
                spec(
                    format!("{}.arm.{fs}.{vname}", c.id),
                    &arm_far,
                    &format!("arm.{fs}"),
                    vec![pose_dom([0.0, 60.0], far, far_sign)],
                    vec![],
                ),
                arm_region(&rest, far, false)?,
                rest.cam.clone(),
            )?;
            b.add(
                spec(
                    format!("{}.hand.{fs}.{vname}", c.id),
                    &arm_far,
                    &format!("hand.{fs}"),
                    vec![],
                    vec![GripCondition {
                        socket: format!("grip.{fs}"),
                        gripping: false,
                    }],
                ),
                hand_region(&rest, far, false)?,
                rest.cam.clone(),
            )?;
        }
        // Ảnh phẳng chính diện của nhân vật đầu tiên → bản nháp chờ họa sĩ.
        if flats.is_empty() {
            let front = Ctx {
                c,
                positions: fk_positions(c, &Pose::new())?,
                cam: ArtCamera {
                    yaw_deg: 0.0,
                    scale: k,
                    offset: [0.0, 0.0],
                    pose: Pose::new(),
                },
                look,
                s,
                faults: &ArtFaults::default(),
            };
            let mut all = RegionArt::default();
            all.layers.push(LayerArt::fill("flat", "flat", 0));
            let parts = [
                leg_region(&front, BodySide::Left)?,
                leg_region(&front, BodySide::Right)?,
                torso_region(&front)?,
                arm_region(&front, BodySide::Left, false)?,
                arm_region(&front, BodySide::Right, false)?,
                hand_region(&front, BodySide::Left, false)?,
                hand_region(&front, BodySide::Right, false)?,
                head_region(&front, c.handedness.unwrap_or(BodySide::Right))?,
            ];
            for part in parts {
                let mut layers = part.layers;
                layers.sort_by_key(|l| l.order);
                for l in layers {
                    all.layers[0].shapes.extend(l.shapes);
                }
                all.landmarks.extend(part.landmarks);
            }
            let (canvas, off) = all.place();
            let id = format!("{}.flat.front", c.id);
            let file = format!("flat/{}.front.png", c.id);
            b.images
                .insert(file.clone(), rasterize_layer(&canvas, &all.layers[0].shapes)?);
            b.cameras.insert(
                id.clone(),
                ArtCamera {
                    offset: off,
                    ..front.cam.clone()
                },
            );
            flats.push(ArtSetFlat {
                id,
                owner: owner.clone(),
                file,
                note: "Ảnh phẳng chính diện sinh bằng mã để thử đường bản nháp; không phải tranh"
                    .into(),
            });
        }
        views.insert(c.id.clone(), vlist);
    }
    if let Some(pr) = prop {
        let pv = box_views(&asset);
        let k = style.reference_height_px / p.height;
        for (vid, yaw) in [("box.front", 180.0), ("box.side", 90.0)] {
            let view = pv.iter().find(|v| v.id == vid).cloned().ok_or_else(|| {
                Issue::block(codes::BAD_REFERENCE, "Thiếu góc tranh của hộp").id(vid)
            })?;
            let cam = ArtCamera {
                yaw_deg: yaw,
                scale: k,
                offset: [0.0, 0.0],
                pose: Pose::new(),
            };
            let r = box_region(pr, &cam, look);
            b.add(
                Spec {
                    id: vid.to_string(),
                    owner: pr.doc_ref(),
                    view: view.id.clone(),
                    space: view.space,
                    region: "box".into(),
                    domain: DrawingDomain {
                        yaw_deg: view.yaw_deg,
                        pitch_deg: view.pitch_deg,
                        poses: Vec::new(),
                        grips: Vec::new(),
                    },
                    mirror: MirrorPolicy::Allow,
                    corrective_of: None,
                },
                r,
                cam,
            )?;
        }
        views.insert(pr.id.clone(), pv);
    }
    let _ = b.faults;
    let manifest = ArtSetManifest {
        schema: ARTSET_SCHEMA.to_string(),
        asset: base_asset(look, faults),
        style: Some(style.clone()),
        drawings: b.drawings,
        flat: flats,
    };
    Ok(TestArt {
        manifest,
        style,
        paints: b.paints,
        strokes: b.strokes,
        views,
        cameras: b.cameras,
        images: b.images,
    })
}

/// Ghi bộ tranh thử ra `dir` như một bộ tranh của họa sĩ: mọi PNG (mã hóa cố định), mỗi tranh một
/// `strokes.svg` (SVG tập con) và `artset.json` (JSON chuẩn thụt lề). Trả các đường dẫn đã ghi,
/// theo thứ tự.
pub fn write_artset(art: &TestArt, dir: &Path) -> Result<Vec<PathBuf>, Issue> {
    let mut written = Vec::new();
    for (rel, img) in &art.images {
        let path = dir.join(rel);
        write_atomic(&path, &encode_rgba8(img, false)?)?;
        written.push(path);
    }
    for d in &art.manifest.drawings {
        let (Some(rel), Some(strokes)) = (&d.strokes, art.strokes.get(&d.id)) else {
            continue;
        };
        let path = dir.join(rel);
        write_atomic(&path, svg::write_strokes(strokes, d.canvas.clone()).as_bytes())?;
        written.push(path);
    }
    let value = canon::to_value_checked(&art.manifest).map_err(|e| e.to_issue())?;
    let path = dir.join(ARTSET_FILE);
    write_atomic(&path, canon::to_pretty_string(&value).as_bytes())?;
    written.push(path);
    written.sort();
    Ok(written)
}

/// Tài liệu thư viện của bộ tranh thử cho bộ chọn tranh (M2 bước II), KHÔNG qua đường nhập.
impl TestArt {
    /// Tranh dưới dạng `Drawing` không có điểm ảnh, nét và lưới: bộ chọn tranh chỉ đọc góc, vùng,
    /// miền, lớp, mốc, khung và hình bù. Bài kiểm cần điểm ảnh thật phải đi qua `plan_import`.
    pub fn selection_drawings(&self) -> Vec<Drawing> {
        let m = &self.manifest;
        let asset = DocRef::new(m.asset.id.clone(), m.asset.version);
        let style = self.style.doc_ref();
        m.drawings
            .iter()
            .map(|ad| Drawing {
                id: ad.id.clone(),
                version: ad.version,
                owner: ad.owner.clone(),
                view: ad.view.clone(),
                region: ad.region.clone(),
                asset: asset.clone(),
                style: style.clone(),
                canvas: ad.canvas.clone(),
                reference_height_px: ad.reference_height_px,
                layers: ad
                    .layers
                    .iter()
                    .map(|l| DrawingLayer {
                        id: l.id.clone(),
                        surface: l.surface.clone(),
                        kind: l.kind,
                        order: l.order,
                        parent: l.parent.clone(),
                        pixels: None,
                        depth_bias_m: l.depth_bias_m,
                    })
                    .collect(),
                strokes: Vec::new(),
                landmarks: ad.landmarks.clone(),
                masks: ad.masks.clone(),
                mesh: None,
                domain: ad.domain.clone(),
                mirror_policy: ad.mirror_policy,
                correctives: ad.correctives.clone(),
                exceptions: ad.exceptions.clone(),
                approval: ad.approval,
                frames: ad.frames.clone(),
                joins: ad.joins.clone(),
                corrective_of: ad.corrective_of.clone(),
            })
            .collect()
    }

    /// Tài sản của bộ tranh thử, cùng quyền và trạng thái duyệt như manifest (chưa có SHA-256).
    pub fn selection_asset(&self) -> crate::model::Asset {
        let a = &self.manifest.asset;
        crate::model::Asset {
            id: a.id.clone(),
            version: a.version,
            author: a.author.clone(),
            source: "fixture::art".to_string(),
            sha256: None,
            license_evidence: a.license_evidence.clone(),
            attribution: a.attribution.clone(),
            acquired: a.acquired.clone(),
            rights: a.rights.clone(),
            approval: a.approval,
            tags: a.tags.clone(),
            rights_holder: Some(a.rights_holder.clone()),
            license: Some(a.license.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::scenes::{biped, box_prop, BOX_HALF_HEIGHT, BOX_HALF_WIDTH};

    fn cast(p: &Proportions) -> (Character, Character) {
        (biped("lan", p, BodySide::Right), biped("minh", p, BodySide::Left))
    }

    fn build(p: &Proportions, faults: &ArtFaults) -> TestArt {
        let (lan, minh) = cast(p);
        let prop = box_prop(BOX_HALF_WIDTH, BOX_HALF_HEIGHT);
        test_art(
            ArtLook::of(p),
            p,
            &[
                CastMember {
                    character: &lan,
                    camera_side: BodySide::Right,
                },
                CastMember {
                    character: &minh,
                    camera_side: BodySide::Left,
                },
            ],
            Some(&prop),
            faults,
        )
        .unwrap()
    }

    #[test]
    fn test_art_is_deterministic_on_both_looks() {
        for p in [Proportions::ink_tall(), Proportions::chibi()] {
            let a = build(&p, &ArtFaults::default());
            let b = build(&p, &ArtFaults::default());
            assert_eq!(
                canon::digest_of(&a.manifest).unwrap(),
                canon::digest_of(&b.manifest).unwrap()
            );
            assert_eq!(a.images, b.images);
            assert_eq!(a.strokes, b.strokes);
        }
    }

    #[test]
    fn test_art_landmarks_are_rig_projections() {
        let p = Proportions::ink_tall();
        let art = build(&p, &ArtFaults::default());
        let (lan, minh) = cast(&p);
        for d in &art.manifest.drawings {
            let cam = &art.cameras[&d.id];
            let c = match d.owner.id.as_str() {
                "lan" => &lan,
                "minh" => &minh,
                _ => continue,
            };
            let pos = fk_positions(c, &cam.pose).unwrap();
            for l in &d.landmarks {
                let want = cam.project(pos[&l.id]);
                let err = curve::dist(want, l.position);
                assert!(err <= 1e-9, "{} {}: {err}", d.id, l.id);
            }
        }
    }

    #[test]
    fn test_art_covers_sleeve_two_views_two_states_and_split_hand_layers() {
        let art = build(&Proportions::ink_tall(), &ArtFaults::default());
        for who in ["lan", "minh"] {
            for v in ["q", "side"] {
                let n = art
                    .manifest
                    .drawings
                    .iter()
                    .filter(|d| d.owner.id == who && d.id.contains(&format!(".{v}")))
                    .count();
                assert_eq!(n, 9, "{who} {v}");
            }
        }
        let grip = art
            .manifest
            .drawings
            .iter()
            .find(|d| d.id == "lan.hand.R.side.grip")
            .unwrap();
        let surfaces: Vec<&str> = grip.layers.iter().map(|l| l.surface.as_str()).collect();
        assert_eq!(surfaces, vec!["palm", "fingers.front"]);
        assert!(grip.domain.grips[0].gripping);
        let bent = art
            .manifest
            .drawings
            .iter()
            .find(|d| d.id == "minh.arm.L.q.bent")
            .unwrap();
        assert_eq!(
            bent.corrective_of.as_ref().unwrap().base,
            DocRef::new("minh.arm.L.q.straight", 1)
        );
        assert_eq!(art.manifest.flat.len(), 1);
        assert!(art.manifest.drawings.iter().any(|d| d.id == "box.front"));
    }

    #[test]
    fn ink_declares_intentional_open_end_chibi_does_not() {
        let ink = build(&Proportions::ink_tall(), &ArtFaults::default());
        let chibi = build(&Proportions::chibi(), &ArtFaults::default());
        let fold_open = |a: &TestArt| {
            a.manifest
                .drawings
                .iter()
                .flat_map(|d| d.joins.iter())
                .filter(|j| j.id == "fold.open")
                .all(|j| j.open.as_deref() == Some("fold.end"))
        };
        assert!(fold_open(&ink));
        assert!(ink.style.open_allowed.contains(&"fold.end".to_string()));
        assert!(chibi
            .manifest
            .drawings
            .iter()
            .flat_map(|d| d.joins.iter())
            .all(|j| j.open.is_none()));
        assert!(chibi.style.open_allowed.is_empty());
        assert!(chibi.strokes.values().flatten().all(|s| s.open_ends.is_empty()));
    }
}
