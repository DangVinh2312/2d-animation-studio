//! Kế hoạch chọn tranh theo khung (`ViewPlan`) cho renderer hybrid (M2 bước III): lựa chọn từng
//! vùng ([`super::select`]) + thứ tự lớp ([`super::order`]) + mẫu thiếu tranh, và phép kiểm
//! `VIEW_DOMAIN_COVERAGE` / `LAYER_PLAN` ghi vào `ValidationReport`.
//!
//! Kế hoạch tất định: cùng thư viện, take và khung đã chiếu cho cùng kế hoạch (cùng byte JSON).
//! Muốn kế hoạch của một đoạn con khớp kế hoạch cả take, bắt đầu từ đầu shot chứa khung đầu
//! ([`plan_start_frame`]) hoặc từ `endState` đã lưu của đoạn trước.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::clock::Fps;
use crate::issue::{codes, CheckStatus, Issue, Severity, ValidationReport};
use crate::library::Library;
use crate::model::{HybridShot, Take};
use crate::projection::ShotFrame;
use crate::solve::check::{merge, result_of, Violation};
use crate::solve::{CheckResult, Metric};
use crate::validate::checks;

use super::order::{order_frame, FingerRule, LayerSlot};
use super::select::{
    select_frame, NeedSample, RegionChoice, RenderPurpose, SelectOptions, SelectionState,
};

/// Định danh lược đồ của tệp kế hoạch.
pub const VIEW_PLAN_SCHEMA: &str = "studio-hybrid/view-plan@1";

/// Kế hoạch của một khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct PlanFrame {
    #[ts(type = "number")]
    pub frame: i64,
    pub shot: String,
    pub regions: Vec<RegionChoice>,
    /// Thứ tự vẽ: phần tử đầu vẽ trước (nằm dưới).
    pub layers: Vec<LayerSlot>,
    pub fingers: Vec<FingerRule>,
}

/// Kế hoạch chọn tranh của một chuỗi khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct ViewPlan {
    pub schema: String,
    /// `id@version` của take.
    pub take: String,
    pub purpose: RenderPurpose,
    pub frames: Vec<PlanFrame>,
    pub needs: Vec<NeedSample>,
    /// Lỗi đã gộp theo dải khung liên tiếp (khoảng, khung tệ nhất).
    pub issues: Vec<Issue>,
    /// Trạng thái sau khung cuối: điểm tiếp tục cho đoạn kế.
    pub end_state: SelectionState,
}

impl ViewPlan {
    pub fn frame(&self, frame: i64) -> Option<&PlanFrame> {
        self.frames.iter().find(|f| f.frame == frame)
    }

    /// Bản sao chỉ giữ các khung (và mẫu thiếu tranh) trong `keep`, gộp lại lỗi theo khung còn
    /// giữ. Dùng khi đã giải từ đầu shot nhưng người gọi chỉ yêu cầu một phần khung.
    pub fn restricted(&self, keep: &[i64], fps: Fps, raw: &[Issue]) -> ViewPlan {
        let has = |f: i64| keep.binary_search(&f).is_ok();
        let issues: Vec<Issue> = raw
            .iter()
            .filter(|i| i.worst_frame.is_some_and(has))
            .cloned()
            .collect();
        let needs: Vec<NeedSample> = self.needs.iter().filter(|n| has(n.frame)).cloned().collect();
        ViewPlan {
            schema: self.schema.clone(),
            take: self.take.clone(),
            purpose: self.purpose,
            frames: self.frames.iter().filter(|f| has(f.frame)).cloned().collect(),
            issues: merge_issues(fps, &self.take, &needs, issues),
            needs,
            end_state: self.end_state.clone(),
        }
    }
}

/// Khung đầu của shot chứa `frame` (hoặc chính `frame` nếu không shot nào chứa).
pub fn plan_start_frame(shots: &[HybridShot], fps: Fps, frame: i64) -> i64 {
    let tick = fps.frame_to_tick(frame);
    shots
        .iter()
        .find(|s| s.range.contains(tick))
        .map_or(frame, |s| fps.frame_containing(s.range.start).max(0).min(frame))
}

