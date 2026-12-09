//! E04: bộ giải take, phép kiểm hình học và cảnh T01/T03 trên hai tỷ lệ cơ thể.
use studio_hybrid::canon::from_str_strict;
use studio_hybrid::clock::{Fps, TickRange};
use studio_hybrid::fixture::lab::{self, LabFrame};
use studio_hybrid::fixture::scenes::*;
use studio_hybrid::ids::SocketRef;
use studio_hybrid::issue::{codes, CheckStatus, Severity, ValidationReport};
use studio_hybrid::library::Library;
use studio_hybrid::math::{Transform, Vec3};
use studio_hybrid::model::{LimbChain, Take, TravelIntent};
use studio_hybrid::solve::{
    check_solution, solve_take, solve_take_with, CheckConfig, ForbiddenPair, LimbDriver,
    SolutionChecks, SolveOptions, TakeSolution,
};
use studio_hybrid::validate::{self, checks};

const FRAMES_JSON: &str = include_str!("../fixtures/lab/frames.json");

/// Các phép kiểm mà bộ giải take thay khỏi `NOT_RUN`.
const SOLVER_CHECKS: [&str; 8] = [
    checks::IK_REACH,
    checks::JOINT_LIMITS,
    checks::FOOT_LOCK,
    checks::CONTACT_RESIDUAL,
    checks::DRIVER_CONTINUITY,
    checks::NON_PENETRATION,
    checks::FLOATING_PROP,
    checks::TRAVEL_DIRECTION,
];

fn proportions() -> [Proportions; 2] {
    [Proportions::ink_tall(), Proportions::chibi()]
}

fn solve_with(
    lib: &Library,
    take: &Take,
    options: SolveOptions,
    config: &CheckConfig,
) -> (TakeSolution, SolutionChecks) {
    let sol = solve_take_with(lib, take, take.range, take.fps, options).unwrap();
    let checks = check_solution(lib, take, &sol, config);
    (sol, checks)
}

fn handoff(p: &Proportions, opt: HandoffOptions) -> (HandoffScene, TakeSolution, SolutionChecks) {
    let s = t03_with(p, &opt).unwrap();
    let config = CheckConfig::default();
    let (sol, ch) = solve_with(&s.library(), &s.take, SolveOptions::default(), &config);
    (s, sol, ch)
}

fn walk(
    p: &Proportions,
    opt: WalkOptions,
    enforce: bool,
) -> (WalkScene, TakeSolution, SolutionChecks) {
    let s = t01_with(p, &opt).unwrap();
    let options = SolveOptions {
        enforce_supports: enforce,
    };
    let (sol, ch) = solve_with(&s.library(), &s.take, options, &CheckConfig::default());
    (s, sol, ch)
}

fn codes_of(ch: &SolutionChecks) -> Vec<String> {
    ch.codes()
}

fn assert_static_valid(take: &Take, lib: &Library) {
    let mut issues = validate::validate_take(take, Some(lib));
    // Rig của fixture cũng phải hợp lệ (pole đơn vị, chuỗi chi…), không chỉ take.
    for c in &lib.characters {
        issues.extend(validate::validate_character(c, Some(lib)));
    }
    let blocking: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == Severity::Block)
        .collect();
    assert!(blocking.is_empty(), "{blocking:#?}");
}

#[test]
fn clean_scenes_pass_every_geometry_check_on_both_proportions() {
    for p in proportions() {
        let (s, sol, ch) = handoff(&p, HandoffOptions::default());
        assert_static_valid(&s.take, &s.library());
        assert_eq!(sol.frames.len(), 96);
        assert!(sol.issues.is_empty(), "{:#?}", sol.issues);
        assert!(codes_of(&ch).is_empty(), "T03 {}: {:#?}", p.name, ch.issues().collect::<Vec<_>>());
        // VALIDATED chỉ cho phép kiểm đã đo được thứ gì: hai người đứng yên nên hướng đi NOT_RUN.
        for r in &ch.results {
            let want = if r.name == checks::TRAVEL_DIRECTION {
                CheckStatus::NotRun
            } else {
                CheckStatus::Validated
            };
            assert_eq!(r.status, want, "T03 {} {}: {}", p.name, r.name, r.detail);
        }
        // Cặp tay–hộp mặc định, gia tốc khung bắt đầu nắm và mốc khai báo đều được đo.
        for (check, metric) in [
            (checks::NON_PENETRATION, "limbs.depth"),
            (checks::CONTACT_RESIDUAL, "engage.accel"),
            (checks::FOOT_LOCK, "anchor.errorXY"),
            (checks::FOOT_LOCK, "authoredDrift"),
        ] {
            let m = ch.metric(check, metric).unwrap();
            assert!(m.samples > 0 && m.max <= m.threshold.unwrap(), "T03 {} {metric}: {m:?}", p.name);
        }
        let h = p.height;
        let grip = ch.metric(checks::CONTACT_RESIDUAL, "grip.position").unwrap();
        assert!(grip.samples > 0 && grip.max <= 0.005 * h, "{grip:?}");
        let angle = ch.metric(checks::CONTACT_RESIDUAL, "grip.angle").unwrap();
        assert!(angle.samples > 0 && angle.max <= 5.0);
        let sole = ch.metric(checks::FOOT_LOCK, "drift.sole").unwrap();
        assert!(sole.samples > 0 && sole.max <= 0.005 * h);
        let len = ch.metric(checks::IK_REACH, "boneLengthRel").unwrap();
        assert!(len.max <= 0.005);
        let switch = ch.metric(checks::DRIVER_CONTINUITY, "switch.position").unwrap();
        assert_eq!(switch.samples, 1);
        assert_eq!(switch.worst_frame, Some(48));

        let (w, sol, ch) = walk(&p, WalkOptions::default(), true);
        assert_static_valid(&w.take, &w.library());
        assert_eq!(sol.frames.len(), WALK_END as usize);
        assert!(sol.issues.is_empty(), "{:#?}", sol.issues);
        assert!(codes_of(&ch).is_empty(), "T01 {}: {:#?}", p.name, ch.issues().collect::<Vec<_>>());
        for r in &ch.results {
            let nothing = [
                checks::CONTACT_RESIDUAL,
                checks::DRIVER_CONTINUITY,
                checks::FLOATING_PROP,
            ];
            let want = if nothing.contains(&r.name) {
                CheckStatus::NotRun
            } else {
                CheckStatus::Validated
            };
            assert_eq!(r.status, want, "T01 {} {}: {}", p.name, r.name, r.detail);
        }
        let jump = ch.metric(checks::FOOT_LOCK, "boundary.jump").unwrap();
        assert!(jump.samples > 10 && jump.max <= 0.005 * h, "T01 {}: {jump:?}", p.name);
        for part in ["drift.heel", "drift.sole", "drift.toe"] {
            let m = ch.metric(checks::FOOT_LOCK, part).unwrap();
            assert!(m.samples > 0 && m.max <= 0.005 * h, "{part}: {m:?}");
        }
        // Chân trụ dùng cả ba phần bàn chân.
        for part in ["heel", "sole", "toe"] {
            assert!(w.take.actors[0].supports.iter().any(|s| s.id.contains(part)));
        }
        let travel = ch.metric(checks::TRAVEL_DIRECTION, "travel.angleDeg").unwrap();
        assert!(travel.samples > 20, "đi tới và đi lùi phải được đo: {travel:?}");
    }
}

