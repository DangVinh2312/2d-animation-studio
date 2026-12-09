//! Test hồi quy bổ sung cho lượt review mốc nền E01: các ca mà `review_fixes.rs` chưa khóa.
//!
//! Cùng cách làm: dựng trên thế giới của bài thử trao hộp, làm hỏng đúng một thứ, chỉ dùng API
//! công khai.
use studio_hybrid::canon;
use studio_hybrid::fixture::world::{build_world, fix_to_patch, DiagramMap, LabWorld};
use studio_hybrid::fixture::{fix, transfer};
use studio_hybrid::model::track::sample_angle;
use studio_hybrid::model::{
    AngleKey, Approval, ApprovalStamp, BodySide, BoxShape, ExposureRule, FootPart, HingeTrack,
    HybridManifest,
    HybridScene, IkTarget, Interp, LimbChain, Lock, LockTarget, PatchOp, Projection, PropDriver,
    PropDriverSpan, PropHinge, PropSocket, PropSocketKind, PropTrack, SupportSpan, SurfaceRef,
    Take, TargetKey, TargetSpace, V5Link,
};
use studio_hybrid::validate::{self, checks};
use studio_hybrid::{
    codes, query, Bundle, CheckStatus, Fps, Issue, Library, Pin, Quat, Severity, SocketRef, Tick,
    TickRange, Transform, Vec3,
};

fn world() -> LabWorld {
    build_world(&transfer(), &DiagramMap::declared()).unwrap()
}

fn frames(a: i64, b: i64) -> TickRange {
    TickRange::from_frames(Fps::F24, a, b)
}

fn codes_of(issues: &[Issue]) -> Vec<&str> {
    let mut v: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
    v.sort();
    v.dedup();
    v
}

fn take_issues(w: &LabWorld, edit: impl FnOnce(&mut Take)) -> Vec<Issue> {
    let mut take = w.take.clone();
    edit(&mut take);
    validate::validate_take(&take, Some(&w.library()))
}

fn pin<T: serde::Serialize>(id: &str, doc: &T) -> Pin {
    Pin {
        id: id.to_string(),
        version: 1,
        digest: canon::digest_of(doc).unwrap(),
    }
}

fn bundle_of(take: Take, library: Library, w: &LabWorld) -> Bundle {
    let mut manifest = HybridManifest::new(V5Link {
        project_id: "phim_1".into(),
        title: "Trao hộp".into(),
        fps: Fps::F24,
    });
    manifest.library.characters = library.characters.iter().map(|c| pin(&c.id, c)).collect();
    manifest.library.props = library.props.iter().map(|p| pin(&p.id, p)).collect();
    manifest.library.styles = library.styles.iter().map(|s| pin(&s.id, s)).collect();
    manifest.library.drawings = library.drawings.iter().map(|d| pin(&d.id, d)).collect();
    manifest.scenes.push(HybridScene {
        scene_id: "scene_handoff".into(),
        take: pin(&take.id, &take),
        take_range: take.range,
        shots: w.shots(),
        beats: vec![],
        approval: Approval::Draft,
        v5_scene_digest: None,
        approved_by: None,
    });
    Bundle {
        manifest,
        takes: vec![take],
        library,
        drafts: vec![],
    }
}

// ---------------------------------------------------------------------------------------------
// Vòng phụ thuộc và nguồn điều khiển
// ---------------------------------------------------------------------------------------------

#[test]
fn two_props_resting_on_each_other_form_a_cycle() {
    let w = world();
    let on = |owner: &str| PropDriver::Surface {
        surface: SurfaceRef {
            owner: Some(owner.into()),
            surface: "bottom".into(),
        },
        offset: Transform::IDENTITY,
    };
    let got = take_issues(&w, |t| {
        t.locks.clear();
        // Bỏ tiếp xúc (và sự kiện trỏ tới chúng) để chỉ còn quan hệ tựa giữa hai hộp.
        t.contacts.clear();
        t.events.clear();
        t.props[0].drivers[0].driver = on("box2");
        t.props.push(PropTrack {
            id: "box2".into(),
            prop: t.props[0].prop.clone(),
            drivers: vec![PropDriverSpan {
                range: frames(0, 96),
                driver: on("box"),
            }],
            hinges: vec![],
        });
    });
    assert_eq!(codes_of(&got), vec!["DRIVER_CYCLE"]);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (0, 96));
    assert_eq!(got[0].worst_frame, Some(0));
    assert!(got[0].ids.contains(&"box".to_string()) && got[0].ids.contains(&"box2".to_string()));
}

