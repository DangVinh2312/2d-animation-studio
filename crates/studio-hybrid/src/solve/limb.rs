//! IK của một chi trên rig thật: nối [`super::ik`] với bộ xương của [`Character`].
//!
//! Từ lời giải hình học (vị trí khớp giữa, trục bản lề) module này dựng phép xoay CỤC BỘ của khớp
//! gốc chi và khớp giữa theo quy ước pose của [`super::fk`], sao cho FK tái tạo đúng vị trí khớp
//! giữa và đầu mút. Khi đích có hướng, phép xoay của đầu mút được tính để đạt đúng hướng đó và
//! phần xoắn quanh trục cẳng tay/cẳng chân được chia giữa khớp giữa và đầu mút.
//!
//! Trục bản lề của khớp giữa trong hệ cục bộ suy từ tư thế nghỉ: nếu chi nghỉ đang gập thì là
//! pháp tuyến của mặt phẳng nghỉ, nếu chi nghỉ duỗi thẳng thì lấy từ pole của rig
//! (`k = n × u`). Góc gập dương luôn là xoay dương quanh trục này.
use super::fk::{self, Pose, RIGID_EPS};
use super::ik::{
    chain_name, reject, solve_two_bone, BendState, Branch, IkFailure, IkRequest, IkSolution,
};
use crate::issue::{codes, Issue};
use crate::math::{Quat, Transform, Vec3, UNIT_EPS};
use crate::model::{Character, JointLimit, LimbChain};

use super::limit::{self, LimitMeasure};

/// Phần xoắn quanh trục đoạn dưới mà khớp giữa nhận khi đích có hướng; phần còn lại ở đầu mút.
/// Chỉ dùng khi rig KHÔNG khai báo giới hạn lắc (`JointLimit::Swing`) cho đầu mút; có giới hạn đó
/// thì xoắn đi vào khớp giữa (sấp/ngửa cẳng tay) tới hết miền xoắn của khớp giữa, phần còn lại
/// (nếu có) mới rơi vào đầu mút và bị đo theo giới hạn.
pub const DEFAULT_TWIST_SHARE: f64 = 0.5;

/// Dung sai (độ) khi so góc khớp của lời giải với giới hạn khai báo.
pub const LIMIT_EPS_DEG: f64 = 1e-6;

/// Chi hai đoạn đã được đọc ra từ rig, sẵn sàng cho bộ giải.
#[derive(Debug, Clone, PartialEq)]
pub struct LimbRig {
    pub chain: LimbChain,
    /// Ba khớp: gốc chi, khớp giữa, đầu mút.
    pub joints: [String; 3],
    /// Chiều dài hai đoạn đo từ `rest.translation` của khớp giữa và đầu mút. Bộ giải dùng số này
    /// (không dùng `Limb.lengths`) để FK tái tạo đúng đích.
    pub lengths: [f64; 2],
    /// `Limb.lengths` như rig khai báo; bộ kiểm chặn khi lệch quá 0,5 % so với `lengths`.
    pub declared_lengths: [f64; 2],
    /// Miền gập (độ), 0 là duỗi thẳng.
    pub flex_deg: [f64; 2],
    /// Góc gập của chi ở tư thế nghỉ (độ); 0 với rig nghỉ duỗi thẳng.
    pub rest_flex_deg: f64,
    /// Pole đơn vị trong hệ nhân vật.
    pub pole: Vec3,
    /// Hướng nghỉ dự phòng trong hệ nhân vật: phía khớp giữa nhô ra ở tư thế nghỉ (đơn vị, vuông
    /// góc trục chi nghỉ).
    pub rest_normal: Vec3,
    /// Trục bản lề trong hệ cục bộ của khớp giữa (đơn vị).
    pub hinge_mid: Vec3,
    /// Cùng trục đó trong hệ cục bộ của khớp gốc chi.
    pub hinge_root: Vec3,
    /// Góc lệch (độ) giữa `hinge_mid` và trục của `JointLimit::Hinge` khai báo cho khớp giữa, nếu
    /// rig có khai báo. Gần 180° nghĩa là rig khai báo chiều gập ngược với pole.
    pub declared_hinge_deviation_deg: Option<f64>,
    /// `rest` (đã chuẩn hóa) của ba khớp so với khớp cha của chúng.
    pub rest: [Transform; 3],
    /// Giới hạn lắc khai báo cho đầu mút (cổ tay), nếu có.
    pub end_limit: Option<JointLimit>,
    /// Giới hạn xoắn khai báo cho khớp giữa (sấp/ngửa cẳng tay), nếu có.
    pub mid_twist: Option<JointLimit>,
}