#[test]
fn solution_carries_every_bone_socket_prop_contact_and_residual() {
    let (s, sol, _) = handoff(&Proportions::ink_tall(), HandoffOptions::default());
    let f = sol.frame(40).unwrap();
    for c in &s.characters {
        let a = &f.actors[&c.id];
        assert_eq!(a.bones.len(), c.bones.len());
        assert_eq!(a.sockets.len(), c.sockets.len());
        assert_eq!(a.limbs.len(), 4);
    }
    // Một biến đổi cho mỗi vật; hai tay cùng nắm trong [36, 48).
    assert_eq!(f.props.len(), 1);
    let ids: Vec<&str> = f.contacts.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["grip.A", "grip.B"]);
    assert!(f.contacts.iter().all(|c| !c.lead));
    assert_eq!(f.supports.len(), 4);
    for id in ["grip.A", "grip.B", "lan.stand.L", "minh.stand.R"] {
        assert!(f.residuals.contains_key(id), "{id}");
    }
    // Khung 50: hộp do tay trái Minh dẫn; tay phải Lan về nghỉ theo đích IK.
    let f = sol.frame(50).unwrap();
    assert!(f.contacts.iter().any(|c| c.id == "grip.B" && c.lead));
    let lan = &f.actors["lan"].limbs[&LimbChain::ArmRight];
    assert_eq!(
        lan.driver,
        LimbDriver::Target {
            id: "lan.release".into(),
            weight: 1.0
        }
    );
    let minh = &f.actors["minh"].limbs[&LimbChain::ArmLeft];
    assert!(matches!(&minh.driver, LimbDriver::Target { id, .. } if id == "minh.carry"));
    let leg = &f.actors["minh"].limbs[&LimbChain::LegLeft];
    assert!(matches!(&leg.driver, LimbDriver::Support { id } if id == "minh.stand.L"));
}

#[test]
fn sub_range_solution_is_bit_identical_to_the_full_solution() {
    let s = t03_handoff(&Proportions::ink_tall()).unwrap();
    let lib = s.library();
    let full = solve_take(&lib, &s.take, s.take.range, Fps::F24).unwrap();
    for (a, b) in [(30, 70), (40, 96), (0, 1), (95, 96)] {
        let part = solve_take(&lib, &s.take, TickRange::from_frames(Fps::F24, a, b), Fps::F24)
            .unwrap();
        assert_eq!(part.frames.len() as i64, b - a);
        for f in &part.frames {
            assert_eq!(Some(f), full.frame(f.frame), "khung {}", f.frame);
        }
    }
    let w = t01_walk(&Proportions::chibi()).unwrap();
    let lib = w.library();
    let full = solve_take(&lib, &w.take, w.take.range, Fps::F24).unwrap();
    let part = solve_take(&lib, &w.take, TickRange::from_frames(Fps::F24, 50, 100), Fps::F24)
        .unwrap();
    for f in &part.frames {
        assert_eq!(Some(f), full.frame(f.frame));
    }
    // Tất định: giải lại cho đúng kết quả cũ.
    assert_eq!(full, solve_take(&lib, &w.take, w.take.range, Fps::F24).unwrap());
    // Khoảng ngoài take bị từ chối.
    let bad = TickRange::from_frames(Fps::F24, 100, 130);
    assert_eq!(
        solve_take(&lib, &w.take, bad, Fps::F24).unwrap_err().code,
        codes::BAD_RANGE
    );
}

#[test]
fn box_and_grip_schedule_are_identical_across_the_cut_regardless_of_shot() {
    for p in proportions() {
        let s = t03_handoff(&p).unwrap();
        let lib = s.library();
        assert_eq!(s.shots.len(), 2);
        assert_eq!(s.shots[0].range, TickRange::from_frames(Fps::F24, 0, 40));
        assert_eq!(s.shots[1].range, TickRange::from_frames(Fps::F24, 40, 96));
        let full = solve_take(&lib, &s.take, s.take.range, Fps::F24).unwrap();
        let by_shot: Vec<TakeSolution> = s
            .shots
            .iter()
            .map(|shot| solve_take(&lib, &s.take, shot.range, Fps::F24).unwrap())
            .collect();
        for (frame, shot) in [(39, 0), (40, 1)] {
            let a = full.frame(frame).unwrap();
            let b = by_shot[shot].frame(frame).unwrap();
            assert_eq!(a.props["box"], b.props["box"], "hộp khung {frame}");
            assert_eq!(a.contacts, b.contacts, "lịch nắm khung {frame}");
            assert_eq!(a, b);
        }
        // Lịch nắm: hai tay cùng nắm ở cả hai phía của nhát cắt.
        for frame in [39, 40] {
            let ids: Vec<&str> = full
                .frame(frame)
                .unwrap()
                .contacts
                .iter()
                .map(|c| c.id.as_str())
                .collect();
            assert_eq!(ids, ["grip.A", "grip.B"]);
        }
    }
}

