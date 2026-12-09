//! Chọn tranh theo góc, hình bù, lòng tay/ngón và NEED_DRAWING (M2 bước II, E06).
//!
//! Tranh là tranh thử do dự án sở hữu (sinh bằng mã, chưa duyệt mỹ thuật), đưa vào thư viện qua
//! `TestArt::selection_drawings` (không điểm ảnh): bộ chọn chỉ đọc góc, miền, lớp, mốc và hình bù.
use std::collections::BTreeMap;

use studio_hybrid::art::order::check_order;
use studio_hybrid::art::plan::{plan_checks, plan_start_frame, plan_view, plan_view_raw, ViewPlan};
use studio_hybrid::art::request::{build_requests, group_needs, request_id, yaw_band};
use studio_hybrid::art::select::{
    select_frame, ChoiceReason, NeedKind, RenderPurpose, SelectOptions, SelectionState,
    FLICKER_WINDOW_FRAMES,
};
use studio_hybrid::contract::DrawingRequestContract;
use studio_hybrid::fixture::art::{
    dress_character, dress_prop, test_art, ArtFaults, ArtLook, CastMember, TestArt,
};
use studio_hybrid::fixture::scenes::{t03_handoff, t03_with, HandoffOptions, HandoffScene, Proportions};
use studio_hybrid::issue::{CheckStatus, Severity};
use studio_hybrid::model::{
    Approval, BodySide, HybridShot, LayerOrderRule, LayerRef, MirrorPolicy, RightState, Take,
};
use studio_hybrid::projection::{project_shots, ProjectOptions, ShotFrame};
use studio_hybrid::solve::solve_take;
use studio_hybrid::validate::{check_of, checks};
use studio_hybrid::{Library, TickRange, Transform, Vec3};

struct Case {
    lib: Library,
    take: Take,
    shots: Vec<HybridShot>,
    frames: Vec<ShotFrame>,
}

fn art_for(p: &Proportions, faults: &ArtFaults) -> (Library, Take, Vec<HybridShot>, TestArt) {
    art_for_scene(t03_handoff(p).unwrap(), p, faults)
}

fn art_for_scene(
    s: HandoffScene,
    p: &Proportions,
    faults: &ArtFaults,
) -> (Library, Take, Vec<HybridShot>, TestArt) {
    let look = ArtLook::of(p);
    let lan = dress_character(&s.characters[0], BodySide::Right, look);
    let minh = dress_character(&s.characters[1], BodySide::Left, look);
    let prop = dress_prop(&s.prop, look);
    let art = test_art(
        look,
        p,
        &[
            CastMember {
                character: &lan,
                camera_side: BodySide::Right,
            },
            CastMember {
                character: &minh,
                camera_side: BodySide::Left,
            },
        ],
        Some(&prop),
        faults,
    )
    .unwrap();
    let lib = Library {
        characters: vec![lan, minh],
        props: vec![prop],
        styles: vec![s.style.clone(), art.style.clone()],
        drawings: art.selection_drawings(),
        assets: vec![art.selection_asset()],
        ..Default::default()
    };
    (lib, s.take, s.shots, art)
}

fn case(p: &Proportions) -> Case {
    case_with(p, |_| {})
}

/// T03 với dữ liệu nắm cũ (bàn tay chĩa xuống, nắm hai mặt bên hộp — socket có vùng ngón): vẫn
/// là ca duy nhất có luật lòng tay sau hộp/ngón trước hộp, nên các test luật ngón dùng nó.
fn case_side_grip(p: &Proportions, edit: impl FnOnce(&mut Library)) -> Case {
    let opt = HandoffOptions {
        grip_hand_down: true,
        ..HandoffOptions::default()
    };
    let (mut lib, take, shots, _) =
        art_for_scene(t03_with(p, &opt).unwrap(), p, &ArtFaults::default());
    edit(&mut lib);
    let frames = project(&lib, &take, &shots);
    Case {
        lib,
        take,
        shots,
        frames,
    }
}

fn case_with(p: &Proportions, edit: impl FnOnce(&mut Library)) -> Case {
    let (mut lib, take, shots, _) = art_for(p, &ArtFaults::default());
    edit(&mut lib);
    let frames = project(&lib, &take, &shots);
    Case {
        lib,
        take,
        shots,
        frames,
    }
}

fn project(lib: &Library, take: &Take, shots: &[HybridShot]) -> Vec<ShotFrame> {
    let sol = solve_take(lib, take, take.range, take.fps).unwrap();
    project_shots(lib, take, &sol, shots, &ProjectOptions::default()).unwrap()
}

fn plan(c: &Case) -> ViewPlan {
    plan_view(&c.lib, &c.take, &c.shots, &c.frames, None, &SelectOptions::default())
}

fn drawing_at(plan: &ViewPlan, frame: i64, entity: &str, region: &str) -> Option<String> {
    plan.frame(frame)?
        .regions
        .iter()
        .find(|r| r.entity == entity && r.region == region)?
        .drawing
        .clone()
}

fn codes(plan: &ViewPlan) -> Vec<String> {
    let mut v: Vec<String> = plan.issues.iter().map(|i| i.code.clone()).collect();
    v.sort();
    v.dedup();
    v
}

/// Quay camera của shot quanh điểm nhìn: `azimuth` từ −Y về +X (độ), `elevation` lên trên.
fn orbit(shot: &mut HybridShot, azimuth_deg: f64, elevation_deg: f64) {
    let key = &mut shot.camera.keys[0];
    let t = key.transform.clone();
    let forward = t.rotation.rotate(Vec3::new(0.0, 0.0, -1.0));
    let dist = 5.0;
    let target = t.translation + forward * dist;
    let (a, e) = (azimuth_deg.to_radians(), elevation_deg.to_radians());
    let eye = target + Vec3::new(a.sin() * e.cos(), -a.cos() * e.cos(), e.sin()) * dist;
    key.transform = Transform::look_at(eye, target, Vec3::Z).unwrap();
}