#[test]
fn an_ik_target_cannot_live_in_the_frame_of_the_socket_it_drives() {
    let w = world();
    let got = take_issues(&w, |t| {
        t.actors[1].ik_targets.push(IkTarget {
            id: "minh.self".into(),
            chain: LimbChain::ArmLeft,
            // Ngoài mọi tiếp xúc của tay trái Minh, để chỉ còn lỗi vòng.
            range: frames(0, 10),
            space: TargetSpace::Socket {
                socket: SocketRef::new("minh", "grip.L"),
            },
            keys: vec![TargetKey {
                tick: Tick(0),
                position: Vec3::ZERO,
                rotation: None,
                interp: Interp::Hold,
            }],
            pole: None,
            blend_in: Tick(0),
            blend_out: Tick(0),
            priority: 5,
        });
    });
    assert!(codes_of(&got).contains(&"DRIVER_CYCLE"), "{got:#?}");
    let cycle = got.iter().find(|i| i.code == "DRIVER_CYCLE").unwrap();
    assert_eq!(cycle.range.unwrap().to_frames(Fps::F24).unwrap(), (0, 10));
    assert_eq!(cycle.evidence, vec!["minh/ArmLeft"]);
}

#[test]
fn a_single_driver_starting_before_the_take_is_not_a_phantom_overlap() {
    let w = world();
    let got = take_issues(&w, |t| {
        t.locks.clear();
        t.props[0].drivers[0].range = frames(-1, 96);
    });
    assert_eq!(codes_of(&got), vec!["RANGE_OUT_OF_TAKE"]);
}

#[test]
fn gripping_the_socket_designed_for_the_other_hand_needs_review() {
    let w = world();
    // Lan nắm bằng tay phải; socket `right` của hộp được thiết kế cho tay trái.
    let got = take_issues(&w, |t| t.contacts[0].target = SocketRef::new("box", "right"));
    assert_eq!(codes_of(&got), vec!["GRIP_SIDE_MISMATCH"]);
    assert_eq!(got[0].severity, Severity::Review);
    assert_eq!(got[0].ids[1], "grip.A");
    assert_eq!(got[0].range, Some(w.take.contacts[0].range));
}

#[test]
fn a_support_span_needs_the_foot_marks_the_rig_declares() {
    let w = world();
    let got = take_issues(&w, |t| {
        t.actors[0].supports.push(SupportSpan {
            id: "lan.plant".into(),
            side: BodySide::Left,
            part: FootPart::Toe,
            range: frames(0, 48),
            surface: SurfaceRef {
                owner: None,
                surface: "floor".into(),
            },
            anchor: None,
            tolerance: 0.008,
        })
    });
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    assert_eq!(got[0].ids, vec!["transfer@1", "lan.plant", "lan@1"]);
    assert_eq!(got[0].evidence, vec!["Left.Toe"]);
}

// ---------------------------------------------------------------------------------------------
// Bản lề của đạo cụ
// ---------------------------------------------------------------------------------------------

/// Hộp có nắp: bản lề `lid` quay quanh trục Y ở mép trái trên, socket `lid.grip` trên nắp.
fn hinged(w: &LabWorld) -> (Take, Library) {
    let mut lib = w.library();
    let p = &mut lib.props[0];
    p.hinges.push(PropHinge {
        id: "lid".into(),
        parent: None,
        origin: Vec3::new(-0.16, 0.0, 0.095),
        axis: Vec3::Y,
        range_deg: [-110.0, 0.0],
        collision: Some(BoxShape {
            center: Vec3::new(0.0, 0.0, 0.1),
            half_extents: Vec3::new(0.16, 0.16, 0.005),
        }),
    });
    p.sockets.push(PropSocket {
        id: "lid.grip".into(),
        kind: PropSocketKind::Grip,
        offset: Vec3::new(0.16, 0.0, 0.105),
        rotation: Quat::IDENTITY,
        hand: None,
        hinge: Some("lid".into()),
    });
    let mut take = w.take.clone();
    let key = |frame: i64, angle_deg: f64| AngleKey {
        tick: Fps::F24.frame_to_tick(frame),
        angle_deg,
        interp: Interp::Linear,
    };
    take.props[0].hinges.push(HingeTrack {
        hinge: "lid".into(),
        keys: vec![key(60, 0.0), key(80, -90.0)],
    });
    (take, lib)
}

