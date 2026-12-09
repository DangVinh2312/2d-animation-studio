//! Bộ tranh trên đĩa (`artset.json`) và bản nháp từ ảnh phẳng.
//!
//! Một bộ tranh là một thư mục nguồn do họa sĩ (hoặc bộ sinh tranh thử của dự án) giao: manifest
//! JSON nghiêm, PNG alpha theo lớp, SVG nét tập con và ảnh phẳng tùy chọn. Lệnh nhập đọc nó, băm
//! từng tệp vào [`ArtSetIndex`] (digest chuẩn của chỉ mục là `Asset.sha256`), dựng `Drawing` và
//! ghim mọi thứ vào kho. Ảnh phẳng KHÔNG thành `Drawing`: nó thành [`DrawingDraft`] chờ họa sĩ.
use super::asset::{Rights, Style};
use super::character::ViewSpace;
use super::common::{Approval, ImageSize, MirrorPolicy};
use super::drawing::{
    CheckException, CorrectiveOf, DeformMesh, DrawingCorrective, DrawingDomain, DrawingFrame,
    Landmark, LayerKind, Mask, StrokeJoin,
};
use crate::ids::{Digest, DocRef};

/// Lược đồ của `artset.json`.
pub const ARTSET_SCHEMA: &str = "studio-hybrid/artset@1";
/// Lược đồ của chỉ mục bất biến của bộ tranh.
pub const ARTSET_INDEX_SCHEMA: &str = "studio-hybrid/artset-index@1";

choice!(
    /// Nguồn gốc của bộ tranh.
    "snake_case" pub enum Provenance {
        /// Sinh tất định bằng mã trong repo (tranh thử do dự án sở hữu, chưa duyệt mỹ thuật).
        ProjectGenerated,
        /// Họa sĩ của dự án vẽ.
        ProjectDrawn,
        /// Đặt vẽ bên ngoài.
        Commissioned,
        /// Bên thứ ba.
        ThirdParty,
    }
);

model!(
    /// Tài sản của bộ tranh: tác giả, chủ quyền, giấy phép, bằng chứng và quyền theo mục đích.
    pub struct ArtSetAsset {
        pub id: String,
        pub version: u32,
        pub author: String,
        pub rights_holder: String,
        pub license: String,
        pub license_evidence: String,
        pub attribution: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub acquired: Option<String>,
        pub provenance: Provenance,
        pub rights: Rights,
        pub approval: Approval,
        #[serde(default)]
        pub tags: Vec<String>,
        /// Tệp gốc tùy chọn (`.kra`, `.svg` Inkscape…) chỉ để băm vào chỉ mục; không đọc nội dung.
        #[serde(default)]
        pub sources: Vec<String>,
    }
);

model!(
    /// Một lớp PNG của tranh trong bộ tranh.
    pub struct ArtSetLayer {
        pub id: String,
        pub surface: String,
        pub kind: LayerKind,
        pub order: i32,
        /// Đường dẫn tương đối trong bộ tranh.
        pub file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub parent: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub depth_bias_m: Option<f64>,
    }
);

tagged!(
    /// Lưới biến dạng của tranh trong bộ tranh.
    pub enum ArtSetMesh {
        /// Lưới ô vuông tự sinh, cạnh ô `cellPx` (pixel canvas), trọng số theo chuỗi `frames`.
        Auto { cell_px: f64 },
        /// Lưới họa sĩ giao sẵn.
        Explicit { mesh: DeformMesh },
    }
);

model!(
    /// Một tranh trong bộ tranh.
    pub struct ArtSetDrawing {
        pub id: String,
        pub version: u32,
        pub owner: DocRef,
        pub view: String,
        /// Hệ của miền góc; phải trùng `ViewSpec.space` của `view` (`VIEW_SPACE_MISMATCH`).
        pub space: ViewSpace,
        pub region: String,
        pub canvas: ImageSize,
        pub reference_height_px: f64,
        pub layers: Vec<ArtSetLayer>,
        /// SVG nét đã chuẩn hóa (tập con); bỏ trống khi tranh chỉ có nét raster.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub strokes: Option<String>,
        pub landmarks: Vec<Landmark>,
        pub frames: Vec<DrawingFrame>,
        #[serde(default)]
        pub masks: Vec<Mask>,
        pub mesh: ArtSetMesh,
        pub domain: DrawingDomain,
        pub mirror_policy: MirrorPolicy,
        #[serde(default)]
        pub correctives: Vec<DrawingCorrective>,
        #[serde(default)]
        pub joins: Vec<StrokeJoin>,
        #[serde(default)]
        pub exceptions: Vec<CheckException>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub corrective_of: Option<CorrectiveOf>,
        pub approval: Approval,
    }
);