/// Đổi đơn vị sơ đồ → thế giới của T03: với cổ tay đặt đúng điểm nắm của sơ đồ (dữ liệu nắm cũ,
/// chỉ khác hướng bàn tay), vai, khuỷu và cổ tay trùng `frames.json` trong 1e-6 m. Cảnh đúng giữ
/// vai trùng sơ đồ, cổ tay = điểm nắm của sơ đồ + độ lệch độ cao khai trong `grips`, tâm hộp =
/// điểm hộp của sơ đồ + `box_offset`; khuỷu được giải lại (không còn trùng sơ đồ khi có lệch độ
/// cao).
#[test]
fn ink_tall_handoff_matches_the_lab_frames_after_unit_change() {
    let want: Vec<LabFrame> = from_str_strict(FRAMES_JSON).unwrap();
    let ours = lab::run(&studio_hybrid::fixture::transfer(), None).unwrap();
    assert_eq!(want.len(), ours.len());
    let p = Proportions::ink_tall();
    let old = HandoffOptions {
        grip_hand_down: true,
        ..HandoffOptions::default()
    };
    let (s, sol, _) = handoff(&p, old);
    let place = s.placement;
    let mut worst: f64 = 0.0;
    for lf in &want {
        let f = sol.frame(lf.t).unwrap();
        for (arm, actor, side) in [("A", "lan", "R"), ("B", "minh", "L")] {
            let a = &f.actors[actor];
            let l = &lf.arms[arm];
            for (joint, q) in [("shoulder", l.s), ("elbow", l.e), ("wrist", l.g)] {
                let got = a.bones[&format!("{joint}.{side}")].translation;
                let d = got.distance(place.point(q));
                worst = worst.max(d);
                assert!(d < 1e-6, "{actor} {joint} khung {}: lệch {d:e}", lf.t);
            }
        }
        let center = f.props["box"].transform.translation + Vec3::new(0.0, 0.0, p.hand);
        assert!(center.distance(place.point(lf.box_center)) < 1e-9);
    }
    eprintln!("lab-vs-3D: lệch lớn nhất {worst:e} m trên {} khung", want.len());
    // Cảnh đúng: lòng tay áp mặt trước hộp, hai bàn tay lệch độ cao ±nửa bề rộng bàn tay.
    let (s, sol, _) = handoff(&p, HandoffOptions::default());
    assert!((s.grips[0].stagger - p.hand * HAND_HALF_WIDTH).abs() < 1e-12);
    assert_eq!(s.grips[1].stagger, -s.grips[0].stagger);
    assert!((s.box_offset.y - (BOX_HALF_WIDTH + PALM_GAP)).abs() < 1e-12);
    for lf in &want {
        let f = sol.frame(lf.t).unwrap();
        for (i, (arm, actor, side)) in [("A", "lan", "R"), ("B", "minh", "L")].into_iter().enumerate() {
            let a = &f.actors[actor];
            let l = &lf.arms[arm];
            let shoulder = a.bones[&format!("shoulder.{side}")].translation;
            assert!(shoulder.distance(place.point(l.s)) < 1e-6, "{actor} vai khung {}", lf.t);
            // Cổ tay chỉ trùng điểm nắm khi đang nắm (Lan [0, 48), Minh [36, 96)).
            let gripping = if i == 0 { lf.t < 48 } else { lf.t >= 36 };
            let wrist = a.bones[&format!("wrist.{side}")].translation;
            let goal = place.point(l.g) + Vec3::new(0.0, 0.0, s.grips[i].stagger);
            assert!(!gripping || wrist.distance(goal) < 1e-6, "{actor} cổ tay khung {}", lf.t);
        }
        let center = f.props["box"].transform.translation;
        assert!(center.distance(place.point(lf.box_center) + s.box_offset) < 1e-9);
    }
}

/// Cổ tay khi nắm và khi nghỉ nằm trong giới hạn giải phẫu của rig ở cả hai tỷ lệ; dữ liệu nắm cũ
/// (bàn tay chĩa thẳng xuống) bị `JOINT_LIMIT_EXCEEDED` bắt, bộ giải báo vô nghiệm thay vì bẻ
/// cổ tay trong im lặng.
#[test]
fn wrists_stay_within_anatomical_limits_and_the_broken_wrist_is_caught() {
    for p in proportions() {
        let (s, _, ch) = handoff(&p, HandoffOptions::default());
        assert_eq!(ch.result(checks::JOINT_LIMITS).unwrap().status, CheckStatus::Validated);
        let swing = ch.metric(checks::JOINT_LIMITS, "swing.angleDeg").unwrap();
        // Lòng tay áp mặt hộp, ngón theo cẳng tay: cổ tay gần thẳng (≤ 15°).
        assert!(swing.max < 15.0 && swing.samples > 0, "{} {swing:?}", p.name);
        let over = ch.metric(checks::JOINT_LIMITS, "jointLimit.overDeg").unwrap();
        assert_eq!(over.max, 0.0);
        for g in &s.grips {
            // Ngón cái lên, lòng tay quay vào hộp (+Y).
            let thumb = g.grip_rotation.rotate(Vec3::Y);
            assert!(thumb.z > 0.9, "{} {thumb:?}", g.actor);
            assert!(g.hand_axis.z > 0.0 && g.hand_axis.y == 0.0);
        }
        let bad = HandoffOptions {
            grip_hand_down: true,
            ..HandoffOptions::default()
        };
        let (_, sol, ch) = handoff(&p, bad);
        let r = ch.result(checks::JOINT_LIMITS).unwrap();
        assert_eq!(r.status, CheckStatus::Failed, "{}", r.detail);
        let doc = format!("t03-{}@1", p.name);
        for (actor, joint) in [("lan", "wrist.R"), ("minh", "wrist.L")] {
            let i = r
                .issues
                .iter()
                .find(|i| i.code == codes::JOINT_LIMIT_EXCEEDED && i.ids[1] == actor)
                .unwrap_or_else(|| panic!("{} {actor}: {:#?}", p.name, r.issues));
            assert_eq!(i.ids, [doc.as_str(), actor, joint]);
            assert_eq!(i.severity, Severity::Block);
            assert!(i.worst_frame.is_some() && i.range.is_some());
            assert!(i.evidence[0].contains("overDeg="), "{:?}", i.evidence);
        }
        assert!(ch.metric(checks::JOINT_LIMITS, "swing.angleDeg").unwrap().max > 95.0);
        assert!(ch.metric(checks::JOINT_LIMITS, "jointLimit.overDeg").unwrap().max > 20.0);
        // Bộ giải không kẹp: tiếp xúc vẫn đạt, nhưng báo vô nghiệm hướng.
        assert!(sol.issues.iter().any(|i| i.code == codes::IK_ORIENTATION_LIMIT));
        assert_eq!(ch.result(checks::IK_REACH).unwrap().status, CheckStatus::Infeasible);
        assert_eq!(ch.result(checks::CONTACT_RESIDUAL).unwrap().status, CheckStatus::Validated);
    }
}

/// Tay mang hướng khóa mà rig không khai báo giới hạn cổ tay: phép kiểm không được báo đạt.
#[test]
fn locked_hand_without_wrist_limit_is_not_run_not_validated() {
    let p = Proportions::chibi();
    let mut s = t03_handoff(&p).unwrap();
    for c in &mut s.characters {
        c.joint_limits
            .retain(|l| !matches!(l, studio_hybrid::model::JointLimit::Swing { .. }));
    }
    let lib = s.library();
    let sol = solve_take(&lib, &s.take, s.take.range, Fps::F24).unwrap();
    let ch = check_solution(&lib, &s.take, &sol, &CheckConfig::default());
    let r = ch.result(checks::JOINT_LIMITS).unwrap();
    assert_eq!(r.status, CheckStatus::NotRun);
    assert!(r.detail.contains("lan/wrist.R") && r.detail.contains("minh/wrist.L"), "{}", r.detail);
}

#[test]
fn chibi_is_re_solved_from_its_own_reach_and_copied_coordinates_are_out_of_reach() {
    let tall = Proportions::ink_tall();
    let chibi = Proportions::chibi();
    let a = t03_handoff(&tall).unwrap();
    let b = t03_handoff(&chibi).unwrap();
    // Vị trí đứng và đường hộp suy từ tầm với của chính nhân vật.
    let root = |s: &HandoffScene| s.take.actors[0].root[0].transform.translation;
    assert!((root(&a).x / root(&b).x - tall.upper_arm / chibi.upper_arm).abs() < 1e-12);
    assert!(b.placement.scale < a.placement.scale);
    // Chép tọa độ người cao sang chibi: tay không với tới, INFEASIBLE kèm độ thiếu tầm.
    let opt = HandoffOptions {
        layout: Some(tall.clone()),
        ..HandoffOptions::default()
    };
    let (_, _, ch) = handoff(&chibi, opt);
    let ik = ch.result(checks::IK_REACH).unwrap();
    assert_eq!(ik.status, CheckStatus::Infeasible);
    let far: Vec<_> = ik.issues.iter().filter(|i| i.code == codes::IK_TOO_FAR).collect();
    // ids[0] là take, rồi ràng buộc, chuỗi chi, diễn viên.
    assert!(
        far.iter().any(|i| i.ids[0] == "t03-chibi@1" && i.ids[1] == "grip.A" && i.ids[3] == "lan"),
        "{far:#?}"
    );
    assert!(far.iter().all(|i| i.worst_frame.is_some() && i.range.is_some()));
    let shortfall = ch.metric(checks::IK_REACH, "shortfall").unwrap();
    assert!(shortfall.max > 0.3, "{shortfall:?}");
    assert!(far[0].evidence[0].contains("shortfall="));
}

