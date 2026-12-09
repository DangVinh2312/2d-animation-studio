//! Sổ đo của lần dựng hình cuối (M2 bước III): gom số đo theo khung và vi phạm của các phép kiểm
//! trên hình cuối, rồi dựng `CheckResult` (max, p95, khung tệ nhất, ngưỡng thực áp dụng) và gộp các
//! khung liên tiếp cùng `(mã, ids)` thành một lỗi có `range` + `worstFrame`.
//!
//! Phép kiểm không có đối tượng nào để đo ghi `NOT_RUN` kèm lý do, không bao giờ `VALIDATED`.
use std::collections::BTreeMap;

use crate::clock::{Fps, Tick};
use crate::issue::{codes, Issue, Severity, ValidationReport};
use crate::model::Drawing;
use crate::solve::check::{merge, result_of, Violation};
use crate::solve::{CheckResult, Metric};
use crate::validate::checks;

/// Các phép kiểm trên hình cuối, theo thứ tự báo cáo, kèm lý do `NOT_RUN` khi không có gì để đo.
pub const RENDER_CHECKS: &[(&str, &str)] = &[
    (checks::DEFORMATION, "Không có tranh nào được biến dạng trong các khung đã dựng"),
    (checks::JOINT_EXPOSURE, "Không có khớp trong tranh hay bề mặt tô nào để đo khớp lộ và lỗ alpha"),
    (checks::INK_CONTINUITY, "Không có mối nét vector nào trong các tranh đã dựng"),
    (
        checks::INK_STABILITY,
        "Không có cặp khung liền nhau cùng shot, cùng tranh để đo rung nét",
    ),
    (checks::LAYER_ORDER, "Không có hai bề mặt nào chồng nhau trên hình cuối"),
    (
        checks::IMAGE_ANCHOR,
        "Không có tiếp xúc khóa tay–vật nào trong các khung đã dựng",
    ),
    (
        checks::EXPOSURE_ANCHOR,
        "Không có ExposureRule làm tay và vật giữ hình khác nhịp trong khung nắm; v1 dựng mọi lớp \
         theo khung hiện tại",
    ),
    (checks::PRESENTATION, "Không có khung nào được dựng thành ảnh"),
];

#[derive(Debug, Clone, PartialEq)]
struct Series {
    unit: &'static str,
    threshold: Option<f64>,
    samples: Vec<(i64, f64)>,
}