fn need_issue(take: &str, n: &NeedSample) -> Issue {
    let mut i = Issue::block(
        codes::NEED_DRAWING,
        format!(
            "Thiếu tranh cho vùng {} của {} ({})",
            n.region,
            n.entity,
            n.kind.as_str()
        ),
    )
    .ids([
        take.to_string(),
        n.entity.clone(),
        n.region.clone(),
        n.kind.as_str().to_string(),
    ])
    .evidence(format!(
        "shot={} space={} yaw={:.2}° pitch={:.2}° outside={:.2}°",
        n.shot,
        super::select::space_name(n.space),
        n.yaw_deg,
        n.pitch_deg,
        n.outside_deg
    ))
    .evidence(n.detail.clone());
    if let Some(near) = &n.nearest {
        i = i.evidence(format!("nearest={near}"));
    }
    i
}

/// Gộp lỗi theo khung thành lỗi theo dải: cùng mã + cùng ID, khung liên tiếp.
fn merge_issues(fps: Fps, take: &str, needs: &[NeedSample], raw: Vec<Issue>) -> Vec<Issue> {
    let mut v: Vec<Violation> = raw
        .into_iter()
        .filter_map(|i| {
            let frame = i.worst_frame?;
            Some(Violation {
                key: format!("{}|{}", i.code, i.ids.join("|")),
                frame,
                value: match i.severity {
                    Severity::Block => 2.0,
                    Severity::Review => 1.0,
                    Severity::Note => 0.0,
                },
                issue: i,
            })
        })
        .collect();
    for n in needs {
        v.push(Violation {
            key: format!(
                "{}|{}|{}|{}|{}",
                codes::NEED_DRAWING,
                n.entity,
                n.region,
                n.kind.as_str(),
                n.shot
            ),
            frame: n.frame,
            value: n.outside_deg,
            issue: need_issue(take, n),
        });
    }
    merge(fps, v)
}

/// Lập kế hoạch cho các khung đã chiếu `frames` (tăng dần, liên tiếp theo shot). `start` là trạng
/// thái đã lưu trước khung đầu; `None` là bắt đầu mới (đúng khi khung đầu là đầu shot).
pub fn plan_view(
    lib: &Library,
    take: &Take,
    shots: &[HybridShot],
    frames: &[ShotFrame],
    start: Option<&SelectionState>,
    opts: &SelectOptions,
) -> ViewPlan {
    plan_view_raw(lib, take, shots, frames, start, opts).0
}

/// Như [`plan_view`], trả thêm lỗi theo khung chưa gộp (để cắt bớt khung bằng
/// [`ViewPlan::restricted`]).
pub fn plan_view_raw(
    lib: &Library,
    take: &Take,
    shots: &[HybridShot],
    frames: &[ShotFrame],
    start: Option<&SelectionState>,
    opts: &SelectOptions,
) -> (ViewPlan, Vec<Issue>) {
    let take_id = take.doc_ref().to_string();
    let mut state = start.cloned().unwrap_or_default();
    let mut out = Vec::with_capacity(frames.len());
    let mut needs = Vec::new();
    let mut raw = Vec::new();
    for f in frames {
        let (choice, mut next) = select_frame(lib, take, f, &state, opts);
        let shot = shots.iter().find(|s| s.id == f.shot);
        let order = order_frame(lib, take, shot, f, &choice, &mut next.depths);
        raw.extend(choice.issues.iter().cloned());
        raw.extend(order.issues);
        needs.extend(choice.needs.iter().cloned());
        out.push(PlanFrame {
            frame: f.frame,
            shot: f.shot.clone(),
            regions: choice.regions,
            layers: order.layers,
            fingers: order.fingers,
        });
        state = next;
    }
    let issues = merge_issues(take.fps, &take_id, &needs, raw.clone());
    (
        ViewPlan {
            schema: VIEW_PLAN_SCHEMA.to_string(),
            take: take_id,
            purpose: opts.purpose,
            frames: out,
            needs,
            issues,
            end_state: state,
        },
        raw,
    )
}

