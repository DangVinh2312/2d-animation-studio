//! Động học của chế độ hybrid (E03): FK cho cả bộ xương và IK hai đoạn 3D cho tay/chân.
//!
//! - [`fk`]: pose cục bộ → biến đổi thế giới của mọi khớp và socket; đo chiều dài xương.
//! - [`ik`]: IK hai đoạn thuần hình học, mặt phẳng gập liên tục, kết quả `INFEASIBLE` có cấu trúc.
//! - [`limb`]: nối IK với rig, trả phép xoay cục bộ để FK tái tạo đúng nghiệm.
//! - [`limit`]: đo góc khớp (cổ tay, xoắn cẳng tay) theo giới hạn giải phẫu khai báo trong rig.
//! - [`take`] (E04): giải cả take theo đồng hồ thế giới — nguồn điều khiển của vật, tiếp xúc khóa,
//!   khóa gót/đế/mũi theo pha, chỉnh hông — ra một [`WorldFrame`] mỗi khung, độc lập shot/camera.
//! - [`check`] (E04): phép kiểm hình học trên lời giải (tầm với, trôi chân trụ, sai số nắm, biên
//!   đổi nguồn, xuyên, vật lơ lửng, hướng đi) có số đo max/p95/khung tệ nhất, ghi vào
//!   `ValidationReport` bằng `set` để thay các bản ghi `NOT_RUN`.
//!
//! # Quy ước
//!
//! - **Pose.** `pose[khớp]` là phép xoay so với tư thế nghỉ trong hệ cục bộ của khớp:
//!   `W(khớp) = W(cha) ∘ rest ∘ R(pose[khớp])`. Khớp vắng mặt là ở tư thế nghỉ.
//! - **Pole.** Vector chỉ phía khớp giữa (khuỷu, gối) nhô ra, viết trong HỆ NHÂN VẬT và do rig
//!   khai báo riêng cho từng bên cơ thể. Bộ giải không bao giờ suy phía gập bằng cách lật gương
//!   hay nhìn dấu trên màn hình: bên cơ thể chỉ đi vào lời giải qua pole của bên đó.
//! - **Phía gập (nhánh).** `E = S + x·u + σ·h·n` với `n` là pole chiếu vuông góc `u`; `σ = +1`
//!   ([`Branch::Pole`]) là mặc định. Nhánh chỉ đổi liên tục (khi trục chi đi xuyên qua hướng
//!   pole) hoặc khi có mốc cho phép (`branch_mark`).
//! - **Góc gập.** `flex` theo độ, 0 là duỗi thẳng, dương là xoay dương (bàn tay phải) của đoạn
//!   dưới quanh trục bản lề `k = n × u`. Với rig chuẩn (tay nghỉ buông xuống, pole ra sau; chân
//!   nghỉ thẳng, pole ra trước) trục này là `+X` cục bộ ở khuỷu và `−X` cục bộ ở gối, giống nhau
//!   cho hai bên.
//! - **Trạng thái.** Tính liên tục của mặt phẳng gập cần [`BendState`] của tick trước, truyền
//!   tường minh. Không có trạng thái toàn cục: cùng chuỗi tick cho cùng chuỗi kết quả. Muốn giải
//!   một tick bất kỳ phải chạy lại từ đầu take hoặc từ một [`SolveCheckpoint`] đã lưu
//!   ([`solve_checkpoints`], [`solve_take_from`]).
//! - **Lỗi trên lời giải.** `ids[0]` là take (`id@version`), theo quy ước của `Issue::ids`.
//! - **Không kẹp.** Đích ngoài tầm, trùng gốc chi hoặc đòi góc gập ngoài miền trả
//!   [`Infeasible`]; không lời giải nào dời đích hay kéo dài xương.
pub mod check;
pub mod fk;
pub mod ik;
pub mod limb;
pub mod limit;
pub mod take;

#[cfg(test)]
mod tests;

pub use check::{
    check_solution, record_solution, CheckConfig, CheckResult, ForbiddenPair, Metric,
    SolutionChecks,
};
pub use fk::{
    bone_from_socket, bone_world, check_bone_lengths, measure_bone_lengths, parent_world,
    socket_in_bone, solve_fk, FkPose, LengthReport, Pose, BONE_LENGTH_REL_TOLERANCE,
};
pub use ik::{
    chain_name, solve_two_bone, BendState, Branch, IkFailure, IkRequest, IkSolution, Infeasible,
    InfeasibleKind, PlaneSource, DISTANCE_EPS, FLEX_EPS_DEG, POLE_ENTER_DEG, POLE_EXIT_DEG,
    REACH_EPS,
};
pub use limb::{
    solve_limb, LimbBase, LimbGoal, LimbResidual, LimbRig, LimbSolution, DEFAULT_TWIST_SHARE,
    LIMIT_EPS_DEG,
};
pub use limit::LimitMeasure;
pub use take::{
    solve_checkpoints, solve_take, solve_take_from, solve_take_with, ActorFrame, CheckpointBend,
    ContactFrame, DriverKind, LimbDriver, LimbFrame, PropFrame, Residual, ResidualKind,
    SolveCheckpoint, SolveOptions, SupportFrame, TakeSolution, TargetFrame, WorldFrame,
    SOLVER_VERSION,
};