fn rig_issue(code: &str, message: &str, doc: &str, chain: LimbChain) -> Issue {
    Issue::block(code, message).ids([doc, chain_name(chain)])
}

fn rigid_rest(t: &Transform) -> Option<Transform> {
    let rotation = t
        .rotation
        .normalize()
        .filter(|_| t.rotation.is_unit(UNIT_EPS))?;
    (t.translation.is_finite() && (t.scale - 1.0).abs() <= RIGID_EPS)
        .then(|| Transform::new(t.translation, rotation))
}

/// Quaternion có `w ≥ 0`: cùng phép xoay, dạng chuẩn để hai lời giải gần nhau cho số gần nhau.
fn canonical(q: Quat) -> Quat {
    if q.w < 0.0 {
        Quat::new(-q.x, -q.y, -q.z, -q.w)
    } else {
        q
    }
}

/// Phép xoay đưa hệ trực chuẩn `(x, y, x × y)` chuẩn tắc về hệ có trục thứ nhất `first` và trục
/// thứ hai gần `second` nhất.
fn frame(first: Vec3, second: Vec3) -> Option<Quat> {
    let x = first.normalized()?;
    let y = reject(second, x).normalized()?;
    Quat::from_axes(x, y, x.cross(y))
}

impl LimbRig {
    /// Đọc chi `chain` từ rig. Lỗi: `BAD_REFERENCE` (rig không khai báo chi hoặc thiếu khớp),
    /// `LIMB_CHAIN` (ba khớp không nối cha–con liên tiếp), `BONE_CYCLE`, `BAD_VALUE` (biến đổi nghỉ
    /// không cứng, đoạn dài 0, chi nghỉ gập hết), `BAD_RANGE` (miền gập sai), `BAD_VECTOR` (pole
    /// bằng 0 hoặc song song trục chi nghỉ duỗi thẳng) và `BEND_SIDE` (pole ngược phía gập nghỉ).
    pub fn from_character(character: &Character, chain: LimbChain) -> Result<LimbRig, Issue> {
        let doc = character.doc_ref().to_string();
        let err = |code: &str, message: &str| rig_issue(code, message, &doc, chain);
        let limb = character
            .limb(chain)
            .ok_or_else(|| err(codes::BAD_REFERENCE, "Rig không khai báo chi này"))?;
        let bone = |i: usize| {
            character.bone(&limb.joints[i]).ok_or_else(|| {
                err(codes::BAD_REFERENCE, "Khớp của chi không có trong bộ xương")
                    .id(limb.joints[i].as_str())
            })
        };
        let (root, mid, end) = (bone(0)?, bone(1)?, bone(2)?);
        if mid.parent.as_deref() != Some(root.id.as_str())
            || end.parent.as_deref() != Some(mid.id.as_str())
        {
            return Err(err(
                codes::LIMB_CHAIN,
                "Ba khớp của chi phải nối cha–con liên tiếp: gốc chi → khớp giữa → đầu mút",
            ));
        }
        let mut rest = [Transform::IDENTITY; 3];
        for (slot, b) in rest.iter_mut().zip([root, mid, end]) {
            *slot = rigid_rest(&b.rest).ok_or_else(|| {
                err(codes::BAD_VALUE, "Biến đổi nghỉ của khớp chi phải cứng và hữu hạn")
                    .id(b.id.as_str())
            })?;
        }
        let lengths = [rest[1].translation.length(), rest[2].translation.length()];
        let (Some(upper_local), Some(lower_local)) =
            (rest[1].translation.normalized(), rest[2].translation.normalized())
        else {
            return Err(err(codes::BAD_VALUE, "Đoạn chi có chiều dài nghỉ bằng 0")
                .evidence(format!("lengths=[{}, {}]", lengths[0], lengths[1])));
        };
        let [lo, hi] = limb.flex_deg;
        if !(lo.is_finite() && hi.is_finite() && 0.0 <= lo && lo <= hi && hi <= 180.0) {
            return Err(err(codes::BAD_RANGE, "Miền gập phải thỏa 0 ≤ lo ≤ hi ≤ 180 (độ)")
                .evidence(format!("flexDeg=[{lo}, {hi}]")));
        }
        let pole = limb
            .pole
            .normalized()
            .ok_or_else(|| err(codes::BAD_VECTOR, "Vector pole của chi có độ dài bằng 0"))?;
        let root_rest = character
            .rest_in_character(&root.id)
            .and_then(|t| t.rotation.normalize())
            .ok_or_else(|| err(codes::BONE_CYCLE, "Cây cha của khớp gốc chi có vòng"))?;
        let mid_rest = root_rest.mul(rest[1].rotation);
        // Hướng hai đoạn ở tư thế nghỉ, trong hệ nhân vật.
        let upper = root_rest.rotate(upper_local);
        let lower = mid_rest.rotate(lower_local);
        let bend = upper.cross(lower);
        let rest_flex = bend.length().atan2(upper.dot(lower));
        let Some(axis) = (upper * lengths[0] + lower * lengths[1]).normalized() else {
            return Err(err(
                codes::BAD_VALUE,
                "Chi ở tư thế nghỉ gập hết: gốc chi trùng đầu mút nên không có trục chi",
            ));
        };
        let (hinge, rest_normal) = match bend.normalized().filter(|_| bend.length() > 1e-9) {
            Some(hinge) => {
                let normal = axis.cross(hinge);
                if !(normal.dot(pole) > 0.0) {
                    return Err(err(
                        codes::BEND_SIDE,
                        "Pole của chi ngược với phía khớp giữa nhô ra ở tư thế nghỉ",
                    )
                    .evidence(format!("pole·n_rest={}", normal.dot(pole))));
                }
                (hinge, normal)
            }
            None => {
                let normal = reject(pole, axis).normalized().ok_or_else(|| {
                    err(
                        codes::BAD_VECTOR,
                        "Pole song song với trục chi nghỉ duỗi thẳng: không có mặt phẳng gập nghỉ",
                    )
                })?;
                (normal.cross(axis), normal)
            }
        };
        let hinge_mid = mid_rest.inverse().rotate(hinge);
        let declared_hinge_deviation_deg = character.joint_limits.iter().find_map(|l| match l {
            JointLimit::Hinge { joint, axis, .. } if *joint == mid.id => {
                let axis = axis.normalized()?;
                Some(
                    axis.cross(hinge_mid)
                        .length()
                        .atan2(axis.dot(hinge_mid))
                        .to_degrees(),
                )
            }
            _ => None,
        });
        Ok(LimbRig {
            chain,
            joints: limb.joints.clone(),
            lengths,
            declared_lengths: limb.lengths,
            flex_deg: limb.flex_deg,
            rest_flex_deg: rest_flex.to_degrees(),
            pole,
            rest_normal,
            hinge_mid,
            hinge_root: root_rest.inverse().rotate(hinge),
            declared_hinge_deviation_deg,
            rest,
            end_limit: limit::swing_limit(character, &end.id).cloned(),
            mid_twist: character
                .joint_limits
                .iter()
                .find(|l| matches!(l, JointLimit::Twist { joint, .. } if *joint == mid.id))
                .cloned(),
        })
    }
}

