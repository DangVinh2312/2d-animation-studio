//! Bộ chạy tham chiếu 2D của bài thử trao hộp, tái hiện `tools/lab.py` của bộ khởi động.
//!
//! Tọa độ sơ đồ `diagram_xy_up`: X sang phải, Y lên, đơn vị sơ đồ; thời gian theo khung nguyên,
//! khoảng nửa mở. Thứ tự phép tính giữ giống bản Python để kết quả khớp trong sai số làm tròn
//! của `sin`/`acos`/`hypot`. Hash của bản Python phụ thuộc cách in số của Python nên không tái
//! tạo ở đây; fixture được so theo dung sai 1e-9 đơn vị sơ đồ.
use crate::issue::{Issue, Severity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Mã lỗi của bộ chạy lab, trùng tên với thông báo `ValueError` của `lab.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LabCode {
    BadRig,
    UnreachableOrSingular,
    JointLimit,
    Length,
    Flip,
    KeyRange,
    Header,
    KeyOrder,
    NoSharedGrip,
    Transition,
    StaleOrUnknown,
    PatchScope,
    Locked,
    Floating,
    DependencyOutsideScope,
    Count,
    Time,
    Shoulder,
    Elbow,
    Phase,
    Contact,
    /// Dữ liệu khung thiếu tay; bản Python sẽ ném `KeyError`.
    Malformed,
}

impl LabCode {
    pub const ALL: [LabCode; 22] = [
        LabCode::BadRig,
        LabCode::UnreachableOrSingular,
        LabCode::JointLimit,
        LabCode::Length,
        LabCode::Flip,
        LabCode::KeyRange,
        LabCode::Header,
        LabCode::KeyOrder,
        LabCode::NoSharedGrip,
        LabCode::Transition,
        LabCode::StaleOrUnknown,
        LabCode::PatchScope,
        LabCode::Locked,
        LabCode::Floating,
        LabCode::DependencyOutsideScope,
        LabCode::Count,
        LabCode::Time,
        LabCode::Shoulder,
        LabCode::Elbow,
        LabCode::Phase,
        LabCode::Contact,
        LabCode::Malformed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            LabCode::BadRig => "BAD_RIG",
            LabCode::UnreachableOrSingular => "UNREACHABLE_OR_SINGULAR",
            LabCode::JointLimit => "JOINT_LIMIT",
            LabCode::Length => "LENGTH",
            LabCode::Flip => "FLIP",
            LabCode::KeyRange => "KEY_RANGE",
            LabCode::Header => "HEADER",
            LabCode::KeyOrder => "KEY_ORDER",
            LabCode::NoSharedGrip => "NO_SHARED_GRIP",
            LabCode::Transition => "TRANSITION",
            LabCode::StaleOrUnknown => "STALE_OR_UNKNOWN",
            LabCode::PatchScope => "PATCH_SCOPE",
            LabCode::Locked => "LOCKED",
            LabCode::Floating => "FLOATING",
            LabCode::DependencyOutsideScope => "DEPENDENCY_OUTSIDE_SCOPE",
            LabCode::Count => "COUNT",
            LabCode::Time => "TIME",
            LabCode::Shoulder => "SHOULDER",
            LabCode::Elbow => "ELBOW",
            LabCode::Phase => "PHASE",
            LabCode::Contact => "CONTACT",
            LabCode::Malformed => "MALFORMED",
        }
    }

    fn message(self) -> &'static str {
        match self {
            LabCode::BadRig => "Rig sai: chiều dài xương phải dương và phía gập là −1 hoặc 1",
            LabCode::UnreachableOrSingular => {
                "Đích ngoài tầm với hoặc suy biến; không kéo dài xương để chạm"
            }
            LabCode::JointLimit => "Góc gập vượt giới hạn khớp",
            LabCode::Length => "Chiều dài xương sau khi giải lệch khỏi chiều dài cứng",
            LabCode::Flip => "Khuỷu lật sang nhánh gập sai",
            LabCode::KeyRange => "Khung nằm ngoài miền khóa của đường hộp",
            LabCode::Header => "Phần đầu fixture sai phiên bản, fps, đơn vị hoặc nửa bề rộng hộp",
            LabCode::KeyOrder => {
                "Khóa đường hộp phải bắt đầu ở 0, kết thúc ở khung cuối và tăng dần"
            }
            LabCode::NoSharedGrip => "Hai tay không có khoảng cùng giữ hộp",
            LabCode::Transition => "Độ dài chuyển tiếp phải dương",
            LabCode::StaleOrUnknown => {
                "Bản vá dựa trên revision cũ hoặc phép đổi không được hỗ trợ"
            }
            LabCode::PatchScope => "Phạm vi bản vá không hợp lệ",
            LabCode::Locked => "Phạm vi bản vá chạm khoảng đã khóa",
            LabCode::Floating => "Hộp không có tay nào giữ",
            LabCode::DependencyOutsideScope => "Bản vá làm đổi khung ngoài phạm vi",
            LabCode::Count => "Số khung không khớp",
            LabCode::Time => "Chỉ số khung không khớp thứ tự",
            LabCode::Shoulder => "Vai lệch khỏi fixture",
            LabCode::Elbow => "Khuỷu lệch khỏi nghiệm IK",
            LabCode::Phase => "Danh sách tay giữ không khớp lịch nắm",
            LabCode::Contact => "Điểm nắm lệch khỏi socket của hộp",
            LabCode::Malformed => "Khung thiếu dữ liệu tay",
        }
    }
}

/// Lỗi của bộ chạy lab, kèm khung và tay nếu lỗi xảy ra khi giải một khung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabError {
    pub code: LabCode,
    pub frame: Option<i64>,
    pub arm: Option<String>,
}

impl LabError {
    fn new(code: LabCode) -> Self {
        LabError {
            code,
            frame: None,
            arm: None,
        }
    }

    /// Chuyển sang [`Issue`] mức chặn với mã của lab.
    pub fn to_issue(&self) -> Issue {
        let mut issue = Issue::new(self.code.as_str(), Severity::Block, self.code.message());
        if let Some(arm) = &self.arm {
            issue = issue.id(format!("arm.{arm}"));
        }
        if let Some(f) = self.frame {
            issue = issue.frame(f);
        }
        issue
    }
}

impl fmt::Display for LabError {
    /// Cùng dạng với bản Python: `<MÃ> at <khung> arm <tay>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code.as_str())?;
        if let (Some(t), Some(k)) = (self.frame, &self.arm) {
            write!(f, " at {t} arm {k}")?;
        }
        Ok(())
    }
}

