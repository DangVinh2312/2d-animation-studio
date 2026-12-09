//! Áp bản vá lên gói đã nạp: hàm thuần, không đọc đĩa, không đọc đồng hồ.
//!
//! [`apply_patch`] chạy cổng [`crate::validate::validate_patch_in`] TRƯỚC; có lỗi chặn thì trả
//! `Err` và không đổi gì. Gói kết quả có manifest đã ghim digest mới của mọi tài liệu bị đổi
//! (cùng `id@version`: phiên bản tài liệu do người duyệt nâng, còn revision là lịch sử nội dung).
//!
//! # Nướng lại đường khóa (`offset_prop_arc`, `offset_root_arc`)
//!
//! Độ nâng cung `delta · sin²(π (t − i) / (j − i − 1))` được tính tại từng khung `t` của
//! `[i, j)`. Đường khóa (`TransformKey`) nội suy giữa các khóa nên không cộng được một cung vào
//! nó mà giữ nguyên các khung khác. Vì vậy đoạn đường từ khóa cuối `≤ i` tới khóa đầu `≥ j − 1`
//! được NƯỚNG thành một khóa mỗi khung: giá trị lấy mẫu từ đường cũ tại đúng khung đó, cộng độ
//! nâng (bằng 0 ngoài `i < t < j − 1`). Khóa nướng dùng nội suy tuyến tính; khóa biên cuối giữ
//! `interp` cũ nên đoạn sau nó không đổi. Lấy mẫu tại đúng tick của một khóa trả nguyên giá trị
//! khóa, nên mọi khung ngoài `(i, j − 1)` giữ ĐÚNG từng bit; giữa hai khung liền nhau giá trị là
//! tuyến tính (bộ giải và bộ dựng chỉ lấy mẫu tại đầu khung).
use crate::canon;
use crate::clock::{Fps, Tick, TickRange};
use crate::ids::{Digest, DocRef};
use crate::issue::{codes, Issue, Severity};
use crate::library::Bundle;
use crate::model::track::sample_transform;
use crate::model::{
    Approval, HybridScene, Interp, LayerOrderRule, Patch, PatchBase, PatchOp, PropDriver,
    RevisionChange, Take, TransformKey,
};
use crate::validate::{validate_patch_in, PatchContext};

/// Kết quả thuần của việc áp một bản vá.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// Gói sau khi áp: manifest đã ghim digest mới, take/thư viện đã thay.
    pub bundle: Bundle,
    /// Take là ngữ cảnh của bản vá.
    pub take: DocRef,
    /// Cảnh là ngữ cảnh của bản vá (cảnh đầu tiên ghim take, hoặc cảnh chứa shot bị sửa).
    pub scene: String,
    /// Tài liệu đổi digest.
    pub changes: Vec<RevisionChange>,
    /// Cảnh bị đưa từ `approved` về `review`.
    pub approval_reset: Vec<String>,
    /// Lỗi không chặn của cổng bản vá.
    pub warnings: Vec<Issue>,
    /// Đoạn đường khóa bị nướng lại thành khóa từng khung (tick), nếu có.
    pub baked: Option<TickRange>,
}

/// Ngữ cảnh đã phân giải của một bản vá trong gói: chỉ số cảnh và take hiện hành.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub scene: &'a HybridScene,
    pub take: &'a Take,
}

fn block(code: &str, message: impl Into<String>) -> Issue {
    Issue::block(code, message)
}

/// Tìm cảnh và take mà bản vá nhắm tới. `patch.take` (nếu có) chọn take; `reorder_layers` chọn
/// cảnh chứa shot; không nêu take mà dự án chỉ có một take thì dùng take đó.
pub fn resolve_target<'a>(bundle: &'a Bundle, patch: &Patch) -> Result<Target<'a>, Issue> {
    let scenes = &bundle.manifest.scenes;
    let candidates: Vec<&HybridScene> = match &patch.take {
        Some(r) => scenes.iter().filter(|s| s.take.matches(r)).collect(),
        None => {
            let mut takes: Vec<String> = scenes.iter().map(|s| s.take.to_string()).collect();
            takes.sort();
            takes.dedup();
            if takes.len() > 1 && !matches!(patch.op, PatchOp::ReorderLayers { .. }) {
                return Err(block(
                    codes::PATCH_CONTEXT_MISSING,
                    "Bản vá không nêu take mà dự án có nhiều take",
                )
                .id(&patch.id)
                .evidence(format!("takes=[{}]", takes.join(", "))));
            }
            scenes.iter().collect()
        }
    };
    let scene = match &patch.op {
        PatchOp::ReorderLayers { shot, .. } => candidates
            .iter()
            .find(|s| s.shots.iter().any(|x| x.id == *shot))
            .or(candidates.first()),
        _ => candidates.first(),
    }
    .copied()
    .ok_or_else(|| {
        block(
            codes::BAD_REFERENCE,
            "Không có cảnh nào trong manifest ghim take của bản vá",
        )
        .ids([patch.id.clone(), patch.take.as_ref().map_or(String::new(), DocRef::to_string)])
    })?;
    let take = bundle.take_by_pin(&scene.take).ok_or_else(|| {
        block(codes::OBJECT_MISSING, "Không nạp được take của bản vá từ kho đối tượng")
            .id(scene.take.to_string())
    })?;
    Ok(Target { scene, take })
}

