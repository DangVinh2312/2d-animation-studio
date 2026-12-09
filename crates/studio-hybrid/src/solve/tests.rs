//! Bộ test E03: FK, IK hai đoạn, mặt phẳng gập liên tục, vô nghiệm có cấu trúc, đối xứng, bất
//! biến theo biến đổi cứng và đối chiếu với nghiệm 2D của bài thử trao hộp.
use super::*;
use crate::clock::Tick;
use crate::fixture::world::{
    build_world, check_world_frames, frames_to_world, DiagramMap, WorldArm, WorldFrame, LAB_PROP,
    LAB_ROLES,
};
use crate::fixture::{fix, lab, transfer};
use crate::ids::DocRef;
use crate::issue::codes;
use crate::math::{Quat, Transform, Vec3};
use crate::model::{
    Approval, BodySide, Bone, Character, HybridCamera, ImageSize, Interp, JointLimit, Limb,
    LimbChain, MirrorPolicy, Projection, Socket, TransformKey,
};
use crate::validate;
use std::collections::BTreeMap;

const A: f64 = 0.30;
const B: f64 = 0.25;

fn rot(axis: Vec3, deg: f64) -> Quat {
    Quat::from_axis_angle(axis, deg.to_radians()).unwrap()
}

fn angle_deg(a: Vec3, b: Vec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b)).to_degrees()
}

/// Gương qua mặt phẳng YZ (đổi dấu X): vector thật.
fn mirror_v(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

/// Gương qua mặt phẳng YZ của một phép xoay: `M·R·M`.
fn mirror_q(q: Quat) -> Quat {
    Quat::new(q.x, -q.y, -q.z, q.w)
}

fn mirror_t(t: &Transform) -> Transform {
    Transform::new(mirror_v(t.translation), mirror_q(t.rotation))
}

fn mirror_state(s: &BendState) -> BendState {
    BendState {
        axis: mirror_v(s.axis),
        normal: mirror_v(s.normal),
        ..*s
    }
}

/// Bộ sinh số giả ngẫu nhiên tất định cho test.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    fn unit(&mut self) -> Vec3 {
        loop {
            let v = Vec3::new(
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
            );
            if v.length() > 0.2 && v.length() <= 1.0 {
                return v.normalized().unwrap();
            }
        }
    }

    fn quat(&mut self, max_deg: f64) -> Quat {
        let axis = self.unit();
        rot(axis, self.range(-max_deg, max_deg))
    }
}

fn request(target: Vec3, flex_deg: [f64; 2]) -> IkRequest {
    IkRequest::new(
        "test.target",
        LimbChain::ArmRight,
        Vec3::ZERO,
        target,
        [A, B],
        flex_deg,
        Vec3::new(0.0, -0.6, -0.8),
    )
}

fn infeasible(req: &IkRequest) -> Infeasible {
    match solve_two_bone(req, None) {
        Err(IkFailure::Infeasible(i)) => i,
        other => panic!("phải vô nghiệm, nhận {other:?}"),
    }
}

/// `d` ứng với góc gập `flex_deg` theo định lý cos.
fn distance_for(flex_deg: f64) -> f64 {
    (A * A + B * B + 2.0 * A * B * flex_deg.to_radians().cos()).sqrt()
}

fn sided(side: BodySide, base: &str) -> String {
    format!("{base}.{}", side.suffix())
}

fn arm_chain(side: BodySide) -> LimbChain {
    match side {
        BodySide::Left => LimbChain::ArmLeft,
        BodySide::Right => LimbChain::ArmRight,
    }
}

fn leg_chain(side: BodySide) -> LimbChain {
    match side {
        BodySide::Left => LimbChain::LegLeft,
        BodySide::Right => LimbChain::LegRight,
    }
}

/// Rig hai tay hai chân đối xứng gương. Vai ở tư thế chữ A (xoay nghỉ khác đơn vị), cổ tay có xoay
/// nghỉ, bàn tay là khớp dưới cổ tay mang mốc nắm. `elbow_rest_deg` khác 0 cho khuỷu nghỉ đang gập.
fn biped(elbow_rest_deg: f64) -> Character {
    let bone = |id: &str, parent: Option<&str>, t: Vec3, r: Quat| Bone {
        id: id.to_string(),
        parent: parent.map(str::to_string),
        rest: Transform::new(t, r),
    };
    let mut bones = vec![
        bone("root", None, Vec3::ZERO, Quat::IDENTITY),
        bone("hips", Some("root"), Vec3::new(0.0, 0.0, 0.95), Quat::IDENTITY),
        bone("chest", Some("hips"), Vec3::new(0.0, 0.02, 0.35), rot(Vec3::X, 4.0)),
    ];
    let mut limbs = Vec::new();
    let mut sockets = Vec::new();
    let mut joint_limits = Vec::new();
    for side in [BodySide::Right, BodySide::Left] {
        let v = |x: f64, y: f64, z: f64| {
            let p = Vec3::new(x, y, z);
            if side == BodySide::Right {
                p
            } else {
                mirror_v(p)
            }
        };
        let q = |r: Quat| if side == BodySide::Right { r } else { mirror_q(r) };
        let name = |base: &str| sided(side, base);
        let mut add = |base: &str, parent: String, t: Vec3, r: Quat| {
            bones.push(Bone {
                id: name(base),
                parent: Some(parent),
                rest: Transform::new(t, r),
            });
        };
        add(
            "shoulder",
            "chest".into(),
            v(0.18, 0.0, 0.25),
            q(rot(Vec3::Y, -25.0)),
        );
        add(
            "elbow",
            name("shoulder"),
            v(0.0, 0.0, -0.28),
            q(rot(Vec3::X, elbow_rest_deg)),
        );
        add(
            "wrist",
            name("elbow"),
            v(0.0, 0.0, -0.25),
            q(rot(Vec3::Z, 30.0)),
        );
        add(
            "hand",
            name("wrist"),
            v(0.0, 0.01, -0.08),
            q(rot(Vec3::X, 10.0)),
        );
        add("hip", "hips".into(), v(0.09, 0.0, -0.05), Quat::IDENTITY);
        add("knee", name("hip"), v(0.0, 0.0, -0.45), Quat::IDENTITY);
        add("ankle", name("knee"), v(0.0, 0.0, -0.42), Quat::IDENTITY);
        limbs.push(Limb {
            chain: arm_chain(side),
            joints: [name("shoulder"), name("elbow"), name("wrist")],
            lengths: [0.28, 0.25],
            flex_deg: [0.0, 150.0],
            pole: v(0.1, -0.6, -0.8).normalized().unwrap(),
        });
        limbs.push(Limb {
            chain: leg_chain(side),
            joints: [name("hip"), name("knee"), name("ankle")],
            lengths: [0.45, 0.42],
            flex_deg: [0.0, 150.0],
            pole: v(0.05, 1.0, 0.1).normalized().unwrap(),
        });
        joint_limits.push(JointLimit::Hinge {
            joint: name("elbow"),
            axis: Vec3::X,
            range_deg: [0.0, 150.0],
        });
        sockets.push(Socket {
            id: name("grip"),
            parent: name("hand"),
            offset: v(0.0, 0.03, -0.02),
            rotation: q(rot(Vec3::new(1.0, 0.5, 0.0), 20.0)),
        });
    }
    Character {
        id: "biped".into(),
        version: 1,
        skeleton_version: "biped@1".into(),
        height: 1.7,
        style: DocRef::new("ink", 1),
        identity: vec![],
        mirror_policy: MirrorPolicy::Forbid,
        handedness: None,
        bones,
        limbs,
        joint_limits,
        sockets,
        feet: vec![],
        hip_adjust: None,
        view_frames: vec![],
        eyes: None,
        views: vec![],
        correctives: vec![],
        approval: Approval::Draft,
    }
}

fn stage_root() -> Transform {
    Transform::new(Vec3::new(0.4, -1.2, 0.0), Quat::from_yaw_deg(35.0))
}

fn torso_pose() -> Pose {
    let mut pose = Pose::new();
    pose.insert("hips".into(), rot(Vec3::new(0.2, 0.1, 1.0), 12.0));
    pose.insert("chest".into(), rot(Vec3::new(1.0, 0.3, -0.2), -9.0));
    pose
}

/// Thống kê sai số theo quy ước nghiệm thu: tối đa, phân vị 95 (hạng gần nhất) và mẫu tệ nhất.
struct ErrorStats {
    max: f64,
    p95: f64,
    worst: String,
    count: usize,
}

