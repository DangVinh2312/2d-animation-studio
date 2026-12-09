use super::*;
use crate::canon;
use crate::clock::{Fps, TickRange};
use crate::fixture::scenes::{t03_handoff, Proportions};
use crate::ids::Pin;
use crate::issue::{codes, Issue, Severity};
use crate::library::Bundle;
use crate::math::{Transform, Vec3};
use crate::model::{
    Approval, HybridManifest, HybridScene, LayerRef, Lock, LockTarget, Patch, PatchOp, PatchStatus,
    V5Link,
};

fn pin<T: serde::Serialize>(id: &str, version: u32, doc: &T) -> Pin {
    Pin {
        id: id.to_string(),
        version,
        digest: canon::digest_of(doc).unwrap(),
    }
}

/// Gói T03 trao hộp (tỷ lệ cao) như `hybrid fixture --case t03` ghi: một cảnh, hai shot.
pub(crate) fn handoff_bundle() -> Bundle {
    let s = t03_handoff(&Proportions::ink_tall()).unwrap();
    let mut m = HybridManifest::new(V5Link {
        project_id: "phim_1".into(),
        title: "Trao hộp".into(),
        fps: Fps::F24,
    });
    for c in &s.characters {
        m.library.characters.push(pin(&c.id, c.version, c));
    }
    m.library.props.push(pin(&s.prop.id, s.prop.version, &s.prop));
    m.library.styles.push(pin(&s.style.id, s.style.version, &s.style));
    m.scenes.push(HybridScene {
        scene_id: "handoff".into(),
        take: pin(&s.take.id, s.take.version, &s.take),
        take_range: s.take.range,
        shots: s.shots.clone(),
        beats: vec![],
        approval: Approval::Draft,
        v5_scene_digest: None,
        approved_by: None,
    });
    Bundle {
        manifest: m,
        takes: vec![s.take.clone()],
        library: s.library(),
        drafts: vec![],
    }
}

/// Đặt lại take của gói (ghim theo digest mới).
pub(crate) fn with_take(mut b: Bundle, take: crate::model::Take) -> Bundle {
    b.manifest.scenes[0].take.digest = canon::digest_of(&take).unwrap();
    b.takes = vec![take];
    b
}

/// Bản vá nâng cung hộp `delta` mét theo +Z trên `[first, end)`, base là take hiện hành.
pub(crate) fn arc_patch(b: &Bundle, first: i64, end: i64, delta: f64) -> Patch {
    let take = &b.takes[0];
    Patch {
        id: "nang-hop".into(),
        base_hash: Some(canon::digest_of(take).unwrap()),
        take: Some(take.doc_ref()),
        issue: None,
        range: TickRange::from_frames(take.fps, first, end),
        targets: vec!["box.curve".into()],
        protect: vec![
            LockTarget::ActorRoot {
                actor: "lan".into(),
            },
            LockTarget::ActorRoot {
                actor: "minh".into(),
            },
            LockTarget::Audio,
        ],
        op: PatchOp::OffsetPropArc {
            prop: "box".into(),
            axis: Vec3::Z,
            delta,
        },
        evidence: vec![],
        tests: vec!["So khung ngoài phạm vi với bản gốc".into()],
        rollback: "revert".into(),
        status: PatchStatus::Proposed,
        author: "test".into(),
    }
}

