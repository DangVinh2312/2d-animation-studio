//! Chiếu lời giải take ra shot (E01/E05 phần Rust): mốc màn hình của mọi khớp, socket, góc hộp và
//! mặt đỡ tại từng khung của shot, kèm chiều cao rig trên ảnh, góc nhìn trong hệ thân/đầu/tay và
//! phía trục hành động.
//!
//! Đây là bước "chiếu ra shot" của chuỗi đánh giá khung hình: đầu vào là [`TakeSolution`] đã giải
//! theo đồng hồ thế giới và [`HybridShot`] (camera có khóa theo tick). ĐỔI CAMERA CHỈ CHIẾU LẠI:
//! module này không bao giờ gọi bộ giải, nên lịch tiếp xúc và trạng thái vật giữ nguyên giữa các
//! shot của cùng take.
//!
//! # Quy ước
//!
//! - Pixel liên tục, gốc trên-trái, Y xuống; độ sâu là `−z` camera ([`CameraPose::project`]).
//! - Mọi tọa độ pixel trong [`ShotFrame`] thuộc kích thước ảnh `ShotFrame.image` (đã đổi theo
//!   [`ProjectOptions::image`] bằng [`HybridCamera::scaled_to`]).
//! - `H` là `Character.height`. `h` (`ActorView.height_px`) là chiều cao đứng `H` khi chiếu tại độ
//!   sâu của điểm giữa thân (`root + H/2·Z`): trực giao `h = H·ảnh.cao / height`, phối cảnh
//!   `h = fy·H / độ sâu`. Ngưỡng mốc trên ảnh là `max(1 px, 0,003·h)` ([`landmark_tolerance_px`]).
//! - Góc nhìn dùng [`crate::model::view`]: hệ `body` là khớp `viewFrames.body` (mặc định khớp
//!   gốc), các hệ khác chỉ có khi rig khai báo trong `viewFrames`.
//! - Phía trục: dấu của `((to − from) × hướng_tới_camera) · Z` nhìn từ trên xuống, với hướng tới
//!   camera là `vị trí camera − from` (phối cảnh) hoặc trục +Z cục bộ của camera (trực giao). Camera
//!   nằm trong `±AXIS_ON_DEG` quanh đường trục là `on_axis`.
//!
//! Phép kiểm trên các khung đã chiếu nằm ở [`check`]; tệp mốc trung lập cho công cụ ngoài (Blender)
//! ở [`landmarks`].
pub mod check;
pub mod landmarks;

#[cfg(test)]
mod tests;

pub use check::{
    check_projection, record_projection, AXIS_ON_DEG, FACING_MIN_RATIO, LANDMARK_PX_MIN,
    LANDMARK_RATIO,
};
pub use landmarks::{
    diff_pixels, export_landmarks, PixelDiff, DEFAULT_LANDMARK_FRAMES, LANDMARKS_SCHEMA,
};

use crate::clock::Tick;
use crate::ids::SocketRef;
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::math::{Transform, Vec3};
use crate::model::view::view_angles_toward;
use crate::model::{
    AxisSide, BodySide, CameraPose, ContactMode, FootPart, HybridCamera, HybridShot, ImageSize,
    Projection, StagePoint, Take, ViewSpace,
};
use crate::solve::{chain_name, LimbDriver, TakeSolution, WorldFrame};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Tùy chọn chiếu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectOptions {
    /// Kích thước ảnh đầu ra; bỏ trống là kích thước tham chiếu của camera.
    pub image: Option<ImageSize>,
}

/// Một mốc: vị trí thế giới và (nếu chiếu được) tọa độ ảnh liên tục cùng độ sâu.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Landmark {
    pub world: Vec3,
    /// `None` khi điểm nằm sau camera, ngoài `[near, far]` hoặc cho kết quả không hữu hạn.
    pub px: Option<[f64; 2]>,
    pub depth: Option<f64>,
    /// Điểm chiếu được và nằm trong khung ảnh.
    pub in_frame: bool,
}