/// Độ nâng cung tại khung `t` của khoảng khung `[i, j)`: `delta · sin²(π (t − i) / (j − i − 1))`
/// với `i < t < j − 1`, bằng 0 ở hai khung biên và ngoài khoảng. Cùng công thức `offset_arc_y`.
pub fn arc_offset(i: i64, j: i64, t: i64, delta: f64) -> f64 {
    let span = j - i - 1;
    if span < 2 || t <= i || t >= j - 1 {
        return 0.0;
    }
    let s = (std::f64::consts::PI * (t - i) as f64 / span as f64).sin();
    delta * s * s
}

/// Nướng đoạn `[lo, hi]` (tick, trên biên khung) của đường khóa thành khóa từng khung, cộng
/// `offset(khung)` vào phần dời. Trả đường mới và đoạn đã nướng; `None` nếu đường rỗng.
fn bake(
    keys: &[TransformKey],
    fps: Fps,
    lo: Tick,
    hi: Tick,
    offset: &dyn Fn(i64) -> crate::math::Vec3,
) -> Option<(Vec<TransformKey>, TickRange)> {
    if keys.is_empty() {
        return None;
    }
    let k0 = keys.iter().rev().find(|k| k.tick <= lo).map_or(lo, |k| k.tick);
    let k1 = keys.iter().find(|k| k.tick >= hi).map_or(hi, |k| k.tick);
    let last_interp = keys
        .iter()
        .find(|k| k.tick == k1)
        .map_or(Interp::Hold, |k| k.interp);
    let mut ticks = vec![k0];
    let mut f = fps.frame_containing(k0);
    loop {
        let t = fps.frame_to_tick(f);
        if t > k1 {
            break;
        }
        if t > k0 && t < k1 {
            ticks.push(t);
        }
        f += 1;
    }
    if k1 > k0 {
        ticks.push(k1);
    }
    let mut out: Vec<TransformKey> = keys.iter().filter(|k| k.tick < k0).cloned().collect();
    for (n, &t) in ticks.iter().enumerate() {
        let mut tr = sample_transform(keys, t)?;
        if fps.is_on_frame(t) {
            if let Ok(frame) = fps.tick_to_frame(t) {
                tr.translation = tr.translation + offset(frame);
            }
        }
        let interp = if n + 1 == ticks.len() {
            last_interp
        } else {
            Interp::Linear
        };
        out.push(TransformKey {
            tick: t,
            transform: tr,
            interp,
        });
    }
    out.extend(keys.iter().filter(|k| k.tick > k1).cloned());
    Some((out, TickRange::new(k0, k1)))
}

fn hull(a: Option<TickRange>, b: TickRange) -> TickRange {
    match a {
        None => b,
        Some(a) => TickRange::new(a.start.min(b.start), a.end.max(b.end)),
    }
}