fn codes_of(issues: &[Issue]) -> Vec<&str> {
    let mut v: Vec<&str> = issues
        .iter()
        .filter(|i| i.severity == Severity::Block)
        .map(|i| i.code.as_str())
        .collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn arc_formula_matches_the_lab_fix() {
    // Hai khung biên giữ nguyên, đỉnh ở giữa, đối xứng.
    assert_eq!(arc_offset(12, 36, 12, 0.05), 0.0);
    assert_eq!(arc_offset(12, 36, 35, 0.05), 0.0);
    assert_eq!(arc_offset(12, 36, 11, 0.05), 0.0);
    assert_eq!(arc_offset(12, 36, 36, 0.05), 0.0);
    let peak = (13..35)
        .map(|t| arc_offset(12, 36, t, 1.0))
        .fold(0.0f64, f64::max);
    assert!(peak > 0.99 && peak <= 1.0);
    for t in 13..35 {
        let mirror = 12 + 35 - t;
        assert!((arc_offset(12, 36, t, 1.0) - arc_offset(12, 36, mirror, 1.0)).abs() < 1e-12);
    }
    // Khoảng quá ngắn không có khung nào ở giữa.
    assert_eq!(arc_offset(5, 7, 6, 1.0), 0.0);
}

#[test]
fn offset_prop_arc_changes_only_frames_inside_the_range() {
    let b = handoff_bundle();
    let p = arc_patch(&b, 12, 36, 0.05);
    let a = apply_patch(&b, &p).unwrap();
    let before = &b.takes[0];
    let after = &a.bundle.takes[0];
    assert_ne!(canon::digest_of(before).unwrap(), canon::digest_of(after).unwrap());
    assert_eq!(
        a.bundle.manifest.scenes[0].take.digest,
        canon::digest_of(after).unwrap()
    );
    assert_eq!(a.changes.len(), 1);
    assert_eq!(a.changes[0].group, "takes");
    // Đường hộp chỉ do đường vật điều khiển trong [0, 48): so ĐÚNG từng bit ngoài (12, 35).
    let fps = before.fps;
    for f in 0..48 {
        let t = fps.frame_to_tick(f);
        let x = crate::query::prop_transform(before, None, "box", t).unwrap();
        let y = crate::query::prop_transform(after, None, "box", t).unwrap();
        let want = arc_offset(12, 36, f, 0.05);
        if want == 0.0 {
            assert_eq!(x, y, "khung {f} ngoài cung phải giữ nguyên từng bit");
        } else {
            let d = y.translation - x.translation;
            assert!((d.z - want).abs() < 1e-12, "khung {f}: {} vs {want}", d.z);
            assert!(d.x.abs() < 1e-12 && d.y.abs() < 1e-12);
            assert_eq!(x.rotation, y.rotation);
        }
    }
    // Đoạn nướng nằm giữa hai khóa gốc 12 và 36.
    assert_eq!(
        a.baked.unwrap().to_frames(fps).unwrap(),
        (12, 36),
        "nướng từ khóa ≤ 12 tới khóa ≥ 35"
    );
    // Áp lại cùng bản vá trên kết quả: base đã cũ.
    let again = apply_patch(&a.bundle, &p).unwrap_err();
    assert_eq!(codes_of(&again), vec![codes::PATCH_STALE]);
}

#[test]
fn preview_measures_the_real_dependency_and_mid_frame_shift() {
    let b = handoff_bundle();
    let p = arc_patch(&b, 12, 36, 0.05);
    let v = preview_patch(&b, &p, None);
    assert!(v.applicable, "{:#?}", v.issues);
    let dep = v.dependency.as_ref().unwrap();
    assert!(dep.measured);
    assert_eq!(dep.patch_frames, [12, 36]);
    assert_eq!(dep.frames, Some([13, 35]), "{dep:#?}");
    assert_eq!(dep.boundary_frames, vec![12, 35]);
    assert!(dep.outside_frames.is_empty());
    let kinds: Vec<(&str, &str)> = dep
        .entities
        .iter()
        .map(|e| (e.kind.as_str(), e.id.as_str()))
        .collect();
    assert!(kinds.contains(&("prop", "box")), "{kinds:?}");
    // Lan đang nắm hộp bằng tiếp xúc khóa: tay Lan đi theo; Minh chưa chạm (nắm từ khung 36).
    assert!(kinds.contains(&("actor", "lan")), "{kinds:?}");
    assert!(!kinds.iter().any(|(_, id)| *id == "minh"), "{kinds:?}");
    assert!(!kinds.iter().any(|(k, _)| *k == "actor.root"), "{kinds:?}");
    assert_eq!(dep.shots, vec!["s01".to_string()]);
    let box_mid = v
        .measures
        .iter()
        .find(|m| m.name == "prop.box.position")
        .unwrap();
    assert_eq!(box_mid.frame, 23);
    let want = arc_offset(12, 36, 23, 0.05);
    assert!((box_mid.delta - want).abs() < 1e-12);
    assert!((box_mid.after[2] - box_mid.before[2] - want).abs() < 1e-12);
    // Tiếp xúc của Lan vẫn đạt sau khi nâng.
    let grip = v
        .measures
        .iter()
        .find(|m| m.name == "contact.grip.A.maxPositionError")
        .unwrap();
    assert!(grip.after[0] < 0.005, "{grip:?}");
    assert_eq!(v.status, crate::issue::CheckStatus::Validated);
}

#[test]
fn whole_take_solution_outside_the_range_is_identical() {
    let b = handoff_bundle();
    let p = arc_patch(&b, 12, 36, 0.05);
    let a = apply_patch(&b, &p).unwrap();
    let lib = &b.library;
    let x = crate::solve::solve_take(lib, &b.takes[0], b.takes[0].range, Fps::F24).unwrap();
    let y = crate::solve::solve_take(lib, &a.bundle.takes[0], b.takes[0].range, Fps::F24).unwrap();
    assert_eq!(x.frames.len(), 96);
    for (u, w) in x.frames.iter().zip(&y.frames) {
        if !(13..35).contains(&u.frame) {
            assert_eq!(u, w, "khung {} ngoài phạm vi phải giống hệt", u.frame);
        }
    }
}

#[test]
fn stale_and_locked_patches_are_rejected_without_change() {
    let b = handoff_bundle();
    let mut stale = arc_patch(&b, 12, 36, 0.05);
    stale.base_hash = Some(canon::digest_bytes(b"revision khac"));
    let got = apply_patch(&b, &stale).unwrap_err();
    assert_eq!(codes_of(&got), vec![codes::PATCH_STALE]);
    let v = preview_patch(&b, &stale, None);
    assert!(!v.applicable && v.applied.is_none() && v.changes.is_empty());
    // Chạm khóa [0, 12) của đường hộp.
    let locked = arc_patch(&b, 10, 17, 0.05);
    let got = apply_patch(&b, &locked).unwrap_err();
    assert_eq!(codes_of(&got), vec![codes::PATCH_LOCKED]);
    // Phép đổi chưa mô hình hóa.
    let mut other = arc_patch(&b, 12, 36, 0.05);
    other.op = PatchOp::Other {
        operation: "doi_mau".into(),
        before: "do".into(),
        after: "xanh".into(),
    };
    let got = apply_patch(&b, &other).unwrap_err();
    assert!(codes_of(&got).contains(&codes::PATCH_NOT_APPLICABLE), "{got:#?}");
    // Nâng cung trên đoạn tay dẫn (Minh cầm hộp từ khung 48) không áp được.
    let hand = arc_patch(&b, 50, 70, 0.05);
    let got = apply_patch(&b, &hand).unwrap_err();
    assert_eq!(codes_of(&got), vec![codes::PATCH_NOT_APPLICABLE]);
}

#[test]
fn dependency_reaching_into_a_lock_is_a_conflict() {
    // Khóa tư thế của Lan trong [20, 30): bản vá chỉ đổi đường hộp (cổng cho qua) nhưng tay Lan
    // đang nắm hộp nên đổi theo — chỉ phép giải lại mới thấy.
    let b = handoff_bundle();
    let mut take = b.takes[0].clone();
    take.locks.push(Lock {
        id: "lock.lan.pose".into(),
        target: LockTarget::ActorPose {
            actor: "lan".into(),
        },
        range: Some(TickRange::from_frames(take.fps, 20, 30)),
        reason: "Tư thế Lan đã duyệt".into(),
        approver: "nguoi-duyet".into(),
    });
    let b = with_take(b, take);
    let p = arc_patch(&b, 12, 36, 0.05);
    assert!(apply_patch(&b, &p).is_ok(), "cổng tĩnh không thấy xung đột");
    let v = preview_patch(&b, &p, None);
    assert!(!v.applicable);
    let hit = v
        .issues
        .iter()
        .find(|i| i.code == codes::PATCH_LOCKED)
        .unwrap();
    assert_eq!(hit.ids[0], "lock.lan.pose");
    assert_eq!(hit.range.unwrap().to_frames(Fps::F24).unwrap(), (20, 30));
    assert!(v.applied.is_none());
}

#[test]
fn contact_patches_apply_and_report_events() {
    let b = handoff_bundle();
    let take = &b.takes[0];
    // Đổi offset của tiếp xúc Lan trong phạm vi cả khoảng nắm [0, 48): tay lệch 1 cm.
    let mut p = arc_patch(&b, 0, 48, 0.0);
    p.id = "offset-tay-lan".into();
    p.targets = vec!["grip.A".into()];
    p.op = PatchOp::SetContactOffset {
        contact: "grip.A".into(),
        offset: Transform::from_translation(Vec3::new(0.0, 0.0, 0.01)),
    };
    // Khóa [0, 12) của hộp không bị chạm: phép đổi tiếp xúc không chạm đường hộp.
    let a = apply_patch(&b, &p).unwrap();
    let c = a.bundle.takes[0].contact("grip.A").unwrap();
    assert_eq!(c.offset.translation, Vec3::new(0.0, 0.0, 0.01));
    // Đổi khoảng tiếp xúc của Minh: bắt đầu nắm muộn 2 khung.
    let mut r = arc_patch(&b, 36, 40, 0.0);
    r.id = "minh-nam-muon".into();
    r.targets = vec!["grip.B".into()];
    r.op = PatchOp::SetContactRange {
        contact: "grip.B".into(),
        range: TickRange::from_frames(take.fps, 38, 96),
    };
    let a = apply_patch(&b, &r).unwrap();
    assert_eq!(
        a.bundle.takes[0]
            .contact("grip.B")
            .unwrap()
            .range
            .to_frames(take.fps)
            .unwrap(),
        (38, 96)
    );
    let v = preview_patch(&b, &r, None);
    let dep = v.dependency.as_ref().unwrap();
    assert!(
        dep.may_affect.iter().any(|m| m.contains("handoff.begin")),
        "sự kiện chạm phải được nêu: {:?}",
        dep.may_affect
    );
}

#[test]
fn reorder_layers_splits_the_reversed_rule() {
    // Shot cận tay s02 có luật "ngón tay Lan trước hộp" phủ cả shot.
    let mut b = handoff_bundle();
    let fps = Fps::F24;
    {
        let s02 = b.manifest.scenes[0]
            .shots
            .iter_mut()
            .find(|s| s.id == "s02")
            .unwrap();
        s02.layer_order.push(crate::model::LayerOrderRule {
            range: s02.range,
            front: LayerRef {
                owner: "lan".into(),
                layer: "fingers.front".into(),
            },
            behind: LayerRef {
                owner: "box".into(),
                layer: "body".into(),
            },
            region: None,
            reason: "ngón trước hộp".into(),
        });
    }
    let scene = &b.manifest.scenes[0];
    let shot = scene.shots.iter().find(|s| s.id == "s02").unwrap();
    let rule = shot.layer_order[0].clone();
    let (a0, a1) = rule.range.to_frames(fps).unwrap();
    assert!(a1 - a0 >= 3, "luật đủ dài để cắt giữa");
    let mid = TickRange::from_frames(fps, a0 + 1, a1 - 1);
    let p = Patch {
        id: "doi-lop".into(),
        base_hash: Some(canon::digest_of(scene).unwrap()),
        take: Some(b.takes[0].doc_ref()),
        issue: None,
        range: mid,
        targets: vec![shot.id.clone()],
        protect: vec![],
        op: PatchOp::ReorderLayers {
            shot: shot.id.clone(),
            front: rule.behind.clone(),
            behind: rule.front.clone(),
        },
        evidence: vec![],
        tests: vec!["Xem lại thứ tự che".into()],
        rollback: "revert".into(),
        status: PatchStatus::Proposed,
        author: "test".into(),
    };
    let v = preview_patch(&b, &p, None);
    assert!(v.applicable, "{:#?}", v.issues);
    let a = v.applied.unwrap();
    let after = a.bundle.manifest.scenes[0]
        .shots
        .iter()
        .find(|s| s.id == shot.id)
        .unwrap();
    let same = |r: &crate::model::LayerOrderRule, f: &LayerRef, k: &LayerRef| {
        r.front == *f && r.behind == *k
    };
    let old_dir: Vec<_> = after
        .layer_order
        .iter()
        .filter(|r| same(r, &rule.front, &rule.behind))
        .map(|r| r.range.to_frames(fps).unwrap())
        .collect();
    assert!(old_dir.contains(&(a0, a0 + 1)) && old_dir.contains(&(a1 - 1, a1)), "{old_dir:?}");
    assert!(after
        .layer_order
        .iter()
        .any(|r| same(r, &rule.behind, &rule.front) && r.range == mid));
    assert_eq!(v.changes[0].group, "scenes");
    assert_eq!(v.dependency.unwrap().frames, Some([a0 + 1, a1 - 1]));
}

#[test]
fn approved_scene_goes_back_to_review_when_its_take_changes() {
    let mut b = handoff_bundle();
    b.manifest.scenes[0].approval = Approval::Approved;
    b.manifest.scenes[0].approved_by = Some(crate::model::ApprovalStamp {
        by: "nguoi-duyet".into(),
        at: "2026-12-09T10:00:00Z".into(),
        note: String::new(),
    });
    let p = arc_patch(&b, 12, 36, 0.05);
    let a = apply_patch(&b, &p).unwrap();
    assert_eq!(a.approval_reset, vec!["handoff".to_string()]);
    let s = &a.bundle.manifest.scenes[0];
    assert_eq!(s.approval, Approval::Review);
    assert!(s.approved_by.is_none());
    // Gói gốc (revision đã duyệt) không bị đụng tới.
    assert_eq!(b.manifest.scenes[0].approval, Approval::Approved);
}

/// Gói T03 đã khoác bộ tranh thử (qua đường nhập thật), mọi tài liệu được ghim.
fn staged_bundle(tag: &str) -> Bundle {
    let dir = std::env::temp_dir().join(format!(
        "studio-hybrid-patch-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let staged = crate::fixture::staged::t03_staged(
        &Proportions::ink_tall(),
        &crate::fixture::scenes::HandoffOptions::default(),
        &crate::fixture::art::ArtFaults::default(),
        &dir,
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = with_take(handoff_bundle(), staged.take.clone());
    b.manifest.scenes[0].shots = staged.shots("handoff");
    b.library = staged.library.clone();
    let lib = &b.library;
    let pins = &mut b.manifest.library;
    pins.characters = lib.characters.iter().map(|d| pin(&d.id, d.version, d)).collect();
    pins.props = lib.props.iter().map(|d| pin(&d.id, d.version, d)).collect();
    pins.styles = lib.styles.iter().map(|d| pin(&d.id, d.version, d)).collect();
    pins.drawings = lib.drawings.iter().map(|d| pin(&d.id, d.version, d)).collect();
    pins.assets = lib.assets.iter().map(|d| pin(&d.id, d.version, d)).collect();
    b
}

#[test]
fn replace_drawing_unpins_the_old_drawing_and_rewrites_refs() {
    let mut b = staged_bundle("replace");
    let take = b.takes[0].clone();
    let lan = take.actor("lan").unwrap().character.clone();
    let old = b
        .library
        .drawings
        .iter()
        .find(|d| d.owner == lan)
        .expect("bộ tranh thử có tranh của Lan")
        .clone();
    // Phiên bản mới của cùng tranh (họa sĩ sửa nét), đã nhập vào thư viện.
    let mut new = old.clone();
    new.version += 1;
    new.reference_height_px += 1.0;
    b.manifest
        .library
        .drawings
        .push(pin(&new.id, new.version, &new));
    b.library.drawings.push(new.clone());
    let mut p = arc_patch(&b, 0, 96, 0.0);
    p.id = "thay-tranh".into();
    p.targets = vec![format!("lan/{}", old.region)];
    p.protect = vec![];
    p.base_hash = Some(canon::digest_of(&old).unwrap());
    p.op = PatchOp::ReplaceDrawing {
        owner: "lan".into(),
        region: old.region.clone(),
        from: old.doc_ref(),
        to: new.doc_ref(),
    };
    let v = preview_patch(&b, &p, None);
    assert!(v.applicable, "{:#?}", v.issues);
    let a = v.applied.as_ref().unwrap();
    assert!(a.bundle.library.drawing(&old.doc_ref()).is_none());
    assert!(a.bundle.library.drawing(&new.doc_ref()).is_some());
    assert!(!a
        .bundle
        .manifest
        .library
        .drawings
        .iter()
        .any(|x| x.matches(&old.doc_ref())));
    // Mọi tham chiếu góc tranh/hình bù tới tranh cũ đã chuyển sang tranh mới.
    for c in &a.bundle.library.characters {
        assert!(c.views.iter().all(|x| x.art != old.doc_ref()));
        assert!(c.correctives.iter().all(|x| x.art != old.doc_ref()));
    }
    assert!(v.changes.iter().any(|c| c.group == "drawings" && c.after.is_none()));
    let dep = v.dependency.as_ref().unwrap();
    assert!(!dep.measured, "thay tranh chỉ ước lượng được phạm vi");
    assert_eq!(dep.frames, Some([0, 96]));
    // Phạm vi hẹp: có thể lan ra ngoài → cần duyệt (không chặn).
    let mut narrow = p.clone();
    narrow.range = TickRange::from_frames(take.fps, 40, 60);
    let v = preview_patch(&b, &narrow, None);
    assert!(v.applicable, "{:#?}", v.issues);
    assert!(v
        .issues
        .iter()
        .any(|i| i.code == codes::PATCH_SCOPE && i.severity == Severity::Review));
    // Tranh bị khóa ở nơi nó được dùng (ngoài phạm vi bản vá) → xung đột.
    let mut locked_take = take.clone();
    locked_take.locks.push(Lock {
        id: "lock.tranh".into(),
        target: LockTarget::Drawing {
            drawing: old.id.clone(),
        },
        range: Some(TickRange::from_frames(take.fps, 70, 80)),
        reason: "Tranh đã duyệt".into(),
        approver: "nguoi-duyet".into(),
    });
    let locked = with_take(b, locked_take);
    let v = preview_patch(&locked, &narrow, None);
    assert!(!v.applicable);
    assert!(v.issues.iter().any(|i| i.code == codes::PATCH_LOCKED), "{:#?}", v.issues);
}