/// Hệ gốc của chi tại một tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimbBase {
    /// Biến đổi thế giới của khớp CHA của gốc chi (là biến đổi gốc nhân vật nếu gốc chi không có
    /// cha). Gốc chi `S` là ảnh của `rest[0].translation` qua biến đổi này.
    pub parent: Transform,
    /// Hướng thế giới của hệ nhân vật; đưa pole và hướng nghỉ dự phòng ra thế giới.
    pub character: Quat,
}

impl LimbBase {
    /// Hệ gốc của chi dưới `pose`: đi dọc chuỗi tổ tiên của gốc chi.
    pub fn of(
        character: &Character,
        rig: &LimbRig,
        root: &Transform,
        pose: &Pose,
    ) -> Result<LimbBase, Issue> {
        Ok(LimbBase {
            parent: fk::parent_world(character, root, pose, &rig.joints[0])?,
            character: root.rotation,
        })
    }

    /// Vị trí thế giới của gốc chi `S`.
    pub fn origin(&self, rig: &LimbRig) -> Vec3 {
        self.parent.apply_point(rig.rest[0].translation)
    }
}

/// Đích của một chi tại một tick.
#[derive(Debug, Clone, PartialEq)]
pub struct LimbGoal {
    /// ID ràng buộc để báo cáo.
    pub constraint: String,
    /// Vị trí thế giới của đầu mút (tâm cổ tay, cổ chân).
    pub position: Vec3,
    /// Hướng thế giới của hệ khớp đầu mút, nếu cần khóa hướng.
    pub rotation: Option<Quat>,
    /// Pole trong hệ nhân vật ghi đè pole của rig (ví dụ `IkTarget.pole`).
    pub pole: Option<Vec3>,
    /// Mốc cho phép đổi nhánh tại tick này (xem [`IkRequest::branch_mark`]). Nên đặt ở tick mà
    /// nguồn pole đổi (bắt đầu/kết thúc ghi đè) hoặc sau một cú nhảy có chủ đích.
    pub branch_mark: Option<Branch>,
    /// Phần xoắn (trong `[0, 1]`) quanh trục đoạn dưới mà khớp giữa nhận khi có `rotation`.
    pub twist_share: f64,
}