/// Tranh mong đợi cho tay gần theo luật trễ, dựng lại độc lập từ góc gập (straight [0,100],
/// bent [85,150], trễ 3°, đầu shot ưu tiên tranh có correctiveOf).
fn expected_arm(frames: &[&ShotFrame], actor: &str, chain: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut cur: Option<&'static str> = None;
    let mut shot = String::new();
    for f in frames {
        let flex = f.actor(actor).unwrap().limbs[chain].flex_deg;
        if f.shot != shot {
            cur = None;
            shot = f.shot.clone();
        }
        let ok = |d: &str, m: f64| match d {
            "straight" => flex <= 100.0 + m,
            _ => flex >= 85.0 - m,
        };
        cur = match cur {
            Some(d) if ok(d, 3.0) => Some(d),
            _ if ok("bent", 0.0) => Some("bent"),
            _ => Some("straight"),
        };
        out.push(cur.unwrap());
    }
    out
}

// ---------------------------------------------------------------------------------------------
// T03: hai shot × hai tỷ lệ

#[test]
fn t03_two_shots_two_proportions_pick_expected_drawings() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let c = case(&p);
        let plan = plan(&c);
        assert_eq!(plan.frames.len(), 96, "{}", p.name);
        assert!(plan.needs.is_empty(), "{}: {:?}", p.name, plan.needs.first());
        let shots: Vec<&str> = plan.frames.iter().map(|f| f.shot.as_str()).collect();
        assert!(shots.contains(&"s01") && shots.contains(&"s02"));
        let frames: Vec<&ShotFrame> = c.frames.iter().collect();
        let lan_arm = expected_arm(&frames, "lan", "arm_right");
        let minh_arm = expected_arm(&frames, "minh", "arm_left");
        for (i, f) in plan.frames.iter().enumerate() {
            let n = f.frame;
            let at = |e: &str, r: &str| drawing_at(&plan, n, e, r).unwrap();
            assert_eq!(at("lan", "torso"), "lan.torso.side@1");
            assert_eq!(at("lan", "head"), "lan.head.side@1");
            assert_eq!(at("minh", "torso"), "minh.torso.side@1");
            assert_eq!(at("box", "box"), "box.front@1");
            let lan_hand = if n < 48 { "grip" } else { "open" };
            assert_eq!(at("lan", "hand.R"), format!("lan.hand.R.side.{lan_hand}@1"), "f{n}");
            let minh_hand = if n < 36 { "open" } else { "grip" };
            assert_eq!(at("minh", "hand.L"), format!("minh.hand.L.side.{minh_hand}@1"), "f{n}");
            assert_eq!(at("lan", "arm.R"), format!("lan.arm.R.side.{}@1", lan_arm[i]), "f{n}");
            assert_eq!(at("minh", "arm.L"), format!("minh.arm.L.side.{}@1", minh_arm[i]), "f{n}");
            // Tay xa không gập (0°) → tranh tay xa duy nhất.
            assert_eq!(at("lan", "arm.L"), "lan.arm.L.side@1");
            assert!(f.regions.iter().all(|r| !r.mirrored && r.need.is_none()));
        }
        let results = plan_checks(&plan);
        assert_eq!(results[0].name, checks::VIEW_DOMAIN_COVERAGE);
        assert_eq!(
            results[0].status,
            CheckStatus::Validated,
            "{}: {:?}",
            results[0].detail,
            results[0].issues.iter().map(|i| (&i.code, &i.ids)).collect::<Vec<_>>()
        );
        assert_eq!(results[1].name, checks::LAYER_PLAN);
        assert_eq!(results[1].status, CheckStatus::Validated, "{}", results[1].detail);
        let sw = results[0]
            .metrics
            .iter()
            .find(|m| m.name == "regionSwitchesInWindow")
            .unwrap();
        assert!(sw.max <= 1.0, "{}: {}", p.name, sw.max);
    }
}

