//! Test hồi quy cho các phát hiện của lượt review mốc nền E01 (08.12.2026).
//!
//! Mỗi test dựng trên thế giới của bài thử trao hộp rồi làm hỏng đúng một thứ. Chỉ dùng API công
//! khai của crate, như một crate khác (bộ giải, camera, UI) sẽ dùng.
use studio_hybrid::canon;
use studio_hybrid::fixture::world::{build_world, fix_to_patch, DiagramMap, LabWorld};
use studio_hybrid::fixture::{fix, transfer};
use studio_hybrid::model::{
    ActionAxis, Approval, ApprovalStamp, Asset, AxisSide, Contact, ContactMode, ContactTolerance,
    ExposureRule, FootPart, FootSpec, GazeSpan, GazeTarget, HybridManifest, HybridScene, IkTarget,
    Interp, JointLimit, LayerRef, LimbChain, Lock, LockTarget, PatchOp, PropDriver,
    PropDriverSpan, RightPurpose, RightState, Rights, Socket, StagePoint, StoryBeat, SupportSpan,
    SurfaceRef, Take, TargetKey, TargetSpace, TakeEvent, TravelIntent, TravelSpan, V5Link,
    V5SceneInfo, V5Snapshot, ViewFrame, ViewSpace, ViewSpec,
};
use studio_hybrid::validate::{self, checks, PatchContext};
use studio_hybrid::{
    codes, Bundle, CheckStatus, DocRef, Fps, Issue, Library, Pin, Quat, Severity, SocketRef, Tick,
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

/// Gói của fixture với một cảnh; `edit` sửa take và thư viện TRƯỚC khi ghim.
fn bundle_with(w: &LabWorld, edit: impl FnOnce(&mut Take, &mut Library)) -> Bundle {
    let mut take = w.take.clone();
    let mut library = w.library();
    edit(&mut take, &mut library);
    let mut manifest = HybridManifest::new(V5Link {
        project_id: "phim_1".into(),
        title: "Trao hộp".into(),
        fps: Fps::F24,
    });
    manifest.library.characters = library.characters.iter().map(|c| pin(&c.id, c)).collect();
    manifest.library.props = library.props.iter().map(|p| pin(&p.id, p)).collect();
    manifest.library.styles = library.styles.iter().map(|s| pin(&s.id, s)).collect();
    manifest.library.assets = library.assets.iter().map(|a| pin(&a.id, a)).collect();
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

fn snapshot() -> V5Snapshot {
    V5Snapshot {
        project_id: "phim_1".into(),
        title: "Trao hộp".into(),
        fps: 24,
        scenes: vec![V5SceneInfo {
            id: "scene_handoff".into(),
            duration_seconds: 4.0,
            digest: canon::digest_bytes(b"scene"),
        }],
    }
}

fn ik(id: &str, chain: LimbChain, range: TickRange, space: TargetSpace) -> IkTarget {
    IkTarget {
        id: id.into(),
        chain,
        range,
        space,
        keys: vec![TargetKey {
            tick: range.start,
            position: Vec3::new(0.0, 0.0, 1.0),
            rotation: None,
            interp: Interp::Hold,
        }],
        pole: None,
        blend_in: Tick(0),
        blend_out: Tick(0),
        priority: 0,
    }
}

/// Đổi hộp sang tay Minh dẫn trong [48, 96): tiếp xúc `grip.B` (36..96) là tiếp xúc dẫn.
fn minh_leads(take: &mut Take) {
    take.props[0].drivers[0].range = frames(0, 48);
    take.props[0].drivers.push(PropDriverSpan {
        range: frames(48, 96),
        driver: PropDriver::Hand {
            socket: SocketRef::new("minh", "grip.L"),
            grip: "right".into(),
        },
    });
    // Khóa đường hộp của fixture không liên quan tới các test này.
    take.locks.clear();
}

// ---------------------------------------------------------------------------------------------
// Thời gian và biến đổi
// ---------------------------------------------------------------------------------------------

#[test]
fn ticks_outside_the_domain_are_reported_not_computed_on() {
    let w = world();
    let huge = TickRange::new(Tick(i64::MIN), Tick(i64::MAX));
    let got = take_issues(&w, |t| t.range = huge);
    assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
    let got = take_issues(&w, |t| t.contacts[0].range = huge);
    assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
    let got = take_issues(&w, |t| t.actors[0].root[0].tick = Tick(i64::MAX));
    assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
    let got = take_issues(&w, |t| t.events[0].tick = Tick(i64::MIN));
    assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
    // Bản vá và nhịp kể cũng không tính trên khoảng hỏng.
    let base = canon::digest_of(&w.take).unwrap();
    let mut p = fix_to_patch(&fix(), &w, Some(base.clone()));
    p.range = huge;
    assert_eq!(codes_of(&validate::validate_patch(&p, &w.take, &base)), vec!["PATCH_SCOPE"]);
}

#[test]
fn take_rig_and_camera_transforms_must_be_rigid() {
    let w = world();
    let got = take_issues(&w, |t| t.actors[0].root[0].transform.scale = 2.0);
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
    assert!(got[0].message.contains("scale = 1"));
    let got = take_issues(&w, |t| t.contacts[0].offset.scale = 0.5);
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
    let mut c = w.characters[0].clone();
    c.bones[2].rest.scale = 1.5;
    let got = validate::validate_character(&c, None);
    assert!(got.iter().any(|i| i.code == "BAD_VALUE" && i.ids.contains(&c.bones[2].id)));
    let mut shots = w.shots();
    shots[0].camera.keys[0].transform.scale = 3.0;
    let got = validate::validate_shots(&shots, w.take.range, Some(&w.take));
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
}

#[test]
fn an_empty_take_is_not_valid() {
    let w = world();
    let got = take_issues(&w, |t| {
        t.actors.clear();
        t.props.clear();
        t.contacts.clear();
        t.events.clear();
        t.locks.clear();
    });
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
}

// ---------------------------------------------------------------------------------------------
// Khóa, tiếp xúc, nguồn điều khiển
// ---------------------------------------------------------------------------------------------

#[test]
fn the_lead_contact_of_a_hand_driver_does_not_conflict_with_ik() {
    let w = world();
    let target = || ik("minh.carry", LimbChain::ArmLeft, frames(60, 70), TargetSpace::World);
    // Hộp theo đường vật: tiếp xúc khóa tay Minh vào hộp, đích IK cùng tay là xung đột.
    let got = take_issues(&w, |t| t.actors[1].ik_targets.push(target()));
    assert_eq!(codes_of(&got), vec!["LOCK_CONFLICT"]);
    assert_eq!(got[0].ids, vec!["transfer@1", "minh", "minh.carry", "grip.B"]);
    assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (60, 70));
    assert_eq!(got[0].worst_frame, Some(60));
    // Tay Minh dẫn hộp: tay là nguồn, đích IK điều khiển tay dẫn là hợp lệ.
    let got = take_issues(&w, |t| {
        minh_leads(t);
        t.actors[1].ik_targets.push(target());
    });
    assert_eq!(got, vec![]);
    // Miễn trừ chỉ có trong khoảng tay dẫn: phần 40..48 vẫn do đường vật dẫn nên vẫn xung đột.
    let got = take_issues(&w, |t| {
        minh_leads(t);
        let mut early = target();
        early.range = frames(40, 60);
        t.actors[1].ik_targets.push(early);
    });
    assert_eq!(codes_of(&got), vec!["LOCK_CONFLICT"]);
    assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (40, 48));
}