/// Áp phép đổi lên take. Trả take mới và đoạn đường đã nướng.
fn apply_to_take(
    take: &Take,
    patch: &Patch,
) -> Result<(Take, Option<TickRange>), Issue> {
    let fps = take.fps;
    let (i, j) = patch.range.to_frames(fps).map_err(|e| {
        block(codes::PATCH_SCOPE, format!("Phạm vi bản vá không trên biên khung: {e}")).id(&patch.id)
    })?;
    let mut out = take.clone();
    let mut baked = None;
    // Đoạn cần nướng: khung i … j − 1 (hai khung biên có độ nâng 0).
    let window = |lo_frame: i64, hi_frame: i64| (fps.frame_to_tick(lo_frame), fps.frame_to_tick(hi_frame));
    match &patch.op {
        PatchOp::OffsetPropArc { prop, axis, delta } => {
            let track = out
                .props
                .iter_mut()
                .find(|p| p.id == *prop)
                .ok_or_else(|| block(codes::BAD_REFERENCE, "Không có đạo cụ này trong take").id(prop))?;
            // Mọi khung có độ nâng khác 0 phải do một đường vật (`curve`) điều khiển.
            let mut spans: Vec<usize> = Vec::new();
            for t in (i + 1)..(j - 1) {
                let tick = fps.frame_to_tick(t);
                let Some(si) = track.drivers.iter().position(|d| d.range.contains(tick)) else {
                    return Err(block(
                        codes::PATCH_NOT_APPLICABLE,
                        "Khung trong phạm vi không có nguồn điều khiển đạo cụ",
                    )
                    .ids([patch.id.clone(), prop.clone()])
                    .frame(t));
                };
                if !matches!(track.drivers[si].driver, PropDriver::Curve { .. }) {
                    return Err(block(
                        codes::PATCH_NOT_APPLICABLE,
                        "Chỉ nâng cung được trên đường vật (curve); khung này do nguồn khác điều \
                         khiển (tay dẫn, mặt đỡ hoặc quỹ đạo tự do)",
                    )
                    .ids([patch.id.clone(), prop.clone()])
                    .frame(t)
                    .evidence(format!(
                        "nguồn={}",
                        crate::solve::DriverKind::of(&track.drivers[si].driver).as_str()
                    )));
                }
                if !spans.contains(&si) {
                    spans.push(si);
                }
            }
            for si in spans {
                let span = track.drivers[si].range;
                let PropDriver::Curve { keys } = &mut track.drivers[si].driver else {
                    continue;
                };
                // Cửa sổ [i, j − 1] cắt theo khoảng nguồn.
                let (first, end) = span.to_frames(fps).unwrap_or((i, j));
                let (lo, hi) = window(i.max(first), (j - 1).min(end - 1));
                let (axis, delta) = (*axis, *delta);
                let (new_keys, r) = bake(keys, fps, lo, hi, &|t| axis * arc_offset(i, j, t, delta))
                    .ok_or_else(|| {
                        block(codes::PATCH_NOT_APPLICABLE, "Đường vật không có khóa nào")
                            .ids([patch.id.clone(), prop.clone()])
                    })?;
                *keys = new_keys;
                baked = Some(hull(baked, r));
            }
        }
        PatchOp::OffsetRootArc {
            actor,
            axis,
            delta,
        } => {
            let track = out
                .actors
                .iter_mut()
                .find(|a| a.id == *actor)
                .ok_or_else(|| block(codes::BAD_REFERENCE, "Không có diễn viên này trong take").id(actor))?;
            let (lo, hi) = window(i, j - 1);
            let (axis, delta) = (*axis, *delta);
            let (new_keys, r) = bake(&track.root, fps, lo, hi, &|t| axis * arc_offset(i, j, t, delta))
                .ok_or_else(|| {
                    block(codes::PATCH_NOT_APPLICABLE, "Đường root không có khóa nào")
                        .ids([patch.id.clone(), actor.clone()])
                })?;
            track.root = new_keys;
            baked = Some(r);
        }
        PatchOp::SetContactRange { contact, range } => {
            let c = out
                .contacts
                .iter_mut()
                .find(|c| c.id == *contact)
                .ok_or_else(|| block(codes::BAD_REFERENCE, "Không có tiếp xúc này trong take").id(contact))?;
            c.range = *range;
        }
        PatchOp::SetContactOffset { contact, offset } => {
            let c = out
                .contacts
                .iter_mut()
                .find(|c| c.id == *contact)
                .ok_or_else(|| block(codes::BAD_REFERENCE, "Không có tiếp xúc này trong take").id(contact))?;
            c.offset = *offset;
        }
        _ => {}
    }
    Ok((out, baked))
}

