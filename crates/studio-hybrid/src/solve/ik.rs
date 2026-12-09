//! IK hai đoạn trong 3D: hình học thuần, không phụ thuộc rig.
//!
//! Ký hiệu theo đặc tả "Giải khớp mà không lật khuỷu": `S` gốc chi, `G` đích đầu mút, `a`, `b`
//! chiều dài hai đoạn, `d = ‖G − S‖`, `u = (G − S)/d`, `n` hướng vuông góc `u` trong mặt phẳng gập
//! (phía khớp giữa nhô ra):
//!
//! ```text
//! x = (d² + a² − b²) / (2d)
//! h = sqrt(max(0, a² − x²))
//! E = S + x·u + h·n
//! flex = acos(clamp((d² − a² − b²) / (2ab), −1, 1))        0 = duỗi thẳng
//! ```
//!
//! `h` và `flex` được tính bằng dạng tương đương ổn định số (công thức Heron và nửa góc) để không
//! mất chữ số khi sát thẳng hoặc sát gập hết; giá trị trùng công thức trên trong sai số làm tròn.
//!
//! Hàm KHÔNG kẹp đích. Đích ngoài miền trả [`Infeasible`] có cấu trúc; đầu mút của nghiệm luôn
//! đúng bằng đích đã cho.
use crate::issue::{codes, Issue};
use crate::math::{Quat, Vec3};
use crate::model::LimbChain;
use serde::{Deserialize, Serialize};

/// Góc (độ) giữa pole và đường thẳng `u` mà dưới đó pole bị coi là suy biến: bộ giải VÀO chế độ
/// vận chuyển mặt phẳng gập.
pub const POLE_ENTER_DEG: f64 = 10.0;
/// Góc (độ) mà trên đó bộ giải RA khỏi chế độ vận chuyển. Lớn hơn [`POLE_ENTER_DEG`] để pole dao
/// động quanh một ngưỡng không làm mặt phẳng gập nhấp nháy. Dải giữa hai ngưỡng cũng là quãng mà
/// `n` vận chuyển được xoay dần về pole trên đường ra; dải rộng hơn thì xoay chậm hơn.
pub const POLE_EXIT_DEG: f64 = 25.0;
/// `d` không lớn hơn giá trị này (mét) thì hướng `u` không xác định: `SINGULAR`.
pub const DISTANCE_EPS: f64 = 1e-9;
/// Dung sai (độ) khi so góc gập với miền `[lo, hi]`, để đích đặt đúng tại giới hạn không bị loại
/// vì làm tròn. Đích không bị dời; góc gập báo ra vẫn là góc thật.
pub const FLEX_EPS_DEG: f64 = 1e-9;
/// Dung sai TƯƠNG ĐỐI khi so `d` với `a + b` và `|a − b|`, chỉ để hấp thụ sai số làm tròn của đích
/// đặt đúng tại biên tầm với (cỡ 10⁻¹² m với chi dài 1 m). Đích không bị dời; phần lệch nằm trong
/// `IkSolution::length_error`.
pub const REACH_EPS: f64 = 1e-12;

const UNIT_TOLERANCE: f64 = 1e-6;

/// Nhánh gập so với pole. `Pole`: khớp giữa nằm về phía pole (σ = +1, mặc định của mọi rig).
/// `Anti`: khớp giữa nằm phía đối diện (σ = −1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Branch {
    Pole,
    Anti,
}

impl Branch {
    /// σ của công thức `E = S + x·u + σ·h·n_pole`.
    pub fn sign(self) -> f64 {
        match self {
            Branch::Pole => 1.0,
            Branch::Anti => -1.0,
        }
    }
}

/// Nguồn của hướng `n` trong một lời giải.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaneSource {
    /// Pole chiếu lên mặt phẳng vuông góc `u`.
    Pole,
    /// Pole suy biến: `n` của khung trước được vận chuyển song song theo trục mới.
    Transported,
    /// Đang rời vùng suy biến: `n` vận chuyển được xoay dần về phía pole.
    Blended,
    /// Pole suy biến và không có khung trước: hướng nghỉ dự phòng của rig.
    RestFallback,
}

