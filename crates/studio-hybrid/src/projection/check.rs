//! Phép kiểm trên các khung đã chiếu, thay các bản ghi `NOT_RUN` của bộ kiểm tĩnh.
//!
//! | Phép kiểm | Đo gì | Ngưỡng |
//! |---|---|---|
//! | `PROJECTION` | Mốc không chiếu được (`PROJECTION_FAILED`, cần duyệt); lệch ảnh giữa socket nguồn và đích của tiếp xúc khóa (`LANDMARK_PIXEL_ERROR`, chặn); mốc tiếp xúc ra ngoài khung (`LANDMARK_OFF_FRAME`, ghi chú) | `max(1 px, 0,003·h)` |
//! | `AXIS_SIDE` | Phía camera so với trục khai báo (`AXIS_SIDE_MISMATCH`, chặn); hai shot liền nhau cùng trục ở hai phía (`AXIS_CROSSED`, cần duyệt) | `±AXIS_ON_DEG` quanh đường trục là `on_axis` |
//! | `CUT_CONTINUITY` | Qua cú cắt: người giữ vật đổi đúng tại cú cắt (`CUT_HOLDER_CHANGE`, cần duyệt); gia tốc rời rạc của vật qua cú cắt (`CUT_STATE_JUMP`, chặn); hướng thân trên màn hình đổi trái/phải (`CUT_SCREEN_FLIP`, cần duyệt) | `0,005·H` |
//!
//! `h` là chiều cao rig trên ảnh tại độ sâu của nhân vật, `H` là chiều cao đứng (nhỏ nhất trong các
//! diễn viên của khung). Số đo ghi bằng [`Metric`] (max, p95, khung tệ nhất). Phép kiểm không có
//! đối tượng (không khung nào, không shot nào khai báo trục, không có cú cắt) ghi `NOT_RUN`.
use super::{AxisView, ShotFrame};
use crate::issue::{codes, CheckStatus, Issue, ValidationReport};
use crate::model::{AxisSide, HybridShot, Take};
use crate::solve::check::{merge, result, Violation};
use crate::solve::{CheckResult, Metric, SolutionChecks};
use crate::validate::checks;

/// Sai mốc trên ảnh tối thiểu được phép (pixel).
pub const LANDMARK_PX_MIN: f64 = 1.0;
/// Sai mốc trên ảnh tối đa, tỷ lệ với `h`.
pub const LANDMARK_RATIO: f64 = 0.003;
/// Camera trong `±AXIS_ON_DEG` (độ) quanh đường trục hành động được coi là nằm trên trục.
pub const AXIS_ON_DEG: f64 = 1.0;
/// Hướng thân trên màn hình chỉ được so khi độ dời ngang vượt tỷ lệ này của `h`.
pub const FACING_MIN_RATIO: f64 = 0.05;
/// Gia tốc rời rạc tối đa của vật qua cú cắt, tỷ lệ với `H`.
pub const CUT_JUMP_RATIO: f64 = 0.005;

fn not_run(name: &'static str, reason: &str) -> CheckResult {
    CheckResult {
        name,
        status: CheckStatus::NotRun,
        detail: reason.to_string(),
        metrics: Vec::new(),
        issues: Vec::new(),
    }
}

/// Chạy `PROJECTION`, `AXIS_SIDE` và `CUT_CONTINUITY` trên các khung đã chiếu (theo thứ tự khung,
/// như [`super::project_shots`] trả về). `shots` là các shot đã dùng để chiếu, để biết shot nào có
/// khai báo trục.
pub fn check_projection(
    take: &Take,
    shots: &[HybridShot],
    frames: &[ShotFrame],
) -> SolutionChecks {
    let ctx = Ctx {
        take,
        shots,
        frames,
        take_id: take.doc_ref().to_string(),
    };
    SolutionChecks {
        results: vec![ctx.projection(), ctx.axis_side(), ctx.cut_continuity()],
    }
}

/// Kiểm và ghi vào báo cáo bằng `ValidationReport::set`.
pub fn record_projection(
    report: &mut ValidationReport,
    take: &Take,
    shots: &[HybridShot],
    frames: &[ShotFrame],
) -> SolutionChecks {
    let checks = check_projection(take, shots, frames);
    checks.apply_to(report);
    checks
}

struct Ctx<'a> {
    take: &'a Take,
    shots: &'a [HybridShot],
    frames: &'a [ShotFrame],
    take_id: String,
}