/// Đổi thứ tự che trong shot: luật ngược chiều cũ bị cắt khỏi phạm vi, luật mới phủ
/// `phạm vi ∩ shot`. Luật cùng chiều đã phủ kín thì không thêm.
fn reorder(scene: &mut HybridScene, patch: &Patch) -> Result<(), Issue> {
    let PatchOp::ReorderLayers {
        shot,
        front,
        behind,
    } = &patch.op
    else {
        return Ok(());
    };
    let s = scene
        .shots
        .iter_mut()
        .find(|s| s.id == *shot)
        .ok_or_else(|| block(codes::BAD_REFERENCE, "Không có shot này trong cảnh").id(shot))?;
    let Some(range) = s.range.intersect(&patch.range) else {
        return Err(block(codes::PATCH_SCOPE, "Phạm vi bản vá không chạm shot").id(shot));
    };
    let mut rules = Vec::new();
    for r in s.layer_order.drain(..) {
        let reversed = r.front == *behind && r.behind == *front;
        match (reversed, r.range.intersect(&range)) {
            (true, Some(_)) => {
                for part in [
                    TickRange::new(r.range.start, range.start),
                    TickRange::new(range.end, r.range.end),
                ] {
                    if part.is_valid() {
                        rules.push(LayerOrderRule {
                            range: part,
                            ..r.clone()
                        });
                    }
                }
            }
            _ => rules.push(r),
        }
    }
    let covered = rules
        .iter()
        .any(|r| r.front == *front && r.behind == *behind && r.region.is_none() && r.range.contains_range(&range));
    if !covered {
        rules.push(LayerOrderRule {
            range,
            front: front.clone(),
            behind: behind.clone(),
            region: None,
            reason: format!("bản vá {}", patch.id),
        });
    }
    s.layer_order = rules;
    Ok(())
}

fn digest(doc: &impl serde::Serialize) -> Result<Digest, Issue> {
    canon::digest_of(doc).map_err(|e| e.to_issue())
}