#[test]
fn ik_targets_conflict_with_each_other_and_with_supports() {
    let w = world();
    // Hai đích cùng chuỗi, cùng ưu tiên chồng nhau: không biết đích nào thắng.
    let twin = |priority: i32| {
        let mut t = ik("lan.extra", LimbChain::ArmRight, frames(60, 80), TargetSpace::World);
        t.priority = priority;
        t
    };
    let got = take_issues(&w, |t| t.actors[0].ik_targets.push(twin(0)));
    assert_eq!(codes_of(&got), vec!["LOCK_CONFLICT"]);
    assert_eq!(got[0].ids, vec!["transfer@1", "lan", "lan.release", "lan.extra"]);
    assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (60, 80));
    // Khác ưu tiên thì hợp lệ, và truy vấn trả đích thắng.
    let mut take = w.take.clone();
    take.actors[0].ik_targets.push(twin(5));
    assert_eq!(validate::validate_take(&take, Some(&w.library())), vec![]);
    let at = |f: i64| {
        take.actors[0]
            .ik_target_at(LimbChain::ArmRight, Fps::F24.frame_to_tick(f))
            .map(|t| t.id.as_str())
    };
    assert_eq!(at(70), Some("lan.extra"));
    assert_eq!(at(85), Some("lan.release"));
    assert_eq!(at(10), None);
    // Đích IK của chân trái trùng khoảng chân trụ trái.
    let got = take_issues(&w, |t| {
        t.actors[0]
            .ik_targets
            .push(ik("lan.step", LimbChain::LegLeft, frames(10, 30), TargetSpace::World));
        t.actors[0].supports.push(SupportSpan {
            id: "lan.plant".into(),
            side: studio_hybrid::model::BodySide::Left,
            part: FootPart::Heel,
            range: frames(20, 40),
            surface: SurfaceRef {
                owner: None,
                surface: "floor".into(),
            },
            anchor: None,
            tolerance: 0.008,
        });
    });
    let conflict = got.iter().find(|i| i.code == "LOCK_CONFLICT").unwrap();
    assert_eq!(conflict.ids, vec!["transfer@1", "lan", "lan.step", "lan.plant"]);
    assert_eq!(conflict.range.unwrap().to_frames(Fps::F24).unwrap(), (20, 30));
    // Cửa sổ trộn nằm trong khoảng: tổng dài hơn khoảng là sai.
    let got = take_issues(&w, |t| {
        t.actors[0].ik_targets[0].blend_in = Tick(48_000);
        t.actors[0].ik_targets[0].blend_out = Tick(50_000);
    });
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
}

#[test]
fn a_limb_cannot_be_locked_twice_through_different_sockets() {
    let w = world();
    let mut lib = w.library();
    let wrist = lib.characters[0].sockets[0].parent.clone();
    lib.characters[0].sockets.push(Socket {
        id: "palm.R".into(),
        parent: wrist,
        offset: Vec3::new(0.0, 0.02, 0.0),
        rotation: Quat::IDENTITY,
    });
    // Socket không nằm trên chi nào (gắn vào khớp gốc).
    lib.characters[0].sockets.push(Socket {
        id: "chest".into(),
        parent: "root".into(),
        offset: Vec3::new(0.0, 0.1, 1.2),
        rotation: Quat::IDENTITY,
    });
    let contact = |id: &str, socket: &str| Contact {
        id: id.into(),
        source: SocketRef::new("lan", socket),
        target: SocketRef::new("box", "left"),
        range: frames(10, 20),
        mode: ContactMode::LockPosition,
        offset: Transform::IDENTITY,
        tolerance: ContactTolerance {
            position: 0.005,
            angle_deg: 5.0,
        },
        priority: 0,
        slide: None,
    };
    let mut take = w.take.clone();
    take.contacts.push(contact("palm", "palm.R"));
    let got = validate::validate_take(&take, Some(&lib));
    assert_eq!(codes_of(&got), vec!["CONTACT_OVERLAP"]);
    assert_eq!(got[0].ids, vec!["transfer@1", "grip.A", "palm"]);
    let mut take = w.take.clone();
    take.contacts.push(contact("hug", "chest"));
    let got = validate::validate_take(&take, Some(&lib));
    assert_eq!(codes_of(&got), vec!["CONTACT_OFF_LIMB"]);
    assert_eq!(got[0].severity, Severity::Review);
    assert_eq!(got[0].ids, vec!["transfer@1", "hug", "lan.chest"]);
    // Tiếp xúc nối một socket với chính nó.
    let got = take_issues(&w, |t| t.contacts[0].target = t.contacts[0].source.clone());
    assert!(codes_of(&got).contains(&"BAD_VALUE"), "{got:#?}");
}

#[test]
fn driver_dependency_cycles_are_reported_with_their_range() {
    let w = world();
    // Hộp theo tay Minh trong [48, 96), mà đích IK của chính tay đó lại nằm trong hệ socket hộp.
    let got = take_issues(&w, |t| {
        minh_leads(t);
        t.actors[1].ik_targets.push(ik(
            "minh.onbox",
            LimbChain::ArmLeft,
            frames(60, 70),
            TargetSpace::Socket {
                socket: SocketRef::new("box", "right"),
            },
        ));
    });
    assert_eq!(codes_of(&got), vec!["DRIVER_CYCLE"]);
    assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (60, 70));
    assert_eq!(got[0].worst_frame, Some(60));
    assert_eq!(got[0].evidence, vec!["box -> minh/ArmLeft"]);
    // Cùng đích IK khi hộp theo đường vật thì không có vòng (chỉ còn xung đột với tiếp xúc).
    let got = take_issues(&w, |t| {
        t.actors[1].ik_targets.push(ik(
            "minh.onbox",
            LimbChain::ArmLeft,
            frames(60, 70),
            TargetSpace::Socket {
                socket: SocketRef::new("box", "right"),
            },
        ));
    });
    assert_eq!(codes_of(&got), vec!["LOCK_CONFLICT"]);
    // Hộp nằm trên mặt tựa của chính nó.
    let got = take_issues(&w, |t| {
        t.locks.clear();
        t.props[0].drivers[0].driver = PropDriver::Surface {
            surface: SurfaceRef {
                owner: Some("box".into()),
                surface: "bottom".into(),
            },
            offset: Transform::IDENTITY,
        };
    });
    assert!(codes_of(&got).contains(&"DRIVER_CYCLE"), "{got:#?}");
    let cycle = got.iter().find(|i| i.code == "DRIVER_CYCLE").unwrap();
    assert_eq!(cycle.range.unwrap().to_frames(Fps::F24).unwrap(), (0, 96));
    // Tay dẫn phải là socket của diễn viên.
    let got = take_issues(&w, |t| {
        t.locks.clear();
        t.props[0].drivers[0].driver = PropDriver::Hand {
            socket: SocketRef::new("box", "left"),
            grip: "right".into(),
        };
    });
    assert!(codes_of(&got).contains(&"BAD_REFERENCE"), "{got:#?}");
}

