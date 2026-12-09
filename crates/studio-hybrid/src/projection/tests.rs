//! Test của bước chiếu: số ghim của fixture, ca cài lỗi (đổi trục, đổi bên, lệch khung) và các
//! phép kiểm `PROJECTION` / `AXIS_SIDE` / `CUT_CONTINUITY`.
use super::*;
use crate::clock::{Fps, TickRange};
use crate::fixture::scenes::{t03_handoff, t03_with, HandoffOptions, HandoffScene, Proportions};
use crate::fixture::transfer;
use crate::fixture::world::{build_world, DiagramMap, LabWorld};
use crate::issue::{CheckStatus, Severity, ValidationReport};
use crate::math::Quat;
use crate::model::{ActionAxis, Interp, TransformKey};
use crate::solve::{solve_take, TakeSolution};
use crate::validate::checks;

fn lab() -> (LabWorld, TakeSolution) {
    let world = build_world(&transfer(), &DiagramMap::declared()).unwrap();
    let sol = solve_take(&world.library(), &world.take, world.take.range, world.fps).unwrap();
    (world, sol)
}

fn handoff(p: &Proportions, opt: &HandoffOptions) -> (HandoffScene, TakeSolution) {
    let s = t03_with(p, opt).unwrap();
    let sol = solve_take(&s.library(), &s.take, s.take.range, s.take.fps).unwrap();
    (s, sol)
}

/// Trục lan → minh trên mọi shot, phía khai báo `side`.
fn with_axis(shots: &mut [HybridShot], side: AxisSide) {
    for s in shots {
        s.axis = Some(ActionAxis {
            from: StagePoint::Entity { id: "lan".into() },
            to: StagePoint::Entity { id: "minh".into() },
            side,
        });
    }
}

fn status(ch: &crate::solve::SolutionChecks, name: &str) -> CheckStatus {
    ch.result(name).unwrap().status
}

/// Áp `f` lên mọi vị trí thế giới của lời giải (gốc, khớp, socket, vật, tiếp xúc): dùng để cài lỗi
/// vào dữ liệu trước khi chiếu.
fn mutate(sol: &TakeSolution, f: impl Fn(Vec3) -> Vec3) -> TakeSolution {
    let mut out = sol.clone();
    let move_t = |t: &mut Transform| t.translation = f(t.translation);
    for w in &mut out.frames {
        for a in w.actors.values_mut() {
            move_t(&mut a.root);
            a.bones.values_mut().for_each(move_t);
            a.sockets.values_mut().for_each(move_t);
        }
        for p in w.props.values_mut() {
            move_t(&mut p.transform);
        }
        for c in &mut w.contacts {
            move_t(&mut c.source);
            move_t(&mut c.goal);
        }
    }
    out
}

fn project_all(
    lib: &Library,
    take: &Take,
    sol: &TakeSolution,
    shots: &[HybridShot],
) -> Vec<ShotFrame> {
    project_shots(lib, take, sol, shots, &ProjectOptions::default()).unwrap()
}