#[test]
fn deep_flex_uses_bent_drawing_and_reports_active_correctives() {
    // ink_tall: tay phải của Lan duỗi xuống ~60° rồi gập lại ~106° → đổi straight → bent một lần
    // mỗi chiều, với hình bù elbow.bulge/elbow.deep của tranh duỗi hoạt động trong dải.
    let c = case(&Proportions::ink_tall());
    let plan = plan(&c);
    let arm: Vec<(i64, String, ChoiceReason, Vec<String>)> = plan
        .frames
        .iter()
        .map(|f| {
            let r = f.regions.iter().find(|r| r.entity == "lan" && r.region == "arm.R").unwrap();
            (f.frame, r.drawing.clone().unwrap(), r.reason, r.correctives.clone())
        })
        .collect();
    let switches: Vec<i64> = arm
        .windows(2)
        .filter(|w| w[0].1 != w[1].1 && w[0].0 + 1 == w[1].0 && plan.frame(w[0].0).unwrap().shot == plan.frame(w[1].0).unwrap().shot)
        .map(|w| w[1].0)
        .collect();
    assert_eq!(switches.len(), 2, "{switches:?}");
    for (f, d, reason, correctives) in &arm {
        let flex = c.frames.iter().find(|x| x.frame == *f).unwrap().actor("lan").unwrap().limbs
            ["arm_right"]
            .flex_deg;
        if d.contains("straight") && flex > 85.0 {
            assert!(correctives.contains(&"elbow.deep".to_string()), "f{f} {flex}");
            assert_eq!(*reason, ChoiceReason::Kept, "f{f}");
        }
        if d.contains("bent") {
            assert!(flex >= 82.0, "f{f} {flex}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Trễ: không nháy quanh ngưỡng

fn set_flex(frames: &mut [ShotFrame], actor: &str, chain: &str, values: &[f64]) {
    for (f, v) in frames.iter_mut().zip(values) {
        let a = f.actors.iter_mut().find(|a| a.id == actor).unwrap();
        a.limbs.get_mut(chain).unwrap().flex_deg = *v;
    }
}

fn set_yaw(frames: &mut [ShotFrame], actor: &str, values: &[f64]) {
    for (f, v) in frames.iter_mut().zip(values) {
        let a = f.actors.iter_mut().find(|a| a.id == actor).unwrap();
        for view in &mut a.views {
            view.yaw_deg = *v;
        }
    }
}

#[test]
fn pose_oscillating_around_threshold_does_not_flicker() {
    let mut c = case(&Proportions::ink_tall());
    // Shot s01 (khung 0..40): từ 90° xuống 70° (đổi sang straight), rồi dao động 98↔102.5 quanh
    // biên 100° của straight (trễ 3° → chỉ rời khi > 103°).
    let mut v: Vec<f64> = (0..10).map(|i| 90.0 - 2.0 * i as f64).collect();
    v.extend((0..30).map(|i| if i % 2 == 0 { 98.0 } else { 102.5 }));
    set_flex(&mut c.frames[..40], "lan", "arm_right", &v);
    let plan = plan(&c);
    let ds: Vec<String> = (0..40).map(|f| drawing_at(&plan, f, "lan", "arm.R").unwrap()).collect();
    let first_straight = ds.iter().position(|d| d.contains("straight")).unwrap();
    assert!(ds[first_straight..].iter().all(|d| d.contains("straight")), "{ds:?}");
    assert!(!codes(&plan).contains(&"SELECTION_FLICKER".to_string()));
    let results = plan_checks(&plan);
    let sw = results[0].metrics.iter().find(|m| m.name == "regionSwitchesInWindow").unwrap();
    assert!(sw.max <= 1.0);
}

#[test]
fn pose_jumping_across_both_bands_is_reported_as_flicker() {
    // Ca lỗi: góc nhảy 70↔110 mỗi khung (vượt cả dải trễ) → đổi tranh mỗi khung → SELECTION_FLICKER.
    let mut c = case(&Proportions::ink_tall());
    let v: Vec<f64> = (0..40).map(|i| if i % 2 == 0 { 70.0 } else { 110.0 }).collect();
    set_flex(&mut c.frames[..40], "lan", "arm_right", &v);
    let plan = plan(&c);
    let flicker: Vec<_> = plan.issues.iter().filter(|i| i.code == "SELECTION_FLICKER").collect();
    assert!(!flicker.is_empty());
    assert_eq!(flicker[0].severity, Severity::Review);
    assert!(flicker[0].ids.contains(&"arm.R".to_string()));
    let results = plan_checks(&plan);
    assert_eq!(results[0].status, CheckStatus::Review);
    let sw = results[0].metrics.iter().find(|m| m.name == "regionSwitchesInWindow").unwrap();
    assert!(sw.max as i64 >= FLICKER_WINDOW_FRAMES - 1, "{}", sw.max);
}

#[test]
fn view_oscillating_around_domain_edge_keeps_view() {
    // q [15,55] / side [55,125], trễ 5°: vào từ 40° (q), dao động 52↔58 → vẫn q; vượt 60° → side.
    let mut c = case(&Proportions::ink_tall());
    let mut v: Vec<f64> = vec![40.0; 4];
    v.extend((0..30).map(|i| if i % 2 == 0 { 52.0 } else { 58.0 }));
    v.extend([61.0; 6]);
    set_yaw(&mut c.frames[..40], "lan", &v);
    let plan = plan(&c);
    for f in 0..34 {
        assert_eq!(drawing_at(&plan, f, "lan", "torso").unwrap(), "lan.torso.q@1", "f{f}");
    }
    for f in 34..40 {
        assert_eq!(drawing_at(&plan, f, "lan", "torso").unwrap(), "lan.torso.side@1", "f{f}");
    }
    let notes: Vec<_> = plan.issues.iter().filter(|i| i.code == "VIEW_SWITCH_IN_SHOT").collect();
    assert!(!notes.is_empty() && notes.iter().all(|i| i.severity == Severity::Note));
    assert!(!codes(&plan).contains(&"SELECTION_FLICKER".to_string()));
}

// ---------------------------------------------------------------------------------------------
// NEED_DRAWING và phiếu yêu cầu vẽ

#[test]
fn high_camera_outside_domain_needs_drawing_with_frame_and_angle() {
    let mut c = case(&Proportions::ink_tall());
    orbit(&mut c.shots[1], 0.0, 60.0);
    c.frames = project(&c.lib, &c.take, &c.shots);
    let plan = plan(&c);
    // s01 không đổi: không thiếu tranh nào.
    assert!(plan.needs.iter().all(|n| n.frame >= 40));
    let torso: Vec<_> = plan
        .needs
        .iter()
        .filter(|n| n.entity == "lan" && n.region == "torso")
        .collect();
    assert_eq!(torso.len(), 56);
    assert_eq!((torso[0].frame, torso[55].frame), (40, 95));
    for n in &torso {
        assert_eq!(n.kind, NeedKind::View);
        assert!((n.pitch_deg - 60.0).abs() < 0.5, "{}", n.pitch_deg);
        assert!((n.yaw_deg - 90.0).abs() < 0.5, "{}", n.yaw_deg);
        assert!((n.outside_deg - 25.0).abs() < 0.5, "{}", n.outside_deg);
        assert_eq!(n.nearest.as_deref(), Some("body.side"));
    }
    let issue = plan
        .issues
        .iter()
        .find(|i| i.code == "NEED_DRAWING" && i.ids[1..3] == ["lan".to_string(), "torso".to_string()])
        .unwrap();
    assert_eq!(issue.severity, Severity::Block);
    assert_eq!(issue.range, Some(TickRange::from_frames(c.take.fps, 40, 96)));
    assert_eq!(issue.worst_frame, Some(40));
    let results = plan_checks(&plan);
    assert_eq!(results[0].status, CheckStatus::NeedDrawing);
    assert_eq!(check_of("NEED_DRAWING"), checks::VIEW_DOMAIN_COVERAGE);

    let requests = build_requests(&c.lib, &c.take, &plan.needs);
    let r = requests
        .iter()
        .find(|r| r.id == request_id("lan", "torso", NeedKind::View, 40, 95))
        .unwrap();
    assert_eq!(r.id, "need-lan-torso-view-0040-0095");
    assert_eq!(r.range, TickRange::from_frames(c.take.fps, 40, 96));
    let d = r.domain.as_ref().unwrap();
    assert_eq!(d.pitch_deg, [55.0, 65.0]);
    assert_eq!(d.yaw_deg, [85.0, 95.0]);
    assert_eq!(r.frames, vec![40, 67, 95]);
    assert!(r.view.contains("nhìn từ trên cao"), "{}", r.view);
    assert!(r.anchors.iter().any(|a| a.starts_with("hip") || a.starts_with("chest") || !a.is_empty()));
    // Mỗi (thực thể, vùng) thiếu ở s02 có đúng một phiếu.
    let groups = group_needs(&plan.needs);
    assert_eq!(groups.len(), requests.len());
    // Hợp đồng snake_case: khứ hồi qua JSON chặt và về lại runtime.
    for r in &requests {
        let k = DrawingRequestContract::from_request(r, c.take.fps).unwrap();
        let text = serde_json::to_string(&k).unwrap();
        let back: DrawingRequestContract = serde_json::from_str(&text).unwrap();
        assert_eq!(back, k);
        let rt = back.to_request(c.take.fps).unwrap();
        assert_eq!((rt.id.as_str(), rt.range, &rt.anchors), (r.id.as_str(), r.range, &r.anchors));
        assert_eq!(k.span[0], r.frames[0]);
    }
}

#[test]
fn three_quarter_camera_picks_q_for_lan_and_needs_back_view_for_minh() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let mut c = case(&p);
        for shot in &mut c.shots {
            orbit(shot, 45.0, 0.0);
        }
        c.frames = project(&c.lib, &c.take, &c.shots);
        let plan = plan(&c);
        for f in &plan.frames {
            let at = |e: &str, r: &str| drawing_at(&plan, f.frame, e, r);
            assert_eq!(at("lan", "torso").as_deref(), Some("lan.torso.q@1"), "{} f{}", p.name, f.frame);
            assert_eq!(at("lan", "head").as_deref(), Some("lan.head.q@1"));
            assert_eq!(at("minh", "torso"), None);
        }
        let minh: Vec<_> = plan.needs.iter().filter(|n| n.entity == "minh" && n.region == "torso").collect();
        assert_eq!(minh.len(), 96);
        assert!(minh.iter().all(|n| n.kind == NeedKind::View && (n.yaw_deg + 135.0).abs() < 0.5));
        // Hai shot → hai phiếu cho cùng vùng (phiếu không vắt qua cú cắt).
        let reqs = build_requests(&c.lib, &c.take, &plan.needs);
        let torso: Vec<_> = reqs.iter().filter(|r| r.id.starts_with("need-minh-torso-view")).collect();
        assert_eq!(torso.len(), 2);
        assert!(torso[0].view.contains("ba phần tư sau, bên trái"), "{}", torso[0].view);
    }
}

#[test]
fn entity_without_any_drawing_gets_one_whole_entity_ticket() {
    let c = case_with(&Proportions::chibi(), |lib| {
        lib.drawings.retain(|d| !d.id.starts_with("minh."));
    });
    let plan = plan(&c);
    let minh: Vec<_> = plan.needs.iter().filter(|n| n.entity == "minh").collect();
    assert_eq!(minh.len(), 96);
    assert!(minh.iter().all(|n| n.region == "all"));
    let reqs = build_requests(&c.lib, &c.take, &plan.needs);
    let r = reqs.iter().find(|r| r.id.starts_with("need-minh-all-view-0000")).unwrap();
    assert!(r.anchors.iter().any(|a| a.starts_with("grip.")), "{:?}", r.anchors);
}

#[test]
fn pose_outside_every_band_needs_pose_drawing() {
    // Thu hẹp miền tranh gập của Lan còn [85, 95]: chibi gập tới ~109° → NEED_DRAWING(pose).
    let c = case_with(&Proportions::chibi(), |lib| {
        for d in lib.drawings.iter_mut().filter(|d| d.id == "lan.arm.R.side.bent") {
            d.domain.poses[0].angle_deg = [85.0, 95.0];
        }
    });
    let plan = plan(&c);
    let pose: Vec<_> = plan.needs.iter().filter(|n| n.kind == NeedKind::Pose).collect();
    assert!(!pose.is_empty());
    assert!(pose.iter().all(|n| n.entity == "lan" && n.region == "arm.R"));
    assert!(pose.iter().all(|n| n.joints["elbow.R"] > 98.0));
    let reqs = build_requests(&c.lib, &c.take, &plan.needs);
    let r = reqs.iter().find(|r| r.id.contains("arm.R-pose")).unwrap();
    let poses = &r.domain.as_ref().unwrap().poses;
    assert_eq!(poses[0].joint, "elbow.R");
    assert!(poses[0].angle_deg[1] >= 110.0, "{:?}", poses[0].angle_deg);
}

#[test]
fn missing_grip_drawing_needs_grip_drawing() {
    let c = case_with(&Proportions::ink_tall(), |lib| {
        lib.drawings.retain(|d| d.id != "lan.hand.R.side.grip");
    });
    let plan = plan(&c);
    let grip: Vec<i64> = plan
        .needs
        .iter()
        .filter(|n| n.kind == NeedKind::Grip)
        .map(|n| n.frame)
        .collect();
    assert_eq!(grip, (0..48).collect::<Vec<_>>());
    let reqs = build_requests(&c.lib, &c.take, &plan.needs);
    let r = reqs.iter().find(|r| r.id == "need-lan-hand.R-grip-0000-0039").unwrap();
    assert_eq!(r.domain.as_ref().unwrap().grips[0].socket, "grip.R");
}

// ---------------------------------------------------------------------------------------------
// Gương

fn behind_box(p: &Proportions, policy: MirrorPolicy) -> ViewPlan {
    let mut c = case_with(p, |lib| {
        for d in lib.drawings.iter_mut().filter(|d| d.id == "box.front") {
            d.mirror_policy = policy;
        }
    });
    // Camera ở +Y nhìn về −Y: thấy mặt sau hộp (box.back = gương của box.front).
    for shot in &mut c.shots {
        orbit(shot, 180.0, 0.0);
    }
    c.frames = project(&c.lib, &c.take, &c.shots);
    plan(&c)
}

#[test]
fn mirror_allowed_flips_source_drawing() {
    let plan = behind_box(&Proportions::ink_tall(), MirrorPolicy::Allow);
    let r = plan.frames[0].regions.iter().find(|r| r.entity == "box").unwrap();
    assert_eq!(r.view.as_deref(), Some("box.back"));
    assert_eq!(r.drawing.as_deref(), Some("box.front@1"));
    assert!(r.mirrored);
    let used = plan.issues.iter().find(|i| i.code == "MIRROR_USED").unwrap();
    assert_eq!(used.severity, Severity::Note);
}

#[test]
fn mirror_forbidden_never_flips() {
    let plan = behind_box(&Proportions::ink_tall(), MirrorPolicy::Forbid);
    for f in &plan.frames {
        let r = f.regions.iter().find(|r| r.entity == "box").unwrap();
        assert!(!r.mirrored);
        assert_eq!(r.drawing, None);
        assert_eq!(r.need, Some(NeedKind::Mirror));
        assert!(f.layers.iter().all(|l| !l.mirrored));
    }
    assert!(codes(&plan).contains(&"MIRROR_FORBIDDEN".to_string()));
    assert!(!codes(&plan).contains(&"MIRROR_USED".to_string()));
    let review = behind_box(&Proportions::ink_tall(), MirrorPolicy::Review);
    let used = review.issues.iter().find(|i| i.code == "MIRROR_USED").unwrap();
    assert_eq!(used.severity, Severity::Review);
}

// ---------------------------------------------------------------------------------------------
// Lớp: lòng tay sau hộp, ngón trước hộp

fn pos(layers: &[studio_hybrid::art::order::LayerSlot], e: &str, r: &str, l: &str) -> usize {
    layers
        .iter()
        .position(|s| s.entity == e && s.region == r && s.layer == l)
        .unwrap()
}

/// T03 sạch: lòng tay áp mặt trước hộp (phía máy), socket không có vùng ngón nên cả bàn tay
/// (lòng và ngón) nằm trước hộp theo độ sâu, không có luật ngón nào.
#[test]
fn front_grip_hand_is_wholly_in_front_of_the_box() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let c = case(&p);
        let plan = plan(&c);
        let mut checked = 0;
        for f in &plan.frames {
            assert!(f.fingers.is_empty(), "{} f{}", p.name, f.frame);
            let bx = pos(&f.layers, "box", "box", "box");
            for (hand, region, on) in [("lan", "hand.R", f.frame < 48), ("minh", "hand.L", f.frame >= 36)] {
                if !on {
                    continue;
                }
                assert!(pos(&f.layers, hand, region, "palm") > bx, "{} f{}", p.name, f.frame);
                assert!(pos(&f.layers, hand, region, "fingers") > bx, "{} f{}", p.name, f.frame);
                checked += 1;
            }
            assert!(check_order("t", f.frame, &f.layers, &f.fingers).is_empty());
        }
        assert_eq!(checked, 48 + 60);
    }
}