fn error_stats(samples: &[(f64, String)]) -> ErrorStats {
    assert!(!samples.is_empty());
    let mut sorted: Vec<f64> = samples.iter().map(|(e, _)| *e).collect();
    sorted.sort_by(f64::total_cmp);
    let rank = ((0.95 * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    // Mẫu tệ nhất: lỗi lớn nhất, hòa thì lấy mẫu đứng trước (tất định theo thứ tự duyệt).
    let worst = samples
        .iter()
        .fold(&samples[0], |w, s| if s.0 > w.0 { s } else { w });
    ErrorStats {
        max: sorted[sorted.len() - 1],
        p95: sorted[rank - 1],
        worst: worst.1.clone(),
        count: samples.len(),
    }
}

fn codes_of(issues: &[crate::issue::Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.code.as_str()).collect()
}

// ---------------------------------------------------------------------------------------------
// FK
// ---------------------------------------------------------------------------------------------

#[test]
fn fk_at_rest_matches_the_rig_rest_pose() {
    let c = biped(0.0);
    let fk = solve_fk(&c, &Transform::IDENTITY, &Pose::new()).unwrap();
    assert_eq!(fk.bones.len(), c.bones.len());
    assert_eq!(fk.sockets.len(), c.sockets.len());
    for b in &c.bones {
        let want = c.rest_in_character(&b.id).unwrap();
        let got = fk.bone(&b.id).unwrap();
        assert!(got.translation.distance(want.translation) < 1e-12, "{}", b.id);
        assert!(got.rotation.angle_to(want.rotation) < 1e-12, "{}", b.id);
    }
    for s in &c.sockets {
        let want = c.socket_rest_in_character(&s.id).unwrap();
        let got = fk.socket(&s.id).unwrap();
        assert!(got.translation.distance(want.translation) < 1e-12, "{}", s.id);
        assert!(got.rotation.angle_to(want.rotation) < 1e-12, "{}", s.id);
    }
    // Biến đổi gốc đưa cả tư thế nghỉ ra thế giới; phép đi dọc tổ tiên cho cùng kết quả.
    let root = stage_root();
    let moved = solve_fk(&c, &root, &Pose::new()).unwrap();
    for b in &c.bones {
        let want = root.compose(&c.rest_in_character(&b.id).unwrap());
        let got = moved.bone(&b.id).unwrap();
        assert!(got.translation.distance(want.translation) < 1e-12, "{}", b.id);
        let single = bone_world(&c, &root, &Pose::new(), &b.id).unwrap();
        assert!(single.translation.distance(got.translation) < 1e-12);
        assert!(single.rotation.angle_to(got.rotation) < 1e-12);
    }
    let own = parent_world(&c, &root, &Pose::new(), "root").unwrap();
    assert!(own.translation == root.translation && own.rotation.angle_to(root.rotation) < 1e-12);
    let chest = *moved.bone("chest").unwrap();
    let parent = parent_world(&c, &root, &Pose::new(), "shoulder.R").unwrap();
    assert!(parent.translation.distance(chest.translation) < 1e-12);
    // Hai bên là ảnh gương của nhau ở tư thế nghỉ.
    for base in ["shoulder", "elbow", "wrist", "hand", "hip", "knee", "ankle"] {
        let (r, l) = (
            fk.position(&sided(BodySide::Right, base)).unwrap(),
            fk.position(&sided(BodySide::Left, base)).unwrap(),
        );
        assert!(mirror_v(r).distance(l) < 1e-12, "{base}");
    }
}

#[test]
fn fk_pose_rotates_descendants_and_keeps_every_bone_rigid() {
    let c = biped(0.0);
    // Xoay một khớp chỉ dời các khớp CON của nó.
    let rest = solve_fk(&c, &Transform::IDENTITY, &Pose::new()).unwrap();
    let mut pose = Pose::new();
    pose.insert("knee.R".into(), rot(Vec3::X, 90.0));
    let bent = solve_fk(&c, &Transform::IDENTITY, &pose).unwrap();
    assert_eq!(bent.position("knee.R"), rest.position("knee.R"));
    let knee = bent.position("knee.R").unwrap();
    // Cẳng chân nghỉ hướng −Z; xoay +90° quanh +X đưa −Z về +Y.
    let want = knee + Vec3::new(0.0, 0.42, 0.0);
    assert!(bent.position("ankle.R").unwrap().distance(want) < 1e-12);
    assert_eq!(bent.position("ankle.L"), rest.position("ankle.L"));

    // Pose bất kỳ trên mọi khớp: chiều dài xương vẫn cứng.
    let mut rng = Lcg(7);
    for _ in 0..20 {
        let pose: Pose = c
            .bones
            .iter()
            .map(|b| (b.id.clone(), rng.quat(170.0)))
            .collect();
        let root = Transform::new(rng.unit() * 3.0, rng.quat(180.0));
        let fk = solve_fk(&c, &root, &pose).unwrap();
        let report = measure_bone_lengths(&c, &fk.positions());
        assert_eq!(report.checked, c.bones.len() - 1);
        assert!(report.max_abs < 1e-12, "{report:?}");
        assert!(check_bone_lengths(&c, &fk.positions(), BONE_LENGTH_REL_TOLERANCE).is_empty());
        // Socket đi theo khớp cha.
        let hand = fk.bone("hand.R").unwrap();
        let grip = fk.socket("grip.R").unwrap();
        let s = c.socket("grip.R").unwrap();
        assert!(grip.translation.distance(hand.apply_point(s.offset)) < 1e-12);
    }
}

#[test]
fn fk_reports_bad_input_instead_of_repairing_it() {
    let c = biped(0.0);
    let id = Transform::IDENTITY;
    let fail = |c: &Character, root: &Transform, pose: &Pose| {
        solve_fk(c, root, pose).unwrap_err().code
    };
    let mut pose = Pose::new();
    pose.insert("elbow.R".into(), Quat::new(0.0, 0.0, 0.0, 1.01));
    assert_eq!(fail(&c, &id, &pose), codes::QUAT_NOT_UNIT);
    let mut pose = Pose::new();
    pose.insert("khong.co".into(), Quat::IDENTITY);
    assert_eq!(fail(&c, &id, &pose), codes::BAD_REFERENCE);
    let scaled = Transform {
        scale: 1.1,
        ..Transform::IDENTITY
    };
    assert_eq!(fail(&c, &scaled, &Pose::new()), codes::BAD_VALUE);
    let nan = Transform::from_translation(Vec3::new(f64::NAN, 0.0, 0.0));
    assert_eq!(fail(&c, &nan, &Pose::new()), codes::NON_FINITE_NUMBER);

    let mut cyc = c.clone();
    cyc.bones[0].parent = Some("ankle.L".into());
    assert_eq!(fail(&cyc, &id, &Pose::new()), codes::BONE_CYCLE);
    assert_eq!(
        bone_world(&cyc, &id, &Pose::new(), "ankle.L").unwrap_err().code,
        codes::BONE_CYCLE
    );
    let mut orphan = c.clone();
    orphan.bones[1].parent = Some("khong.co".into());
    assert_eq!(fail(&orphan, &id, &Pose::new()), codes::BAD_REFERENCE);
    let mut dup = c.clone();
    dup.bones[2].id = "hips".into();
    assert_eq!(fail(&dup, &id, &Pose::new()), codes::DUPLICATE_ID);
    let mut empty = c.clone();
    empty.bones.clear();
    assert_eq!(fail(&empty, &id, &Pose::new()), codes::SKELETON_MISSING);
    let mut stray = c.clone();
    stray.sockets[0].parent = "khong.co".into();
    assert_eq!(fail(&stray, &id, &Pose::new()), codes::BAD_REFERENCE);
    assert_eq!(
        bone_world(&c, &id, &Pose::new(), "khong.co").unwrap_err().code,
        codes::BAD_REFERENCE
    );
}

#[test]
fn stretched_bones_are_measured_against_the_half_percent_gate() {
    let c = biped(0.0);
    let fk = solve_fk(&c, &stage_root(), &torso_pose()).unwrap();
    let stretched = |factor: f64| {
        let mut p = fk.positions();
        let (s, e) = (p["shoulder.R"], p["elbow.R"]);
        p.insert("elbow.R".into(), s + (e - s) * factor);
        p
    };
    // 0,4 % trên cánh tay trên: dưới ngưỡng 0,5 % của cánh tay trên. Cẳng tay nối vào khuỷu bị
    // dời nên cũng đổi chiều dài; chỉ xét đoạn vai–khuỷu.
    let near = stretched(1.004);
    let issues = check_bone_lengths(&c, &near, BONE_LENGTH_REL_TOLERANCE);
    assert!(issues.iter().all(|i| i.ids[1] != "elbow.R"), "{issues:#?}");
    let far = stretched(1.006);
    let issues = check_bone_lengths(&c, &far, BONE_LENGTH_REL_TOLERANCE);
    let elbow = issues.iter().find(|i| i.ids[1] == "elbow.R").unwrap();
    assert_eq!(elbow.code, codes::BONE_LENGTH);
    assert_eq!(elbow.ids[0], "biped@1");
    assert!(elbow.evidence[0].contains("rest=0.28"), "{:?}", elbow.evidence);
    let report = measure_bone_lengths(&c, &far);
    assert!((report.max_rel - 0.006).abs() < 1e-3, "{report:?}");
    // Vị trí không hữu hạn không được coi là đạt.
    let mut broken = fk.positions();
    broken.insert("knee.L".into(), Vec3::new(f64::NAN, 0.0, 0.0));
    assert!(measure_bone_lengths(&c, &broken).max_abs.is_infinite());
    assert!(!check_bone_lengths(&c, &broken, BONE_LENGTH_REL_TOLERANCE).is_empty());
    // Khớp vắng mặt thì không đo, và báo cáo nói rõ số đoạn đã đo.
    let mut partial = fk.positions();
    partial.remove("ankle.R");
    assert_eq!(measure_bone_lengths(&c, &partial).checked, c.bones.len() - 2);
}

// ---------------------------------------------------------------------------------------------
// IK hai đoạn: công thức, vô nghiệm
// ---------------------------------------------------------------------------------------------

#[test]
fn solution_follows_the_spec_formula() {
    let target = Vec3::new(0.12, 0.31, -0.22);
    let req = request(target, [0.0, 180.0]);
    let sol = solve_two_bone(&req, None).unwrap();
    let d = target.length();
    let u = target * (1.0 / d);
    let x = (d * d + A * A - B * B) / (2.0 * d);
    let h = (A * A - x * x).max(0.0).sqrt();
    let pole = req.pole.normalized().unwrap();
    let n = (pole - u * pole.dot(u)).normalized().unwrap();
    let flex = ((d * d - A * A - B * B) / (2.0 * A * B))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees();
    assert!((sol.along - x).abs() < 1e-15 && (sol.height - h).abs() < 1e-14);
    assert!(sol.mid.distance(u * x + n * h) < 1e-14);
    assert!((sol.flex_deg - flex).abs() < 1e-11, "{} != {flex}", sol.flex_deg);
    assert_eq!(sol.end, target);
    assert_eq!((sol.axis, sol.plane), (u, PlaneSource::Pole));
    assert!(sol.normal.distance(n) < 1e-15 && sol.normal.dot(u).abs() < 1e-15);
    assert!(sol.length_error < 1e-14);
    // Khớp giữa nằm về phía pole; đoạn dưới là đoạn trên xoay +flex quanh trục bản lề.
    assert!((sol.mid - u * x).dot(pole) > 0.0);
    let upper = (sol.mid - sol.origin).normalized().unwrap();
    let lower = (sol.end - sol.mid).normalized().unwrap();
    let turned = rot(sol.hinge, sol.flex_deg).rotate(upper);
    assert!(turned.distance(lower) < 1e-12);
    assert!(sol.hinge.is_unit(1e-12) && sol.hinge.dot(u).abs() < 1e-15);
    assert_eq!(sol.state.branch, Branch::Pole);
    assert!(!sol.state.is_held() && !sol.state.transporting);
    assert!(sol.diagnostics().is_empty());
}

/// Sát thẳng: `d → a + b`. Nghiệm phải ổn định tới tận biên, và biên được xử lý không kẹp.
#[test]
fn near_straight_reach_is_stable_and_never_clamped() {
    let dir = Vec3::new(0.3, 0.9, -0.2).normalized().unwrap();
    let full = A + B;
    let mut last = f64::INFINITY;
    for gap in [1e-2, 1e-4, 1e-6, 1e-8, 1e-10, 1e-12, 1e-14] {
        let target = dir * (full - gap);
        let sol = solve_two_bone(&request(target, [0.0, 150.0]), None).unwrap();
        assert_eq!(sol.end, target);
        assert!(sol.length_error < 1e-14, "gap={gap:e}: {:e}", sol.length_error);
        assert!(sol.height > 0.0 && sol.flex_deg > 0.0 && sol.flex_deg < last);
        last = sol.flex_deg;
        // Đối chiếu với dạng asin của cùng góc, tính từ d thực của đích.
        let d = sol.distance;
        let want = (2.0 * ((full - d) * (full + d) / (4.0 * A * B)).sqrt().asin()).to_degrees();
        assert!(
            (sol.flex_deg - want).abs() <= 1e-9 * want,
            "gap={gap:e}: flex={} want={want}",
            sol.flex_deg
        );
        // Mặt phẳng gập vẫn xác định từ pole dù khớp giữa gần như nằm trên đường S–G.
        assert_eq!(sol.plane, PlaneSource::Pole);
        assert!(sol.normal.dot(req_pole()) > 0.0);
        assert!((sol.mid - sol.axis * sol.along).dot(req_pole()) > 0.0);
    }
    // Đúng biên với lo = 0: duỗi thẳng hoàn toàn, khớp giữa trên đường S–G.
    let straight = solve_two_bone(&request(Vec3::Y * full, [0.0, 150.0]), None).unwrap();
    assert_eq!((straight.flex_deg, straight.height), (0.0, 0.0));
    assert!(straight.mid.distance(Vec3::Y * A) < 1e-14 && straight.length_error < 1e-14);
    // Đích đặt tại biên qua một hướng bất kỳ có thể lệch vài ulp; không bị loại vì làm tròn.
    let rounded = solve_two_bone(&request(dir * full, [0.0, 150.0]), None).unwrap();
    assert!(rounded.flex_deg < 1e-5 && rounded.length_error < 1e-14);
    // Vượt biên dù chỉ 1 nm: TOO_FAR, độ thiếu đúng bằng phần vượt.
    let over = infeasible(&request(dir * (full + 1e-9), [0.0, 150.0]));
    assert_eq!(over.kind, InfeasibleKind::TooFar);
    assert!((over.shortfall - 1e-9).abs() < 1e-15, "{}", over.shortfall);
    // Rig cấm duỗi thẳng (lo = 5°): sát thẳng là JOINT_LIMIT, không phải nghiệm bị kẹp.
    let limited = infeasible(&request(dir * (full - 1e-6), [5.0, 150.0]));
    assert_eq!(limited.kind, InfeasibleKind::JointLimit);
    assert!(limited.required_flex_deg < 5.0 && limited.required_flex_deg > 0.0);
    let allowed = distance_for(5.0);
    assert!((limited.shortfall - (full - 1e-6 - allowed)).abs() < 1e-12);
    assert!((limited.reach[1] - allowed).abs() < 1e-12);
}

fn req_pole() -> Vec3 {
    Vec3::new(0.0, -0.6, -0.8)
}

#[test]
fn too_far_target_is_infeasible_with_the_missing_reach() {
    let dir = Vec3::new(1.0, 2.0, -0.5).normalized().unwrap();
    let got = infeasible(&request(dir * (A + B + 0.1), [0.0, 150.0]));
    assert_eq!(got.kind, InfeasibleKind::TooFar);
    assert_eq!((got.constraint.as_str(), got.chain), ("test.target", LimbChain::ArmRight));
    assert!((got.shortfall - 0.1).abs() < 1e-12, "{}", got.shortfall);
    assert_eq!(got.required_flex_deg, 0.0);
    assert!((got.distance - (A + B + 0.1)).abs() < 1e-15);
    assert!((got.reach[1] - (A + B)).abs() < 1e-15);
    assert!(got.direction.unwrap().distance(dir) < 1e-15);
    // Miền gập hẹp hơn làm tầm với khả thi ngắn lại; độ thiếu tính tới miền khả thi.
    let limited = infeasible(&request(dir * (A + B + 0.1), [5.0, 150.0]));
    assert_eq!(limited.kind, InfeasibleKind::TooFar);
    assert!((limited.shortfall - (A + B + 0.1 - distance_for(5.0))).abs() < 1e-12);
    assert!(limited.shortfall > got.shortfall);

    let issue = got.to_issue();
    assert_eq!(issue.code, codes::IK_TOO_FAR);
    assert_eq!(issue.severity, crate::issue::Severity::Block);
    assert_eq!(issue.ids, vec!["test.target", "arm_right"]);
    assert!(issue.evidence[0].starts_with("kind=TOO_FAR shortfall="), "{:?}", issue.evidence);
    assert!(issue.evidence[0].ends_with("d=0.65 reach=[0.15032028948992282, 0.55]"));
    assert_eq!(issue.evidence[1], "requiredFlexDeg=0 flexDeg=[0, 150]");
    assert_eq!(validate::check_of(&issue.code), validate::checks::IK_REACH);
    let failure = solve_two_bone(&request(dir * 9.0, [0.0, 150.0]), None).unwrap_err();
    assert!(failure.infeasible().is_some());
    assert!(failure.to_string().starts_with("IK_TOO_FAR: "), "{failure}");
}

#[test]
fn too_near_target_is_infeasible() {
    let dir = Vec3::new(-0.4, 0.1, 1.0).normalized().unwrap();
    // |a − b| = 0,05: đích ở 0,02 gần hơn mức gập hết.
    let got = infeasible(&request(dir * 0.02, [0.0, 180.0]));
    assert_eq!(got.kind, InfeasibleKind::TooNear);
    assert!((got.shortfall - 0.03).abs() < 1e-12, "{}", got.shortfall);
    assert_eq!(got.required_flex_deg, 180.0);
    assert!((got.reach[0] - 0.05).abs() < 1e-12);
    assert_eq!(got.to_issue().code, codes::IK_TOO_NEAR);
    // Với hi = 150° miền khả thi bắt đầu ở d(150°); độ thiếu tính tới đó.
    let limited = infeasible(&request(dir * 0.02, [0.0, 150.0]));
    assert_eq!(limited.kind, InfeasibleKind::TooNear);
    assert!((limited.shortfall - (distance_for(150.0) - 0.02)).abs() < 1e-12);
    // Đúng tại |a − b| với hi = 180°: gập hết, vẫn giải được, không kẹp.
    let folded = solve_two_bone(&request(dir * 0.05, [0.0, 180.0]), None).unwrap();
    assert!((folded.flex_deg - 180.0).abs() < 1e-5 && folded.height < 1e-7);
    assert!(folded.length_error < 1e-14);
}

#[test]
fn zero_distance_is_singular_not_a_guess() {
    for target in [Vec3::ZERO, Vec3::new(1e-12, 0.0, 0.0), Vec3::new(0.0, 0.0, -1e-9)] {
        let got = infeasible(&request(target, [5.0, 150.0]));
        assert_eq!(got.kind, InfeasibleKind::Singular, "{target:?}");
        assert_eq!(got.direction, None);
        assert!((got.shortfall - (distance_for(150.0) - target.length())).abs() < 1e-12);
        assert!(got.shortfall > 0.0);
        assert_eq!(got.to_issue().code, codes::IK_SINGULAR);
    }
    // Hai đoạn bằng nhau và được gập hết: d = 0 không thiếu tầm, nhưng hướng vẫn không xác định.
    let mut req = request(Vec3::ZERO, [0.0, 180.0]);
    req.lengths = [0.3, 0.3];
    let got = infeasible(&req);
    assert_eq!((got.kind, got.shortfall), (InfeasibleKind::Singular, 0.0));
    assert_eq!(got.required_flex_deg, 180.0);
    // Ngay trên ngưỡng suy biến thì phân loại theo tầm với.
    let just = infeasible(&request(Vec3::new(2e-9, 0.0, 0.0), [5.0, 150.0]));
    assert_eq!(just.kind, InfeasibleKind::TooNear);
}

#[test]
fn joint_limits_reject_flex_outside_the_rig_range() {
    let dir = Vec3::new(0.2, 1.0, 0.1).normalized().unwrap();
    let limits = [5.0, 150.0];
    // Gập sâu quá hi.
    let deep = infeasible(&request(dir * distance_for(160.0), limits));
    assert_eq!(deep.kind, InfeasibleKind::JointLimit);
    assert!((deep.required_flex_deg - 160.0).abs() < 1e-9);
    assert!((deep.shortfall - (distance_for(150.0) - distance_for(160.0))).abs() < 1e-12);
    assert!(deep.shortfall > 0.0);
    assert_eq!(deep.flex_deg, limits);
    assert_eq!(deep.to_issue().code, codes::IK_JOINT_LIMIT);
    // Duỗi quá lo.
    let flat = infeasible(&request(dir * distance_for(2.0), limits));
    assert_eq!(flat.kind, InfeasibleKind::JointLimit);
    assert!((flat.required_flex_deg - 2.0).abs() < 1e-9);
    assert!((flat.shortfall - (distance_for(2.0) - distance_for(5.0))).abs() < 1e-12);
    // Đúng tại hai giới hạn và ở trong: giải được, góc báo ra là góc thật.
    for flex in [5.0, 5.001, 60.0, 149.999, 150.0] {
        let sol = solve_two_bone(&request(dir * distance_for(flex), limits), None).unwrap();
        assert!((sol.flex_deg - flex).abs() < 1e-9, "{flex}: {}", sol.flex_deg);
    }
    // Ngay ngoài giới hạn: không có dung sai che lỗi.
    for flex in [4.999, 150.001] {
        let got = infeasible(&request(dir * distance_for(flex), limits));
        assert_eq!(got.kind, InfeasibleKind::JointLimit, "{flex}");
    }
}

#[test]
fn invalid_input_is_reported_as_invalid_not_infeasible() {
    let good = request(Vec3::new(0.1, 0.3, -0.2), [5.0, 150.0]);
    let code = |req: &IkRequest, prev: Option<&BendState>| match solve_two_bone(req, prev) {
        Err(IkFailure::Invalid(issue)) => issue.code,
        other => panic!("phải là đầu vào sai, nhận {other:?}"),
    };
    let mut req = good.clone();
    req.target.x = f64::NAN;
    assert_eq!(code(&req, None), codes::NON_FINITE_NUMBER);
    let mut req = good.clone();
    req.lengths = [0.3, 0.0];
    assert_eq!(code(&req, None), codes::BAD_VALUE);
    let mut req = good.clone();
    req.flex_deg = [150.0, 5.0];
    assert_eq!(code(&req, None), codes::BAD_RANGE);
    let mut req = good.clone();
    req.flex_deg = [-5.0, 150.0];
    assert_eq!(code(&req, None), codes::BAD_RANGE);
    let mut req = good.clone();
    req.pole = Vec3::ZERO;
    assert_eq!(code(&req, None), codes::BAD_VECTOR);
    let state = solve_two_bone(&good, None).unwrap().state;
    let broken = BendState {
        normal: state.axis,
        ..state
    };
    assert_eq!(code(&good, Some(&broken)), codes::BAD_VECTOR);
}

#[test]
fn infeasible_result_has_a_stable_json_shape() {
    let got = infeasible(&request(Vec3::new(0.0, 2.0, 0.0), [5.0, 150.0]));
    let v = serde_json::to_value(&got).unwrap();
    assert_eq!(v["kind"], "TOO_FAR");
    assert_eq!(v["chain"], "arm_right");
    assert_eq!(v["constraint"], "test.target");
    assert_eq!(v["flexDeg"][1], 150.0);
    assert_eq!(v["requiredFlexDeg"], 0.0);
    assert!(v["shortfall"].as_f64().unwrap() > 1.4);
    assert_eq!(v["direction"][1], 1.0);
    let back: Infeasible = serde_json::from_value(v).unwrap();
    assert_eq!(back.kind, got.kind);
    let singular = infeasible(&request(Vec3::ZERO, [5.0, 150.0]));
    let v = serde_json::to_value(&singular).unwrap();
    assert_eq!(v["kind"], "SINGULAR");
    assert!(v.get("direction").is_none());
    for kind in [
        InfeasibleKind::TooFar,
        InfeasibleKind::TooNear,
        InfeasibleKind::Singular,
        InfeasibleKind::JointLimit,
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), kind.as_str());
        assert_eq!(validate::check_of(kind.code()), validate::checks::IK_REACH);
        assert!(codes::ALL.contains(&kind.code()));
    }
    for code in [codes::IK_POLE_DEGENERATE, codes::IK_BRANCH_HELD] {
        assert_eq!(validate::check_of(code), validate::checks::IK_REACH);
    }
    let state = solve_two_bone(&request(Vec3::new(0.1, 0.3, -0.2), [5.0, 150.0]), None)
        .unwrap()
        .state;
    let v = serde_json::to_value(state).unwrap();
    assert_eq!(v["branch"], "pole");
    assert_eq!(v["intended"], "pole");
    assert_eq!(v["transporting"], false);
    assert!(serde_json::from_value::<BendState>(v).is_ok());
}