#[test]
fn handoff_faults_are_told_apart_by_code() {
    for p in proportions() {
        handoff_faults_on(&p);
    }
}

fn handoff_faults_on(p: &Proportions) {
    let p = p.clone();
    let doc = format!("t03-{}@1", p.name);
    // Bỏ một khung cùng nắm: Lan nhả ở 47 trong khi sự kiện nói 48.
    let (_, _, ch) = handoff(
        &p,
        HandoffOptions {
            a_release: 47,
            ..HandoffOptions::default()
        },
    );
    assert_eq!(codes_of(&ch), [codes::CONTACT_EVENT_MISMATCH]);
    let i = ch.issues().next().unwrap();
    assert_eq!(i.ids, [doc.as_str(), "grip.A", "handoff.end"]);
    assert_eq!(i.worst_frame, Some(47));
    // Đổi chủ quá sớm: Lan nhả ở 30, trước khi Minh nắm ở 36 → hộp lơ lửng [30, 36).
    let (_, _, ch) = handoff(
        &p,
        HandoffOptions {
            a_release: 30,
            end_event: 30,
            ..HandoffOptions::default()
        },
    );
    assert!(ch.has_code(codes::PROP_FLOATING));
    assert!(!ch.has_code(codes::CONTACT_EVENT_MISMATCH));
    let float = ch.issues().find(|i| i.code == codes::PROP_FLOATING).unwrap();
    assert_eq!(float.range, Some(TickRange::from_frames(Fps::F24, 30, 36)));
    // Hộp nhảy tại biên đổi nguồn 48.
    let (_, _, ch) = handoff(
        &p,
        HandoffOptions {
            minh_offset: Vec3::new(0.04, 0.0, 0.0),
            ..HandoffOptions::default()
        },
    );
    assert_eq!(codes_of(&ch), [codes::DRIVER_JUMP]);
    let m = ch.metric(checks::DRIVER_CONTINUITY, "switch.position").unwrap();
    assert!((m.max - 0.04).abs() < 1e-9 && m.worst_frame == Some(48));
    // Pole gần suy biến: không lật nhánh, có ghi chú nguồn mặt phẳng.
    let (_, sol, ch) = handoff(
        &p,
        HandoffOptions {
            pole_pass: true,
            ..HandoffOptions::default()
        },
    );
    assert!(!ch.has_code(codes::BEND_FLIP));
    assert_eq!(codes_of(&ch), [codes::IK_POLE_DEGENERATE]);
    assert_eq!(ch.result(checks::IK_REACH).unwrap().status, CheckStatus::Validated);
    let turn = ch.metric(checks::IK_REACH, "bendTurnDeg").unwrap();
    assert!(turn.max < 90.0, "{turn:?}");
    assert!(sol.issues.iter().all(|i| i.severity == Severity::Note));
}

#[test]
fn forbidden_pairs_are_measured() {
    let p = Proportions::ink_tall();
    let mut s = t03_handoff(&p).unwrap();
    // Đẩy mốc nắm của Minh vào trong hộp 5 cm theo pháp tuyến mặt nắm (offset của tiếp xúc dẫn,
    // viết trong hệ socket nắm): lòng tay cách mặt `PALM_GAP`, nên dời `PALM_GAP + 5 cm` theo +Y.
    let grip = s.grips[1].grip_rotation;
    let push = grip.inverse().rotate(Vec3::new(0.0, PALM_GAP + 0.05, 0.0));
    let socket = s.prop.socket_local(FRONT_RIGHT).unwrap().translation;
    let inside = socket + Vec3::new(0.0, PALM_GAP + 0.05, 0.0);
    // Độ sâu tới mặt gần nhất của hộp.
    let expect = (BOX_HALF_WIDTH - inside.x.abs())
        .min(BOX_HALF_WIDTH - inside.y.abs())
        .min(BOX_HALF_HEIGHT - inside.z.abs());
    let c = s.take.contacts.iter_mut().find(|c| c.id == "grip.B").unwrap();
    c.offset = Transform::from_translation(push);
    let config = CheckConfig {
        forbidden_pairs: vec![ForbiddenPair {
            point: SocketRef::new("minh", "grip.L"),
            prop: BOX.to_string(),
        }],
    };
    let (_, ch) = solve_with(&s.library(), &s.take, SolveOptions::default(), &config);
    let pen: Vec<_> = ch.issues().filter(|i| i.code == codes::PENETRATION).collect();
    assert!(pen.iter().any(|i| i.ids[1].contains("grip.L")), "{pen:#?}");
    let m = ch.metric(checks::NON_PENETRATION, "pairs.depth").unwrap();
    assert!(expect > 0.02 && (m.max - expect).abs() < 1e-6, "{m:?} expect={expect}");
    // Cảnh đúng với cùng cặp: không xuyên.
    let s = t03_handoff(&p).unwrap();
    let (_, ch) = solve_with(&s.library(), &s.take, SolveOptions::default(), &config);
    assert!(!ch.has_code(codes::PENETRATION));
    assert!(ch.metric(checks::NON_PENETRATION, "pairs.depth").unwrap().max < 1e-9);
}

