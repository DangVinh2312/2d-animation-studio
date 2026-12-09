//! Kiểm đúng đắn qua API công khai: đồng hồ, toán 3D, JSON chuẩn, ghi nguyên tử, schema nghiêm ở
//! mọi cấp và đối chiếu bộ chạy lab với `tools/lab.py` gốc trên các fixture bị biến đổi.
//!
//! Các lỗi do lượt review tìm ra và đã sửa có test hồi quy ở `tests/known_gaps.rs`,
//! `tests/review_fixes.rs` và `tests/review_followup.rs`.
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use studio_hybrid::canon;
use studio_hybrid::clock::{seconds_to_tick, tick_to_seconds};
use studio_hybrid::contract::{
    AgentResultContract, AssetContract, CharacterContract, DrawingRequestContract, IssueContract,
    PatchContract, StyleContract, TakeContract,
};
use studio_hybrid::fixture::lab::{self, Fix, LabFrame, Transfer};
use studio_hybrid::fixture::world::{build_world, fix_to_patch, DiagramMap, LabWorld};
use studio_hybrid::fixture::{fix, transfer};
use studio_hybrid::model::{
    Approval, Asset, BodySide, BoneWeight, DeformMesh, Drawing, DrawingCorrective, DrawingDomain,
    DrawingLayer, FootPart, GazeSpan, GazeTarget, HybridManifest, HybridScene, ImageSize, Interp,
    Landmark, LandmarkOffset, LayerKind, Mask, MeshVertex, MirrorPolicy, Patch, PoseDomain,
    PoseKey, RightState, Rights, SlideRule, Stroke, StrokePoint, StrokeRole, Style, SupportSpan,
    SurfaceRef, Take, V5Link, V5SceneInfo, V5Snapshot,
};
use studio_hybrid::store::write_atomic;
use studio_hybrid::validate;
use studio_hybrid::{
    Bundle, DocRef, Fps, Mat4, Pin, Quat, Tick, TickRange, Transform, ValidationReport, Vec3,
};

fn world() -> LabWorld {
    build_world(&transfer(), &DiagramMap::declared()).unwrap()
}

// ---------------------------------------------------------------------------------------------
// Đồng hồ
// ---------------------------------------------------------------------------------------------

#[test]
fn clock_round_trips_at_24_25_30_including_negative_frames() {
    for (fps, tpf) in [(Fps::F24, 2000), (Fps::F25, 1920), (Fps::F30, 1600)] {
        for k in (-200_000_i64..2_000_000).step_by(7) {
            let t = fps.frame_to_tick(k);
            assert_eq!(t.0, k * tpf);
            assert_eq!(fps.tick_to_frame(t), Ok(k));
            // Giây chỉ là biên: đi qua f64 rồi quay lại vẫn đúng khung và đúng tick.
            let s = tick_to_seconds(t);
            assert_eq!(seconds_to_tick(s), Ok(t), "fps {fps:?} khung {k}");
            assert_eq!(fps.frame_of_seconds(s), Ok(k), "fps {fps:?} khung {k}");
            // Một tick trước biên thuộc khung trước, kể cả khi âm (floor, không cắt về 0).
            assert_eq!(fps.frame_containing(Tick(t.0 + 1)), k);
            assert_eq!(fps.frame_containing(Tick(t.0 - 1)), k - 1);
            assert_eq!(fps.frame_containing(Tick(t.0 + tpf - 1)), k);
            assert!(fps.tick_to_frame(Tick(t.0 + 1)).is_err());
            assert!(fps.tick_to_frame(Tick(t.0 - 1)).is_err());
        }
    }
    // Tick chung của ba fps là bội của 48 000 (đúng một giây).
    for t in (0..=96_000).step_by(160) {
        let all = [Fps::F24, Fps::F25, Fps::F30]
            .iter()
            .all(|f| f.is_on_frame(Tick(t)));
        assert_eq!(all, t % 48_000 == 0, "tick {t}");
    }
    assert_eq!(Fps::F24.frame_of_seconds(-1.0 / 24.0), Ok(-1));
    assert_eq!(Fps::F24.frame_of_seconds(-0.5), Ok(-12));
    assert_eq!(seconds_to_tick(-0.0), Ok(Tick(0)));
    assert!(seconds_to_tick(f64::INFINITY).is_err());
    assert!(seconds_to_tick(1e300).is_err());
    // Khoảng nửa mở theo khung: [36,48) ở cả ba fps gồm 47, không gồm 48.
    for fps in [Fps::F24, Fps::F25, Fps::F30] {
        let r = TickRange::from_frames(fps, 36, 48);
        assert_eq!(r.to_frames(fps), Ok((36, 48)));
        assert!(r.contains(fps.frame_to_tick(47)) && !r.contains(fps.frame_to_tick(48)));
        assert!(r.contains(Tick(fps.frame_to_tick(48).0 - 1)));
        assert_eq!(r.len(), 12 * fps.ticks_per_frame());
    }
}

