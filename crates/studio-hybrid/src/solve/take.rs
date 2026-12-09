//! Bộ giải take (E04): lấy mẫu đồng hồ thế giới tại từng khung và giải cả cảnh.
//!
//! Mỗi [`WorldFrame`] cho biến đổi thế giới của mọi khớp và socket của từng diễn viên, MỘT biến
//! đổi cho mỗi đạo cụ, góc bản lề, các tiếp xúc đang hiệu lực, các pha chân trụ đang khóa và sai
//! số còn lại của từng ràng buộc. Lời giải không đọc shot hay camera: cùng take cho cùng lời giải
//! bất kể cắt cảnh ở đâu.
//!
//! # Thứ tự giải trong một khung
//!
//! 1. Đạo cụ có nguồn không cần diễn viên: đường vật (`Curve`), quỹ đạo tự do (`Free`), mặt đỡ của
//!    sân khấu hoặc của một đạo cụ đã biết (`Surface`).
//! 2. Diễn viên có đủ đầu vào (mọi đạo cụ/diễn viên mà tiếp xúc khóa, chân trụ và đích IK của họ
//!    tham chiếu đã biết). Trong một diễn viên: root và pose lấy mẫu từ track → chân (chân trụ >
//!    đích IK > FK) → chỉnh hông trong `Character.hipAdjust` khi chân trụ thiếu tầm → tay (tiếp
//!    xúc khóa không phải tiếp xúc dẫn > đích IK > FK) → FK cả bộ xương.
//! 3. Đạo cụ do tay dẫn (`Hand`): `world_prop = world_hand_socket ∘ inverse(contact.offset) ∘
//!    inverse(grip_local)`.
//! 4. Tay của CHÍNH diễn viên dẫn đang nắm vật vừa tính (tay thứ hai trên hộp do mình dẫn) được
//!    giải sau cùng: "vật do tay dẫn → tính vật từ tay đó → rồi giải tay kia".
//!
//! Lặp lại 1–4 tới khi không còn tiến triển. Thứ gì còn lại là vòng phụ thuộc: `DRIVER_CYCLE`.
//!
//! # Tính tất định và giải khoảng con
//!
//! Trạng thái duy nhất mang qua khung là [`BendState`] của từng chi đang chạy IK (đặt lại khi chi
//! về FK). Để lời giải một khoảng con TRÙNG BIT với lời giải cả take trên khoảng đó, bộ giải luôn
//! khởi động từ khung đầu của `take.range` (trạng thái rỗng) và chạy qua các khung trước khoảng
//! được hỏi mà không xuất chúng. Lỗi phát sinh trong phần khởi động không được ghi.
//!
//! # Mốc chân trụ
//!
//! `SupportSpan.anchor` bỏ trống thì lấy tư thế socket của pose DỰNG (root và pose của track, không
//! IK, không khóa) tại đầu khoảng, đổi sang hệ mặt đỡ và chiếu xuống mặt phẳng của mặt đỡ (z = 0);
//! hướng giữ nguyên. Không phụ thuộc trạng thái giải nên khoảng con vẫn trùng bit. `sole` khóa cả
//! vị trí và hướng của socket đế; `heel`/`toe` chỉ khóa vị trí của mốc, còn hướng THẾ GIỚI của
//! bàn chân lấy từ pose dựng (bàn chân quay quanh gót/mũi đúng như người dựng đặt, kể cả khi root
//! hay hông bị dời). Nhiều phần cùng bên cùng lúc thì `sole` > `heel` > `toe` điều khiển chi, các
//! phần còn lại chỉ được đo.
use super::fk::{self, bone_from_socket, solve_fk, FkPose, Pose};
use super::ik::{distance_at, BendState, Branch, IkFailure, Infeasible, PlaneSource};
use super::limb::{solve_limb, LimbBase, LimbGoal, LimbRig, LimbSolution};
use crate::clock::{tick_to_seconds, Fps, Tick, TickRange};
use crate::ids::{DocRef, SocketRef};
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::math::{Quat, Transform, Vec3};
use crate::model::track::{sample_pose, sample_target_pose, sample_transform};
use crate::model::{
    ActorTrack, BodySide, Character, Contact, ContactMode, FootPart, LimbChain, Prop, PropDriver,
    PropTrack, SupportSpan, SurfaceRef, Take, TargetSpace,
};
use crate::query::free_motion;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// Số vòng lặp điểm bất động tối đa khi khóa vị trí một socket nằm lệch khỏi đầu mút chi.
pub const SOCKET_ITERATIONS: usize = 64;
/// Dừng lặp khi socket cách đích không quá ngưỡng này (mét).
pub const SOCKET_TOLERANCE: f64 = 1e-12;
/// Số vòng chiếu của bước chỉnh hông.
pub const HIP_ITERATIONS: usize = 64;
/// Lề trong (mét) khi đưa gốc chi vào vỏ tầm với ở bước chỉnh hông.
pub const HIP_MARGIN: f64 = 1e-6;

/// Phiên bản thuật toán của bộ giải take; đổi khi lời giải của cùng đầu vào có thể đổi. Ghi vào
/// khóa cache để lời giải cũ không bị dùng nhầm.
pub const SOLVER_VERSION: &str = "studio-hybrid/solve@3";

/// Tùy chọn của bộ giải take.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SolveOptions {
    /// Ép khóa chân trụ (mặc định). `false`: chân chạy theo pose/đích như dựng và khoảng chân trụ
    /// chỉ được ĐO; dùng để đo chuyển động gốc trước khi khóa (ví dụ bắt trượt chậm của dữ liệu
    /// nhập từ nguồn khác).
    pub enforce_supports: bool,
}

impl Default for SolveOptions {
    fn default() -> Self {
        SolveOptions {
            enforce_supports: true,
        }
    }
}

/// Nguồn điều khiển một chi trong một khung. JSON: `{"kind": "fk" | "target" | "support" |
/// "contact", "id"?, "weight"?}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum LimbDriver {
    /// Pose dựng (FK), không ràng buộc.
    Fk,
    /// Đích IK `id` với trọng số trộn `weight` trong `(0, 1]`.
    Target { id: String, weight: f64 },
    /// Khoảng chân trụ `id`.
    Support { id: String },
    /// Tiếp xúc khóa `id` (không phải tiếp xúc dẫn).
    Contact { id: String },
}

impl LimbDriver {
    pub fn constraint(&self) -> Option<&str> {
        match self {
            LimbDriver::Fk => None,
            LimbDriver::Target { id, .. }
            | LimbDriver::Support { id }
            | LimbDriver::Contact { id } => Some(id),
        }
    }
}

/// Một chi trong một khung, đo lại từ FK cuối cùng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LimbFrame {
    pub chain: LimbChain,
    pub driver: LimbDriver,
    /// Vị trí thế giới của gốc chi, khớp giữa và đầu mút.
    pub origin: Vec3,
    pub mid: Vec3,
    pub end: Vec3,
    /// Góc gập đo được (độ), 0 là duỗi thẳng.
    pub flex_deg: f64,
    /// Hướng đơn vị mà khớp giữa nhô ra khỏi trục gốc–đầu mút; `None` khi chi gần duỗi thẳng.
    pub bend: Option<Vec3>,
    /// Nguồn mặt phẳng gập khi chi chạy IK.
    pub plane: Option<PlaneSource>,
    /// Nhánh gập khi chi chạy IK.
    pub branch: Option<Branch>,
    /// Bộ giải đang giữ nhánh ngược pole (`IK_BRANCH_HELD`).
    pub held: bool,
    /// Ràng buộc vô nghiệm ở khung này (chi rơi về FK, không kéo xương).
    pub infeasible: Option<Infeasible>,
}