/// Khớp đã chiếu, kèm khớp cha để vẽ xương và biến đổi 2D của khớp trên ảnh (cho renderer tranh).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoneView {
    pub parent: Option<String>,
    pub at: Landmark,
    /// `None` khi khớp không chiếu được.
    #[serde(default)]
    pub screen: Option<BoneScreen>,
}

/// Biến đổi trên ảnh của một khớp: đủ để gắn một tranh 2D vào khớp mà không phải chiếu lại.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoneScreen {
    /// Ảnh (pixel, Y xuống) của trục X, Y, Z cục bộ của khớp, mỗi trục dài 1 m, tại vị trí khớp:
    /// đạo hàm của phép chiếu (đúng tuyệt đối với camera trực giao). Từ đây suy ra góc quay trên
    /// ảnh, độ co ngắn và xoay quanh trục xương (roll) của mọi trục cục bộ.
    pub axes_px: [[f64; 2]; 3],
    /// Pixel trên một mét theo phương đứng của ảnh ở độ sâu của khớp.
    pub px_per_m: f64,
    /// Góc trên ảnh (độ, đo từ +x ảnh, dương theo chiều kim đồng hồ vì Y ảnh hướng xuống) của đoạn
    /// khớp cha → khớp này; `None` khi không có cha hoặc đoạn chiếu thành một điểm.
    pub segment_angle_deg: Option<f64>,
    /// Độ dài trên ảnh của đoạn cha → khớp chia cho `độ dài thật · px_per_m`: 1 khi đoạn song song
    /// mặt ảnh, nhỏ hơn 1 khi đoạn chĩa vào/ra camera.
    pub segment_foreshortening: Option<f64>,
}

/// Socket đã chiếu, kèm khớp mang nó.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SocketView {
    pub bone: String,
    pub at: Landmark,
}

/// Trạng thái một chi trong khung (để sơ đồ tô chi vô nghiệm).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimbView {
    /// `fk`, `target`, `support` hoặc `contact`.
    pub driver: String,
    pub constraint: Option<String>,
    pub flex_deg: f64,
    pub held: bool,
    /// Loại vô nghiệm (`TOO_FAR`…) và độ thiếu tầm (mét) khi ràng buộc vô nghiệm ở khung này.
    pub infeasible: Option<String>,
    pub shortfall: Option<f64>,
}

/// Góc nhìn `(yaw, pitch)` (độ) của camera trong một hệ của nhân vật, theo `model::view`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewAngle {
    pub space: ViewSpace,
    pub bone: String,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
}

/// Một diễn viên đã chiếu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActorView {
    pub id: String,
    /// `id@version` của nhân vật.
    pub character: String,
    /// `H`: chiều cao đứng của rig (mét).
    pub height_m: f64,
    /// `h`: chiều cao `H` khi chiếu tại độ sâu tham chiếu (pixel); `None` nếu không chiếu được.
    pub height_px: Option<f64>,
    /// Độ sâu của điểm tham chiếu `root + H/2·Z`.
    pub reference_depth: Option<f64>,
    /// `max(1 px, 0,003·h)`.
    pub tolerance_px: f64,
    pub root: Landmark,
    pub bones: BTreeMap<String, BoneView>,
    pub sockets: BTreeMap<String, SocketView>,
    pub limbs: BTreeMap<String, LimbView>,
    pub views: Vec<ViewAngle>,
    /// Hướng thân trên màn hình: độ dời ngang (pixel, + là sang phải ảnh) của điểm cách gốc `0,25·H`
    /// theo hướng trước mặt, chia cho `h`. `None` khi không chiếu được.
    pub screen_facing: Option<f64>,
}