#[test]
fn box_projects_through_both_cameras_to_the_pinned_pixels_of_the_lab_world() {
    let (world, sol) = lab();
    let lib = world.library();
    let shots = world.shots();
    assert_eq!(shots.len(), 2);
    let frames = project_all(&lib, &world.take, &sol, &shots);
    assert_eq!(frames.len(), 96);
    for frame in [0, 36, 47, 48, 74, 95] {
        let center = world.prop_transform(frame).unwrap().translation;
        // Mỗi khung qua CẢ HAI camera: s01 1080 px / 1,6 m = 675 px/m, tâm ảnh ở z = 0,4;
        // s02 1200 px/m, z = 0,35 (cùng số ghim với `fixture::world`).
        for (shot, scale, z0) in [(&shots[0], 675.0, 0.4), (&shots[1], 1200.0, 0.35)] {
            let f = project_frame(
                &lib,
                &world.take,
                sol.frame(frame).unwrap(),
                shot,
                &ProjectOptions::default(),
            )
            .unwrap();
            let got = f.prop("box").unwrap().center;
            assert!(got.world.distance(center) < 1e-9, "khung {frame}: lời giải lệch fixture");
            let px = got.px.unwrap();
            let want = [960.0 + center.x * scale, 540.0 - (center.z - z0) * scale];
            assert!((px[0] - want[0]).abs() < 1e-9, "khung {frame} {}: {px:?}", shot.id);
            assert!((px[1] - want[1]).abs() < 1e-9, "khung {frame} {}: {px:?}", shot.id);
            assert!((got.depth.unwrap() - 5.0).abs() < 1e-9 && got.in_frame);
        }
        // Khung chiếu theo shot chứa nó.
        let own = &frames[frame as usize];
        assert_eq!(own.shot, if frame < 40 { "s01" } else { "s02" });
    }
    let at36 = frames[36].prop("box").unwrap().center.px.unwrap();
    assert!((at36[0] - 960.0).abs() < 1e-9 && (at36[1] - 573.75).abs() < 1e-9, "{at36:?}");
    // Xem 540p: cùng điểm, tọa độ co đúng một nửa, độ sâu giữ nguyên.
    let half = ProjectOptions {
        image: Some(ImageSize {
            width: 960,
            height: 540,
        }),
    };
    let small = project_frame(&lib, &world.take, sol.frame(36).unwrap(), &shots[0], &half).unwrap();
    let p = small.prop("box").unwrap().center.px.unwrap();
    assert!((p[0] - 480.0).abs() < 1e-9 && (p[1] - 573.75 / 2.0).abs() < 1e-9);
    assert_eq!(small.image.width, 960);
}

#[test]
fn axis_swap_side_swap_and_off_by_one_frame_are_caught_by_the_pixel_gate() {
    let (world, sol) = lab();
    let lib = world.library();
    let shots = world.shots();
    let reference = project_all(&lib, &world.take, &sol, &shots);
    let same = diff_pixels(&reference, &project_all(&lib, &world.take, &sol, &shots));
    assert!(same.passes() && same.max_px == 0.0, "{same:?}");
    // Dưới ngưỡng: dời mọi điểm 0,4 px của camera s01 (≈ 0,6 mm) vẫn đạt max(1 px, 0,003h).
    let nudged = mutate(&sol, |p| p + Vec3::new(0.4 / 675.0, 0.0, 0.0));
    let d = diff_pixels(&reference, &project_all(&lib, &world.take, &nudged, &shots));
    assert!(d.passes(), "{d:?}");
    assert!(d.max_px > 0.3 && d.max_px < 1.0, "{d:?}");
    // Ca sai trục: dữ liệu ghi Y lên thay vì Z lên.
    let swapped = mutate(&sol, |p| Vec3::new(p.x, p.z, p.y));
    let d = diff_pixels(&reference, &project_all(&lib, &world.take, &swapped, &shots));
    assert!(!d.passes() && d.failures > 0, "{d:?}");
    assert!(d.max_px > 100.0, "{d:?}");
    // Ca sai bên: lật trái/phải (gương qua mặt phẳng YZ).
    let mirrored = mutate(&sol, |p| Vec3::new(-p.x, p.y, p.z));
    let d = diff_pixels(&reference, &project_all(&lib, &world.take, &mirrored, &shots));
    assert!(!d.passes() && d.failures > 0, "{d:?}");
    assert!(d.max_px > 100.0, "{d:?}");
    // Ca lệch một khung: dữ liệu khung k+1 được ghi dưới số khung k.
    let mut late = sol.clone();
    for k in 0..late.frames.len() - 1 {
        let (frame, tick) = (sol.frames[k].frame, sol.frames[k].tick);
        late.frames[k] = sol.frames[k + 1].clone();
        late.frames[k].frame = frame;
        late.frames[k].tick = tick;
    }
    late.frames.pop();
    let d = diff_pixels(&reference, &project_all(&lib, &world.take, &late, &shots));
    assert!(!d.passes() && d.failures > 0, "{d:?}");
    let (worst_frame, _, _) = d.worst.clone().unwrap();
    assert!(
        (12..35).contains(&worst_frame) || (47..74).contains(&worst_frame),
        "khung tệ nhất phải nằm trong đoạn có chuyển động: {d:?}"
    );
    // Khung cuối không có cặp ở `late`: tính là thiếu, không bị bỏ qua.
    assert!(d.missing > 0, "{d:?}");
}

