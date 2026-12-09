//! Tranh 2D của chế độ hybrid (M2): nhập bộ tranh (E02), lưới và nét.
//!
//! # Quy ước 2D chung
//!
//! - Canvas tranh: pixel liên tục, gốc trên-trái, Y xuống (như `Drawing`). Ảnh đầu ra theo quy ước
//!   của `projection`.
//! - Quay `J(u) = (−u_y, u_x)` (90° theo chiều kim đồng hồ trên màn hình Y xuống). Pháp tuyến của
//!   một khung là `n = J(u)` trên cả canvas lẫn màn hình, nên không lật hướng trừ khi lật gương có
//!   chủ đích.
//! - `h` là chiều cao nhân vật trên ảnh (pixel), `H` là `Character.height`, `w` là bề rộng nét cục
//!   bộ ở độ phân giải xuất (pixel).
//! - Đạo cụ: mốc giả `@center` (tâm hộp va chạm) và `@corner<i>` (`i` = 0..7) dùng được làm mốc
//!   của tranh đạo cụ.
//!
//! # Module
//!
//! - [`png`]: dò/giải mã/mã hóa PNG RGBA 8 bit, hộp alpha, lỗ kín, bảng màu.
//! - [`svg`]: SVG nét tập con (đọc và ghi khứ hồi đúng từng bit).
//! - [`curve`]: đoạn Bézier, lấy mẫu nét, đầu nét.
//! - [`mesh`]: lưới tự động, trọng số theo chuỗi khung, gắn mẫu nét/mốc vào lưới nghỉ.
//! - [`artset`]: đọc bộ tranh trên đĩa an toàn, lập kế hoạch nhập, áp vào kho.
//! - [`draft`]: ảnh phẳng → bản nháp chờ họa sĩ.
//! - [`raster`]: tô đa giác tất định (chỉ cho tranh thử sinh bằng mã).
//! - [`select`] (E06): chọn tranh theo góc, tư thế, trạng thái nắm, gương và quyền; trễ tất định.
//! - [`order`] (E06): thứ tự lớp theo độ sâu chiếu, luật của shot và vùng ngón khi nắm.
//! - [`plan`] (E06): kế hoạch chọn tranh theo khung (`ViewPlan`) và phép kiểm của nó.
//! - [`request`] (E06): phiếu yêu cầu vẽ từ các khung `NEED_DRAWING`.
pub mod artset;
pub mod check;
pub mod curve;
pub mod deform;
pub mod draft;
pub mod ink;
pub mod mesh;
pub mod order;
pub mod plan;
pub mod png;
pub mod posed;
pub mod raster;
pub mod request;
pub mod select;
pub mod svg;

/// Tên tệp manifest của bộ tranh.
pub const ARTSET_FILE: &str = "artset.json";
/// Ngưỡng diện tích lỗ alpha của ảnh nguồn, theo `referenceHeightPx`: lỗ lớn hơn
/// `(ratio·referenceHeightPx)²` coi là khoảng trống hợp lệ (ví dụ tay chống nạnh).
pub const ART_HOLE_MAX_RATIO: f64 = 0.05;
/// Diện tích tối thiểu (pixel) của một lỗ alpha được báo.
pub const ART_HOLE_MIN_AREA: u32 = 4;