#[test]
fn hinge_tracks_are_checked_against_the_prop_and_drive_sockets_on_arcs() {
    let w = world();
    let (take, lib) = hinged(&w);
    assert_eq!(validate::validate_prop(&lib.props[0], None), vec![]);
    assert_eq!(validate::validate_take(&take, Some(&lib)), vec![]);

    // Góc theo tick: kẹp ngoài miền khóa, tuyến tính ở giữa.
    let angle = |f: i64| sample_angle(&take.props[0].hinges[0].keys, Fps::F24.frame_to_tick(f));
    assert_eq!((angle(0), angle(70), angle(95)), (Some(0.0), Some(-45.0), Some(-90.0)));
    assert!(sample_angle(&[], Tick(0)).is_none());

    // Socket trên nắp đi theo cung quanh trục bản lề: bán kính tới trục giữ nguyên ở mọi khung.
    let socket = SocketRef::new("box", "lid.grip");
    let pivot = lib.props[0].hinges[0].origin;
    let radius = lib.props[0].socket_local("lid.grip").unwrap().translation.distance(pivot);
    for f in [0, 60, 65, 70, 80, 95] {
        let tick = Fps::F24.frame_to_tick(f);
        let prop = query::prop_transform(&take, Some(&lib), "box", tick).unwrap();
        let grip = query::prop_socket_transform(&take, &lib, &socket, tick).unwrap();
        let in_prop = prop.inverse().unwrap().apply_point(grip.translation);
        assert!((in_prop.distance(pivot) - radius).abs() < 1e-12, "khung {f}");
    }
    // Mở −90° quanh +Y tại mép trái: điểm cách trục (0.32, 0, 0.01) đi tới (−0.01, 0, 0.32).
    let tick = Fps::F24.frame_to_tick(80);
    let prop = query::prop_transform(&take, Some(&lib), "box", tick).unwrap();
    let grip = query::prop_socket_transform(&take, &lib, &socket, tick).unwrap();
    let in_prop = prop.inverse().unwrap().apply_point(grip.translation);
    assert!(in_prop.distance(pivot + Vec3::new(-0.01, 0.0, 0.32)) < 1e-12, "{in_prop:?}");
    // Socket trên thân hộp không đổi theo góc nắp.
    let left = SocketRef::new("box", "left");
    let body = query::prop_socket_transform(&take, &lib, &left, tick).unwrap();
    assert_eq!(body, prop.compose(&lib.props[0].socket_local("left").unwrap()));
    let ghost = SocketRef::new("box", "ma");
    assert!(query::prop_socket_transform(&take, &lib, &ghost, tick).is_none());

    // Ca sai của take: góc vượt giới hạn, bản lề lạ, hai rãnh cho một bản lề, khóa lệch khung.
    let check = |edit: &dyn Fn(&mut Take)| {
        let mut t = take.clone();
        edit(&mut t);
        validate::validate_take(&t, Some(&lib))
    };
    let got = check(&|t| t.props[0].hinges[0].keys[1].angle_deg = -120.0);
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
    assert_eq!(got[0].ids, vec!["transfer@1", "box.hinges[0]", "lid"]);
    assert_eq!(got[0].worst_frame, Some(80));
    assert_eq!(got[0].evidence, vec!["angleDeg=-120 rangeDeg=[-110, 0]"]);
    let got = check(&|t| t.props[0].hinges[0].hinge = "door".into());
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    let got = check(&|t| {
        let twin = t.props[0].hinges[0].clone();
        t.props[0].hinges.push(twin);
    });
    assert_eq!(codes_of(&got), vec!["DUPLICATE_ID"]);
    let got = check(&|t| t.props[0].hinges[0].keys[0].tick = Tick(1));
    assert_eq!(codes_of(&got), vec!["TICK_OFF_FRAME"]);
    let got = check(&|t| t.props[0].hinges[0].keys.clear());
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);

    // Ca sai của đạo cụ.
    let prop_issues = |edit: &dyn Fn(&mut studio_hybrid::model::Prop)| {
        let mut p = lib.props[0].clone();
        edit(&mut p);
        validate::validate_prop(&p, None)
    };
    let got = prop_issues(&|p| p.hinges[0].range_deg = [10.0, 90.0]);
    assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
    let got = prop_issues(&|p| p.hinges[0].axis = Vec3::new(0.0, 2.0, 0.0));
    assert_eq!(codes_of(&got), vec!["BAD_VECTOR"]);
    let got = prop_issues(&|p| p.sockets.last_mut().unwrap().hinge = Some("door".into()));
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    let got = prop_issues(&|p| p.hinges[0].parent = Some("lid".into()));
    assert_eq!(codes_of(&got), vec!["BONE_CYCLE"]);
    let got = prop_issues(&|p| p.hinges[0].parent = Some("frame".into()));
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    let got = prop_issues(&|p| {
        let twin = p.hinges[0].clone();
        p.hinges.push(twin);
    });
    assert_eq!(codes_of(&got), vec!["DUPLICATE_ID"]);

    // Vùng quét cần bộ giải: báo cáo ghi rõ là chưa chạy.
    let report = validate::validate_bundle(&bundle_of(take, lib, &w), None);
    assert!(!report.has_blocking(), "{:#?}", report.issues);
    assert_eq!(report.check("SWEPT_VOLUME").unwrap().status, CheckStatus::NotRun);
}