#[test]
fn gripping_hand_palm_behind_box_fingers_in_front() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let c = case_side_grip(&p, |_| {});
        let plan = plan(&c);
        let mut checked = 0;
        for f in &plan.frames {
            let bx = pos(&f.layers, "box", "box", "box");
            for (hand, region, on) in [("lan", "hand.R", f.frame < 48), ("minh", "hand.L", f.frame >= 36)] {
                if !on {
                    continue;
                }
                assert!(pos(&f.layers, hand, region, "palm") < bx, "{} f{}", p.name, f.frame);
                assert!(pos(&f.layers, hand, region, "fingers") > bx, "{} f{}", p.name, f.frame);
                checked += 1;
            }
            assert!(check_order("t", f.frame, &f.layers, &f.fingers).is_empty());
        }
        assert_eq!(checked, 48 + 60);
    }
}

#[test]
fn fingers_behind_box_is_caught() {
    let c = case_side_grip(&Proportions::ink_tall(), |_| {});
    let plan = plan(&c);
    // Thứ tự sai đưa từ ngoài vào (ví dụ renderer tự xếp theo độ sâu thô): ngón dưới hộp.
    let f = plan.frame(10).unwrap();
    let mut wrong = f.layers.clone();
    let fingers = wrong.remove(pos(&wrong, "lan", "hand.R", "fingers"));
    let bx = pos(&wrong, "box", "box", "box");
    wrong.insert(bx, fingers);
    let issues = check_order("t03@1", 10, &wrong, &f.fingers);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "FINGER_ORDER");
    assert_eq!(issues[0].severity, Severity::Block);
    assert!(issues[0].evidence[0].contains("ngón fingers nằm sau vật"), "{:?}", issues[0].evidence);
    assert_eq!(check_of("FINGER_ORDER"), checks::LAYER_PLAN);
}

