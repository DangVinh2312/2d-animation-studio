//! studio-hybrid: nền dữ liệu của chế độ hybrid 2D/3D.
//!
//! Crate thuần logic, không phụ thuộc renderer hay Tauri. Gồm kiểu dữ liệu, kiểm ngữ nghĩa, đồng hồ
//! nguyên, toán 3D, JSON chuẩn + digest, kho đối tượng, bộ giải take, phép chiếu, tranh 2D và (M3)
//! bản vá có phạm vi ([`patch`]) cùng lịch sử revision bất biến một-writer ([`revision`]).
//!
//! Quy ước không gian: hệ tay phải, mét, Z lên, sàn XY, nhân vật nghỉ nhìn +Y, +X là phải cơ thể,
//! quaternion `xyzw` đơn vị. Camera nhìn −Z cục bộ, +Y cục bộ là trên ảnh. Pixel gốc trên-trái,
//! Y xuống. Trái/phải luôn theo cơ thể.
//!
//! Quy ước thời gian: [`clock::Tick`] nguyên, 48 000 tick/giây, khoảng nửa mở `[start, end)`,
//! miền hợp lệ `|tick| ≤ 2⁵³` ([`clock::MAX_TICK`]).
//!
//! Quy ước góc nhìn khi chọn tranh ([`model::view`]): với `d` là vector từ gốc hệ quy chiếu (thân,
//! đầu, tay hoặc đạo cụ) tới camera viết trong hệ đó, `yaw = atan2(d.x, d.y)` (0° trước mặt, +90°
//! bên phải cơ thể, ±180° sau lưng, chuẩn hóa về `(−180, 180]`) và `pitch` dương khi camera cao
//! hơn. Miền yaw viết `[lo, hi]` với `−180 ≤ lo < hi ≤ lo + 360`.
//!
//! Quy ước ảnh ([`model::CameraPose::project`]): tọa độ pixel liên tục, `(0, 0)` là góc trên-trái
//! của ảnh, tâm pixel `(i, j)` là `(i + 0.5, j + 0.5)`; độ sâu là `−z` trong hệ camera.
//!
//! Dữ liệu trong take, rig và camera là CỨNG: mọi `Transform` ở đó phải có `scale = 1`.
//!
//! Binding TypeScript trong `apps/desktop/src/bindings/hybrid/` là kiểu ĐẦU RA: đúng hình dạng mà
//! Rust tuần tự hóa (trường có mặc định luôn có mặt). Khi UI soạn dữ liệu gửi về, trường có mặc
//! định được phép bỏ; hằng số (mã lỗi, tên phép kiểm, tick/giây) nằm ở `hybrid/constants.ts`, sinh
//! từ Rust khi chạy test.
pub mod art;
pub mod bindings;
pub mod canon;
pub mod clock;
pub mod contract;
pub mod fixture;
pub mod ids;
pub mod issue;
pub mod library;
pub mod math;
pub mod model;
pub mod patch;
pub mod projection;
pub mod query;
pub mod revision;
pub mod solve;
pub mod store;
pub mod validate;

pub use clock::{Fps, Tick, TickRange, TICKS_PER_SECOND};
pub use ids::{Digest, DocRef, Pin, SocketRef};
pub use issue::{
    codes, CheckRecord, CheckStatus, Issue, ReportSummary, Severity, ValidationReport,
};
pub use library::{Bundle, Library, ResolvedSocket, Versioned};
pub use math::{Mat4, Quat, Transform, Vec3};
pub use store::HybridStore;