// ---------------------------------------------------------------------------------------------
// Khóa, duyệt, camera
// ---------------------------------------------------------------------------------------------

fn face_drawing(version: u32) -> studio_hybrid::model::Drawing {
    let mut d: studio_hybrid::model::Drawing = canon::from_str_strict(
        r#"{"id": "lan.face", "version": 1, "owner": {"id": "lan", "version": 1},
            "view": "front", "region": "face",
            "asset": {"id": "a", "version": 1}, "style": {"id": "ink", "version": 1},
            "canvas": {"width": 8, "height": 8}, "referenceHeightPx": 400,
            "domain": {"yawDeg": [-15, 15], "pitchDeg": [-10, 10]},
            "mirrorPolicy": "forbid", "approval": "draft"}"#,
    )
    .unwrap();
    d.version = version;
    d
}

#[test]
fn a_drawing_lock_points_at_a_drawing_and_blocks_its_replacement() {
    let w = world();
    let mut lib = w.library();
    lib.drawings.push(face_drawing(1));
    lib.drawings.push(face_drawing(2));
    let lock = |drawing: &str| Lock {
        id: "keep.art".into(),
        target: LockTarget::Drawing {
            drawing: drawing.into(),
        },
        range: None,
        reason: "Tranh đã duyệt".into(),
        approver: "Đạo diễn".into(),
    };
    let mut take = w.take.clone();
    take.locks.push(lock("ghost.drawing"));
    let got = validate::validate_take(&take, Some(&lib));
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    assert_eq!(got[0].ids, vec!["transfer@1", "keep.art"]);
    assert_eq!(got[0].evidence, vec!["ghost.drawing"]);
    // Không có thư viện thì chưa tra được; không báo nhầm.
    assert_eq!(validate::validate_take(&take, None), vec![]);
    *take.locks.last_mut().unwrap() = lock("lan.face");
    assert_eq!(validate::validate_take(&take, Some(&lib)), vec![]);

    let mut patch = fix_to_patch(&fix(), &w, Some(canon::digest_of(&lib.drawings[0]).unwrap()));
    patch.protect.clear();
    patch.op = PatchOp::ReplaceDrawing {
        owner: "lan".into(),
        region: "face".into(),
        from: studio_hybrid::DocRef::new("lan.face", 1),
        to: studio_hybrid::DocRef::new("lan.face", 2),
    };
    let ctx = validate::PatchContext {
        take: &take,
        scene: None,
        library: Some(&lib),
    };
    let got = validate::validate_patch_in(&patch, &ctx);
    assert_eq!(codes_of(&got), vec!["PATCH_LOCKED"]);
    assert_eq!(got[0].ids, vec!["transfer.fix", "keep.art"]);
}

