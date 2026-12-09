//! Kế hoạch thứ tự lớp cho một khung (M2 bước II, E06): độ sâu chiếu có vùng chết, luật thứ tự
//! của shot, và vùng ngón khi nắm vật (lòng tay sau vật, ngón trước vật).
//!
//! # Quy tắc
//!
//! 1. **Độ sâu vùng.** Độ sâu của một vùng tranh là trung bình độ sâu camera của các xương trong
//!    `Drawing.frames` (thiếu thì độ sâu root); của vật là độ sâu tâm hộp. Độ sâu hiệu dụng chỉ
//!    cập nhật khi lệch quá `DEPTH_DEADBAND_RATIO·H/2` so với giá trị đang giữ (trạng thái trong
//!    `SelectionState.depths`), để hai vùng gần đồng phẳng không đổi trước/sau qua lại.
//! 2. **Thứ tự nền.** Xa vẽ trước: theo `độ sâu hiệu dụng + depthBiasM` giảm dần, rồi thực thể,
//!    vùng, `layer.order`, ID lớp.
//! 3. **Ràng buộc.** Luật `layerOrder` của shot đang hiệu lực (khớp `surface`, rồi ID lớp, rồi
//!    vùng của chủ). Khi một tiếp xúc khóa nối socket của tay với socket `S` của vật có
//!    `FingerZone{socket: S}`: nếu điểm nắm không nằm sau tâm vật quá vùng chết thì lớp có
//!    `surface ∈ zone.layers` (ngón) vẽ SAU mọi lớp của vật và các lớp khác của vùng tay (lòng
//!    tay) vẽ TRƯỚC mọi lớp của vật; nếu điểm nắm nằm hẳn sau vật thì cả vùng tay vẽ trước vật.
//! 4. **Sắp.** Kahn, mỗi bước lấy lớp sẵn sàng có thứ hạng nền nhỏ nhất. Luật của shot được nhận
//!    lần lượt; luật tạo vòng với vùng ngón hoặc luật trước nó bị bỏ, `LAYER_ORDER_CYCLE` (chặn).
//! 5. **Kiểm.** [`check_order`] đo lại thứ tự cuối theo các ràng buộc vùng ngón: ngón không ở trước
//!    vật hoặc lòng tay không ở sau vật là `FINGER_ORDER` (chặn).
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ids::DocRef;
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::model::{Drawing, HybridShot, Take};
use crate::projection::ShotFrame;

use super::select::FrameChoice;

/// Vùng chết của độ sâu hiệu dụng, tỷ lệ với H (dùng nửa giá trị mỗi phía).
pub const DEPTH_DEADBAND_RATIO: f64 = 0.01;

/// Một lớp tranh trong thứ tự vẽ của khung (phần tử đầu vẽ trước, nằm dưới cùng).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct LayerSlot {
    pub entity: String,
    pub region: String,
    /// `id@version` của tranh.
    pub drawing: String,
    pub layer: String,
    pub surface: String,
    /// Độ sâu dùng để xếp (mét): độ sâu hiệu dụng của vùng + `depthBiasM` của lớp.
    pub depth_m: f64,
    pub mirrored: bool,
}

impl LayerSlot {
    fn id(&self) -> String {
        format!("{}/{}/{}", self.entity, self.region, self.layer)
    }
}

/// Ràng buộc vùng ngón của một tiếp xúc nắm tại khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct FingerRule {
    pub contact: String,
    pub hand: String,
    pub region: String,
    pub prop: String,
    pub zone: String,
    /// ID lớp ngón (vẽ trước vật khi `fingersFront`).
    pub fingers: Vec<String>,
    /// ID các lớp còn lại của vùng tay (lòng tay, vẽ sau vật).
    pub palm: Vec<String>,
    pub fingers_front: bool,
    /// Độ sâu tâm vật − độ sâu điểm nắm (mét): dương là điểm nắm ở phía camera.
    pub margin_m: f64,
}

/// Thứ tự lớp của một khung.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FrameOrder {
    pub layers: Vec<LayerSlot>,
    pub fingers: Vec<FingerRule>,
    pub issues: Vec<Issue>,
}

fn drawing_of<'a>(lib: &'a Library, id: Option<&str>) -> Option<&'a Drawing> {
    id.and_then(DocRef::parse).and_then(|r| lib.drawing(&r))
}