#[test]
fn shot_rule_putting_box_over_fingers_is_a_cycle_and_fingers_stay_in_front() {
    let mut c = case_side_grip(&Proportions::ink_tall(), |_| {});
    let fps = c.take.fps;
    c.shots[0].layer_order.push(LayerOrderRule {
        range: TickRange::from_frames(fps, 0, 40),
        front: LayerRef {
            owner: "box".into(),
            layer: "box".into(),
        },
        behind: LayerRef {
            owner: "lan".into(),
            layer: "fingers.front".into(),
        },
        region: None,
        reason: "luật sai cố ý".into(),
    });
    let plan = plan(&c);
    let cycle: Vec<_> = plan.issues.iter().filter(|i| i.code == "LAYER_ORDER_CYCLE").collect();
    assert_eq!(cycle.len(), 1);
    assert_eq!(cycle[0].range, Some(TickRange::from_frames(fps, 0, 40)));
    for f in plan.frames.iter().filter(|f| f.frame < 40) {
        assert!(pos(&f.layers, "lan", "hand.R", "fingers") > pos(&f.layers, "box", "box", "box"));
    }
    let results = plan_checks(&plan);
    assert_eq!(results[1].status, CheckStatus::Failed);
}

#[test]
fn shot_rule_against_depth_is_noted_and_obeyed() {
    let mut c = case(&Proportions::ink_tall());
    let fps = c.take.fps;
    // Đầu của Minh (xa hơn tay gần của Lan? không: cùng độ sâu thân) đặt trước tay xa của Lan.
    c.shots[0].layer_order.push(LayerOrderRule {
        range: TickRange::from_frames(fps, 0, 10),
        front: LayerRef {
            owner: "lan".into(),
            layer: "arm.L".into(),
        },
        behind: LayerRef {
            owner: "lan".into(),
            layer: "torso".into(),
        },
        region: None,
        reason: "tay xa vẽ đè thân".into(),
    });
    let plan = plan(&c);
    let f = plan.frame(5).unwrap();
    assert!(pos(&f.layers, "lan", "arm.L", "sleeve") > pos(&f.layers, "lan", "torso", "shirt"));
    let f = plan.frame(20).unwrap();
    assert!(pos(&f.layers, "lan", "arm.L", "sleeve") < pos(&f.layers, "lan", "torso", "shirt"));
    let note = plan.issues.iter().find(|i| i.code == "LAYER_RULE_OVERRIDES_DEPTH").unwrap();
    assert_eq!(note.severity, Severity::Note);
}

