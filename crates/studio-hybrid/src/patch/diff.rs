//! Xem trước bản vá: phạm vi phụ thuộc THỰC TẾ và số đo trước/sau.
//!
//! Với phép đổi trên take, [`preview_patch`] giải lại cả take trước và sau khi áp rồi so từng
//! khung (root, xương, đạo cụ, tiếp xúc). Khung đổi nằm ngoài `range` của bản vá → `PATCH_SCOPE`;
//! khung đổi chạm một khóa của take (hoặc một mục `protect` của bản vá) → `PATCH_LOCKED`; lỗi chặn
//! mới của bộ giải hoặc của kiểm tĩnh → `PATCH_RESULT_INVALID`. Tất cả là lỗi chặn: bản vá có
//! xung đột không được ghi.
//!
//! Với `reorder_layers` phạm vi là `range ∩ shot` theo cấu trúc luật lớp; với `replace_drawing`
//! phạm vi là ƯỚC LƯỢNG (mọi khung mà chủ tranh có mặt) vì chỉ bộ chọn tranh lúc dựng mới biết
//! khung nào dùng tranh đó (`measured = false`). Không có phép đo pixel ở đây.
use super::apply::{apply_patch, resolve_target, Applied};
use crate::clock::{Fps, TickRange};
use crate::issue::{codes, CheckStatus, Issue, Severity};
use crate::library::Bundle;
use crate::model::{
    HybridScene, LockTarget, Patch, PatchBase, PatchOp, RevisionChange, Take, V5Snapshot,
};
use crate::solve::{solve_take, TakeSolution, WorldFrame};
use crate::validate::validate_bundle_for;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Sai khác vị trí (mét) coi là "đổi".
pub const POSITION_EPS: f64 = 1e-9;
/// Sai khác góc (radian) coi là "đổi".
pub const ANGLE_EPS: f64 = 1e-9;

/// Một thực thể đổi theo bản vá.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityChange {
    pub id: String,
    /// `actor`, `actor.root`, `prop`, `contact`, `layer` hoặc `drawing`.
    pub kind: String,
    /// `[đầu, cuối)` của các khung đổi.
    pub frames: [i64; 2],
    /// Số khung đổi.
    pub count: usize,
    /// Độ dời lớn nhất (mét) giữa trước và sau; 0 với thứ không đo được bằng vị trí.
    pub max_shift: f64,
    pub worst_frame: i64,
}

/// Phạm vi phụ thuộc của bản vá.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    /// `true`: đo bằng giải lại và so từng khung; `false`: ước lượng theo cấu trúc dữ liệu.
    pub measured: bool,
    /// Phạm vi khai báo của bản vá, `[đầu, cuối)` theo khung.
    pub patch_frames: [i64; 2],
    /// Bao của các khung đổi (tick); trống nếu không khung nào đổi.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<TickRange>,
    /// Bao của các khung đổi, `[đầu, cuối)` theo khung.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<[i64; 2]>,
    /// Số khung đổi.
    pub changed_frames: usize,
    /// Khung biên: khung KHÔNG đổi ngay trước và ngay sau dải đổi (nếu còn trong take).
    pub boundary_frames: Vec<i64>,
    /// Khung đổi nằm ngoài phạm vi bản vá (lan ra ngoài).
    pub outside_frames: Vec<i64>,
    pub entities: Vec<EntityChange>,
    /// Shot có khung đổi.
    pub shots: Vec<String>,
    /// Những gì có thể lan theo (cache, sự kiện, hình cuối) mà phép so ở đây không đo.
    pub may_affect: Vec<String>,
}

/// Một số đo trước/sau.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measure {
    pub name: String,
    pub frame: i64,
    pub unit: String,
    pub before: Vec<f64>,
    pub after: Vec<f64>,
    /// Khoảng cách giữa trước và sau (cùng đơn vị).
    pub delta: f64,
}