impl LimbGoal {
    /// Đích chỉ khóa vị trí.
    pub fn position(constraint: impl Into<String>, position: Vec3) -> Self {
        LimbGoal {
            constraint: constraint.into(),
            position,
            rotation: None,
            pole: None,
            branch_mark: None,
            twist_share: DEFAULT_TWIST_SHARE,
        }
    }

    /// Đích khóa cả vị trí và hướng của khớp đầu mút.
    pub fn pose(constraint: impl Into<String>, end: &Transform) -> Self {
        LimbGoal {
            rotation: Some(end.rotation),
            ..LimbGoal::position(constraint, end.translation)
        }
    }
}

/// Sai số còn lại, đo bằng cách dựng lại chuỗi từ chính các quaternion trả về.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimbResidual {
    /// Khoảng cách giữa đầu mút dựng lại và đích (mét).
    pub position: f64,
    /// Khoảng cách giữa khớp giữa dựng lại và nghiệm hình học (mét).
    pub mid_position: f64,
    /// Góc lệch hướng đầu mút (độ) khi đích có hướng.
    pub orientation_deg: Option<f64>,
    /// Sai số chiều dài lớn nhất của hai đoạn dựng lại (mét).
    pub length: f64,
}

/// Lời giải của một chi: hình học và phép xoay cục bộ cho FK.
#[derive(Debug, Clone, PartialEq)]
pub struct LimbSolution {
    pub ik: IkSolution,
    /// Phép xoay cục bộ (so với tư thế nghỉ) của khớp gốc chi.
    pub root_local: Quat,
    /// Phép xoay cục bộ của khớp giữa: bản lề `flex − rest_flex` quanh `hinge_mid`, nhân thêm
    /// phần xoắn được chia khi đích có hướng.
    pub mid_local: Quat,
    /// Phép xoay cục bộ của đầu mút; chỉ có khi đích có hướng.
    pub end_local: Option<Quat>,
    /// Tổng góc xoắn (độ, có dấu, trong `(−180, 180]`) quanh trục đoạn dưới mà hướng đích yêu
    /// cầu so với đầu mút ở tư thế nghỉ; chỉ có khi đích có hướng.
    pub twist_deg: Option<f64>,
    /// Khớp (khớp giữa, đầu mút) mà hướng đích bắt phải vượt giới hạn khai báo, kèm số đo. Bộ giải
    /// KHÔNG kẹp: vị trí và hướng đích vẫn được đạt, người gọi phải báo lỗi chặn.
    pub limit_excess: Vec<(String, LimitMeasure)>,
    pub residual: LimbResidual,
}