/// Một diễn viên trong một khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActorFrame {
    /// Biến đổi thế giới của hệ nhân vật.
    pub root: Transform,
    /// Độ dời hông đã dùng (hệ nhân vật, mét); 0 khi không cần chỉnh.
    pub hip_offset: Vec3,
    pub bones: BTreeMap<String, Transform>,
    pub sockets: BTreeMap<String, Transform>,
    pub limbs: BTreeMap<LimbChain, LimbFrame>,
    /// Socket theo pose DỰNG (root + pose của track, không IK, không khóa). Dùng để nhận ra chân
    /// trụ khai báo nhầm bên và đo chuyển động gốc.
    pub authored_sockets: BTreeMap<String, Transform>,
}

/// Loại nguồn điều khiển đạo cụ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriverKind {
    Curve,
    Surface,
    Hand,
    Free,
}

impl DriverKind {
    pub fn of(driver: &PropDriver) -> DriverKind {
        match driver {
            PropDriver::Curve { .. } => DriverKind::Curve,
            PropDriver::Surface { .. } => DriverKind::Surface,
            PropDriver::Hand { .. } => DriverKind::Hand,
            PropDriver::Free { .. } => DriverKind::Free,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DriverKind::Curve => "curve",
            DriverKind::Surface => "surface",
            DriverKind::Hand => "hand",
            DriverKind::Free => "free",
        }
    }
}

/// Một đạo cụ trong một khung: đúng MỘT biến đổi thế giới.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropFrame {
    pub transform: Transform,
    /// Chỉ số khoảng nguồn trong `PropTrack.drivers`.
    pub span: usize,
    pub kind: DriverKind,
    /// Góc bản lề (độ) tại khung.
    pub hinges: BTreeMap<String, f64>,
}

/// Một tiếp xúc đang hiệu lực trong một khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContactFrame {
    pub id: String,
    pub mode: ContactMode,
    /// Tiếp xúc dẫn của nguồn tay dẫn: vật được tính từ tay, sai số bằng 0 theo cấu trúc.
    pub lead: bool,
    /// Biến đổi thế giới của socket nguồn.
    pub source: Transform,
    /// Biến đổi mà socket nguồn phải có: `target ∘ offset`.
    pub goal: Transform,
    pub position_error: f64,
    pub angle_error_deg: f64,
}

/// Một pha chân trụ đang hiệu lực trong một khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SupportFrame {
    pub id: String,
    pub actor: String,
    pub side: BodySide,
    pub part: FootPart,
    pub socket: String,
    /// Bộ giải có ép khóa này ở khung này không (`false` khi tắt ép, hoặc phần chân này chỉ được
    /// đo vì phần khác cùng bên điều khiển chi).
    pub enforced: bool,
    /// Hệ thế giới của mặt đỡ.
    pub surface: Transform,
    /// Mốc khóa trong hệ mặt đỡ.
    pub anchor: Transform,
    /// Socket trong hệ mặt đỡ theo lời giải.
    pub local: Transform,
    /// Socket trong hệ mặt đỡ theo pose dựng.
    pub authored_local: Option<Transform>,
    /// `‖local − anchor‖` (mét).
    pub anchor_error: f64,
}

/// Một đích IK đang điều khiển chi trong một khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetFrame {
    pub id: String,
    pub actor: String,
    pub chain: LimbChain,
    pub weight: f64,
    pub goal: Vec3,
    pub end: Vec3,
    pub position_error: f64,
}

/// Loại ràng buộc của một sai số.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResidualKind {
    Contact,
    Support,
    Target,
}

/// Sai số còn lại của một ràng buộc trong một khung.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Residual {
    pub kind: ResidualKind,
    pub position: f64,
    /// Góc lệch (độ) khi ràng buộc khóa hướng.
    pub angle_deg: Option<f64>,
}

/// Một khung của lời giải.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldFrame {
    pub frame: i64,
    pub tick: Tick,
    pub actors: BTreeMap<String, ActorFrame>,
    pub props: BTreeMap<String, PropFrame>,
    pub contacts: Vec<ContactFrame>,
    pub supports: Vec<SupportFrame>,
    pub targets: Vec<TargetFrame>,
    /// ID ràng buộc → sai số.
    pub residuals: BTreeMap<String, Residual>,
}

/// Lời giải của take trên một khoảng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TakeSolution {
    pub take: DocRef,
    pub fps: Fps,
    pub range: TickRange,
    pub options: SolveOptions,
    pub frames: Vec<WorldFrame>,
    /// Lỗi của bộ giải (vô nghiệm, vòng phụ thuộc, ghi chú pole suy biến…), gộp theo dải khung
    /// liên tiếp, có `range` và `worstFrame`.
    pub issues: Vec<Issue>,
}

impl TakeSolution {
    pub fn frame(&self, frame: i64) -> Option<&WorldFrame> {
        self.frames.iter().find(|f| f.frame == frame)
    }
}

/// Giải `take` trên `range` với tùy chọn mặc định (ép khóa chân trụ).
pub fn solve_take(
    lib: &Library,
    take: &Take,
    range: TickRange,
    fps: Fps,
) -> Result<TakeSolution, Issue> {
    solve_take_with(lib, take, range, fps, SolveOptions::default())
}

/// Giải `take` tại mọi đầu khung của `fps` nằm trong `range`.
///
/// Lỗi (không có lời giải nào): `BAD_RANGE` khi `range` không nằm trong `take.range`;
/// `BAD_REFERENCE` khi thư viện thiếu nhân vật hoặc đạo cụ; lỗi đọc rig của [`LimbRig`].
pub fn solve_take_with(
    lib: &Library,
    take: &Take,
    range: TickRange,
    fps: Fps,
    options: SolveOptions,
) -> Result<TakeSolution, Issue> {
    solve_take_from(lib, take, range, fps, options, None)
}

/// Trạng thái mang qua khung của một chi đang chạy IK.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckpointBend {
    pub actor: String,
    pub chain: LimbChain,
    pub state: BendState,
}

/// Điểm khởi động của bộ giải: toàn bộ trạng thái mang qua khung (hướng gập của các chi đang chạy
/// IK) NGAY TRƯỚC khi giải khung `frame`. Giải tiếp từ điểm này cho kết quả TRÙNG BIT với giải từ
/// đầu take, nên M3 có thể lưu điểm khởi động định kỳ và chỉ giải lại phần cần thiết. Mốc chân trụ
/// tự suy không cần lưu: chúng chỉ phụ thuộc take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SolveCheckpoint {
    pub take: DocRef,
    pub solver: String,
    pub fps: Fps,
    pub options: SolveOptions,
    pub frame: i64,
    pub tick: Tick,
    /// Theo thứ tự (diễn viên, chi).
    pub bends: Vec<CheckpointBend>,
}

impl SolveCheckpoint {
    fn of(take: &Take, fps: Fps, options: SolveOptions, frame: i64, tick: Tick, state: &State) -> Self {
        SolveCheckpoint {
            take: take.doc_ref(),
            solver: SOLVER_VERSION.to_string(),
            fps,
            options,
            frame,
            tick,
            bends: state
                .bends
                .iter()
                .map(|((actor, chain), b)| CheckpointBend {
                    actor: actor.clone(),
                    chain: *chain,
                    state: *b,
                })
                .collect(),
        }
    }

    fn state(&self) -> State {
        State {
            bends: self
                .bends
                .iter()
                .map(|b| ((b.actor.clone(), b.chain), b.state))
                .collect(),
            anchors: BTreeMap::new(),
        }
    }
}