/// Kết quả xem trước một bản vá.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchPreview {
    pub patch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<PatchBase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub take: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// Không có lỗi chặn: áp được.
    pub applicable: bool,
    /// `VALIDATED` khi áp được và không có lỗi cần duyệt, `REVIEW` khi chỉ có lỗi cần duyệt,
    /// `FAILED` khi có lỗi chặn.
    pub status: CheckStatus,
    pub issues: Vec<Issue>,
    pub changes: Vec<RevisionChange>,
    pub approval_reset: Vec<String>,
    /// Đoạn đường khóa được nướng lại thành khóa từng khung (tick).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baked: Option<TickRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency: Option<Dependency>,
    pub measures: Vec<Measure>,
    /// Kết quả áp (không tuần tự hóa); có khi `applicable`.
    #[serde(skip)]
    pub applied: Option<Applied>,
}

impl PatchPreview {
    fn rejected(patch: &Patch, issues: Vec<Issue>) -> PatchPreview {
        PatchPreview {
            patch: patch.id.clone(),
            base: patch.op.base(),
            take: patch.take.as_ref().map(ToString::to_string),
            scene: None,
            applicable: false,
            status: CheckStatus::Failed,
            issues,
            changes: Vec::new(),
            approval_reset: Vec::new(),
            baked: None,
            dependency: None,
            measures: Vec::new(),
            applied: None,
        }
    }

    pub fn has_blocking(&self) -> bool {
        self.issues.iter().any(|i| i.severity == Severity::Block)
    }
}

/// Các khung đổi theo từng thứ có thể khóa.
#[derive(Default)]
struct Changed {
    any: BTreeSet<i64>,
    /// (loại, id) → khung → độ dời.
    by: BTreeMap<(&'static str, String), BTreeMap<i64, f64>>,
}

impl Changed {
    fn mark(&mut self, kind: &'static str, id: &str, frame: i64, shift: f64) {
        self.any.insert(frame);
        let e = self.by.entry((kind, id.to_string())).or_default();
        let v = e.entry(frame).or_insert(0.0);
        *v = v.max(shift);
    }