/// Một đạo cụ đã chiếu: tâm, 8 góc hộp va chạm và các socket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropView {
    pub id: String,
    pub prop: String,
    /// Loại nguồn điều khiển: `curve`, `surface`, `hand`, `free`.
    pub driver: String,
    pub span: usize,
    /// Diễn viên đang giữ vật (tiếp xúc khóa vào socket của vật hoặc tay dẫn), theo thứ tự chữ cái.
    pub holders: Vec<String>,
    pub transform: Transform,
    pub center: Landmark,
    /// Góc thứ `i` là `center + (±hx, ±hy, ±hz)` với bit 0, 1, 2 của `i` chọn dấu `+` cho x, y, z.
    pub corners: Vec<Landmark>,
    pub sockets: BTreeMap<String, Landmark>,
    pub hinges: BTreeMap<String, f64>,
}

/// Một tiếp xúc đang hiệu lực đã chiếu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactView {
    pub id: String,
    pub mode: ContactMode,
    pub lead: bool,
    pub source: SocketRef,
    pub target: SocketRef,
    /// Socket nguồn theo lời giải.
    pub source_at: Landmark,
    /// Nơi socket nguồn phải nằm (`target ∘ offset`).
    pub goal_at: Landmark,
    /// Khoảng cách ảnh giữa hai mốc (pixel) khi cả hai chiếu được.
    pub pixel_error: Option<f64>,
    /// Ngưỡng `max(1 px, 0,003·h)` của diễn viên nguồn.
    pub tolerance_px: f64,
}

/// Một pha chân trụ đang hiệu lực đã chiếu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportView {
    pub id: String,
    pub actor: String,
    pub side: BodySide,
    pub part: FootPart,
    pub socket: String,
    pub enforced: bool,
    pub at: Landmark,
}

/// Một mặt đỡ của sân khấu đã chiếu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceView {
    pub id: String,
    /// Bốn góc khi mặt có giới hạn; rỗng với mặt vô hạn.
    pub corners: Vec<Landmark>,
    /// Đoạn lưới (pixel) để vẽ sơ đồ; không ghi ra JSON (đọc lại thì rỗng).
    #[serde(skip_serializing, default)]
    pub segments: Vec<[[f64; 2]; 2]>,
}

/// Trục hành động của shot tại khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisView {
    pub from: Landmark,
    pub to: Landmark,
    pub declared: AxisSide,
    pub actual: AxisSide,
    /// Góc phương vị (độ, nhìn từ trên xuống) của hướng tới camera so với `from → to`; dương là
    /// phía `positive`.
    pub bearing_deg: f64,
}

/// Camera tại khung, ở kích thước ảnh đầu ra.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraView {
    pub id: String,
    pub version: u32,
    pub transform: Transform,
    pub projection: Projection,
    pub image: ImageSize,
}

/// Một khung của shot đã chiếu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotFrame {
    /// `id@version` của take.
    pub take: String,
    pub shot: String,
    pub frame: i64,
    pub tick: Tick,
    pub image: ImageSize,
    pub camera: CameraView,
    pub actors: Vec<ActorView>,
    pub props: Vec<PropView>,
    pub contacts: Vec<ContactView>,
    pub supports: Vec<SupportView>,
    pub surfaces: Vec<SurfaceView>,
    pub axis: Option<AxisView>,
}

impl ShotFrame {
    pub fn actor(&self, id: &str) -> Option<&ActorView> {
        self.actors.iter().find(|a| a.id == id)
    }

    pub fn prop(&self, id: &str) -> Option<&PropView> {
        self.props.iter().find(|p| p.id == id)
    }

    pub fn contact(&self, id: &str) -> Option<&ContactView> {
        self.contacts.iter().find(|c| c.id == id)
    }
}

