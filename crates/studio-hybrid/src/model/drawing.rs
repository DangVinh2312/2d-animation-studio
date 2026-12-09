//! `Drawing`: tranh 2D của một vùng ở một góc, kèm nét, mốc, mặt nạ, lưới và miền áp dụng.
//!
//! Tọa độ tranh theo pixel của `canvas`, gốc trên-trái, Y xuống. Dữ liệu điểm ảnh nằm trong kho
//! đối tượng và được trỏ bằng digest.
use super::common::{Approval, ImageSize, MirrorPolicy};
use crate::clock::TickRange;
use crate::ids::{Digest, DocRef};

choice!(
    /// Vai trò của một lớp tranh. `mask`: ảnh PNG nhân alpha mọi lớp `fill` cùng `surface` trong
    /// cùng tranh. `line`: nét raster, được biến dạng như lớp tô; phép kiểm nét vector bỏ qua nó.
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
        /// Độ lệch độ sâu khi xếp lớp (mét, dương là xa máy hơn). Chỉ dùng để xếp lớp; phép kiểm
        /// lớp–độ sâu dùng độ sâu hình học, KHÔNG cộng độ lệch này.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub depth_bias_m: Option<f64>,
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
        /// Nhóm nét trong (`fold`, `cuff`, `face`…). Nét `inner` chỉ được vẽ khi `class` nằm trong
        /// `Style.innerAllowed`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub class: Option<String>,
    }
);

model!(
    /// Mốc 2D của tranh, ứng với một khớp hoặc socket của rig của chủ sở hữu. Với chủ là nhân vật,
    /// `bone` và `socket` phải có trong `Character`; với chủ là đạo cụ chỉ dùng `socket`, gồm cả
    /// hai mốc giả `@center` (tâm hộp va chạm) và `@corner<i>` (`i` = 0..7).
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
        /// Chiều gập trên canvas của khớp: `+1` nếu `cross(đoạn trên, đoạn dưới) > 0` (Y xuống),
        /// `−1` nếu ngược lại. Bỏ trống: suy từ mốc canvas khi `|sin| ≥ sin 10°`, nếu không thì
        /// không ràng buộc.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub bend_sign: Option<i8>,
    }
);

model!(
    /// Điều kiện tay: socket (của chính chủ tranh) đang hoặc không là nguồn của một tiếp xúc khóa.
    pub struct GripCondition {
        pub socket: String,
        pub gripping: bool,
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
        /// Điều kiện nắm của tay; mọi điều kiện phải thỏa thì tranh mới được chọn.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<GripCondition>>", optional)]
        pub grips: Vec<GripCondition>,
    }
);

model!(
    /// Khung xương 2D của tranh: ánh xạ mốc `origin` → mốc `axis` của canvas sang ảnh chiếu của
    /// chúng. `bone` là khóa trọng số của lưới (`BoneWeight.bone`).
    pub struct DrawingFrame {
        pub bone: String,
        pub origin: String,
        pub axis: String,
    }
);

choice!(
    /// Đầu nào của nét.
    "snake_case" pub enum EndKind { Start, End }
);

choice!(
    /// Loại mối nối giữa hai đầu nét.
    "snake_case" pub enum JoinKind {
        /// Liền C0 + G1 + bề rộng (hở ≤ `gapW·w`, lệch tiếp tuyến ≤ `tangentDeg`, nhảy bề rộng
        /// ≤ `widthJump`).
        Smooth,
        /// Góc nhọn đã đánh dấu: chỉ C0 + bề rộng.
        Corner,
    }
);

model!(
    /// Một đầu nét tham gia mối nối.
    pub struct StrokeEnd {
        /// Vùng của tranh chứa nét; bỏ trống là chính tranh khai báo mối nối.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub region: Option<String>,
        pub stroke: String,
        pub end: EndKind,
    }
);

model!(
    /// Mối phải liền giữa hai đầu nét (ID nét ổn định qua các góc và hình bù).
    pub struct StrokeJoin {
        pub id: String,
        pub a: StrokeEnd,
        pub b: StrokeEnd,
        pub kind: JoinKind,
        /// Tên đầu hở có chủ đích (phải có trong `Stroke.openEnds` của nét `a` và trong
        /// `Style.openAllowed`): hở được chấp nhận và chỉ ghi chú `INK_OPEN_ALLOWED`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub open: Option<String>,
    }
);

choice!(
    /// Lý do một tranh thay tranh gốc trong miền tư thế của nó.
    "snake_case" pub enum ReplaceReason {
        /// Gập sâu đổi cấu trúc che (SPEC 450).
        DeepFlex,
        /// Đổi cấu trúc hình.
        Topology,
        /// Đổi quan hệ che khuất.
        Occlusion,
    }
);

model!(
    /// Tranh này là hình bù có phiên bản của tranh `base`.
    pub struct CorrectiveOf {
        pub base: DocRef,
        pub reason: ReplaceReason,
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
    ///
    /// `angleDeg = [a0, a1]` cho trọng số `k(θ) = clamp((θ − a0)/(a1 − a0), 0, 1)`: dốc tuyến tính,
    /// đầy ở `a1` và giữ 1 tới hết miền tư thế của tranh. `offsets` cộng vào tọa độ nghỉ TRƯỚC khi
    /// biến dạng (hệ của vùng); `widthScale` nội suy `1 + k(θ)(widthScale − 1)`. Nếu có
    /// `replacement`, tranh thay phải mang `correctiveOf.base` trỏ về tranh này.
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
        /// Khung xương 2D; khi khác rỗng, mọi `BoneWeight.bone` của lưới phải là một `frames[].bone`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<DrawingFrame>>", optional)]
        pub frames: Vec<DrawingFrame>,
        /// Mối nét phải liền.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<StrokeJoin>>", optional)]
        pub joins: Vec<StrokeJoin>,
        /// Tranh này là hình bù có phiên bản (thay tranh `base` trong miền tư thế của nó).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub corrective_of: Option<CorrectiveOf>,
    }
);

impl Drawing {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }

    pub fn landmark(&self, id: &str) -> Option<&Landmark> {
        self.landmarks.iter().find(|l| l.id == id)
    }

    pub fn layer(&self, id: &str) -> Option<&DrawingLayer> {
        self.layers.iter().find(|l| l.id == id)
    }

    pub fn stroke(&self, id: &str) -> Option<&Stroke> {
        self.strokes.iter().find(|s| s.id == id)
    }
}

/// Mốc giả của tranh đạo cụ: tâm hộp va chạm.
pub const PROP_CENTER_LANDMARK: &str = "@center";

/// Mốc giả của tranh đạo cụ `@corner<i>` (`i` = 0..7, cùng quy ước bit của `PropView.corners`)
/// hoặc `@center`. Trả `true` nếu `socket` là một mốc giả hợp lệ.
pub fn is_prop_pseudo_socket(socket: &str) -> bool {
    socket == PROP_CENTER_LANDMARK
        || socket
            .strip_prefix("@corner")
            .is_some_and(|i| i.len() == 1 && matches!(i.as_bytes()[0], b'0'..=b'7'))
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