impl std::error::Error for LabError {}

fn require(ok: bool, code: LabCode) -> Result<(), LabError> {
    if ok {
        Ok(())
    } else {
        Err(LabError::new(code))
    }
}

/// Một tay của fixture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arm {
    pub shoulder: [f64; 2],
    pub bones: [f64; 2],
    /// Phía gập: −1 hoặc 1, là dấu của `(g − s) × (e − s)` trong sơ đồ.
    pub bend: i64,
    /// Khoảng khung nắm hộp, nửa mở.
    pub grip: [i64; 2],
    pub rest: [f64; 2],
    /// Số khung chuyển giữa điểm nắm ở biên và tư thế nghỉ.
    pub transition: f64,
}

/// Hai tay: A ở bên trái sơ đồ, B ở bên phải sơ đồ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arms {
    #[serde(rename = "A")]
    pub a: Arm,
    #[serde(rename = "B")]
    pub b: Arm,
}

impl Arms {
    pub fn get(&self, k: &str) -> Option<&Arm> {
        match k {
            "A" => Some(&self.a),
            "B" => Some(&self.b),
            _ => None,
        }
    }

    pub fn iter(&self) -> [(&'static str, &Arm); 2] {
        [("A", &self.a), ("B", &self.b)]
    }
}

/// Hợp đồng `transfer` của bộ khởi động.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    pub version: i64,
    pub id: String,
    pub fps: f64,
    pub frames: i64,
    pub unit: String,
    pub half_width: f64,
    /// Khóa đường hộp `[khung, x, y]`.
    pub box_keys: Vec<(i64, f64, f64)>,
    pub arms: Arms,
    pub flex_deg: [f64; 2],
    /// Các khoảng khung đã khóa, nửa mở.
    pub locked: Vec<[i64; 2]>,
}

