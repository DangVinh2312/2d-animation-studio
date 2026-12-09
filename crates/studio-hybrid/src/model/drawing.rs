//! `Drawing`: tranh 2D của một vùng ở một góc, kèm nét, mốc, mặt nạ, lưới và miền áp dụng.
//!
//! Tọa độ tranh theo pixel của `canvas`, gốc trên-trái, Y xuống. Dữ liệu điểm ảnh nằm trong kho
//! đối tượng và được trỏ bằng digest.
use super::common::{Approval, ImageSize, MirrorPolicy};
use crate::clock::TickRange;
use crate::ids::{Digest, DocRef};

choice!(
    /// Vai trò của một lớp tranh.
    "snake_case" pub enum LayerKind { Fill, Line, Mask }
);

model!(
    /// Một lớp của tranh. Các lớp cùng `surface` được hợp mặt nạ trước khi vẽ nét.
    pub struct DrawingLayer {
        pub id: String,
        /// Mã bề mặt, ví dụ `sleeve.R`, `skin.hand.R`, `fingers.front`.
        pub surface: String,
        pub kind: LayerKind,
        /// Thứ tự vẽ mặc định trong tranh; số lớn hơn nằm trước.
        pub order: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub parent: Option<String>,
        /// Digest của ảnh lớp (PNG alpha) trong kho đối tượng.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub pixels: Option<Digest>,
    }
);

choice!(
    /// Loại nét. Nét trong chỉ được vẽ khi có trong danh sách cho phép của phong cách.
    "snake_case" pub enum StrokeRole { Outer, Inner, Occlusion }
);

model!(
    /// Điểm của nét: vị trí, bề rộng và tay nắm Bézier tùy chọn (tọa độ tuyệt đối).
    pub struct StrokePoint {
        pub position: [f64; 2],
        pub width: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub handle_in: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub handle_out: Option<[f64; 2]>,
    }
);

model!(
    /// Nét có ID ổn định qua các khung và các góc cùng cấu trúc.
    pub struct Stroke {
        pub id: String,
        pub layer: String,
        pub role: StrokeRole,
        pub points: Vec<StrokePoint>,
        #[serde(default)]
        pub closed: bool,
        /// Đầu hở có chủ đích, theo tên trong `Style.openAllowed`.
        #[serde(default)]
        pub open_ends: Vec<String>,
        /// Chỉ số các điểm là góc nhọn phải giữ.
        #[serde(default)]
        pub corners: Vec<u32>,
        /// ID mốc mà hai đầu nét bám vào.
        #[serde(default)]
        pub anchors: Vec<String>,
    }
);