// ---------------------------------------------------------------------------------------------
// Toán 3D
// ---------------------------------------------------------------------------------------------

/// Dãy giả ngẫu nhiên tất định trong `[-1, 1)`.
fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

#[test]
fn quat_and_transform_properties_hold_on_random_inputs() {
    let mut r = rng(0x1234_5678_9abc_def1);
    for i in 0..5000 {
        let mut q = Quat::new(r(), r(), r(), r()).normalize().unwrap();
        let p = Quat::new(r(), r(), r(), r()).normalize().unwrap();
        if i % 5 == 0 {
            // Xoay đúng 180°: vết ma trận bằng −1, nhánh khó của `from_axes`.
            q = Quat::from_axis_angle(Vec3::new(r(), r(), r()), std::f64::consts::PI).unwrap();
        }
        let v = Vec3::new(r(), r(), r());
        // Thứ tự nhân: a.mul(b) áp b trước.
        assert!(q.mul(p).rotate(v).distance(q.rotate(p.rotate(v))) < 1e-12);
        assert!(q.inverse().rotate(q.rotate(v)).distance(v) < 1e-12);
        assert!((q.rotate(v).length() - v.length()).abs() < 1e-12);
        let back = Quat::from_axes(q.rotate(Vec3::X), q.rotate(Vec3::Y), q.rotate(Vec3::Z))
            .expect("bộ trục trực chuẩn tay phải");
        assert!(back.rotate(v).distance(q.rotate(v)) < 1e-9);

        let a = Transform {
            translation: Vec3::new(r() * 5.0, r() * 5.0, r() * 5.0),
            rotation: q,
            scale: 0.1 + (r() + 1.0) * 2.0,
        };
        let b = Transform {
            translation: Vec3::new(r() * 5.0, r() * 5.0, r() * 5.0),
            rotation: p,
            scale: 0.1 + (r() + 1.0) * 2.0,
        };
        let ab = a.compose(&b);
        assert!(ab.apply_point(v).distance(a.apply_point(b.apply_point(v))) < 1e-11);
        let inv = ab.inverse().unwrap();
        assert!(inv.apply_point(ab.apply_point(v)).distance(v) < 1e-10);
        // (a·b)⁻¹ = b⁻¹·a⁻¹.
        let alt = b.inverse().unwrap().compose(&a.inverse().unwrap());
        assert!(alt.apply_point(v).distance(inv.apply_point(v)) < 1e-10);
        let id = ab.compose(&inv);
        assert!(id.translation.length() < 1e-10 && (id.scale - 1.0).abs() < 1e-12);
        assert!(id.rotation.rotate(v).distance(v) < 1e-12);
        let m = Mat4::from_transform(&a).mul(&Mat4::from_transform(&b));
        assert!(m.project_point(v).unwrap().distance(ab.apply_point(v)) < 1e-11);

        // slerp: đơn vị, đi cung ngắn, không phụ thuộc dấu của đầu mút, tỷ lệ góc đúng theo t.
        let t = (r() + 1.0) / 2.0;
        let s = q.slerp(p, t);
        assert!(s.is_unit(1e-12));
        let neg = Quat::new(-p.x, -p.y, -p.z, -p.w);
        assert!(s.rotate(v).distance(q.slerp(neg, t).rotate(v)) < 1e-9);
        let total = q.angle_to(p);
        assert!(total <= std::f64::consts::PI + 1e-12);
        assert!((q.angle_to(s) - t * total).abs() < 1e-6);
        assert!((q.angle_to(s) + s.angle_to(p) - total).abs() < 1e-6);
    }
    let a = Quat::IDENTITY;
    let half_turn = Quat::from_axis_angle(Vec3::Z, std::f64::consts::PI).unwrap();
    assert!((a.angle_to(a.slerp(half_turn, 0.5)) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    // Đầu vào suy biến không sinh NaN.
    assert!(a.slerp(Quat::new(0.0, 0.0, 0.0, 0.0), 0.5).is_finite());
    assert!(a.slerp(half_turn, f64::NAN).is_finite());
    // Biến đổi không hợp lệ không có nghịch đảo.
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let t = Transform {
            scale,
            ..Transform::IDENTITY
        };
        assert!(!t.is_valid() && t.inverse().is_none(), "scale {scale}");
    }
    let stretched = Transform::new(Vec3::ZERO, Quat::new(0.0, 0.0, 0.0, 2.0));
    assert!(!stretched.is_valid() && stretched.inverse().is_none());
}

// ---------------------------------------------------------------------------------------------
// JSON chuẩn và digest
// ---------------------------------------------------------------------------------------------

#[test]
fn canonical_json_is_independent_of_key_order_and_number_spelling() {
    let a = canon::parse_strict(
        "{\"\u{10000}\":1,\"\u{e000}\":2,\"a\":[1e21,1E-7,0.000001,-0.0,1.0,100e-2],\"B\":4,\"\":5}",
    )
    .unwrap();
    let b = canon::parse_strict(
        "{\"\":5,\"B\":4,\"a\":[1000000000000000000000,0.0000001,1e-6,0,1,1],\"\u{e000}\":2,\"\u{10000}\":1}",
    )
    .unwrap();
    let text = canon::to_canonical_string(&a);
    // Khóa xếp theo byte UTF-8: U+E000 đứng trước U+10000 (khác thứ tự UTF-16 của JCS).
    assert_eq!(
        text,
        "{\"\":5,\"B\":4,\"a\":[1e21,1e-7,0.000001,0,1,1],\"\u{e000}\":2,\"\u{10000}\":1}"
    );
    assert_eq!(text, canon::to_canonical_string(&b));
    assert_eq!(canon::digest_of(&a).unwrap(), canon::digest_of(&b).unwrap());
    // −0.0 và 0.0 cho cùng digest; 1 và 1.0 cũng vậy.
    assert_eq!(
        canon::digest_of(&-0.0_f64).unwrap(),
        canon::digest_of(&0.0_f64).unwrap()
    );
    assert_eq!(
        canon::digest_of(&json!({"x": 1})).unwrap(),
        canon::digest_of(&json!({"x": 1.0})).unwrap()
    );
    // JSON chuẩn là điểm bất động, kể cả ở biên của i64/u64/f64.
    for t in [
        "18446744073709551615",
        "18446744073709551616",
        "-9223372036854775808",
        "-9223372036854775809",
        "9007199254740993",
        "1e308",
        "-1e-320",
        "5e-324",
        "0.30000000000000004",
    ] {
        let once = canon::to_canonical_string(&canon::parse_strict(t).unwrap());
        let twice = canon::to_canonical_string(&canon::parse_strict(&once).unwrap());
        assert_eq!(once, twice, "{t}");
    }
    // Số không hữu hạn bị từ chối ở cả chiều đọc lẫn chiều ghi, kể cả f32.
    for bad in ["NaN", "Infinity", "-Infinity", "1e999", "-1e999", "[1e400]"] {
        assert_eq!(canon::parse_strict(bad).unwrap_err().code, "JSON_SYNTAX", "{bad}");
    }
    #[derive(serde::Serialize)]
    struct Doc {
        a: f64,
        b: f32,
    }
    for (a, b) in [
        (f64::NAN, 0.0),
        (f64::NEG_INFINITY, 0.0),
        (0.0, f32::NAN),
        (0.0, f32::INFINITY),
    ] {
        let e = canon::digest_of(&Doc { a, b }).unwrap_err();
        assert_eq!(e.code, "NON_FINITE_NUMBER");
    }
    assert!(canon::digest_of(&Doc { a: 0.1, b: 0.5 }).is_ok());
}

#[test]
fn world_documents_keep_their_digest_through_canonical_json() {
    fn check<T: serde::Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(doc: &T) {
        let bytes = canon::canonical_bytes(doc).unwrap();
        let back: T = canon::from_str_strict(std::str::from_utf8(&bytes).unwrap()).unwrap();
        assert_eq!(&back, doc);
        assert_eq!(canon::canonical_bytes(&back).unwrap(), bytes);
        // Bản thụt lề đọc lại cho cùng digest.
        let pretty = canon::to_pretty_string(&canon::to_value_checked(doc).unwrap());
        let again: T = canon::from_str_strict(&pretty).unwrap();
        assert_eq!(canon::digest_of(&again).unwrap(), canon::digest_bytes(&bytes));
    }
    let w = world();
    check(&w.take);
    check(&w.characters[0]);
    check(&w.characters[1]);
    check(&w.prop);
    check(&w.style);
    check(&w.shots());
    check(&fix_to_patch(&fix(), &w, None));
    check(&sample_drawing());
}

// ---------------------------------------------------------------------------------------------
// Ghi nguyên tử
// ---------------------------------------------------------------------------------------------

#[test]
fn atomic_write_never_exposes_partial_files_under_concurrent_writers() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let dir = std::env::temp_dir().join(format!("studio-hybrid-atomic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("hybrid/project.json");
    // Nội dung dài, khác độ dài: ghi dở sẽ lộ ra dưới dạng tệp cụt hoặc trộn byte.
    let contents: Vec<Vec<u8>> = (0..4_u8)
        .map(|i| vec![b'a' + i; 150_000 + usize::from(i) * 40_000])
        .collect();
    write_atomic(&path, &contents[0]).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let writers: Vec<_> = contents
        .iter()
        .cloned()
        .map(|c| {
            let (p, s) = (path.clone(), Arc::clone(&stop));
            std::thread::spawn(move || {
                let mut failed = 0;
                while !s.load(Ordering::Relaxed) {
                    if write_atomic(&p, &c).is_err() {
                        failed += 1;
                    }
                }
                failed
            })
        })
        .collect();
    let mut torn = 0;
    for _ in 0..1500 {
        let seen = std::fs::read(&path).expect("tệp đích luôn tồn tại trong lúc ghi đè");
        if !contents.contains(&seen) {
            torn += 1;
        }
    }
    stop.store(true, Ordering::Relaxed);
    let failed: i32 = writers.into_iter().map(|h| h.join().unwrap()).sum();
    assert_eq!((torn, failed), (0, 0));
    // Không còn tệp tạm nào sau khi mọi luồng dừng.
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("project.json")]);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// Schema nghiêm ở mọi cấp
// ---------------------------------------------------------------------------------------------

/// Chèn một trường lạ vào TỪNG object của `root` rồi thử đọc lại; trả các đường dẫn vẫn được nhận.
///
/// `free` là tên các trường có khóa tự do (map), không phải struct. Object chỉ có mỗi `kind`
/// (biến thể không dữ liệu của enum gắn thẻ) cũng được thử như mọi object khác.
fn unknown_field_holes<T: DeserializeOwned>(root: &Value, free: &[&str]) -> Vec<String> {
    fn walk(v: &Value, path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
        match v {
            Value::Object(m) => {
                out.push(path.clone());
                for (k, c) in m {
                    path.push(k.clone());
                    walk(c, path, out);
                    path.pop();
                }
            }
            Value::Array(a) => {
                for (i, c) in a.iter().enumerate() {
                    path.push(i.to_string());
                    walk(c, path, out);
                    path.pop();
                }
            }
            _ => {}
        }
    }
    assert!(
        serde_json::from_value::<T>(root.clone()).is_ok(),
        "tài liệu gốc phải đọc được"
    );
    let mut nodes = Vec::new();
    walk(root, &mut Vec::new(), &mut nodes);
    assert!(!nodes.is_empty());
    let mut holes = Vec::new();
    for path in nodes {
        if path.iter().any(|seg| free.contains(&seg.as_str())) {
            continue;
        }
        let mut copy = root.clone();
        let mut cur = &mut copy;
        for seg in &path {
            cur = match cur {
                Value::Object(o) => o.get_mut(seg).unwrap(),
                Value::Array(a) => a.get_mut(seg.parse::<usize>().unwrap()).unwrap(),
                _ => unreachable!(),
            };
        }
        let obj = cur.as_object_mut().unwrap();
        obj.insert("zzTruongLa".to_string(), json!(1));
        if serde_json::from_value::<T>(copy).is_ok() {
            holes.push(format!("/{}", path.join("/")));
        }
    }
    holes
}

fn strict<T: serde::Serialize + DeserializeOwned>(doc: &T, free: &[&str]) {
    let holes = unknown_field_holes::<T>(&serde_json::to_value(doc).unwrap(), free);
    assert_eq!(holes, Vec::<String>::new(), "{}", std::any::type_name::<T>());
}

fn strict_text<T: DeserializeOwned>(text: &str, free: &[&str]) {
    let holes = unknown_field_holes::<T>(&canon::parse_strict(text).unwrap(), free);
    assert_eq!(holes, Vec::<String>::new(), "{}", std::any::type_name::<T>());
}

fn sample_asset() -> Asset {
    Asset {
        id: "src".into(),
        version: 1,
        author: "Họa sĩ".into(),
        source: "art/sleeve.kra".into(),
        sha256: Some(canon::digest_bytes(b"sleeve")),
        license_evidence: "Hợp đồng số 1".into(),
        rights_holder: None,
        license: None,
        attribution: "Họa sĩ".into(),
        acquired: Some("2026-12-01".into()),
        rights: Rights {
            adapt: RightState::Yes,
            commercial_film: RightState::Yes,
            redistribute_source: RightState::No,
            external_inference: RightState::Unknown,
            train: RightState::No,
        },
        approval: Approval::Draft,
        tags: vec!["sleeve".into()],
    }
}

fn sample_drawing() -> Drawing {
    let vertex = |x: f64, y: f64| MeshVertex {
        rest: [x, y],
        uv: [x / 100.0, y / 100.0],
        region: "sleeve".into(),
        weights: vec![
            BoneWeight {
                bone: "shoulder.R".into(),
                weight: 0.25,
            },
            BoneWeight {
                bone: "elbow.R".into(),
                weight: 0.75,
            },
        ],
    };
    Drawing {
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
            pixels: Some(canon::digest_bytes(b"png")),
            depth_bias_m: None,
        }],
        strokes: vec![Stroke {
            id: "outer".into(),
            layer: "fill".into(),
            role: StrokeRole::Outer,
            points: vec![
                StrokePoint {
                    position: [1.0, 2.0],
                    width: 3.0,
                    handle_in: None,
                    handle_out: Some([2.0, 2.5]),
                },
                StrokePoint {
                    position: [9.0, 2.0],
                    width: 4.0,
                    handle_in: Some([8.0, 2.5]),
                    handle_out: None,
                },
            ],
            closed: false,
            open_ends: vec!["cuff".into()],
            corners: vec![0],
            anchors: vec!["wrist".into()],
            class: None,
        }],
        landmarks: vec![Landmark {
            id: "wrist".into(),
            position: [9.0, 2.0],
            bone: Some("wrist.R".into()),
            socket: Some("grip.R".into()),
        }],
        masks: vec![Mask {
            id: "m".into(),
            layer: "fill".into(),
            surface: "sleeve.R".into(),
            polygon: vec![[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]],
            pixels: None,
        }],
        mesh: Some(DeformMesh {
            vertices: vec![vertex(0.0, 0.0), vertex(10.0, 0.0), vertex(0.0, 10.0)],
            triangles: vec![[0, 1, 2]],
        }),
        domain: DrawingDomain {
            yaw_deg: [-30.0, 30.0],
            pitch_deg: [-10.0, 10.0],
            poses: vec![PoseDomain {
                joint: "elbow.R".into(),
                angle_deg: [0.0, 95.0],
                bend_sign: None,
            }],
            grips: vec![],
        },
        mirror_policy: MirrorPolicy::Forbid,
        correctives: vec![DrawingCorrective {
            id: "deep".into(),
            joint: "elbow.R".into(),
            angle_deg: [95.0, 135.0],
            offsets: vec![LandmarkOffset {
                target: "wrist".into(),
                delta: [0.5, -0.5],
            }],
            width_scale: 1.1,
            replacement: None,
            approved: false,
        }],
        exceptions: vec![studio_hybrid::model::CheckException {
            id: "open-cuff".into(),
            check: "INK_CONTINUITY".into(),
            region: "cuff".into(),
            range: Some(TickRange::from_frames(Fps::F24, 0, 12)),
            reason: "Nét hở chủ ý".into(),
            approver: "đạo diễn".into(),
        }],
        approval: Approval::Draft,
        frames: vec![],
        joins: vec![],
        corrective_of: None,
    }
}