/// Áp `patch` lên `bundle`. Cổng bản vá chạy trước; lỗi chặn (của cổng hoặc của chính phép đổi)
/// trả `Err` với danh sách lỗi và không đổi gì. Thành công trả gói mới cùng các tài liệu đổi digest.
pub fn apply_patch(bundle: &Bundle, patch: &Patch) -> Result<Applied, Vec<Issue>> {
    let target = resolve_target(bundle, patch).map_err(|i| vec![i])?;
    let ctx = PatchContext {
        take: target.take,
        scene: Some(target.scene),
        library: Some(&bundle.library),
    };
    let gate = validate_patch_in(patch, &ctx);
    let (blocking, warnings): (Vec<Issue>, Vec<Issue>) =
        gate.into_iter().partition(|i| i.severity == Severity::Block);
    if !blocking.is_empty() {
        return Err(blocking);
    }
    let take_ref = target.take.doc_ref();
    let scene_id = target.scene.scene_id.clone();
    let mut next = bundle.clone();
    let mut changes = Vec::new();
    let mut baked = None;
    // Cảnh mà nội dung hình của nó đổi theo bản vá; cảnh đã duyệt trong số này về `review`.
    let mut touched_scenes: Vec<String> = Vec::new();
    match patch.op.base() {
        Some(PatchBase::Take) => {
            let old_pin = target.scene.take.clone();
            let (new_take, b) = apply_to_take(target.take, patch).map_err(|i| vec![i])?;
            baked = b;
            let new_digest = digest(&new_take).map_err(|i| vec![i])?;
            if new_digest != old_pin.digest {
                for s in next.manifest.scenes.iter_mut().filter(|s| s.take == old_pin) {
                    s.take.digest = new_digest.clone();
                    touched_scenes.push(s.scene_id.clone());
                }
                let old_digest = old_pin.digest.clone();
                next.takes
                    .retain(|t| !(t.doc_ref() == take_ref && digest(t).is_ok_and(|d| d == old_digest)));
                next.takes.push(new_take);
                changes.push(RevisionChange {
                    group: "takes".into(),
                    id: take_ref.to_string(),
                    before: Some(old_pin.digest),
                    after: Some(new_digest),
                });
            }
        }
        Some(PatchBase::Scene) => {
            let idx = next
                .manifest
                .scenes
                .iter()
                .position(|s| s.scene_id == scene_id)
                .expect("cảnh đã phân giải có trong manifest");
            let before = digest(&next.manifest.scenes[idx]).map_err(|i| vec![i])?;
            reorder(&mut next.manifest.scenes[idx], patch).map_err(|i| vec![i])?;
            let after = digest(&next.manifest.scenes[idx]).map_err(|i| vec![i])?;
            if before != after {
                touched_scenes.push(scene_id.clone());
                changes.push(RevisionChange {
                    group: "scenes".into(),
                    id: scene_id.clone(),
                    before: Some(before),
                    after: Some(after),
                });
            }
        }
        Some(PatchBase::Drawing) => {
            let PatchOp::ReplaceDrawing {
                owner,
                region,
                from,
                to,
            } = &patch.op
            else {
                unreachable!("chỉ replace_drawing sửa tranh");
            };
            let lib = &bundle.library;
            let (Some(old), Some(new)) = (lib.drawing(from), lib.drawing(to)) else {
                return Err(vec![block(codes::BAD_REFERENCE, "Thiếu tranh của bản vá").id(&patch.id)]);
            };
            let owner_ref = match target.take.entity(owner) {
                Some(crate::model::Entity::Actor(a)) => Some(a.character.clone()),
                Some(crate::model::Entity::Prop(p)) => Some(p.prop.clone()),
                None => None,
            };
            let mut why = Vec::new();
            if old.region != *region || new.region != *region {
                why.push(format!("vùng: từ={} tới={} bản vá={region}", old.region, new.region));
            }
            if old.owner != new.owner || owner_ref.as_ref() != Some(&old.owner) {
                why.push(format!(
                    "chủ: từ={} tới={} diễn viên/đạo cụ={}",
                    old.owner,
                    new.owner,
                    owner_ref.map_or("?".to_string(), |r| r.to_string())
                ));
            }
            if from == to {
                why.push("tranh thay trùng tranh cũ".to_string());
            }
            if !why.is_empty() {
                let mut i = block(
                    codes::PATCH_NOT_APPLICABLE,
                    "Tranh thay phải cùng chủ và cùng vùng với tranh bị thay",
                )
                .ids([patch.id.clone(), from.to_string(), to.to_string()]);
                i.evidence = why;
                return Err(vec![i]);
            }
            let old_digest = digest(old).map_err(|i| vec![i])?;
            next.manifest
                .library
                .drawings
                .retain(|p| !(p.matches(from) && p.digest == old_digest));
            next.library
                .drawings
                .retain(|d| !(d.doc_ref() == *from && digest(d).is_ok_and(|g| g == old_digest)));
            changes.push(RevisionChange {
                group: "drawings".into(),
                id: from.to_string(),
                before: Some(old_digest),
                after: None,
            });
            // Góc tranh và hình bù của nhân vật trỏ vào tranh cũ thì chuyển sang tranh mới.
            for c in next.library.characters.iter_mut() {
                let before = digest(c).map_err(|i| vec![i])?;
                let mut hit = false;
                for v in c.views.iter_mut().filter(|v| v.art == *from) {
                    v.art = to.clone();
                    hit = true;
                }
                for x in c.correctives.iter_mut().filter(|x| x.art == *from) {
                    x.art = to.clone();
                    hit = true;
                }
                if !hit {
                    continue;
                }
                let after = digest(c).map_err(|i| vec![i])?;
                for p in next
                    .manifest
                    .library
                    .characters
                    .iter_mut()
                    .filter(|p| p.matches(&c.doc_ref()) && p.digest == before)
                {
                    p.digest = after.clone();
                }
                changes.push(RevisionChange {
                    group: "characters".into(),
                    id: c.doc_ref().to_string(),
                    before: Some(before),
                    after: Some(after),
                });
            }
            for s in &next.manifest.scenes {
                let uses = bundle.take_by_pin(&s.take).is_some_and(|t| {
                    t.actors.iter().any(|a| a.character == old.owner)
                        || t.props.iter().any(|p| p.prop == old.owner)
                });
                if uses {
                    touched_scenes.push(s.scene_id.clone());
                }
            }
        }
        None => {
            return Err(vec![block(
                codes::PATCH_NOT_APPLICABLE,
                "Phép đổi chưa được engine mô hình hóa; chỉ lưu được đề xuất, không áp được",
            )
            .id(&patch.id)]);
        }
    }
    let mut approval_reset = Vec::new();
    if !changes.is_empty() {
        for s in next.manifest.scenes.iter_mut() {
            if touched_scenes.contains(&s.scene_id) && s.approval == Approval::Approved {
                s.approval = Approval::Review;
                s.approved_by = None;
                approval_reset.push(s.scene_id.clone());
            }
        }
        // Digest "sau" của cảnh phải tính sau khi đặt lại trạng thái duyệt.
        for c in changes.iter_mut().filter(|c| c.group == "scenes") {
            if let Some(s) = next.manifest.scene(&c.id) {
                c.after = Some(digest(s).map_err(|i| vec![i])?);
            }
        }
    }
    Ok(Applied {
        bundle: next,
        take: take_ref,
        scene: scene_id,
        changes,
        approval_reset,
        warnings,
        baked,
    })
}