fn is_layer_code(code: &str) -> bool {
    [
        codes::FINGER_ORDER,
        codes::LAYER_RULE_OVERRIDES_DEPTH,
        codes::LAYER_ORDER_CYCLE,
    ]
    .contains(&code)
}

/// Phép kiểm của kế hoạch: `VIEW_DOMAIN_COVERAGE` (chọn tranh) và `LAYER_PLAN` (thứ tự lớp).
pub fn plan_checks(plan: &ViewPlan) -> Vec<CheckResult> {
    let regions: usize = plan.frames.iter().map(|f| f.regions.len()).sum();
    // Chọn tranh.
    let switches: Vec<(i64, f64)> = plan
        .frames
        .iter()
        .map(|f| {
            let m = f.regions.iter().map(|r| r.switches).max().unwrap_or(0);
            (f.frame, m as f64)
        })
        .collect();
    let needs: Vec<(i64, f64)> = plan
        .frames
        .iter()
        .map(|f| (f.frame, f.regions.iter().filter(|r| r.need.is_some()).count() as f64))
        .collect();
    let mut metrics = vec![
        Metric::from_samples("regionSwitchesInWindow", "count", Some(1.0), &switches),
        Metric::from_samples("needDrawingRegions", "count", Some(0.0), &needs),
    ];
    let outside: Vec<(i64, f64)> = plan.needs.iter().map(|n| (n.frame, n.outside_deg)).collect();
    if !outside.is_empty() {
        metrics.push(Metric::from_samples("outsideDomainDeg", "deg", Some(0.0), &outside));
    }
    let view_issues: Vec<Issue> = plan
        .issues
        .iter()
        .filter(|i| !is_layer_code(&i.code))
        .cloned()
        .collect();
    let mut view = result_of(
        checks::VIEW_DOMAIN_COVERAGE,
        metrics,
        view_issues,
        &format!(
            "{} khung, {regions} lượt chọn vùng, mục đích {}",
            plan.frames.len(),
            plan.purpose.as_str()
        ),
        regions > 0,
        "Không có vùng tranh nào để chọn",
    );
    // Thiếu tranh (kể cả gương bị cấm) là NEED_DRAWING, không phải lỗi dữ liệu; lỗi chặn khác
    // thắng.
    let need_codes = [codes::NEED_DRAWING, codes::MIRROR_FORBIDDEN];
    let other_block = view
        .issues
        .iter()
        .any(|i| i.severity == Severity::Block && !need_codes.contains(&i.code.as_str()));
    if !other_block && view.issues.iter().any(|i| i.code == codes::NEED_DRAWING) {
        view.status = CheckStatus::NeedDrawing;
    }

    // Thứ tự lớp.
    let mut margin = Vec::new();
    let mut layers = Vec::new();
    for f in &plan.frames {
        layers.push((f.frame, f.layers.len() as f64));
        for g in &f.fingers {
            margin.push((f.frame, -g.margin_m));
        }
    }
    let mut lm = vec![Metric::from_samples("layersPerFrame", "count", None, &layers)];
    if !margin.is_empty() {
        lm.push(Metric::from_samples("gripBehindPropCenterM", "m", None, &margin));
    }
    let fingers: usize = plan.frames.iter().map(|f| f.fingers.len()).sum();
    let layer_issues: Vec<Issue> = plan
        .issues
        .iter()
        .filter(|i| is_layer_code(&i.code))
        .cloned()
        .collect();
    let total: usize = plan.frames.iter().map(|f| f.layers.len()).sum();
    let layer = result_of(
        checks::LAYER_PLAN,
        lm,
        layer_issues,
        &format!("{fingers} lượt ràng buộc vùng ngón; đo trên kế hoạch, chưa đo trên hình cuối"),
        total > 0,
        "Không có lớp tranh nào được chọn",
    );
    vec![view, layer]
}

/// Chạy [`plan_checks`] và ghi vào báo cáo (thay bản ghi `NOT_RUN`).
pub fn record_plan(report: &mut ValidationReport, plan: &ViewPlan) -> Vec<CheckResult> {
    let results = plan_checks(plan);
    for r in &results {
        report.set(r.name, r.status, r.detail.clone(), r.issues.clone());
    }
    results
}