#[test]
fn walk_faults_are_told_apart_by_code() {
    for p in proportions() {
        // Trượt chậm tích lũy: root trôi 2,5 cm trong 24 khung (≈ 1 mm/khung, dưới ngưỡng mỗi
        // bước) mà chân không bù. Đo chuyển động dựng (không ép khóa) thì bắt được.
        let creep = WalkOptions {
            creep: 0.025,
            ..WalkOptions::default()
        };
        let (_, _, ch) = walk(&p, creep.clone(), false);
        assert_eq!(codes_of(&ch), [codes::FOOT_SLIDE], "{}", p.name);
        let mut drift_issues = 0;
        for i in ch.issues() {
            let Some(step) = i.evidence[0]
                .split("maxStep=")
                .nth(1)
                .and_then(|t| t.split(' ').next())
                .and_then(|t| t.parse::<f64>().ok())
            else {
                // Lệch khỏi mốc khai báo: cùng mã, bằng chứng anchorError.
                assert!(i.evidence[0].contains("anchorError="), "{i:?}");
                continue;
            };
            drift_issues += 1;
            assert!(step < 0.005 * p.height, "bước mỗi khung phải dưới ngưỡng: {step}");
        }
        assert!(drift_issues > 0);
        // Cùng chuyển động dựng sạch thì không trượt. Ép khóa thì trụ giữ được cả ca trôi, nhưng
        // trượt của chuyển động DỰNG vẫn hiện ra dưới dạng ghi chú (không bị giấu).
        let (_, _, ch) = walk(&p, WalkOptions::default(), false);
        assert!(codes_of(&ch).is_empty(), "{}", p.name);
        let (_, _, ch) = walk(&p, creep, true);
        assert_eq!(codes_of(&ch), [codes::AUTHORED_FOOT_DRIFT], "{}", p.name);
        assert_eq!(ch.result(checks::FOOT_LOCK).unwrap().status, CheckStatus::Validated);
        let authored = ch.metric(checks::FOOT_LOCK, "authoredDrift").unwrap();
        assert!(authored.max > 0.02, "{authored:?}");

        // Khai báo nhầm chân.
        let (_, _, ch) = walk(
            &p,
            WalkOptions {
                wrong_foot: true,
                ..WalkOptions::default()
            },
            true,
        );
        assert!(ch.has_code(codes::SUPPORT_WRONG_FOOT), "{}", p.name);
        let wrong = ch.issues().find(|i| i.code == codes::SUPPORT_WRONG_FOOT).unwrap();
        assert_eq!(wrong.ids, [format!("t01-{}@1", p.name).as_str(), "lan", "foot.L.sole.14.1"]);

        // Xuyên mặt đỡ.
        let (_, _, ch) = walk(
            &p,
            WalkOptions {
                sink: 0.03,
                ..WalkOptions::default()
            },
            true,
        );
        assert_eq!(codes_of(&ch), [codes::PENETRATION], "{}", p.name);
        let depth = ch.metric(checks::NON_PENETRATION, "feet.depth").unwrap();
        assert!((depth.max - 0.03).abs() < 1e-9, "{depth:?}");

        // Đi lùi có khai báo: không báo. Không khai báo hoặc khai báo sai: TRAVEL_REVERSED.
        for intent in [None, Some(TravelIntent::Forward)] {
            let (_, _, ch) = walk(
                &p,
                WalkOptions {
                    backward_intent: intent,
                    ..WalkOptions::default()
                },
                true,
            );
            assert_eq!(codes_of(&ch), [codes::TRAVEL_REVERSED], "{} {intent:?}", p.name);
            for i in ch.issues() {
                let r = i.range.unwrap();
                assert!(r.start >= Fps::F24.frame_to_tick(WALK_BACK), "{i:?}");
            }
        }
    }
}

#[test]
fn hip_adjust_absorbs_a_small_shortfall_and_infeasible_reports_the_rest() {
    let p = Proportions::ink_tall();
    let (_, sol, ch) = walk(
        &p,
        WalkOptions {
            sink: 0.08,
            ..WalkOptions::default()
        },
        true,
    );
    assert!(!ch.has_code(codes::IK_TOO_FAR), "{:#?}", ch.issues().collect::<Vec<_>>());
    let dz = sol
        .frames
        .iter()
        .map(|f| f.actors["lan"].hip_offset.z)
        .fold(0.0_f64, f64::min);
    assert!(dz < -1e-4 && dz >= -p.hip_max_offset.z, "hông phải hạ: {dz}");
    // Hạ quá miền chỉnh hông: INFEASIBLE có ràng buộc và độ thiếu tầm, xương không bị kéo.
    let (_, sol, ch) = walk(
        &p,
        WalkOptions {
            sink: 0.2,
            ..WalkOptions::default()
        },
        true,
    );
    let ik = ch.result(checks::IK_REACH).unwrap();
    assert_eq!(ik.status, CheckStatus::Infeasible);
    let far = ik.issues.iter().find(|i| i.code == codes::IK_TOO_FAR).unwrap();
    assert!(far.ids[1].starts_with("foot.R.sole"), "{far:?}");
    assert!(ch.metric(checks::IK_REACH, "shortfall").unwrap().max > 0.05);
    assert!(ch.metric(checks::IK_REACH, "boneLengthRel").unwrap().max < 1e-9);
    // Hạ hông tới biên cũng không cứu được chân nào: hoàn về 0 (không kéo bàn chân còn lại hay
    // chân FK xuyên sàn) và ghi bằng chứng vào lỗi vô nghiệm.
    assert!(far.evidence.iter().any(|e| e.starts_with("hipAdjust=reverted")), "{far:?}");
    let lowest = sol
        .frames
        .iter()
        .map(|f| f.actors["lan"].hip_offset.z)
        .fold(0.0_f64, f64::min);
    assert_eq!(lowest, 0.0);
    assert!(!ch.has_code(codes::PENETRATION), "{:#?}", ch.issues().collect::<Vec<_>>());
    assert_eq!(codes_of(&ch), [codes::IK_TOO_FAR], "{:#?}", ch.issues().collect::<Vec<_>>());
}

#[test]
fn solver_results_replace_the_not_run_records() {
    let s = t03_handoff(&Proportions::chibi()).unwrap();
    let lib = s.library();
    let mut report = ValidationReport::default();
    report.mark_deferred(checks::DEFERRED);
    for name in SOLVER_CHECKS {
        assert_eq!(report.check(name).unwrap().status, CheckStatus::NotRun);
    }
    let before = report.checks.len();
    let sol = solve_take(&lib, &s.take, s.take.range, Fps::F24).unwrap();
    let config = CheckConfig::default();
    studio_hybrid::solve::record_solution(&mut report, &lib, &s.take, &sol, &config);
    assert_eq!(report.checks.len(), before, "thay tại chỗ, không thêm bản ghi");
    for name in SOLVER_CHECKS {
        let r = report.check(name).unwrap();
        // Hai người đứng yên: không có gì để so hướng đi, phép kiểm đó giữ NOT_RUN có lý do.
        let want = if name == checks::TRAVEL_DIRECTION {
            CheckStatus::NotRun
        } else {
            CheckStatus::Validated
        };
        assert_eq!(r.status, want, "{name}");
        assert!(!r.detail.is_empty(), "{name}");
    }
    // Phép kiểm cần camera/renderer vẫn chưa chạy.
    assert!(report.not_run_checks().contains(&"PROJECTION"));
    // Mã mới đều thuộc một phép kiểm có tên.
    for code in [
        codes::FOOT_SLIDE,
        codes::SUPPORT_WRONG_FOOT,
        codes::CONTACT_POSITION_ERROR,
        codes::CONTACT_ANGLE_ERROR,
        codes::CONTACT_RELEASE_JUMP,
        codes::CONTACT_EVENT_MISMATCH,
        codes::DRIVER_JUMP,
        codes::PENETRATION,
        codes::PROP_FLOATING,
        codes::TRAVEL_REVERSED,
        codes::TRAVEL_MISMATCH,
        codes::BONE_STRETCH,
        codes::BEND_FLIP,
        codes::FLEX_OUT_OF_RANGE,
    ] {
        assert_ne!(validate::check_of(code), checks::OTHER, "{code}");
    }
}