/// Ảnh (pixel/mét) của hướng thế giới `dir` đặt tại điểm `p`: đạo hàm của phép chiếu của `pose`.
fn project_direction(pose: &CameraPose, p: Vec3, dir: Vec3) -> Option<[f64; 2]> {
    let inv = pose.transform.inverse()?;
    let c = inv.apply_point(p);
    let d = inv.rotation.rotate(dir);
    let out = match pose.projection {
        Projection::Orthographic { height, .. } => {
            let s = pose.image.height as f64 / height;
            [s * d.x, -s * d.y]
        }
        Projection::Perspective { fx, fy, .. } => {
            let depth = -c.z;
            if depth <= 0.0 {
                return None;
            }
            let d2 = depth * depth;
            [
                fx * (d.x * depth + c.x * d.z) / d2,
                -fy * (d.y * depth + c.y * d.z) / d2,
            ]
        }
    };
    (out[0].is_finite() && out[1].is_finite()).then_some(out)
}

fn bone_screen(
    pose: &CameraPose,
    t: &Transform,
    at: Landmark,
    parent: Option<Vec3>,
) -> Option<BoneScreen> {
    at.px?;
    let axis = |v: Vec3| project_direction(pose, t.translation, t.rotation.rotate(v));
    let axes_px = [axis(Vec3::X)?, axis(Vec3::Y)?, axis(Vec3::Z)?];
    let px_per_m = match pose.projection {
        Projection::Orthographic { height, .. } => pose.image.height as f64 / height,
        Projection::Perspective { fy, .. } => fy / at.depth?,
    };
    let (mut angle, mut shortening) = (None, None);
    if let Some(p) = parent {
        if let (Some(a), Some(b)) = (pose.project(p).map(|q| q.px), at.px) {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dy);
            let real = t.translation.distance(p);
            if len > 1e-9 {
                angle = Some(dy.atan2(dx).to_degrees());
            }
            if real > 0.0 && px_per_m > 0.0 {
                shortening = Some(len / (real * px_per_m));
            }
        }
    }
    Some(BoneScreen {
        axes_px,
        px_per_m,
        segment_angle_deg: angle,
        segment_foreshortening: shortening,
    })
}

/// `max(1 px, 0,003·h)`; `h` vắng mặt thì 1 px.
pub fn landmark_tolerance_px(height_px: Option<f64>) -> f64 {
    height_px
        .filter(|h| h.is_finite() && *h > 0.0)
        .map_or(LANDMARK_PX_MIN, |h| (LANDMARK_RATIO * h).max(LANDMARK_PX_MIN))
}

/// Camera của shot ở kích thước đầu ra. `BAD_CAMERA` nếu kích thước bằng 0.
pub fn shot_camera(shot: &HybridShot, opts: &ProjectOptions) -> Result<HybridCamera, Issue> {
    match &opts.image {
        None => Ok(shot.camera.clone()),
        Some(size) => shot.camera.scaled_to(size.clone()).ok_or_else(|| {
            Issue::block(codes::BAD_CAMERA, "Kích thước ảnh của camera hoặc đầu ra bằng 0")
                .ids([shot.id.as_str(), shot.camera.id.as_str()])
                .evidence(format!("image={}x{}", size.width, size.height))
        }),
    }
}