// ---------------------------------------------------------------------------------------------
// Đối xứng và bất biến
// ---------------------------------------------------------------------------------------------

/// Gương qua mặt phẳng YZ cho mọi đầu vào thì nghiệm là ảnh gương: không có dấu trái/phải ngầm.
#[test]
fn mirrored_inputs_give_the_mirrored_solution() {
    let mut rng = Lcg(11);
    let mut solved = 0;
    for _ in 0..200 {
        let origin = rng.unit() * 0.5;
        let target = origin + rng.unit() * rng.range(0.02, 0.6);
        let pole = rng.unit();
        let rest = rng.unit();
        let right = IkRequest {
            rest_normal: Some(rest),
            ..IkRequest::new("r", LimbChain::ArmRight, origin, target, [A, B], [5.0, 150.0], pole)
        };
        let left = IkRequest {
            rest_normal: Some(mirror_v(rest)),
            ..IkRequest::new(
                "l",
                LimbChain::ArmLeft,
                mirror_v(origin),
                mirror_v(target),
                [A, B],
                [5.0, 150.0],
                mirror_v(pole),
            )
        };
        match (solve_two_bone(&right, None), solve_two_bone(&left, None)) {
            (Ok(r), Ok(l)) => {
                solved += 1;
                assert!(mirror_v(r.mid).distance(l.mid) < 1e-12);
                assert!(mirror_v(r.normal).distance(l.normal) < 1e-12);
                // Trục bản lề là giả vector: ảnh gương đổi dấu.
                assert!((-mirror_v(r.hinge)).distance(l.hinge) < 1e-12);
                assert_eq!(r.flex_deg, l.flex_deg);
                assert_eq!((r.plane, r.state.branch), (l.plane, l.state.branch));
            }
            (Err(IkFailure::Infeasible(r)), Err(IkFailure::Infeasible(l))) => {
                assert_eq!((r.kind, r.shortfall), (l.kind, l.shortfall));
                assert_eq!(r.required_flex_deg, l.required_flex_deg);
            }
            other => panic!("hai bên phải cùng loại kết quả: {other:?}"),
        }
    }
    assert!(solved > 80, "chỉ giải được {solved}");
}