#[test]
fn walk_camera_pans_against_the_travel() {
    let w = t01_walk(&Proportions::ink_tall()).unwrap();
    let cam = &w.shots[0].camera;
    let start = cam.keys[0].transform.translation;
    let end = cam.keys[1].transform.translation;
    let root = &w.take.actors[0].root;
    let travel = root[WALK_STOP as usize].transform.translation - root[0].transform.translation;
    assert!(travel.y > 0.5 && (end - start).y < 0.0);
}

/// In số đo thật (max, p95, khung tệ nhất) của T01/T03 trên hai tỷ lệ.
#[test]
fn print_measurements() {
    for p in proportions() {
        let (_, _, t03) = handoff(&p, HandoffOptions::default());
        let (w, _, t01) = walk(&p, WalkOptions::default(), true);
        for (name, ch) in [("T03", &t03), ("T01", &t01)] {
            for r in &ch.results {
                for m in &r.metrics {
                    if m.samples > 0 {
                        eprintln!(
                            "MEASURE {name} {} {} {} max={:.3e} p95={:.3e} worst={:?} n={}",
                            p.name, r.name, m.name, m.max, m.p95, m.worst_frame, m.samples
                        );
                    }
                }
            }
        }
        eprintln!("MEASURE T01 {} crouch={:.4} step={:.4}", p.name, w.crouch, w.step);
    }
}

/// Take thế giới của bộ chạy lab 2D (chỉ có tay) vẫn giải được bằng bộ giải take và trùng
/// `frames.json` theo ánh xạ khai báo.
#[test]
fn lab_world_take_solves_to_the_lab_frames() {
    use studio_hybrid::fixture::world::{build_world, DiagramMap};
    let c = studio_hybrid::fixture::transfer();
    let world = build_world(&c, &DiagramMap::declared()).unwrap();
    let lib = world.library();
    let sol = solve_take(&lib, &world.take, world.take.range, Fps::F24).unwrap();
    let want: Vec<LabFrame> = from_str_strict(FRAMES_JSON).unwrap();
    for lf in &want {
        let f = sol.frame(lf.t).unwrap();
        for (arm, actor, side) in [("A", "lan", "R"), ("B", "minh", "L")] {
            let l = &lf.arms[arm];
            for (joint, q) in [("elbow", l.e), ("wrist", l.g)] {
                let got = f.actors[actor].bones[&format!("{joint}.{side}")].translation;
                let d = got.distance(world.map.point(q));
                assert!(d < 1e-6, "{actor} {joint} khung {}: {d:e}", lf.t);
            }
        }
    }
    let ch = check_solution(&lib, &world.take, &sol, &CheckConfig::default());
    assert!(!ch.has_code(codes::CONTACT_POSITION_ERROR));
    assert!(!ch.has_code(codes::BEND_FLIP));
}

/// Tay thứ hai của chính người dẫn nắm vật mình dẫn: vật tính từ tay dẫn trước, rồi mới giải tay
/// kia (không thành vòng phụ thuộc).
#[test]
fn second_hand_on_a_self_led_prop_is_solved_after_the_prop() {
    use studio_hybrid::model::{Contact, ContactMode, ContactTolerance};
    let p = Proportions::ink_tall();
    let clean = t03_handoff(&p).unwrap();
    let mut s = clean.clone();
    s.take.contacts.push(Contact {
        id: "grip.B2".into(),
        source: SocketRef::new("minh", "grip.R"),
        target: SocketRef::new(BOX, "right"),
        range: TickRange::from_frames(Fps::F24, 74, 96),
        mode: ContactMode::LockPosition,
        // Tay phải đặt lên mặt +Y của hộp, lệch nửa bề rộng về phía Minh.
        offset: Transform::from_translation(Vec3::new(-0.5 * BOX_HALF_WIDTH, BOX_HALF_WIDTH, 0.0)),
        tolerance: ContactTolerance {
            position: 0.005,
            angle_deg: 5.0,
        },
        priority: 0,
        slide: None,
    });
    let lib = s.library();
    assert_static_valid(&s.take, &lib);
    let (sol, ch) = solve_with(&lib, &s.take, SolveOptions::default(), &CheckConfig::default());
    assert!(sol.issues.is_empty(), "{:#?}", sol.issues);
    // Tay phải không có đích tiếp cận nên "dịch chuyển tức thời" vào hộp ở khung 74: phép kiểm
    // khung bắt đầu nắm bắt đúng điều đó; ngoài ra không có lỗi nào.
    assert_eq!(codes_of(&ch), [codes::CONTACT_ENGAGE_JUMP], "{:#?}", ch.issues().collect::<Vec<_>>());
    let jump = ch.issues().find(|i| i.code == codes::CONTACT_ENGAGE_JUMP).unwrap();
    assert_eq!(jump.worst_frame, Some(74));
    let base = solve_take(&clean.library(), &clean.take, clean.take.range, Fps::F24).unwrap();
    for k in 74..96 {
        let f = sol.frame(k).unwrap();
        let arm = &f.actors["minh"].limbs[&LimbChain::ArmRight];
        assert_eq!(arm.driver, LimbDriver::Contact { id: "grip.B2".into() });
        let r = f.residuals["grip.B2"].position;
        assert!(r < 1e-9, "khung {k}: {r:e}");
        assert_eq!(f.props["box"], base.frame(k).unwrap().props["box"]);
    }
}

/// Đoạn vật không đỡ có chủ đích được khai báo bằng sự kiện `prop.unsupported`.
#[test]
fn declared_unsupported_span_is_not_reported_as_floating() {
    use studio_hybrid::model::TakeEvent;
    let p = Proportions::chibi();
    let mut s = t03_with(
        &p,
        &HandoffOptions {
            a_release: 30,
            end_event: 30,
            ..HandoffOptions::default()
        },
    )
    .unwrap();
    s.take.events.push(TakeEvent {
        id: "toss".into(),
        tick: Fps::F24.frame_to_tick(30),
        kind: studio_hybrid::solve::check::UNSUPPORTED_EVENT.into(),
        label: "Tung hộp có chủ đích".into(),
        refs: vec![BOX.into()],
        audio_cue: None,
    });
    let config = CheckConfig::default();
    let (_, ch) = solve_with(&s.library(), &s.take, SolveOptions::default(), &config);
    assert!(!ch.has_code(codes::PROP_FLOATING));
}

// ---------------------------------------------------------------------------------------------
// Hồi quy cho các phát hiện review M1.

fn ik_target_mut<'a>(take: &'a mut Take, actor: &str, id: &str) -> &'a mut studio_hybrid::model::IkTarget {
    take.actors
        .iter_mut()
        .find(|a| a.id == actor)
        .unwrap()
        .ik_targets
        .iter_mut()
        .find(|t| t.id == id)
        .unwrap()
}

