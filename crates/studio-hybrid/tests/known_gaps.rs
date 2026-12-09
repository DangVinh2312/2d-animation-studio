//! Các lỗi của mốc nền E01 tìm thấy ở lượt review đúng đắn ngày 08.12.2026, nay đã sửa.
//!
//! Mỗi test mô tả hành vi ĐÚNG; trước khi sửa chúng mang `#[ignore]` vì đang trượt. Giữ lại làm
//! test hồi quy: không test nào ở đây còn được phép `#[ignore]`.
use serde_json::{json, Value};
use std::panic::catch_unwind;
use studio_hybrid::canon;
use studio_hybrid::contract::TakeContract;
use studio_hybrid::fixture::transfer;
use studio_hybrid::fixture::world::{build_world, DiagramMap, LabWorld};
use studio_hybrid::model::{
    Approval, Asset, Bone, BoneWeight, DeformMesh, Drawing, DrawingDomain, DrawingLayer,
    GazeTarget, HybridManifest, HybridScene, ImageSize, Landmark, LayerKind, LockTarget,
    MeshVertex, MirrorPolicy, RightState, Rights, TargetSpace, V5Link, V5SceneInfo, V5Snapshot,
    ViewSpace, ViewSpec,
};
use studio_hybrid::validate;
use studio_hybrid::{Bundle, DocRef, Fps, Pin, Quat, Tick, TickRange, Transform, Vec3};

fn world() -> LabWorld {
    build_world(&transfer(), &DiagramMap::declared()).unwrap()
}

const TAKE_CONTRACT: &str = include_str!("../fixtures/contracts/take.json");