/// Trạng thái mặt phẳng gập của MỘT chi sau một lần giải, truyền tường minh cho lần giải kế tiếp.
/// Không có trạng thái ẩn nào khác: cùng chuỗi đầu vào theo tick cho cùng chuỗi kết quả.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BendState {
    /// `u` của lần giải trước (đơn vị, hệ thế giới).
    pub axis: Vec3,
    /// `n` của lần giải trước (đơn vị, vuông góc `axis`).
    pub normal: Vec3,
    /// Góc (độ) giữa pole và đường thẳng `axis` ở lần giải trước; cho biết lần này chi đang đi
    /// ra hay đi vào vùng suy biến.
    pub pole_angle_deg: f64,
    /// Nhánh thực tế: phía của `normal` so với pole.
    pub branch: Branch,
    /// Nhánh mà mốc gần nhất cho phép (mặc định `Pole`). Khác `branch` nghĩa là bộ giải đang giữ
    /// liên tục ở nhánh ngược và chờ mốc cho phép đổi.
    pub intended: Branch,
    /// Đang ở chế độ vận chuyển (đã vào vùng suy biến và chưa ra khỏi ngưỡng ra).
    pub transporting: bool,
}

impl BendState {
    /// Nhánh thực tế khác nhánh được phép và pole đã xác định trở lại (không còn vận chuyển):
    /// cần mốc đổi nhánh hoặc người duyệt. Trong vùng suy biến phía của pole chưa đáng tin nên
    /// chưa kết luận.
    pub fn is_held(&self) -> bool {
        self.branch != self.intended && !self.transporting
    }

    /// Cùng trạng thái sau khi cả thế giới bị xoay bởi `rotation`.
    pub fn rotated(&self, rotation: Quat) -> BendState {
        BendState {
            axis: rotation.rotate(self.axis),
            normal: rotation.rotate(self.normal),
            ..*self
        }
    }
}

/// Loại vô nghiệm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InfeasibleKind {
    /// `d > a + b`: đích xa hơn chi duỗi thẳng.
    TooFar,
    /// `d < |a − b|`: đích gần hơn chi gập hết.
    TooNear,
    /// `d ≈ 0` (hướng `u` không xác định) hoặc không xác định được mặt phẳng gập.
    Singular,
    /// Tam giác tồn tại nhưng góc gập yêu cầu nằm ngoài miền của rig.
    JointLimit,
}

impl InfeasibleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InfeasibleKind::TooFar => "TOO_FAR",
            InfeasibleKind::TooNear => "TOO_NEAR",
            InfeasibleKind::Singular => "SINGULAR",
            InfeasibleKind::JointLimit => "JOINT_LIMIT",
        }
    }

    /// Mã lỗi ổn định tương ứng trong [`codes`].
    pub fn code(self) -> &'static str {
        match self {
            InfeasibleKind::TooFar => codes::IK_TOO_FAR,
            InfeasibleKind::TooNear => codes::IK_TOO_NEAR,
            InfeasibleKind::Singular => codes::IK_SINGULAR,
            InfeasibleKind::JointLimit => codes::IK_JOINT_LIMIT,
        }
    }

    fn message(self) -> &'static str {
        match self {
            InfeasibleKind::TooFar => "Đích xa hơn tầm với của chi; không kéo dài xương để chạm",
            InfeasibleKind::TooNear => "Đích gần hơn mức chi gập hết được",
            InfeasibleKind::Singular => {
                "Đích trùng gốc chi hoặc không xác định được mặt phẳng gập"
            }
            InfeasibleKind::JointLimit => "Góc gập mà đích yêu cầu nằm ngoài miền của khớp",
        }
    }
}

/// Kết quả INFEASIBLE có cấu trúc. Bộ giải không dời đích để che lỗi này.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Infeasible {
    /// ID ràng buộc đã yêu cầu lời giải (đích IK, tiếp xúc, khóa chân…).
    pub constraint: String,
    pub chain: LimbChain,
    pub kind: InfeasibleKind,
    /// Độ thiếu tầm (mét, dương = thiếu): khoảng cách từ `distance` tới miền khả thi `reach`, tức
    /// quãng ngắn nhất mà gốc chi hoặc đích phải dịch dọc đường `S–G` để hết vô nghiệm. Bằng 0 khi
    /// lỗi không do tầm với (không xác định được mặt phẳng gập).
    pub shortfall: f64,
    /// Góc gập (độ) mà đích yêu cầu; kẹp về 0° khi `TOO_FAR` và 180° khi `TOO_NEAR` vì khi đó
    /// tam giác không tồn tại.
    pub required_flex_deg: f64,
    /// Miền gập của rig (độ).
    pub flex_deg: [f64; 2],
    /// `d = ‖G − S‖` (mét).
    pub distance: f64,
    /// Miền `d` khả thi `[d(flex = hi), d(flex = lo)]` (mét).
    pub reach: [f64; 2],
    /// Hướng `u` từ gốc chi tới đích; `None` khi `d ≈ 0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Vec3>,
}