#[test]
fn driver_spans_outside_the_take_do_not_hide_gaps() {
    let w = world();
    // Nguồn thứ hai lấn ra ngoài take: phần ngoài được báo, phần trong vẫn tham gia phép quét.
    let got = take_issues(&w, |t| {
        t.locks.clear();
        let mut late = t.props[0].drivers[0].clone();
        t.props[0].drivers[0].range = frames(0, 40);
        late.range = frames(50, 120);
        t.props[0].drivers.push(late);
    });
    assert_eq!(codes_of(&got), vec!["PROP_DRIVER_GAP", "RANGE_OUT_OF_TAKE"]);
    let gap = got.iter().find(|i| i.code == "PROP_DRIVER_GAP").unwrap();
    assert_eq!(gap.range.unwrap().to_frames(Fps::F24).unwrap(), (40, 50));
}

#[test]
fn gaze_and_travel_spans_do_not_overlap_and_need_declared_roles() {
    let w = world();
    let got = take_issues(&w, |t| {
        t.actors[0].travel.push(TravelSpan {
            range: frames(10, 20),
            intent: TravelIntent::Backward,
            direction: Some(Vec3::new(0.0, -2.0, 0.0)),
        })
    });
    assert_eq!(codes_of(&got), vec!["BAD_VECTOR", "SPAN_OVERLAP"]);
    let overlap = got.iter().find(|i| i.code == "SPAN_OVERLAP").unwrap();
    assert_eq!(overlap.ids, vec!["transfer@1", "lan.travel[0]", "lan.travel[1]"]);
    assert_eq!(overlap.range.unwrap().to_frames(Fps::F24).unwrap(), (10, 20));
    // Hướng nhìn cần gốc tia nhìn được rig khai báo.
    let gaze = |a: i64, b: i64| GazeSpan {
        range: frames(a, b),
        target: GazeTarget::Camera,
    };
    let got = take_issues(&w, |t| t.actors[0].gaze = vec![gaze(0, 30), gaze(20, 40)]);
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE", "SPAN_OVERLAP"]);
    let mut lib = w.library();
    lib.characters[0].eyes = Some(lib.characters[0].sockets[0].id.clone());
    let mut take = w.take.clone();
    take.actors[0].gaze = vec![gaze(0, 30), gaze(30, 40)];
    assert_eq!(validate::validate_take(&take, Some(&lib)), vec![]);
    assert!(take.actors[0].gaze_at(Fps::F24.frame_to_tick(30)).is_some());
    assert!(take.actors[0].gaze_at(Fps::F24.frame_to_tick(40)).is_none());
}

#[test]
fn events_may_sit_on_the_closed_end_but_not_carry_audio_there() {
    let w = world();
    let event = |tick: Tick, audio: bool, refs: &[&str]| TakeEvent {
        id: "e".into(),
        tick,
        kind: "contact.end".into(),
        label: String::new(),
        refs: refs.iter().map(|r| r.to_string()).collect(),
        audio_cue: audio.then(|| "thud".to_string()),
    };
    let end = w.take.range.end;
    assert_eq!(take_issues(&w, |t| t.events.push(event(end, false, &["grip.B", "box"]))), vec![]);
    let got = take_issues(&w, |t| t.events.push(event(end, true, &[])));
    assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
    let last = Fps::F24.frame_to_tick(95);
    assert_eq!(take_issues(&w, |t| t.events.push(event(last, true, &["floor"]))), vec![]);
    // `refs` phải chỉ vào thứ có trong take.
    let got = take_issues(&w, |t| t.events.push(event(last, false, &["lan.release", "ma"])));
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    assert_eq!(got[0].evidence, vec!["ma"]);
}

// ---------------------------------------------------------------------------------------------
// Nhân vật, góc tranh
// ---------------------------------------------------------------------------------------------

fn view(id: &str, space: ViewSpace, yaw: [f64; 2]) -> ViewSpec {
    ViewSpec {
        id: id.into(),
        space,
        yaw_deg: yaw,
        pitch_deg: [-10.0, 10.0],
        art: DocRef::new("art", 1),
        approved: true,
        visible: vec![],
        missing: vec![],
        mirror_of: None,
        hysteresis_deg: 2.0,
    }
}

#[test]
fn view_domains_follow_one_convention() {
    let w = world();
    let mut c = w.characters[0].clone();
    c.mirror_policy = studio_hybrid::model::MirrorPolicy::Allow;
    let check = |c: &studio_hybrid::model::Character| validate::validate_character(c, None);
    // Sau lưng viết [150, 210]; [-210, -150] và miền rộng hơn một vòng bị từ chối.
    c.views = vec![view("back", ViewSpace::Body, [150.0, 210.0])];
    assert_eq!(check(&c), vec![]);
    c.views = vec![view("back", ViewSpace::Body, [-210.0, -150.0])];
    assert_eq!(codes_of(&check(&c)), vec!["BAD_RANGE"]);
    c.views = vec![view("all", ViewSpace::Body, [-360.0, 360.0])];
    assert_eq!(codes_of(&check(&c)), vec!["BAD_RANGE"]);
    // Hai góc cùng hệ chồng miền quá dải trễ: cần người xem; chồng trong dải trễ thì không.
    c.views = vec![
        view("front", ViewSpace::Body, [-30.0, 30.0]),
        view("q.R", ViewSpace::Body, [10.0, 60.0]),
    ];
    let got = check(&c);
    assert_eq!(codes_of(&got), vec!["VIEW_OVERLAP"]);
    assert_eq!(got[0].severity, Severity::Review);
    assert_eq!(got[0].ids, vec!["lan@1", "front", "q.R"]);
    c.views[1].yaw_deg = [27.0, 60.0];
    assert_eq!(check(&c), vec![]);
    // Miền qua ±180° chồng với miền viết ở phía âm.
    c.views = vec![
        view("back", ViewSpace::Body, [150.0, 210.0]),
        view("back.L", ViewSpace::Body, [-180.0, -120.0]),
    ];
    assert_eq!(codes_of(&check(&c)), vec!["VIEW_OVERLAP"]);
    // Góc của đầu cần khớp đầu được khai báo.
    c.views = vec![view("head.front", ViewSpace::Head, [-30.0, 30.0])];
    assert_eq!(codes_of(&check(&c)), vec!["BAD_REFERENCE"]);
    c.view_frames.push(ViewFrame {
        space: ViewSpace::Head,
        bone: "root".into(),
    });
    assert_eq!(check(&c), vec![]);
    // Đạo cụ không có hệ đầu.
    let mut p = w.prop.clone();
    p.views = vec![view("box.front", ViewSpace::Prop, [-30.0, 30.0])];
    assert_eq!(validate::validate_prop(&p, None), vec![]);
    p.views[0].space = ViewSpace::Head;
    assert_eq!(codes_of(&validate::validate_prop(&p, None)), vec!["BAD_REFERENCE"]);
}