#[test]
fn grip_drawing_without_finger_layer_needs_layers() {
    let c = case_side_grip(&Proportions::ink_tall(), |lib| {
        for d in lib.drawings.iter_mut().filter(|d| d.id == "lan.hand.R.side.grip") {
            for l in &mut d.layers {
                if l.surface == "fingers.front" {
                    l.surface = "fingers".into();
                }
            }
        }
    });
    let plan = plan(&c);
    let need: Vec<_> = plan.needs.iter().filter(|n| n.kind == NeedKind::Layers).collect();
    assert_eq!(need.len(), 48);
    assert!(need.iter().all(|n| n.layers == vec!["fingers.front".to_string()]));
    // Tranh vẫn được dùng (vùng có hình), nhưng không có ràng buộc ngón nào thỏa.
    assert_eq!(drawing_at(&plan, 0, "lan", "hand.R").as_deref(), Some("lan.hand.R.side.grip@1"));
    let reqs = build_requests(&c.lib, &c.take, &plan.needs);
    let r = reqs.iter().find(|r| r.id.contains("hand.R-layers")).unwrap();
    assert!(r.layers.contains(&"fingers.front".to_string()));
    assert!(r.acceptance.iter().any(|a| a.contains("Lớp ngón")));
}

// ---------------------------------------------------------------------------------------------
// Hình bù đã duyệt, phía gập, quyền