impl Infeasible {
    /// Lỗi mức chặn với mã `IK_*`, `ids = [ràng buộc, chuỗi chi]` và số đo trong bằng chứng.
    /// Người gọi bổ sung khung và khoảng tick.
    pub fn to_issue(&self) -> Issue {
        Issue::block(self.kind.code(), self.kind.message())
            .ids([self.constraint.as_str(), chain_name(self.chain)])
            .evidence(format!(
                "kind={} shortfall={:e} d={} reach=[{}, {}]",
                self.kind.as_str(),
                self.shortfall,
                self.distance,
                self.reach[0],
                self.reach[1]
            ))
            .evidence(format!(
                "requiredFlexDeg={} flexDeg=[{}, {}]",
                self.required_flex_deg, self.flex_deg[0], self.flex_deg[1]
            ))
    }
}

/// Lý do không có lời giải.
#[derive(Debug, Clone, PartialEq)]
pub enum IkFailure {
    /// Bài toán hợp lệ nhưng vô nghiệm với ràng buộc hiện tại.
    Infeasible(Infeasible),
    /// Đầu vào sai (số không hữu hạn, chiều dài không dương, rig không hợp lệ…).
    Invalid(Issue),
}

impl IkFailure {
    pub fn infeasible(&self) -> Option<&Infeasible> {
        match self {
            IkFailure::Infeasible(i) => Some(i),
            IkFailure::Invalid(_) => None,
        }
    }

    pub fn to_issue(&self) -> Issue {
        match self {
            IkFailure::Infeasible(i) => i.to_issue(),
            IkFailure::Invalid(issue) => issue.clone(),
        }
    }
}

impl From<Issue> for IkFailure {
    fn from(issue: Issue) -> Self {
        IkFailure::Invalid(issue)
    }
}

impl std::fmt::Display for IkFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_issue().fmt(f)
    }
}

impl std::error::Error for IkFailure {}

/// Tên JSON của chuỗi chi.
pub fn chain_name(chain: LimbChain) -> &'static str {
    match chain {
        LimbChain::ArmLeft => "arm_left",
        LimbChain::ArmRight => "arm_right",
        LimbChain::LegLeft => "leg_left",
        LimbChain::LegRight => "leg_right",
    }
}

/// Đầu vào của [`solve_two_bone`]. Mọi vector viết trong CÙNG một hệ (thường là thế giới).
#[derive(Debug, Clone, PartialEq)]
pub struct IkRequest {
    /// ID ràng buộc, chỉ dùng để báo cáo.
    pub constraint: String,
    /// Chuỗi chi; cho biết bên cơ thể trong báo cáo. Phía gập KHÔNG suy từ bên cơ thể bằng lật
    /// gương: nó nằm trong `pole`, vốn được rig khai báo riêng cho từng bên.
    pub chain: LimbChain,
    /// `S`: gốc chi (vai, hông).
    pub origin: Vec3,
    /// `G`: đích của đầu mút (cổ tay, cổ chân).
    pub target: Vec3,
    /// `[a, b]` (mét, dương).
    pub lengths: [f64; 2],
    /// Miền gập `[lo, hi]` theo độ, `0 ≤ lo ≤ hi ≤ 180`; 0 là duỗi thẳng.
    pub flex_deg: [f64; 2],
    /// Vector pole: phía khớp giữa hướng tới. Không cần đơn vị, không cần vuông góc `u`.
    pub pole: Vec3,
    /// Hướng nghỉ dự phòng của rig, dùng khi pole suy biến mà không có khung trước.
    pub rest_normal: Option<Vec3>,
    /// Mốc cho phép đổi nhánh tại lần giải này. `Some(nhánh)` bỏ trạng thái khung trước và gieo
    /// lại mặt phẳng gập theo nhánh đó (được phép nhảy). `None`: giữ liên tục với khung trước.
    pub branch_mark: Option<Branch>,
}

