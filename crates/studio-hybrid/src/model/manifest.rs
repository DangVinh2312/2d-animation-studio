//! Manifest `hybrid/project.json` và liên kết với `project.json` v5.
//!
//! `Project.id` của v5 không đủ ổn định để làm khóa duy nhất: dự án tạo từ phim mẫu giữ nguyên ID
//! của mẫu, công cụ `new_project` đổi ID ngay trong cùng thư mục, và ID rỗng được sinh lại mỗi lần
//! đọc. Vì vậy manifest ghi lại `projectId`, tiêu đề và fps đã thấy lúc liên kết, và mỗi cảnh ghi
//! `sceneId`, độ dài theo tick cùng digest tùy chọn của cảnh v5. Validator so các giá trị này với
//! [`V5Snapshot`] đọc trực tiếp từ `project.json` (không qua `Studio::open`, vốn ghi lại tệp) và
//! báo link lệch bằng mã `LINK_*`. Định dạng v5 không bị thay đổi.
use super::common::Approval;
use super::shot::HybridShot;
use super::story::StoryBeat;
use crate::canon;
use crate::clock::{Fps, Tick, TickRange};
use crate::ids::{Digest, Pin};
use crate::issue::{codes, Issue};
use serde_json::Value;

/// Phiên bản schema của manifest hybrid mà crate này đọc và ghi.
pub const SCHEMA_VERSION: u32 = 1;

model!(
    /// Manifest của chế độ hybrid cho một dự án `.studio`.
    pub struct HybridManifest {
        pub schema_version: u32,
        pub link: V5Link,
        #[serde(default)]
        pub scenes: Vec<HybridScene>,
        #[serde(default)]
        pub library: LibraryPins,
        /// Bản nháp từ ảnh phẳng (`DrawingDraft`), chờ họa sĩ. Không thuộc thư viện: bộ chọn tranh
        /// không bao giờ thấy chúng.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<Pin>>", optional)]
        pub drafts: Vec<Pin>,
        /// Revision hiện hành: digest của bản ghi [`super::Revision`] trong kho đối tượng. Đây là
        /// con trỏ duy nhất của lịch sử; nó đổi cùng nội dung manifest trong MỘT lần ghi nguyên tử.
        /// Digest "trạng thái" của manifest ([`HybridManifest::state`]) luôn tính khi trường này
        /// trống, nên con trỏ không làm vòng phụ thuộc với bản ghi mà nó trỏ tới. Bỏ trống: dự án
        /// chưa có lịch sử (lần áp bản vá đầu tiên tạo revision gốc).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub revision: Option<Digest>,
    }
);

impl HybridManifest {
    pub fn new(link: V5Link) -> Self {
        HybridManifest {
            schema_version: SCHEMA_VERSION,
            link,
            scenes: Vec::new(),
            library: LibraryPins::default(),
            drafts: Vec::new(),
            revision: None,
        }
    }

    /// Trạng thái nội dung của manifest: chính manifest với con trỏ `revision` để trống. Revision
    /// ghi digest của trạng thái này (trước/sau), không phải digest của tệp manifest.
    pub fn state(&self) -> HybridManifest {
        HybridManifest {
            revision: None,
            ..self.clone()
        }
    }

    pub fn scene(&self, scene_id: &str) -> Option<&HybridScene> {
        self.scenes.iter().find(|s| s.scene_id == scene_id)
    }
}

model!(
    /// Dấu vết của dự án v5 tại lúc liên kết.
    pub struct V5Link {
        /// `Project.id` của v5 lúc liên kết.
        pub project_id: String,
        /// Tiêu đề v5 lúc liên kết; lệch tiêu đề chỉ là cảnh báo.
        pub title: String,
        /// fps của dự án v5; cổng hybrid chỉ nhận 24/25/30.
        pub fps: Fps,
    }
);

model!(
    /// Một cảnh v5 chạy ở chế độ hybrid: nhiều shot trên cùng một take.
    pub struct HybridScene {
        /// `Scene.id` của v5.
        pub scene_id: String,
        pub take: Pin,
        /// Đoạn take phát trong cảnh. Độ dài phải bằng `Scene.duration` của v5.
        pub take_range: TickRange,
        /// Các shot chia `takeRange`, theo thứ tự thời gian, không chồng nhau.
        pub shots: Vec<HybridShot>,
        #[serde(default)]
        pub beats: Vec<StoryBeat>,
        /// Trạng thái duyệt. Cảnh `approved` phải có `v5SceneDigest`, `approvedBy`, mọi tài liệu
        /// nó dùng đã `approved` và không còn lỗi chặn (phép kiểm `APPROVAL`).
        pub approval: Approval,
        /// Digest JSON chuẩn của cảnh v5 lúc duyệt; dùng để phát hiện cảnh v5 bị thay sau đó.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub v5_scene_digest: Option<Digest>,
        /// Ai duyệt và khi nào; bắt buộc khi `approval` là `approved`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub approved_by: Option<ApprovalStamp>,
    }
);

impl HybridScene {
    /// Shot đang chiếu tại `tick` (khoảng nửa mở). Bộ kiểm cấm các shot chồng nhau.
    pub fn shot_at(&self, tick: Tick) -> Option<&HybridShot> {
        self.shots.iter().find(|s| s.range.contains(tick))
    }
}

model!(
    /// Dấu duyệt của con người. `at` là chuỗi thời gian ISO-8601 do người gọi cung cấp; crate
    /// không đọc đồng hồ hệ thống. Phạm vi duyệt là chính cảnh mang dấu này cùng các ghim của nó.
    pub struct ApprovalStamp {
        pub by: String,
        pub at: String,
        #[serde(default)]
        pub note: String,
    }
);

