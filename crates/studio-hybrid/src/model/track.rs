//! Lấy mẫu các dãy khóa theo tick. Tất định, không trạng thái.
//!
//! Trước khóa đầu giữ giá trị khóa đầu, sau khóa cuối giữ giá trị khóa cuối. Giữa hai khóa dùng
//! `interp` của khóa đứng trước. Dãy khóa phải tăng nghiêm ngặt theo tick (validator kiểm).
use super::common::{AngleKey, TargetKey, TransformKey};
use super::take::PoseKey;
use crate::clock::Tick;
use crate::math::{Quat, Transform, Vec3};
use std::collections::BTreeMap;

/// Tìm đoạn chứa `tick`: trả `(chỉ số khóa trước, tham số u trong [0, 1))`, hoặc khóa biên
/// (`u = 0`). Đây là luật kẹp và chia đoạn dùng chung của mọi dãy khóa; `None` khi dãy rỗng.
pub fn segment(ticks: impl Iterator<Item = Tick>, tick: Tick) -> Option<(usize, f64)> {
    let ticks: Vec<Tick> = ticks.collect();
    let (first, last) = (*ticks.first()?, *ticks.last()?);
    if tick <= first {
        return Some((0, 0.0));
    }
    if tick >= last {
        return Some((ticks.len() - 1, 0.0));
    }
    let i = ticks.partition_point(|t| *t <= tick) - 1;
    let (a, b) = (ticks[i].0 as i128, ticks[i + 1].0 as i128);
    // Hiệu tính bằng i128 để tick ở hai cực i64 (dữ liệu hỏng) không làm tràn.
    Some((i, (tick.0 as i128 - a) as f64 / (b - a) as f64))
}

/// Biến đổi tại `tick`. `None` nếu không có khóa.
pub fn sample_transform(keys: &[TransformKey], tick: Tick) -> Option<Transform> {
    let (i, u) = segment(keys.iter().map(|k| k.tick), tick)?;
    let a = &keys[i];
    let e = a.interp.ease(u);
    match keys.get(i + 1) {
        Some(b) if e > 0.0 => Some(a.transform.interpolate(&b.transform, e)),
        _ => Some(a.transform),
    }
}

/// Góc (độ) tại `tick`, nội suy trên giá trị góc theo `interp`. `None` nếu không có khóa.
pub fn sample_angle(keys: &[AngleKey], tick: Tick) -> Option<f64> {
    let (i, u) = segment(keys.iter().map(|k| k.tick), tick)?;
    let a = &keys[i];
    let e = a.interp.ease(u);
    match keys.get(i + 1) {
        Some(b) if e > 0.0 => Some(a.angle_deg + (b.angle_deg - a.angle_deg) * e),
        _ => Some(a.angle_deg),
    }
}

/// Vị trí đích tại `tick`, bỏ qua hướng. `None` nếu không có khóa.
/// Đích có khóa hướng (`TargetKey.rotation`) phải đọc bằng [`sample_target_pose`].
pub fn sample_target(keys: &[TargetKey], tick: Tick) -> Option<Vec3> {
    sample_target_pose(keys, tick).map(|(p, _)| p)
}

/// Vị trí và hướng đích tại `tick`. Hướng được slerp cung ngắn khi cả hai khóa của đoạn có
/// `rotation`; nếu chỉ một khóa có thì giữ hướng của khóa đó; không khóa nào có thì `None`
/// (đích chỉ ràng buộc vị trí). `None` ở ngoài nếu không có khóa.
pub fn sample_target_pose(keys: &[TargetKey], tick: Tick) -> Option<(Vec3, Option<Quat>)> {
    let (i, u) = segment(keys.iter().map(|k| k.tick), tick)?;
    let a = &keys[i];
    let e = a.interp.ease(u);
    match keys.get(i + 1) {
        Some(b) if e > 0.0 => {
            let rotation = match (a.rotation, b.rotation) {
                (Some(x), Some(y)) => Some(x.slerp(y, e)),
                (x, y) => x.or(y),
            };
            Some((a.position.lerp(b.position, e), rotation))
        }
        _ => Some((a.position, a.rotation)),
    }
}