#[test]
fn approved_replacement_is_preferred_over_kept_drawing() {
    let c = case_with(&Proportions::ink_tall(), |lib| {
        for d in lib.drawings.iter_mut().filter(|d| d.id == "lan.arm.R.side.straight") {
            for k in d.correctives.iter_mut().filter(|k| k.id == "elbow.deep") {
                k.approved = true;
            }
        }
    });
    let plan = plan(&c);
    let base = plan_view(
        &case(&Proportions::ink_tall()).lib,
        &c.take,
        &c.shots,
        &c.frames,
        None,
        &SelectOptions::default(),
    );
    let mut replaced = 0;
    for f in &plan.frames {
        let r = f.regions.iter().find(|r| r.entity == "lan" && r.region == "arm.R").unwrap();
        let flex = c.frames.iter().find(|x| x.frame == f.frame).unwrap().actor("lan").unwrap().limbs
            ["arm_right"]
            .flex_deg;
        if flex >= 85.0 {
            assert_eq!(r.drawing.as_deref(), Some("lan.arm.R.side.bent@1"), "f{} {flex}", f.frame);
        }
        if r.reason == ChoiceReason::Replacement {
            replaced += 1;
        }
    }
    assert!(replaced >= 1);
    // Không duyệt: tranh duỗi được giữ trong dải trễ (khung 56..62 của ink_tall).
    assert_eq!(drawing_at(&base, 58, "lan", "arm.R").as_deref(), Some("lan.arm.R.side.straight@1"));
    assert_eq!(drawing_at(&plan, 58, "lan", "arm.R").as_deref(), Some("lan.arm.R.side.bent@1"));
}

#[test]
fn bend_side_mismatch_is_blocked_but_nearest_drawing_kept() {
    let c = case_with(&Proportions::chibi(), |lib| {
        for d in lib.drawings.iter_mut().filter(|d| d.id.starts_with("lan.arm.R.side.")) {
            for p in &mut d.domain.poses {
                p.bend_sign = p.bend_sign.map(|s| -s);
            }
        }
    });
    let plan = plan(&c);
    let bend: Vec<_> = plan.issues.iter().filter(|i| i.code == "BEND_SIDE_MISMATCH").collect();
    assert!(!bend.is_empty());
    assert_eq!(bend[0].severity, Severity::Block);
    assert!(drawing_at(&plan, 0, "lan", "arm.R").is_some());
    assert_eq!(plan_checks(&plan)[0].status, CheckStatus::Failed);
}

#[test]
fn rights_gate_by_purpose() {
    // Export: bộ tranh thử là draft → mọi tranh bị loại → NEED_DRAWING(excluded), RIGHTS_EXCLUDED.
    let c = case(&Proportions::chibi());
    let export = plan_view(
        &c.lib,
        &c.take,
        &c.shots,
        &c.frames,
        None,
        &SelectOptions {
            purpose: RenderPurpose::Export,
        },
    );
    assert!(export.frames[0].regions.iter().all(|r| r.need == Some(NeedKind::Excluded)));
    assert!(codes(&export).contains(&"RIGHTS_EXCLUDED".to_string()));
    assert_eq!(plan_checks(&export)[0].status, CheckStatus::NeedDrawing);
    // Export với tài sản đã duyệt, đủ quyền → chọn bình thường.
    let ok = case_with(&Proportions::chibi(), |lib| lib.assets[0].approval = Approval::Approved);
    let export_ok = plan_view(
        &ok.lib,
        &ok.take,
        &ok.shots,
        &ok.frames,
        None,
        &SelectOptions {
            purpose: RenderPurpose::Export,
        },
    );
    assert!(export_ok.needs.is_empty());
    // Preview: adapt chưa rõ → dùng kèm RIGHTS_UNKNOWN; adapt = no → bị loại.
    let unknown = case_with(&Proportions::chibi(), |lib| lib.assets[0].rights.adapt = RightState::Unknown);
    let p = plan(&unknown);
    assert!(p.needs.is_empty());
    let ru = p.issues.iter().find(|i| i.code == "RIGHTS_UNKNOWN").unwrap();
    assert_eq!(ru.severity, Severity::Review);
    let no = case_with(&Proportions::chibi(), |lib| lib.assets[0].rights.adapt = RightState::No);
    let p = plan(&no);
    assert!(p.frames[0].regions.iter().all(|r| r.need == Some(NeedKind::Excluded)));
}

// ---------------------------------------------------------------------------------------------
// Tất định, đoạn con, điểm tiếp tục

#[test]
fn plan_is_deterministic_bytes() {
    let c = case(&Proportions::ink_tall());
    let a = serde_json::to_vec(&plan(&c)).unwrap();
    let c2 = case(&Proportions::ink_tall());
    let b = serde_json::to_vec(&plan(&c2)).unwrap();
    assert_eq!(a, b);
}

#[test]
fn sub_range_from_shot_start_or_checkpoint_matches_full_plan() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let c = case(&p);
        let full = plan(&c);
        let fps = c.take.fps;
        // Đoạn con [50, 70): giải lại từ đầu shot chứa khung 50 (s02 bắt đầu ở 40).
        let start = plan_start_frame(&c.shots, fps, 50);
        assert_eq!(start, 40);
        let range = TickRange::from_frames(fps, start, 70);
        let sol = solve_take(&c.lib, &c.take, range, fps).unwrap();
        let frames = project_shots(&c.lib, &c.take, &sol, &c.shots, &ProjectOptions::default()).unwrap();
        let (sub, raw) = plan_view_raw(&c.lib, &c.take, &c.shots, &frames, None, &SelectOptions::default());
        let keep: Vec<i64> = (50..70).collect();
        let sub = sub.restricted(&keep, fps, &raw);
        for f in &sub.frames {
            assert_eq!(Some(f), full.frame(f.frame), "{} f{}", p.name, f.frame);
        }
        assert_eq!(sub.frames.len(), 20);
        // Điểm tiếp tục: [40, 55) rồi [55, 96) từ endState → đúng kế hoạch cả take.
        let s02: Vec<ShotFrame> = c.frames.iter().filter(|f| f.frame >= 40).cloned().collect();
        let a = plan_view(&c.lib, &c.take, &c.shots, &s02[..15], None, &SelectOptions::default());
        let b = plan_view(
            &c.lib,
            &c.take,
            &c.shots,
            &s02[15..],
            Some(&a.end_state),
            &SelectOptions::default(),
        );
        for f in a.frames.iter().chain(&b.frames) {
            assert_eq!(Some(f), full.frame(f.frame), "{} f{}", p.name, f.frame);
        }
        // Trạng thái JSON khứ hồi được.
        let text = serde_json::to_string(&a.end_state).unwrap();
        let back: SelectionState = serde_json::from_str(&text).unwrap();
        assert_eq!(back, a.end_state);
    }
}