#[test]
fn anatomical_roles_must_point_into_the_rig() {
    let w = world();
    let base = w.characters[0].clone();
    let check = |c: &studio_hybrid::model::Character| {
        let mut got = validate::validate_character(c, None);
        got.retain(|i| i.code != "VIEW_MISSING");
        got
    };
    assert_eq!(check(&base), vec![]);
    let mut c = base.clone();
    c.feet.push(FootSpec {
        side: studio_hybrid::model::BodySide::Left,
        heel: Some("heel.L".into()),
        sole: None,
        toe: None,
    });
    c.eyes = Some("eyes".into());
    c.hip_adjust = Some(studio_hybrid::model::HipAdjust {
        bone: "hips".into(),
        max_offset: Vec3::new(0.05, -0.01, 0.1),
    });
    c.view_frames.push(ViewFrame {
        space: ViewSpace::Head,
        bone: "head".into(),
    });
    let got = check(&c);
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE", "BAD_VALUE"]);
    assert_eq!(got.iter().filter(|i| i.code == "BAD_REFERENCE").count(), 4);
    // Mốc bàn chân gắn vào tay: sai chi.
    let mut c = base.clone();
    c.feet.push(FootSpec {
        side: studio_hybrid::model::BodySide::Right,
        heel: Some(c.sockets[0].id.clone()),
        sole: None,
        toe: None,
    });
    assert_eq!(codes_of(&check(&c)), vec!["SIDE_MISMATCH"]);
    // Miền gập của IK rộng hơn bản lề của khuỷu.
    let mut c = base.clone();
    let JointLimit::Hinge { range_deg, .. } = &mut c.joint_limits[0] else {
        panic!("fixture khai báo bản lề khuỷu");
    };
    range_deg[1] -= 10.0;
    let got = check(&c);
    assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
    assert!(got[0].message.contains("flexDeg"));
}

#[test]
fn drawings_stay_inside_their_view_and_point_into_the_owner_rig() {
    let w = world();
    let mut lib = w.library();
    lib.characters[0].views.push(view("front", ViewSpace::Body, [-30.0, 30.0]));
    lib.assets.push(Asset {
        id: "a".into(),
        version: 1,
        author: "Họa sĩ".into(),
        source: "incoming/a.png".into(),
        sha256: None,
        license_evidence: String::new(),
        rights_holder: None,
        license: None,
        attribution: String::new(),
        acquired: None,
        rights: Rights {
            adapt: RightState::Yes,
            commercial_film: RightState::Yes,
            redistribute_source: RightState::Yes,
            external_inference: RightState::Yes,
            train: RightState::Yes,
        },
        approval: Approval::Draft,
        tags: vec![],
    });
    let base: studio_hybrid::model::Drawing = canon::from_str_strict(
        r#"{"id": "lan.sleeve", "version": 1, "owner": {"id": "lan", "version": 1},
            "view": "front", "region": "arm.R",
            "asset": {"id": "a", "version": 1}, "style": {"id": "ink", "version": 1},
            "canvas": {"width": 64, "height": 64}, "referenceHeightPx": 400,
            "landmarks": [{"id": "wrist", "position": [10, 40], "bone": "wrist.R", "socket": "grip.R"}],
            "mesh": {"vertices": [
                {"rest": [0, 0], "uv": [0, 0], "region": "sleeve", "weights": [{"bone": "elbow.R", "weight": 1}]},
                {"rest": [10, 0], "uv": [1, 0], "region": "sleeve", "weights": [{"bone": "elbow.R", "weight": 1}]},
                {"rest": [10, 40], "uv": [1, 1], "region": "sleeve", "weights": [{"bone": "elbow.R", "weight": 1}]}
            ], "triangles": [[0, 1, 2]]},
            "domain": {"yawDeg": [-20, 20], "pitchDeg": [-10, 10],
                "poses": [{"joint": "elbow.R", "angleDeg": [0, 90]}]},
            "correctives": [{"id": "bend", "joint": "elbow.R", "angleDeg": [60, 120],
                "offsets": [{"target": "wrist", "delta": [1, 0]}, {"target": "vertex:2", "delta": [0, 1]}],
                "widthScale": 1, "approved": false}],
            "mirrorPolicy": "forbid", "approval": "draft"}"#,
    )
    .unwrap();
    let check = |d: &studio_hybrid::model::Drawing| validate::validate_drawing(d, Some(&lib));
    assert_eq!(check(&base), vec![]);
    // Miền của tranh vượt ra ngoài miền của góc tranh mà nó thuộc về.
    let mut d = base.clone();
    d.domain.yaw_deg = [-20.0, 45.0];
    let got = check(&d);
    assert_eq!(codes_of(&got), vec!["VIEW_DOMAIN_MISMATCH"]);
    assert_eq!(got[0].ids, vec!["lan.sleeve@1", "domain", "front"]);
    let mut d = base.clone();
    d.domain.pitch_deg = [-10.0, 20.0];
    assert_eq!(codes_of(&check(&d)), vec!["VIEW_DOMAIN_MISMATCH"]);
    let mut d = base.clone();
    d.domain.yaw_deg = [200.0, 220.0];
    assert_eq!(codes_of(&check(&d)), vec!["BAD_RANGE"]);
    // Tranh không được nới chính sách lật gương của nhân vật (fixture: forbid).
    let mut d = base.clone();
    d.mirror_policy = studio_hybrid::model::MirrorPolicy::Allow;
    assert_eq!(codes_of(&check(&d)), vec!["MIRROR_FORBIDDEN"]);
    // Miền tư thế, hình bù và độ dời phải chỉ vào rig và mốc có thật.
    let mut d = base.clone();
    d.domain.poses[0].joint = "knee.L".into();
    d.correctives[0].joint = "hip".into();
    d.correctives[0].offsets[0].target = "elbow".into();
    d.correctives[0].offsets[1].target = "vertex:3".into();
    let got = check(&d);
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    assert_eq!(got.len(), 4);
    // Tranh của đạo cụ: góc và socket tra trên đạo cụ; đạo cụ không có khớp.
    let mut lib2 = lib.clone();
    lib2.props[0].views.push(view("box.front", ViewSpace::Prop, [-30.0, 30.0]));
    let mut d = base.clone();
    d.owner = DocRef::new("box", 1);
    d.view = "box.front".into();
    d.landmarks[0].bone = None;
    d.landmarks[0].socket = Some("left".into());
    d.mesh = None;
    d.domain.poses.clear();
    d.correctives.clear();
    assert_eq!(validate::validate_drawing(&d, Some(&lib2)), vec![]);
    d.view = "front".into();
    d.landmarks[0].socket = Some("grip.R".into());
    d.landmarks[0].bone = Some("wrist.R".into());
    let got = validate::validate_drawing(&d, Some(&lib2));
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    assert_eq!(got.len(), 3);
    // Truy vấn tranh theo chủ và góc.
    let mut lib3 = lib.clone();
    lib3.drawings.push(base.clone());
    assert_eq!(lib3.drawings_for(&DocRef::new("lan", 1), "front").count(), 1);
    assert_eq!(lib3.drawings_for(&DocRef::new("lan", 1), "side").count(), 0);
}