fn scene_height(frame: &ShotFrame) -> f64 {
    frame
        .actors
        .iter()
        .map(|a| a.height_m)
        .filter(|h| h.is_finite() && *h > 0.0)
        .fold(None, |m: Option<f64>, h| Some(m.map_or(h, |m| m.min(h))))
        .unwrap_or(1.0)
}

/// Độ sâu đo được của một vùng tại khung.
fn region_depth(lib: &Library, frame: &ShotFrame, entity: &str, drawing: &str) -> Option<f64> {
    if let Some(p) = frame.prop(entity) {
        return p.center.depth;
    }
    let a = frame.actor(entity)?;
    let d = drawing_of(lib, Some(drawing));
    let depths: Vec<f64> = d
        .map(|d| {
            d.frames
                .iter()
                .filter_map(|f| a.bones.get(&f.bone).and_then(|b| b.at.depth))
                .collect()
        })
        .unwrap_or_default();
    if depths.is_empty() {
        a.root.depth
    } else {
        Some(depths.iter().sum::<f64>() / depths.len() as f64)
    }
}

/// Lớp của luật thứ tự khớp tên `name` của chủ `owner`.
pub fn matches(s: &LayerSlot, owner: &str, name: &str) -> bool {
    s.entity == owner && (s.surface == name || s.layer == name || s.region == name)
}

/// Sắp Kahn: mỗi bước lấy chỉ số nhỏ nhất đang sẵn sàng (chỉ số = thứ hạng nền); `Err` trả các
/// đỉnh còn kẹt khi có vòng.
fn toposort(n: usize, edges: &[(usize, usize)]) -> Result<Vec<usize>, Vec<usize>> {
    let mut indeg = vec![0usize; n];
    for &(_, b) in edges {
        indeg[b] += 1;
    }
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let Some(next) = (0..n).find(|&i| !done[i] && indeg[i] == 0) else {
            let left: Vec<usize> = (0..n).filter(|&i| !done[i]).collect();
            return Err(left);
        };
        done[next] = true;
        out.push(next);
        for &(a, b) in edges {
            if a == next {
                indeg[b] -= 1;
            }
        }
    }
    Ok(out)
}