#[test]
fn contact_range_edits_cannot_leave_the_patch_scope_or_cross_a_lock() {
    let w = world();
    let mut take = w.take.clone();
    take.locks.push(Lock {
        id: "keep.grip".into(),
        target: LockTarget::Contact {
            contact: "grip.B".into(),
        },
        range: Some(frames(60, 96)),
        reason: String::new(),
        approver: String::new(),
    });
    let base = canon::digest_of(&take).unwrap();
    let patch = |scope: TickRange, new: TickRange| {
        let mut p = fix_to_patch(&fix(), &w, Some(base.clone()));
        p.protect.clear();
        p.range = scope;
        p.op = PatchOp::SetContactRange {
            contact: "grip.B".into(),
            range: new,
        };
        validate::validate_patch(&p, &take, &base)
    };
    // `grip.B` là [36, 96). Kéo đầu về 30 trong phạm vi [30, 40): chỉ các khung 30..36 đổi.
    assert_eq!(patch(frames(30, 40), frames(30, 96)), vec![]);
    // Cắt đuôi về 60 từ phạm vi [36, 48): các khung 60..96 đổi, nằm ngoài phạm vi và trong khóa.
    let got = patch(frames(36, 48), frames(0, 60));
    assert_eq!(codes_of(&got), vec!["PATCH_LOCKED", "PATCH_SCOPE"]);
    let scope: Vec<_> = got.iter().filter(|i| i.code == "PATCH_SCOPE").collect();
    assert_eq!(scope.len(), 2);
    assert_eq!(scope[0].range.unwrap().to_frames(Fps::F24).unwrap(), (0, 36));
    assert_eq!(scope[1].range.unwrap().to_frames(Fps::F24).unwrap(), (60, 96));
    let locked = got.iter().find(|i| i.code == "PATCH_LOCKED").unwrap();
    assert_eq!(locked.ids, vec!["transfer.fix", "keep.grip"]);
    assert_eq!(locked.range.unwrap().to_frames(Fps::F24).unwrap(), (60, 96));
    // Phạm vi đủ rộng nhưng phần bị gỡ vẫn nằm trong khoảng đã khóa.
    let got = patch(frames(0, 96), frames(36, 70));
    assert_eq!(codes_of(&got), vec!["PATCH_LOCKED"]);
    assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (70, 96));
}

#[test]
fn an_approved_scene_needs_approved_styles_and_drawings_too() {
    let w = world();
    let mut lib = w.library();
    for c in &mut lib.characters {
        c.approval = Approval::Approved;
    }
    for p in &mut lib.props {
        p.approval = Approval::Approved;
    }
    lib.drawings.push(face_drawing(1));
    let mut b = bundle_of(w.take.clone(), lib, &w);
    b.manifest.scenes[0].approval = Approval::Approved;
    b.manifest.scenes[0].v5_scene_digest = Some(canon::digest_bytes(b"scene"));
    b.manifest.scenes[0].approved_by = Some(ApprovalStamp {
        by: "Đạo diễn".into(),
        at: "2026-12-08T10:00:00+07:00".into(),
        note: String::new(),
    });
    let report = validate::validate_bundle(&b, None);
    let draft: Vec<&Issue> = report
        .issues_of(checks::APPROVAL)
        .filter(|i| i.message.contains("chưa duyệt"))
        .collect();
    assert_eq!(draft.len(), 1, "{:#?}", report.issues);
    assert_eq!(draft[0].code, codes::APPROVAL_INCOMPLETE);
    assert_eq!(draft[0].evidence, vec!["ink@1, lan.face@1"]);
    assert_eq!(report.check(checks::APPROVAL).unwrap().status, CheckStatus::Failed);
}

#[test]
fn exposure_holds_outside_the_style_need_review() {
    let w = world();
    let rule = |hold_frames: u32| ExposureRule {
        owner: "lan".into(),
        layer: Some("arm.R".into()),
        hold_frames,
        offset_frames: 0,
    };
    // Phong cách `ink` của fixture cho phép giữ 1, 2, 3 hoặc 6 khung.
    let mut b = bundle_of(w.take.clone(), w.library(), &w);
    b.manifest.scenes[0].shots[0].exposure = vec![rule(2)];
    let report = validate::validate_bundle(&b, None);
    assert!(!report.has_code("BAD_VALUE"), "{:#?}", report.issues);
    b.manifest.scenes[0].shots[0].exposure = vec![rule(4)];
    let report = validate::validate_bundle(&b, None);
    let got: Vec<&Issue> = report.issues.iter().filter(|i| i.code == "BAD_VALUE").collect();
    assert_eq!(got.len(), 1, "{:#?}", report.issues);
    assert_eq!(got[0].severity, Severity::Review);
    assert_eq!(
        got[0].ids,
        vec!["hybrid/project.json", "scene_handoff", "s01.exposure[0]", "ink@1"]
    );
    assert_eq!(got[0].evidence, vec!["holdFrames=4 exposureFrames=[1, 2, 3, 6]"]);
    assert_eq!(report.check(checks::VALUES).unwrap().status, CheckStatus::Review);
}