#[test]
fn clean_handoff_passes_projection_axis_and_cut_checks_on_both_proportions() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let (mut s, sol) = handoff(&p, &HandoffOptions::default());
        with_axis(&mut s.shots, AxisSide::Negative);
        let lib = s.library();
        let frames = project_all(&lib, &s.take, &sol, &s.shots);
        assert_eq!(frames.len(), 96);
        let ch = check_projection(&s.take, &s.shots, &frames);
        for name in [checks::PROJECTION, checks::AXIS_SIDE, checks::CUT_CONTINUITY] {
            assert_eq!(status(&ch, name), CheckStatus::Validated, "{} {name}: {ch:#?}", p.name);
        }
        assert!(ch.codes().is_empty(), "{:?}", ch.codes());
        let px = ch.metric(checks::PROJECTION, "contact.px").unwrap();
        assert!(px.samples > 0 && px.max < 1e-6, "{px:?}");
        assert!(px.threshold.unwrap() >= 1.0);
        let cut = ch.metric(checks::CUT_CONTINUITY, "cut.propAccel").unwrap();
        assert_eq!(cut.samples, 1);
        // h của rig trên ảnh: trực giao, H · ảnh.cao / height.
        let f0 = &frames[0];
        let lan = f0.actor("lan").unwrap();
        let height = match f0.camera.projection {
            Projection::Orthographic { height, .. } => height,
            _ => unreachable!(),
        };
        let want = p.height * 1080.0 / height;
        assert!((lan.height_px.unwrap() - want).abs() < 1e-9);
        assert!((lan.tolerance_px - (0.003 * want).max(1.0)).abs() < 1e-12);
        // Góc nhìn theo hệ thân: Lan nhìn +X nên camera ở −Y là bên PHẢI cô ấy (+90°); Minh nhìn
        // −X nên cùng camera là bên TRÁI anh ấy (−90°).
        let yaw = |actor: &str| {
            let v = &f0.actor(actor).unwrap().views;
            assert_eq!(v[0].space, ViewSpace::Body);
            v[0].yaw_deg
        };
        assert!((yaw("lan") - 90.0).abs() < 1e-6, "{}", yaw("lan"));
        assert!((yaw("minh") + 90.0).abs() < 1e-6, "{}", yaw("minh"));
        assert!(lan.screen_facing.unwrap() > 0.0);
        assert!(f0.actor("minh").unwrap().screen_facing.unwrap() < 0.0);
        // Ghi vào báo cáo: thay bản ghi NOT_RUN, giữ vị trí.
        let mut report = ValidationReport::default();
        report.not_run(checks::PROJECTION, "chưa");
        report.not_run(checks::AXIS_SIDE, "chưa");
        record_projection(&mut report, &s.take, &s.shots, &frames);
        assert_eq!(report.checks[0].name, checks::PROJECTION);
        assert_eq!(report.checks[0].status, CheckStatus::Validated);
        assert_eq!(report.check(checks::CUT_CONTINUITY).unwrap().status, CheckStatus::Validated);
    }
}