/// Chiếu một khung của lời giải qua camera của `shot` (camera lấy mẫu tại tick của khung, kẹp
/// ngoài miền khóa). Không kiểm khung có thuộc `shot.range`: người gọi quyết định.
///
/// Lỗi: `BAD_CAMERA` khi camera không có khóa hoặc không nghịch đảo được; `BAD_REFERENCE` khi thư
/// viện thiếu nhân vật hoặc đạo cụ của take.
pub fn project_frame(
    lib: &Library,
    take: &Take,
    world: &WorldFrame,
    shot: &HybridShot,
    opts: &ProjectOptions,
) -> Result<ShotFrame, Issue> {
    let camera = shot_camera(shot, opts)?;
    let pose = camera.at(world.tick).ok_or_else(|| {
        Issue::block(codes::BAD_CAMERA, "Camera của shot chưa có khóa nào")
            .ids([shot.id.as_str(), camera.id.as_str()])
            .frame(world.frame)
    })?;
    if pose.transform.inverse().is_none() || !pose.transform.is_valid() {
        return Err(
            Issue::block(codes::BAD_CAMERA, "Biến đổi camera không nghịch đảo được")
                .ids([shot.id.as_str(), camera.id.as_str()])
                .frame(world.frame),
        );
    }
    let point = |p: Vec3| -> Landmark {
        match pose.project(p) {
            Some(q) => Landmark {
                world: p,
                px: Some(q.px),
                depth: Some(q.depth),
                in_frame: pose.in_frame(&q),
            },
            None => Landmark {
                world: p,
                px: None,
                depth: None,
                in_frame: false,
            },
        }
    };
    // Pixel trên một mét ở độ sâu `depth`, theo phương đứng của ảnh.
    let pixels_per_meter = |depth: Option<f64>| -> Option<f64> {
        match pose.projection {
            Projection::Orthographic { height, .. } => {
                Some(pose.image.height as f64 / height).filter(|s| s.is_finite() && *s > 0.0)
            }
            Projection::Perspective { fy, .. } => depth
                .filter(|d| *d > 0.0)
                .map(|d| fy / d)
                .filter(|s| s.is_finite() && *s > 0.0),
        }
    };

    let mut actors = Vec::new();
    for track in &take.actors {
        let Some(af) = world.actors.get(&track.id) else {
            continue;
        };
        let character = lib.character(&track.character).ok_or_else(|| {
            Issue::block(codes::BAD_REFERENCE, "Thư viện thiếu nhân vật của take")
                .ids([take.doc_ref().to_string(), track.character.to_string()])
        })?;
        let h_m = character.height;
        let reference = point(af.root.translation + Vec3::Z * (0.5 * h_m));
        let height_px = pixels_per_meter(reference.depth).map(|s| s * h_m);
        let bones = af
            .bones
            .iter()
            .map(|(id, t)| {
                let parent = character.bone(id).and_then(|b| b.parent.clone());
                let at = point(t.translation);
                let parent_world = parent.as_ref().and_then(|p| af.bones.get(p));
                let screen = bone_screen(&pose, t, at, parent_world.map(|p| p.translation));
                (id.clone(), BoneView { parent, at, screen })
            })
            .collect();
        let sockets = af
            .sockets
            .iter()
            .map(|(id, t)| {
                let bone = character
                    .socket(id)
                    .map(|s| s.parent.clone())
                    .unwrap_or_default();
                (
                    id.clone(),
                    SocketView {
                        bone,
                        at: point(t.translation),
                    },
                )
            })
            .collect();
        let limbs = af
            .limbs
            .iter()
            .map(|(chain, l)| {
                let driver = match &l.driver {
                    LimbDriver::Fk => "fk",
                    LimbDriver::Target { .. } => "target",
                    LimbDriver::Support { .. } => "support",
                    LimbDriver::Contact { .. } => "contact",
                };
                (
                    chain_name(*chain).to_string(),
                    LimbView {
                        driver: driver.to_string(),
                        constraint: l.driver.constraint().map(str::to_string),
                        flex_deg: l.flex_deg,
                        held: l.held,
                        infeasible: l.infeasible.as_ref().map(|i| i.kind.as_str().to_string()),
                        shortfall: l.infeasible.as_ref().map(|i| i.shortfall),
                    },
                )
            })
            .collect();
        let mut views = Vec::new();
        for space in [
            ViewSpace::Body,
            ViewSpace::Head,
            ViewSpace::ArmLeft,
            ViewSpace::ArmRight,
        ] {
            let Some(bone) = character.view_frame_bone(space) else {
                continue;
            };
            let Some(frame) = af.bones.get(bone) else {
                continue;
            };
            let toward = pose.toward_camera(frame.translation);
            if let Some((yaw, pitch)) = view_angles_toward(toward, frame) {
                views.push(ViewAngle {
                    space,
                    bone: bone.to_string(),
                    yaw_deg: yaw,
                    pitch_deg: pitch,
                });
            }
        }
        let body = character
            .view_frame_bone(ViewSpace::Body)
            .and_then(|b| af.bones.get(b))
            .copied()
            .unwrap_or(af.root);
        let forward = body.rotation.rotate(Vec3::Y);
        let flat = Vec3::new(forward.x, forward.y, 0.0).normalized();
        let screen_facing = match (flat, height_px) {
            (Some(f), Some(h)) if h > 0.0 => {
                let a = point(af.root.translation);
                let b = point(af.root.translation + f * (0.25 * h_m));
                match (a.px, b.px) {
                    (Some(pa), Some(pb)) => Some((pb[0] - pa[0]) / h),
                    _ => None,
                }
            }
            _ => None,
        };
        actors.push(ActorView {
            id: track.id.clone(),
            character: track.character.to_string(),
            height_m: h_m,
            height_px,
            reference_depth: reference.depth,
            tolerance_px: landmark_tolerance_px(height_px),
            root: point(af.root.translation),
            bones,
            sockets,
            limbs,
            views,
            screen_facing,
        });
    }

    let mut props = Vec::new();
    for track in &take.props {
        let Some(pf) = world.props.get(&track.id) else {
            continue;
        };
        let prop = lib.prop(&track.prop).ok_or_else(|| {
            Issue::block(codes::BAD_REFERENCE, "Thư viện thiếu đạo cụ của take")
                .ids([take.doc_ref().to_string(), track.prop.to_string()])
        })?;
        let t = pf.transform;
        let c = prop.collision.center;
        let hx = prop.collision.half_extents;
        let corners = (0..8)
            .map(|i| {
                let sign = |bit: usize| if i & bit != 0 { 1.0 } else { -1.0 };
                point(t.apply_point(c + Vec3::new(sign(1) * hx.x, sign(2) * hx.y, sign(4) * hx.z)))
            })
            .collect();
        let sockets = prop
            .sockets
            .iter()
            .filter_map(|s| {
                let local = prop.socket_local_at(&s.id, &pf.hinges)?;
                Some((s.id.clone(), point(t.compose(&local).translation)))
            })
            .collect();
        let mut holders: Vec<String> = world
            .contacts
            .iter()
            .filter_map(|cf| take.contact(&cf.id))
            .filter(|c| c.mode.is_locking() && c.target.owner == track.id)
            .map(|c| c.source.owner.clone())
            .collect();
        if let Some(crate::model::PropDriver::Hand { socket, .. }) =
            track.drivers.get(pf.span).map(|s| &s.driver)
        {
            holders.push(socket.owner.clone());
        }
        holders.sort();
        holders.dedup();
        props.push(PropView {
            id: track.id.clone(),
            prop: track.prop.to_string(),
            driver: pf.kind.as_str().to_string(),
            span: pf.span,
            holders,
            transform: t,
            center: point(t.apply_point(c)),
            corners,
            sockets,
            hinges: pf.hinges.clone(),
        });
    }

    let tolerance_of = |owner: &str| {
        actors
            .iter()
            .find(|a| a.id == owner)
            .map(|a| a.tolerance_px)
            .or_else(|| actors.iter().map(|a| a.tolerance_px).reduce(f64::min))
            .unwrap_or(LANDMARK_PX_MIN)
    };
    let contacts = world
        .contacts
        .iter()
        .filter_map(|cf| {
            let c = take.contact(&cf.id)?;
            let source_at = point(cf.source.translation);
            let goal_at = point(cf.goal.translation);
            let pixel_error = match (source_at.px, goal_at.px) {
                (Some(a), Some(b)) => Some((a[0] - b[0]).hypot(a[1] - b[1])),
                _ => None,
            };
            Some(ContactView {
                id: cf.id.clone(),
                mode: cf.mode,
                lead: cf.lead,
                source: c.source.clone(),
                target: c.target.clone(),
                source_at,
                goal_at,
                pixel_error,
                tolerance_px: tolerance_of(&c.source.owner),
            })
        })
        .collect();

    let supports = world
        .supports
        .iter()
        .map(|s| {
            let at = world
                .actors
                .get(&s.actor)
                .and_then(|a| a.sockets.get(&s.socket))
                .map(|t| t.translation)
                .unwrap_or_else(|| s.surface.compose(&s.local).translation);
            SupportView {
                id: s.id.clone(),
                actor: s.actor.clone(),
                side: s.side,
                part: s.part,
                socket: s.socket.clone(),
                enforced: s.enforced,
                at: point(at),
            }
        })
        .collect();

    let surfaces = take
        .stage
        .surfaces
        .iter()
        .map(|s| {
            let (corners, segments) = surface_lines(&s.frame, s.half_extents, &point);
            SurfaceView {
                id: s.id.clone(),
                corners,
                segments,
            }
        })
        .collect();

    let axis = match &shot.axis {
        None => None,
        Some(axis) => {
            let from = stage_point(lib, take, world, &axis.from);
            let to = stage_point(lib, take, world, &axis.to);
            match (from, to) {
                (Some(from), Some(to)) => {
                    let toward = match pose.projection {
                        Projection::Orthographic { .. } => pose.transform.rotation.rotate(Vec3::Z),
                        Projection::Perspective { .. } => pose.transform.translation - from,
                    };
                    let bearing = axis_bearing_deg(from, to, toward);
                    bearing.map(|bearing_deg| AxisView {
                        from: point(from),
                        to: point(to),
                        declared: axis.side,
                        actual: side_of_bearing(bearing_deg),
                        bearing_deg,
                    })
                }
                _ => None,
            }
        }
    };

    Ok(ShotFrame {
        take: take.doc_ref().to_string(),
        shot: shot.id.clone(),
        frame: world.frame,
        tick: world.tick,
        image: pose.image.clone(),
        camera: CameraView {
            id: camera.id.clone(),
            version: camera.version,
            transform: pose.transform,
            projection: pose.projection.clone(),
            image: pose.image.clone(),
        },
        actors,
        props,
        contacts,
        supports,
        surfaces,
        axis,
    })
}