/// Tay nhảy vào điểm nắm ở khung bắt đầu (đích tiếp cận lệch 5 cm khỏi hộp) phải bị bắt.
#[test]
fn grip_engage_pop_is_caught_on_both_proportions() {
    for p in proportions() {
        let mut s = t03_handoff(&p).unwrap();
        let start = Fps::F24.frame_to_tick(36);
        let t = ik_target_mut(&mut s.take, "minh", "minh.approach");
        let k = t.keys.iter_mut().find(|k| k.tick == start).unwrap();
        k.position.z -= 0.05;
        let (_, ch) = solve_with(&s.library(), &s.take, SolveOptions::default(), &CheckConfig::default());
        let pop: Vec<_> = ch.issues().filter(|i| i.code == codes::CONTACT_ENGAGE_JUMP).collect();
        assert_eq!(pop.len(), 1, "{} {:#?}", p.name, ch.issues().collect::<Vec<_>>());
        assert_eq!(pop[0].ids[1..], ["grip.B", "minh"]);
        assert_eq!(pop[0].worst_frame, Some(36));
        assert_eq!(ch.result(checks::CONTACT_RESIDUAL).unwrap().status, CheckStatus::Failed);
        let m = ch.metric(checks::CONTACT_RESIDUAL, "engage.accel").unwrap();
        assert!(m.max > 0.04 && m.max > 5.0 * m.threshold.unwrap(), "{m:?}");
    }
}

/// Mốc đế dời 4 cm so với mốc gót của pha trước: bàn chân trượt tại biên pha phải bị bắt cả khi
/// ép khóa (biên pha) lẫn khi đo chuyển động dựng (lệch mốc khai báo).
#[test]
fn foot_slide_between_contiguous_support_phases_is_caught() {
    for p in proportions() {
        let mut w = t01_walk(&p).unwrap();
        let span = w.take.actors[0]
            .supports
            .iter_mut()
            .find(|s| s.id == "foot.L.sole.14.1")
            .unwrap();
        span.anchor.as_mut().unwrap().translation.y += 0.04;
        let lib = w.library();
        let (_, ch) = solve_with(&lib, &w.take, SolveOptions::default(), &CheckConfig::default());
        let lock = ch.result(checks::FOOT_LOCK).unwrap();
        assert_eq!(lock.status, CheckStatus::Failed, "{}", p.name);
        let jump = lock
            .issues
            .iter()
            .find(|i| i.code == codes::FOOT_SLIDE && i.ids.iter().any(|x| x == "foot.L.sole.14.1"))
            .unwrap();
        assert!(jump.ids.iter().any(|x| x == "heel.L"), "{jump:?}");
        assert_eq!(jump.worst_frame, Some(14));
        let m = ch.metric(checks::FOOT_LOCK, "boundary.jump").unwrap();
        assert!((m.max - 0.04).abs() < 1e-6, "{m:?}");
        // Đo chuyển động dựng: mốc khai báo lệch 4 cm khỏi bàn chân.
        let measured = SolveOptions {
            enforce_supports: false,
        };
        let (_, ch) = solve_with(&lib, &w.take, measured, &CheckConfig::default());
        let anchor = ch.metric(checks::FOOT_LOCK, "anchor.errorXY").unwrap();
        assert!((anchor.max - 0.04).abs() < 1e-6, "{anchor:?}");
        assert!(ch
            .issues()
            .any(|i| i.code == codes::FOOT_SLIDE && i.evidence[0].contains("anchorError=")));
    }
}

/// Tay xuyên vào hộp trước khi nắm: cặp tay–đạo cụ mặc định phải bắt được mà không cần cấu hình.
#[test]
fn hand_through_box_is_caught_without_configured_pairs() {
    for p in proportions() {
        let clean = t03_handoff(&p).unwrap();
        let base = solve_take(&clean.library(), &clean.take, clean.take.range, Fps::F24).unwrap();
        let mut s = clean.clone();
        let f36 = base.frame(36).unwrap();
        let grip36 = f36.actors["minh"].sockets["grip.L"].translation;
        let reach = f36.actors["minh"].bones["wrist.L"].translation - grip36;
        let center36 = f36.props[BOX].transform.translation + Vec3::new(0.0, 0.0, BOX_HALF_HEIGHT);
        let t = ik_target_mut(&mut s.take, "minh", "minh.approach");
        let first = Fps::F24.tick_to_frame(t.keys[0].tick).unwrap();
        let frame = (first + 36) / 2;
        let center = base.frame(frame).unwrap().props[BOX].transform.translation
            + Vec3::new(0.0, 0.0, BOX_HALF_HEIGHT);
        // Mốc nắm lọt 4 cm vào trong hộp (theo pháp tuyến mặt nắm `−Y` → trong; lòng tay vốn
        // cách mặt `PALM_GAP`) ở khung `frame`.
        let _ = center36;
        let inward = Vec3::new(0.0, 1.0, 0.0) * (1.0 + PALM_GAP / 0.04);
        let mut k = t.keys[0].clone();
        k.tick = Fps::F24.frame_to_tick(frame);
        k.position = center + (grip36 - center36) + inward * 0.04 + reach;
        k.rotation = Some(clean.grips[1].grip_rotation);
        t.keys.insert(1, k);
        let (_, ch) = solve_with(&s.library(), &s.take, SolveOptions::default(), &CheckConfig::default());
        let pen: Vec<_> = ch
            .issues()
            .filter(|i| i.code == codes::PENETRATION && i.ids[1..] == ["minh", "arm_left", BOX])
            .collect();
        assert_eq!(pen.len(), 1, "{} {:#?}", p.name, ch.issues().collect::<Vec<_>>());
        assert_eq!(ch.result(checks::NON_PENETRATION).unwrap().status, CheckStatus::Failed);
        let m = ch.metric(checks::NON_PENETRATION, "limbs.depth").unwrap();
        assert!(m.max > 0.02 && m.max > 3.0 * m.threshold.unwrap(), "{m:?}");
        // Cảnh sạch: tay không xuyên hộp ở khung nào (kể cả lúc đang nắm).
        let ch = check_solution(&clean.library(), &clean.take, &base, &CheckConfig::default());
        assert!(!ch.has_code(codes::PENETRATION));
    }
}

/// Hộp chôn sâu hơn 0,25·H dưới sàn vô hạn: vẫn là xuyên (một lỗi cho cả đợt, khung tệ nhất đúng),
/// không bị gọi là lơ lửng "inf".
#[test]
fn deeply_buried_prop_is_penetration_not_floating() {
    use studio_hybrid::model::PropDriver;
    let p = Proportions::ink_tall();
    let mut s = t03_handoff(&p).unwrap();
    let c = s.take.contacts.iter_mut().find(|c| c.id == "grip.A").unwrap();
    c.range.start = Fps::F24.frame_to_tick(24);
    let PropDriver::Curve { keys } = &mut s.take.props[0].drivers[0].driver else {
        panic!("nguồn đầu của hộp phải là đường cong");
    };
    keys[0].transform.translation.z = -0.6;
    let (_, ch) = solve_with(&s.library(), &s.take, SolveOptions::default(), &CheckConfig::default());
    let depth = ch.metric(checks::NON_PENETRATION, "prop.depth").unwrap();
    assert!(depth.max > 0.6, "{depth:?}");
    assert_eq!(depth.worst_frame, Some(0));
    let pen: Vec<_> = ch
        .issues()
        .filter(|i| i.code == codes::PENETRATION && i.ids[1] == BOX)
        .collect();
    assert_eq!(pen.len(), 1, "một đợt xuyên là một lỗi: {pen:#?}");
    assert_eq!(pen[0].worst_frame, Some(0));
    assert_eq!(pen[0].range.unwrap().start, Fps::F24.frame_to_tick(0));
    for i in ch.issues().filter(|i| i.code == codes::PROP_FLOATING) {
        assert!(i.evidence.iter().all(|e| !e.contains("inf")), "{i:?}");
        assert!(i.range.unwrap().start > Fps::F24.frame_to_tick(0), "{i:?}");
    }
}