/// Trên rig đối xứng: tay/chân trái với đích gương cho quaternion cục bộ gương và FK gương.
#[test]
fn left_and_right_limbs_of_a_symmetric_rig_mirror_each_other() {
    for elbow_rest in [0.0, 18.0] {
        let c = biped(elbow_rest);
        let root_r = stage_root();
        let root_l = mirror_t(&root_r);
        let pose_r = torso_pose();
        let pose_l: Pose = pose_r.iter().map(|(k, q)| (k.clone(), mirror_q(*q))).collect();
        let mut rng = Lcg(23);
        for (chain_r, chain_l) in [
            (LimbChain::ArmRight, LimbChain::ArmLeft),
            (LimbChain::LegRight, LimbChain::LegLeft),
        ] {
            let (rig_r, rig_l) = (
                LimbRig::from_character(&c, chain_r).unwrap(),
                LimbRig::from_character(&c, chain_l).unwrap(),
            );
            assert!(mirror_v(rig_r.pole).distance(rig_l.pole) < 1e-15);
            assert!(mirror_v(rig_r.rest_normal).distance(rig_l.rest_normal) < 1e-12);
            // Trục bản lề cục bộ: ảnh gương của giả vector, tức cùng trục X, đổi dấu Y và Z.
            let want = Vec3::new(rig_r.hinge_mid.x, -rig_r.hinge_mid.y, -rig_r.hinge_mid.z);
            assert!(want.distance(rig_l.hinge_mid) < 1e-12);
            let base_r = LimbBase::of(&c, &rig_r, &root_r, &pose_r).unwrap();
            let base_l = LimbBase::of(&c, &rig_l, &root_l, &pose_l).unwrap();
            assert!(mirror_v(base_r.origin(&rig_r)).distance(base_l.origin(&rig_l)) < 1e-12);
            let (mut state_r, mut state_l) = (None, None);
            for step in 0..40 {
                let reach = rng.range(rig_r.lengths[0] * 0.5, rig_r.lengths[0] + rig_r.lengths[1]);
                let target = base_r.origin(&rig_r) + rng.unit() * reach * 0.98;
                let wanted = rng.quat(180.0);
                let mut goal_r = LimbGoal::position("r", target);
                let mut goal_l = LimbGoal::position("l", mirror_v(target));
                if step % 2 == 1 {
                    goal_r.rotation = Some(wanted);
                    goal_l.rotation = Some(mirror_q(wanted));
                }
                let r = solve_limb(&rig_r, &base_r, &goal_r, state_r.as_ref());
                let l = solve_limb(&rig_l, &base_l, &goal_l, state_l.as_ref());
                let (r, l) = match (r, l) {
                    (Ok(r), Ok(l)) => (r, l),
                    (Err(IkFailure::Infeasible(r)), Err(IkFailure::Infeasible(l))) => {
                        assert_eq!(r.kind, l.kind);
                        continue;
                    }
                    other => panic!("hai bên phải cùng loại kết quả: {other:?}"),
                };
                state_r = Some(r.ik.state);
                state_l = Some(l.ik.state);
                assert!(mirror_state(&r.ik.state).axis.distance(l.ik.state.axis) < 1e-12);
                assert!(mirror_state(&r.ik.state).normal.distance(l.ik.state.normal) < 1e-9);
                assert!(mirror_v(r.ik.mid).distance(l.ik.mid) < 1e-9);
                assert!((r.ik.flex_deg - l.ik.flex_deg).abs() < 1e-9);
                assert!(mirror_q(r.root_local).angle_to(l.root_local) < 1e-9);
                assert!(mirror_q(r.mid_local).angle_to(l.mid_local) < 1e-9);
                match (r.end_local, l.end_local) {
                    (Some(a), Some(b)) => assert!(mirror_q(a).angle_to(b) < 1e-9),
                    (None, None) => {}
                    other => panic!("{other:?}"),
                }
                // Xoắn là góc quanh một trục thật nên ảnh gương đổi dấu.
                if let (Some(a), Some(b)) = (r.twist_deg, l.twist_deg) {
                    assert!((a + b).abs() < 1e-6 || (a.abs() - 180.0).abs() < 1e-6, "{a} {b}");
                }
                let (mut pr, mut pl) = (pose_r.clone(), pose_l.clone());
                r.apply_to(&rig_r, &mut pr);
                l.apply_to(&rig_l, &mut pl);
                let fk_r = solve_fk(&c, &root_r, &pr).unwrap();
                let fk_l = solve_fk(&c, &root_l, &pl).unwrap();
                for (jr, jl) in rig_r.joints.iter().zip(&rig_l.joints) {
                    let (a, b) = (fk_r.position(jr).unwrap(), fk_l.position(jl).unwrap());
                    assert!(mirror_v(a).distance(b) < 1e-9, "{jr}");
                }
            }
        }
    }
}

/// Áp một biến đổi cứng cho S, G, pole (và trạng thái khung trước): nghiệm biến đổi theo, kể cả
/// khi chuỗi tick đi qua vùng pole suy biến.
#[test]
fn rigid_transform_of_the_inputs_transforms_the_solution() {
    let moves = [
        Transform::new(Vec3::new(1.5, -2.0, 0.7), rot(Vec3::new(1.0, 2.0, 3.0), 77.0)),
        Transform::new(Vec3::new(-30.0, 4.0, 2.0), rot(Vec3::Z, 180.0)),
        Transform::new(Vec3::ZERO, rot(Vec3::new(-1.0, 0.2, 0.1), -143.0)),
    ];
    let pole = req_pole().normalized().unwrap();
    for t in &moves {
        for miss_deg in [0.0, 4.0, 30.0] {
            let (mut state_a, mut state_b): (Option<BendState>, Option<BendState>) = (None, None);
            for step in -60..=60 {
                // Bước 0,47° để không mẫu nào rơi đúng vào ngưỡng vào/ra (ở đúng ngưỡng, sai số
                // làm tròn của phép xoay có thể đưa hai bài toán về hai phía).
                let dir = sweep_direction(pole, miss_deg, step as f64 * 0.47);
                let target = dir * 0.42;
                let a = IkRequest {
                    rest_normal: Some(Vec3::X),
                    ..request(target, [5.0, 150.0])
                };
                let b = IkRequest {
                    origin: t.apply_point(a.origin),
                    target: t.apply_point(a.target),
                    pole: t.apply_vector(a.pole),
                    rest_normal: Some(t.apply_vector(Vec3::X)),
                    ..a.clone()
                };
                let sa = solve_two_bone(&a, state_a.as_ref()).unwrap();
                let sb = solve_two_bone(&b, state_b.as_ref()).unwrap();
                assert!(t.apply_point(sa.mid).distance(sb.mid) < 1e-9, "bước {step}");
                assert!(t.apply_vector(sa.normal).distance(sb.normal) < 1e-9);
                assert!(t.apply_vector(sa.hinge).distance(sb.hinge) < 1e-9);
                assert!((sa.flex_deg - sb.flex_deg).abs() < 1e-9);
                assert!((sa.pole_angle_deg - sb.pole_angle_deg).abs() < 1e-9);
                assert_eq!((sa.plane, sa.state.branch), (sb.plane, sb.state.branch));
                assert_eq!(sa.state.transporting, sb.state.transporting);
                // Trạng thái xoay theo đúng bằng trạng thái của bài toán đã xoay.
                let turned = sa.state.rotated(t.rotation);
                assert!(turned.normal.distance(sb.state.normal) < 1e-9);
                state_a = Some(sa.state);
                state_b = Some(sb.state);
            }
        }
    }
}