impl LimbSolution {
    /// Ghi phép xoay của các khớp chi vào `pose` để chạy FK.
    pub fn apply_to(&self, rig: &LimbRig, pose: &mut Pose) {
        pose.insert(rig.joints[0].clone(), self.root_local);
        pose.insert(rig.joints[1].clone(), self.mid_local);
        if let Some(q) = self.end_local {
            pose.insert(rig.joints[2].clone(), q);
        }
    }
}

/// Giải một chi của rig.
///
/// `prev` là [`BendState`] của lần giải liền trước của cùng chi (lấy từ `solution.ik.state`),
/// `None` ở tick đầu. Kết quả chỉ phụ thuộc các tham số; không có trạng thái ẩn.
pub fn solve_limb(
    rig: &LimbRig,
    base: &LimbBase,
    goal: &LimbGoal,
    prev: Option<&BendState>,
) -> Result<LimbSolution, IkFailure> {
    let ids = [goal.constraint.as_str(), chain_name(rig.chain)];
    let bad = |code: &str, message: &str| IkFailure::Invalid(Issue::block(code, message).ids(ids));
    let character = base
        .character
        .normalize()
        .filter(|_| base.character.is_unit(UNIT_EPS))
        .ok_or_else(|| bad(codes::QUAT_NOT_UNIT, "Hướng của hệ nhân vật không đơn vị"))?;
    let parent = rigid_rest(&base.parent)
        .ok_or_else(|| bad(codes::BAD_VALUE, "Biến đổi của khớp cha gốc chi phải cứng"))?;
    if !(0.0..=1.0).contains(&goal.twist_share) {
        return Err(bad(codes::BAD_VALUE, "twistShare phải nằm trong [0, 1]"));
    }
    let wanted = match goal.rotation {
        None => None,
        Some(q) => Some(
            q.normalize()
                .filter(|_| q.is_unit(UNIT_EPS))
                .ok_or_else(|| bad(codes::QUAT_NOT_UNIT, "Hướng đích của đầu mút không đơn vị"))?,
        ),
    };

    let origin = parent.apply_point(rig.rest[0].translation);
    let request = IkRequest {
        constraint: goal.constraint.clone(),
        chain: rig.chain,
        origin,
        target: goal.position,
        lengths: rig.lengths,
        flex_deg: rig.flex_deg,
        pole: character.rotate(goal.pole.unwrap_or(rig.pole)),
        rest_normal: Some(character.rotate(rig.rest_normal)),
        branch_mark: goal.branch_mark,
    };
    let ik = solve_two_bone(&request, prev)?;

    let degenerate = || bad(codes::BAD_VECTOR, "Không dựng được hệ trục của đoạn chi");
    let [upper_local, lower_local] = [rig.rest[1].translation, rig.rest[2].translation];
    // Hệ mà phép xoay cục bộ của gốc chi được áp vào: cha ∘ rest.
    let root_frame = parent.rotation.mul(rig.rest[0].rotation);
    let root_world = frame(ik.mid - ik.origin, ik.hinge)
        .zip(frame(upper_local, rig.hinge_root))
        .map(|(world, local)| world.mul(local.inverse()))
        .ok_or_else(degenerate)?;
    let root_local = canonical(root_frame.inverse().mul(root_world));
    let mid_frame = root_world.mul(rig.rest[1].rotation);
    let hinge_world = frame(ik.end - ik.mid, ik.hinge)
        .zip(frame(lower_local, rig.hinge_mid))
        .map(|(world, local)| world.mul(local.inverse()))
        .ok_or_else(degenerate)?;
    let hinge_local = mid_frame.inverse().mul(hinge_world);

    let (mid_local, end_local, twist_deg) = match wanted {
        None => (canonical(hinge_local), None, None),
        Some(wanted) => {
            // Phép xoay của đầu mút so với hệ nghỉ của nó khi khớp giữa chỉ gập bản lề, tách thành
            // `xoắn ∘ lắc`: xoắn quanh trục đoạn dưới trước (như quay sấp/ngửa cẳng tay), rồi lắc
            // cổ tay trong hệ đã xoắn. `swing_twist` của crate tách theo thứ tự ngược nên áp lên
            // phép nghịch đảo.
            let end_frame = hinge_world.mul(rig.rest[2].rotation);
            let relative = end_frame.inverse().mul(wanted);
            let axis_in_end = rig.rest[2]
                .rotation
                .inverse()
                .rotate(lower_local)
                .normalized()
                .ok_or_else(degenerate)?;
            let twist = relative
                .inverse()
                .swing_twist(axis_in_end)
                .map(|(_, twist)| -twist.signed_angle_about(axis_in_end))
                .unwrap_or(0.0);
            let mid_twist = match (&rig.end_limit, &rig.mid_twist) {
                // Không có giới hạn cổ tay: chia theo tỷ lệ của đích như trước.
                (None, _) => twist * goal.twist_share,
                // Có giới hạn cổ tay: cẳng tay nhận hết phần xoắn trong miền xoắn của khớp giữa.
                (Some(_), None) => twist,
                (Some(_), Some(JointLimit::Twist { axis, range_deg, .. })) => {
                    let s = if axis.dot(lower_local) >= 0.0 { 1.0 } else { -1.0 };
                    let [lo, hi] = range_deg.map(f64::to_radians);
                    let (lo, hi) = if s > 0.0 { (lo, hi) } else { (-hi, -lo) };
                    twist.clamp(lo.min(hi), hi.max(lo))
                }
                (Some(_), Some(_)) => twist,
            };
            let shared =
                Quat::from_axis_angle(lower_local, mid_twist).unwrap_or(Quat::IDENTITY);
            let mid_local = hinge_local.mul(shared);
            let end_frame = mid_frame.mul(mid_local).mul(rig.rest[2].rotation);
            (
                canonical(mid_local),
                Some(canonical(end_frame.inverse().mul(wanted))),
                Some(twist.to_degrees()),
            )
        }
    };

    // Dựng lại chuỗi từ các quaternion trả về để đo sai số thật, không giả định bằng 0.
    let root_world = root_frame.mul(root_local);
    let mid = origin + root_world.rotate(upper_local);
    let mid_world = root_world.mul(rig.rest[1].rotation).mul(mid_local);
    let end = mid + mid_world.rotate(lower_local);
    let residual = LimbResidual {
        position: end.distance(goal.position),
        mid_position: mid.distance(ik.mid),
        orientation_deg: wanted.zip(end_local).map(|(wanted, local)| {
            mid_world
                .mul(rig.rest[2].rotation)
                .mul(local)
                .angle_to(wanted)
                .to_degrees()
        }),
        length: (mid.distance(origin) - rig.lengths[0])
            .abs()
            .max((end.distance(mid) - rig.lengths[1]).abs()),
    };
    let mut limit_excess = Vec::new();
    if let Some(l) = &rig.mid_twist {
        if let Some(m) = limit::measure(l, mid_local).filter(|m| m.over_deg > LIMIT_EPS_DEG) {
            limit_excess.push((rig.joints[1].clone(), m));
        }
    }
    if let (Some(l), Some(q)) = (&rig.end_limit, end_local) {
        if let Some(m) = limit::measure(l, q).filter(|m| m.over_deg > LIMIT_EPS_DEG) {
            limit_excess.push((rig.joints[2].clone(), m));
        }
    }
    Ok(LimbSolution {
        ik,
        root_local,
        mid_local,
        end_local,
        twist_deg,
        limit_excess,
        residual,
    })
}