impl IkRequest {
    pub fn new(
        constraint: impl Into<String>,
        chain: LimbChain,
        origin: Vec3,
        target: Vec3,
        lengths: [f64; 2],
        flex_deg: [f64; 2],
        pole: Vec3,
    ) -> Self {
        IkRequest {
            constraint: constraint.into(),
            chain,
            origin,
            target,
            lengths,
            flex_deg,
            pole,
            rest_normal: None,
            branch_mark: None,
        }
    }
}

/// Lời giải hình học của một chi.
#[derive(Debug, Clone, PartialEq)]
pub struct IkSolution {
    pub constraint: String,
    pub chain: LimbChain,
    /// `S`.
    pub origin: Vec3,
    /// `E`: vị trí khớp giữa.
    pub mid: Vec3,
    /// Vị trí đầu mút; luôn bằng đích đã cho (không kẹp).
    pub end: Vec3,
    /// `u`.
    pub axis: Vec3,
    /// `n` thực dùng (đã gồm nhánh), đơn vị, vuông góc `u`.
    pub normal: Vec3,
    /// Trục bản lề của khớp giữa trong cùng hệ: `k = n × u`. Đoạn dưới bằng đoạn trên xoay
    /// `+flex` quanh `k` theo quy tắc bàn tay phải.
    pub hinge: Vec3,
    /// `d`.
    pub distance: f64,
    /// `x`: hình chiếu của khớp giữa lên `u`.
    pub along: f64,
    /// `h`: độ nhô của khớp giữa khỏi đường `S–G`.
    pub height: f64,
    /// Góc gập (độ), 0 là duỗi thẳng.
    pub flex_deg: f64,
    /// Sai số chiều dài còn lại: `max(|‖E − S‖ − a|, |‖G − E‖ − b|)` (mét).
    pub length_error: f64,
    /// Góc (độ, trong `[0, 90]`) giữa pole và đường thẳng `u`; nhỏ là suy biến.
    pub pole_angle_deg: f64,
    pub plane: PlaneSource,
    /// Trạng thái truyền cho lần giải kế tiếp của cùng chi.
    pub state: BendState,
}

impl IkSolution {
    /// Ghi chú chẩn đoán của lời giải (không chặn): `IK_POLE_DEGENERATE` (note) khi `n` không lấy
    /// trực tiếp từ pole, `IK_BRANCH_HELD` (review) khi khớp giữa đang ở nhánh ngược với nhánh
    /// được phép.
    pub fn diagnostics(&self) -> Vec<Issue> {
        let ids = [self.constraint.as_str(), chain_name(self.chain)];
        let mut out = Vec::new();
        if self.plane != PlaneSource::Pole {
            let source = match self.plane {
                PlaneSource::Pole => "pole",
                PlaneSource::Transported => "transported",
                PlaneSource::Blended => "blended",
                PlaneSource::RestFallback => "rest_fallback",
            };
            out.push(
                Issue::note(
                    codes::IK_POLE_DEGENERATE,
                    "Pole gần song song trục chi; mặt phẳng gập lấy từ khung trước hoặc hướng nghỉ",
                )
                .ids(ids)
                .evidence(format!(
                    "poleAngleDeg={} enter={POLE_ENTER_DEG} exit={POLE_EXIT_DEG} source={source}",
                    self.pole_angle_deg
                )),
            );
        }
        if self.state.is_held() {
            out.push(
                Issue::review(
                    codes::IK_BRANCH_HELD,
                    "Khớp giữa đang ở nhánh ngược pole để giữ liên tục; cần mốc cho phép đổi nhánh",
                )
                .ids(ids)
                .evidence(format!("poleAngleDeg={}", self.pole_angle_deg)),
            );
        }
        out
    }
}

/// Thành phần của `v` vuông góc với `u` (đơn vị).
pub(crate) fn reject(v: Vec3, u: Vec3) -> Vec3 {
    v - u * v.dot(u)
}

/// `d` ứng với góc gập `flex_deg`, tính theo dạng không mất chữ số ở hai đầu miền.
pub(crate) fn distance_at(a: f64, b: f64, flex_deg: f64) -> f64 {
    if flex_deg <= 0.0 {
        return a + b;
    }
    if flex_deg >= 180.0 {
        return (a - b).abs();
    }
    let (s, c) = (flex_deg.to_radians() * 0.5).sin_cos();
    if flex_deg <= 90.0 {
        ((a + b) * (a + b) - 4.0 * a * b * s * s).max(0.0).sqrt()
    } else {
        ((a - b) * (a - b) + 4.0 * a * b * c * c).max(0.0).sqrt()
    }
}