/// Trên rig: dời cả sân khấu (gốc nhân vật và đích) thì quaternion cục bộ không đổi.
#[test]
fn moving_the_whole_stage_leaves_local_rotations_unchanged() {
    let c = biped(18.0);
    let pose = torso_pose();
    let stage = Transform::new(Vec3::new(4.0, -7.0, 1.0), rot(Vec3::new(0.3, -1.0, 0.5), 131.0));
    let mut rng = Lcg(5);
    for chain in [LimbChain::ArmLeft, LimbChain::LegRight] {
        let rig = LimbRig::from_character(&c, chain).unwrap();
        let root_a = stage_root();
        let root_b = stage.compose(&root_a);
        let base_a = LimbBase::of(&c, &rig, &root_a, &pose).unwrap();
        let base_b = LimbBase::of(&c, &rig, &root_b, &pose).unwrap();
        for _ in 0..40 {
            let end = Transform::new(
                base_a.origin(&rig) + rng.unit() * rng.range(0.25, 0.5),
                rng.quat(180.0),
            );
            let a = solve_limb(&rig, &base_a, &LimbGoal::pose("g", &end), None).unwrap();
            let b = solve_limb(&rig, &base_b, &LimbGoal::pose("g", &stage.compose(&end)), None)
                .unwrap();
            assert!(a.root_local.angle_to(b.root_local) < 1e-9);
            assert!(a.mid_local.angle_to(b.mid_local) < 1e-9);
            assert!(a.end_local.unwrap().angle_to(b.end_local.unwrap()) < 1e-9);
            assert!((a.ik.flex_deg - b.ik.flex_deg).abs() < 1e-9);
            assert!(stage.apply_point(a.ik.mid).distance(b.ik.mid) < 1e-9);
        }
    }
}

/// Bộ giải không nhận camera: cùng một nghiệm chiếu qua hai máy cho dấu gập trên màn hình NGƯỢC
/// nhau, trong khi góc gập trong hệ khớp vẫn dương. Chỉ kết luận gập ngược trong hệ khớp.
#[test]
fn screen_bend_sign_depends_on_the_camera_but_the_solution_does_not() {
    let c = transfer();
    let world = build_world(&c, &DiagramMap::declared()).unwrap();
    let role = &LAB_ROLES[0];
    let ch = world.character(role.actor).unwrap();
    let rig = LimbRig::from_character(ch, role.chain()).unwrap();
    let root = world.take.actor(role.actor).unwrap().root[0].transform;
    let base = LimbBase::of(ch, &rig, &root, &Pose::new()).unwrap();
    let camera = |eye: Vec3| HybridCamera {
        id: "cam".into(),
        version: 1,
        image: ImageSize {
            width: 1920,
            height: 1080,
        },
        projection: Projection::Orthographic {
            height: 2.0,
            near: 0.1,
            far: 20.0,
        },
        keys: vec![TransformKey {
            tick: Tick(0),
            transform: Transform::look_at(eye, Vec3::new(0.0, 0.0, 0.4), Vec3::Z).unwrap(),
            interp: Interp::Hold,
        }],
    };
    let cameras = [
        camera(Vec3::new(0.0, -5.0, 0.4)),
        camera(Vec3::new(0.0, 5.0, 0.4)),
        camera(Vec3::new(3.0, -4.0, 2.5)),
    ];
    for frame in [0, 36, 47] {
        let target = world.hand_target(role.actor, frame).unwrap();
        let goal = LimbGoal::position("grip.A", target);
        let sol = solve_limb(&rig, &base, &goal, None).unwrap();
        let signs: Vec<f64> = cameras
            .iter()
            .map(|cam| {
                let pose = cam.at(Tick(0)).unwrap();
                let px = |p: Vec3| pose.project(p).unwrap().px;
                let (s, e, g) = (px(sol.ik.origin), px(sol.ik.mid), px(sol.ik.end));
                ((g[0] - s[0]) * (e[1] - s[1]) - (g[1] - s[1]) * (e[0] - s[0])).signum()
            })
            .collect();
        assert_eq!(signs[0], -signs[1], "khung {frame}: {signs:?}");
        // Máy ba phần tư đứng cùng phía với máy thứ nhất nên thấy cùng dấu.
        assert_eq!(signs[0], signs[2], "khung {frame}: {signs:?}");
        // Trong hệ khớp: khuỷu gập dương quanh trục bản lề của rig, bất kể máy nào đang nhìn.
        let hinge = rot(rig.hinge_mid, sol.ik.flex_deg - rig.rest_flex_deg);
        assert!(sol.mid_local.angle_to(hinge) < 1e-9);
        assert!(sol.ik.flex_deg > 0.0);
        // Giải lại sau khi "đổi máy" cho đúng cùng một kết quả.
        assert_eq!(solve_limb(&rig, &base, &goal, None).unwrap(), sol);
    }
}

// ---------------------------------------------------------------------------------------------
// Mặt phẳng gập liên tục
// ---------------------------------------------------------------------------------------------

/// Đường quét của hướng `u`: một cung đi ngang qua hướng pole, gần nhất cách nó `miss_deg`;
/// góc giữa `u` và pole thỏa `cos θ = cos(miss)·cos(along)`.
fn sweep_direction(pole: Vec3, miss_deg: f64, along_deg: f64) -> Vec3 {
    let side = pole.cross(Vec3::X).normalized().unwrap();
    let across = pole.cross(side);
    rot(across, along_deg).rotate(rot(side, miss_deg).rotate(pole))
}

struct Sweep {
    max_normal_step_deg: f64,
    max_mid_step: f64,
    sources: Vec<PlaneSource>,
    last: IkSolution,
    held_frames: usize,
}

fn run_sweep(miss_deg: f64, distance: f64, stateful: bool, step_deg: f64) -> Sweep {
    let pole = req_pole().normalized().unwrap();
    let mut state: Option<BendState> = None;
    let mut prev: Option<IkSolution> = None;
    let mut out = Sweep {
        max_normal_step_deg: 0.0,
        max_mid_step: 0.0,
        sources: Vec::new(),
        last: solve_two_bone(&request(Vec3::new(0.1, 0.3, -0.2), [0.0, 150.0]), None).unwrap(),
        held_frames: 0,
    };
    let steps = (40.0 / step_deg).round() as i64;
    for i in -steps..=steps {
        let dir = sweep_direction(pole, miss_deg, i as f64 * step_deg);
        let req = request(dir * distance, [0.0, 150.0]);
        let sol = match solve_two_bone(&req, state.as_ref().filter(|_| stateful)) {
            Ok(sol) => sol,
            // Không trạng thái và pole đúng song song trục: không có nghiệm để so.
            Err(IkFailure::Infeasible(i)) if !stateful => {
                assert_eq!(i.kind, InfeasibleKind::Singular);
                continue;
            }
            Err(e) => panic!("bước {i}: {e:?}"),
        };
        assert!(sol.length_error < 1e-14);
        assert!(sol.normal.dot(sol.axis).abs() < 1e-12 && sol.normal.is_unit(1e-12));
        if let Some(p) = &prev {
            out.max_normal_step_deg = out
                .max_normal_step_deg
                .max(angle_deg(p.normal, sol.normal));
            out.max_mid_step = out.max_mid_step.max(p.mid.distance(sol.mid));
        }
        out.sources.push(sol.plane);
        out.held_frames += sol.state.is_held() as usize;
        state = Some(sol.state);
        prev = Some(sol.clone());
        out.last = sol;
    }
    out
}

/// Đích quét qua vùng pole suy biến: mặt phẳng gập không lật, khuỷu không nhảy.
#[test]
fn bend_plane_stays_continuous_when_the_target_sweeps_through_the_pole() {
    let step = 0.25;
    // Mỗi bước trục chi quay 0,25°; khuỷu ở h ≈ 0,19 m nên quãng nhảy "tự nhiên" cỡ 1–2 mm.
    // Đo được (bước 0,25°): n quay nhiều nhất 2,50° mỗi bước, tại độ lệch 7,5° — ngay trên mức
    // mà nhánh gần nhất còn là nhánh pole; khuỷu dời nhiều nhất 6,8 mm mỗi bước.
    let mut misses: Vec<f64> = (0..20).map(|i| i as f64 * 0.5).collect();
    misses.extend([9.9, 10.1, 12.0, 15.0, 30.0]);
    for miss in misses {
        let run = run_sweep(miss, 0.42, true, step);
        assert!(
            run.max_normal_step_deg < 3.0,
            "lệch {miss}°: n quay tối đa {}° mỗi bước",
            run.max_normal_step_deg
        );
        assert!(
            run.max_mid_step < 0.008,
            "lệch {miss}°: khuỷu nhảy {} m",
            run.max_mid_step
        );
        let entered = run.sources.contains(&PlaneSource::Transported);
        assert_eq!(entered, miss < POLE_ENTER_DEG, "lệch {miss}°");
        // Đầu và cuối đường quét ở xa pole: lại bám pole.
        assert_eq!(run.sources.first(), Some(&PlaneSource::Pole));
        assert_eq!(run.sources.last(), Some(&PlaneSource::Pole));
        assert!(!run.last.state.transporting);
    }
    // Không có trạng thái khung trước (chỉ bám pole): đi xuyên qua pole làm n lật gần 180°.
    let stateless = run_sweep(0.0, 0.42, false, step);
    assert!(stateless.max_normal_step_deg > 170.0, "{}", stateless.max_normal_step_deg);
    assert!(stateless.max_mid_step > 0.3);
    let near = run_sweep(0.5, 0.42, false, step);
    assert!(near.max_normal_step_deg > 20.0, "{}", near.max_normal_step_deg);

    // Sát thẳng (h rất nhỏ) vẫn cùng luật: n liên tục dù khuỷu gần như nằm trên trục.
    for miss in [0.0, 3.0, 8.0] {
        let run = run_sweep(miss, A + B - 1e-9, true, step);
        assert!(run.max_normal_step_deg < 3.0, "{}", run.max_normal_step_deg);
    }
}

