//! Đo góc khớp theo giới hạn giải phẫu khai báo trong rig ([`JointLimit::Swing`],
//! [`JointLimit::Twist`]).
//!
//! Phép xoay cục bộ của khớp so với tư thế nghỉ, `q = (W(cha) ∘ rest)⁻¹ · W(khớp)`, được tách
//! `q = lắc · xoắn` với xoắn quanh trục xương (áp trước, trong hệ cục bộ) và lắc quanh trục vuông
//! góc. Hướng của xương con chỉ phụ thuộc phần lắc; phần xoắn là lăn quanh chính trục đó.
//!
//! Vector quay của phần lắc `r = góc · trục` chiếu lên trục gập và trục lệch cho hai góc có dấu.
//! Miền lắc là elip theo góc phần tư: `ρ = √((gập/F)² + (lệch/D)²)` với `F`, `D` là cận của phía
//! đang xét; `ρ ≤ 1` là trong miền. Độ vượt (độ) là `|r|·(1 − 1/ρ)` — khoảng phải lắc ngược lại
//! theo cùng hướng để về biên — và độ vượt của phần xoắn so với miền xoắn; lấy cái lớn hơn.
use std::collections::BTreeMap;

use crate::math::{Quat, Transform, Vec3};
use crate::model::{Character, JointLimit};

/// Góc đo được của một khớp có giới hạn, theo độ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimitMeasure {
    /// Góc gập có dấu (dương = gập); 0 với giới hạn chỉ có xoắn.
    pub flex_deg: f64,
    /// Góc lệch có dấu (dương = lệch quay); 0 với giới hạn chỉ có xoắn.
    pub dev_deg: f64,
    /// Góc xoắn có dấu quanh trục xương.
    pub twist_deg: f64,
    /// Độ lớn phần lắc `|r|`: góc giữa trục xương con và trục nghỉ của nó.
    pub swing_deg: f64,
    /// Độ vượt khỏi miền (độ, ≥ 0).
    pub over_deg: f64,
}

/// Quaternion có `w ≥ 0`.
fn canonical(q: Quat) -> Quat {
    if q.w < 0.0 {
        Quat::new(-q.x, -q.y, -q.z, -q.w)
    } else {
        q
    }
}

/// Tách `q = lắc · xoắn` quanh `axis`; trả (vector quay của lắc theo radian, góc xoắn theo radian).
fn swing_twist_vector(q: Quat, axis: Vec3) -> Option<(Vec3, f64)> {
    let q = canonical(q.normalize()?);
    let (swing, twist) = q.swing_twist(axis)?;
    let twist_angle = twist.signed_angle_about(axis.normalized()?);
    let swing = canonical(swing);
    let v = Vec3::new(swing.x, swing.y, swing.z);
    let s = v.length();
    let angle = 2.0 * s.atan2(swing.w);
    let r = if s > 1e-15 { v * (angle / s) } else { Vec3::ZERO };
    Some((r, twist_angle))
}

/// Độ vượt của `value` khỏi `[lo, hi]` (≥ 0).
fn range_over(value: f64, [lo, hi]: [f64; 2]) -> f64 {
    (lo - value).max(value - hi).max(0.0)
}

/// Cận của miền `[lo, hi]` ở phía của `value`.
fn side_bound(value: f64, [lo, hi]: [f64; 2]) -> f64 {
    if value >= 0.0 {
        hi
    } else {
        -lo
    }
}