#[test]
fn changing_the_camera_only_reprojects_the_same_world_frame() {
    let (s, sol) = handoff(&Proportions::ink_tall(), &HandoffOptions::default());
    let lib = s.library();
    let world = sol.frame(39).unwrap();
    let a = project_frame(&lib, &s.take, world, &s.shots[0], &ProjectOptions::default()).unwrap();
    let b = project_frame(&lib, &s.take, world, &s.shots[1], &ProjectOptions::default()).unwrap();
    assert_ne!(a.camera, b.camera);
    let worlds = |f: &ShotFrame| -> Vec<Vec3> {
        let mut v: Vec<Vec3> = f
            .actors
            .iter()
            .flat_map(|a| a.bones.values().map(|b| b.at.world))
            .collect();
        v.extend(f.props.iter().map(|p| p.center.world));
        v
    };
    assert_eq!(worlds(&a), worlds(&b));
    let ids = |f: &ShotFrame| f.contacts.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&a), ids(&b));
    assert_eq!(a.prop("box").unwrap().holders, b.prop("box").unwrap().holders);
    assert_eq!(a.prop("box").unwrap().holders, vec!["lan", "minh"]);
    assert_ne!(
        a.prop("box").unwrap().center.px,
        b.prop("box").unwrap().center.px
    );
}

#[test]
fn wrong_declared_side_and_axis_crossing_at_the_cut_are_reported() {
    let p = Proportions::ink_tall();
    let (mut s, sol) = handoff(&p, &HandoffOptions::default());
    let lib = s.library();
    // Khai báo nhầm phía: camera thật ở phía negative.
    with_axis(&mut s.shots, AxisSide::Positive);
    let frames = project_all(&lib, &s.take, &sol, &s.shots);
    let ch = check_projection(&s.take, &s.shots, &frames);
    assert_eq!(status(&ch, checks::AXIS_SIDE), CheckStatus::Failed);
    assert_eq!(ch.codes(), vec![codes::AXIS_SIDE_MISMATCH.to_string()]);
    let issues: Vec<&Issue> = ch.issues().collect();
    assert_eq!(issues.len(), 2, "một lỗi gộp cho mỗi shot: {issues:#?}");
    assert_eq!(issues[0].range.unwrap().to_frames(Fps::F24).unwrap(), (0, 40));
    // Camera ở phương vị −90°: cách miền `positive` (1°, 179°) đúng 91°.
    let off = ch.metric(checks::AXIS_SIDE, "axis.offSideDeg").unwrap();
    assert!((off.max - 91.0).abs() < 1e-9, "{off:?}");
    // Shot thứ hai đặt camera sang phía bên kia (khai báo đúng phía mới): vượt trục tại cú cắt.
    with_axis(&mut s.shots[..1], AxisSide::Negative);
    with_axis(&mut s.shots[1..], AxisSide::Positive);
    let key = &mut s.shots[1].camera.keys[0].transform;
    let eye = key.translation;
    *key = Transform::look_at(
        Vec3::new(eye.x, -eye.y, eye.z),
        Vec3::new(eye.x, 0.0, eye.z),
        Vec3::Z,
    )
    .unwrap();
    let frames = project_all(&lib, &s.take, &sol, &s.shots);
    let ch = check_projection(&s.take, &s.shots, &frames);
    assert_eq!(status(&ch, checks::AXIS_SIDE), CheckStatus::Review);
    assert_eq!(status(&ch, checks::CUT_CONTINUITY), CheckStatus::Review);
    assert_eq!(
        ch.codes(),
        vec![codes::AXIS_CROSSED.to_string(), codes::CUT_SCREEN_FLIP.to_string()]
    );
    let crossed = ch.issues().find(|i| i.code == codes::AXIS_CROSSED).unwrap();
    assert_eq!(crossed.worst_frame, Some(40));
    assert_eq!(crossed.ids, vec!["t03-ink_tall@1", "s01", "s02"]);
    let flips = ch.issues().filter(|i| i.code == codes::CUT_SCREEN_FLIP).count();
    assert_eq!(flips, 2, "cả Lan và Minh đổi hướng trên màn hình");
}