#[test]
fn new_shot_resets_state() {
    let c = case(&Proportions::ink_tall());
    let mut state = SelectionState::default();
    let mut reasons = BTreeMap::new();
    for f in &c.frames[38..42] {
        let (choice, next) = select_frame(&c.lib, &c.take, f, &state, &SelectOptions::default());
        reasons.insert(f.frame, choice.region("lan", "torso").unwrap().reason);
        state = next;
    }
    assert_eq!(reasons[&39], ChoiceReason::Kept);
    assert_eq!(reasons[&40], ChoiceReason::ShotStart);
    assert_eq!(reasons[&41], ChoiceReason::Kept);
}

#[test]
fn request_contract_rejects_bad_requests() {
    let c = case(&Proportions::ink_tall());
    let mut cc = case(&Proportions::ink_tall());
    orbit(&mut cc.shots[1], 0.0, 60.0);
    cc.frames = project(&cc.lib, &cc.take, &cc.shots);
    let plan = plan(&cc);
    let reqs = build_requests(&c.lib, &c.take, &plan.needs);
    let mut r = reqs[0].clone();
    r.anchors.clear();
    let e = DrawingRequestContract::from_request(&r, c.take.fps).unwrap_err();
    assert_eq!(e[0].code, "BAD_VALUE");
    let mut r = reqs[0].clone();
    r.range.end = r.range.end + 1;
    let e = DrawingRequestContract::from_request(&r, c.take.fps).unwrap_err();
    assert_eq!(e[0].code, "BAD_RANGE");
    // Miền yaw vắt qua ±180 được gỡ quấn đúng.
    assert_eq!(yaw_band(&[178.0, -178.0]), [170.0, 190.0]);
}

// ---------------------------------------------------------------------------------------------
// Hồi quy review M2

#[test]
fn review_m2_drawing_domain_narrower_than_view_needs_drawing() {
    // Đúng đắn 4: miền riêng của tranh hẹp hơn miền góc tranh → không dùng tranh ngoài miền.
    let c = case_with(&Proportions::ink_tall(), |lib| {
        for d in lib.drawings.iter_mut().filter(|d| d.id == "lan.torso.side") {
            d.domain.yaw_deg = [170.0, 171.0];
        }
    });
    let plan = plan(&c);
    let torso: Vec<_> = plan
        .needs
        .iter()
        .filter(|n| n.entity == "lan" && n.region == "torso")
        .collect();
    assert_eq!(torso.len(), plan.frames.len());
    assert!(torso.iter().all(|n| n.kind == NeedKind::View));
    for f in &plan.frames {
        assert_eq!(drawing_at(&plan, f.frame, "lan", "torso"), None);
    }
    // Vùng khác không bị ảnh hưởng.
    assert_eq!(drawing_at(&plan, 0, "lan", "head").as_deref(), Some("lan.head.side@1"));
}

#[test]
fn review_m2_plan_correctives_match_deformer_weight() {
    // Đúng đắn 2: kế hoạch chỉ liệt kê hình bù có k(θ) > 0 — cùng quy tắc với bộ biến dạng.
    let c = case(&Proportions::ink_tall());
    let plan = plan(&c);
    let mut seen = 0;
    for f in &plan.frames {
        let frame = c.frames.iter().find(|x| x.frame == f.frame).unwrap();
        for r in f.regions.iter().filter(|r| !r.correctives.is_empty()) {
            let id = r.drawing.as_deref().unwrap().split('@').next().unwrap();
            let d = c.lib.drawings.iter().find(|d| d.id == id).unwrap();
            for cid in &r.correctives {
                let corr = d.correctives.iter().find(|x| &x.id == cid).unwrap();
                let actor = frame.actor(&r.entity).unwrap();
                let ch = c.lib.characters.iter().find(|x| x.id == r.entity).unwrap();
                let theta = studio_hybrid::art::select::joint_angles(ch, actor)[&corr.joint];
                let k = studio_hybrid::art::deform::corrective_weight(corr, theta);
                assert!(k > 0.0, "f{} {cid} θ={theta} k={k}", f.frame);
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "ca T03 người cao phải có hình bù hoạt động");
    // Hình bù chưa duyệt: bản xem thử ghi chú; bản xuất KHÔNG áp và báo review.
    let notes: Vec<_> = plan.issues.iter().filter(|i| i.code == "CORRECTIVE_NOT_APPROVED").collect();
    assert!(!notes.is_empty() && notes.iter().all(|i| i.severity == Severity::Note));
    let export = plan_view(
        &c.lib,
        &c.take,
        &c.shots,
        &c.frames,
        None,
        &SelectOptions {
            purpose: RenderPurpose::Export,
        },
    );
    let unapproved: Vec<String> = c
        .lib
        .drawings
        .iter()
        .flat_map(|d| d.correctives.iter().filter(|x| !x.approved).map(|x| x.id.clone()))
        .collect();
    for f in &export.frames {
        for r in &f.regions {
            assert!(r.correctives.iter().all(|x| !unapproved.contains(x)), "f{}", f.frame);
        }
    }
}