/// Đo phép xoay cục bộ `q` của khớp theo giới hạn `limit`. `None` với giới hạn không phải
/// `swing`/`twist` hoặc trục suy biến.
pub fn measure(limit: &JointLimit, q: Quat) -> Option<LimitMeasure> {
    match limit {
        JointLimit::Swing {
            twist_axis,
            flex_axis,
            dev_axis,
            flex_deg,
            dev_deg,
            twist_deg,
            ..
        } => {
            let (r, twist) = swing_twist_vector(q, *twist_axis)?;
            let flex = r.dot(flex_axis.normalized()?).to_degrees();
            let dev = r.dot(dev_axis.normalized()?).to_degrees();
            let twist = twist.to_degrees();
            let swing = r.length().to_degrees();
            let rho = |v: f64, range: [f64; 2]| {
                let b = side_bound(v, range);
                if v == 0.0 {
                    0.0
                } else if b <= 0.0 {
                    f64::INFINITY
                } else {
                    v / b
                }
            };
            let (a, b) = (rho(flex, *flex_deg), rho(dev, *dev_deg));
            let rho = (a * a + b * b).sqrt();
            let swing_over = if rho > 1.0 {
                if rho.is_finite() {
                    swing * (1.0 - 1.0 / rho)
                } else {
                    swing
                }
            } else {
                0.0
            };
            Some(LimitMeasure {
                flex_deg: flex,
                dev_deg: dev,
                twist_deg: twist,
                swing_deg: swing,
                over_deg: swing_over.max(range_over(twist, *twist_deg)),
            })
        }
        JointLimit::Twist {
            axis, range_deg, ..
        } => {
            let (r, twist) = swing_twist_vector(q, *axis)?;
            let twist = twist.to_degrees();
            Some(LimitMeasure {
                flex_deg: 0.0,
                dev_deg: 0.0,
                twist_deg: twist,
                swing_deg: r.length().to_degrees(),
                over_deg: range_over(twist, *range_deg),
            })
        }
        JointLimit::Hinge { .. } | JointLimit::Ball { .. } => None,
    }
}

/// Phép xoay cục bộ (so với tư thế nghỉ) của khớp `joint` từ biến đổi thế giới của các khớp:
/// `(W(cha) ∘ rest)⁻¹ · W(khớp)`. Khớp gốc dùng `root` làm cha.
pub fn local_rotation(
    character: &Character,
    bones: &BTreeMap<String, Transform>,
    root: &Transform,
    joint: &str,
) -> Option<Quat> {
    let bone = character.bone(joint)?;
    let world = bones.get(joint)?.rotation;
    let parent = match bone.parent.as_deref() {
        Some(p) => bones.get(p)?.rotation,
        None => root.rotation,
    };
    let frame = parent.mul(bone.rest.rotation.normalize()?);
    frame.inverse().mul(world).normalize()
}

/// Giới hạn `swing` khai báo cho khớp `joint`, nếu có.
pub fn swing_limit<'c>(character: &'c Character, joint: &str) -> Option<&'c JointLimit> {
    character
        .joint_limits
        .iter()
        .find(|l| matches!(l, JointLimit::Swing { joint: j, .. } if j == joint))
}

