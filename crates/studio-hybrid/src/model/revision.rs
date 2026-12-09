//! `Revision`: bản ghi bất biến của lịch sử dự án hybrid.
//!
//! Mỗi lần áp bản vá hoặc hoàn tác tạo MỘT bản ghi mới, lưu làm đối tượng trong kho theo SHA-256
//! của JSON chuẩn; digest đó là ID của revision. Bản ghi trỏ về cha, nên lịch sử là một chuỗi chỉ
//! nối thêm: không bản ghi nào bị sửa hay xóa, kể cả khi hoàn tác. `before`/`after` là digest
//! trạng thái của manifest ([`super::HybridManifest::state`]), cũng nằm trong kho đối tượng, nên
//! mọi revision đều mở lại được từ đĩa.
use crate::ids::Digest;

choice!(
    /// Loại revision.
    "snake_case" pub enum RevisionKind {
        /// Ghi nhận trạng thái đang có mà chưa có bản ghi (lần đầu, hoặc manifest bị đổi ngoài
        /// đường áp bản vá, ví dụ `import-drawing`). Không đổi nội dung.
        Snapshot,
        /// Áp một bản vá.
        Patch,
        /// Hoàn tác: quay về trạng thái của một revision trước, bằng một revision MỚI.
        Revert,
    }
);

model!(
    /// Một tài liệu đổi digest giữa hai trạng thái.
    pub struct RevisionChange {
        /// Nhóm: `takes`, `scenes`, `characters`, `drawings`.
        pub group: String,
        /// `id@version` của tài liệu, hoặc `sceneId` với nhóm `scenes`.
        pub id: String,
        /// Digest trước; trống khi tài liệu mới xuất hiện.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub before: Option<Digest>,
        /// Digest sau; trống khi tài liệu bị gỡ ghim.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub after: Option<Digest>,
    }
);

model!(
    /// Bản ghi revision. ID của revision là digest JSON chuẩn của chính bản ghi này.
    pub struct Revision {
        /// Số thứ tự trong chuỗi, bắt đầu từ 1 (cha + 1).
        #[ts(type = "number")]
        pub seq: u64,
        pub kind: RevisionKind,
        /// Revision cha; trống với revision đầu tiên.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub parent: Option<Digest>,
        /// Digest trạng thái manifest trước; trống với revision đầu tiên.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub before: Option<Digest>,
        /// Digest trạng thái manifest sau.
        pub after: Digest,
        /// Digest của bản vá đã áp (tài liệu `Patch` trong kho), với `kind = patch`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub patch: Option<Digest>,
        /// ID bản vá đã áp, để đọc nhanh.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub patch_id: Option<String>,
        /// Revision mà trạng thái `after` được lấy lại, với `kind = revert`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub restores: Option<Digest>,
        /// Tài liệu đổi digest giữa `before` và `after`.
        #[serde(default)]
        pub changes: Vec<RevisionChange>,
        /// Cảnh bị đưa từ `approved` về `review` vì nội dung đổi. Revision đã duyệt cũ vẫn nguyên.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<String>>", optional)]
        pub approval_reset: Vec<String>,
        /// Người hoặc agent tạo revision.
        pub author: String,
        /// Thời điểm ISO-8601 do người gọi cung cấp; crate không đọc đồng hồ.
        pub at: String,
        #[serde(default)]
        pub note: String,
    }
);