fn sample_bundle(w: &LabWorld) -> (Bundle, V5Snapshot) {
    let pin = |id: &str, digest| Pin {
        id: id.to_string(),
        version: 1,
        digest,
    };
    let mut m = HybridManifest::new(V5Link {
        project_id: "phim_1".into(),
        title: "Trao hộp".into(),
        fps: Fps::F24,
    });
    for c in &w.characters {
        let d = canon::digest_of(c).unwrap();
        m.library.characters.push(pin(&c.id, d));
    }
    m.library
        .props
        .push(pin(&w.prop.id, canon::digest_of(&w.prop).unwrap()));
    m.library
        .styles
        .push(pin(&w.style.id, canon::digest_of(&w.style).unwrap()));
    m.scenes.push(HybridScene {
        scene_id: "scene_handoff".into(),
        take: pin(&w.take.id, canon::digest_of(&w.take).unwrap()),
        take_range: w.take.range,
        shots: w.shots(),
        beats: vec![],
        approval: Approval::Draft,
        v5_scene_digest: Some(canon::digest_bytes(b"scene")),
        approved_by: None,
    });
    let v5 = V5Snapshot {
        project_id: "phim_1".into(),
        title: "Trao hộp (đổi tên)".into(),
        fps: 24,
        scenes: vec![V5SceneInfo {
            id: "scene_handoff".into(),
            duration_seconds: 4.0,
            digest: canon::digest_bytes(b"scene khac"),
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

#[test]
fn unknown_fields_are_rejected_at_every_object_node() {
    let w = world();
    // Take có đủ các nhánh tùy chọn: pose, chân trụ, hướng nhìn, miền trượt.
    let mut take = w.take.clone();
    let lan = &mut take.actors[0];
    lan.poses.push(PoseKey {
        tick: Tick(0),
        joints: [("elbow.R".to_string(), Quat::IDENTITY)].into_iter().collect(),
        interp: Interp::Hold,
    });
    lan.supports.push(SupportSpan {
        id: "plant".into(),
        side: BodySide::Left,
        part: FootPart::Sole,
        range: take.range,
        surface: SurfaceRef {
            owner: None,
            surface: "floor".into(),
        },
        anchor: Some(Transform::IDENTITY),
        tolerance: 0.005,
    });
    lan.gaze.push(GazeSpan {
        range: take.range,
        target: GazeTarget::Point { point: Vec3::Z },
    });
    take.contacts[0].slide = Some(SlideRule {
        axis: Vec3::X,
        min: 0.0,
        max: 0.1,
    });
    strict::<Take>(&take, &["joints"]);
    strict(&w.characters[0], &[]);
    strict(&w.prop, &[]);
    strict::<Style>(&w.style, &[]);
    strict(&sample_asset(), &[]);
    strict(&sample_drawing(), &[]);
    strict::<Patch>(&fix_to_patch(&fix(), &w, Some(canon::digest_bytes(b"base"))), &[]);
    let (bundle, v5) = sample_bundle(&w);
    strict::<HybridManifest>(&bundle.manifest, &[]);
    strict::<V5Snapshot>(&v5, &[]);
    // Báo cáo có cả lỗi mang khoảng tick (LINK_SCENE_CHANGED, LINK_TITLE_CHANGED, VIEW_MISSING).
    let report = validate::validate_bundle(&bundle, Some(&v5));
    assert!(report.has_code("LINK_SCENE_CHANGED") && report.has_code("LINK_TITLE_CHANGED"));
    strict::<ValidationReport>(&report, &[]);

    // Fixture và hợp đồng snake_case của bộ khởi động.
    strict::<Transfer>(&transfer(), &[]);
    strict::<Fix>(&fix(), &[]);
    strict::<LabFrame>(&lab::run(&transfer(), None).unwrap()[40], &["arms"]);
    strict_text::<TakeContract>(include_str!("../fixtures/contracts/take.json"), &[]);
    strict_text::<CharacterContract>(include_str!("../fixtures/contracts/character.json"), &[]);
    strict_text::<StyleContract>(include_str!("../fixtures/contracts/style.json"), &[]);
    strict_text::<AssetContract>(include_str!("../fixtures/contracts/asset.json"), &[]);
    strict_text::<IssueContract>(include_str!("../fixtures/contracts/issue.json"), &[]);
    strict_text::<PatchContract>(include_str!("../fixtures/contracts/patch.json"), &[]);
    strict_text::<DrawingRequestContract>(
        include_str!("../fixtures/contracts/drawing-request.json"),
        &[],
    );
    strict_text::<AgentResultContract>(
        include_str!("../fixtures/contracts/agent-result.json"),
        &["payload"],
    );
}

// ---------------------------------------------------------------------------------------------
// Bộ chạy lab so với tools/lab.py
// ---------------------------------------------------------------------------------------------

/// `fixtures/lab/differential_cases.json` do `fixtures/lab/gen_differential_cases.py` sinh từ
/// `tools/lab.py` gốc (Python 3.12): 110 biến thể của transfer/fix, phủ 11 mã lỗi của `run`.
/// Bản Rust phải cho đúng thông báo lỗi (kể cả khung và tay), đúng lịch nắm, đúng danh sách khung
/// đổi và cùng hình học trong sai số làm tròn.
#[test]
fn lab_runner_matches_reference_python_on_mutated_fixtures() {
    let text = include_str!("../fixtures/lab/differential_cases.json");
    let cases: Vec<Value> = serde_json::from_str(text).unwrap();
    assert_eq!(cases.len(), 110);
    let mut seen = BTreeSet::new();
    let (mut ran, mut failed) = (0, 0);
    for (n, case) in cases.iter().enumerate() {
        let c: Transfer = serde_json::from_value(case["c"].clone()).unwrap();
        let p: Option<Fix> = serde_json::from_value(case["p"].clone()).unwrap();
        let want = &case["out"];
        let got = lab::run(&c, p.as_ref()).and_then(|f| lab::audit(&c, &f).map(|_| f));
        if !want["ok"].as_bool().unwrap() {
            let msg = want["msg"].as_str().unwrap();
            let err = got.expect_err(&format!("ca {n}: Python báo '{msg}'"));
            assert_eq!(err.to_string(), msg, "ca {n}");
            seen.insert(err.code.as_str());
            failed += 1;
            continue;
        }
        let frames = got.unwrap_or_else(|e| panic!("ca {n}: Python chạy được, Rust báo '{e}'"));
        ran += 1;
        let grips: String = frames
            .iter()
            .map(|f| match f.grips.concat().as_str() {
                "A" => 'A',
                "B" => 'B',
                "AB" => 'X',
                other => panic!("ca {n}: grips {other:?}"),
            })
            .collect();
        assert_eq!(grips, want["grips"].as_str().unwrap(), "ca {n}");
        if p.is_some() {
            let base = lab::run(&c, None).unwrap();
            let changed: Vec<i64> = serde_json::from_value(want["changed"].clone()).unwrap();
            assert_eq!(lab::changed_frames(&base, &frames), changed, "ca {n}");
        }
        let mut sums = [0.0_f64; 12];
        for f in &frames {
            let w = (f.t + 1) as f64;
            let (a, b) = (&f.arms["A"], &f.arms["B"]);
            let row = [
                f.box_center[0],
                f.box_center[1],
                a.e[0],
                a.e[1],
                a.g[0],
                a.g[1],
                a.flex,
                b.e[0],
                b.e[1],
                b.g[0],
                b.g[1],
                b.flex,
            ];
            for (s, v) in sums.iter_mut().zip(row) {
                *s += w * v;
            }
        }
        let expect: Vec<f64> = serde_json::from_value(want["sums"].clone()).unwrap();
        for (i, (got, want)) in sums.iter().zip(&expect).enumerate() {
            // Góc gập đã làm tròn 3 chữ số: cho phép một khung lệch 0,001 do libm khác nhau.
            let tol = if i == 6 || i == 11 { 0.25 } else { 1e-6 };
            assert!((got - want).abs() <= tol, "ca {n} cột {i}: {got} != {want}");
        }
    }
    assert_eq!((ran, failed), (36, 74));
    let all: BTreeSet<&str> = [
        "BAD_RIG",
        "DEPENDENCY_OUTSIDE_SCOPE",
        "HEADER",
        "JOINT_LIMIT",
        "KEY_ORDER",
        "LOCKED",
        "NO_SHARED_GRIP",
        "PATCH_SCOPE",
        "STALE_OR_UNKNOWN",
        "TRANSITION",
        "UNREACHABLE_OR_SINGULAR",
    ]
    .into_iter()
    .collect();
    assert_eq!(seen, all);
}