// ---------------------------------------------------------------------------------------------
// Shot, nhịp kể
// ---------------------------------------------------------------------------------------------

#[test]
fn shot_rules_are_checked_against_the_take() {
    let w = world();
    let check = |shots: &[studio_hybrid::model::HybridShot]| {
        validate::validate_shots(shots, w.take.range, Some(&w.take))
    };
    let mut shots = w.shots();
    shots[0].exposure = vec![
        ExposureRule {
            owner: "minh".into(),
            layer: None,
            hold_frames: 2,
            offset_frames: 1,
        },
        ExposureRule {
            owner: "box".into(),
            layer: Some("body".into()),
            hold_frames: 1,
            offset_frames: 0,
        },
    ];
    assert_eq!(check(&shots), vec![]);
    shots[0].exposure[0].offset_frames = 2;
    shots[0].exposure[1].owner = "crate".into();
    let got = check(&shots);
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE", "BAD_VALUE"]);
    assert_eq!(got[0].ids[..2], ["transfer@1".to_string(), "s01.exposure[0]".to_string()]);
    // Trục hành động có hai đầu trùng nhau không xác định được phía nào.
    let mut shots = w.shots();
    let point = StagePoint::Entity { id: "lan".into() };
    shots[0].axis = Some(ActionAxis {
        from: point.clone(),
        to: point,
        side: AxisSide::OnAxis,
    });
    assert_eq!(codes_of(&check(&shots)), vec!["BAD_CAMERA"]);
    // Đoạn hở ở cuối cảnh mang ID shot đứng trước nó.
    let mut shots = w.shots();
    shots[1].range = frames(40, 90);
    shots[1].layer_order.clear();
    let got = check(&shots);
    assert_eq!(codes_of(&got), vec!["SHOT_GAP"]);
    assert_eq!(got[0].ids, vec!["transfer@1", "s02"]);
    assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (90, 96));
}

#[test]
fn beats_are_checked_against_the_take_and_the_scene_range() {
    let w = world();
    let beat = |id: &str, range: TickRange, actors: &[&str], events: &[&str]| StoryBeat {
        id: id.into(),
        goal: "Trao hộp".into(),
        actors: actors.iter().map(|a| a.to_string()).collect(),
        range: Some(range),
        events: events.iter().map(|e| e.to_string()).collect(),
        before: vec![],
        after: vec![],
    };
    let event = w.take.events[0].id.clone();
    let ok = [beat("b1", frames(0, 48), &["lan", "minh", "box"], &[&event])];
    assert_eq!(validate::validate_beats(&ok, Some(&w.take), Some(w.take.range)), vec![]);
    let bad = [beat("b1", frames(40, 120), &["lan", "ong.ba"], &["khong.co"])];
    let got = validate::validate_beats(&bad, Some(&w.take), Some(w.take.range));
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE", "RANGE_OUT_OF_TAKE"]);
    assert_eq!(got.iter().filter(|i| i.code == "BAD_REFERENCE").count(), 2);
    let off = [beat("b1", TickRange::new(Tick(1), Tick(2000)), &[], &[])];
    let got = validate::validate_beats(&off, Some(&w.take), None);
    assert_eq!(codes_of(&got), vec!["TICK_OFF_FRAME"]);
    // Không có take thì chỉ kiểm cấu trúc.
    assert_eq!(validate::validate_beats(&bad, None, None), vec![]);
}

// ---------------------------------------------------------------------------------------------
// Bản vá
// ---------------------------------------------------------------------------------------------