#[test]
fn a_handoff_exactly_on_the_cut_needs_review() {
    let (mut s, sol) = handoff(&Proportions::chibi(), &HandoffOptions::default());
    s.shots[0].range = TickRange::from_frames(Fps::F24, 0, 48);
    s.shots[1].range = TickRange::from_frames(Fps::F24, 48, 96);
    let frames = project_all(&s.library(), &s.take, &sol, &s.shots);
    let ch = check_projection(&s.take, &s.shots, &frames);
    assert_eq!(status(&ch, checks::CUT_CONTINUITY), CheckStatus::Review);
    let i = ch.issues().find(|i| i.code == codes::CUT_HOLDER_CHANGE).unwrap();
    assert_eq!(i.worst_frame, Some(48));
    assert!(i.evidence.iter().any(|e| e.contains("before=[lan,minh] after=[minh]")), "{i:?}");
    assert_eq!(ch.codes(), vec![codes::CUT_HOLDER_CHANGE.to_string()]);
}

#[test]
fn copied_tall_layout_on_chibi_breaks_the_grip_on_the_image() {
    let opt = HandoffOptions {
        layout: Some(Proportions::ink_tall()),
        ..HandoffOptions::default()
    };
    let (s, sol) = handoff(&Proportions::chibi(), &opt);
    let frames = project_all(&s.library(), &s.take, &sol, &s.shots);
    let ch = check_projection(&s.take, &s.shots, &frames);
    assert_eq!(status(&ch, checks::PROJECTION), CheckStatus::Failed);
    assert!(ch.has_code(codes::LANDMARK_PIXEL_ERROR), "{:?}", ch.codes());
    let i = ch
        .issues()
        .find(|i| i.code == codes::LANDMARK_PIXEL_ERROR)
        .unwrap();
    assert_eq!(i.severity, Severity::Block);
    assert!(i.worst_frame.is_some() && i.range.is_some());
    let m = ch.metric(checks::PROJECTION, "contact.px").unwrap();
    assert!(m.max > m.threshold.unwrap(), "{m:?}");
}

#[test]
fn perspective_height_and_points_behind_the_camera() {
    let (mut s, sol) = handoff(&Proportions::ink_tall(), &HandoffOptions::default());
    let lib = s.library();
    let shot = &mut s.shots[0];
    shot.camera.projection = Projection::Perspective {
        fx: 1400.0,
        fy: 1400.0,
        cx: 960.0,
        cy: 540.0,
        near: 0.1,
        far: 50.0,
    };
    let world = sol.frame(0).unwrap();
    let f = project_frame(&lib, &s.take, world, shot, &ProjectOptions::default()).unwrap();
    let lan = f.actor("lan").unwrap();
    let depth = lan.reference_depth.unwrap();
    assert!((lan.height_px.unwrap() - 1400.0 * 1.65 / depth).abs() < 1e-9);
    // Camera phối cảnh đứng giữa hai người, nhìn về phía Minh: Lan nằm sau camera.
    shot.camera.keys = vec![TransformKey {
        tick: s.take.range.start,
        transform: Transform::look_at(
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::Z,
        )
        .unwrap(),
        interp: Interp::Hold,
    }];
    let shots = vec![shot.clone()];
    let frames = project_all(&lib, &s.take, &sol, &shots);
    assert_eq!(frames.len(), 40);
    assert!(frames[0].actor("lan").unwrap().root.px.is_none());
    let ch = check_projection(&s.take, &shots, &frames);
    assert_eq!(status(&ch, checks::PROJECTION), CheckStatus::Review);
    let i = ch
        .issues()
        .find(|i| i.code == codes::PROJECTION_FAILED && i.ids[2] == "lan")
        .unwrap();
    assert_eq!(i.range.unwrap().to_frames(Fps::F24).unwrap(), (0, 40));
    // Không có shot nào khai báo trục; chỉ một shot nên không có cú cắt.
    assert_eq!(status(&ch, checks::AXIS_SIDE), CheckStatus::NotRun);
    assert_eq!(status(&ch, checks::CUT_CONTINUITY), CheckStatus::NotRun);
    // Camera không có khóa: lỗi có mã, không chiếu bừa.
    let mut bare = shots[0].clone();
    bare.camera.keys.clear();
    let err = project_frame(&lib, &s.take, world, &bare, &ProjectOptions::default()).unwrap_err();
    assert_eq!(err.code, codes::BAD_CAMERA);
    let zero = ProjectOptions {
        image: Some(ImageSize {
            width: 0,
            height: 540,
        }),
    };
    let err = project_frame(&lib, &s.take, world, &shots[0], &zero).unwrap_err();
    assert_eq!(err.code, codes::BAD_CAMERA);
}