/// Chiếu mọi khung của lời giải nằm trong một shot của `shots` (mỗi khung qua shot chứa nó; khung
/// không thuộc shot nào bị bỏ). Kết quả theo thứ tự khung.
pub fn project_shots(
    lib: &Library,
    take: &Take,
    solution: &TakeSolution,
    shots: &[HybridShot],
    opts: &ProjectOptions,
) -> Result<Vec<ShotFrame>, Issue> {
    let mut out = Vec::new();
    for world in &solution.frames {
        if let Some(shot) = shots.iter().find(|s| s.range.contains(world.tick)) {
            out.push(project_frame(lib, take, world, shot, opts)?);
        }
    }
    Ok(out)
}

/// Vị trí thế giới của một điểm sân khấu trong khung: điểm cố định, gốc diễn viên, tâm đạo cụ hoặc
/// một socket (của diễn viên hoặc đạo cụ, có tính bản lề).
pub fn stage_point(
    lib: &Library,
    take: &Take,
    world: &WorldFrame,
    p: &StagePoint,
) -> Option<Vec3> {
    match p {
        StagePoint::Point { point } => Some(*point),
        StagePoint::Entity { id } => world
            .actors
            .get(id)
            .map(|a| a.root.translation)
            .or_else(|| {
                let pf = world.props.get(id)?;
                let prop = lib.prop_of(take, id)?;
                Some(pf.transform.apply_point(prop.collision.center))
            }),
        StagePoint::Socket { socket } => {
            if let Some(a) = world.actors.get(&socket.owner) {
                return a.sockets.get(&socket.socket).map(|t| t.translation);
            }
            let pf = world.props.get(&socket.owner)?;
            let prop = lib.prop_of(take, &socket.owner)?;
            let local = prop.socket_local_at(&socket.socket, &pf.hinges)?;
            Some(pf.transform.compose(&local).translation)
        }
    }
}