/// Như [`solve_take_with`], nhưng khởi động từ `from` (nếu có) thay vì từ đầu take. Điểm khởi động
/// phải cùng take (`id@version`), cùng phiên bản bộ giải, cùng fps, cùng tùy chọn và nằm ở hoặc
/// trước đầu `range`; ngược lại `BAD_REFERENCE` / `BAD_RANGE`.
pub fn solve_take_from(
    lib: &Library,
    take: &Take,
    range: TickRange,
    fps: Fps,
    options: SolveOptions,
    from: Option<&SolveCheckpoint>,
) -> Result<TakeSolution, Issue> {
    if !range.is_valid() || !take.range.contains_range(&range) {
        return Err(Issue::block(
            codes::BAD_RANGE,
            "Khoảng cần giải phải hợp lệ và nằm trong khoảng của take",
        )
        .id(take.doc_ref().to_string())
        .evidence(format!("range={range} take={}", take.range)));
    }
    let (start, mut state) = match from {
        None => (take.range.start, State::default()),
        Some(cp) => {
            check_checkpoint(cp, take, fps, &options)?;
            if cp.tick > range.start || !take.range.contains(cp.tick) {
                return Err(Issue::block(
                    codes::BAD_RANGE,
                    "Điểm khởi động phải nằm trong take và ở hoặc trước đầu khoảng cần giải",
                )
                .id(take.doc_ref().to_string())
                .evidence(format!("checkpoint={} range={range}", cp.tick)));
            }
            (cp.tick, cp.state())
        }
    };
    let scene = Scene::new(lib, take)?;
    let mut merger = IssueMerger::default();
    let mut frames = Vec::new();
    let warmup = TickRange::new(start, range.end);
    for (frame, tick) in warmup.frames(fps) {
        let mut issues = Vec::new();
        let world = scene.solve_frame(&mut state, frame, tick, &options, &mut issues);
        if range.contains(tick) {
            merger.push(frame, issues);
            frames.push(world);
        }
    }
    let doc = take.doc_ref().to_string();
    let mut issues = merger.finish(fps);
    for i in &mut issues {
        super::check::prefix_doc(i, &doc);
    }
    Ok(TakeSolution {
        take: take.doc_ref(),
        fps,
        range,
        options,
        frames,
        issues,
    })
}

fn check_checkpoint(
    cp: &SolveCheckpoint,
    take: &Take,
    fps: Fps,
    options: &SolveOptions,
) -> Result<(), Issue> {
    let same = cp.take == take.doc_ref()
        && cp.solver == SOLVER_VERSION
        && cp.fps == fps
        && cp.options == *options
        && fps.frame_to_tick(cp.frame) == cp.tick;
    if same {
        Ok(())
    } else {
        Err(Issue::block(
            codes::BAD_REFERENCE,
            "Điểm khởi động thuộc take, phiên bản bộ giải, fps hoặc tùy chọn khác",
        )
        .ids([take.doc_ref().to_string(), cp.take.to_string()])
        .evidence(format!(
            "checkpoint solver={} fps={} options={:?} frame={}; yêu cầu solver={SOLVER_VERSION} fps={} options={options:?}",
            cp.solver,
            cp.fps.as_u32(),
            cp.options,
            cp.frame,
            fps.as_u32()
        )))
    }
}