#[test]
fn axis_bearing_follows_the_top_view_sign_convention() {
    let (from, to) = (Vec3::ZERO, Vec3::X);
    // Camera ở −Y nhìn lên trục +X: ((+X) × (−Y))·Z < 0 → negative.
    let b = axis_bearing_deg(from, to, -Vec3::Y).unwrap();
    assert!((b + 90.0).abs() < 1e-12 && side_of_bearing(b) == AxisSide::Negative);
    let b = axis_bearing_deg(from, to, Vec3::Y).unwrap();
    assert!((b - 90.0).abs() < 1e-12 && side_of_bearing(b) == AxisSide::Positive);
    assert_eq!(side_of_bearing(0.5), AxisSide::OnAxis);
    assert_eq!(side_of_bearing(179.5), AxisSide::OnAxis);
    assert_eq!(side_of_bearing(-1.5), AxisSide::Negative);
    assert!(axis_bearing_deg(from, Vec3::Z, Vec3::Y).is_none(), "trục đứng suy biến");
    let q = Quat::from_yaw_deg(30.0);
    let b2 = axis_bearing_deg(from, q.rotate(to), q.rotate(-Vec3::Y)).unwrap();
    assert!((b2 + 90.0).abs() < 1e-9, "bất biến khi xoay cả cảnh quanh Z");
}

#[test]
fn landmark_export_is_deterministic_and_carries_both_cameras() {
    let (s, sol) = handoff(&Proportions::ink_tall(), &HandoffOptions::default());
    let lib = s.library();
    let mut frames = Vec::new();
    for frame in DEFAULT_LANDMARK_FRAMES {
        for shot in &s.shots {
            let w = sol.frame(frame).unwrap();
            frames.push(project_frame(&lib, &s.take, w, shot, &ProjectOptions::default()).unwrap());
        }
    }
    let doc = export_landmarks(&frames, Some("handoff"));
    let again = export_landmarks(&frames, Some("handoff"));
    assert_eq!(
        serde_json::to_string(&doc).unwrap(),
        serde_json::to_string(&again).unwrap()
    );
    assert_eq!(doc["schema"], LANDMARKS_SCHEMA);
    assert_eq!(doc["take"], "t03-ink_tall@1");
    assert_eq!(doc["cameras"].as_array().unwrap().len(), 2);
    let cam = &doc["cameras"][0];
    assert_eq!(cam["kind"], "orthographic");
    let height = cam["orthographic"]["height"].as_f64().unwrap();
    let scale = cam["orthographic"]["orthoScale"].as_f64().unwrap();
    assert!((scale - height * 1920.0 / 1080.0).abs() < 1e-12);
    let out = doc["frames"].as_array().unwrap();
    assert_eq!(out.len(), 6);
    assert_eq!(out[1]["frame"], 36);
    assert_eq!(out[1]["views"].as_array().unwrap().len(), 2);
    let px = &out[1]["views"][0]["pixels"]["box/center"];
    let want = frames[2].prop("box").unwrap().center.px.unwrap();
    assert_eq!(px[0].as_f64().unwrap(), want[0]);
    assert_eq!(px[1].as_f64().unwrap(), want[1]);
    assert!(out[1]["world"]["lan/socket/grip.R"].is_array());
    assert!(out[1]["world"]["box/corner/7"].is_array());
    assert_eq!(out[1]["views"][0]["quaternionXyzw"].as_array().unwrap().len(), 4);
    // Phối cảnh: tiêu cự và độ lệch tâm theo quy ước Blender ghi trong doc của module.
    let mut persp = frames[0].clone();
    persp.camera.projection = Projection::Perspective {
        fx: 1800.0,
        fy: 1800.0,
        cx: 1000.0,
        cy: 500.0,
        near: 0.1,
        far: 50.0,
    };
    let doc = export_landmarks(&[persp], None);
    let p = &doc["cameras"][0]["perspective"];
    assert_eq!(p["lensMm"].as_f64().unwrap(), 1800.0 * 36.0 / 1920.0);
    assert_eq!(p["shiftX"].as_f64().unwrap(), (960.0 - 1000.0) / 1920.0);
    assert_eq!(p["shiftY"].as_f64().unwrap(), (500.0 - 540.0) / 1920.0);
    assert_eq!(p["squarePixels"], true);
    let _ = t03_handoff(&Proportions::chibi()).unwrap();
}