#[test]
fn a_patch_is_gated_against_the_document_it_edits() {
    let w = world();
    let bundle = bundle_with(&w, |_, _| {});
    let scene = &bundle.manifest.scenes[0];
    let take_digest = canon::digest_of(&w.take).unwrap();
    let scene_digest = canon::digest_of(scene).unwrap();
    let ctx = PatchContext {
        take: &w.take,
        scene: Some(scene),
        library: Some(&bundle.library),
    };
    // Bản vá chuyển động: baseHash là digest của take.
    let motion = fix_to_patch(&fix(), &w, Some(take_digest.clone()));
    assert_eq!(validate::validate_patch_in(&motion, &ctx), vec![]);
    // Bản vá thứ tự lớp sửa cảnh trong manifest: baseHash là digest của CẢNH, không phải take.
    let mut layers = motion.clone();
    layers.range = frames(36, 40);
    layers.op = PatchOp::ReorderLayers {
        shot: "s01".into(),
        front: LayerRef {
            owner: "box".into(),
            layer: "body".into(),
        },
        behind: LayerRef {
            owner: "minh".into(),
            layer: "fingers.front".into(),
        },
    };
    let got = validate::validate_patch_in(&layers, &ctx);
    assert_eq!(codes_of(&got), vec!["PATCH_STALE"]);
    layers.base_hash = Some(scene_digest);
    assert_eq!(validate::validate_patch_in(&layers, &ctx), vec![]);
    // Thiếu cảnh thì không so được: không bao giờ coi là áp được.
    let got = validate::validate_patch(&layers, &w.take, &take_digest);
    assert_eq!(codes_of(&got), vec!["PATCH_CONTEXT_MISSING"]);
    // Shot lạ, lớp của thực thể lạ, phạm vi không chạm shot.
    let mut bad = layers.clone();
    bad.op = PatchOp::ReorderLayers {
        shot: "s09".into(),
        front: LayerRef {
            owner: "ma".into(),
            layer: "body".into(),
        },
        behind: LayerRef {
            owner: "minh".into(),
            layer: "fingers.front".into(),
        },
    };
    let got = validate::validate_patch_in(&bad, &ctx);
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    assert_eq!(got.len(), 2);
    let mut far = layers.clone();
    far.range = frames(60, 70);
    assert_eq!(codes_of(&validate::validate_patch_in(&far, &ctx)), vec!["PATCH_SCOPE"]);
    // Phép đổi chưa mô hình hóa không áp được, kể cả khi mọi thứ khác đúng.
    let mut other = motion.clone();
    other.op = PatchOp::Other {
        operation: "reorder_mask".into(),
        before: "behind_box".into(),
        after: "ahead_of_box".into(),
    };
    assert_eq!(codes_of(&validate::validate_patch_in(&other, &ctx)), vec!["PATCH_NOT_APPLICABLE"]);
    // Thay tranh cần thư viện, và tranh bị thay phải có trong đó.
    let mut art = motion.clone();
    art.op = PatchOp::ReplaceDrawing {
        owner: "lan".into(),
        region: "face".into(),
        from: DocRef::new("lan.face", 1),
        to: DocRef::new("lan.face", 2),
    };
    let got = validate::validate_patch(&art, &w.take, &take_digest);
    assert_eq!(codes_of(&got), vec!["PATCH_CONTEXT_MISSING"]);
    let got = validate::validate_patch_in(&art, &ctx);
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
}

#[test]
fn protect_and_region_locks_are_enforced() {
    let w = world();
    let base = canon::digest_of(&w.take).unwrap();
    let mut p = fix_to_patch(&fix(), &w, Some(base.clone()));
    assert_eq!(validate::validate_patch(&p, &w.take, &base), vec![]);
    // Bản vá cam kết giữ nguyên đường hộp nhưng chính nó lại nâng đường hộp.
    p.protect.push(LockTarget::PropTransform { prop: "box".into() });
    let got = validate::validate_patch(&p, &w.take, &base);
    assert_eq!(codes_of(&got), vec!["PATCH_LOCKED"]);
    assert_eq!(got[0].ids, vec!["transfer.fix".to_string(), format!("protect[{}]", p.protect.len() - 1)]);
    // Tên tự do trong protect trùng một nút đích hoặc ID bị đổi.
    let mut p = fix_to_patch(&fix(), &w, Some(base.clone()));
    p.protect = vec![LockTarget::Other { name: "box".into() }];
    assert_eq!(codes_of(&validate::validate_patch(&p, &w.take, &base)), vec!["PATCH_LOCKED"]);
    // Khóa vùng (lan, face) chặn đúng bản vá thay tranh của vùng đó, không chặn bản vá root.
    let mut take = w.take.clone();
    take.locks.push(Lock {
        id: "keep.face".into(),
        target: LockTarget::Region {
            owner: "lan".into(),
            region: "face".into(),
        },
        range: None,
        reason: "Mặt đã duyệt".into(),
        approver: "Đạo diễn".into(),
    });
    assert_eq!(validate::validate_take(&take, Some(&w.library())), vec![]);
    let base = canon::digest_of(&take).unwrap();
    let mut root = fix_to_patch(&fix(), &w, Some(base.clone()));
    root.protect.clear();
    root.op = PatchOp::OffsetRootArc {
        actor: "lan".into(),
        axis: Vec3::Z,
        delta: 0.01,
    };
    assert_eq!(validate::validate_patch(&root, &take, &base), vec![]);
    let mut lib = w.library();
    let drawing: studio_hybrid::model::Drawing = canon::from_str_strict(
        r#"{"id": "lan.face", "version": 1, "owner": {"id": "lan", "version": 1},
            "view": "front", "region": "face",
            "asset": {"id": "a", "version": 1}, "style": {"id": "ink", "version": 1},
            "canvas": {"width": 8, "height": 8}, "referenceHeightPx": 400,
            "domain": {"yawDeg": [-15, 15], "pitchDeg": [-10, 10]},
            "mirrorPolicy": "forbid", "approval": "draft"}"#,
    )
    .unwrap();
    lib.drawings.push(drawing.clone());
    let mut newer = drawing.clone();
    newer.version = 2;
    lib.drawings.push(newer);
    let mut art = root.clone();
    art.base_hash = Some(canon::digest_of(&drawing).unwrap());
    art.op = PatchOp::ReplaceDrawing {
        owner: "lan".into(),
        region: "face".into(),
        from: DocRef::new("lan.face", 1),
        to: DocRef::new("lan.face", 2),
    };
    let ctx = PatchContext {
        take: &take,
        scene: None,
        library: Some(&lib),
    };
    let got = validate::validate_patch_in(&art, &ctx);
    assert_eq!(codes_of(&got), vec!["PATCH_LOCKED"]);
    assert_eq!(got[0].ids, vec!["transfer.fix", "keep.face"]);
    // Vùng khác của cùng nhân vật không bị khóa.
    art.op = PatchOp::ReplaceDrawing {
        owner: "lan".into(),
        region: "sleeve".into(),
        from: DocRef::new("lan.face", 1),
        to: DocRef::new("lan.face", 2),
    };
    assert_eq!(validate::validate_patch_in(&art, &ctx), vec![]);
    // Khóa vùng của thực thể không có trong take.
    take.locks.last_mut().unwrap().target = LockTarget::Region {
        owner: "ong.ba".into(),
        region: "face".into(),
    };
    let got = validate::validate_take(&take, Some(&w.library()));
    assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
}

// ---------------------------------------------------------------------------------------------
// Manifest và gói
// ---------------------------------------------------------------------------------------------