impl Ctx<'_> {
    fn span_note(&self) -> String {
        let (first, last) = (
            self.frames.first().map_or(0, |f| f.frame),
            self.frames.last().map_or(0, |f| f.frame),
        );
        let mut shots: Vec<&str> = self.frames.iter().map(|f| f.shot.as_str()).collect();
        shots.dedup();
        format!(
            "{} khung [{first}, {}] qua shot {}",
            self.frames.len(),
            last + 1,
            shots.join(", ")
        )
    }

    /// Các cặp khung liền nhau thuộc hai shot khác nhau: `(chỉ số khung trước, chỉ số khung sau)`.
    fn cuts(&self) -> Vec<(usize, usize)> {
        (1..self.frames.len())
            .filter(|&i| {
                let (a, b) = (&self.frames[i - 1], &self.frames[i]);
                b.frame == a.frame + 1 && a.shot != b.shot
            })
            .map(|i| (i - 1, i))
            .collect()
    }

    fn projection(&self) -> CheckResult {
        if self.frames.is_empty() {
            return not_run(checks::PROJECTION, "Không có khung nào được chiếu");
        }
        let mut violations = Vec::new();
        let mut pixel = Vec::new();
        let mut unprojected = Vec::new();
        let mut min_tol = f64::INFINITY;
        for f in self.frames {
            let mut missing_in_frame = 0usize;
            let mut entities: Vec<(String, Vec<String>)> = Vec::new();
            for a in &f.actors {
                let mut ids: Vec<String> = a
                    .bones
                    .iter()
                    .filter(|(_, b)| b.at.px.is_none())
                    .map(|(id, _)| id.clone())
                    .collect();
                ids.extend(
                    a.sockets
                        .iter()
                        .filter(|(_, s)| s.at.px.is_none())
                        .map(|(id, _)| id.clone()),
                );
                entities.push((a.id.clone(), ids));
            }
            for p in &f.props {
                let mut ids: Vec<String> = Vec::new();
                if p.center.px.is_none() {
                    ids.push("center".to_string());
                }
                ids.extend(
                    p.corners
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.px.is_none())
                        .map(|(i, _)| format!("corner.{i}")),
                );
                ids.extend(
                    p.sockets
                        .iter()
                        .filter(|(_, s)| s.px.is_none())
                        .map(|(id, _)| id.clone()),
                );
                entities.push((p.id.clone(), ids));
            }
            for (entity, ids) in entities {
                if ids.is_empty() {
                    continue;
                }
                missing_in_frame += ids.len();
                violations.push(Violation {
                    key: format!("{}/{entity}", f.shot),
                    frame: f.frame,
                    value: ids.len() as f64,
                    issue: Issue::review(
                        codes::PROJECTION_FAILED,
                        "Mốc không chiếu được qua camera của shot (sau camera hoặc ngoài near/far)",
                    )
                    .ids([self.take_id.as_str(), f.shot.as_str(), entity.as_str()])
                    .evidence(format!("missing={} first={}", ids.len(), ids[0])),
                });
            }
            unprojected.push((f.frame, missing_in_frame as f64));
            for c in f.contacts.iter().filter(|c| c.mode.is_locking()) {
                min_tol = min_tol.min(c.tolerance_px);
                let Some(err) = c.pixel_error else {
                    continue;
                };
                pixel.push((f.frame, err));
                if err > c.tolerance_px {
                    violations.push(Violation {
                        key: format!("{}/{}", f.shot, c.id),
                        frame: f.frame,
                        value: err,
                        issue: Issue::block(
                            codes::LANDMARK_PIXEL_ERROR,
                            "Mốc nguồn và đích của tiếp xúc khóa lệch nhau trên ảnh quá ngưỡng",
                        )
                        .ids([self.take_id.as_str(), f.shot.as_str(), c.id.as_str()])
                        .evidence(format!(
                            "px={err:.3e} threshold={:.3e} (max(1 px, 0,003h))",
                            c.tolerance_px
                        )),
                    });
                }
                if !(c.source_at.in_frame && c.goal_at.in_frame) {
                    violations.push(Violation {
                        key: format!("{}/{}/off", f.shot, c.id),
                        frame: f.frame,
                        value: 1.0,
                        issue: Issue::note(
                            codes::LANDMARK_OFF_FRAME,
                            "Mốc của tiếp xúc đang khóa nằm ngoài khung ảnh",
                        )
                        .ids([self.take_id.as_str(), f.shot.as_str(), c.id.as_str()]),
                    });
                }
            }
        }
        let threshold = min_tol.is_finite().then_some(min_tol);
        let metrics = vec![
            Metric::from_samples("contact.px", "px", threshold, &pixel),
            Metric::from_samples("unprojected", "", Some(0.0), &unprojected),
        ];
        result(
            checks::PROJECTION,
            metrics,
            merge(self.take.fps, violations),
            &self.span_note(),
        )
    }

    fn axis_side(&self) -> CheckResult {
        let declared: Vec<&HybridShot> = self
            .shots
            .iter()
            .filter(|s| s.axis.is_some())
            .filter(|s| self.frames.iter().any(|f| f.shot == s.id))
            .collect();
        if declared.is_empty() {
            return not_run(
                checks::AXIS_SIDE,
                "Không shot nào trong các khung đã chiếu khai báo trục hành động",
            );
        }
        let mut violations = Vec::new();
        let mut wrong = Vec::new();
        for f in self.frames {
            if !declared.iter().any(|s| s.id == f.shot) {
                continue;
            }
            let Some(axis) = &f.axis else {
                violations.push(Violation {
                    key: format!("{}/axis", f.shot),
                    frame: f.frame,
                    value: 1.0,
                    issue: Issue::block(
                        codes::BAD_REFERENCE,
                        "Không xác định được hai điểm của trục hành động trong khung",
                    )
                    .ids([self.take_id.as_str(), f.shot.as_str()]),
                });
                continue;
            };
            let off = off_side_deg(axis);
            wrong.push((f.frame, off));
            if axis.actual != axis.declared {
                violations.push(Violation {
                    key: format!("{}/axis", f.shot),
                    frame: f.frame,
                    value: off,
                    issue: Issue::block(
                        codes::AXIS_SIDE_MISMATCH,
                        "Camera nằm khác phía trục hành động so với khai báo của shot",
                    )
                    .ids([self.take_id.as_str(), f.shot.as_str()])
                    .evidence(format!(
                        "declared={} actual={} bearing={:.3}°",
                        side_name(axis.declared),
                        side_name(axis.actual),
                        axis.bearing_deg
                    )),
                });
            }
        }
        for (i, j) in self.cuts() {
            let (a, b) = (&self.frames[i], &self.frames[j]);
            let (Some(sa), Some(sb)) = (self.shot(&a.shot), self.shot(&b.shot)) else {
                continue;
            };
            let (Some(xa), Some(xb)) = (&sa.axis, &sb.axis) else {
                continue;
            };
            if xa.from != xb.from || xa.to != xb.to {
                continue;
            }
            let (Some(va), Some(vb)) = (&a.axis, &b.axis) else {
                continue;
            };
            let crossed = matches!(
                (va.actual, vb.actual),
                (AxisSide::Positive, AxisSide::Negative) | (AxisSide::Negative, AxisSide::Positive)
            );
            if crossed {
                violations.push(Violation {
                    key: format!("{}>{}/axis", a.shot, b.shot),
                    frame: b.frame,
                    value: 1.0,
                    issue: Issue::review(
                        codes::AXIS_CROSSED,
                        "Hai shot liền nhau đặt camera ở hai phía của cùng trục hành động",
                    )
                    .ids([self.take_id.as_str(), a.shot.as_str(), b.shot.as_str()])
                    .evidence(format!(
                        "before={} after={} cut={}",
                        side_name(va.actual),
                        side_name(vb.actual),
                        b.frame
                    )),
                });
            }
        }
        let metrics = vec![Metric::from_samples("axis.offSideDeg", "°", Some(0.0), &wrong)];
        result(
            checks::AXIS_SIDE,
            metrics,
            merge(self.take.fps, violations),
            &format!(
                "{} shot khai báo trục; {}",
                declared.len(),
                self.span_note()
            ),
        )
    }

    fn cut_continuity(&self) -> CheckResult {
        let cuts = self.cuts();
        if cuts.is_empty() {
            return not_run(
                checks::CUT_CONTINUITY,
                "Các khung đã chiếu không chứa cú cắt nào giữa hai shot",
            );
        }
        let scene_h = self
            .frames
            .iter()
            .flat_map(|f| f.actors.iter().map(|a| a.height_m))
            .filter(|h| h.is_finite() && *h > 0.0)
            .reduce(f64::min)
            .unwrap_or(1.0);
        let limit = CUT_JUMP_RATIO * scene_h;
        let mut violations = Vec::new();
        let mut jumps = Vec::new();
        let mut flips = Vec::new();
        for (i, j) in cuts {
            let (a, b) = (&self.frames[i], &self.frames[j]);
            let before = (i > 0 && self.frames[i - 1].frame + 1 == a.frame)
                .then(|| &self.frames[i - 1]);
            let ids = |extra: &str| {
                vec![
                    self.take_id.clone(),
                    a.shot.clone(),
                    b.shot.clone(),
                    extra.to_string(),
                ]
            };
            for pb in &b.props {
                let Some(pa) = a.prop(&pb.id) else {
                    continue;
                };
                if pa.holders != pb.holders {
                    violations.push(Violation {
                        key: format!("{}>{}/{}/holder", a.shot, b.shot, pb.id),
                        frame: b.frame,
                        value: 1.0,
                        issue: Issue::review(
                            codes::CUT_HOLDER_CHANGE,
                            "Người giữ vật đổi đúng tại cú cắt: khán giả không thấy việc trao",
                        )
                        .ids(ids(&pb.id))
                        .evidence(format!(
                            "before=[{}] after=[{}] cut={}",
                            pa.holders.join(","),
                            pb.holders.join(","),
                            b.frame
                        )),
                    });
                }
                if let Some(p0) = before.and_then(|f| f.prop(&pb.id)) {
                    let (c0, c1, c2) = (
                        p0.transform.translation,
                        pa.transform.translation,
                        pb.transform.translation,
                    );
                    let accel = (c2 - c1 * 2.0 + c0).length();
                    jumps.push((b.frame, accel));
                    if accel > limit {
                        violations.push(Violation {
                            key: format!("{}>{}/{}/state", a.shot, b.shot, pb.id),
                            frame: b.frame,
                            value: accel,
                            issue: Issue::block(
                                codes::CUT_STATE_JUMP,
                                "Vật nhảy qua cú cắt giữa hai shot của cùng take",
                            )
                            .ids(ids(&pb.id))
                            .evidence(format!("accel={accel:.3e} threshold={limit:.3e}")),
                        });
                    }
                }
            }
            for ab in &b.actors {
                let Some(aa) = a.actor(&ab.id) else {
                    continue;
                };
                let (Some(fa), Some(fb)) = (aa.screen_facing, ab.screen_facing) else {
                    continue;
                };
                let clear = fa.abs() >= FACING_MIN_RATIO && fb.abs() >= FACING_MIN_RATIO;
                let flipped = clear && fa.signum() != fb.signum();
                flips.push((b.frame, if flipped { 1.0 } else { 0.0 }));
                if flipped {
                    violations.push(Violation {
                        key: format!("{}>{}/{}/facing", a.shot, b.shot, ab.id),
                        frame: b.frame,
                        value: 1.0,
                        issue: Issue::review(
                            codes::CUT_SCREEN_FLIP,
                            "Hướng thân của diễn viên trên màn hình đổi trái/phải qua cú cắt",
                        )
                        .ids(ids(&ab.id))
                        .evidence(format!("before={fa:+.3}h after={fb:+.3}h cut={}", b.frame)),
                    });
                }
            }
        }
        let metrics = vec![
            Metric::from_samples("cut.propAccel", "m", Some(limit), &jumps),
            Metric::from_samples("cut.screenFlip", "", Some(0.0), &flips),
        ];
        result(
            checks::CUT_CONTINUITY,
            metrics,
            merge(self.take.fps, violations),
            &self.span_note(),
        )
    }

    fn shot(&self, id: &str) -> Option<&HybridShot> {
        self.shots.iter().find(|s| s.id == id)
    }
}

/// Độ lệch (độ) của hướng tới camera ra ngoài miền phía đã khai báo; 0 khi đúng phía.
fn off_side_deg(axis: &AxisView) -> f64 {
    let b = axis.bearing_deg;
    match axis.declared {
        AxisSide::Positive => {
            (crate::model::view::wrap_deg(b - 90.0).abs() - (90.0 - AXIS_ON_DEG)).max(0.0)
        }
        AxisSide::Negative => {
            (crate::model::view::wrap_deg(b + 90.0).abs() - (90.0 - AXIS_ON_DEG)).max(0.0)
        }
        AxisSide::OnAxis => (b.abs().min(180.0 - b.abs()) - AXIS_ON_DEG).max(0.0),
    }
}

fn side_name(side: AxisSide) -> &'static str {
    match side {
        AxisSide::Negative => "negative",
        AxisSide::OnAxis => "on_axis",
        AxisSide::Positive => "positive",
    }
}