/// Sau khi trục đi xuyên qua pole, khuỷu ở lại nhánh ngược và được báo; chỉ mốc mới cho nhảy về.
#[test]
fn branch_only_switches_with_a_mark() {
    let through = run_sweep(0.0, 0.42, true, 0.25);
    assert_eq!(through.last.state.branch, Branch::Anti);
    assert!(through.last.state.is_held() && through.held_frames > 0);
    assert_eq!(through.last.plane, PlaneSource::Pole);
    let pole = req_pole().normalized().unwrap();
    assert!(through.last.normal.dot(pole) < 0.0);
    assert_eq!(codes_of(&through.last.diagnostics()), vec![codes::IK_BRANCH_HELD]);
    assert_eq!(through.last.diagnostics()[0].severity, crate::issue::Severity::Review);

    // Lệch xa hơn nửa đường (quay dưới 90° là về được pole): không đổi nhánh, không báo.
    let wide = run_sweep(8.0, 0.42, true, 0.25);
    assert_eq!((wide.last.state.branch, wide.held_frames), (Branch::Pole, 0));
    assert!(wide.last.diagnostics().is_empty());

    // Tick kế tiếp không có mốc: vẫn giữ nhánh ngược, liên tục.
    let dir = sweep_direction(pole, 0.0, 40.25);
    let req = request(dir * 0.42, [0.0, 150.0]);
    let kept = solve_two_bone(&req, Some(&through.last.state)).unwrap();
    assert_eq!(kept.state.branch, Branch::Anti);
    assert!(angle_deg(kept.normal, through.last.normal) < 1.0);
    // Có mốc cho phép: gieo lại theo pole (được phép nhảy), hết bị giữ.
    let marked = IkRequest {
        branch_mark: Some(Branch::Pole),
        ..req.clone()
    };
    let switched = solve_two_bone(&marked, Some(&through.last.state)).unwrap();
    assert_eq!(switched.state.branch, Branch::Pole);
    assert!(!switched.state.is_held() && switched.normal.dot(pole) > 0.0);
    assert!(angle_deg(switched.normal, kept.normal) > 170.0);
    assert!(switched.diagnostics().is_empty());
    // Mốc chọn nhánh ngược một cách chủ ý: không còn là "bị giữ".
    let anti = IkRequest {
        branch_mark: Some(Branch::Anti),
        ..req
    };
    let chosen = solve_two_bone(&anti, None).unwrap();
    assert_eq!((chosen.state.branch, chosen.state.intended), (Branch::Anti, Branch::Anti));
    assert!(chosen.normal.dot(pole) < 0.0 && chosen.diagnostics().is_empty());
    assert!(chosen.mid.distance(kept.mid) < 1e-9);
}

/// Ngưỡng vào và ra khác nhau: pole dao động giữa hai ngưỡng không làm đổi chế độ.
#[test]
fn enter_and_exit_thresholds_differ_so_the_plane_does_not_flicker() {
    assert!(POLE_ENTER_DEG + 5.0 <= POLE_EXIT_DEG);
    let pole = req_pole().normalized().unwrap();
    let side = pole.cross(Vec3::X).normalized().unwrap();
    let at = |pole_angle: f64| request(rot(side, pole_angle).rotate(pole) * 0.42, [0.0, 150.0]);
    let (lo, hi) = (POLE_ENTER_DEG, POLE_EXIT_DEG);
    let wobble = [lo + 2.0, hi - 2.0, lo + 1.0, hi - 1.0, lo + 2.5, hi - 3.0, lo + 0.5, hi - 0.5];

    // Chưa từng vào vùng suy biến: dao động trong dải vẫn bám pole.
    let mut state = solve_two_bone(&at(hi + 10.0), None).unwrap().state;
    for angle in wobble {
        let sol = solve_two_bone(&at(angle), Some(&state)).unwrap();
        assert!((sol.pole_angle_deg - angle).abs() < 1e-9);
        assert_eq!((sol.plane, sol.state.transporting), (PlaneSource::Pole, false));
        state = sol.state;
    }
    // Đã vào (xuống dưới ngưỡng vào): dao động trong dải vẫn ở chế độ vận chuyển.
    let inside = solve_two_bone(&at(lo - 1.0), Some(&state)).unwrap();
    assert_eq!((inside.plane, inside.state.transporting), (PlaneSource::Transported, true));
    assert_eq!(codes_of(&inside.diagnostics()), vec![codes::IK_POLE_DEGENERATE]);
    assert_eq!(inside.diagnostics()[0].severity, crate::issue::Severity::Note);
    let mut state = inside.state;
    for angle in wobble {
        let sol = solve_two_bone(&at(angle), Some(&state)).unwrap();
        assert!(sol.state.transporting, "góc {angle}");
        assert_eq!(sol.plane, PlaneSource::Blended, "góc {angle}");
        // Trên kinh tuyến qua pole, n vận chuyển đã trùng hướng pole: n chỉ quay cùng trục chi.
        let moved = (angle - state.pole_angle_deg).abs();
        assert!(angle_deg(sol.normal, state.normal) <= moved + 1e-9, "góc {angle}");
        state = sol.state;
    }
    // Chỉ khi vượt ngưỡng ra mới bám pole trở lại.
    let out = solve_two_bone(&at(hi + 0.5), Some(&state)).unwrap();
    assert_eq!((out.plane, out.state.transporting), (PlaneSource::Pole, false));
}

/// Trong dải trộn: giữ yên thì mặt phẳng gập không trôi, và lấy mẫu dày hay thưa cho cùng kết quả.
#[test]
fn holding_still_does_not_drift_and_sampling_density_does_not_matter() {
    let pole = req_pole().normalized().unwrap();
    let at = |along: f64| request(sweep_direction(pole, 8.0, along) * 0.42, [0.0, 150.0]);
    let run_to = |stop: f64, step: f64| {
        let mut state: Option<BendState> = None;
        let mut last = None;
        for i in 0..=((stop + 40.0) / step).round() as i64 {
            let sol = solve_two_bone(&at(-40.0 + i as f64 * step), state.as_ref()).unwrap();
            state = Some(sol.state);
            last = Some(sol);
        }
        last.unwrap()
    };
    // Dừng ở giữa dải, khi n còn đang trên đường về pole.
    let coarse = run_to(14.0, 0.5);
    let fine = run_to(14.0, 0.05);
    assert_eq!((coarse.plane, fine.plane), (PlaneSource::Blended, PlaneSource::Blended));
    assert!(coarse.pole_angle_deg > POLE_ENTER_DEG + 3.0);
    assert!(coarse.pole_angle_deg < POLE_EXIT_DEG - 3.0);
    let toward = (pole - coarse.axis * pole.dot(coarse.axis)).normalized().unwrap();
    let open = angle_deg(coarse.normal, toward);
    assert!(open > 10.0, "phần lệch còn lại {open}°");
    let apart = angle_deg(coarse.normal, fine.normal);
    // Phần lệch giữa hai mật độ chỉ đến từ việc mẫu đầu tiên trong vùng suy biến rơi ở đâu.
    assert!(apart < 2.0, "mẫu thưa và mẫu dày lệch nhau {apart}°");
    let finer = run_to(14.0, 0.025);
    assert!(angle_deg(fine.normal, finer.normal) < 0.2);
    // Giữ nguyên đích 200 tick: n không nhúc nhích.
    let mut state = coarse.state;
    for _ in 0..200 {
        let sol = solve_two_bone(&at(14.0), Some(&state)).unwrap();
        assert_eq!(sol.plane, PlaneSource::Blended);
        state = sol.state;
    }
    assert!(angle_deg(state.normal, coarse.normal) < 1e-9);
    assert!(state.axis.distance(coarse.axis) < 1e-12);
}

#[test]
fn rest_direction_is_the_fallback_when_there_is_no_previous_frame() {
    let pole = req_pole().normalized().unwrap();
    let side = pole.cross(Vec3::X).normalized().unwrap();
    let dir = rot(side, 2.0).rotate(pole);
    let rest = Vec3::new(0.3, -1.0, 0.2);
    let with_rest = IkRequest {
        rest_normal: Some(rest),
        ..request(dir * 0.42, [0.0, 150.0])
    };
    let sol = solve_two_bone(&with_rest, None).unwrap();
    assert_eq!(sol.plane, PlaneSource::RestFallback);
    let want = (rest - dir * rest.dot(dir)).normalized().unwrap();
    assert!(sol.normal.distance(want) < 1e-12);
    assert!(sol.state.transporting && sol.length_error < 1e-14);
    assert_eq!(codes_of(&sol.diagnostics()), vec![codes::IK_POLE_DEGENERATE]);
    // Pole đúng song song trục: hướng nghỉ vẫn cho nghiệm.
    let exact = IkRequest {
        target: pole * 0.42,
        ..with_rest.clone()
    };
    assert_eq!(solve_two_bone(&exact, None).unwrap().plane, PlaneSource::RestFallback);
    // Không có hướng nghỉ, pole lệch 2°: pole vẫn xác định nên được dùng.
    let no_rest = request(dir * 0.42, [0.0, 150.0]);
    assert_eq!(solve_two_bone(&no_rest, None).unwrap().plane, PlaneSource::Pole);
    // Không nguồn nào xác định được mặt phẳng gập: SINGULAR, không thiếu tầm, không đoán.
    for rest_normal in [None, Some(pole * 3.0)] {
        let blind = IkRequest {
            rest_normal,
            ..request(pole * 0.42, [0.0, 150.0])
        };
        let got = infeasible(&blind);
        assert_eq!((got.kind, got.shortfall), (InfeasibleKind::Singular, 0.0));
        assert!(got.direction.is_some() && got.required_flex_deg > 0.0);
    }
    // Có khung trước thì cùng đích đó giải được nhờ vận chuyển.
    let before = solve_two_bone(&request(dir * 0.42, [0.0, 150.0]), None).unwrap();
    let carried = solve_two_bone(&request(pole * 0.42, [0.0, 150.0]), Some(&before.state)).unwrap();
    assert_eq!(carried.plane, PlaneSource::Transported);
    assert!(angle_deg(carried.normal, before.normal) < 3.0);
}

