//! `HybridShot`: một cách chiếu take ra màn hình. Đổi shot không đổi take.
//!
//! Camera nhìn theo −Z cục bộ, +Y cục bộ là phía trên ảnh. Pixel gốc trên-trái, Y xuống.
//! Hướng chiếu màn hình là dữ liệu suy ra từ camera, tách khỏi hướng thân, hướng nhìn và hướng đi.
//!
//! Tọa độ ảnh là LIÊN TỤC theo pixel: `(0, 0)` là góc trên-trái của ảnh, pixel `(i, j)` phủ
//! `[i, i+1) × [j, j+1)` và có tâm tại `(i + 0.5, j + 0.5)`. Độ sâu xuất ra là `−z` trong hệ camera
//! (khoảng cách dọc trục quang, không phải khoảng cách Euclid). Khóa camera phải là biến đổi cứng
//! (`scale = 1`). Preview, linter, contact sheet và export phải dùng chung [`CameraPose::project`].
use super::common::{ImageSize, TransformKey};
use super::track::sample_transform;
use crate::clock::{Tick, TickRange};
use crate::ids::SocketRef;
use crate::math::{Transform, Vec3};

tagged!(
    /// Phép chiếu của camera.
    pub enum Projection {
        /// Trực giao: `height` là chiều cao vùng nhìn (mét) ứng với chiều cao ảnh.
        Orthographic { height: f64, near: f64, far: f64 },
        /// Phối cảnh với nội tham theo pixel của `HybridCamera.image`:
        /// `u = cx + fx·x/(−z)`, `v = cy − fy·y/(−z)` với `(x, y, z)` trong hệ camera.
        Perspective {
            fx: f64,
            fy: f64,
            cx: f64,
            cy: f64,
            near: f64,
            far: f64,
        },
    }
);

model!(
    /// Camera của shot. `keys` là biến đổi thế giới của camera; một khóa là camera tĩnh.
    pub struct HybridCamera {
        pub id: String,
        pub version: u32,
        /// Kích thước ảnh tham chiếu của nội tham.
        pub image: ImageSize,
        pub projection: Projection,
        pub keys: Vec<TransformKey>,
    }
);

impl HybridCamera {
    /// Tư thế và phép chiếu của camera tại `tick` (kẹp ngoài miền khóa). `None` nếu chưa có khóa.
    pub fn at(&self, tick: Tick) -> Option<CameraPose> {
        Some(CameraPose {
            transform: sample_transform(&self.keys, tick)?,
            projection: self.projection.clone(),
            image: self.image.clone(),
        })
    }

    /// Cùng camera cho ảnh kích thước khác (ví dụ xem 540p từ nội tham 1080p): `fx`, `cx` co theo
    /// tỷ lệ bề rộng, `fy`, `cy` theo tỷ lệ chiều cao. Camera trực giao chỉ đổi kích thước ảnh
    /// (tỷ lệ pixel/mét suy từ `image.height`). `None` nếu một kích thước bằng 0.
    pub fn scaled_to(&self, image: ImageSize) -> Option<HybridCamera> {
        if self.image.width == 0 || self.image.height == 0 || image.width == 0 || image.height == 0
        {
            return None;
        }
        let kx = image.width as f64 / self.image.width as f64;
        let ky = image.height as f64 / self.image.height as f64;
        let projection = match self.projection {
            Projection::Orthographic { height, near, far } => {
                Projection::Orthographic { height, near, far }
            }
            Projection::Perspective {
                fx,
                fy,
                cx,
                cy,
                near,
                far,
            } => Projection::Perspective {
                fx: fx * kx,
                fy: fy * ky,
                cx: cx * kx,
                cy: cy * ky,
                near,
                far,
            },
        };
        Some(HybridCamera {
            image,
            projection,
            ..self.clone()
        })
    }
}