/// Góc phương vị (độ, `(−180, 180]`) của `toward` so với trục `from → to`, nhìn từ trên xuống;
/// dương khi `toward` nằm phía `positive` (dấu `((to − from) × toward) · Z`). `None` nếu trục hoặc
/// hướng suy biến trên mặt sàn.
pub fn axis_bearing_deg(from: Vec3, to: Vec3, toward: Vec3) -> Option<f64> {
    let a = Vec3::new(to.x - from.x, to.y - from.y, 0.0);
    let d = Vec3::new(toward.x, toward.y, 0.0);
    if a.length() < 1e-9 || d.length() < 1e-12 {
        return None;
    }
    let cross = a.x * d.y - a.y * d.x;
    let dot = a.x * d.x + a.y * d.y;
    Some(crate::model::view::wrap_deg(cross.atan2(dot).to_degrees()))
}

/// Phía trục từ góc phương vị: trong `±AXIS_ON_DEG` quanh đường trục (cả hai chiều) là `on_axis`.
pub fn side_of_bearing(bearing_deg: f64) -> AxisSide {
    let from_line = bearing_deg.abs().min(180.0 - bearing_deg.abs());
    if from_line <= AXIS_ON_DEG {
        AxisSide::OnAxis
    } else if bearing_deg > 0.0 {
        AxisSide::Positive
    } else {
        AxisSide::Negative
    }
}