/// `tagged!` ủy quyền cho enum bóng có `deny_unknown_fields`, nhưng serde bỏ qua thuộc tính đó ở
/// biến thể KHÔNG dữ liệu của enum gắn thẻ trong. Trường lạ (kể cả dữ liệu của biến thể khác) lọt.
/// Sửa: trong enum bóng khai báo biến thể không dữ liệu thành struct rỗng `Variant {}`.
#[test]
fn unit_variants_of_tagged_enums_reject_unknown_fields() {
    assert!(canon::from_str_strict::<GazeTarget>(r#"{"kind":"camera"}"#).is_ok());
    assert!(canon::from_str_strict::<GazeTarget>(r#"{"kind":"camera","x":1}"#).is_err());
    assert!(canon::from_str_strict::<LockTarget>(r#"{"kind":"audio","prop":"box"}"#).is_err());
    assert!(canon::from_str_strict::<TargetSpace>(r#"{"kind":"world","x":1}"#).is_err());
    // Dữ liệu socket bị nuốt im lặng: người viết tưởng đích nằm trong hệ socket.
    let swallowed = r#"{"kind":"root","socket":{"owner":"box","socket":"left"}}"#;
    assert!(canon::from_str_strict::<TargetSpace>(swallowed).is_err());
}

/// Khung từ hợp đồng JSON đi thẳng vào `frame * ticks_per_frame` không kiểm tràn: bản debug panic,
/// bản release quấn vòng thành khoảng sai. Sửa: nhân có kiểm (`checked_mul`) và chặn |tick| ≤ 2⁵³
/// (cũng là miền mà kiểu `number` của binding TypeScript biểu diễn đúng).
#[test]
fn huge_frame_numbers_in_contracts_are_reported_not_panicking() {
    for end in [i64::MAX, 1_i64 << 62, 4_611_686_018_427_388] {
        let mut v: Value = serde_json::from_str(TAKE_CONTRACT).unwrap();
        v["span"] = json!([0, end]);
        let c: TakeContract = serde_json::from_value(v).unwrap();
        let out = catch_unwind(|| c.to_plan()).unwrap_or_else(|_| panic!("panic với span [0, {end})"));
        if let Ok(plan) = out {
            // Nếu nhận thì khoảng phải đúng nguyên văn, không quấn vòng.
            assert_eq!(plan.take.range.to_frames(Fps::F24), Ok((0, end)));
        }
    }
}

fn bundle_with_take_range(w: &LabWorld, range: TickRange) -> (Bundle, V5Snapshot) {
    let pin = |id: &str, digest| Pin {
        id: id.to_string(),
        version: 1,
        digest,
    };
    let mut m = HybridManifest::new(V5Link {
        project_id: "p".into(),
        title: "t".into(),
        fps: Fps::F24,
    });
    for c in &w.characters {
        m.library.characters.push(pin(&c.id, canon::digest_of(c).unwrap()));
    }
    m.library.props.push(pin(&w.prop.id, canon::digest_of(&w.prop).unwrap()));
    m.library.styles.push(pin(&w.style.id, canon::digest_of(&w.style).unwrap()));
    m.scenes.push(HybridScene {
        scene_id: "s".into(),
        take: pin(&w.take.id, canon::digest_of(&w.take).unwrap()),
        take_range: range,
        shots: w.shots(),
        beats: vec![],
        approval: Approval::Draft,
        v5_scene_digest: None,
        approved_by: None,
    });
    let v5 = V5Snapshot {
        project_id: "p".into(),
        title: "t".into(),
        fps: 24,
        scenes: vec![V5SceneInfo {
            id: "s".into(),
            duration_seconds: 4.0,
            digest: canon::digest_bytes(b"x"),
        }],
    };
    let bundle = Bundle {
        manifest: m,
        takes: vec![w.take.clone()],
        library: w.library(),
        drafts: vec![],
    };
    (bundle, v5)
}

/// `TickRange::len()` là `end - start` không kiểm tràn và `validate_link` gọi nó trên `takeRange`
/// đọc từ manifest. Một manifest hỏng làm bộ kiểm panic thay vì trả báo cáo.
#[test]
fn extreme_take_range_in_manifest_is_reported_not_panicking() {
    let w = world();
    for (start, end) in [
        (i64::MIN, i64::MAX),
        (-4_000_000_000_000_000_000, 8_000_000_000_000_000_000),
    ] {
        let (bundle, v5) = bundle_with_take_range(&w, TickRange::new(Tick(start), Tick(end)));
        let report = catch_unwind(|| validate::validate_bundle(&bundle, Some(&v5)))
            .unwrap_or_else(|_| panic!("panic với takeRange [{start}, {end})"));
        assert!(report.has_blocking());
    }
}

/// `validate_drawing` có thư viện vẫn không đối chiếu mốc, trọng số lưới, miền tư thế và hình bù
/// với bộ xương/socket của nhân vật sở hữu, nên tham chiếu treo được báo đạt.
#[test]
fn drawing_references_to_missing_bones_and_sockets_are_reported() {
    let w = world();
    let mut lib = w.library();
    lib.assets.push(Asset {
        id: "src".into(),
        version: 1,
        author: "a".into(),
        source: "s".into(),
        sha256: None,
        license_evidence: "e".into(),
        rights_holder: None,
        license: None,
        attribution: "x".into(),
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
    lib.characters[0].views.push(ViewSpec {
        id: "front".into(),
        space: ViewSpace::Body,
        yaw_deg: [-30.0, 30.0],
        pitch_deg: [-10.0, 10.0],
        art: DocRef::new("sleeve", 1),
        approved: true,
        visible: vec![],
        missing: vec![],
        mirror_of: None,
        hysteresis_deg: 0.0,
    });
    let vertex = |x: f64, y: f64, bone: &str| MeshVertex {
        rest: [x, y],
        uv: [x, y],
        region: "sleeve".into(),
        weights: vec![BoneWeight {
            bone: bone.to_string(),
            weight: 1.0,
        }],
    };
    let base = Drawing {
        id: "sleeve".into(),
        version: 1,
        owner: DocRef::new("lan", 1),
        view: "front".into(),
        region: "arm.R".into(),
        asset: DocRef::new("src", 1),
        style: DocRef::new("ink", 1),
        canvas: ImageSize {
            width: 100,
            height: 100,
        },
        reference_height_px: 800.0,
        layers: vec![DrawingLayer {
            id: "fill".into(),
            surface: "sleeve.R".into(),
            kind: LayerKind::Fill,
            order: 0,
            parent: None,
            pixels: None,
            depth_bias_m: None,
        }],
        strokes: vec![],
        landmarks: vec![Landmark {
            id: "wrist".into(),
            position: [1.0, 2.0],
            bone: Some("wrist.R".into()),
            socket: Some("grip.R".into()),
        }],
        masks: vec![],
        mesh: Some(DeformMesh {
            vertices: vec![
                vertex(0.0, 0.0, "elbow.R"),
                vertex(1.0, 0.0, "elbow.R"),
                vertex(0.0, 1.0, "elbow.R"),
            ],
            triangles: vec![[0, 1, 2]],
        }),
        domain: DrawingDomain {
            yaw_deg: [-30.0, 30.0],
            pitch_deg: [-10.0, 10.0],
            poses: vec![],
            grips: vec![],
        },
        mirror_policy: MirrorPolicy::Forbid,
        correctives: vec![],
        exceptions: vec![],
        approval: Approval::Draft,
        frames: vec![],
        joins: vec![],
        corrective_of: None,
    };
    assert_eq!(validate::validate_drawing(&base, Some(&lib)), vec![]);
    let bad_ref = |d: &Drawing| {
        validate::validate_drawing(d, Some(&lib))
            .iter()
            .any(|i| i.code == "BAD_REFERENCE")
    };
    let mut d = base.clone();
    d.landmarks[0].bone = Some("khop.khong.co".into());
    assert!(bad_ref(&d), "mốc trỏ tới khớp không có trong rig");
    let mut d = base.clone();
    d.landmarks[0].socket = Some("grip.KHONG".into());
    assert!(bad_ref(&d), "mốc trỏ tới socket không có trong rig");
    let mut d = base.clone();
    d.mesh.as_mut().unwrap().vertices[0].weights[0].bone = "xuong.ma".into();
    assert!(bad_ref(&d), "trọng số lưới trỏ tới khớp không có trong rig");
}

/// Xung đột IK ↔ tiếp xúc chỉ được dò khi khớp cha của socket là MỘT TRONG BA khớp của chi.
/// Socket gắn vào khớp con của đầu mút (bàn tay dưới cổ tay) thoát phép kiểm.
#[test]
fn lock_conflict_is_found_when_the_socket_hangs_below_the_limb_end() {
    let w = world();
    let mut take = w.take.clone();
    let mut ik = take.actors[0].ik_targets[0].clone();
    ik.id = "lan.conflict".into();
    // Tiếp xúc grip.A khóa tay phải của Lan trong [0, 48).
    ik.range = TickRange::from_frames(Fps::F24, 10, 20);
    take.actors[0].ik_targets.push(ik);
    let has_conflict = |lib: &studio_hybrid::Library| {
        validate::validate_take(&take, Some(lib))
            .iter()
            .any(|i| i.code == "LOCK_CONFLICT")
    };
    let baseline = w.library();
    assert!(has_conflict(&baseline));
    let mut lib = w.library();
    let lan = &mut lib.characters[0];
    lan.bones.push(Bone {
        id: "hand.R".into(),
        parent: Some("wrist.R".into()),
        rest: Transform::from_translation(Vec3::new(0.0, 0.0, -0.05)),
    });
    lan.sockets[0].parent = "hand.R".into();
    assert!(has_conflict(&lib), "grip.R gắn vào hand.R (con của wrist.R)");
}

/// `2·acos(|dot|)` mất nửa số chữ số có nghĩa khi góc nhỏ: mọi góc dưới ~2e-8 rad thành 0 và
/// góc 1e-6 rad sai 4e-5 tương đối. Sửa: `2·atan2(|phần vector của q⁻¹·o|, |phần vô hướng|)`.
#[test]
fn angle_to_is_accurate_for_small_angles() {
    for angle in [1e-9, 1e-8, 1e-7, 1e-6, 1e-3] {
        let q = Quat::from_axis_angle(Vec3::Z, angle).unwrap();
        let got = Quat::IDENTITY.angle_to(q);
        assert!((got - angle).abs() <= 1e-9 * angle + 1e-15, "{angle:e} -> {got:e}");
    }
}

/// Hợp đồng take khóa theo thuộc tính (`lan@1.face`), nhưng bộ chuyển vứt phần thuộc tính và biến
/// mọi khóa của diễn viên thành khóa ROOT: bản vá đường root bị chặn oan, bản vá mặt thì lọt.
#[test]
fn contract_locks_keep_the_locked_attribute() {
    let mut v: Value = serde_json::from_str(TAKE_CONTRACT).unwrap();
    v["locks"] = json!(["lan@1.face", "box@1.world_curve"]);
    let c: TakeContract = serde_json::from_value(v).unwrap();
    let take = c.to_plan().unwrap().take;
    assert!(
        !matches!(take.locks[0].target, LockTarget::ActorRoot { .. }),
        "khóa mặt không phải là khóa root: {:?}",
        take.locks[0].target
    );
    assert_eq!(
        take.locks[1].target,
        LockTarget::PropTransform { prop: "box".into() }
    );
}