/// Camera tại một thời điểm.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraPose {
    /// Biến đổi thế giới của camera (nhìn −Z cục bộ, +Y cục bộ là trên ảnh).
    pub transform: Transform,
    pub projection: Projection,
    pub image: ImageSize,
}

/// Một điểm đã chiếu: tọa độ ảnh liên tục (pixel, gốc trên-trái, Y xuống) và độ sâu `−z` camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projected {
    pub px: [f64; 2],
    pub depth: f64,
}

impl CameraPose {
    /// Điểm thế giới trong hệ camera. `None` nếu biến đổi camera không nghịch đảo được.
    pub fn to_camera(&self, world: Vec3) -> Option<Vec3> {
        Some(self.transform.inverse()?.apply_point(world))
    }

    /// Chiếu điểm thế giới ra ảnh. `None` nếu điểm nằm ngoài `[near, far]`, sau camera, hoặc
    /// kết quả không hữu hạn. Điểm ngoài khung ảnh vẫn được trả (người gọi tự cắt).
    ///
    /// Trực giao: `u = W/2 + x·s`, `v = H/2 − y·s` với `s = H / height`.
    /// Phối cảnh: `u = cx + fx·x/(−z)`, `v = cy − fy·y/(−z)`.
    pub fn project(&self, world: Vec3) -> Option<Projected> {
        let p = self.to_camera(world)?;
        let depth = -p.z;
        let (w, h) = (self.image.width as f64, self.image.height as f64);
        let (px, near, far) = match self.projection {
            Projection::Orthographic { height, near, far } => {
                let s = h / height;
                ([w * 0.5 + p.x * s, h * 0.5 - p.y * s], near, far)
            }
            Projection::Perspective {
                fx,
                fy,
                cx,
                cy,
                near,
                far,
            } => ([cx + fx * p.x / depth, cy - fy * p.y / depth], near, far),
        };
        let ok = depth >= near && depth <= far && px[0].is_finite() && px[1].is_finite();
        ok.then_some(Projected { px, depth })
    }

    /// Vector (thế giới, chưa chuẩn hóa) từ `world` tới camera, dùng để tính góc nhìn khi chọn
    /// tranh: camera phối cảnh dùng vị trí camera, camera trực giao dùng trục +Z cục bộ của nó.
    pub fn toward_camera(&self, world: Vec3) -> Vec3 {
        match self.projection {
            Projection::Orthographic { .. } => self.transform.rotation.rotate(Vec3::Z),
            Projection::Perspective { .. } => self.transform.translation - world,
        }
    }

    /// Điểm có nằm trong khung ảnh không.
    pub fn in_frame(&self, p: &Projected) -> bool {
        p.px[0] >= 0.0
            && p.px[1] >= 0.0
            && p.px[0] <= self.image.width as f64
            && p.px[1] <= self.image.height as f64
    }
}

tagged!(
    /// Một điểm trên sân khấu: tọa độ thế giới, gốc của diễn viên/đạo cụ, hoặc một socket.
    pub enum StagePoint {
        Point { point: Vec3 },
        Entity { id: String },
        Socket { socket: SocketRef },
    }
);

choice!(
    /// Phía của camera so với trục hành động `from → to`, nhìn từ trên xuống:
    /// dấu của `((to − from) × (camera − from)) · Z`.
    "snake_case" pub enum AxisSide { Negative, OnAxis, Positive }
);

impl AxisSide {
    /// Từ giá trị `-1 | 0 | 1` của hợp đồng take.
    pub fn from_sign(sign: i64) -> Option<AxisSide> {
        match sign {
            -1 => Some(AxisSide::Negative),
            0 => Some(AxisSide::OnAxis),
            1 => Some(AxisSide::Positive),
            _ => None,
        }
    }

    pub fn sign(self) -> i32 {
        match self {
            AxisSide::Negative => -1,
            AxisSide::OnAxis => 0,
            AxisSide::Positive => 1,
        }
    }
}