#[test]
fn the_same_tick_sequence_gives_bit_identical_results() {
    let run = || {
        let pole = req_pole().normalized().unwrap();
        let mut state = None;
        let mut out = Vec::new();
        for i in -80..=80 {
            let dir = sweep_direction(pole, 2.0, i as f64 * 0.5);
            let sol = solve_two_bone(&request(dir * 0.4, [0.0, 150.0]), state.as_ref()).unwrap();
            state = Some(sol.state);
            out.push(sol);
        }
        out
    };
    assert_eq!(run(), run());
}

// ---------------------------------------------------------------------------------------------
// Rig: quaternion cục bộ và FK(IK)
// ---------------------------------------------------------------------------------------------

#[test]
fn limb_rig_reads_bend_axes_from_the_rest_pose() {
    let world = build_world(&transfer(), &DiagramMap::declared()).unwrap();
    for role in &LAB_ROLES {
        let ch = world.character(role.actor).unwrap();
        let rig = LimbRig::from_character(ch, role.chain()).unwrap();
        // Tay nghỉ buông xuống, pole ra sau: khuỷu gập dương quanh +X cục bộ ở CẢ hai bên.
        assert!(rig.hinge_mid.distance(Vec3::X) < 1e-12, "{:?}", rig.hinge_mid);
        assert!(rig.hinge_root.distance(Vec3::X) < 1e-12);
        assert!(rig.rest_normal.distance(-Vec3::Y) < 1e-12);
        assert_eq!(rig.rest_flex_deg, 0.0);
        assert!(rig.declared_hinge_deviation_deg.unwrap() < 1e-9);
        assert_eq!(rig.lengths, rig.declared_lengths);
        assert_eq!(rig.flex_deg, [5.0, 150.0]);
    }
    let c = biped(0.0);
    for side in [BodySide::Left, BodySide::Right] {
        // Chân nghỉ thẳng, pole ra trước: gối gập dương quanh −X cục bộ (ngược khuỷu).
        let leg = LimbRig::from_character(&c, leg_chain(side)).unwrap();
        assert!(leg.hinge_mid.dot(-Vec3::X) > 0.99, "{:?}", leg.hinge_mid);
        assert_eq!(leg.joints[1], sided(side, "knee"));
        assert_eq!(leg.declared_hinge_deviation_deg, None);
    }
    // Khuỷu nghỉ đang gập 18°: trục bản lề lấy từ mặt phẳng nghỉ.
    let bent = LimbRig::from_character(&biped(18.0), LimbChain::ArmRight).unwrap();
    assert!((bent.rest_flex_deg - 18.0).abs() < 1e-9);
    assert!(bent.hinge_mid.distance(Vec3::X) < 1e-9, "{:?}", bent.hinge_mid);
    assert!(bent.declared_hinge_deviation_deg.unwrap() < 1e-6);

    let fail = |edit: &dyn Fn(&mut Character), chain: LimbChain| {
        let mut c = biped(18.0);
        edit(&mut c);
        LimbRig::from_character(&c, chain).unwrap_err().code
    };
    let arm = LimbChain::ArmRight;
    assert_eq!(fail(&|c| c.limbs.clear(), arm), codes::BAD_REFERENCE);
    assert_eq!(fail(&|c| c.limbs[0].joints[1] = "khong.co".into(), arm), codes::BAD_REFERENCE);
    assert_eq!(fail(&|c| c.limbs[0].joints[2] = "hand.R".into(), arm), codes::LIMB_CHAIN);
    assert_eq!(fail(&|c| c.limbs[0].flex_deg = [10.0, 190.0], arm), codes::BAD_RANGE);
    assert_eq!(fail(&|c| c.limbs[0].pole = Vec3::ZERO, arm), codes::BAD_VECTOR);
    // Khuỷu nghỉ gập ra trước mà pole lại chỉ ra trước: rig tự mâu thuẫn về phía gập.
    assert_eq!(fail(&|c| c.limbs[0].pole = Vec3::new(0.0, 0.6, 0.8), arm), codes::BEND_SIDE);
    // Chân nghỉ thẳng mà pole song song trục chân: không có mặt phẳng gập nghỉ.
    assert_eq!(fail(&|c| c.limbs[1].pole = -Vec3::Z, LimbChain::LegRight), codes::BAD_VECTOR);
    let zero = |c: &mut Character| {
        let knee = c.bones.iter_mut().find(|b| b.id == "knee.R").unwrap();
        knee.rest.translation = Vec3::ZERO;
    };
    assert_eq!(fail(&zero, LimbChain::LegRight), codes::BAD_VALUE);
}

/// Chiều dài xương sau FK(IK) sai dưới 1e-9 m và FK tái tạo đúng khuỷu, đầu mút.
#[test]
fn fk_of_the_ik_solution_reproduces_the_target() {
    let mut worst = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut length_errors = Vec::new();
    let mut solved = 0;
    for elbow_rest in [0.0, 18.0] {
        let c = biped(elbow_rest);
        let root = stage_root();
        let mut rng = Lcg(42);
        for chain in [
            LimbChain::ArmLeft,
            LimbChain::ArmRight,
            LimbChain::LegLeft,
            LimbChain::LegRight,
        ] {
            let rig = LimbRig::from_character(&c, chain).unwrap();
            let mut state = None;
            for sample in 0..150 {
                let mut pose = torso_pose();
                pose.insert("hips".into(), rng.quat(40.0));
                pose.insert("chest".into(), rng.quat(40.0));
                let base = LimbBase::of(&c, &rig, &root, &pose).unwrap();
                let origin = base.origin(&rig);
                let (a, b) = (rig.lengths[0], rig.lengths[1]);
                // Gồm cả đích ngoài tầm: kết quả Ok nào cũng phải tái tạo được.
                let target = origin + rng.unit() * rng.range(0.0, (a + b) * 1.05);
                let goal = LimbGoal::position("g", target);
                let sol = match solve_limb(&rig, &base, &goal, state.as_ref()) {
                    Ok(sol) => sol,
                    Err(IkFailure::Infeasible(_)) => continue,
                    Err(e) => panic!("{e:?}"),
                };
                state = Some(sol.ik.state);
                solved += 1;
                assert_eq!(sol.ik.end, target);
                assert!(sol.end_local.is_none() && sol.twist_deg.is_none());
                // Không có hướng đích: khớp giữa là bản lề thuần quanh trục của rig.
                let hinge = rot(rig.hinge_mid, sol.ik.flex_deg - rig.rest_flex_deg);
                assert!(sol.mid_local.angle_to(hinge) < 1e-9);
                sol.apply_to(&rig, &mut pose);
                let fk = solve_fk(&c, &root, &pose).unwrap();
                let [j0, j1, j2] = &rig.joints;
                let (s, e, g) = (
                    fk.position(j0).unwrap(),
                    fk.position(j1).unwrap(),
                    fk.position(j2).unwrap(),
                );
                let lengths = measure_bone_lengths(&c, &fk.positions());
                worst.0 = worst.0.max(g.distance(target));
                worst.1 = worst.1.max(e.distance(sol.ik.mid));
                worst.2 = worst.2.max(lengths.max_abs);
                length_errors.push((
                    lengths.max_abs,
                    format!("khuỷu nghỉ {elbow_rest}° {} mẫu {sample}", chain_name(chain)),
                ));
                assert!(s.distance(origin) < 1e-12);
                assert!(e.distance(sol.ik.mid) < 1e-9 && g.distance(target) < 1e-9);
                assert!(lengths.max_abs < 1e-9, "{lengths:?}");
                assert!((e.distance(s) - a).abs() < 1e-9 && (g.distance(e) - b).abs() < 1e-9);
                assert!(sol.residual.position < 1e-9 && sol.residual.mid_position < 1e-9);
                assert!(sol.residual.length < 1e-9 && sol.residual.orientation_deg.is_none());
                assert!(sol.ik.flex_deg >= rig.flex_deg[0] && sol.ik.flex_deg <= rig.flex_deg[1]);
            }
        }
    }
    assert!(solved > 600, "chỉ giải được {solved}");
    assert!(worst.0 < 1e-12 && worst.1 < 1e-12 && worst.2 < 1e-12, "{worst:?}");
    let stats = error_stats(&length_errors);
    assert_eq!(stats.count, solved);
    eprintln!(
        "E03 FK(IK) {} mẫu: chiều dài xương max={:e} m p95={:e} m tệ nhất={}",
        stats.count, stats.max, stats.p95, stats.worst
    );
}

/// Đích có hướng: đầu mút đạt đúng hướng, và phần xoắn quanh cẳng tay được chia theo `twist_share`.
#[test]
fn end_orientation_is_reached_and_forearm_twist_is_shared() {
    let c = biped(18.0);
    let root = stage_root();
    let pose = torso_pose();
    let rig = LimbRig::from_character(&c, LimbChain::ArmRight).unwrap();
    let base = LimbBase::of(&c, &rig, &root, &pose).unwrap();
    let wrist = c.bone("wrist.R").unwrap();
    let axis = wrist
        .rest
        .rotation
        .inverse()
        .rotate(wrist.rest.translation)
        .normalized()
        .unwrap();
    let across = axis.cross(Vec3::new(0.3, 1.0, 0.2)).normalized().unwrap();
    let mut rng = Lcg(99);
    for _ in 0..60 {
        let target = base.origin(&rig) + rng.unit() * rng.range(0.2, 0.5);
        let plain = solve_limb(&rig, &base, &LimbGoal::position("g", target), None).unwrap();
        // Hệ cổ tay khi khớp giữa chỉ gập bản lề và cổ tay ở tư thế nghỉ.
        let mut bare = pose.clone();
        plain.apply_to(&rig, &mut bare);
        let neutral = solve_fk(&c, &root, &bare).unwrap().bone("wrist.R").unwrap().rotation;
        let twist_deg = rng.range(-150.0, 150.0);
        let swing = rot(across, rng.range(-60.0, 60.0));
        let wanted = neutral.mul(rot(axis, twist_deg)).mul(swing);
        for share in [0.0, 0.5, 1.0] {
            let goal = LimbGoal {
                rotation: Some(wanted),
                twist_share: share,
                ..LimbGoal::position("g", target)
            };
            let sol = solve_limb(&rig, &base, &goal, None).unwrap();
            assert!((sol.twist_deg.unwrap() - twist_deg).abs() < 1e-7, "{:?}", sol.twist_deg);
            assert_eq!(sol.ik, plain.ik);
            assert_eq!(sol.root_local, plain.root_local);
            // Khớp giữa = bản lề ∘ phần xoắn được chia; đầu mút giữ phần còn lại rồi lắc.
            let mid = plain.mid_local.mul(rot(wrist.rest.translation, twist_deg * share));
            assert!(sol.mid_local.angle_to(mid) < 1e-9);
            let end = rot(axis, twist_deg * (1.0 - share)).mul(swing);
            assert!(sol.end_local.unwrap().angle_to(end) < 1e-7);
            let mut posed = pose.clone();
            sol.apply_to(&rig, &mut posed);
            let fk = solve_fk(&c, &root, &posed).unwrap();
            let got = fk.bone("wrist.R").unwrap();
            assert!(got.translation.distance(target) < 1e-9);
            assert!(got.rotation.angle_to(wanted) < 1e-9);
            assert!(fk.position("elbow.R").unwrap().distance(sol.ik.mid) < 1e-9);
            assert!(measure_bone_lengths(&c, &fk.positions()).max_abs < 1e-9);
            assert!(sol.residual.orientation_deg.unwrap() < 1e-7);
            assert!(sol.residual.position < 1e-9);
        }
    }
    let goal = LimbGoal {
        twist_share: 1.5,
        ..LimbGoal::position("g", base.origin(&rig) + Vec3::new(0.0, 0.3, 0.0))
    };
    let err = solve_limb(&rig, &base, &goal, None).unwrap_err();
    assert_eq!(err.to_issue().code, codes::BAD_VALUE);
}