/// Ngưỡng ghi trong số đo là ngưỡng HIỆU LỰC (min với tolerance khai báo), trùng ngưỡng xét lỗi.
#[test]
fn metric_threshold_is_the_effective_threshold() {
    let p = Proportions::ink_tall();
    let creep = WalkOptions {
        creep: 0.0065,
        ..WalkOptions::default()
    };
    let (_, _, ch) = walk(&p, creep, false);
    let m = ch.metric(checks::FOOT_LOCK, "drift.sole").unwrap();
    assert_eq!(m.threshold, Some(0.005));
    assert!(m.max > m.threshold.unwrap());
    assert!(ch.has_code(codes::FOOT_SLIDE));
    let (_, _, ch) = handoff(&p, HandoffOptions::default());
    let grip = ch.metric(checks::CONTACT_RESIDUAL, "grip.position").unwrap();
    assert_eq!(grip.threshold, Some(0.005), "tolerance.position của fixture là 5 mm");
}

/// Điểm khởi động: giải tiếp từ điểm đã lưu trùng bit với giải từ đầu take; điểm sai bị từ chối.
#[test]
fn checkpoints_resume_bit_identically() {
    use studio_hybrid::solve::{solve_checkpoints, solve_take_from};
    for (take, lib) in [
        {
            let s = t03_handoff(&Proportions::chibi()).unwrap();
            (s.take.clone(), s.library())
        },
        {
            let w = t01_walk(&Proportions::ink_tall()).unwrap();
            (w.take.clone(), w.library())
        },
    ] {
        let opts = SolveOptions::default();
        let full = solve_take(&lib, &take, take.range, Fps::F24).unwrap();
        let cps = solve_checkpoints(&lib, &take, Fps::F24, opts, 24, take.range.end).unwrap();
        assert_eq!(cps[0].frame, 0);
        assert!(cps.windows(2).all(|w| w[1].frame - w[0].frame == 24));
        let cp = cps.iter().rev().find(|c| c.frame <= 80).unwrap();
        assert!(!cp.bends.is_empty(), "phải có chi đang chạy IK ở khung {}", cp.frame);
        // Điểm khởi động đọc lại được từ JSON.
        let text = serde_json::to_string(cp).unwrap();
        let back: studio_hybrid::solve::SolveCheckpoint = from_str_strict(&text).unwrap();
        assert_eq!(&back, cp);
        let range = TickRange::from_frames(Fps::F24, 80, 90);
        let part = solve_take_from(&lib, &take, range, Fps::F24, opts, Some(&back)).unwrap();
        for f in &part.frames {
            assert_eq!(Some(f), full.frame(f.frame), "khung {}", f.frame);
        }
        // Điểm khởi động sau đầu khoảng, hoặc khác tùy chọn: từ chối.
        let late = TickRange::from_frames(Fps::F24, cp.frame - 1, cp.frame + 1);
        let err = solve_take_from(&lib, &take, late, Fps::F24, opts, Some(cp)).unwrap_err();
        assert_eq!(err.code, codes::BAD_RANGE);
        let other = SolveOptions {
            enforce_supports: false,
        };
        let err = solve_take_from(&lib, &take, range, Fps::F24, other, Some(cp)).unwrap_err();
        assert_eq!(err.code, codes::BAD_REFERENCE);
    }
}

/// Lời giải đọc lại được: TakeSolution → JSON → TakeSolution không đổi.
#[test]
fn solution_round_trips_through_json() {
    let s = t03_handoff(&Proportions::ink_tall()).unwrap();
    let sol = solve_take(&s.library(), &s.take, s.take.range, Fps::F24).unwrap();
    let text = serde_json::to_string(&sol).unwrap();
    // Đọc bằng bộ phân tích làm tròn đúng của `canon` để trùng từng bit.
    let back: TakeSolution = from_str_strict(&text).unwrap();
    assert_eq!(back, sol);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["frames"][50]["actors"]["lan"]["limbs"]["arm_right"]["driver"]["kind"], "target");
}


/// Giới hạn cổ tay/cẳng tay khai sai bị kiểm tĩnh bắt: miền không chứa 0 (`BAD_RANGE`), trục không
/// trực giao (`BAD_VECTOR`), khớp không có trong rig (`BAD_REFERENCE`).
#[test]
fn wrist_and_forearm_limits_are_validated() {
    use studio_hybrid::model::JointLimit;
    use studio_hybrid::validate::validate_character;
    let s = t03_handoff(&Proportions::ink_tall()).unwrap();
    let base = s.characters[0].clone();
    let codes_of = |c: &studio_hybrid::model::Character| {
        let mut v: Vec<String> = validate_character(c, None)
            .into_iter()
            .filter(|i| i.code != "VIEW_MISSING")
            .map(|i| i.code)
            .collect();
        v.sort();
        v
    };
    assert!(codes_of(&base).is_empty(), "{:?}", codes_of(&base));
    let swing = base
        .joint_limits
        .iter()
        .position(|l| matches!(l, JointLimit::Swing { .. }))
        .expect("rig có giới hạn cổ tay");
    let twist = base
        .joint_limits
        .iter()
        .position(|l| matches!(l, JointLimit::Twist { .. }))
        .expect("rig có giới hạn xoắn cẳng tay");
    let mut c = base.clone();
    if let JointLimit::Swing { flex_deg, .. } = &mut c.joint_limits[swing] {
        *flex_deg = [10.0, 80.0];
    }
    assert_eq!(codes_of(&c), ["BAD_RANGE"]);
    let mut c = base.clone();
    if let JointLimit::Swing { dev_axis, .. } = &mut c.joint_limits[swing] {
        *dev_axis = Vec3::new(0.6, 0.0, 0.8);
    }
    assert_eq!(codes_of(&c), ["BAD_VECTOR"]);
    let mut c = base.clone();
    if let JointLimit::Twist { range_deg, .. } = &mut c.joint_limits[twist] {
        *range_deg = [5.0, 85.0];
    }
    assert_eq!(codes_of(&c), ["BAD_RANGE"]);
    let mut c = base.clone();
    if let JointLimit::Twist { joint, .. } = &mut c.joint_limits[twist] {
        *joint = "elbow.X".into();
    }
    assert_eq!(codes_of(&c), ["BAD_REFERENCE"]);
}