    fn frames(&self, kind: &'static str, id: &str) -> Vec<i64> {
        self.by
            .get(&(kind, id.to_string()))
            .map(|m| m.keys().copied().collect())
            .unwrap_or_default()
    }
}

fn moved(a: &crate::math::Transform, b: &crate::math::Transform) -> Option<f64> {
    let d = a.translation.distance(b.translation);
    let ang = a.rotation.angle_to(b.rotation);
    (d > POSITION_EPS || ang > ANGLE_EPS || !d.is_finite()).then_some(d)
}

fn compare_frame(a: &WorldFrame, b: &WorldFrame, out: &mut Changed) {
    let f = a.frame;
    let actors: BTreeSet<&String> = a.actors.keys().chain(b.actors.keys()).collect();
    for id in actors {
        match (a.actors.get(id), b.actors.get(id)) {
            (Some(x), Some(y)) => {
                if let Some(d) = moved(&x.root, &y.root) {
                    out.mark("actor.root", id, f, d);
                }
                let mut pose: Option<f64> = None;
                let bones: BTreeSet<&String> = x.bones.keys().chain(y.bones.keys()).collect();
                for bone in bones {
                    match (x.bones.get(bone), y.bones.get(bone)) {
                        (Some(p), Some(q)) => {
                            if let Some(d) = moved(p, q) {
                                pose = Some(pose.unwrap_or(0.0).max(d));
                            }
                        }
                        _ => pose = Some(pose.unwrap_or(0.0)),
                    }
                }
                if x.hip_offset.distance(y.hip_offset) > POSITION_EPS {
                    pose = Some(pose.unwrap_or(0.0).max(x.hip_offset.distance(y.hip_offset)));
                }
                if let Some(d) = pose {
                    out.mark("actor", id, f, d);
                }
            }
            _ => out.mark("actor", id, f, 0.0),
        }
    }
    let props: BTreeSet<&String> = a.props.keys().chain(b.props.keys()).collect();
    for id in props {
        match (a.props.get(id), b.props.get(id)) {
            (Some(x), Some(y)) => {
                let mut d = moved(&x.transform, &y.transform);
                if x.hinges != y.hinges || x.kind != y.kind {
                    d = Some(d.unwrap_or(0.0));
                }
                if let Some(d) = d {
                    out.mark("prop", id, f, d);
                }
            }
            _ => out.mark("prop", id, f, 0.0),
        }
    }
    let contacts: BTreeSet<&String> = a
        .contacts
        .iter()
        .chain(b.contacts.iter())
        .map(|c| &c.id)
        .collect();
    for id in contacts {
        let x = a.contacts.iter().find(|c| c.id == *id);
        let y = b.contacts.iter().find(|c| c.id == *id);
        match (x, y) {
            (Some(x), Some(y)) => {
                let d = moved(&x.source, &y.source);
                let g = moved(&x.goal, &y.goal);
                if d.is_some() || g.is_some() {
                    out.mark("contact", id, f, d.unwrap_or(0.0).max(g.unwrap_or(0.0)));
                }
            }
            _ => out.mark("contact", id, f, 0.0),
        }
    }
}

fn span_of(frames: &[i64]) -> Option<[i64; 2]> {
    Some([*frames.first()?, *frames.last()? + 1])
}

fn frame_of(fps: Fps, t: crate::clock::Tick) -> i64 {
    fps.frame_containing(t)
}

/// Khung (của take) mà một khóa hoặc mục protect giữ, theo kiểu đích.
fn guarded_frames(
    target: &LockTarget,
    changed: &Changed,
    take: &Take,
    scenes: &[&HybridScene],
) -> Vec<(String, Vec<i64>)> {
    let fps = take.fps;
    match target {
        LockTarget::PropTransform { prop } => vec![(prop.clone(), changed.frames("prop", prop))],
        LockTarget::ActorRoot { actor } => {
            vec![(format!("{actor}.root"), changed.frames("actor.root", actor))]
        }
        LockTarget::ActorPose { actor } => vec![(actor.clone(), changed.frames("actor", actor))],
        LockTarget::Contact { contact } => {
            vec![(contact.clone(), changed.frames("contact", contact))]
        }
        LockTarget::Shot { shot } => scenes
            .iter()
            .flat_map(|s| s.shots.iter())
            .filter(|s| s.id == *shot)
            .map(|s| {
                let f: Vec<i64> = changed
                    .any
                    .iter()
                    .copied()
                    .filter(|f| s.range.contains(fps.frame_to_tick(*f)))
                    .collect();
                (format!("shot {shot}"), f)
            })
            .collect(),
        LockTarget::Other { name } => ["actor", "actor.root", "prop", "contact"]
            .into_iter()
            .map(|k| (name.clone(), changed.frames(k, name)))
            .filter(|(_, f)| !f.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn issue_key(i: &Issue) -> String {
    format!("{}|{}|{:?}", i.code, i.ids.join(","), i.range)
}

fn new_blocking<'a>(before: &[Issue], after: &'a [Issue]) -> Vec<&'a Issue> {
    let old: BTreeSet<String> = before.iter().map(issue_key).collect();
    after
        .iter()
        .filter(|i| i.severity == Severity::Block && !old.contains(&issue_key(i)))
        .collect()
}

fn result_invalid(what: &str, found: &[&Issue]) -> Issue {
    let mut i = Issue::block(
        codes::PATCH_RESULT_INVALID,
        format!("Sau khi áp bản vá, {what} có lỗi chặn mới"),
    );
    i.evidence = found
        .iter()
        .map(|x| {
            let at = x.worst_frame.map_or(String::new(), |f| format!(" khung {f}"));
            format!("{} [{}]{at}: {}", x.code, x.ids.join(", "), x.message)
        })
        .collect();
    if let Some(f) = found.iter().find_map(|x| x.worst_frame) {
        i = i.frame(f);
    }
    i
}

fn mid_frame(fps: Fps, range: &TickRange) -> i64 {
    match range.to_frames(fps) {
        Ok((a, b)) => a + (b - a - 1).max(0) / 2,
        Err(_) => frame_of(fps, range.start),
    }
}

fn vec3(v: crate::math::Vec3) -> Vec<f64> {
    vec![v.x, v.y, v.z]
}

/// Phần phụ thuộc và số đo của phép đổi trên take: giải lại trước/sau và so từng khung.
fn take_dependency(
    patch: &Patch,
    before_bundle: &Bundle,
    applied: &Applied,
    issues: &mut Vec<Issue>,
    measures: &mut Vec<Measure>,
) -> Option<Dependency> {
    let take_before = resolve_target(before_bundle, patch).ok()?.take;
    let take_after = resolve_target(&applied.bundle, patch).ok()?.take;
    let fps = take_before.fps;
    let solve = |bundle: &Bundle, take: &Take| -> Result<TakeSolution, Issue> {
        solve_take(&bundle.library, take, take.range, fps)
    };
    let before = match solve(before_bundle, take_before) {
        Ok(s) => s,
        Err(i) => {
            issues.push(result_invalid("bộ giải (trước khi áp)", &[&i]));
            return None;
        }
    };
    let after = match solve(&applied.bundle, take_after) {
        Ok(s) => s,
        Err(i) => {
            issues.push(result_invalid("bộ giải", &[&i]));
            return None;
        }
    };
    let fresh = new_blocking(&before.issues, &after.issues);
    if !fresh.is_empty() {
        issues.push(result_invalid("lời giải take", &fresh));
    }
    let mut changed = Changed::default();
    for (a, b) in before.frames.iter().zip(after.frames.iter()) {
        compare_frame(a, b, &mut changed);
    }
    let frames: Vec<i64> = changed.any.iter().copied().collect();
    let patch_frames = patch
        .range
        .to_frames(fps)
        .map(|(a, b)| [a, b])
        .unwrap_or([0, 0]);
    let outside: Vec<i64> = frames
        .iter()
        .copied()
        .filter(|f| !patch.range.contains(fps.frame_to_tick(*f)))
        .collect();
    if let Some([a, b]) = span_of(&outside) {
        issues.push(
            Issue::block(
                codes::PATCH_SCOPE,
                "Phụ thuộc của bản vá lan ra ngoài phạm vi: có khung ngoài phạm vi bị đổi sau khi \
                 giải lại",
            )
            .id(&patch.id)
            .range(TickRange::from_frames(fps, a, b))
            .frame(a)
            .evidence(format!(
                "khung ngoài phạm vi={outside:?} phạm vi=[{}, {})",
                patch_frames[0], patch_frames[1]
            )),
        );
    }
    let scenes: Vec<&HybridScene> = before_bundle
        .manifest
        .scenes
        .iter()
        .filter(|s| s.take.doc_ref() == take_before.doc_ref())
        .collect();
    // Lan vào khóa của take hoặc mục protect của chính bản vá.
    let mut guards: Vec<(String, &LockTarget, Option<TickRange>)> = take_before
        .locks
        .iter()
        .map(|l| (l.id.clone(), &l.target, l.range))
        .collect();
    for (i, t) in patch.protect.iter().enumerate() {
        guards.push((format!("protect[{i}]"), t, None));
    }
    for (id, target, range) in guards {
        let locked = range.unwrap_or(take_before.range);
        for (what, hit) in guarded_frames(target, &changed, take_before, &scenes) {
            let hit: Vec<i64> = hit
                .into_iter()
                .filter(|f| locked.contains(fps.frame_to_tick(*f)))
                .collect();
            if let Some([a, b]) = span_of(&hit) {
                issues.push(
                    Issue::block(
                        codes::PATCH_LOCKED,
                        "Phụ thuộc của bản vá lan vào thứ đã khóa (đo bằng giải lại take)",
                    )
                    .ids([id.clone(), what])
                    .range(TickRange::from_frames(fps, a, b))
                    .frame(a)
                    .evidence(format!("khung bị đổi trong khóa={hit:?}")),
                );
            }
        }
    }
    let mut entities = Vec::new();
    for ((kind, id), per) in &changed.by {
        let list: Vec<i64> = per.keys().copied().collect();
        let (worst_frame, max_shift) = per
            .iter()
            .fold((list[0], 0.0f64), |(wf, m), (f, d)| if *d > m { (*f, *d) } else { (wf, m) });
        entities.push(EntityChange {
            id: id.clone(),
            kind: kind.to_string(),
            frames: span_of(&list).unwrap_or([0, 0]),
            count: list.len(),
            max_shift,
            worst_frame,
        });
    }
    let range = span_of(&frames).map(|[a, b]| TickRange::from_frames(fps, a, b));
    let (take_first, take_end) = take_before.range.to_frames(fps).unwrap_or((0, 0));
    let boundary_frames = match span_of(&frames) {
        Some([a, b]) => [a - 1, b]
            .into_iter()
            .filter(|f| *f >= take_first && *f < take_end)
            .collect(),
        None => Vec::new(),
    };
    let shots: Vec<String> = match range {
        Some(r) => scenes
            .iter()
            .flat_map(|s| s.shots.iter())
            .filter(|s| s.range.overlaps(&r))
            .map(|s| s.id.clone())
            .collect(),
        None => Vec::new(),
    };
    let mut may_affect = Vec::new();
    if let Some(r) = range {
        for e in take_before.events.iter().filter(|e| {
            e.refs.iter().any(|x| {
                entities.iter().any(|c| c.id == *x)
                    || matches!(&patch.op, PatchOp::SetContactRange { contact, .. } if contact == x)
            })
        }) {
            let near = matches!(&patch.op, PatchOp::SetContactRange { .. }) || r.contains(e.tick);
            if near {
                may_affect.push(format!(
                    "sự kiện {} ({}) tại khung {} tham chiếu thứ bị đổi; kiểm lại cue âm/lịch",
                    e.id,
                    e.kind,
                    frame_of(fps, e.tick)
                ));
            }
        }
        may_affect.push(format!(
            "lời giải, phép chiếu và hình cuối của khung [{}, {}) (cache theo digest take tự hết hiệu lực)",
            frame_of(fps, r.start),
            frame_of(fps, r.end)
        ));
    }
    // Số đo trước/sau tối thiểu.
    let mid = mid_frame(fps, &patch.range);
    let at = |sol: &TakeSolution, f: i64| sol.frames.iter().find(|w| w.frame == f).cloned();
    if let (Some(x), Some(y)) = (at(&before, mid), at(&after, mid)) {
        let mut ids: Vec<(&str, String)> = Vec::new();
        match &patch.op {
            PatchOp::OffsetPropArc { prop, .. } => ids.push(("prop", prop.clone())),
            PatchOp::OffsetRootArc { actor, .. } => ids.push(("root", actor.clone())),
            _ => {}
        }
        for e in &entities {
            if e.kind == "prop" && !ids.iter().any(|(k, i)| *k == "prop" && *i == e.id) {
                ids.push(("prop", e.id.clone()));
            }
        }
        for (kind, id) in ids {
            let pair = match kind {
                "prop" => x
                    .props
                    .get(&id)
                    .zip(y.props.get(&id))
                    .map(|(p, q)| (p.transform.translation, q.transform.translation)),
                _ => x
                    .actors
                    .get(&id)
                    .zip(y.actors.get(&id))
                    .map(|(p, q)| (p.root.translation, q.root.translation)),
            };
            if let Some((p, q)) = pair {
                measures.push(Measure {
                    name: format!("{}.{id}.position", if kind == "prop" { "prop" } else { "actor.root" }),
                    frame: mid,
                    unit: "m".into(),
                    before: vec3(p),
                    after: vec3(q),
                    delta: p.distance(q),
                });
            }
        }
    }
    // Sai số tiếp xúc lớn nhất trong phạm vi bản vá, trước/sau.
    let mut contact_ids: BTreeSet<String> = BTreeSet::new();
    for w in before.frames.iter().chain(after.frames.iter()) {
        if patch.range.contains(w.tick) {
            contact_ids.extend(w.contacts.iter().map(|c| c.id.clone()));
        }
    }
    for id in contact_ids {
        let worst = |sol: &TakeSolution| {
            sol.frames
                .iter()
                .filter(|w| patch.range.contains(w.tick))
                .filter_map(|w| w.contacts.iter().find(|c| c.id == id).map(|c| (w.frame, c.position_error)))
                .fold(None, |m: Option<(i64, f64)>, (f, e)| match m {
                    Some((_, b)) if b >= e => m,
                    _ => Some((f, e)),
                })
        };
        let (b, a) = (worst(&before), worst(&after));
        let frame = a.or(b).map_or(mid, |(f, _)| f);
        let (bv, av) = (b.map_or(0.0, |x| x.1), a.map_or(0.0, |x| x.1));
        measures.push(Measure {
            name: format!("contact.{id}.maxPositionError"),
            frame,
            unit: "m".into(),
            before: vec![bv],
            after: vec![av],
            delta: (av - bv).abs(),
        });
    }
    Some(Dependency {
        measured: true,
        patch_frames,
        range,
        frames: span_of(&frames),
        changed_frames: frames.len(),
        boundary_frames,
        outside_frames: outside,
        entities,
        shots,
        may_affect,
    })
}

/// Phụ thuộc theo cấu trúc của `reorder_layers` và `replace_drawing`.
fn structural_dependency(
    patch: &Patch,
    before_bundle: &Bundle,
    take: &Take,
    issues: &mut Vec<Issue>,
) -> Option<Dependency> {
    let fps = take.fps;
    let patch_frames = patch
        .range
        .to_frames(fps)
        .map(|(a, b)| [a, b])
        .unwrap_or([0, 0]);
    let to_frames = |r: &TickRange| r.to_frames(fps).ok().map(|(a, b)| [a, b]);
    match &patch.op {
        PatchOp::ReorderLayers {
            shot,
            front,
            behind,
        } => {
            let s = before_bundle
                .manifest
                .scenes
                .iter()
                .flat_map(|s| s.shots.iter())
                .find(|s| s.id == *shot)?;
            let r = s.range.intersect(&patch.range)?;
            let span = to_frames(&r).unwrap_or([0, 0]);
            let entity = |l: &crate::model::LayerRef| EntityChange {
                id: format!("{}/{}", l.owner, l.layer),
                kind: "layer".into(),
                frames: span,
                count: (span[1] - span[0]).max(0) as usize,
                max_shift: 0.0,
                worst_frame: span[0],
            };
            Some(Dependency {
                measured: false,
                patch_frames,
                range: Some(r),
                frames: Some(span),
                changed_frames: (span[1] - span[0]).max(0) as usize,
                boundary_frames: [span[0] - 1, span[1]]
                    .into_iter()
                    .filter(|f| s.range.contains(fps.frame_to_tick(*f)))
                    .collect(),
                outside_frames: Vec::new(),
                entities: vec![entity(front), entity(behind)],
                shots: vec![shot.clone()],
                may_affect: vec![format!(
                    "hình cuối và cache dựng của shot {shot} trong khung [{}, {}) (thứ tự che); \
                     phép so pixel cần chạy render",
                    span[0], span[1]
                )],
            })
        }
        PatchOp::ReplaceDrawing {
            owner,
            region,
            from,
            to,
        } => {
            let old = before_bundle.library.drawing(from)?;
            let mut range: Option<TickRange> = None;
            let mut shots = Vec::new();
            for s in &before_bundle.manifest.scenes {
                let Some(t) = before_bundle.take_by_pin(&s.take) else {
                    continue;
                };
                let uses = t.actors.iter().any(|a| a.character == old.owner)
                    || t.props.iter().any(|p| p.prop == old.owner);
                if !uses || t.doc_ref() != take.doc_ref() {
                    continue;
                }
                for sh in &s.shots {
                    shots.push(sh.id.clone());
                    range = Some(match range {
                        None => sh.range,
                        Some(r) => TickRange::new(r.start.min(sh.range.start), r.end.max(sh.range.end)),
                    });
                }
            }
            let span = range.as_ref().and_then(to_frames);
            if let Some(r) = range {
                if !patch.range.contains_range(&r) {
                    issues.push(
                        Issue::review(
                            codes::PATCH_SCOPE,
                            "Thay tranh có thể đổi cả khung ngoài phạm vi bản vá (mọi khung chọn \
                             tranh này); cần dựng lại để đo",
                        )
                        .ids([patch.id.clone(), from.to_string()])
                        .range(r)
                        .evidence(format!("ước lượng={span:?} phạm vi={patch_frames:?}")),
                    );
                }
                // Khóa tranh/vùng ở bất kỳ đâu trong phạm vi ước lượng.
                for l in &take.locks {
                    let hit = match &l.target {
                        LockTarget::Drawing { drawing } => *drawing == from.id || *drawing == to.id,
                        LockTarget::Region {
                            owner: o,
                            region: g,
                        } => o == owner && g == region,
                        _ => false,
                    };
                    let locked = l.range.unwrap_or(take.range);
                    if let (true, Some(x)) = (hit, locked.intersect(&r)) {
                        issues.push(
                            Issue::block(
                                codes::PATCH_LOCKED,
                                "Tranh bị thay được dùng trong khoảng đã khóa",
                            )
                            .id(&l.id)
                            .range(x)
                            .frame(frame_of(fps, x.start)),
                        );
                    }
                }
            }
            Some(Dependency {
                measured: false,
                patch_frames,
                range,
                frames: span,
                changed_frames: span.map_or(0, |[a, b]| (b - a).max(0) as usize),
                boundary_frames: Vec::new(),
                outside_frames: Vec::new(),
                entities: vec![EntityChange {
                    id: format!("{owner}/{region}"),
                    kind: "drawing".into(),
                    frames: span.unwrap_or([0, 0]),
                    count: span.map_or(0, |[a, b]| (b - a).max(0) as usize),
                    max_shift: 0.0,
                    worst_frame: span.map_or(0, |[a, _]| a),
                }],
                shots,
                may_affect: vec![format!(
                    "mọi khung chọn tranh {from} (vùng {region} của {owner}) chuyển sang {to}; \
                     hình cuối, kiểm nét và cache dựng của các khung đó"
                )],
            })
        }
        _ => None,
    }
}

/// Xem trước `patch` trên `bundle`: cổng bản vá, áp thử, phạm vi phụ thuộc, xung đột và số đo.
/// Không đọc đĩa. `v5` (nếu có) cho phép so kiểm tĩnh trước/sau gồm cả liên kết v5.
pub fn preview_patch(bundle: &Bundle, patch: &Patch, v5: Option<&V5Snapshot>) -> PatchPreview {
    let applied = match apply_patch(bundle, patch) {
        Ok(a) => a,
        Err(issues) => return PatchPreview::rejected(patch, issues),
    };
    let mut issues = applied.warnings.clone();
    let mut measures = Vec::new();
    let dependency = match patch.op.base() {
        Some(PatchBase::Take) => {
            take_dependency(patch, bundle, &applied, &mut issues, &mut measures)
        }
        _ => {
            let take = resolve_target(bundle, patch).ok().map(|t| t.take);
            take.and_then(|t| structural_dependency(patch, bundle, t, &mut issues))
        }
    };
    // Kiểm tĩnh trước/sau: bản vá không được thêm lỗi chặn mới.
    let before = validate_bundle_for(bundle, v5, None);
    let after = validate_bundle_for(&applied.bundle, v5, None);
    let fresh = new_blocking(&before.issues, &after.issues);
    if !fresh.is_empty() {
        issues.push(result_invalid("kiểm tĩnh của dự án", &fresh));
    }
    let blocking = issues.iter().any(|i| i.severity == Severity::Block);
    let review = issues.iter().any(|i| i.severity == Severity::Review);
    PatchPreview {
        patch: patch.id.clone(),
        base: patch.op.base(),
        take: Some(applied.take.to_string()),
        scene: Some(applied.scene.clone()),
        applicable: !blocking,
        status: if blocking {
            CheckStatus::Failed
        } else if review {
            CheckStatus::Review
        } else {
            CheckStatus::Validated
        },
        issues,
        changes: applied.changes.clone(),
        approval_reset: applied.approval_reset.clone(),
        baked: applied.baked,
        dependency,
        measures,
        applied: (!blocking).then_some(applied),
    }
}