/// Pose cục bộ tại `tick`: phép xoay của từng khớp so với tư thế nghỉ. Khớp vắng mặt ở một khóa
/// được coi là ở tư thế nghỉ (xoay đơn vị) tại khóa đó; kết quả gồm mọi khớp có trong hai khóa của
/// đoạn. Dãy rỗng cho bản đồ rỗng (mọi khớp ở tư thế nghỉ).
pub fn sample_pose(keys: &[PoseKey], tick: Tick) -> BTreeMap<String, Quat> {
    let Some((i, u)) = segment(keys.iter().map(|k| k.tick), tick) else {
        return BTreeMap::new();
    };
    let a = &keys[i];
    let e = a.interp.ease(u);
    match keys.get(i + 1) {
        Some(b) if e > 0.0 => a
            .joints
            .keys()
            .chain(b.joints.keys())
            .map(|joint| {
                let qa = a.joints.get(joint).copied().unwrap_or(Quat::IDENTITY);
                let qb = b.joints.get(joint).copied().unwrap_or(Quat::IDENTITY);
                (joint.clone(), qa.slerp(qb, e))
            })
            .collect(),
        _ => a.joints.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Interp;

    fn key(tick: i64, x: f64, interp: Interp) -> TransformKey {
        TransformKey {
            tick: Tick(tick),
            transform: Transform::from_translation(Vec3::new(x, 0.0, 0.0)),
            interp,
        }
    }

    #[test]
    fn sampling_clamps_and_interpolates() {
        let keys = [
            key(0, 0.0, Interp::Linear),
            key(100, 10.0, Interp::Hold),
            key(200, 20.0, Interp::Smoothstep),
            key(300, 30.0, Interp::Linear),
        ];
        let x = |t: i64| sample_transform(&keys, Tick(t)).unwrap().translation.x;
        assert_eq!(x(-50), 0.0);
        assert_eq!(x(0), 0.0);
        assert_eq!(x(25), 2.5);
        assert_eq!(x(100), 10.0);
        assert_eq!(x(199), 10.0);
        assert_eq!(x(200), 20.0);
        assert_eq!(x(250), 25.0);
        assert!((x(225) - (20.0 + 10.0 * 0.15625)).abs() < 1e-12);
        assert_eq!(x(300), 30.0);
        assert_eq!(x(999), 30.0);
        assert!(sample_transform(&[], Tick(0)).is_none());
        assert_eq!(
            sample_transform(&keys[..1], Tick(77)).unwrap(),
            keys[0].transform
        );
    }

    #[test]
    fn target_sampling_matches_transform_sampling() {
        let keys = [
            TargetKey {
                tick: Tick(0),
                position: Vec3::ZERO,
                rotation: None,
                interp: Interp::Smoothstep,
            },
            TargetKey {
                tick: Tick(10),
                position: Vec3::new(0.0, 0.0, 1.0),
                rotation: None,
                interp: Interp::Linear,
            },
        ];
        assert_eq!(sample_target(&keys, Tick(5)).unwrap().z, 0.5);
        assert_eq!(sample_target(&keys, Tick(20)).unwrap().z, 1.0);
        assert!(sample_target(&[], Tick(0)).is_none());
        assert_eq!(sample_target_pose(&keys, Tick(5)).unwrap().1, None);
    }

    #[test]
    fn target_pose_keeps_and_interpolates_rotation() {
        let quarter = Quat::from_axis_angle(Vec3::Z, std::f64::consts::FRAC_PI_2).unwrap();
        let key = |tick: i64, rotation: Option<Quat>| TargetKey {
            tick: Tick(tick),
            position: Vec3::new(tick as f64, 0.0, 0.0),
            rotation,
            interp: Interp::Linear,
        };
        let keys = [key(0, Some(Quat::IDENTITY)), key(10, Some(quarter)), key(20, None)];
        let (p, r) = sample_target_pose(&keys, Tick(5)).unwrap();
        assert_eq!(p.x, 5.0);
        let half = Quat::from_axis_angle(Vec3::Z, std::f64::consts::FRAC_PI_4).unwrap();
        assert!(r.unwrap().angle_to(half) < 1e-12);
        // Chỉ một đầu đoạn có hướng: giữ hướng đó, không tự bịa hướng đơn vị.
        assert!(sample_target_pose(&keys, Tick(15)).unwrap().1.unwrap().angle_to(quarter) < 1e-12);
        assert_eq!(sample_target_pose(&keys, Tick(99)).unwrap(), (Vec3::new(20.0, 0.0, 0.0), None));
        assert!(sample_target_pose(&[], Tick(0)).is_none());
        // `sample_target` vẫn cho cùng vị trí.
        assert_eq!(sample_target(&keys, Tick(5)).unwrap(), p);
    }

    #[test]
    fn pose_sampling_blends_per_joint_and_treats_missing_as_rest() {
        let quarter = Quat::from_axis_angle(Vec3::X, std::f64::consts::FRAC_PI_2).unwrap();
        let pose = |tick: i64, joints: &[(&str, Quat)], interp: Interp| PoseKey {
            tick: Tick(tick),
            joints: joints.iter().map(|(k, q)| (k.to_string(), *q)).collect(),
            interp,
        };
        let keys = [
            pose(0, &[("elbow.R", Quat::IDENTITY)], Interp::Linear),
            pose(10, &[("elbow.R", quarter), ("wrist.R", quarter)], Interp::Hold),
            pose(20, &[], Interp::Linear),
        ];
        let at = |t: i64| sample_pose(&keys, Tick(t));
        let half = Quat::from_axis_angle(Vec3::X, std::f64::consts::FRAC_PI_4).unwrap();
        let mid = at(5);
        assert!(mid["elbow.R"].angle_to(half) < 1e-12);
        // `wrist.R` vắng ở khóa đầu: trộn từ tư thế nghỉ.
        assert!(mid["wrist.R"].angle_to(half) < 1e-12);
        assert_eq!(at(-5).len(), 1);
        assert_eq!(at(15), keys[1].joints);
        assert!(at(20).is_empty() && at(99).is_empty());
        assert!(sample_pose(&[], Tick(0)).is_empty());
    }

    #[test]
    fn extreme_ticks_do_not_overflow() {
        let keys = [key(i64::MIN, 0.0, Interp::Linear), key(i64::MAX, 10.0, Interp::Linear)];
        let x = sample_transform(&keys, Tick(0)).unwrap().translation.x;
        assert!((x - 5.0).abs() < 1e-9);
        assert_eq!(segment([Tick(0)].into_iter(), Tick(5)), Some((0, 0.0)));
        assert_eq!(segment(std::iter::empty(), Tick(5)), None);
    }
}