#[test]
fn shot_issues_in_a_bundle_carry_the_scene_and_takes_are_checked_once() {
    let w = world();
    let mut b = bundle_with(&w, |_, _| {});
    // Hai cảnh chiếu cùng một take: lỗi của take chỉ được báo một lần.
    let mut second = b.manifest.scenes[0].clone();
    second.scene_id = "scene_replay".into();
    b.manifest.scenes.push(second);
    b.takes[0].contacts[0].tolerance.position = 0.0;
    let report = validate::validate_bundle(&b, None);
    let count = |code: &str| report.issues.iter().filter(|i| i.code == code).count();
    assert_eq!(count("BAD_TOLERANCE"), 1);
    assert_eq!(count("DIGEST_MISMATCH"), 1);
    let mismatch = report.issues.iter().find(|i| i.code == "DIGEST_MISMATCH").unwrap();
    assert_eq!(mismatch.ids, vec!["hybrid/project.json", "transfer@1"]);
    assert_eq!(mismatch.evidence.last().unwrap(), "scenes=scene_handoff, scene_replay");
    assert!(report.check(checks::CONTACTS).unwrap().detail.contains("1 take"));
    // Lỗi shot mang tài liệu chứa nó (manifest) và ID cảnh, rồi mới tới ID shot.
    let mut b = bundle_with(&w, |_, _| {});
    b.manifest.scenes[0].shots[1].range = frames(30, 96);
    let report = validate::validate_bundle(&b, None);
    let overlap = report.issues.iter().find(|i| i.code == "SHOT_OVERLAP").unwrap();
    assert_eq!(overlap.ids, vec!["hybrid/project.json", "scene_handoff", "s02"]);
    assert_eq!(overlap.check, checks::SHOTS);
    assert_eq!(report.issues_of(checks::SHOTS).count(), report.check(checks::SHOTS).unwrap().issue_count as usize);
}

#[test]
fn pins_of_takes_and_cameras_must_agree_across_scenes() {
    let w = world();
    let mut b = bundle_with(&w, |_, _| {});
    let mut second = b.manifest.scenes[0].clone();
    second.scene_id = "scene_replay".into();
    second.take.digest = canon::digest_bytes(b"noi dung khac");
    // Cùng camera id@version nhưng khác nội tham.
    second.shots[0].camera.image.width = 1280;
    b.manifest.scenes.push(second);
    let got = validate::validate_manifest(&b.manifest);
    assert_eq!(codes_of(&got), vec!["PIN_CONFLICT"]);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].ids[..3], ["hybrid/project.json", "scene_replay", "scene_handoff"].map(String::from));
    assert!(got[1].ids.contains(&"medium@1".to_string()));
    // Bản đúng theo digest vẫn được chọn khi gói mang hai nội dung cùng id@version.
    let mut edited = w.take.clone();
    edited.note = "bản thứ hai".into();
    b.manifest.scenes[1].take = pin(&edited.id, &edited);
    b.takes.push(edited);
    let report = validate::validate_bundle(&b, None);
    assert!(report.has_code("PIN_CONFLICT") && !report.has_code("DIGEST_MISMATCH"));
}

#[test]
fn an_approved_scene_needs_a_stamp_approved_documents_and_no_blockers() {
    let w = world();
    let stamp = || ApprovalStamp {
        by: "Đạo diễn".into(),
        at: "2026-12-08T10:00:00+07:00".into(),
        note: String::new(),
    };
    let approve = |b: &mut Bundle| {
        b.manifest.scenes[0].approval = Approval::Approved;
        b.manifest.scenes[0].approved_by = Some(stamp());
        b.manifest.scenes[0].v5_scene_digest = Some(canon::digest_bytes(b"scene"));
    };
    // Chưa có cảnh nào được duyệt: phép kiểm không chạy.
    let b = bundle_with(&w, |_, _| {});
    let report = validate::validate_bundle(&b, Some(&snapshot()));
    assert_eq!(report.check(checks::APPROVAL).unwrap().status, CheckStatus::NotRun);
    // Duyệt đủ: nhân vật, đạo cụ, phong cách đã duyệt, có dấu duyệt và digest cảnh v5.
    let approved_docs = |_: &mut Take, lib: &mut Library| {
        for c in &mut lib.characters {
            c.approval = Approval::Approved;
        }
        for p in &mut lib.props {
            p.approval = Approval::Approved;
        }
        for s in &mut lib.styles {
            s.approval = Approval::Approved;
        }
    };
    let mut b = bundle_with(&w, approved_docs);
    approve(&mut b);
    let report = validate::validate_bundle(&b, Some(&snapshot()));
    assert_eq!(report.check(checks::APPROVAL).unwrap().status, CheckStatus::Validated);
    assert!(!report.has_blocking(), "{:#?}", report.issues);
    // Thiếu dấu duyệt và digest.
    b.manifest.scenes[0].approved_by = None;
    b.manifest.scenes[0].v5_scene_digest = None;
    let report = validate::validate_bundle(&b, Some(&snapshot()));
    let approval: Vec<&Issue> = report.issues_of(checks::APPROVAL).collect();
    assert_eq!(report.check(checks::APPROVAL).unwrap().status, CheckStatus::Failed);
    assert_eq!(approval.len(), 2);
    assert!(approval.iter().all(|i| i.code == codes::APPROVAL_INCOMPLETE));
    // Tài liệu còn nháp.
    let mut b = bundle_with(&w, |_, _| {});
    approve(&mut b);
    let report = validate::validate_bundle(&b, Some(&snapshot()));
    let approval: Vec<&Issue> = report.issues_of(checks::APPROVAL).collect();
    assert_eq!(approval.len(), 1);
    assert_eq!(approval[0].ids, vec!["hybrid/project.json", "scene_handoff"]);
    assert_eq!(approval[0].evidence, vec!["box@1, ink@1, lan@1, minh@1"]);
    // Còn lỗi chặn ở nơi khác: cảnh không được mang trạng thái đã duyệt.
    let mut b = bundle_with(&w, approved_docs);
    approve(&mut b);
    b.manifest.link.project_id = "phim_khac".into();
    let report = validate::validate_bundle(&b, Some(&snapshot()));
    assert!(report.has_code("LINK_PROJECT_ID_MISMATCH"));
    let approval: Vec<&Issue> = report.issues_of(checks::APPROVAL).collect();
    assert_eq!(approval.len(), 1);
    assert_eq!(approval[0].evidence, vec!["blocking=1"]);
}