/// Xếp lớp cho một khung. `depths` là độ sâu hiệu dụng đang giữ (cập nhật tại chỗ).
pub fn order_frame(
    lib: &Library,
    take: &Take,
    shot: Option<&HybridShot>,
    frame: &ShotFrame,
    choice: &FrameChoice,
    depths: &mut BTreeMap<String, f64>,
) -> FrameOrder {
    let take_id = take.doc_ref().to_string();
    let band = DEPTH_DEADBAND_RATIO * scene_height(frame) * 0.5;
    let mut issues = Vec::new();

    // 1–2. Lớp và thứ hạng nền.
    let mut slots: Vec<LayerSlot> = Vec::new();
    let mut seen_regions: Vec<String> = Vec::new();
    for r in &choice.regions {
        let Some(did) = &r.drawing else { continue };
        let Some(d) = drawing_of(lib, Some(did)) else {
            continue;
        };
        let rkey = format!("{}/{}", r.entity, r.region);
        let measured = region_depth(lib, frame, &r.entity, did);
        let eff = match (depths.get(&rkey).copied(), measured) {
            (Some(old), Some(m)) if (m - old).abs() <= band => old,
            (_, Some(m)) => m,
            (Some(old), None) => old,
            (None, None) => 0.0,
        };
        depths.insert(rkey.clone(), eff);
        seen_regions.push(rkey);
        for l in &d.layers {
            slots.push(LayerSlot {
                entity: r.entity.clone(),
                region: r.region.clone(),
                drawing: did.clone(),
                layer: l.id.clone(),
                surface: l.surface.clone(),
                depth_m: eff + l.depth_bias_m.unwrap_or(0.0),
                mirrored: r.mirrored,
            });
        }
    }
    depths.retain(|k, _| seen_regions.contains(k) || k.starts_with('#'));
    let order_of = |s: &LayerSlot| {
        drawing_of(lib, Some(&s.drawing))
            .and_then(|d| d.layers.iter().find(|l| l.id == s.layer))
            .map_or(0, |l| l.order)
    };
    slots.sort_by(|a, b| {
        b.depth_m
            .total_cmp(&a.depth_m)
            .then(a.entity.cmp(&b.entity))
            .then(a.region.cmp(&b.region))
            .then(order_of(a).cmp(&order_of(b)))
            .then(a.layer.cmp(&b.layer))
    });
    let n = slots.len();

    // 3a. Vùng ngón.
    let mut finger_keys: Vec<(String, f64)> = Vec::new();
    let mut fingers: Vec<FingerRule> = Vec::new();
    let mut hard: Vec<(usize, usize)> = Vec::new();
    for c in frame.contacts.iter().filter(|c| c.mode.is_locking()) {
        let ends = [
            (&c.source, &c.target, &c.source_at),
            (&c.target, &c.source, &c.goal_at),
        ];
        for (hand, prop_end, hand_at) in ends {
            let Some(prop) = lib.prop_of(take, &prop_end.owner) else {
                continue;
            };
            let Some(zone) = prop.finger_zones.iter().find(|z| z.socket == prop_end.socket) else {
                continue;
            };
            let Some(region) = choice.regions.iter().find(|r| {
                r.entity == hand.owner
                    && drawing_of(lib, r.drawing.as_deref()).is_some_and(|d| {
                        d.domain
                            .grips
                            .iter()
                            .any(|g| g.socket == hand.socket && g.gripping)
                    })
            }) else {
                continue;
            };
            let hand_idx: Vec<usize> = (0..n)
                .filter(|&i| slots[i].entity == hand.owner && slots[i].region == region.region)
                .collect();
            let prop_idx: Vec<usize> = (0..n)
                .filter(|&i| slots[i].entity == prop_end.owner)
                .collect();
            if hand_idx.is_empty() || prop_idx.is_empty() {
                continue;
            }
            let (finger_idx, palm_idx): (Vec<usize>, Vec<usize>) = hand_idx
                .iter()
                .partition(|&&i| zone.layers.contains(&slots[i].surface));
            let prop_depth = frame.prop(&prop_end.owner).and_then(|p| p.center.depth);
            let margin = match (prop_depth, hand_at.depth) {
                (Some(p), Some(h)) => p - h,
                _ => 0.0,
            };
            // Trễ: điểm nắm đã ở trước thì chỉ đổi ra sau khi lùi quá `2·band`; đã ở sau thì chỉ
            // ra trước khi `margin ≥ 0`. Trạng thái giữ trong `depths` với khóa bắt đầu bằng `#`.
            let fkey = format!("#fingers/{}/{}/{}", c.id, hand.owner, prop_end.owner);
            let front = match depths.get(&fkey) {
                Some(v) if *v > 0.0 => margin >= -2.0 * band,
                Some(_) => margin >= 0.0,
                None => margin >= -band,
            };
            finger_keys.push((fkey, if front { 1.0 } else { -1.0 }));
            if front {
                for &p in &prop_idx {
                    for &f in &finger_idx {
                        hard.push((p, f));
                    }
                    for &q in &palm_idx {
                        hard.push((q, p));
                    }
                }
            } else {
                for &p in &prop_idx {
                    for &h in &hand_idx {
                        hard.push((h, p));
                    }
                }
            }
            fingers.push(FingerRule {
                contact: c.id.clone(),
                hand: hand.owner.clone(),
                region: region.region.clone(),
                prop: prop_end.owner.clone(),
                zone: zone.id.clone(),
                fingers: finger_idx.iter().map(|&i| slots[i].layer.clone()).collect(),
                palm: palm_idx.iter().map(|&i| slots[i].layer.clone()).collect(),
                fingers_front: front,
                margin_m: margin,
            });
        }
    }

    depths.retain(|k, _| !k.starts_with('#'));
    depths.extend(finger_keys);

    // 3b–4. Luật của shot, theo thứ tự khai báo: luật tạo vòng với các ràng buộc đã nhận (vùng
    // ngón và luật trước nó) bị bỏ và báo `LAYER_ORDER_CYCLE`; ID lỗi là luật, không phụ thuộc
    // khung.
    let mut accepted = hard.clone();
    if let Some(shot) = shot {
        for rule in shot.layer_order.iter().filter(|r| r.range.contains(frame.tick)) {
            let pick = |owner: &str, name: &str| -> Vec<usize> {
                (0..n).filter(|&i| matches(&slots[i], owner, name)).collect()
            };
            let mut edges = Vec::new();
            for b in pick(&rule.behind.owner, &rule.behind.layer) {
                for f in pick(&rule.front.owner, &rule.front.layer) {
                    if b != f {
                        edges.push((b, f));
                    }
                }
            }
            let front = format!("{}/{}", rule.front.owner, rule.front.layer);
            let behind = format!("{}/{}", rule.behind.owner, rule.behind.layer);
            let mut trial = accepted.clone();
            trial.extend(edges.iter().copied());
            if let Err(left) = toposort(n, &trial) {
                let stuck: Vec<String> = left.iter().map(|&i| slots[i].id()).collect();
                issues.push(
                    Issue::block(
                        codes::LAYER_ORDER_CYCLE,
                        "Luật thứ tự lớp của shot mâu thuẫn với vùng ngón hoặc luật trước; bỏ luật",
                    )
                    .ids([take_id.clone(), shot.id.clone(), front, behind])
                    .frame(frame.frame)
                    .evidence(format!("vòng qua [{}]; reason={}", stuck.join(", "), rule.reason)),
                );
                continue;
            }
            for &(b, f) in &edges {
                if slots[f].depth_m - slots[b].depth_m > band {
                    issues.push(
                        Issue::note(
                            codes::LAYER_RULE_OVERRIDES_DEPTH,
                            "Luật thứ tự của shot đặt lớp xa hơn lên trước",
                        )
                        .ids([take_id.clone(), shot.id.clone(), slots[f].id(), slots[b].id()])
                        .frame(frame.frame)
                        .evidence(format!(
                            "front={:.4} m behind={:.4} m reason={}",
                            slots[f].depth_m, slots[b].depth_m, rule.reason
                        )),
                    );
                }
            }
            accepted = trial;
        }
    }
    // Ràng buộc vùng ngón tự nó không tạo vòng (vật và tay là hai nhóm rời nhau).
    let order = toposort(n, &accepted).unwrap_or_else(|_| (0..n).collect());
    let layers: Vec<LayerSlot> = order.into_iter().map(|i| slots[i].clone()).collect();
    issues.extend(check_order(&take_id, frame.frame, &layers, &fingers));
    FrameOrder {
        layers,
        fingers,
        issues,
    }
}