/// Góc gập (độ) của tam giác có ba cạnh `a`, `b`, `d`; kẹp về 0°/180° khi tam giác không tồn tại.
/// Bằng `acos((d² − a² − b²)/(2ab))`, viết theo nửa góc để chính xác khi sát thẳng và sát gập hết.
fn flex_at(a: f64, b: f64, d: f64) -> f64 {
    let open = ((a + b - d) * (a + b + d)).max(0.0).sqrt();
    let closed = ((d - (a - b)) * (d + (a - b))).max(0.0).sqrt();
    (2.0 * open.atan2(closed)).to_degrees()
}

/// Vận chuyển song song `n` của khung trước sang trục mới `u`: xoay ngắn nhất đưa trục cũ về trục
/// mới, rồi chiếu lại cho vuông góc. Khi hai trục đối nhau phép xoay ngắn nhất không xác định, lúc
/// đó chỉ chiếu.
fn transport(prev: &BendState, u: Vec3) -> Option<Vec3> {
    let moved = if prev.axis.dot(u) > -1.0 + 1e-9 {
        Quat::from_to(prev.axis, u)?.rotate(prev.normal)
    } else {
        prev.normal
    };
    reject(moved, u).normalized()
}

fn nearer(n: Vec3, n_pole: Option<Vec3>, default: Branch) -> Branch {
    match n_pole.map(|p| n.dot(p)) {
        Some(d) if d > 0.0 => Branch::Pole,
        Some(d) if d < 0.0 => Branch::Anti,
        _ => default,
    }
}