/// Bán kính (mét) và bước lưới của mặt vô hạn trong sơ đồ.
const GRID_RADIUS: f64 = 6.0;
const GRID_STEP: f64 = 0.5;
/// Số đoạn con của mỗi đường lưới (để camera phối cảnh bỏ phần sau camera).
const GRID_PIECES: usize = 8;

fn surface_lines(
    frame: &Transform,
    half: Option<[f64; 2]>,
    point: &dyn Fn(Vec3) -> Landmark,
) -> (Vec<Landmark>, Vec<[[f64; 2]; 2]>) {
    let (rx, ry, step) = match half {
        Some([hx, hy]) => (hx, hy, GRID_STEP.min(hx.max(hy))),
        None => (GRID_RADIUS, GRID_RADIUS, GRID_STEP),
    };
    let local = |x: f64, y: f64| frame.apply_point(Vec3::new(x, y, 0.0));
    let mut segments = Vec::new();
    let mut line = |a: Vec3, b: Vec3| {
        for k in 0..GRID_PIECES {
            let p = point(a.lerp(b, k as f64 / GRID_PIECES as f64));
            let q = point(a.lerp(b, (k + 1) as f64 / GRID_PIECES as f64));
            if let (Some(p), Some(q)) = (p.px, q.px) {
                segments.push([p, q]);
            }
        }
    };
    let n_x = (rx / step).floor() as i64;
    let n_y = (ry / step).floor() as i64;
    for i in -n_x..=n_x {
        let x = i as f64 * step;
        line(local(x, -ry), local(x, ry));
    }
    for j in -n_y..=n_y {
        let y = j as f64 * step;
        line(local(-rx, y), local(rx, y));
    }
    let corners = match half {
        Some([hx, hy]) => {
            let c = [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)];
            for k in 0..4 {
                let (a, b) = (c[k], c[(k + 1) % 4]);
                line(local(a.0, a.1), local(b.0, b.1));
            }
            c.iter().map(|&(x, y)| point(local(x, y))).collect()
        }
        None => Vec::new(),
    };
    (corners, segments)
}