/// Kiểm thứ tự lớp `layers` (đầu vẽ trước) theo các ràng buộc vùng ngón: `FINGER_ORDER` khi một
/// lớp ngón không nằm trên mọi lớp của vật, hoặc một lớp lòng tay không nằm dưới mọi lớp của vật.
pub fn check_order(
    take: &str,
    frame: i64,
    layers: &[LayerSlot],
    fingers: &[FingerRule],
) -> Vec<Issue> {
    let mut out = Vec::new();
    let pos = |entity: &str, region: Option<&str>, layer: &str| {
        layers.iter().position(|s| {
            s.entity == entity && region.is_none_or(|r| s.region == r) && s.layer == layer
        })
    };
    for f in fingers {
        let prop_pos: Vec<usize> = layers
            .iter()
            .enumerate()
            .filter(|(_, s)| s.entity == f.prop)
            .map(|(i, _)| i)
            .collect();
        let (Some(lo), Some(hi)) = (prop_pos.iter().min(), prop_pos.iter().max()) else {
            continue;
        };
        let mut bad: Vec<String> = Vec::new();
        if f.fingers_front {
            for l in &f.fingers {
                if pos(&f.hand, Some(&f.region), l).is_some_and(|p| p < *hi) {
                    bad.push(format!("ngón {l} nằm sau vật"));
                }
            }
            for l in &f.palm {
                if pos(&f.hand, Some(&f.region), l).is_some_and(|p| p > *lo) {
                    bad.push(format!("lòng tay {l} nằm trước vật"));
                }
            }
        } else {
            for l in f.fingers.iter().chain(&f.palm) {
                if pos(&f.hand, Some(&f.region), l).is_some_and(|p| p > *lo) {
                    bad.push(format!("lớp tay {l} nằm trước vật dù điểm nắm ở sau vật"));
                }
            }
        }
        if !bad.is_empty() {
            out.push(
                Issue::block(codes::FINGER_ORDER, "Thứ tự lớp tay–vật sai khi đang nắm")
                    .ids([
                        take.to_string(),
                        f.hand.clone(),
                        f.region.clone(),
                        f.prop.clone(),
                        f.zone.clone(),
                    ])
                    .frame(frame)
                    .evidence(format!(
                        "{}; margin={:.4} m contact={}",
                        bad.join("; "),
                        f.margin_m,
                        f.contact
                    )),
            );
        }
    }
    out
}