model!(
    /// Ảnh phẳng (một PNG cả nhân vật) sẽ thành bản nháp chờ họa sĩ, không thành tranh.
    pub struct ArtSetFlat {
        pub id: String,
        pub owner: DocRef,
        pub file: String,
        #[serde(default)]
        pub note: String,
    }
);

model!(
    /// `artset.json`.
    pub struct ArtSetManifest {
        pub schema: String,
        pub asset: ArtSetAsset,
        /// Phong cách đi kèm bộ tranh; bỏ trống thì tranh dùng `Character.style` của chủ.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub style: Option<Style>,
        #[serde(default)]
        pub drawings: Vec<ArtSetDrawing>,
        #[serde(default)]
        pub flat: Vec<ArtSetFlat>,
    }
);

model!(
    /// Một tệp của bộ tranh trong chỉ mục.
    pub struct ArtSetFile {
        pub path: String,
        pub sha256: Digest,
        pub bytes: u64,
    }
);

model!(
    /// Chỉ mục bất biến của bộ tranh; digest JSON chuẩn của nó là `Asset.sha256`. `files` sắp theo
    /// `path`; `manifest` là SHA-256 byte của `artset.json`.
    pub struct ArtSetIndex {
        pub schema: String,
        pub manifest: Digest,
        pub files: Vec<ArtSetFile>,
        /// Phát hiện mức review/ghi chú lúc nhập mà kiểm tĩnh không tự tính lại được nếu không giải
        /// nén mọi ảnh (lỗ alpha, chunk màu, duyệt tự khai bị bỏ). `validate` phát lại chúng dưới
        /// `ART_OBJECTS` để chúng không mất sau khi nhập.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<crate::issue::Issue>>", optional)]
        pub import_issues: Vec<crate::issue::Issue>,
    }
);

choice!(
    /// Trạng thái của bản nháp từ ảnh phẳng.
    "snake_case" pub enum DraftStatus {
        /// Chờ họa sĩ tách lớp, đặt mốc và xác nhận.
        AwaitingArtist,
        Confirmed,
        Rejected,
    }
);

choice!(
    /// Độ tin của một gợi ý máy.
    "snake_case" pub enum GuessConfidence {
        /// Suy bằng luật đơn giản (chiếu rig ở tư thế nghỉ vào hộp alpha); chưa ai xác nhận.
        Heuristic,
    }
);

model!(
    /// Một màu trong bảng màu trích từ ảnh phẳng.
    pub struct PaletteEntry {
        /// `#rrggbb`.
        pub color: String,
        /// Tỷ lệ số điểm ảnh đặc mang màu này.
        pub share: f64,
    }
);

model!(
    /// Gợi ý vị trí một mốc trên ảnh phẳng.
    pub struct LandmarkGuess {
        pub id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub bone: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub socket: Option<String>,
        pub position: [f64; 2],
        pub confidence: GuessConfidence,
    }
);

model!(
    /// Bản nháp từ ảnh phẳng: KHÔNG phải `Drawing`, không bao giờ được chọn để dựng hay xuất.
    pub struct DrawingDraft {
        pub id: String,
        pub version: u32,
        pub owner: DocRef,
        pub asset: DocRef,
        /// SHA-256 của PNG nguồn (đối tượng trong kho).
        pub source: Digest,
        pub canvas: ImageSize,
        /// Hộp alpha `[x0, y0, x1, y1)` (pixel), nếu ảnh có điểm không trong suốt.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub alpha_bbox: Option<[u32; 4]>,
        pub palette: Vec<PaletteEntry>,
        pub landmarks: Vec<LandmarkGuess>,
        /// Những gì ảnh phẳng không cho biết (mặt khuất, tỷ lệ ngoài ảnh, ngón tay…).
        pub unknown_regions: Vec<String>,
        #[serde(default)]
        pub notes: Vec<String>,
        pub status: DraftStatus,
    }
);

impl DrawingDraft {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artset_mesh_is_tagged_and_strict() {
        let auto: ArtSetMesh =
            crate::canon::from_str_strict(r#"{"kind":"auto","cellPx":12}"#).unwrap();
        assert_eq!(auto, ArtSetMesh::Auto { cell_px: 12.0 });
        assert!(crate::canon::from_str_strict::<ArtSetMesh>(r#"{"kind":"auto","cellPx":1,"x":1}"#)
            .is_err());
        let v = serde_json::to_value(&auto).unwrap();
        assert_eq!(v["kind"], "auto");
        assert_eq!(
            serde_json::to_value(Provenance::ProjectGenerated).unwrap(),
            "project_generated"
        );
        assert_eq!(
            serde_json::to_value(DraftStatus::AwaitingArtist).unwrap(),
            "awaiting_artist"
        );
    }
}