/// Hợp đồng `fix` của bộ khởi động: nâng cung đường hộp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fix {
    pub base_revision: i64,
    pub scope: [i64; 2],
    pub op: String,
    pub delta: f64,
    pub reason: String,
}

/// Một tay trong một khung: vai, khuỷu, điểm nắm và góc gập (độ, làm tròn 3 chữ số).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabArm {
    pub s: [f64; 2],
    pub e: [f64; 2],
    pub g: [f64; 2],
    pub flex: f64,
}

/// Một khung kết quả, cùng hình dạng với `build/frames.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabFrame {
    pub t: i64,
    #[serde(rename = "box")]
    pub box_center: [f64; 2],
    pub grips: Vec<String>,
    pub arms: BTreeMap<String, LabArm>,
}

/// Kết quả kiểm lại một dãy khung.
#[derive(Debug, Clone, PartialEq)]
pub struct Audit {
    pub frames: usize,
    pub max_anchor_error: f64,
}

/// `t²(3 − 2t)` với `t` kẹp vào `[0, 1]`.
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(a: [f64; 2], b: [f64; 2], u: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Làm tròn 3 chữ số thập phân đúng như `round(x, 3)` của Python (làm tròn theo giá trị chính xác).
fn round3(x: f64) -> f64 {
    format!("{x:.3}").parse().unwrap_or(x)
}

/// IK hai đoạn trong mặt phẳng. Trả vị trí khuỷu và góc gập theo độ (0 là duỗi thẳng).
/// Không kẹp đích: ngoài tầm với, suy biến, vượt giới hạn hay lật nhánh đều trả lỗi.
pub fn ik(
    s: [f64; 2],
    g: [f64; 2],
    bones: [f64; 2],
    side: i64,
    limits: [f64; 2],
) -> Result<([f64; 2], f64), LabError> {
    let [a, b] = bones;
    let d = dist(s, g);
    require(a > 0.0 && b > 0.0 && (side == -1 || side == 1), LabCode::BadRig)?;
    require(
        (a - b).abs() + 1e-8 < d && d < a + b - 1e-8,
        LabCode::UnreachableOrSingular,
    )?;
    let side_f = side as f64;
    let x = (d * d + a * a - b * b) / (2.0 * d);
    let h = side_f * (a * a - x * x).max(0.0).sqrt();
    let (u, v) = ((g[0] - s[0]) / d, (g[1] - s[1]) / d);
    let e = [s[0] + x * u - h * v, s[1] + x * v + h * u];
    let flex = ((d * d - a * a - b * b) / (2.0 * a * b))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees();
    require(limits[0] <= flex && flex <= limits[1], LabCode::JointLimit)?;
    require(
        (dist(s, e) - a).abs().max((dist(e, g) - b).abs()) < 1e-7,
        LabCode::Length,
    )?;
    require(
        side_f * ((g[0] - s[0]) * (e[1] - s[1]) - (g[1] - s[1]) * (e[0] - s[0])) > 0.0,
        LabCode::Flip,
    )?;
    Ok((e, flex))
}

/// Vị trí hộp theo khóa tại khung `t`, nội suy bằng [`ease`]. Hai đầu đoạn đều thuộc đoạn.
pub fn point(keys: &[(i64, f64, f64)], t: i64) -> Result<[f64; 2], LabError> {
    for w in keys.windows(2) {
        let ((i, ax, ay), (j, bx, by)) = (w[0], w[1]);
        if i <= t && t <= j {
            return Ok(mix(
                [ax, ay],
                [bx, by],
                ease((t - i) as f64 / (j - i) as f64),
            ));
        }
    }
    Err(LabError::new(LabCode::KeyRange))
}

/// Dấu của socket theo trục X sơ đồ: tay A nắm phía −X của hộp, tay B nắm phía +X.
pub fn socket_sign(arm: &str) -> f64 {
    if arm == "A" {
        -1.0
    } else {
        1.0
    }
}

/// Tâm hộp tại khung `t` theo tọa độ sơ đồ, có hoặc không có bản vá.
pub fn box_at(c: &Transfer, p: Option<&Fix>, t: i64) -> Result<[f64; 2], LabError> {
    let [x, mut y] = point(&c.box_keys, t)?;
    if let Some(p) = p {
        let [i, j] = p.scope;
        if i < t && t < j - 1 {
            let s = (std::f64::consts::PI * (t - i) as f64 / (j - i - 1) as f64).sin();
            y += p.delta * (s * s);
        }
    }
    Ok([x, y])
}

/// Socket của tay `arm` trên hộp tại khung `t`.
pub fn socket(c: &Transfer, p: Option<&Fix>, arm: &str, t: i64) -> Result<[f64; 2], LabError> {
    let [x, y] = box_at(c, p, t)?;
    Ok([x + socket_sign(arm) * c.half_width, y])
}

/// Chạy fixture, có hoặc không có bản vá. Trả 1 khung cho mỗi chỉ số trong `[0, frames)`.
pub fn run(c: &Transfer, p: Option<&Fix>) -> Result<Vec<LabFrame>, LabError> {
    let n = c.frames;
    let keys = &c.box_keys;
    require(
        c.version == 1 && c.fps > 0.0 && c.unit == "diagram_xy_up" && c.half_width > 0.0,
        LabCode::Header,
    )?;
    require(
        keys.len() >= 2
            && keys[0].0 == 0
            && keys[keys.len() - 1].0 == n - 1
            && keys.windows(2).all(|w| w[0].0 < w[1].0),
        LabCode::KeyOrder,
    )?;
    let (a, b) = (c.arms.a.grip, c.arms.b.grip);
    require(
        a[0] == 0 && 0 <= b[0] && b[0] < a[1] && a[1] <= n && n == b[1],
        LabCode::NoSharedGrip,
    )?;
    require(
        c.arms.iter().iter().all(|(_, arm)| arm.transition > 0.0),
        LabCode::Transition,
    )?;
    if let Some(p) = p {
        require(
            p.base_revision == c.version && p.op == "offset_arc_y",
            LabCode::StaleOrUnknown,
        )?;
        let [i, j] = p.scope;
        require(0 <= i && i < j - 1 && j - 1 < n, LabCode::PatchScope)?;
        require(
            c.locked.iter().all(|[l, r]| j <= *l || i >= *r),
            LabCode::Locked,
        )?;
    }
    let mut frames = Vec::with_capacity(n.max(0) as usize);
    for t in 0..n {
        let mut f = LabFrame {
            t,
            box_center: box_at(c, p, t)?,
            grips: Vec::new(),
            arms: BTreeMap::new(),
        };
        for (k, arm) in c.arms.iter() {
            let [l, r] = arm.grip;
            let q = socket(c, p, k, t)?;
            let g = if l <= t && t < r {
                f.grips.push(k.to_string());
                q
            } else {
                let edge = if t < l { l } else { r - 1 };
                mix(
                    socket(c, p, k, edge)?,
                    arm.rest,
                    ease((t - edge).abs() as f64 / arm.transition),
                )
            };
            let (e, angle) =
                ik(arm.shoulder, g, arm.bones, arm.bend, c.flex_deg).map_err(|err| LabError {
                    code: err.code,
                    frame: Some(t),
                    arm: Some(k.to_string()),
                })?;
            f.arms.insert(
                k.to_string(),
                LabArm {
                    s: arm.shoulder,
                    e,
                    g,
                    flex: round3(angle),
                },
            );
        }
        require(!f.grips.is_empty(), LabCode::Floating)?;
        frames.push(f);
    }
    if let Some(p) = p {
        let base = run(c, None)?;
        let [i, j] = p.scope;
        require(
            frames
                .iter()
                .zip(&base)
                .all(|(f, b)| (i <= f.t && f.t < j) || f == b),
            LabCode::DependencyOutsideScope,
        )?;
    }
    Ok(frames)
}

/// Kiểm lại một dãy khung với fixture: số khung, vai, nghiệm IK, pha nắm và sai số điểm nắm.
pub fn audit(c: &Transfer, frames: &[LabFrame]) -> Result<Audit, LabError> {
    require(frames.len() as i64 == c.frames, LabCode::Count)?;
    let mut err = 0.0_f64;
    for (t, f) in frames.iter().enumerate() {
        let t = t as i64;
        require(t == f.t, LabCode::Time)?;
        for (k, arm) in c.arms.iter() {
            let [l, r] = arm.grip;
            let x = f
                .arms
                .get(k)
                .ok_or_else(|| LabError::new(LabCode::Malformed))?;
            require(x.s == arm.shoulder, LabCode::Shoulder)?;
            let (reference, _) = ik(x.s, x.g, arm.bones, arm.bend, c.flex_deg)?;
            require(dist(x.e, reference) < 1e-6, LabCode::Elbow)?;
            let holding = f.grips.iter().any(|g| g == k);
            require((l <= t && t < r) == holding, LabCode::Phase)?;
            if holding {
                let end = [
                    f.box_center[0] + socket_sign(k) * c.half_width,
                    f.box_center[1],
                ];
                err = err.max(dist(x.g, end));
            }
        }
    }
    require(err < 1e-6, LabCode::Contact)?;
    Ok(Audit {
        frames: frames.len(),
        max_anchor_error: err,
    })
}

/// Các khung khác nhau giữa hai lần chạy.
pub fn changed_frames(a: &[LabFrame], b: &[LabFrame]) -> Vec<i64> {
    a.iter()
        .zip(b)
        .filter(|(x, y)| x != y)
        .map(|(x, _)| x.t)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::from_str_strict;

    const TRANSFER: &str = include_str!("../../fixtures/lab/transfer.json");
    const FIX: &str = include_str!("../../fixtures/lab/fix.json");
    const FRAMES: &str = include_str!("../../fixtures/lab/frames.json");
    const FIXED_FRAMES: &str = include_str!("../../fixtures/lab/fixed_frames.json");
    const REPORT: &str = include_str!("../../fixtures/lab/report.json");
    const FIXED_REPORT: &str = include_str!("../../fixtures/lab/fixed_report.json");

    fn scene() -> Transfer {
        from_str_strict(TRANSFER).unwrap()
    }

    fn fix() -> Fix {
        from_str_strict(FIX).unwrap()
    }

    fn code<T: std::fmt::Debug>(r: Result<T, LabError>) -> LabCode {
        r.unwrap_err().code
    }

    fn assert_close(ours: &[LabFrame], text: &str) {
        let want: Vec<LabFrame> = from_str_strict(text).unwrap();
        assert_eq!(ours.len(), want.len());
        let near = |a: [f64; 2], b: [f64; 2], what: &str, t: i64| {
            assert!(
                (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9,
                "{what} khung {t}: {a:?} != {b:?}"
            );
        };
        for (a, b) in ours.iter().zip(&want) {
            assert_eq!(a.t, b.t);
            assert_eq!(a.grips, b.grips, "grips khung {}", a.t);
            near(a.box_center, b.box_center, "box", a.t);
            assert_eq!(
                a.arms.keys().collect::<Vec<_>>(),
                b.arms.keys().collect::<Vec<_>>()
            );
            for (k, x) in &a.arms {
                let y = &b.arms[k];
                near(x.s, y.s, "s", a.t);
                near(x.e, y.e, "e", a.t);
                near(x.g, y.g, "g", a.t);
                assert!(
                    (x.flex - y.flex).abs() < 1e-9,
                    "flex khung {} tay {k}: {} != {}",
                    a.t,
                    x.flex,
                    y.flex
                );
            }
        }
    }

    #[test]
    fn matches_packaged_frames_within_tolerance() {
        let c = scene();
        assert_close(&run(&c, None).unwrap(), FRAMES);
        assert_close(&run(&c, Some(&fix())).unwrap(), FIXED_FRAMES);
    }

    #[test]
    fn packaged_reports_agree() {
        let c = scene();
        let base = run(&c, None).unwrap();
        let fixed = run(&c, Some(&fix())).unwrap();
        let report = crate::canon::parse_strict(REPORT).unwrap();
        let fixed_report = crate::canon::parse_strict(FIXED_REPORT).unwrap();
        assert_eq!(report["frames"], 96);
        assert_eq!(report["max_anchor_error"], 0);
        assert_eq!(audit(&c, &base).unwrap().frames, 96);
        let want: Vec<i64> = fixed_report["changed_frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(changed_frames(&base, &fixed), want);
        assert_eq!(want, (13..=34).collect::<Vec<_>>());
        // Hash của bản Python được giữ làm chuỗi fixture, không phải điều kiện của bản Rust.
        assert_eq!(report["sha256"].as_str().unwrap().len(), 64);
    }

    #[test]
    fn known_reference_values() {
        let f = run(&scene(), None).unwrap();
        let a36 = &f[36].arms["A"];
        assert!((a36.e[0] - -114.0962100018269).abs() < 1e-9);
        assert!((a36.e[1] - 47.972464882880395).abs() < 1e-9);
        assert_eq!(a36.flex, 60.504);
        let b36 = &f[36].arms["B"];
        assert!((b36.e[0] + a36.e[0]).abs() < 1e-9 && (b36.e[1] - a36.e[1]).abs() < 1e-9);
        assert_eq!(f[0].arms["A"].flex, 91.646);
        assert_eq!(f[0].arms["B"].flex, 105.912);
        assert_eq!(f[36].box_center, [0.0, 70.0]);
        assert_eq!(f[47].box_center, [0.0, 70.0]);
        let (lo, hi) = f
            .iter()
            .flat_map(|x| x.arms.values().map(|a| a.flex))
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        assert_eq!((lo, hi), (60.504, 105.912));
    }

    // Các ca dưới đây chuyển từ tests/test_lab.py của bộ khởi động, giữ nguyên tên.

    #[test]
    fn test_replay() {
        let c = scene();
        let a = run(&c, None).unwrap();
        assert_eq!(a, run(&c, None).unwrap());
        assert_eq!(audit(&c, &a).unwrap().max_anchor_error, 0.0);
    }

    #[test]
    fn test_handoff() {
        let f = run(&scene(), None).unwrap();
        let grips: Vec<Vec<&str>> = [35, 36, 47, 48]
            .iter()
            .map(|t| f[*t as usize].grips.iter().map(String::as_str).collect())
            .collect();
        assert_eq!(grips, vec![vec!["A"], vec!["A", "B"], vec!["A", "B"], vec!["B"]]);
    }

    #[test]
    fn test_scope_and_undo() {
        let c = scene();
        let a = run(&c, None).unwrap();
        let b = run(&c, Some(&fix())).unwrap();
        audit(&c, &b).unwrap();
        assert_eq!(changed_frames(&a, &b), (13..35).collect::<Vec<_>>());
        assert_eq!(a, run(&c, None).unwrap());
        // Đỉnh cung gần khung 23, không chạm đúng delta vì mẫu số lẻ.
        let lift = |t: usize| b[t].box_center[1] - a[t].box_center[1];
        assert!((lift(23) - 8.958).abs() < 1e-3 && lift(23) > lift(22));
        assert!((lift(23) - lift(24)).abs() < 1e-9 && lift(24) > lift(25));
        assert_eq!((lift(12), lift(35)), (0.0, 0.0));
    }

    #[test]
    fn test_contact_corruption() {
        let c = scene();
        let mut f = run(&c, None).unwrap();
        f[39].box_center[0] += 1.0;
        assert_eq!(code(audit(&c, &f)), LabCode::Contact);
    }

    #[test]
    fn test_flip_corruption() {
        let c = scene();
        let mut f = run(&c, None).unwrap();
        let a = f[40].arms.get_mut("A").unwrap();
        a.e = ik(a.s, a.g, [94.0, 85.0], 1, [5.0, 150.0]).unwrap().0;
        assert_eq!(code(audit(&c, &f)), LabCode::Elbow);
    }

    #[test]
    fn test_singular_and_too_near_and_far() {
        for x in [0.0, 1.0, 9.0, 179.0, 220.0] {
            let r = ik([0.0, 0.0], [x, 0.0], [94.0, 85.0], 1, [0.0, 180.0]);
            assert_eq!(code(r), LabCode::UnreachableOrSingular, "d = {x}");
        }
        assert!(ik([0.0, 0.0], [100.0, 0.0], [94.0, 85.0], 1, [0.0, 180.0]).is_ok());
        let nan = ik([0.0, 0.0], [f64::NAN, 0.0], [94.0, 85.0], 1, [0.0, 180.0]);
        assert_eq!(code(nan), LabCode::UnreachableOrSingular);
        let rig = ik([0.0, 0.0], [100.0, 0.0], [94.0, 85.0], 0, [0.0, 180.0]);
        assert_eq!(code(rig), LabCode::BadRig);
        let neg = ik([0.0, 0.0], [100.0, 0.0], [-94.0, 85.0], 1, [0.0, 180.0]);
        assert_eq!(code(neg), LabCode::BadRig);
    }

    #[test]
    fn test_limit() {
        let mut c = scene();
        c.flex_deg = [0.0, 5.0];
        let e = run(&c, None).unwrap_err();
        assert_eq!(e.code, LabCode::JointLimit);
        assert_eq!(e.to_string(), "JOINT_LIMIT at 0 arm A");
    }

    #[test]
    fn test_no_overlap() {
        let mut c = scene();
        c.arms.b.grip[0] = 48;
        assert_eq!(code(run(&c, None)), LabCode::NoSharedGrip);
    }

    #[test]
    fn test_locks() {
        let mut p = fix();
        p.scope = [10, 17];
        assert_eq!(code(run(&scene(), Some(&p))), LabCode::Locked);
        // Khoảng nửa mở: chạm đầu mút khóa [0,12) và [74,96) không tính là chồng.
        p.scope = [12, 48];
        assert!(run(&scene(), Some(&p)).is_ok());
        p.scope = [11, 48];
        assert_eq!(code(run(&scene(), Some(&p))), LabCode::Locked);
        p.scope = [60, 74];
        assert!(run(&scene(), Some(&p)).is_ok());
        p.scope = [60, 75];
        assert_eq!(code(run(&scene(), Some(&p))), LabCode::Locked);
    }

    #[test]
    fn test_stale() {
        let mut p = fix();
        p.base_revision = 0;
        assert_eq!(code(run(&scene(), Some(&p))), LabCode::StaleOrUnknown);
        let mut p = fix();
        p.op = "rotate".into();
        assert_eq!(code(run(&scene(), Some(&p))), LabCode::StaleOrUnknown);
    }

    #[test]
    fn test_bad_order() {
        let mut c = scene();
        c.box_keys[1].0 = 40;
        assert_eq!(code(run(&c, None)), LabCode::KeyOrder);
        c.box_keys.truncate(1);
        assert_eq!(code(run(&c, None)), LabCode::KeyOrder);
    }

    #[test]
    fn test_impossible_patch() {
        let mut p = fix();
        p.delta = 400.0;
        let e = run(&scene(), Some(&p)).unwrap_err();
        assert_eq!(e.code, LabCode::UnreachableOrSingular);
        assert!(e.frame.is_some() && e.arm.is_some());
        let issue = e.to_issue();
        assert_eq!(issue.code, "UNREACHABLE_OR_SINGULAR");
        assert_eq!(issue.worst_frame, e.frame);
    }

    #[test]
    fn test_wrong_phase() {
        let c = scene();
        let mut f = run(&c, None).unwrap();
        f[41].grips.retain(|g| g != "B");
        assert_eq!(code(audit(&c, &f)), LabCode::Phase);
    }

    #[test]
    fn test_mirror() {
        let (a, r) = ik([0.0, 0.0], [70.0, 3.0], [50.0, 40.0], 1, [0.0, 180.0]).unwrap();
        let (b, s) = ik([0.0, 0.0], [-70.0, 3.0], [50.0, 40.0], -1, [0.0, 180.0]).unwrap();
        assert!((a[0] + b[0]).abs() < 1e-7);
        assert!((a[1] - b[1]).abs() < 1e-7);
        assert!((r - s).abs() < 1e-7);
    }

    // Các ca bổ sung ngoài bản Python.

    #[test]
    fn header_scope_and_audit_guards() {
        let mut c = scene();
        c.unit = "m_Zup_xyzw".into();
        assert_eq!(code(run(&c, None)), LabCode::Header);
        let mut c = scene();
        c.arms.a.transition = 0.0;
        assert_eq!(code(run(&c, None)), LabCode::Transition);
        let mut p = fix();
        p.scope = [12, 13];
        assert_eq!(code(run(&scene(), Some(&p))), LabCode::PatchScope);
        p.scope = [12, 97];
        assert_eq!(code(run(&scene(), Some(&p))), LabCode::PatchScope);
        let c = scene();
        let f = run(&c, None).unwrap();
        assert_eq!(code(audit(&c, &f[..95])), LabCode::Count);
        let mut g = f.clone();
        g[3].t = 4;
        assert_eq!(code(audit(&c, &g)), LabCode::Time);
        let mut g = f.clone();
        g[3].arms.get_mut("B").unwrap().s[0] += 1.0;
        assert_eq!(code(audit(&c, &g)), LabCode::Shoulder);
        let mut g = f.clone();
        g[3].arms.remove("B");
        assert_eq!(code(audit(&c, &g)), LabCode::Malformed);
        assert_eq!(code(point(&c.box_keys, 96)), LabCode::KeyRange);
    }

    #[test]
    fn off_by_one_at_the_handoff_boundary() {
        // [36,48) không gồm khung 48: A buông đúng tại 48, B bắt đầu đúng tại 36.
        let c = scene();
        let f = run(&c, None).unwrap();
        assert!(f[47].grips.contains(&"A".to_string()));
        assert!(!f[48].grips.contains(&"A".to_string()));
        assert!(!f[35].grips.contains(&"B".to_string()));
        // Dịch lịch nắm một khung thì khung biên phải bị audit bắt.
        let mut shifted = c.clone();
        shifted.arms.a.grip = [0, 49];
        assert_eq!(code(audit(&shifted, &f)), LabCode::Phase);
        let mut shifted = c.clone();
        shifted.arms.b.grip = [37, 96];
        assert_eq!(code(audit(&shifted, &f)), LabCode::Phase);
    }

    #[test]
    fn wrong_side_is_caught() {
        // Sai bên: đổi phía gập của tay A thì nghiệm khác nhánh và audit báo ELBOW.
        let c = scene();
        let f = run(&c, None).unwrap();
        let mut wrong = c.clone();
        wrong.arms.a.bend = 1;
        assert_eq!(code(audit(&wrong, &f)), LabCode::Elbow);
        // Đổi socket hai tay (A nắm phía +X) thì điểm nắm lệch 2·half_width.
        let mut g = f.clone();
        for frame in g.iter_mut() {
            frame.grips = frame
                .grips
                .iter()
                .map(|k| if k == "A" { "B" } else { "A" }.to_string())
                .collect();
        }
        assert_eq!(code(audit(&c, &g)), LabCode::Phase);
    }

    #[test]
    fn lab_codes_are_unique_screaming_snake() {
        let set: std::collections::BTreeSet<_> = LabCode::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(set.len(), LabCode::ALL.len());
        for c in LabCode::ALL {
            assert!(c
                .as_str()
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch == '_'));
            assert!(!c.message().is_empty());
        }
    }

    #[test]
    fn contracts_reject_unknown_fields() {
        let extra = TRANSFER.replacen("\"version\"", "\"extra\": 1, \"version\"", 1);
        assert!(from_str_strict::<Transfer>(&extra).is_err());
        let extra = FIX.replacen("\"op\"", "\"extra\": 1, \"op\"", 1);
        assert!(from_str_strict::<Fix>(&extra).is_err());
    }
}