model!(
    /// Trục hành động và phía camera phải giữ để không vượt trục.
    pub struct ActionAxis {
        pub from: StagePoint,
        pub to: StagePoint,
        pub side: AxisSide,
    }
);

model!(
    /// Một lớp tranh của một thực thể, ví dụ `minh` / `fingers.front`.
    pub struct LayerRef {
        pub owner: String,
        pub layer: String,
    }
);

model!(
    /// Quan hệ "nằm trước" theo khoảng và vùng giao. Độ sâu 3D chỉ là gợi ý; luật này quyết định.
    pub struct LayerOrderRule {
        pub range: TickRange,
        pub front: LayerRef,
        pub behind: LayerRef,
        /// Vùng giao áp dụng; bỏ trống là mọi nơi hai lớp chồng nhau.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub region: Option<String>,
        #[serde(default)]
        pub reason: String,
    }
);

model!(
    /// Nhịp giữ hình của một lớp tranh (hoặc mọi lớp của một thực thể) trong shot. Take luôn được
    /// giải theo đồng hồ thế giới ở từng khung; luật này chỉ nói hình của lớp đổi sau mỗi mấy
    /// khung. Khi lớp tay và lớp vật giữ hình khác nhịp, điểm nắm phải được kiểm lại trên hình.
    pub struct ExposureRule {
        /// ID diễn viên hoặc đạo cụ trong take.
        pub owner: String,
        /// Lớp tranh; bỏ trống là mọi lớp của `owner`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub layer: Option<String>,
        /// Số khung giữ một hình (1 là đổi hình mỗi khung); phải thuộc `Style.exposureFrames`.
        pub hold_frames: u32,
        /// Lệch pha của nhịp so với khung đầu shot, `0 ≤ offsetFrames < holdFrames`.
        #[serde(default)]
        pub offset_frames: u32,
    }
);

impl ExposureRule {
    /// Khung của take mà hình tại `frame` được lấy mẫu, với `shot_first` là khung đầu shot.
    /// Trước mốc đổi hình đầu tiên, lớp giữ hình của khung đầu shot.
    pub fn held_frame(&self, shot_first: i64, frame: i64) -> i64 {
        let hold = self.hold_frames.max(1) as i64;
        let origin = shot_first + self.offset_frames as i64;
        let k = (frame - origin).div_euclid(hold);
        (origin + k * hold).max(shot_first).min(frame.max(shot_first))
    }
}

model!(
    /// Một shot trên take.
    pub struct HybridShot {
        pub id: String,
        /// Đoạn thời gian trên take, nửa mở.
        pub range: TickRange,
        pub camera: HybridCamera,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub axis: Option<ActionAxis>,
        /// Điểm nhìn của khán giả trong shot.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub look_at: Option<StagePoint>,
        #[serde(default)]
        pub layer_order: Vec<LayerOrderRule>,
        /// Nhịp giữ hình theo lớp; lớp không có luật đổi hình mỗi khung.
        #[serde(default)]
        pub exposure: Vec<ExposureRule>,
        #[serde(default)]
        pub note: String,
    }
);