/// Miền xoắn khai báo cho khớp `joint` (giới hạn `twist`), nếu có.
pub fn twist_range(character: &Character, joint: &str) -> Option<(Vec3, [f64; 2])> {
    character.joint_limits.iter().find_map(|l| match l {
        JointLimit::Twist {
            joint: j,
            axis,
            range_deg,
        } if j == joint => Some((*axis, *range_deg)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrist(side: f64) -> JointLimit {
        JointLimit::Swing {
            joint: "wrist".into(),
            twist_axis: -Vec3::Z,
            flex_axis: Vec3::Y * side,
            dev_axis: Vec3::X,
            flex_deg: [-70.0, 80.0],
            dev_deg: [-35.0, 20.0],
            twist_deg: [-5.0, 5.0],
        }
    }

    fn about(axis: Vec3, deg: f64) -> Quat {
        Quat::from_axis_angle(axis, deg.to_radians()).unwrap()
    }

    #[test]
    fn flexion_toward_the_palm_is_positive_on_both_sides() {
        // Tay phải: lòng bàn tay hướng −X cục bộ; gập đưa trục bàn tay −Z về −X (xoay quanh +Y).
        let m = measure(&wrist(1.0), about(Vec3::Y, 30.0)).unwrap();
        assert!((m.flex_deg - 30.0).abs() < 1e-9 && m.dev_deg.abs() < 1e-9, "{m:?}");
        let hand = about(Vec3::Y, 30.0).rotate(-Vec3::Z);
        assert!(hand.x < 0.0);
        // Tay trái: lòng hướng +X; cùng phép xoay là duỗi.
        let m = measure(&wrist(-1.0), about(Vec3::Y, 30.0)).unwrap();
        assert!((m.flex_deg + 30.0).abs() < 1e-9, "{m:?}");
        // Lệch quay (về ngón cái +Y) dương ở cả hai bên.
        let m = measure(&wrist(-1.0), about(Vec3::X, 15.0)).unwrap();
        assert!((m.dev_deg - 15.0).abs() < 1e-9 && about(Vec3::X, 15.0).rotate(-Vec3::Z).y > 0.0);
    }

    #[test]
    fn boundaries_are_exact_and_sign_of_quaternion_does_not_matter() {
        let l = wrist(1.0);
        // Duỗi 69° đạt, 71° vượt 1°.
        let ok = measure(&l, about(Vec3::Y, -69.0)).unwrap();
        assert_eq!(ok.over_deg, 0.0);
        let bad = measure(&l, about(Vec3::Y, -71.0)).unwrap();
        assert!((bad.over_deg - 1.0).abs() < 1e-9, "{bad:?}");
        let q = about(Vec3::Y, -71.0);
        let neg = measure(&l, Quat::new(-q.x, -q.y, -q.z, -q.w)).unwrap();
        assert!((neg.over_deg - bad.over_deg).abs() < 1e-12);
        // Elip theo góc phần tư: lệch trụ 30° (D = 35) + gập 50° (F = 80) vượt; mỗi trục riêng thì đạt.
        assert_eq!(measure(&l, about(Vec3::X, -30.0)).unwrap().over_deg, 0.0);
        assert_eq!(measure(&l, about(Vec3::Y, 50.0)).unwrap().over_deg, 0.0);
        let r = Vec3::new(-30.0, 50.0, 0.0);
        let q = about(r.normalized().unwrap(), r.length());
        let m = measure(&l, q).unwrap();
        assert!((m.flex_deg - 50.0).abs() < 1e-9 && (m.dev_deg + 30.0).abs() < 1e-9);
        assert!(m.over_deg > 0.0, "{m:?}");
        // Lệch quay 25° vượt cận 20°, còn lệch trụ 25° thì không.
        assert!(measure(&l, about(Vec3::X, 25.0)).unwrap().over_deg > 4.9);
        assert_eq!(measure(&l, about(Vec3::X, -25.0)).unwrap().over_deg, 0.0);
    }

    #[test]
    fn twist_is_separated_from_swing() {
        let l = wrist(1.0);
        // Xoắn 40° quanh trục bàn tay rồi gập 10°: lắc đạt nhưng xoắn vượt 35°.
        let q = about(Vec3::Y, 10.0).mul(about(-Vec3::Z, 40.0));
        let m = measure(&l, q).unwrap();
        assert!((m.twist_deg - 40.0).abs() < 1e-9 && (m.flex_deg - 10.0).abs() < 1e-9, "{m:?}");
        assert!((m.over_deg - 35.0).abs() < 1e-9);
        let forearm = JointLimit::Twist {
            joint: "elbow".into(),
            axis: -Vec3::Z,
            range_deg: [-85.0, 85.0],
        };
        let m = measure(&forearm, about(Vec3::X, 90.0).mul(about(-Vec3::Z, -95.0))).unwrap();
        assert!((m.twist_deg + 95.0).abs() < 1e-9 && (m.over_deg - 10.0).abs() < 1e-9, "{m:?}");
    }
}