model!(
    /// Mốc 2D của tranh, ứng với một khớp hoặc socket của rig của chủ sở hữu. Với chủ là nhân vật,
    /// `bone` và `socket` phải có trong `Character`; với chủ là đạo cụ chỉ dùng `socket`.
    pub struct Landmark {
        pub id: String,
        pub position: [f64; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub bone: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub socket: Option<String>,
    }
);

model!(
    /// Mặt nạ của một bề mặt: đa giác hoặc ảnh trong kho đối tượng.
    pub struct Mask {
        pub id: String,
        pub layer: String,
        pub surface: String,
        #[serde(default)]
        pub polygon: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub pixels: Option<Digest>,
    }
);

model!(
    pub struct BoneWeight {
        pub bone: String,
        pub weight: f64,
    }
);

model!(
    /// Đỉnh lưới: tọa độ nghỉ, UV, vùng và trọng số không âm có tổng bằng 1.
    pub struct MeshVertex {
        pub rest: [f64; 2],
        pub uv: [f64; 2],
        pub region: String,
        pub weights: Vec<BoneWeight>,
    }
);

model!(
    /// Lưới biến dạng 2D có trọng số.
    pub struct DeformMesh {
        pub vertices: Vec<MeshVertex>,
        pub triangles: Vec<[u32; 3]>,
    }
);

model!(
    /// Miền góc của một khớp mà tranh dùng được. `angleDeg` theo cùng định nghĩa "góc của khớp"
    /// với `Corrective.angleDeg`: góc gập của khớp giữa chi (0 = duỗi), hoặc góc lắc của khớp cầu.
    pub struct PoseDomain {
        pub joint: String,
        pub angle_deg: [f64; 2],
    }
);

model!(
    /// Miền áp dụng của tranh: góc camera và tư thế. Ngoài miền phải trả `NEED_DRAWING`.
    ///
    /// `yawDeg`/`pitchDeg` theo đúng quy ước của `ViewSpec` và phải NẰM TRONG miền của góc tranh
    /// (`Drawing.view`) mà tranh thuộc về: `ViewSpec` quyết định khi nào góc được chọn, miền của
    /// tranh chỉ được thu hẹp thêm cho riêng vùng đó (`VIEW_DOMAIN_MISMATCH` nếu vượt ra ngoài).
    pub struct DrawingDomain {
        pub yaw_deg: [f64; 2],
        pub pitch_deg: [f64; 2],
        #[serde(default)]
        pub poses: Vec<PoseDomain>,
    }
);

model!(
    /// Độ dời của một mốc hoặc đỉnh lưới trong hệ của vùng (pixel canvas).
    pub struct LandmarkOffset {
        /// ID một mốc (`Landmark.id`) của chính tranh, hoặc `vertex:<chỉ số>` cho đỉnh lưới.
        pub target: String,
        pub delta: [f64; 2],
    }
);

model!(
    /// Hình bù của tranh trong một miền góc khớp.
    pub struct DrawingCorrective {
        pub id: String,
        pub joint: String,
        pub angle_deg: [f64; 2],
        #[serde(default)]
        pub offsets: Vec<LandmarkOffset>,
        /// Hệ số sửa bề rộng nét.
        pub width_scale: f64,
        /// Tranh thay thế khi đổi cấu trúc che (ví dụ gập sâu).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub replacement: Option<DocRef>,
        pub approved: bool,
    }
);

model!(
    /// Ngoại lệ đã duyệt cho một phép kiểm trên một vùng.
    pub struct CheckException {
        pub id: String,
        /// Tên phép kiểm được miễn.
        pub check: String,
        pub region: String,
        /// Khoảng hiệu lực; bỏ trống là mọi lúc tranh được dùng.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub range: Option<TickRange>,
        pub reason: String,
        pub approver: String,
    }
);

model!(
    /// Tài liệu tranh có phiên bản.
    pub struct Drawing {
        pub id: String,
        pub version: u32,
        /// Nhân vật hoặc đạo cụ sở hữu tranh.
        pub owner: DocRef,
        /// ID góc tranh (`ViewSpec.id`) của chủ sở hữu.
        pub view: String,
        /// Vùng cơ thể hoặc vật, ví dụ `arm.R`.
        pub region: String,
        /// Tài sản nguồn (quyền, digest tệp gốc).
        pub asset: DocRef,
        pub style: DocRef,
        pub canvas: ImageSize,
        /// Chiều cao nhân vật (pixel) trên canvas, để đổi bề rộng nét sang độ phân giải xuất.
        pub reference_height_px: f64,
        #[serde(default)]
        pub layers: Vec<DrawingLayer>,
        #[serde(default)]
        pub strokes: Vec<Stroke>,
        #[serde(default)]
        pub landmarks: Vec<Landmark>,
        #[serde(default)]
        pub masks: Vec<Mask>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub mesh: Option<DeformMesh>,
        pub domain: DrawingDomain,
        pub mirror_policy: MirrorPolicy,
        #[serde(default)]
        pub correctives: Vec<DrawingCorrective>,
        #[serde(default)]
        pub exceptions: Vec<CheckException>,
        pub approval: Approval,
    }
);

impl Drawing {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }
}

/// Diện tích có dấu nhân đôi của tam giác `(a, b, c)` trong hệ pixel.
pub fn signed_area2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_json_shape() {
        let json = r#"{
            "id": "lan.sleeve.R.front", "version": 1,
            "owner": {"id": "lan", "version": 1}, "view": "front", "region": "arm.R",
            "asset": {"id": "lan.art", "version": 1}, "style": {"id": "ink", "version": 1},
            "canvas": {"width": 1024, "height": 1024}, "referenceHeightPx": 800,
            "layers": [{"id": "sleeve", "surface": "sleeve.R", "kind": "fill", "order": 2}],
            "strokes": [{
                "id": "sleeve.outer", "layer": "sleeve", "role": "outer",
                "points": [{"position": [10, 10], "width": 4}, {"position": [50, 90], "width": 4, "handleIn": [40, 60]}],
                "anchors": ["shoulder.R", "wrist.R"]
            }],
            "landmarks": [{"id": "wrist.R", "position": [50, 90], "bone": "wrist.R"}],
            "domain": {"yawDeg": [-15, 15], "pitchDeg": [-10, 10], "poses": [{"joint": "elbow.R", "angleDeg": [0, 95]}]},
            "mirrorPolicy": "forbid", "approval": "draft"
        }"#;
        let d: Drawing = crate::canon::from_str_strict(json).unwrap();
        assert_eq!(d.strokes[0].points[1].handle_in, Some([40.0, 60.0]));
        assert_eq!(d.layers[0].kind, LayerKind::Fill);
        assert!(d.mesh.is_none() && d.masks.is_empty());
        assert_eq!(d.doc_ref().to_string(), "lan.sleeve.R.front@1");
        let text = String::from_utf8(crate::canon::canonical_bytes(&d).unwrap()).unwrap();
        assert_eq!(crate::canon::from_str_strict::<Drawing>(&text).unwrap(), d);
    }

    #[test]
    fn signed_area_detects_flips() {
        let (a, b, c) = ([0.0, 0.0], [1.0, 0.0], [0.0, 1.0]);
        assert_eq!(signed_area2(a, b, c), 1.0);
        assert_eq!(signed_area2(a, c, b), -1.0);
        assert_eq!(signed_area2(a, b, [2.0, 0.0]), 0.0);
    }
}