impl HybridShot {
    /// Luật giữ hình áp cho lớp `layer` của `owner`: luật nêu đúng lớp thắng luật cho mọi lớp.
    pub fn exposure_for(&self, owner: &str, layer: &str) -> Option<&ExposureRule> {
        let of_owner = || self.exposure.iter().filter(|e| e.owner == owner);
        of_owner()
            .find(|e| e.layer.as_deref() == Some(layer))
            .or_else(|| of_owner().find(|e| e.layer.is_none()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Quat;
    use crate::model::Interp;

    fn camera(projection: Projection) -> HybridCamera {
        // Camera tại (0, −5, 1) nhìn dọc +Y thế giới: phải ảnh là +X, trên ảnh là +Z.
        let pose = Transform::look_at(Vec3::new(0.0, -5.0, 1.0), Vec3::new(0.0, 0.0, 1.0), Vec3::Z)
            .unwrap();
        HybridCamera {
            id: "cam".into(),
            version: 1,
            image: ImageSize {
                width: 1920,
                height: 1080,
            },
            projection,
            keys: vec![TransformKey {
                tick: Tick(0),
                transform: pose,
                interp: Interp::Hold,
            }],
        }
    }

    #[test]
    fn orthographic_projection_uses_continuous_pixels_and_axis_depth() {
        let cam = camera(Projection::Orthographic {
            height: 2.0,
            near: 0.1,
            far: 20.0,
        });
        let pose = cam.at(Tick(123)).unwrap();
        // Điểm trên trục quang rơi vào tâm ảnh; 1 m ứng với 540 px.
        let c = pose.project(Vec3::new(0.0, 0.0, 1.0)).unwrap();
        assert!((c.px[0] - 960.0).abs() < 1e-9 && (c.px[1] - 540.0).abs() < 1e-9);
        assert!((c.depth - 5.0).abs() < 1e-12);
        // +X thế giới sang phải ảnh, +Z thế giới lên trên ảnh (v giảm).
        let p = pose.project(Vec3::new(0.5, 3.0, 1.25)).unwrap();
        assert!((p.px[0] - 1230.0).abs() < 1e-9 && (p.px[1] - 405.0).abs() < 1e-9);
        assert!((p.depth - 8.0).abs() < 1e-12);
        assert!(pose.in_frame(&p));
        // Sau camera và ngoài far: không chiếu.
        assert!(pose.project(Vec3::new(0.0, -6.0, 1.0)).is_none());
        assert!(pose.project(Vec3::new(0.0, 16.0, 1.0)).is_none());
        // Ngoài khung ảnh vẫn trả tọa độ để người gọi tự cắt.
        let out = pose.project(Vec3::new(5.0, 0.0, 1.0)).unwrap();
        assert!(!pose.in_frame(&out));
        assert!(pose.toward_camera(Vec3::new(9.0, 9.0, 9.0)).distance(-Vec3::Y) < 1e-12);
        assert!(HybridCamera { keys: vec![], ..cam }.at(Tick(0)).is_none());
    }

    #[test]
    fn perspective_projection_and_rescaling_agree() {
        let cam = camera(Projection::Perspective {
            fx: 1200.0,
            fy: 1200.0,
            cx: 960.0,
            cy: 540.0,
            near: 0.1,
            far: 50.0,
        });
        let pose = cam.at(Tick(0)).unwrap();
        let world = Vec3::new(0.5, 0.0, 1.25);
        let p = pose.project(world).unwrap();
        // x_cam = 0.5, y_cam = 0.25, depth = 5.
        assert!((p.px[0] - (960.0 + 1200.0 * 0.5 / 5.0)).abs() < 1e-9);
        assert!((p.px[1] - (540.0 - 1200.0 * 0.25 / 5.0)).abs() < 1e-9);
        assert!((p.depth - 5.0).abs() < 1e-12);
        assert!(pose.toward_camera(world).distance(Vec3::new(-0.5, -5.0, -0.25)) < 1e-12);
        // Xem 540p: mọi tọa độ pixel co đúng một nửa, độ sâu giữ nguyên.
        let half = cam
            .scaled_to(ImageSize {
                width: 960,
                height: 540,
            })
            .unwrap();
        let q = half.at(Tick(0)).unwrap().project(world).unwrap();
        assert!((q.px[0] - p.px[0] * 0.5).abs() < 1e-9 && (q.px[1] - p.px[1] * 0.5).abs() < 1e-9);
        assert_eq!(q.depth, p.depth);
        assert!(cam
            .scaled_to(ImageSize {
                width: 0,
                height: 540
            })
            .is_none());
        // Camera trực giao: cùng điểm, cùng tỷ lệ theo chiều cao ảnh.
        let ortho = camera(Projection::Orthographic {
            height: 2.0,
            near: 0.1,
            far: 20.0,
        });
        let a = ortho.at(Tick(0)).unwrap().project(world).unwrap();
        let small = ortho
            .scaled_to(ImageSize {
                width: 960,
                height: 540,
            })
            .unwrap();
        let b = small.at(Tick(0)).unwrap().project(world).unwrap();
        assert!((b.px[0] - a.px[0] * 0.5).abs() < 1e-9 && (b.px[1] - a.px[1] * 0.5).abs() < 1e-9);
        // Xoay camera quanh trục quang không đổi độ sâu.
        let mut rolled = cam.clone();
        rolled.keys[0].transform.rotation = rolled.keys[0]
            .transform
            .rotation
            .mul(Quat::from_axis_angle(Vec3::Z, 0.3).unwrap());
        let r = rolled.at(Tick(0)).unwrap().project(world).unwrap();
        assert!((r.depth - p.depth).abs() < 1e-12 && r.px != p.px);
    }

    #[test]
    fn exposure_holds_frames_per_layer() {
        let rule = |hold: u32, offset: u32, layer: Option<&str>| ExposureRule {
            owner: "minh".into(),
            layer: layer.map(str::to_string),
            hold_frames: hold,
            offset_frames: offset,
        };
        let twos = rule(2, 0, None);
        let got: Vec<i64> = (40..46).map(|f| twos.held_frame(40, f)).collect();
        assert_eq!(got, vec![40, 40, 42, 42, 44, 44]);
        let shifted = rule(3, 1, None);
        let got: Vec<i64> = (40..47).map(|f| shifted.held_frame(40, f)).collect();
        assert_eq!(got, vec![40, 41, 41, 41, 44, 44, 44]);
        assert_eq!(rule(1, 0, None).held_frame(40, 43), 43);
        let shot: HybridShot = serde_json::from_value(serde_json::json!({
            "id": "s", "range": {"start": 0, "end": 2000},
            "camera": {"id": "c", "version": 1, "image": {"width": 2, "height": 2},
                "projection": {"kind": "orthographic", "height": 1, "near": 0, "far": 1},
                "keys": []},
            "exposure": [
                {"owner": "minh", "holdFrames": 2},
                {"owner": "minh", "layer": "fingers.front", "holdFrames": 1}
            ]
        }))
        .unwrap();
        assert_eq!(shot.exposure_for("minh", "fingers.front").unwrap().hold_frames, 1);
        assert_eq!(shot.exposure_for("minh", "sleeve").unwrap().hold_frames, 2);
        assert!(shot.exposure_for("box", "body").is_none());
    }

    #[test]
    fn projection_and_axis_json() {
        let p: Projection = serde_json::from_str(
            r#"{"kind":"perspective","fx":1200,"fy":1200,"cx":960,"cy":540,"near":0.1,"far":50}"#,
        )
        .unwrap();
        assert!(matches!(p, Projection::Perspective { fx, .. } if fx == 1200.0));
        let o = serde_json::to_value(Projection::Orthographic {
            height: 2.0,
            near: 0.0,
            far: 10.0,
        })
        .unwrap();
        assert_eq!(o["kind"], "orthographic");
        assert_eq!(AxisSide::from_sign(1), Some(AxisSide::Positive));
        assert_eq!(AxisSide::from_sign(2), None);
        assert_eq!(AxisSide::Negative.sign(), -1);
        assert_eq!(
            serde_json::to_string(&AxisSide::OnAxis).unwrap(),
            "\"on_axis\""
        );
        let pt: StagePoint = serde_json::from_str(r#"{"kind":"entity","id":"lan"}"#).unwrap();
        assert_eq!(
            pt,
            StagePoint::Entity {
                id: "lan".to_string()
            }
        );
    }
}