/// Sổ đo của một lần dựng.
#[derive(Debug, Clone, Default)]
pub struct RenderLedger {
    series: BTreeMap<(&'static str, String), Series>,
    findings: Vec<(&'static str, Violation)>,
    examined: BTreeMap<&'static str, usize>,
    notes: BTreeMap<&'static str, Vec<String>>,
}

impl RenderLedger {
    /// Một mẫu `(khung, giá trị)` của số đo `metric` thuộc phép kiểm `check`.
    pub fn sample(
        &mut self,
        check: &'static str,
        metric: &str,
        unit: &'static str,
        threshold: Option<f64>,
        frame: i64,
        value: f64,
    ) {
        let s = self
            .series
            .entry((check, metric.to_string()))
            .or_insert_with(|| Series {
                unit,
                threshold,
                samples: Vec::new(),
            });
        if s.threshold.is_none() {
            s.threshold = threshold;
        }
        s.samples.push((frame, value));
        // Số không hữu hạn không bao giờ được coi là đạt (review M2, đúng đắn 8).
        if !value.is_finite() {
            self.findings.push((
                check,
                Violation {
                    key: format!("{}|{metric}", codes::BAD_VALUE),
                    frame,
                    value: f64::MAX,
                    issue: Issue::block(codes::BAD_VALUE, "Số đo trên hình cuối không hữu hạn")
                        .id(metric)
                        .evidence(format!("value={value}"))
                        .frame(frame),
                },
            ));
        }
    }

    /// Đánh dấu phép kiểm đã đo `n` đối tượng.
    pub fn examine(&mut self, check: &'static str, n: usize) {
        *self.examined.entry(check).or_insert(0) += n;
    }

    /// Một vi phạm tại khung. Khóa gộp là `mã|ids`; các khung liên tiếp cùng khóa thành một lỗi.
    pub fn finding(&mut self, check: &'static str, frame: i64, value: f64, issue: Issue) {
        let key = format!("{}|{}", issue.code, issue.ids.join("|"));
        self.findings.push((
            check,
            Violation {
                key,
                frame,
                value,
                issue: issue.frame(frame),
            },
        ));
    }

    /// Ghi chú phạm vi cho chi tiết của phép kiểm (không trùng lặp).
    pub fn note(&mut self, check: &'static str, text: impl Into<String>) {
        let t = text.into();
        let v = self.notes.entry(check).or_default();
        if !v.contains(&t) {
            v.push(t);
        }
    }

    /// Số đối tượng đã đo của phép kiểm.
    pub fn examined(&self, check: &str) -> usize {
        self.examined.get(check).copied().unwrap_or(0)
    }

    /// Mọi vi phạm chưa gộp (mã, khung).
    pub fn raw_codes(&self) -> Vec<(String, i64)> {
        self.findings
            .iter()
            .map(|(_, v)| (v.issue.code.clone(), v.frame))
            .collect()
    }
}

/// Hạ lỗi thành ghi chú nếu tranh có ngoại lệ đã duyệt cho đúng phép kiểm, đúng vùng, còn hiệu
/// lực tại `tick` (SPEC 713: phép kiểm không bao giờ bị tắt cả dự án).
pub fn exempt(d: &Drawing, check: &str, tick: Tick, mut issue: Issue) -> Issue {
    let hit = d.exceptions.iter().find(|e| {
        e.check == check
            && e.region == d.region
            && !e.approver.trim().is_empty()
            && e.range.is_none_or(|r| r.contains(tick))
    });
    if let Some(e) = hit {
        issue.severity = Severity::Note;
        issue = issue.evidence(format!("exception={} approver={} reason={}", e.id, e.approver, e.reason));
    }
    issue
}

/// Kết quả các phép kiểm trên hình cuối.
pub fn render_results(ledger: &RenderLedger, fps: Fps) -> Vec<CheckResult> {
    let mut out = Vec::new();
    for (name, nothing) in RENDER_CHECKS {
        let metrics: Vec<Metric> = ledger
            .series
            .iter()
            .filter(|((c, _), _)| c == name)
            .map(|((_, m), s)| Metric::from_samples(m.clone(), s.unit, s.threshold, &s.samples))
            .collect();
        let violations: Vec<Violation> = ledger
            .findings
            .iter()
            .filter(|(c, _)| c == name)
            .map(|(_, v)| v.clone())
            .collect();
        let issues = merge(fps, violations);
        let note = ledger.notes.get(name).map(|v| v.join("; ")).unwrap_or_default();
        out.push(result_of(
            name,
            metrics,
            issues,
            &note,
            ledger.examined(name) > 0,
            nothing,
        ));
    }
    out
}

/// Ghi các kết quả vào báo cáo (thay bản `NOT_RUN`).
pub fn record_render(report: &mut ValidationReport, results: &[CheckResult]) {
    for r in results {
        report.set(r.name, r.status, r.detail.clone(), r.issues.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::issue::CheckStatus;

    #[test]
    fn ledger_merges_contiguous_frames_and_keeps_not_run_honest() {
        let mut l = RenderLedger::default();
        l.examine(checks::INK_CONTINUITY, 3);
        for (f, v) in [(10, 0.7), (11, 0.9), (12, 0.6), (20, 0.8)] {
            l.sample(checks::INK_CONTINUITY, "ink.gapW", "w", Some(0.5), f, v);
            l.finding(
                checks::INK_CONTINUITY,
                f,
                v,
                Issue::review(codes::INK_GAP, "hở").ids(["t@1", "s", "lan", "arm.R", "d@1", "j"]),
            );
        }
        l.sample(checks::INK_CONTINUITY, "ink.gapW", "w", Some(0.5), 13, 0.1);
        let r = render_results(&l, Fps::F24);
        let ink = r.iter().find(|c| c.name == checks::INK_CONTINUITY).unwrap();
        assert_eq!(ink.status, CheckStatus::Review);
        assert_eq!(ink.issues.len(), 2, "{:#?}", ink.issues);
        assert_eq!(ink.issues[0].worst_frame, Some(11));
        let range = ink.issues[0].range.unwrap();
        assert_eq!(range.to_frames(Fps::F24).unwrap(), (10, 13));
        assert_eq!(ink.metrics[0].max, 0.9);
        assert_eq!(ink.metrics[0].worst_frame, Some(11));
        // Không có gì để đo → NOT_RUN, không phải VALIDATED.
        let anchor = r.iter().find(|c| c.name == checks::IMAGE_ANCHOR).unwrap();
        assert_eq!(anchor.status, CheckStatus::NotRun);
        let exposure = r.iter().find(|c| c.name == checks::EXPOSURE_ANCHOR).unwrap();
        assert_eq!(exposure.status, CheckStatus::NotRun);
    }

    #[test]
    fn non_finite_samples_fail_and_are_worst() {
        // Review M2 (đúng đắn 8): NaN không bao giờ "đạt", kể cả khi là mẫu đầu.
        let mut l = RenderLedger::default();
        l.examine(checks::IMAGE_ANCHOR, 2);
        l.sample(checks::IMAGE_ANCHOR, "landmark.imagePx", "px", Some(1.0), 4, f64::NAN);
        l.sample(checks::IMAGE_ANCHOR, "landmark.imagePx", "px", Some(1.0), 5, 0.2);
        let r = render_results(&l, Fps::F24);
        let a = r.iter().find(|c| c.name == checks::IMAGE_ANCHOR).unwrap();
        assert_eq!(a.status, CheckStatus::Failed);
        assert!(a.issues.iter().any(|i| i.code == codes::BAD_VALUE));
        assert_eq!(a.metrics[0].worst_frame, Some(4));
    }
}