model!(
    /// Các tài liệu đã ghim của dự án. Một `id@version` chỉ được ứng với một digest.
    #[derive(Default)]
    pub struct LibraryPins {
        #[serde(default)]
        pub characters: Vec<Pin>,
        #[serde(default)]
        pub props: Vec<Pin>,
        #[serde(default)]
        pub styles: Vec<Pin>,
        #[serde(default)]
        pub drawings: Vec<Pin>,
        #[serde(default)]
        pub assets: Vec<Pin>,
    }
);

impl LibraryPins {
    /// Mọi nhóm ghim kèm tên nhóm, theo thứ tự cố định.
    pub fn groups(&self) -> [(&'static str, &[Pin]); 5] {
        [
            ("characters", &self.characters),
            ("props", &self.props),
            ("styles", &self.styles),
            ("drawings", &self.drawings),
            ("assets", &self.assets),
        ]
    }
}

model!(
    /// Thông tin một cảnh v5 cần cho việc kiểm liên kết.
    pub struct V5SceneInfo {
        pub id: String,
        /// `Scene.duration` (giây) nguyên văn từ v5.
        pub duration_seconds: f64,
        /// Digest JSON chuẩn của đối tượng cảnh trong `project.json`.
        pub digest: Digest,
    }
);

model!(
    /// Ảnh chụp chỉ-đọc của `project.json` v5, đủ để kiểm liên kết.
    pub struct V5Snapshot {
        pub project_id: String,
        pub title: String,
        pub fps: u32,
        pub scenes: Vec<V5SceneInfo>,
    }
);

impl V5Snapshot {
    /// Trích thông tin từ JSON `project.json` v5 mà không chuẩn hóa hay ghi lại tệp.
    /// Trường thiếu lấy mặc định của v5 (`fps` 30, `duration` 4 giây, ID rỗng).
    pub fn from_project_value(v: &Value) -> Result<V5Snapshot, Issue> {
        let bad = |what: &str| {
            Issue::block(
                codes::SCHEMA_MISMATCH,
                format!("project.json v5 không đọc được: {what}"),
            )
        };
        let obj = v.as_object().ok_or_else(|| bad("gốc không phải object"))?;
        let text = |o: &serde_json::Map<String, Value>, k: &str| {
            o.get(k).and_then(Value::as_str).unwrap_or("").to_string()
        };
        let fps = match obj.get("settings").and_then(|s| s.get("fps")) {
            None => 30,
            Some(f) => f
                .as_u64()
                .and_then(|f| u32::try_from(f).ok())
                .ok_or_else(|| bad("settings.fps không phải số nguyên không âm"))?,
        };
        let mut scenes = Vec::new();
        if let Some(list) = obj.get("scenes") {
            let list = list.as_array().ok_or_else(|| bad("scenes không phải mảng"))?;
            for s in list {
                let so = s.as_object().ok_or_else(|| bad("cảnh không phải object"))?;
                let duration_seconds = match so.get("duration") {
                    None => 4.0,
                    Some(d) => d.as_f64().ok_or_else(|| bad("duration không phải số"))?,
                };
                scenes.push(V5SceneInfo {
                    id: text(so, "id"),
                    duration_seconds,
                    digest: canon::digest_bytes(canon::to_canonical_string(s).as_bytes()),
                });
            }
        }
        Ok(V5Snapshot {
            project_id: text(obj, "id"),
            title: text(obj, "title"),
            fps,
            scenes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn snapshot_reads_v5_without_normalizing() {
        let v = json!({
            "version": "5.0", "id": "phim_1", "title": "Trao hộp",
            "settings": {"width": 1920, "height": 1080, "fps": 24, "unknownToHybrid": true},
            "scenes": [
                {"id": "s1", "duration": 4.0, "actors": []},
                {"id": "s2"}
            ]
        });
        let snap = V5Snapshot::from_project_value(&v).unwrap();
        assert_eq!(
            (snap.project_id.as_str(), snap.title.as_str(), snap.fps),
            ("phim_1", "Trao hộp", 24)
        );
        assert_eq!(snap.scenes.len(), 2);
        assert_eq!(snap.scenes[0].duration_seconds, 4.0);
        assert_eq!(snap.scenes[1].duration_seconds, 4.0);
        assert_ne!(snap.scenes[0].digest, snap.scenes[1].digest);
        // Cùng nội dung, khác cách viết số → cùng digest.
        let again = json!({"id": "s1", "actors": [], "duration": 4});
        assert_eq!(
            snap.scenes[0].digest,
            canon::digest_bytes(canon::to_canonical_string(&again).as_bytes())
        );
        let defaults = V5Snapshot::from_project_value(&json!({})).unwrap();
        assert_eq!(defaults.fps, 30);
        assert!(defaults.project_id.is_empty() && defaults.scenes.is_empty());
        assert!(V5Snapshot::from_project_value(&json!([])).is_err());
        assert!(V5Snapshot::from_project_value(&json!({"settings": {"fps": 23.976}})).is_err());
        assert!(V5Snapshot::from_project_value(&json!({"scenes": {}})).is_err());
    }

    #[test]
    fn manifest_requires_known_fields_only() {
        let m = HybridManifest::new(V5Link {
            project_id: "phim_1".into(),
            title: "Trao hộp".into(),
            fps: Fps::F24,
        });
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v["schemaVersion"], 1);
        assert_eq!(v["link"]["projectId"], "phim_1");
        assert_eq!(serde_json::from_value::<HybridManifest>(v.clone()).unwrap(), m);
        let mut extra = v;
        extra["future"] = json!(1);
        assert!(serde_json::from_value::<HybridManifest>(extra).is_err());
        assert!(m.scene("s1").is_none());
        assert_eq!(m.library.groups().len(), 5);
    }
}