/// Mốc nắm: tính ngược cổ tay từ socket (gắn vào bàn tay, dưới cổ tay) rồi giải; FK đặt socket
/// đúng vào đích cả vị trí lẫn hướng.
#[test]
fn wrist_is_back_solved_from_the_grip_socket() {
    let c = biped(0.0);
    let root = stage_root();
    let mut pose = torso_pose();
    pose.insert("hand.L".into(), rot(Vec3::new(0.2, 1.0, 0.0), 25.0));
    let rig = LimbRig::from_character(&c, LimbChain::ArmLeft).unwrap();
    let base = LimbBase::of(&c, &rig, &root, &pose).unwrap();
    let local = socket_in_bone(&c, &pose, "wrist.L", "grip.L").unwrap();
    assert!(local.translation.length() > 0.05);
    let mut rng = Lcg(3);
    let mut solved = 0;
    for _ in 0..60 {
        let grip = Transform::new(
            base.origin(&rig) + rng.unit() * rng.range(0.2, 0.5),
            rng.quat(180.0),
        );
        let wrist = bone_from_socket(&c, &pose, "wrist.L", "grip.L", &grip).unwrap();
        assert!(wrist.compose(&local).translation.distance(grip.translation) < 1e-12);
        let Ok(sol) = solve_limb(&rig, &base, &LimbGoal::pose("grip", &wrist), None) else {
            continue;
        };
        solved += 1;
        let mut posed = pose.clone();
        sol.apply_to(&rig, &mut posed);
        let fk = solve_fk(&c, &root, &posed).unwrap();
        let got = fk.socket("grip.L").unwrap();
        assert!(got.translation.distance(grip.translation) < 1e-9);
        assert!(got.rotation.angle_to(grip.rotation) < 1e-9);
    }
    assert!(solved > 20, "chỉ giải được {solved}");
    let err = socket_in_bone(&c, &pose, "wrist.R", "grip.L").unwrap_err();
    assert_eq!(err.code, codes::BAD_REFERENCE);
    assert_eq!(
        socket_in_bone(&c, &pose, "wrist.L", "khong.co").unwrap_err().code,
        codes::BAD_REFERENCE
    );
}

#[test]
fn out_of_reach_limb_goal_names_the_constraint() {
    let c = biped(0.0);
    let rig = LimbRig::from_character(&c, LimbChain::LegLeft).unwrap();
    let base = LimbBase::of(&c, &rig, &Transform::IDENTITY, &Pose::new()).unwrap();
    let origin = base.origin(&rig);
    let goal = LimbGoal::position("support.heel.L", origin + Vec3::new(0.0, 0.0, -0.95));
    let got = match solve_limb(&rig, &base, &goal, None) {
        Err(IkFailure::Infeasible(i)) => i,
        other => panic!("{other:?}"),
    };
    assert_eq!((got.kind, got.chain), (InfeasibleKind::TooFar, LimbChain::LegLeft));
    assert_eq!(got.constraint, "support.heel.L");
    assert!((got.shortfall - 0.08).abs() < 1e-12, "{}", got.shortfall);
    // Hướng thiếu tầm cho biết phải dịch hông về đâu.
    assert!(got.direction.unwrap().distance(-Vec3::Z) < 1e-12);
    assert_eq!(got.to_issue().ids, vec!["support.heel.L", "leg_left"]);
}

// ---------------------------------------------------------------------------------------------
// Đối chiếu với nghiệm 2D của bài thử trao hộp
// ---------------------------------------------------------------------------------------------

/// 96 khung transfer (và bản đã vá): khuỷu của bộ giải 3D trùng nghiệm 2D của `fixture::lab`
/// trong 1e-9 m sau khi đổi đơn vị, góc gập trùng trong độ làm tròn 3 chữ số, và các khung dựng
/// từ nghiệm 3D qua trọn bộ kiểm trục/bên/pha của fixture.
#[test]
fn solver_matches_the_planar_lab_solution_on_all_96_frames() {
    let c = transfer();
    let world = build_world(&c, &DiagramMap::declared()).unwrap();
    for patch in [None, Some(fix())] {
        let frames = lab::run(&c, patch.as_ref()).unwrap();
        assert_eq!(frames.len(), 96);
        let reference = frames_to_world(&world.map, &frames);
        let mut solved: Vec<WorldFrame> = reference
            .iter()
            .map(|f| WorldFrame {
                frame: f.frame,
                box_center: f.box_center,
                grips: f.grips.clone(),
                arms: BTreeMap::new(),
            })
            .collect();
        let mut worst = (0.0_f64, 0.0_f64);
        let (mut elbow_errors, mut length_errors) = (Vec::new(), Vec::new());
        for role in &LAB_ROLES {
            let ch = world.character(role.actor).unwrap();
            let rig = LimbRig::from_character(ch, role.chain()).unwrap();
            let root = world.take.actor(role.actor).unwrap().root[0].transform;
            let base = LimbBase::of(ch, &rig, &root, &Pose::new()).unwrap();
            assert!(base.origin(&rig).distance(world.shoulder(role).unwrap()) < 1e-12);
            let mut state = None;
            for (f, out) in reference.iter().zip(solved.iter_mut()) {
                let want = &f.arms[role.arm];
                // Bản gốc lấy đích từ dữ liệu take; bản vá lấy điểm nắm đã ánh xạ của lab.
                let target = match patch {
                    None => world.hand_target(role.actor, f.frame).unwrap(),
                    Some(_) => want.grip,
                };
                assert!(target.distance(want.grip) < 1e-9);
                let goal = LimbGoal::position(format!("{}.{}", role.actor, f.frame), target);
                let sol = solve_limb(&rig, &base, &goal, state.as_ref())
                    .unwrap_or_else(|e| panic!("khung {} tay {}: {e:?}", f.frame, role.arm));
                state = Some(sol.ik.state);
                worst.0 = worst.0.max(sol.ik.mid.distance(want.elbow));
                worst.1 = worst.1.max((sol.ik.flex_deg - want.flex_deg).abs());
                assert!(
                    sol.ik.mid.distance(want.elbow) < 1e-9,
                    "khung {} tay {}: {:?} != {:?}",
                    f.frame,
                    role.arm,
                    sol.ik.mid,
                    want.elbow
                );
                assert!(sol.ik.origin.distance(want.shoulder) < 1e-12);
                assert!((sol.ik.flex_deg - want.flex_deg).abs() <= 0.0005 + 1e-9);
                assert_eq!(sol.ik.plane, PlaneSource::Pole);
                assert!(sol.ik.diagnostics().is_empty());
                // Nghiệm nằm trong mặt phẳng sơ đồ.
                assert!((sol.ik.mid.y - world.map.plane_y).abs() < 1e-12);
                let mut pose = Pose::new();
                sol.apply_to(&rig, &mut pose);
                let fk = solve_fk(ch, &root, &pose).unwrap();
                let grip = fk.socket(&role.grip_socket()).unwrap().translation;
                assert!(grip.distance(target) < 1e-9);
                assert!(fk.position(&rig.joints[1]).unwrap().distance(want.elbow) < 1e-9);
                let lengths = measure_bone_lengths(ch, &fk.positions());
                assert!(lengths.max_abs < 1e-9);
                let label = format!("khung {} tay {}", f.frame, role.arm);
                elbow_errors.push((sol.ik.mid.distance(want.elbow), label.clone()));
                length_errors.push((lengths.max_rel, label));
                out.arms.insert(
                    role.arm.to_string(),
                    WorldArm {
                        shoulder: fk.position(&rig.joints[0]).unwrap(),
                        elbow: fk.position(&rig.joints[1]).unwrap(),
                        grip,
                        flex_deg: sol.ik.flex_deg,
                    },
                );
            }
        }
        assert!(worst.0 < 1e-12, "khuỷu lệch tối đa {:e} m", worst.0);
        assert!(worst.1 <= 0.0005 + 1e-9, "góc gập lệch tối đa {}", worst.1);
        let (elbow, length) = (error_stats(&elbow_errors), error_stats(&length_errors));
        assert_eq!(elbow.count, 96 * LAB_ROLES.len());
        assert!(elbow.max < 1e-12 && elbow.p95 <= elbow.max);
        assert!(length.max < 1e-9 * BONE_LENGTH_REL_TOLERANCE);
        // In ra để ghi vào báo cáo nghiệm thu (`cargo test … -- --nocapture`).
        eprintln!(
            "E03 lab {}: khuỷu max={:e} m p95={:e} m tệ nhất={}; xương rel max={:e} p95={:e} \
             tệ nhất={}",
            if patch.is_none() { "transfer" } else { "fixed" },
            elbow.max,
            elbow.p95,
            elbow.worst,
            length.max,
            length.p95,
            length.worst
        );
        // Hộp của take trùng hộp của lab ở bản gốc; bộ kiểm của fixture chấp nhận khung 3D.
        if patch.is_none() {
            for f in &solved {
                let prop = world.prop_transform(f.frame).unwrap().translation;
                assert!(prop.distance(f.box_center) < 1e-9, "{LAB_PROP} khung {}", f.frame);
            }
            assert_eq!(check_world_frames(&c, &world, &solved), vec![]);
        }
    }
}