/// Trọng số bám pole theo góc pole: 0 tại ngưỡng vào (và bên trong), 1 tại ngưỡng ra, trơn ở giữa.
fn pole_weight(pole_angle_deg: f64) -> f64 {
    let t = ((pole_angle_deg - POLE_ENTER_DEG) / (POLE_EXIT_DEG - POLE_ENTER_DEG)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Plane {
    normal: Vec3,
    source: PlaneSource,
    branch: Branch,
    transporting: bool,
}

/// Chọn hướng `n` cho trục `u`. `None` khi không nguồn nào xác định được mặt phẳng gập.
fn bend_plane(
    u: Vec3,
    pole: Vec3,
    pole_angle_deg: f64,
    rest_normal: Option<Vec3>,
    prev: Option<&BendState>,
    intended: Branch,
) -> Option<Plane> {
    let n_pole = reject(pole, u).normalized();
    let carried = prev.and_then(|st| transport(st, u).map(|n| (st, n)));
    let Some((st, carried)) = carried else {
        // Không có khung trước (hoặc có mốc gieo lại): pole nếu đủ xa trục, không thì hướng nghỉ.
        if let Some(n) = n_pole.filter(|_| pole_angle_deg >= POLE_ENTER_DEG) {
            return Some(Plane {
                normal: n * intended.sign(),
                source: PlaneSource::Pole,
                branch: intended,
                transporting: false,
            });
        }
        if let Some(n) = rest_normal.and_then(|r| reject(r, u).normalized()) {
            let normal = n * intended.sign();
            return Some(Plane {
                normal,
                source: PlaneSource::RestFallback,
                branch: nearer(normal, n_pole, intended),
                transporting: true,
            });
        }
        // Không có hướng nghỉ dùng được: pole vẫn xác định (dù nhạy) thì dùng, không thì chịu.
        return n_pole.map(|n| Plane {
            normal: n * intended.sign(),
            source: PlaneSource::Pole,
            branch: intended,
            transporting: true,
        });
    };
    // Nhánh luôn chọn theo tính liên tục với khung trước, không theo dấu cố định.
    let branch = nearer(carried, n_pole, st.branch);
    let transporting = if st.transporting {
        pole_angle_deg < POLE_EXIT_DEG
    } else {
        pole_angle_deg < POLE_ENTER_DEG
    };
    let toward = n_pole.map(|n| n * branch.sign());
    let (Some(toward), true) = (toward, transporting) else {
        return Some(match toward {
            Some(n) => Plane {
                normal: n,
                source: PlaneSource::Pole,
                branch,
                transporting: false,
            },
            None => Plane {
                normal: carried,
                source: PlaneSource::Transported,
                branch,
                transporting: true,
            },
        });
    };
    // Trong dải [vào, ra]: mỗi khi góc pole TĂNG (chi đi ra), phần lệch còn lại giữa `n` vận chuyển
    // và pole co theo tỷ lệ (1 − w mới)/(1 − w cũ). Đi thẳng ra thì phần lệch còn lại đúng bằng
    // (1 − w), về 0 tại ngưỡng ra; đứng yên hoặc đi vào thì `n` chỉ được vận chuyển. Tích các tỷ
    // lệ không phụ thuộc số mẫu trên đường đi.
    let w = pole_weight(pole_angle_deg);
    if w <= 0.0 {
        return Some(Plane {
            normal: carried,
            source: PlaneSource::Transported,
            branch,
            transporting: true,
        });
    }
    let before = pole_weight(st.pole_angle_deg);
    let gain = if w > before && before < 1.0 {
        1.0 - (1.0 - w) / (1.0 - before)
    } else {
        0.0
    };
    let angle = carried.cross(toward).dot(u).atan2(carried.dot(toward));
    let blended = Quat::from_axis_angle(u, angle * gain)
        .map(|q| q.rotate(carried))
        .and_then(|n| reject(n, u).normalized())
        .unwrap_or(carried);
    Some(Plane {
        normal: blended,
        source: PlaneSource::Blended,
        branch,
        transporting: true,
    })
}

fn invalid(code: &str, message: &str, req: &IkRequest, evidence: String) -> IkFailure {
    IkFailure::Invalid(
        Issue::block(code, message)
            .ids([req.constraint.as_str(), chain_name(req.chain)])
            .evidence(evidence),
    )
}

/// Giải IK hai đoạn.
///
/// `prev` là trạng thái mặt phẳng gập của lần giải liền trước của CÙNG chi (tick trước), hoặc
/// `None` ở tick đầu. Kết quả chỉ phụ thuộc `req` và `prev`.
///
/// Mặt phẳng gập:
/// - Bình thường `n` là pole chiếu lên mặt phẳng vuông góc `u`, nhân dấu của nhánh đang giữ.
/// - Khi góc giữa pole và đường `u` nhỏ hơn [`POLE_ENTER_DEG`], `n` của khung trước được vận
///   chuyển song song theo trục mới; không có khung trước thì dùng `rest_normal`.
/// - Bộ giải chỉ rời chế độ vận chuyển khi góc đó vượt [`POLE_EXIT_DEG`]; giữa hai ngưỡng, `n`
///   được xoay dần về pole mỗi khi góc đó tăng, sao cho tới ngưỡng ra thì trùng pole. Đích và
///   pole đứng yên thì `n` đứng yên; kết quả không phụ thuộc số mẫu trên đường đi ra.
/// - Nhánh được chọn theo tính liên tục với khung trước: sau khi trục đi xuyên qua hướng pole,
///   khớp giữa ở lại nhánh `Anti` (không lật 180°) và `state.is_held()` là `true`. Chỉ
///   `branch_mark` mới cho phép nhảy về nhánh khác.
///
/// Vô nghiệm (không kẹp đích): `d ≤` [`DISTANCE_EPS`] → `SINGULAR`; `d > a + b` → `TOO_FAR`;
/// `d < |a − b|` → `TOO_NEAR` (hai phép so này có dung sai làm tròn [`REACH_EPS`]); góc gập ngoài
/// `flex_deg` → `JOINT_LIMIT`; không nguồn nào cho được `n` → `SINGULAR` với `shortfall = 0`.
pub fn solve_two_bone(req: &IkRequest, prev: Option<&BendState>) -> Result<IkSolution, IkFailure> {
    let [a, b] = req.lengths;
    let [lo, hi] = req.flex_deg;
    let finite = req.origin.is_finite()
        && req.target.is_finite()
        && req.pole.is_finite()
        && req.rest_normal.is_none_or(|r| r.is_finite())
        && [a, b, lo, hi].iter().all(|v| v.is_finite());
    if !finite {
        return Err(invalid(
            codes::NON_FINITE_NUMBER,
            "Đầu vào IK chứa số không hữu hạn",
            req,
            format!("origin={:?} target={:?}", req.origin, req.target),
        ));
    }
    if !(a > 0.0 && b > 0.0) {
        return Err(invalid(
            codes::BAD_VALUE,
            "Chiều dài hai đoạn chi phải dương",
            req,
            format!("lengths=[{a}, {b}]"),
        ));
    }
    if !(0.0 <= lo && lo <= hi && hi <= 180.0) {
        return Err(invalid(
            codes::BAD_RANGE,
            "Miền gập phải thỏa 0 ≤ lo ≤ hi ≤ 180 (độ)",
            req,
            format!("flexDeg=[{lo}, {hi}]"),
        ));
    }
    let Some(pole) = req.pole.normalized() else {
        return Err(invalid(
            codes::BAD_VECTOR,
            "Vector pole có độ dài bằng 0",
            req,
            format!("pole={:?}", req.pole),
        ));
    };
    let prev = prev.filter(|_| req.branch_mark.is_none());
    if let Some(st) = prev {
        let ok = st.axis.is_unit(UNIT_TOLERANCE)
            && st.normal.is_unit(UNIT_TOLERANCE)
            && st.pole_angle_deg.is_finite()
            && st.axis.dot(st.normal).abs() <= UNIT_TOLERANCE;
        if !ok {
            return Err(invalid(
                codes::BAD_VECTOR,
                "Trạng thái khung trước không hợp lệ: trục và hướng gập phải đơn vị và vuông góc",
                req,
                format!("axis={:?} normal={:?}", st.axis, st.normal),
            ));
        }
    }
    let intended = req
        .branch_mark
        .or(prev.map(|st| st.intended))
        .unwrap_or(Branch::Pole);

    let reach = req.target - req.origin;
    let d = reach.length();
    let direction = (d > DISTANCE_EPS).then(|| reach * (1.0 / d));
    let (d_min, d_max) = (distance_at(a, b, hi), distance_at(a, b, lo));
    let flex = flex_at(a, b, d);
    let infeasible = |kind: InfeasibleKind, shortfall: f64| {
        IkFailure::Infeasible(Infeasible {
            constraint: req.constraint.clone(),
            chain: req.chain,
            kind,
            shortfall,
            required_flex_deg: flex,
            flex_deg: req.flex_deg,
            distance: d,
            reach: [d_min, d_max],
            direction,
        })
    };
    let Some(u) = direction else {
        return Err(infeasible(InfeasibleKind::Singular, (d_min - d).max(0.0)));
    };
    if d > (a + b) * (1.0 + REACH_EPS) {
        return Err(infeasible(InfeasibleKind::TooFar, d - d_max));
    }
    if d < (a - b).abs() * (1.0 - REACH_EPS) {
        return Err(infeasible(InfeasibleKind::TooNear, d_min - d));
    }
    if flex < lo - FLEX_EPS_DEG {
        return Err(infeasible(InfeasibleKind::JointLimit, d - d_max));
    }
    if flex > hi + FLEX_EPS_DEG {
        return Err(infeasible(InfeasibleKind::JointLimit, d_min - d));
    }

    let pole_angle_deg = reject(pole, u)
        .length()
        .atan2(pole.dot(u).abs())
        .to_degrees();
    let Some(plane) = bend_plane(u, pole, pole_angle_deg, req.rest_normal, prev, intended) else {
        return Err(infeasible(InfeasibleKind::Singular, 0.0));
    };
    let n = plane.normal;
    let along = (d * d + a * a - b * b) / (2.0 * d);
    // h = sqrt(a² − x²) viết theo Heron: bốn thừa số đều tính được chính xác khi sát thẳng.
    let height = ((a + b - d) * (a + b + d) * (d - (a - b)) * (d + (a - b)))
        .max(0.0)
        .sqrt()
        / (2.0 * d);
    let mid = req.origin + u * along + n * height;
    let length_error = (mid.distance(req.origin) - a)
        .abs()
        .max((req.target.distance(mid) - b).abs());
    Ok(IkSolution {
        constraint: req.constraint.clone(),
        chain: req.chain,
        origin: req.origin,
        mid,
        end: req.target,
        axis: u,
        normal: n,
        hinge: n.cross(u),
        distance: d,
        along,
        height,
        flex_deg: flex,
        length_error,
        pole_angle_deg,
        plane: plane.source,
        state: BendState {
            axis: u,
            normal: n,
            pole_angle_deg,
            branch: plane.branch,
            intended,
            transporting: plane.transporting,
        },
    })
}