/// Biến đổi 2D của khớp (cho renderer tranh M2): trục cục bộ trên ảnh khớp với sai phân của phép
/// chiếu, góc và độ co ngắn của đoạn cha → khớp đúng; khung đã chiếu đọc lại được từ JSON.
#[test]
fn bone_screen_transform_matches_the_projection_and_frames_round_trip() {
    let (mut s, sol) = handoff(&Proportions::ink_tall(), &HandoffOptions::default());
    let lib = s.library();
    let world = sol.frame(40).unwrap();
    let ortho = project_frame(&lib, &s.take, world, &s.shots[1], &ProjectOptions::default()).unwrap();
    let shot = &mut s.shots[0];
    shot.camera.projection = Projection::Perspective {
        fx: 1400.0,
        fy: 1400.0,
        cx: 900.0,
        cy: 560.0,
        near: 0.1,
        far: 50.0,
    };
    shot.camera.keys = vec![TransformKey {
        tick: s.take.range.start,
        transform: Transform::look_at(
            Vec3::new(2.5, -3.5, 1.6),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
        )
        .unwrap(),
        interp: Interp::Hold,
    }];
    let persp = project_frame(&lib, &s.take, world, shot, &ProjectOptions::default()).unwrap();
    for (f, cam) in [(&ortho, &s.shots[1]), (&persp, &s.shots[0])] {
        let pose = cam.camera.at(world.tick).unwrap();
        for (id, b) in &f.actor("lan").unwrap().bones {
            let t = world.actors["lan"].bones[id];
            let sc = b.screen.unwrap();
            // Sai phân trung tâm của phép chiếu theo từng trục cục bộ (1 mm).
            for (k, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                let d = t.rotation.rotate(axis) * 1e-3;
                let a = pose.project(t.translation + d).unwrap().px;
                let c = pose.project(t.translation - d).unwrap().px;
                let fd = [(a[0] - c[0]) / 2e-3, (a[1] - c[1]) / 2e-3];
                let err = (fd[0] - sc.axes_px[k][0]).hypot(fd[1] - sc.axes_px[k][1]);
                assert!(err < 1e-3, "{id} trục {k}: {err}");
            }
            if let (Some(p), Some(angle)) = (b.parent.as_ref(), sc.segment_angle_deg) {
                let pp = f.actor("lan").unwrap().bones[p].at.px.unwrap();
                let q = b.at.px.unwrap();
                let want = (q[1] - pp[1]).atan2(q[0] - pp[0]).to_degrees();
                assert!((angle - want).abs() < 1e-9);
                assert!(sc.segment_foreshortening.unwrap() > 0.0);
            }
        }
    }
    // Trực giao nhìn ngang: cẳng tay song song mặt ảnh thì độ co ngắn ≈ |cos| của góc với mặt ảnh.
    let fore = ortho.actor("lan").unwrap().bones["wrist.R"].screen.unwrap();
    assert!(fore.segment_foreshortening.unwrap() <= 1.0 + 1e-12);
    // JSON → ShotFrame không đổi (trừ lưới sơ đồ, không ghi ra JSON).
    let text = serde_json::to_string(&persp).unwrap();
    let mut back: ShotFrame = crate::canon::from_str_strict(&text).unwrap();
    for (a, b) in back.surfaces.iter_mut().zip(&persp.surfaces) {
        assert!(a.segments.is_empty());
        a.segments = b.segments.clone();
    }
    assert_eq!(back, persp);
}