#[test]
fn the_rights_gate_only_runs_for_a_stated_purpose() {
    let w = world();
    let asset = |id: &str, film: RightState, approval: Approval| Asset {
        id: id.into(),
        version: 1,
        author: "Họa sĩ".into(),
        source: "incoming/a.png".into(),
        sha256: Some(canon::digest_bytes(id.as_bytes())),
        license_evidence: "Hợp đồng số 1".into(),
        rights_holder: None,
        license: None,
        attribution: String::new(),
        acquired: None,
        rights: Rights {
            adapt: RightState::Yes,
            commercial_film: film,
            redistribute_source: RightState::Yes,
            external_inference: RightState::Yes,
            train: RightState::Yes,
        },
        approval,
        tags: vec![],
    };
    let b = bundle_with(&w, |_, lib| {
        lib.assets.push(asset("ok", RightState::Yes, Approval::Approved));
        lib.assets.push(asset("no", RightState::No, Approval::Approved));
        lib.assets.push(asset("draft", RightState::Yes, Approval::Draft));
    });
    // Không nêu mục đích: dữ liệu quyền đạt, nhưng cổng quyền CHƯA chạy.
    let report = validate::validate_bundle(&b, None);
    assert_eq!(report.check(checks::RIGHTS_DATA).unwrap().status, CheckStatus::Validated);
    let gate = report.check(checks::RIGHTS_PURPOSE).unwrap();
    assert_eq!(gate.status, CheckStatus::NotRun);
    assert!(gate.detail.contains("mục đích"));
    assert!(report.not_run_checks().contains(&checks::RIGHTS_PURPOSE));
    // Nêu mục đích: tài sản `no` và tài sản chưa duyệt đều chặn.
    let report = validate::validate_bundle_for(&b, None, Some(RightPurpose::CommercialFilm));
    assert_eq!(report.check(checks::RIGHTS_PURPOSE).unwrap().status, CheckStatus::Failed);
    let got: Vec<&Issue> = report.issues_of(checks::RIGHTS_PURPOSE).collect();
    assert_eq!(got.len(), 2);
    assert_eq!((got[0].code.as_str(), got[0].ids[0].as_str()), ("RIGHTS_DENIED", "no@1"));
    assert_eq!((got[1].code.as_str(), got[1].ids[0].as_str()), ("NOT_APPROVED", "draft@1"));
    let report = validate::validate_bundle_for(&b, None, Some(RightPurpose::Adapt));
    assert_eq!(report.issues_of(checks::RIGHTS_PURPOSE).count(), 1);
}

#[test]
fn checks_that_could_not_resolve_their_subject_are_not_reported_as_passed() {
    let w = world();
    // Rig chưa khai báo chi: xung đột IK–tiếp xúc không dò được nên LOCKS không được là VALIDATED.
    let b = bundle_with(&w, |_, lib| {
        for c in &mut lib.characters {
            c.limbs.clear();
        }
    });
    let report = validate::validate_bundle(&b, None);
    let locks = report.check(checks::LOCKS).unwrap();
    assert_eq!(locks.status, CheckStatus::NotRun, "{:#?}", report.issues);
    assert!(locks.detail.contains("transfer@1/lan") && locks.detail.contains("transfer@1/minh"));
    assert_eq!(
        validate::unresolved_limb_owners(&b.takes[0], Some(&b.library)),
        vec!["lan", "minh"]
    );
    assert!(validate::unresolved_limb_owners(&w.take, Some(&w.library())).is_empty());
    assert_eq!(validate::unresolved_limb_owners(&w.take, None), vec!["lan", "minh"]);
    // Manifest chưa có cảnh: các phép kiểm của take và shot không chạy.
    let mut b = bundle_with(&w, |_, _| {});
    b.manifest.scenes.clear();
    let report = validate::validate_bundle(&b, None);
    for name in [checks::CONTACTS, checks::PROP_DRIVERS, checks::LOCKS, checks::SHOTS] {
        assert_eq!(report.check(name).unwrap().status, CheckStatus::NotRun, "{name}");
    }
    assert_eq!(report.check(checks::SKELETON).unwrap().status, CheckStatus::Validated);
}

#[test]
fn every_code_belongs_to_a_named_check() {
    for code in codes::ALL {
        assert_ne!(validate::check_of(code), checks::OTHER, "{code}");
    }
    assert_eq!(validate::check_of("MA_LA"), checks::OTHER);
    assert_eq!(validate::check_of(codes::OBJECT_CORRUPT), checks::OBJECT_STORE);
    assert_eq!(validate::check_of(codes::OBJECT_MISSING), checks::OBJECT_STORE);
    assert_eq!(validate::check_of(codes::PATCH_STALE), checks::PATCH_GATE);
    assert_eq!(validate::check_of(codes::CONTACT_RESIDUAL), checks::LAB_FIXTURE);
    assert_eq!(validate::check_of(codes::RIGHTS_DENIED), checks::RIGHTS_PURPOSE);
    assert_eq!(validate::check_of(codes::RIGHTS_UNKNOWN), checks::RIGHTS_DATA);
    // Tên phép kiểm không trùng nhau giữa phép tĩnh và phép hoãn.
    let mut names: Vec<&str> = checks::STATIC.to_vec();
    names.extend(checks::DEFERRED.iter().map(|(n, _)| *n));
    names.extend([checks::V5_LINK, checks::APPROVAL, checks::RIGHTS_PURPOSE]);
    let total = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), total);
}

#[test]
fn query_helpers_answer_by_tick_without_a_solver() {
    let w = world();
    let b = bundle_with(&w, |_, _| {});
    let scene = &b.manifest.scenes[0];
    let at = |f: i64| scene.shot_at(Fps::F24.frame_to_tick(f)).map(|s| s.id.as_str());
    assert_eq!((at(0), at(39), at(40), at(95), at(96)), (Some("s01"), Some("s01"), Some("s02"), Some("s02"), None));
    // Phép đổi biết tài liệu nó sửa và các ID nó chạm.
    let p = fix_to_patch(&fix(), &w, None);
    assert_eq!(p.op.base(), Some(studio_hybrid::model::PatchBase::Take));
    assert_eq!(p.op.touched_ids(), vec!["box"]);
    // Tiếp xúc dẫn của một nguồn tay dẫn, và thực thể theo ID.
    let mut take = w.take.clone();
    minh_leads(&mut take);
    let lead = take
        .lead_contact("box", &SocketRef::new("minh", "grip.L"), "right", &frames(48, 96))
        .unwrap();
    assert_eq!(lead.id, "grip.B");
    assert!(take
        .lead_contact("box", &SocketRef::new("minh", "grip.L"), "right", &frames(30, 96))
        .is_none());
    assert!(matches!(take.entity("box"), Some(studio_hybrid::model::Entity::Prop(_))));
    assert!(take.entity("ma").is_none());
    // Nguồn đang dẫn hộp theo tick; tay dẫn cần bộ giải nên truy vấn biến đổi trả None.
    let tick = Fps::F24.frame_to_tick(60);
    assert!(matches!(
        take.props[0].driver_at(tick).unwrap().driver,
        PropDriver::Hand { .. }
    ));
    assert!(studio_hybrid::query::prop_transform(&take, Some(&b.library), "box", tick).is_none());
    let early = studio_hybrid::query::prop_transform(&take, None, "box", Fps::F24.frame_to_tick(10));
    assert_eq!(early, w.prop_transform(10));
}