/// Điểm khởi động tại khung đầu take và sau mỗi `every` khung, cho tới trước `until` (một lượt giải
/// từ đầu take). `every` phải dương.
pub fn solve_checkpoints(
    lib: &Library,
    take: &Take,
    fps: Fps,
    options: SolveOptions,
    every: i64,
    until: Tick,
) -> Result<Vec<SolveCheckpoint>, Issue> {
    if every <= 0 {
        return Err(Issue::block(codes::BAD_VALUE, "Khoảng cách điểm khởi động phải dương")
            .evidence(format!("every={every}")));
    }
    let scene = Scene::new(lib, take)?;
    let mut state = State::default();
    let mut out = Vec::new();
    let end = Tick(until.0.min(take.range.end.0));
    if end <= take.range.start {
        return Ok(out);
    }
    let mut first = None;
    for (frame, tick) in TickRange::new(take.range.start, end).frames(fps) {
        let f0 = *first.get_or_insert(frame);
        if (frame - f0) % every == 0 {
            out.push(SolveCheckpoint::of(take, fps, options, frame, tick, &state));
        }
        let mut issues = Vec::new();
        scene.solve_frame(&mut state, frame, tick, &options, &mut issues);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Gộp lỗi theo khung thành dải.

struct FrameIssue {
    issue: Issue,
    value: f64,
}

struct Run {
    first: i64,
    last: i64,
    worst_frame: i64,
    worst: f64,
    issue: Issue,
}

#[derive(Default)]
struct IssueMerger {
    open: BTreeMap<(String, Vec<String>), Run>,
    done: Vec<Run>,
}

impl IssueMerger {
    fn push(&mut self, frame: i64, issues: Vec<FrameIssue>) {
        let mut seen = BTreeSet::new();
        for FrameIssue { issue, value } in issues {
            let key = (issue.code.clone(), issue.ids.clone());
            if !seen.insert(key.clone()) {
                // Cùng mã, cùng ID trong một khung: giữ bản nặng hơn.
                if let Some(run) = self.open.get_mut(&key) {
                    if value > run.worst {
                        run.worst = value;
                        run.worst_frame = frame;
                        run.issue = issue;
                    }
                }
                continue;
            }
            match self.open.remove(&key) {
                Some(mut run) if run.last + 1 == frame => {
                    run.last = frame;
                    if value > run.worst {
                        run.worst = value;
                        run.worst_frame = frame;
                        run.issue = issue;
                    }
                    self.open.insert(key, run);
                }
                old => {
                    self.done.extend(old);
                    self.open.insert(
                        key,
                        Run {
                            first: frame,
                            last: frame,
                            worst_frame: frame,
                            worst: value,
                            issue,
                        },
                    );
                }
            }
        }
        // Dải nào không xuất hiện ở khung này thì đóng lại.
        let stale: Vec<_> = self
            .open
            .iter()
            .filter(|(_, r)| r.last != frame)
            .map(|(k, _)| k.clone())
            .collect();
        for k in stale {
            if let Some(run) = self.open.remove(&k) {
                self.done.push(run);
            }
        }
    }

    fn finish(mut self, fps: Fps) -> Vec<Issue> {
        self.done.extend(std::mem::take(&mut self.open).into_values());
        self.done.sort_by(|a, b| {
            (a.first, &a.issue.code, &a.issue.ids).cmp(&(b.first, &b.issue.code, &b.issue.ids))
        });
        self.done
            .into_iter()
            .map(|r| {
                let mut issue = r.issue;
                issue.worst_frame = None;
                issue
                    .range(TickRange::from_frames(fps, r.first, r.last + 1))
                    .frame(r.worst_frame)
                    .evidence(format!("frames=[{}, {}]", r.first, r.last + 1))
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Cảnh: tài liệu đã phân giải.

struct Scene<'a> {
    lib: &'a Library,
    take: &'a Take,
    characters: BTreeMap<&'a str, &'a Character>,
    props: BTreeMap<&'a str, &'a Prop>,
    rigs: BTreeMap<(&'a str, LimbChain), LimbRig>,
}

#[derive(Default)]
struct State {
    bends: BTreeMap<(String, LimbChain), BendState>,
    anchors: BTreeMap<(String, String), Option<Transform>>,
}

/// Một diễn viên đang được giải trong khung.
struct Work<'a> {
    character: Cow<'a, Character>,
    root: Transform,
    pose: Pose,
    hip_offset: Vec3,
    infos: BTreeMap<LimbChain, LimbInfo>,
    pending: Vec<LimbChain>,
    fk: FkPose,
    authored: FkPose,
    /// Bằng chứng khi bước chỉnh hông không cứu được chân trụ nào và đã hoàn về 0.
    hip_note: Option<String>,
}

#[derive(Clone)]
struct LimbInfo {
    driver: LimbDriver,
    plane: Option<PlaneSource>,
    branch: Option<Branch>,
    held: bool,
    infeasible: Option<Infeasible>,
    goal: Option<Vec3>,
}

impl LimbInfo {
    fn fk() -> Self {
        LimbInfo {
            driver: LimbDriver::Fk,
            plane: None,
            branch: None,
            held: false,
            infeasible: None,
            goal: None,
        }
    }
}

enum Want {
    /// Biến đổi thế giới của khớp đầu mút (khóa cả hướng).
    EndPose(Transform),
    /// Vị trí thế giới của khớp đầu mút, có thể kèm hướng.
    EndPoint(Vec3, Option<Quat>),
    /// Vị trí thế giới của một socket gắn dưới đầu mút.
    SocketPoint { socket: String, point: Vec3 },
}

struct Goal {
    constraint: String,
    want: Want,
    pole: Option<Vec3>,
    weight: f64,
    driver: LimbDriver,
}

/// Những gì đã biết trong khung đang giải.
struct Known<'w, 'a> {
    props: &'w BTreeMap<String, PropFrame>,
    absent: &'w BTreeSet<String>,
    actors: &'w BTreeMap<String, Work<'a>>,
}

enum Avail<T> {
    Yes(T),
    /// Không bao giờ có ở khung này (thiếu nguồn, thiếu tài liệu).
    Never,
    /// Chưa có, cần chờ một thực thể khác.
    Wait,
}

fn missing(kind: &str, id: &str) -> Issue {
    Issue::block(
        codes::BAD_REFERENCE,
        format!("Thư viện thiếu {kind} mà take tham chiếu"),
    )
    .id(id)
}

impl<'a> Scene<'a> {
    fn new(lib: &'a Library, take: &'a Take) -> Result<Self, Issue> {
        let mut characters = BTreeMap::new();
        let mut rigs = BTreeMap::new();
        for a in &take.actors {
            let c = lib
                .character(&a.character)
                .ok_or_else(|| missing("nhân vật", &a.character.to_string()))?;
            for limb in &c.limbs {
                rigs.insert((a.id.as_str(), limb.chain), LimbRig::from_character(c, limb.chain)?);
            }
            characters.insert(a.id.as_str(), c);
        }
        let mut props = BTreeMap::new();
        for p in &take.props {
            let prop = lib
                .prop(&p.prop)
                .ok_or_else(|| missing("đạo cụ", &p.prop.to_string()))?;
            props.insert(p.id.as_str(), prop);
        }
        Ok(Scene {
            lib,
            take,
            characters,
            props,
            rigs,
        })
    }

    /// Diễn viên dẫn đạo cụ `prop` tại `tick` (nguồn tay dẫn), nếu có.
    fn leader(&self, prop: &str, tick: Tick) -> Option<&'a str> {
        match &self.take.prop(prop)?.driver_at(tick)?.driver {
            PropDriver::Hand { socket, .. } => Some(socket.owner.as_str()),
            _ => None,
        }
    }

    /// Tiếp xúc `c` là tiếp xúc dẫn của nguồn tay dẫn đang hiệu lực.
    fn is_lead(&self, c: &Contact, tick: Tick) -> bool {
        let Some(span) = self
            .take
            .prop(&c.target.owner)
            .and_then(|p| p.driver_at(tick))
        else {
            return false;
        };
        matches!(&span.driver, PropDriver::Hand { socket, grip }
            if c.mode.is_locking() && *socket == c.source && *grip == c.target.socket)
    }

    fn surface_world(&self, surface: &SurfaceRef, known: &Known) -> Avail<Transform> {
        match &surface.owner {
            None => match self.take.stage.surfaces.iter().find(|s| s.id == surface.surface) {
                Some(s) => Avail::Yes(s.frame),
                None => Avail::Never,
            },
            Some(owner) => {
                let Some(face) = self
                    .props
                    .get(owner.as_str())
                    .and_then(|p| p.rest_face(&surface.surface))
                else {
                    return Avail::Never;
                };
                match known.props.get(owner) {
                    Some(pf) => Avail::Yes(pf.transform.compose(&face.frame)),
                    None if known.absent.contains(owner) => Avail::Never,
                    None if self.take.prop(owner).is_none() => Avail::Never,
                    None => Avail::Wait,
                }
            }
        }
    }

    /// Biến đổi thế giới của một socket (diễn viên hoặc đạo cụ) trong khung.
    fn socket_world(&self, r: &SocketRef, known: &Known) -> Avail<Transform> {
        if let Some(work) = known.actors.get(&r.owner) {
            return match work.fk.sockets.get(&r.socket) {
                Some(t) => Avail::Yes(*t),
                None => Avail::Never,
            };
        }
        if self.take.actor(&r.owner).is_some() {
            return Avail::Wait;
        }
        let Some(pf) = known.props.get(&r.owner) else {
            return if known.absent.contains(&r.owner) || self.take.prop(&r.owner).is_none() {
                Avail::Never
            } else {
                Avail::Wait
            };
        };
        match self
            .props
            .get(r.owner.as_str())
            .and_then(|p| p.socket_local_at(&r.socket, &pf.hinges))
        {
            Some(local) => Avail::Yes(pf.transform.compose(&local)),
            None => Avail::Never,
        }
    }

    fn prop_at(
        &self,
        track: &PropTrack,
        tick: Tick,
        known: &Known,
        out: &mut Vec<FrameIssue>,
    ) -> Avail<PropFrame> {
        let Some((span, s)) = track
            .drivers
            .iter()
            .enumerate()
            .find(|(_, s)| s.range.contains(tick))
        else {
            return Avail::Never;
        };
        let hinges = track.hinge_angles_at(tick);
        let frame = |transform: Transform| {
            Avail::Yes(PropFrame {
                transform,
                span,
                kind: DriverKind::of(&s.driver),
                hinges: hinges.clone(),
            })
        };
        match &s.driver {
            PropDriver::Curve { keys } => match sample_transform(keys, tick) {
                Some(t) => frame(t),
                None => Avail::Never,
            },
            PropDriver::Free {
                start,
                velocity,
                angular_velocity,
                gravity,
            } => frame(free_motion(
                start,
                *velocity,
                *angular_velocity,
                *gravity,
                tick_to_seconds(Tick(tick - s.range.start)),
            )),
            PropDriver::Surface { surface, offset } => match self.surface_world(surface, known) {
                Avail::Yes(f) => frame(f.compose(offset)),
                Avail::Never => Avail::Never,
                Avail::Wait => Avail::Wait,
            },
            PropDriver::Hand { socket, grip } => {
                let hand = match self.socket_world(socket, known) {
                    Avail::Yes(t) => t,
                    Avail::Never => return Avail::Never,
                    Avail::Wait => return Avail::Wait,
                };
                let Some(lead) = self.take.lead_contact(&track.id, socket, grip, &s.range) else {
                    out.push(FrameIssue {
                        issue: Issue::block(
                            codes::DRIVER_WITHOUT_CONTACT,
                            "Nguồn tay dẫn không có tiếp xúc dẫn phủ cả khoảng; không tính được vật",
                        )
                        .ids([track.id.as_str(), socket.owner.as_str()]),
                        value: 0.0,
                    });
                    return Avail::Never;
                };
                let local = self
                    .props
                    .get(track.id.as_str())
                    .and_then(|p| p.socket_local_at(grip, &hinges));
                match (lead.offset.inverse(), local.and_then(|l| l.inverse())) {
                    (Some(off), Some(grip_inv)) => frame(hand.compose(&off).compose(&grip_inv)),
                    _ => Avail::Never,
                }
            }
        }
    }

    /// Đầu vào của diễn viên đã sẵn sàng chưa (trừ vật do chính diễn viên dẫn).
    fn actor_ready(&self, track: &ActorTrack, tick: Tick, known: &Known) -> bool {
        let wait = |r: &SocketRef| {
            r.owner != track.id && matches!(self.socket_world(r, known), Avail::Wait)
        };
        for c in self.take.contacts_at(tick) {
            if c.source.owner != track.id || !c.mode.is_locking() || self.is_lead(c, tick) {
                continue;
            }
            if self.leader(&c.target.owner, tick) == Some(track.id.as_str()) {
                continue;
            }
            if wait(&c.target) {
                return false;
            }
        }
        for s in track.supports_at(tick) {
            if matches!(self.surface_world(&s.surface, known), Avail::Wait) {
                return false;
            }
        }
        for t in track.ik_targets_at(tick) {
            if let TargetSpace::Socket { socket } = &t.space {
                if wait(socket) {
                    return false;
                }
            }
        }
        true
    }

    fn solve_frame(
        &self,
        state: &mut State,
        frame: i64,
        tick: Tick,
        options: &SolveOptions,
        out: &mut Vec<FrameIssue>,
    ) -> WorldFrame {
        let take = self.take;
        let mut props: BTreeMap<String, PropFrame> = BTreeMap::new();
        let mut absent: BTreeSet<String> = BTreeSet::new();
        let mut actors: BTreeMap<String, Work<'a>> = BTreeMap::new();
        loop {
            let mut progress = false;
            for track in &take.props {
                if props.contains_key(&track.id) || absent.contains(&track.id) {
                    continue;
                }
                let known = Known {
                    props: &props,
                    absent: &absent,
                    actors: &actors,
                };
                match self.prop_at(track, tick, &known, out) {
                    Avail::Yes(pf) => {
                        props.insert(track.id.clone(), pf);
                        progress = true;
                    }
                    Avail::Never => {
                        absent.insert(track.id.clone());
                        progress = true;
                    }
                    Avail::Wait => {}
                }
            }
            for track in &take.actors {
                if actors.contains_key(&track.id) {
                    continue;
                }
                let known = Known {
                    props: &props,
                    absent: &absent,
                    actors: &actors,
                };
                if !self.actor_ready(track, tick, &known) {
                    continue;
                }
                if let Some(work) = self.solve_actor(state, track, tick, options, &known, out)
                {
                    actors.insert(track.id.clone(), work);
                    progress = true;
                }
            }
            for track in &take.actors {
                let Some(mut work) = actors.remove(&track.id) else {
                    continue;
                };
                if !work.pending.is_empty() {
                    let known = Known {
                        props: &props,
                        absent: &absent,
                        actors: &actors,
                    };
                    if self.solve_pending(state, track, &mut work, tick, &known, out) {
                        progress = true;
                    }
                }
                actors.insert(track.id.clone(), work);
            }
            if !progress {
                break;
            }
        }
        // Thứ gì còn chờ là vòng phụ thuộc.
        for track in &take.props {
            if !props.contains_key(&track.id) && !absent.contains(&track.id) {
                out.push(FrameIssue {
                    issue: Issue::block(
                        codes::DRIVER_CYCLE,
                        "Nguồn điều khiển của vật tạo vòng phụ thuộc; không giải được",
                    )
                    .id(track.id.as_str()),
                    value: 0.0,
                });
            }
        }
        for track in &take.actors {
            let unresolved = match actors.get(&track.id) {
                None => true,
                Some(w) => !w.pending.is_empty(),
            };
            if unresolved {
                out.push(FrameIssue {
                    issue: Issue::block(
                        codes::DRIVER_CYCLE,
                        "Ràng buộc của diễn viên tạo vòng phụ thuộc; không giải được",
                    )
                    .id(track.id.as_str()),
                    value: 0.0,
                });
            }
        }
        self.assemble(state, frame, tick, props, &absent, actors)
    }

    fn solve_actor(
        &self,
        state: &mut State,
        track: &ActorTrack,
        tick: Tick,
        options: &SolveOptions,
        known: &Known,
        out: &mut Vec<FrameIssue>,
    ) -> Option<Work<'a>> {
        let base = *self.characters.get(track.id.as_str())?;
        let root = sample_transform(&track.root, tick).unwrap_or(Transform::IDENTITY);
        let pose = sample_pose(&track.poses, tick);
        let authored = match solve_fk(base, &root, &pose) {
            Ok(fk) => fk,
            Err(issue) => {
                out.push(FrameIssue {
                    issue: issue.id(track.id.as_str()),
                    value: 0.0,
                });
                return None;
            }
        };
        let mut work = Work {
            character: Cow::Borrowed(base),
            root,
            pose,
            hip_offset: Vec3::ZERO,
            infos: BTreeMap::new(),
            pending: Vec::new(),
            fk: FkPose::default(),
            authored,
            hip_note: None,
        };

        // Chân.
        let mut leg_goals = Vec::new();
        for chain in [LimbChain::LegLeft, LimbChain::LegRight] {
            if !self.rigs.contains_key(&(track.id.as_str(), chain)) {
                continue;
            }
            let goal = if options.enforce_supports {
                self.support_goal(state, track, &work, chain, tick, known, out)
            } else {
                None
            };
            let goal = goal.or_else(|| self.target_goal(track, &work, chain, tick, known));
            leg_goals.push((chain, goal));
        }
        if let Some(hip) = base.hip_adjust.as_ref() {
            let locked: Vec<(LimbChain, Vec3)> = leg_goals
                .iter()
                .filter_map(|(chain, g)| {
                    let g = g
                        .as_ref()
                        .filter(|g| matches!(g.driver, LimbDriver::Support { .. }))?;
                    Some((*chain, self.end_estimate(track, &work, *chain, g)?))
                })
                .collect();
            if !locked.is_empty() {
                let (delta, note) = self.hip_offset(track, &work, &locked, hip.max_offset);
                work.hip_note = note;
                if delta != Vec3::ZERO {
                    if let Ok(c) = shifted(base, &hip.bone, &work.root, &work.pose, delta) {
                        work.character = Cow::Owned(c);
                        work.hip_offset = delta;
                    }
                }
            }
        }
        for (chain, goal) in leg_goals {
            self.apply_goal(state, track, &mut work, chain, goal, out);
        }

        // Tay.
        for chain in [LimbChain::ArmLeft, LimbChain::ArmRight] {
            if !self.rigs.contains_key(&(track.id.as_str(), chain)) {
                continue;
            }
            match self.contact_goal(track, &work, chain, tick, known) {
                Avail::Wait => {
                    work.pending.push(chain);
                    // Tạm FK; giải lại sau khi vật do chính diễn viên dẫn đã biết.
                    self.apply_goal(state, track, &mut work, chain, None, out);
                }
                Avail::Yes(goal) => {
                    self.apply_goal(state, track, &mut work, chain, Some(goal), out)
                }
                Avail::Never => {
                    let goal = self.target_goal(track, &work, chain, tick, known);
                    self.apply_goal(state, track, &mut work, chain, goal, out);
                }
            }
        }
        match solve_fk(&work.character, &work.root, &work.pose) {
            Ok(fk) => work.fk = fk,
            Err(issue) => {
                out.push(FrameIssue {
                    issue: issue.id(track.id.as_str()),
                    value: 0.0,
                });
                return None;
            }
        }
        Some(work)
    }

    /// Giải các tay đang chờ vật do chính diễn viên dẫn. `true` nếu đã giải được.
    #[allow(clippy::too_many_arguments)]
    fn solve_pending(
        &self,
        state: &mut State,
        track: &ActorTrack,
        work: &mut Work<'a>,
        tick: Tick,
        known: &Known,
        out: &mut Vec<FrameIssue>,
    ) -> bool {
        let mut goals = Vec::new();
        for chain in &work.pending {
            match self.contact_goal_inner(track, work, *chain, tick, known) {
                Avail::Wait => return false,
                Avail::Yes(g) => goals.push((*chain, Some(g))),
                Avail::Never => goals.push((*chain, None)),
            }
        }
        work.pending.clear();
        for (chain, goal) in goals {
            let goal = goal.or_else(|| self.target_goal(track, work, chain, tick, known));
            self.apply_goal(state, track, work, chain, goal, out);
        }
        match solve_fk(&work.character, &work.root, &work.pose) {
            Ok(fk) => work.fk = fk,
            Err(issue) => out.push(FrameIssue {
                issue: issue.id(track.id.as_str()),
                value: 0.0,
            }),
        }
        true
    }

    fn anchor(
        &self,
        state: &mut State,
        track: &ActorTrack,
        span: &SupportSpan,
        socket: &str,
    ) -> Option<Transform> {
        if let Some(a) = span.anchor {
            return Some(a);
        }
        let key = (track.id.clone(), span.id.clone());
        if let Some(a) = state.anchors.get(&key) {
            return *a;
        }
        let value = (|| {
            let character = *self.characters.get(track.id.as_str())?;
            let t0 = span.range.start;
            let root = sample_transform(&track.root, t0).unwrap_or(Transform::IDENTITY);
            let pose = sample_pose(&track.poses, t0);
            let world = *solve_fk(character, &root, &pose).ok()?.sockets.get(socket)?;
            let surface = match &span.surface.owner {
                None => self
                    .take
                    .stage
                    .surfaces
                    .iter()
                    .find(|s| s.id == span.surface.surface)?
                    .frame,
                Some(_) => {
                    crate::query::surface_frame(self.take, Some(self.lib), &span.surface, t0)?
                }
            };
            let mut local = surface.inverse()?.compose(&world);
            local.translation.z = 0.0;
            Some(local)
        })();
        state.anchors.insert(key, value);
        value
    }

    #[allow(clippy::too_many_arguments)]
    fn support_goal(
        &self,
        state: &mut State,
        track: &ActorTrack,
        work: &Work,
        chain: LimbChain,
        tick: Tick,
        known: &Known,
        out: &mut Vec<FrameIssue>,
    ) -> Option<Goal> {
        let side = chain.side();
        let rank = |p: FootPart| match p {
            FootPart::Sole => 0,
            FootPart::Heel => 1,
            FootPart::Toe => 2,
        };
        let span = track
            .supports_at(tick)
            .filter(|s| s.side == side)
            .min_by_key(|s| rank(s.part))?;
        let character = *self.characters.get(track.id.as_str())?;
        let rig = self.rigs.get(&(track.id.as_str(), chain))?;
        let Some(socket) = character.foot_socket(side, span.part).map(|s| s.id.clone()) else {
            out.push(FrameIssue {
                issue: Issue::block(
                    codes::BAD_REFERENCE,
                    "Rig không khai báo socket bàn chân cho khoảng chân trụ",
                )
                .ids([track.id.as_str(), span.id.as_str()]),
                value: 0.0,
            });
            return None;
        };
        let surface = match self.surface_world(&span.surface, known) {
            Avail::Yes(t) => t,
            _ => return None,
        };
        let Some(anchor) = self.anchor(state, track, span, &socket) else {
            out.push(FrameIssue {
                issue: Issue::block(
                    codes::BAD_REFERENCE,
                    "Không xác định được mốc chân trụ ở đầu khoảng",
                )
                .ids([track.id.as_str(), span.id.as_str()]),
                value: 0.0,
            });
            return None;
        };
        let mark = surface.compose(&anchor);
        let want = match span.part {
            FootPart::Sole => {
                let end = bone_from_socket(character, &work.pose, &rig.joints[2], &socket, &mark)
                    .ok()?;
                Want::EndPose(end)
            }
            FootPart::Heel | FootPart::Toe => {
                // Chỉ khóa vị trí của gót/mũi; hướng thế giới của bàn chân lấy từ pose dựng để
                // bàn chân quay quanh mốc đúng như người dựng đặt (không bị đổi theo cẳng chân).
                let rotation = work.authored.bones.get(&rig.joints[2])?.rotation;
                let local = fk::socket_in_bone(character, &work.pose, &rig.joints[2], &socket)
                    .ok()?
                    .translation;
                Want::EndPose(Transform::new(
                    mark.translation - rotation.rotate(local),
                    rotation,
                ))
            }
        };
        Some(Goal {
            constraint: span.id.clone(),
            want,
            pole: None,
            weight: 1.0,
            driver: LimbDriver::Support {
                id: span.id.clone(),
            },
        })
    }

    fn target_goal(
        &self,
        track: &ActorTrack,
        work: &Work,
        chain: LimbChain,
        tick: Tick,
        known: &Known,
    ) -> Option<Goal> {
        let target = track.ik_target_at(chain, tick)?;
        let (p, q) = sample_target_pose(&target.keys, tick)?;
        let frame = match &target.space {
            TargetSpace::World => Transform::IDENTITY,
            TargetSpace::Root => work.root,
            TargetSpace::Socket { socket } => {
                if socket.owner == track.id {
                    *work.fk.sockets.get(&socket.socket).or_else(|| {
                        work.authored.sockets.get(&socket.socket)
                    })?
                } else {
                    match self.socket_world(socket, known) {
                        Avail::Yes(t) => t,
                        _ => return None,
                    }
                }
            }
        };
        let position = frame.apply_point(p);
        let rotation = q.map(|q| frame.rotation.mul(q));
        let weight = blend_weight(target, tick);
        if weight <= 0.0 {
            return None;
        }
        Some(Goal {
            constraint: target.id.clone(),
            want: Want::EndPoint(position, rotation),
            pole: target.pole,
            weight,
            driver: LimbDriver::Target {
                id: target.id.clone(),
                weight,
            },
        })
    }

    fn contact_goal(
        &self,
        track: &ActorTrack,
        work: &Work,
        chain: LimbChain,
        tick: Tick,
        known: &Known,
    ) -> Avail<Goal> {
        self.contact_goal_inner(track, work, chain, tick, known)
    }

    /// Đích từ tiếp xúc khóa (không phải tiếp xúc dẫn) có nguồn trên chi `chain`. `Wait` khi đích
    /// chưa được tính (vật do chính diễn viên dẫn).
    fn contact_goal_inner(
        &self,
        track: &ActorTrack,
        work: &Work,
        chain: LimbChain,
        tick: Tick,
        known: &Known,
    ) -> Avail<Goal> {
        let character = &work.character;
        let contact = self
            .take
            .contacts_at(tick)
            .filter(|c| {
                c.source.owner == track.id
                    && c.mode.is_locking()
                    && !self.is_lead(c, tick)
                    && character.chain_of_socket(&c.source.socket) == Some(chain)
            })
            .fold(None, |best: Option<&Contact>, c| match best {
                Some(b) if b.priority >= c.priority => Some(b),
                _ => Some(c),
            });
        let Some(c) = contact else {
            return Avail::Never;
        };
        let target = match self.socket_world(&c.target, known) {
            Avail::Yes(t) => t,
            Avail::Never => return Avail::Never,
            Avail::Wait => return Avail::Wait,
        };
        let Some(rig) = self.rigs.get(&(track.id.as_str(), chain)) else {
            return Avail::Never;
        };
        let mark = target.compose(&c.offset);
        let want = if c.mode.locks_rotation() {
            match bone_from_socket(character, &work.pose, &rig.joints[2], &c.source.socket, &mark)
            {
                Ok(end) => Want::EndPose(end),
                Err(_) => return Avail::Never,
            }
        } else {
            Want::SocketPoint {
                socket: c.source.socket.clone(),
                point: mark.translation,
            }
        };
        Avail::Yes(Goal {
            constraint: c.id.clone(),
            want,
            pole: None,
            weight: 1.0,
            driver: LimbDriver::Contact { id: c.id.clone() },
        })
    }

    /// Ước lượng vị trí đầu mút mà đích yêu cầu (cho bước chỉnh hông).
    fn end_estimate(
        &self,
        track: &ActorTrack,
        work: &Work,
        chain: LimbChain,
        goal: &Goal,
    ) -> Option<Vec3> {
        let rig = self.rigs.get(&(track.id.as_str(), chain))?;
        match &goal.want {
            Want::EndPose(t) => Some(t.translation),
            Want::EndPoint(p, _) => Some(*p),
            Want::SocketPoint { socket, point } => {
                let local =
                    fk::socket_in_bone(&work.character, &work.pose, &rig.joints[2], socket).ok()?;
                let rot = work.authored.bones.get(&rig.joints[2])?.rotation;
                Some(*point - rot.rotate(local.translation))
            }
        }
    }

    /// Độ dời hông (hệ nhân vật) nhỏ nhất tìm được để mọi chân trụ vào tầm, trong `±max_offset`.
    ///
    /// Nếu sau khi kẹp vào miền vẫn còn chân trụ thiếu tầm và độ dời KHÔNG cứu thêm được chân nào
    /// so với không dời, trả độ dời 0 kèm bằng chứng: giữ một độ dời không giải được ràng buộc nào
    /// chỉ kéo các chi khác (chân FK, bàn chân bên kia) xuyên sàn hoặc trượt.
    fn hip_offset(
        &self,
        track: &ActorTrack,
        work: &Work,
        locked: &[(LimbChain, Vec3)],
        max_offset: Vec3,
    ) -> (Vec3, Option<String>) {
        let mut legs = Vec::new();
        for (chain, goal) in locked {
            let Some(rig) = self.rigs.get(&(track.id.as_str(), *chain)) else {
                continue;
            };
            let Ok(base) = LimbBase::of(&work.character, rig, &work.root, &work.pose) else {
                continue;
            };
            let [a, b] = rig.lengths;
            let lo = distance_at(a, b, rig.flex_deg[1]) + HIP_MARGIN;
            let hi = distance_at(a, b, rig.flex_deg[0]) - HIP_MARGIN;
            legs.push((base.origin(rig), *goal, lo, hi));
        }
        let count = |shift: Vec3| {
            legs.iter()
                .filter(|(s, g, lo, hi)| {
                    let d = (*g - (*s + shift)).length();
                    d >= *lo - HIP_MARGIN && d <= *hi + HIP_MARGIN
                })
                .count()
        };
        let feasible = |shift: Vec3| count(shift) == legs.len();
        if legs.is_empty() || feasible(Vec3::ZERO) {
            return (Vec3::ZERO, None);
        }
        let rot = work.root.rotation;
        let clamp = |shift: Vec3| {
            let c = rot.inverse().rotate(shift);
            Vec3::new(
                c.x.clamp(-max_offset.x, max_offset.x),
                c.y.clamp(-max_offset.y, max_offset.y),
                c.z.clamp(-max_offset.z, max_offset.z),
            )
        };
        let mut shift = Vec3::ZERO;
        for _ in 0..HIP_ITERATIONS {
            for (s, g, lo, hi) in &legs {
                let v = *g - (*s + shift);
                let d = v.length();
                if let Some(u) = v.normalized() {
                    let want = d.clamp(*lo, (*hi).max(*lo));
                    shift = shift + u * (d - want);
                }
            }
            shift = rot.rotate(clamp(shift));
            if feasible(shift) {
                break;
            }
        }
        let local = clamp(shift);
        let world = rot.rotate(local);
        let (with, without) = (count(world), count(Vec3::ZERO));
        if with == legs.len() || with > without {
            return (local, None);
        }
        let note = format!(
            "hipAdjust=reverted tried=({:.4}, {:.4}, {:.4}) maxOffset=({}, {}, {}) feasibleLegs={without}/{}",
            local.x,
            local.y,
            local.z,
            max_offset.x,
            max_offset.y,
            max_offset.z,
            legs.len()
        );
        (Vec3::ZERO, Some(note))
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_goal(
        &self,
        state: &mut State,
        track: &ActorTrack,
        work: &mut Work,
        chain: LimbChain,
        goal: Option<Goal>,
        out: &mut Vec<FrameIssue>,
    ) {
        let key = (track.id.clone(), chain);
        let Some(rig) = self.rigs.get(&(track.id.as_str(), chain)) else {
            return;
        };
        let Some(goal) = goal else {
            state.bends.remove(&key);
            work.infos.insert(chain, LimbInfo::fk());
            return;
        };
        let prev = state.bends.get(&key).copied();
        match solve_goal(&work.character, rig, &work.root, &work.pose, &goal, prev.as_ref()) {
            Ok(sol) => {
                let goal_point = match &goal.want {
                    Want::EndPose(t) => Some(t.translation),
                    Want::EndPoint(p, _) => Some(*p),
                    Want::SocketPoint { .. } => None,
                };
                for issue in sol.ik.diagnostics() {
                    out.push(FrameIssue {
                        issue: issue.id(track.id.as_str()),
                        value: 0.0,
                    });
                }
                // Hướng đích bắt cổ tay/cẳng tay vượt giới hạn: không kẹp, báo vô nghiệm.
                for (joint, m) in &sol.limit_excess {
                    out.push(FrameIssue {
                        issue: Issue::block(
                            codes::IK_ORIENTATION_LIMIT,
                            "Hướng đích bắt khớp vượt giới hạn khai báo; bộ giải không kẹp",
                        )
                        .ids([goal.constraint.as_str(), super::ik::chain_name(chain)])
                        .id(track.id.as_str())
                        .id(joint.as_str())
                        .evidence(format!(
                            "flexDeg={:.2} devDeg={:.2} twistDeg={:.2} overDeg={:.2}",
                            m.flex_deg, m.dev_deg, m.twist_deg, m.over_deg
                        )),
                        value: m.over_deg,
                    });
                }
                blend_into(&mut work.pose, rig, &sol, goal.weight);
                state.bends.insert(key, sol.ik.state);
                work.infos.insert(
                    chain,
                    LimbInfo {
                        driver: goal.driver,
                        plane: Some(sol.ik.plane),
                        branch: Some(sol.ik.state.branch),
                        held: sol.ik.state.is_held(),
                        infeasible: None,
                        goal: goal_point,
                    },
                );
            }
            Err(failure) => {
                state.bends.remove(&key);
                let value = failure.infeasible().map_or(0.0, |i| i.shortfall);
                let mut issue = failure.to_issue().id(track.id.as_str());
                if let (LimbDriver::Support { .. }, Some(note)) = (&goal.driver, &work.hip_note) {
                    issue = issue.evidence(note.clone());
                }
                out.push(FrameIssue { issue, value });
                work.infos.insert(
                    chain,
                    LimbInfo {
                        driver: goal.driver,
                        infeasible: failure.infeasible().cloned(),
                        ..LimbInfo::fk()
                    },
                );
            }
        }
    }

    fn assemble(
        &self,
        state: &mut State,
        frame: i64,
        tick: Tick,
        props: BTreeMap<String, PropFrame>,
        absent: &BTreeSet<String>,
        actors: BTreeMap<String, Work<'a>>,
    ) -> WorldFrame {
        let known = Known {
            props: &props,
            absent,
            actors: &actors,
        };
        let mut contacts = Vec::new();
        let mut residuals = BTreeMap::new();
        for c in self.take.contacts_at(tick) {
            let (Avail::Yes(source), Avail::Yes(target)) = (
                self.socket_world(&c.source, &known),
                self.socket_world(&c.target, &known),
            ) else {
                continue;
            };
            let goal = target.compose(&c.offset);
            let position_error = source.translation.distance(goal.translation);
            let angle_error_deg = source.rotation.angle_to(goal.rotation).to_degrees();
            residuals.insert(
                c.id.clone(),
                Residual {
                    kind: ResidualKind::Contact,
                    position: position_error,
                    angle_deg: c.mode.locks_rotation().then_some(angle_error_deg),
                },
            );
            contacts.push(ContactFrame {
                id: c.id.clone(),
                mode: c.mode,
                lead: self.is_lead(c, tick),
                source,
                goal,
                position_error,
                angle_error_deg,
            });
        }
        let mut supports = Vec::new();
        let mut targets = Vec::new();
        let mut frames = BTreeMap::new();
        for track in &self.take.actors {
            let Some(work) = actors.get(&track.id) else {
                continue;
            };
            let character: &Character = &work.character;
            for span in track.supports_at(tick) {
                let Some(socket) = character.foot_socket(span.side, span.part).map(|s| &s.id)
                else {
                    continue;
                };
                let (Avail::Yes(surface), Some(world)) = (
                    self.surface_world(&span.surface, &known),
                    work.fk.sockets.get(socket),
                ) else {
                    continue;
                };
                let Some(anchor) = self.anchor(state, track, span, socket) else {
                    continue;
                };
                let Some(inv) = surface.inverse() else {
                    continue;
                };
                let local = inv.compose(world);
                let authored_local = work.authored.sockets.get(socket).map(|a| inv.compose(a));
                let anchor_error = local.translation.distance(anchor.translation);
                let enforced = matches!(
                    work.infos.get(&span_chain(span.side)).map(|i| &i.driver),
                    Some(LimbDriver::Support { id }) if *id == span.id
                );
                residuals.insert(
                    span.id.clone(),
                    Residual {
                        kind: ResidualKind::Support,
                        position: anchor_error,
                        angle_deg: (span.part == FootPart::Sole)
                            .then(|| local.rotation.angle_to(anchor.rotation).to_degrees()),
                    },
                );
                supports.push(SupportFrame {
                    id: span.id.clone(),
                    actor: track.id.clone(),
                    side: span.side,
                    part: span.part,
                    socket: socket.clone(),
                    enforced,
                    surface,
                    anchor,
                    local,
                    authored_local,
                    anchor_error,
                });
            }
            let mut limbs = BTreeMap::new();
            for (chain, info) in &work.infos {
                let Some(rig) = self.rigs.get(&(track.id.as_str(), *chain)) else {
                    continue;
                };
                let pos = |i: usize| {
                    work.fk
                        .bones
                        .get(&rig.joints[i])
                        .map_or(Vec3::ZERO, |t| t.translation)
                };
                let (origin, mid, end) = (pos(0), pos(1), pos(2));
                let upper = mid - origin;
                let lower = end - mid;
                let flex_deg = upper
                    .normalized()
                    .zip(lower.normalized())
                    .map_or(0.0, |(u, l)| u.cross(l).length().atan2(u.dot(l)).to_degrees());
                let axis = (end - origin).normalized();
                let bend = axis.and_then(|u| {
                    let r = upper - u * upper.dot(u);
                    (r.length() > 1e-6 * (rig.lengths[0] + rig.lengths[1]))
                        .then(|| r.normalized())
                        .flatten()
                });
                if let (LimbDriver::Target { id, weight }, Some(goal)) = (&info.driver, info.goal)
                {
                    let position_error = end.distance(goal);
                    if *weight >= 1.0 {
                        residuals.insert(
                            id.clone(),
                            Residual {
                                kind: ResidualKind::Target,
                                position: position_error,
                                angle_deg: None,
                            },
                        );
                    }
                    targets.push(TargetFrame {
                        id: id.clone(),
                        actor: track.id.clone(),
                        chain: *chain,
                        weight: *weight,
                        goal,
                        end,
                        position_error,
                    });
                }
                limbs.insert(
                    *chain,
                    LimbFrame {
                        chain: *chain,
                        driver: info.driver.clone(),
                        origin,
                        mid,
                        end,
                        flex_deg,
                        bend,
                        plane: info.plane,
                        branch: info.branch,
                        held: info.held,
                        infeasible: info.infeasible.clone(),
                    },
                );
            }
            frames.insert(
                track.id.clone(),
                ActorFrame {
                    root: work.root,
                    hip_offset: work.hip_offset,
                    bones: work.fk.bones.clone(),
                    sockets: work.fk.sockets.clone(),
                    limbs,
                    authored_sockets: work.authored.sockets.clone(),
                },
            );
        }
        WorldFrame {
            frame,
            tick,
            actors: frames,
            props,
            contacts,
            supports,
            targets,
            residuals,
        }
    }
}

fn span_chain(side: BodySide) -> LimbChain {
    match side {
        BodySide::Left => LimbChain::LegLeft,
        BodySide::Right => LimbChain::LegRight,
    }
}

/// Trọng số IK của đích tại `tick` theo `blendIn`/`blendOut` (cửa sổ trộn nằm trong khoảng).
fn blend_weight(target: &crate::model::IkTarget, tick: Tick) -> f64 {
    let r = target.range;
    let mut w: f64 = 1.0;
    if target.blend_in.0 > 0 {
        w = w.min((tick - r.start) as f64 / target.blend_in.0 as f64);
    }
    if target.blend_out.0 > 0 {
        w = w.min((r.end - tick) as f64 / target.blend_out.0 as f64);
    }
    w.clamp(0.0, 1.0)
}

/// Hông dời `delta` (hệ nhân vật): bản sao rig với `rest` của khớp hông tịnh tiến tương ứng.
fn shifted(
    character: &Character,
    bone: &str,
    root: &Transform,
    pose: &Pose,
    delta: Vec3,
) -> Result<Character, Issue> {
    let parent = fk::parent_world(character, root, pose, bone)?.rotation;
    let local = parent.inverse().rotate(root.rotation.rotate(delta));
    let mut c = character.clone();
    if let Some(b) = c.bones.iter_mut().find(|b| b.id == bone) {
        b.rest.translation = b.rest.translation + local;
    }
    Ok(c)
}

fn solve_goal(
    character: &Character,
    rig: &LimbRig,
    root: &Transform,
    pose: &Pose,
    goal: &Goal,
    prev: Option<&BendState>,
) -> Result<LimbSolution, IkFailure> {
    let base = LimbBase::of(character, rig, root, pose)?;
    let with_pole = |g: LimbGoal| LimbGoal { pole: goal.pole, ..g };
    match &goal.want {
        Want::EndPose(t) => solve_limb(
            rig,
            &base,
            &with_pole(LimbGoal::pose(goal.constraint.clone(), t)),
            prev,
        ),
        Want::EndPoint(p, q) => solve_limb(
            rig,
            &base,
            &with_pole(LimbGoal {
                rotation: *q,
                ..LimbGoal::position(goal.constraint.clone(), *p)
            }),
            prev,
        ),
        Want::SocketPoint { socket, point } => {
            let local = fk::socket_in_bone(character, pose, &rig.joints[2], socket)?.translation;
            let mut rot = fk::bone_world(character, root, pose, &rig.joints[2])?.rotation;
            let mut last = None;
            for _ in 0..SOCKET_ITERATIONS {
                let target = *point - rot.rotate(local);
                let sol = solve_limb(
                    rig,
                    &base,
                    &with_pole(LimbGoal::position(goal.constraint.clone(), target)),
                    prev,
                )?;
                let mut trial = pose.clone();
                sol.apply_to(rig, &mut trial);
                let end = fk::bone_world(character, root, &trial, &rig.joints[2])?;
                let settled = end.apply_point(local).distance(*point) <= SOCKET_TOLERANCE;
                rot = end.rotation;
                last = Some(sol);
                if settled {
                    break;
                }
            }
            last.ok_or_else(|| {
                IkFailure::Invalid(Issue::block(codes::BAD_VALUE, "Không lặp được đích socket"))
            })
        }
    }
}

/// Ghi lời giải vào pose, trộn theo `weight` với pose FK bằng slerp từng khớp.
fn blend_into(pose: &mut Pose, rig: &LimbRig, sol: &LimbSolution, weight: f64) {
    if weight >= 1.0 {
        sol.apply_to(rig, pose);
        return;
    }
    let ik = [Some(sol.root_local), Some(sol.mid_local), sol.end_local];
    for (joint, q) in rig.joints.iter().zip(ik) {
        if let Some(q) = q {
            let from = pose.get(joint).copied().unwrap_or(Quat::IDENTITY);
            let to = if from.dot(q) < 0.0 {
                Quat::new(-q.x, -q.y, -q.z, -q.w)
            } else {
                q
            };
            pose.insert(joint.clone(), from.slerp(to, weight));
        }
    }
}