#[test]
fn a_principal_point_outside_the_image_needs_review() {
    let w = world();
    let mut shots = w.shots();
    let check = |shots: &[studio_hybrid::model::HybridShot]| {
        validate::validate_shots(shots, w.take.range, Some(&w.take))
    };
    let lens = |cx: f64, cy: f64| Projection::Perspective {
        fx: 1800.0,
        fy: 1800.0,
        cx,
        cy,
        near: 0.1,
        far: 50.0,
    };
    let (width, height) = (shots[0].camera.image.width as f64, shots[0].camera.image.height as f64);
    // Lệch tâm trong ảnh là hợp lệ (ống kính dịch trục), kể cả đúng mép ảnh.
    shots[0].camera.projection = lens(width * 0.25, height);
    assert_eq!(check(&shots), vec![]);
    shots[0].camera.projection = lens(width * 40.0, -3.0);
    let got = check(&shots);
    assert_eq!(codes_of(&got), vec!["BAD_CAMERA"]);
    assert_eq!(got[0].severity, Severity::Review);
    assert_eq!(got[0].ids, vec!["transfer@1", "s01.camera"]);
}

#[test]
fn an_empty_project_never_reads_as_cleared_for_release() {
    let w = world();
    // Không cảnh, không take; một tài sản đã duyệt nhưng mọi quyền đều là `no`.
    let mut b = bundle_of(w.take.clone(), Library::default(), &w);
    b.manifest.scenes.clear();
    b.takes.clear();
    let no = studio_hybrid::model::RightState::No;
    let asset = studio_hybrid::model::Asset {
        id: "ref".into(),
        version: 1,
        author: "Họa sĩ".into(),
        source: "incoming/ref.png".into(),
        sha256: Some(canon::digest_bytes(b"ref")),
        license_evidence: "Thư từ chối cấp quyền".into(),
        rights_holder: None,
        license: None,
        attribution: String::new(),
        acquired: None,
        rights: studio_hybrid::model::Rights {
            adapt: no,
            commercial_film: no,
            redistribute_source: no,
            external_inference: no,
            train: no,
        },
        approval: Approval::Approved,
        tags: vec![],
    };
    b.manifest.library.assets.push(pin(&asset.id, &asset));
    b.library.assets.push(asset);
    let report = validate::validate_bundle(&b, None);
    let status = |name: &str| report.check(name).unwrap().status;
    // Các phép kiểm không có đối tượng nào và cổng quyền đều CHƯA chạy, không phải đạt.
    for name in [
        checks::CONTACTS,
        checks::PROP_DRIVERS,
        checks::LOCKS,
        checks::SHOTS,
        checks::SKELETON,
        checks::VIEW_SET,
        checks::DRAWING_DATA,
        checks::STORY_STATE,
        checks::APPROVAL,
        checks::RIGHTS_PURPOSE,
        checks::V5_LINK,
    ] {
        assert_eq!(status(name), CheckStatus::NotRun, "{name}");
    }
    assert_eq!(status(checks::RIGHTS_DATA), CheckStatus::Validated);
    let summary = report.summary();
    assert!(summary.not_run.contains(&checks::RIGHTS_PURPOSE.to_string()));
    // Nêu mục đích thì cổng quyền chặn.
    let purpose = studio_hybrid::model::RightPurpose::CommercialFilm;
    let report = validate::validate_bundle_for(&b, None, Some(purpose));
    assert_eq!(report.check(checks::RIGHTS_PURPOSE).unwrap().status, CheckStatus::Failed);
    assert_eq!(report.badge(), CheckStatus::Failed);
    assert!(report.has_code(codes::RIGHTS_DENIED));
}
