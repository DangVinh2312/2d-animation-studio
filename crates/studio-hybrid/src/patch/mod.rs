//! Bản vá có phạm vi (M3): áp, xem trước phạm vi phụ thuộc và số đo trước/sau.
//!
//! - [`apply`]: [`apply_patch`] — hàm thuần áp một [`crate::model::Patch`] lên
//!   [`crate::library::Bundle`] sau khi cổng [`crate::validate::validate_patch_in`] cho qua.
//! - [`diff`]: [`preview_patch`] — giải lại take trước/sau, so từng khung, trả phạm vi phụ thuộc
//!   thực tế, khung biên, thực thể bị đổi, những gì có thể lan và xung đột (lan ra ngoài phạm vi,
//!   lan vào khóa, lỗi chặn mới).
//!
//! Ghi xuống đĩa (revision bất biến, con trỏ hiện hành, khóa một writer) nằm ở
//! [`crate::revision`].
pub mod apply;
pub mod diff;

pub use apply::{apply_patch, arc_offset, resolve_target, Applied, Target};
pub use diff::{preview_patch, Dependency, EntityChange, Measure, PatchPreview};

#[cfg(test)]
pub(crate) mod tests;
