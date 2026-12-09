//! Phép kiểm hình học trên lời giải take (E04), thay các bản ghi `NOT_RUN` của bộ kiểm tĩnh.
//!
//! Mỗi phép kiểm đo trên CÁC KHUNG CỦA LỜI GIẢI (không tin lời bộ giải tự khai) và ghi lại số đo
//! [`Metric`] gồm giá trị lớn nhất, phân vị 95 (thứ hạng gần nhất, `ceil(0,95·n)`) và khung tệ
//! nhất. Lỗi có mã ổn định, ID, khoảng tick, khung tệ nhất và bằng chứng; các khung vi phạm liên
//! tiếp của cùng ràng buộc được gộp thành một lỗi.
//!
//! Ngưỡng v1 (H là chiều cao đứng của rig, `Character.height`):
//!
//! | Phép kiểm | Ngưỡng |
//! |---|---|
//! | Chiều dài xương | ≤ 0,5 % |
//! | Chân trụ: trôi so với mốc ĐẦU PHA, tách gót/đế/mũi | ≤ min(`tolerance`, 0,005·H) |
//! | Nắm: vị trí | ≤ min(`tolerance.position`, 0,005·H) |
//! | Nắm: góc khi khóa hướng | ≤ min(`tolerance.angleDeg`, 5°) |
//! | Khung nhả: gia tốc rời rạc của socket nguồn | ≤ 0,005·H |
//! | Xuyên mặt đỡ / cặp bị cấm | ≤ 0,003·H |
//! | Biên đổi nguồn của vật | ≤ 1 mm và 1° |
//! | Nhảy đường vật: gia tốc rời rạc (trừ trọng lực của quỹ đạo tự do) | ≤ 0,005·H |
//! | Góc khớp có giới hạn giải phẫu (cổ tay, xoắn cẳng tay) | trong miền khai báo của rig |
//!
//! H của cảnh (cho đạo cụ) là H nhỏ nhất trong các diễn viên của take.
use super::take::{DriverKind, TakeSolution, WorldFrame};
use crate::clock::{tick_to_seconds, Fps, Tick, TickRange};
use crate::ids::SocketRef;
use crate::issue::{codes, CheckStatus, Issue, Severity, ValidationReport};
use crate::library::Library;
use crate::math::{Transform, Vec3};
use crate::model::track::sample_transform;
use crate::model::{
    BodySide, Character, FootPart, JointLimit, LimbChain, PropDriver, PropDriverSpan, PropTrack,
    SupportSpan, Take, TravelIntent,
};
use crate::query::free_motion;
use crate::validate::checks;
use std::collections::BTreeMap;

/// Trôi chân trụ tối đa theo pha, tỷ lệ với H.
pub const SUPPORT_DRIFT_RATIO: f64 = 0.005;
/// Sai số vị trí nắm tối đa, tỷ lệ với H.
pub const GRIP_POSITION_RATIO: f64 = 0.005;
/// Sai số góc nắm tối đa (độ) khi tiếp xúc khóa hướng.
pub const GRIP_ANGLE_DEG: f64 = 5.0;
/// Gia tốc rời rạc tối đa của socket nguồn tại khung nhả, tỷ lệ với H.
pub const RELEASE_JUMP_RATIO: f64 = 0.005;
/// Độ xuyên tối đa, tỷ lệ với H.
pub const PENETRATION_RATIO: f64 = 0.003;
/// Chỉ tính xuyên khi mốc nằm dưới mặt không quá `0,25·H` (bỏ mặt ở rất cao phía trên mốc).
pub const PENETRATION_REACH_RATIO: f64 = 0.25;
/// Lệch vị trí tối đa (mét) giữa nguồn cũ và nguồn mới tại biên đổi nguồn.
pub const DRIVER_POSITION_TOL: f64 = 1e-3;
/// Lệch góc tối đa (độ) giữa nguồn cũ và nguồn mới tại biên đổi nguồn.
pub const DRIVER_ANGLE_TOL_DEG: f64 = 1.0;
/// Gia tốc rời rạc tối đa của đường vật, tỷ lệ với H.
pub const PROP_JUMP_RATIO: f64 = 0.005;
/// Vật nằm cách mặt đỡ không quá `0,005·H` được coi là đang tựa.
pub const RESTING_RATIO: f64 = 0.005;
/// Tốc độ root tối thiểu (H mỗi giây) để kiểm hướng đi.
pub const TRAVEL_MIN_SPEED_RATIO: f64 = 0.1;
/// Bỏ qua khung đang xoay thân nhanh hơn ngưỡng này (độ/giây).
pub const TRAVEL_MAX_YAW_RATE_DEG: f64 = 45.0;
/// Lệch hướng từ ngưỡng này trở lên là đi ngược (độ).
pub const TRAVEL_REVERSED_DEG: f64 = 120.0;
/// Lệch hướng quá ngưỡng này (dưới mức ngược) cần người duyệt (độ).
pub const TRAVEL_MISMATCH_DEG: f64 = 45.0;
/// Hướng gập của chi quay quá ngưỡng này giữa hai khung liền nhau là lật nhánh (độ).
pub const BEND_FLIP_DEG: f64 = 90.0;
/// Bỏ qua hướng gập khi chi gần duỗi thẳng hơn ngưỡng này (độ).
pub const BEND_MIN_FLEX_DEG: f64 = 2.0;
/// Mốc pose dựng "đứng yên trên mặt": cao và trôi không quá `0,02·H`.
pub const WRONG_FOOT_FIT_RATIO: f64 = 0.02;
/// Mốc pose dựng "rõ ràng không đứng": cao hoặc trôi quá `0,05·H`.
pub const WRONG_FOOT_MISFIT_RATIO: f64 = 0.05;
/// Sự kiện khai báo một đoạn vật không có nguồn đỡ là CÓ CHỦ ĐÍCH (ví dụ vật bay trong một cú
/// ném vẽ tay). `refs` chứa ID vật; miễn trừ dải khung không đỡ chứa tick của sự kiện.
pub const UNSUPPORTED_EVENT: &str = "prop.unsupported";

/// Một số đo trên lời giải.
#[derive(Debug, Clone, PartialEq)]
pub struct Metric {
    pub name: String,
    pub unit: &'static str,
    pub samples: usize,
    pub max: f64,
    pub p95: f64,
    pub worst_frame: Option<i64>,
    pub threshold: Option<f64>,
}

impl Metric {
    /// Số đo từ các mẫu `(khung, giá trị)`. Khung tệ nhất là khung ĐẦU TIÊN đạt giá trị lớn nhất.
    pub fn from_samples(
        name: impl Into<String>,
        unit: &'static str,
        threshold: Option<f64>,
        samples: &[(i64, f64)],
    ) -> Metric {
        let mut values: Vec<f64> = samples.iter().map(|s| s.1).collect();
        values.sort_by(|a, b| a.total_cmp(b));
        let p95 = if values.is_empty() {
            0.0
        } else {
            let rank = ((0.95 * values.len() as f64).ceil() as usize).max(1);
            values[rank - 1]
        };
        // Mẫu không hữu hạn (NaN/∞) luôn là tệ nhất: không bao giờ bị che bởi một mẫu hữu hạn.
        let mut worst: Option<(i64, f64)> = None;
        for &(f, v) in samples {
            let worse = |w: f64| (!v.is_finite() && w.is_finite()) || v > w;
            if worst.is_none_or(|(_, w)| worse(w)) {
                worst = Some((f, v));
            }
        }
        Metric {
            name: name.into(),
            unit,
            samples: samples.len(),
            max: worst.map_or(0.0, |w| w.1),
            p95,
            worst_frame: worst.map(|w| w.0),
            threshold,
        }
    }

    fn describe(&self) -> String {
        match (self.worst_frame, self.threshold) {
            (Some(f), Some(t)) => format!(
                "{}: max={:.3e}{u} p95={:.3e}{u} worst={f} threshold={:.3e}{u} n={}",
                self.name,
                self.max,
                self.p95,
                t,
                self.samples,
                u = self.unit
            ),
            (Some(f), None) => format!(
                "{}: max={:.3e}{u} p95={:.3e}{u} worst={f} n={}",
                self.name,
                self.max,
                self.p95,
                self.samples,
                u = self.unit
            ),
            _ => format!("{}: không có mẫu", self.name),
        }
    }
}

/// Kết quả một phép kiểm.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckResult {
    pub name: &'static str,
    pub status: CheckStatus,
    pub detail: String,
    pub metrics: Vec<Metric>,
    pub issues: Vec<Issue>,
}

/// Kết quả mọi phép kiểm hình học của một lời giải.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SolutionChecks {
    pub results: Vec<CheckResult>,
}

impl SolutionChecks {
    pub fn result(&self, name: &str) -> Option<&CheckResult> {
        self.results.iter().find(|r| r.name == name)
    }

    pub fn metric(&self, check: &str, metric: &str) -> Option<&Metric> {
        self.result(check)?.metrics.iter().find(|m| m.name == metric)
    }

    pub fn issues(&self) -> impl Iterator<Item = &Issue> {
        self.results.iter().flat_map(|r| r.issues.iter())
    }

    pub fn has_code(&self, code: &str) -> bool {
        self.issues().any(|i| i.code == code)
    }

    /// Các mã lỗi khác nhau, theo thứ tự chữ cái.
    pub fn codes(&self) -> Vec<String> {
        let mut out: Vec<String> = self.issues().map(|i| i.code.clone()).collect();
        out.sort();
        out.dedup();
        out
    }

    /// Thay các bản ghi `NOT_RUN` (hoặc bản ghi cũ) cùng tên trong báo cáo bằng kết quả thật.
    pub fn apply_to(&self, report: &mut ValidationReport) {
        for r in &self.results {
            report.set(r.name, r.status, r.detail.clone(), r.issues.clone());
        }
    }
}

/// Một cặp bị cấm xuyên: mốc `point` (socket của diễn viên hoặc đạo cụ) không được lọt vào hộp
/// va chạm của đạo cụ `prop`. Mô hình take chưa có chỗ khai báo cặp này nên người gọi truyền vào.
#[derive(Debug, Clone, PartialEq)]
pub struct ForbiddenPair {
    pub point: SocketRef,
    pub prop: String,
}

/// Cấu hình phép kiểm.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CheckConfig {
    pub forbidden_pairs: Vec<ForbiddenPair>,
}

/// Chạy mọi phép kiểm hình học trên lời giải.
pub fn check_solution(
    lib: &Library,
    take: &Take,
    solution: &TakeSolution,
    config: &CheckConfig,
) -> SolutionChecks {
    let ctx = Ctx {
        lib,
        take,
        sol: solution,
        fps: solution.fps,
        scene_h: take
            .actors
            .iter()
            .filter_map(|a| lib.character(&a.character).map(|c| c.height))
            .filter(|h| h.is_finite() && *h > 0.0)
            .fold(None, |m: Option<f64>, h| Some(m.map_or(h, |m| m.min(h))))
            .unwrap_or(1.0),
    };
    let mut results = vec![
        ctx.ik_reach(),
        ctx.joint_limits(),
        ctx.foot_lock(),
        ctx.contact_residual(),
        ctx.driver_continuity(),
        ctx.non_penetration(config),
        ctx.floating_prop(),
        ctx.travel_direction(),
    ];
    let doc = take.doc_ref().to_string();
    for r in &mut results {
        for i in &mut r.issues {
            prefix_doc(i, &doc);
        }
    }
    SolutionChecks { results }
}

/// Giải xong thì kiểm và ghi vào báo cáo: tiện cho người gọi chỉ cần báo cáo.
pub fn record_solution(
    report: &mut ValidationReport,
    lib: &Library,
    take: &Take,
    solution: &TakeSolution,
    config: &CheckConfig,
) -> SolutionChecks {
    let checks = check_solution(lib, take, solution, config);
    checks.apply_to(report);
    checks
}

// ---------------------------------------------------------------------------------------------

/// Một khung vi phạm của một ràng buộc.
#[derive(Debug, Clone)]
pub(crate) struct Violation {
    pub(crate) key: String,
    pub(crate) frame: i64,
    pub(crate) value: f64,
    pub(crate) issue: Issue,
}

/// Gộp các khung vi phạm liên tiếp cùng khóa thành một lỗi có khoảng và khung tệ nhất.
pub(crate) fn merge(fps: Fps, mut v: Vec<Violation>) -> Vec<Issue> {
    // Nhiều vi phạm cùng khóa trong CÙNG một khung (ví dụ nhiều góc hộp cùng xuyên một mặt) là một
    // vi phạm: giữ bản nặng nhất, nếu không dải liên tiếp bị xé thành nhiều lỗi 1–2 khung.
    v.sort_by(|a, b| {
        (&a.key, a.frame)
            .cmp(&(&b.key, b.frame))
            .then(b.value.total_cmp(&a.value))
    });
    v.dedup_by(|later, kept| later.key == kept.key && later.frame == kept.frame);
    let mut out: Vec<(i64, Issue)> = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        let mut worst = i;
        while j + 1 < v.len() && v[j + 1].key == v[i].key && v[j + 1].frame == v[j].frame + 1 {
            j += 1;
            if v[j].value > v[worst].value {
                worst = j;
            }
        }
        let (first, last) = (v[i].frame, v[j].frame);
        let issue = v[worst]
            .issue
            .clone()
            .range(TickRange::from_frames(fps, first, last + 1))
            .frame(v[worst].frame)
            .evidence(format!("frames=[{first}, {}]", last + 1));
        out.push((first, issue));
        i = j + 1;
    }
    out.sort_by(|a, b| (a.0, &a.1.code, &a.1.ids).cmp(&(b.0, &b.1.code, &b.1.ids)));
    out.into_iter().map(|(_, i)| i).collect()
}

fn status_of(issues: &[Issue]) -> CheckStatus {
    let infeasible = [
        codes::IK_TOO_FAR,
        codes::IK_TOO_NEAR,
        codes::IK_SINGULAR,
        codes::IK_JOINT_LIMIT,
        codes::IK_ORIENTATION_LIMIT,
    ];
    let blocks: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.severity == Severity::Block)
        .collect();
    if blocks.iter().any(|i| !infeasible.contains(&i.code.as_str())) {
        CheckStatus::Failed
    } else if !blocks.is_empty() {
        CheckStatus::Infeasible
    } else if issues.iter().any(|i| i.severity == Severity::Review) {
        CheckStatus::Review
    } else {
        CheckStatus::Validated
    }
}

pub(crate) fn result(
    name: &'static str,
    metrics: Vec<Metric>,
    issues: Vec<Issue>,
    note: &str,
) -> CheckResult {
    let mut detail: Vec<String> = metrics.iter().map(Metric::describe).collect();
    if !note.is_empty() {
        detail.push(note.to_string());
    }
    CheckResult {
        name,
        status: status_of(&issues),
        detail: detail.join("; "),
        metrics,
        issues,
    }
}

/// Như [`result`], nhưng phép kiểm không có đối tượng nào để đo (và không có lỗi) là `NOT_RUN`
/// kèm lý do `nothing`: `VALIDATED` chỉ dành cho phép kiểm đã thật sự đo được thứ gì đó.
pub(crate) fn result_of(
    name: &'static str,
    metrics: Vec<Metric>,
    issues: Vec<Issue>,
    note: &str,
    examined: bool,
    nothing: &str,
) -> CheckResult {
    let mut r = result(name, metrics, issues, note);
    if !examined && r.issues.is_empty() {
        r.status = CheckStatus::NotRun;
        r.detail = if r.detail.is_empty() {
            nothing.to_string()
        } else {
            format!("{nothing}; {}", r.detail)
        };
    }
    r
}

/// `ids[0]` của mọi lỗi trên lời giải là take (`id@version`), theo quy ước của [`Issue::ids`].
pub(crate) fn prefix_doc(issue: &mut Issue, doc: &str) {
    if issue.ids.first().map(String::as_str) != Some(doc) {
        issue.ids.insert(0, doc.to_string());
    }
}

struct Ctx<'a> {
    lib: &'a Library,
    take: &'a Take,
    sol: &'a TakeSolution,
    fps: Fps,
    scene_h: f64,
}

fn floor_xy(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, 0.0)
}

impl<'a> Ctx<'a> {
    fn character(&self, actor: &str) -> Option<&'a Character> {
        self.lib.character_of(self.take, actor)
    }

    fn height(&self, actor: &str) -> f64 {
        self.character(actor)
            .map(|c| c.height)
            .filter(|h| h.is_finite() && *h > 0.0)
            .unwrap_or(self.scene_h)
    }

    /// Biến đổi thế giới của một socket trong một khung của lời giải.
    fn socket_in(&self, frame: &WorldFrame, r: &SocketRef) -> Option<Transform> {
        if let Some(a) = frame.actors.get(&r.owner) {
            return a.sockets.get(&r.socket).copied();
        }
        let pf = frame.props.get(&r.owner)?;
        let local = self
            .lib
            .prop_of(self.take, &r.owner)?
            .socket_local_at(&r.socket, &pf.hinges)?;
        Some(pf.transform.compose(&local))
    }

    /// Đánh giá nguồn `span` của vật tại khung `frame` từ dữ liệu của khung đó.
    fn eval_driver(
        &self,
        track: &PropTrack,
        span: &PropDriverSpan,
        frame: &WorldFrame,
    ) -> Option<Transform> {
        let tick = frame.tick;
        match &span.driver {
            PropDriver::Curve { keys } => sample_transform(keys, tick),
            PropDriver::Free {
                start,
                velocity,
                angular_velocity,
                gravity,
            } => Some(free_motion(
                start,
                *velocity,
                *angular_velocity,
                *gravity,
                tick_to_seconds(Tick(tick - span.range.start)),
            )),
            PropDriver::Surface { surface, offset } => {
                let f = match &surface.owner {
                    None => {
                        self.take
                            .stage
                            .surfaces
                            .iter()
                            .find(|s| s.id == surface.surface)?
                            .frame
                    }
                    Some(owner) => {
                        let face = self.lib.prop_of(self.take, owner)?.rest_face(&surface.surface)?;
                        frame.props.get(owner)?.transform.compose(&face.frame)
                    }
                };
                Some(f.compose(offset))
            }
            PropDriver::Hand { socket, grip } => {
                let hand = frame.actors.get(&socket.owner)?.sockets.get(&socket.socket)?;
                let lead = self.take.lead_contact(&track.id, socket, grip, &span.range)?;
                let hinges = track.hinge_angles_at(tick);
                let local = self
                    .lib
                    .prop_of(self.take, &track.id)?
                    .socket_local_at(grip, &hinges)?;
                Some(hand.compose(&lead.offset.inverse()?).compose(&local.inverse()?))
            }
        }
    }

    // -----------------------------------------------------------------------------------------

    fn ik_reach(&self) -> CheckResult {
        let ik_codes = [
            codes::IK_TOO_FAR,
            codes::IK_TOO_NEAR,
            codes::IK_SINGULAR,
            codes::IK_JOINT_LIMIT,
            codes::IK_POLE_DEGENERATE,
            codes::IK_BRANCH_HELD,
            codes::IK_ORIENTATION_LIMIT,
        ];
        let mut issues: Vec<Issue> = self
            .sol
            .issues
            .iter()
            .filter(|i| ik_codes.contains(&i.code.as_str()))
            .cloned()
            .collect();
        let mut violations = Vec::new();
        let (mut lengths, mut shortfall, mut turns, mut flex_over) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut prev: Option<&WorldFrame> = None;
        for f in &self.sol.frames {
            for (actor, a) in &f.actors {
                let Some(c) = self.character(actor) else {
                    continue;
                };
                let hip = c.hip_adjust.as_ref().map(|h| h.bone.as_str());
                let mut worst: (f64, Option<&str>) = (0.0, None);
                for b in &c.bones {
                    let Some(parent) = b.parent.as_deref() else {
                        continue;
                    };
                    if Some(b.id.as_str()) == hip {
                        continue;
                    }
                    let rest = b.rest.translation.length();
                    let (Some(x), Some(y)) = (a.bones.get(&b.id), a.bones.get(parent)) else {
                        continue;
                    };
                    if rest > 0.0 {
                        let rel = (x.translation.distance(y.translation) - rest).abs() / rest;
                        if rel > worst.0 || worst.1.is_none() {
                            worst = (rel, Some(b.id.as_str()));
                        }
                    }
                }
                lengths.push((f.frame, worst.0));
                if worst.0 > fk_tolerance() {
                    violations.push(Violation {
                        key: format!("len/{actor}"),
                        frame: f.frame,
                        value: worst.0,
                        issue: Issue::block(
                            codes::BONE_STRETCH,
                            "Chiều dài xương trong lời giải lệch quá 0,5 % so với rig",
                        )
                        .ids([actor.as_str(), worst.1.unwrap_or("")])
                        .evidence(format!("rel={:.3e} threshold={}", worst.0, fk_tolerance())),
                    });
                }
                for (chain, limb) in &a.limbs {
                    let chain_id = super::ik::chain_name(*chain);
                    shortfall.push((
                        f.frame,
                        limb.infeasible.as_ref().map_or(0.0, |i| i.shortfall),
                    ));
                    let range = c.limb(*chain).map(|l| {
                        c.joint_limits
                            .iter()
                            .find_map(|j| match j {
                                JointLimit::Hinge {
                                    joint, range_deg, ..
                                } if *joint == l.joints[1] => Some(*range_deg),
                                _ => None,
                            })
                            .unwrap_or(l.flex_deg)
                    });
                    if let Some([lo, hi]) = range {
                        let over = (lo - limb.flex_deg).max(limb.flex_deg - hi).max(0.0);
                        flex_over.push((f.frame, over));
                        if over > 1e-6 {
                            violations.push(Violation {
                                key: format!("flex/{actor}/{chain_id}"),
                                frame: f.frame,
                                value: over,
                                issue: Issue::block(
                                    codes::FLEX_OUT_OF_RANGE,
                                    "Góc gập của khớp giữa nằm ngoài miền của rig",
                                )
                                .ids([actor.as_str(), chain_id])
                                .evidence(format!(
                                    "flexDeg={} range=[{lo}, {hi}]",
                                    limb.flex_deg
                                )),
                            });
                        }
                    }
                    let before = prev
                        .filter(|p| p.frame + 1 == f.frame)
                        .and_then(|p| p.actors.get(actor))
                        .and_then(|p| p.limbs.get(chain));
                    if let (Some(b), Some(n0), Some(n1)) =
                        (before, before.and_then(|b| b.bend), limb.bend)
                    {
                        if b.flex_deg >= BEND_MIN_FLEX_DEG && limb.flex_deg >= BEND_MIN_FLEX_DEG {
                            let turn = n0.dot(n1).clamp(-1.0, 1.0).acos().to_degrees();
                            turns.push((f.frame, turn));
                            if turn > BEND_FLIP_DEG {
                                violations.push(Violation {
                                    key: format!("bend/{actor}/{chain_id}"),
                                    frame: f.frame,
                                    value: turn,
                                    issue: Issue::block(
                                        codes::BEND_FLIP,
                                        "Mặt phẳng gập của chi lật giữa hai khung liền nhau",
                                    )
                                    .ids([actor.as_str(), chain_id])
                                    .evidence(format!("turnDeg={turn} threshold={BEND_FLIP_DEG}")),
                                });
                            }
                        }
                    }
                }
            }
            prev = Some(f);
        }
        issues.extend(merge(self.fps, violations));
        let examined = !lengths.is_empty();
        result_of(
            checks::IK_REACH,
            vec![
                Metric::from_samples("boneLengthRel", "", Some(fk_tolerance()), &lengths),
                Metric::from_samples("shortfall", "m", Some(0.0), &shortfall),
                Metric::from_samples("flexOverDeg", "°", Some(0.0), &flex_over),
                Metric::from_samples("bendTurnDeg", "°", Some(BEND_FLIP_DEG), &turns),
            ],
            issues,
            "",
            examined,
            "không có diễn viên nào trong khoảng giải",
        )
    }

    /// Góc khớp của lời giải so với giới hạn giải phẫu (`JointLimit::Swing`/`Twist`) của rig. Đo
    /// trên mọi khung, mọi diễn viên, mọi khớp có giới hạn — kể cả chi chạy FK — từ chính biến đổi
    /// thế giới của lời giải. Tay mang hướng khóa (tiếp xúc khóa hướng, đích IK có hướng) mà rig
    /// không khai báo giới hạn lắc cho cổ tay thì phép kiểm không được tính là đạt (`NOT_RUN`).
    fn joint_limits(&self) -> CheckResult {
        use super::limit;
        let mut violations = Vec::new();
        let (mut swing, mut swing_twist, mut twist, mut over) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for f in &self.sol.frames {
            for (actor, a) in &f.actors {
                let Some(c) = self.character(actor) else {
                    continue;
                };
                for l in &c.joint_limits {
                    let joint = l.joint();
                    let Some(m) = limit::local_rotation(c, &a.bones, &a.root, joint)
                        .and_then(|q| limit::measure(l, q))
                    else {
                        continue;
                    };
                    match l {
                        JointLimit::Swing { .. } => {
                            swing.push((f.frame, m.swing_deg));
                            swing_twist.push((f.frame, m.twist_deg.abs()));
                        }
                        _ => twist.push((f.frame, m.twist_deg.abs())),
                    }
                    over.push((f.frame, m.over_deg));
                    if m.over_deg > super::limb::LIMIT_EPS_DEG {
                        let range = match l {
                            JointLimit::Swing {
                                flex_deg,
                                dev_deg,
                                twist_deg,
                                ..
                            } => format!(
                                "flexRange=[{}, {}] devRange=[{}, {}] twistRange=[{}, {}]",
                                flex_deg[0], flex_deg[1], dev_deg[0], dev_deg[1], twist_deg[0],
                                twist_deg[1]
                            ),
                            JointLimit::Twist { range_deg, .. } => {
                                format!("twistRange=[{}, {}]", range_deg[0], range_deg[1])
                            }
                            _ => String::new(),
                        };
                        violations.push(Violation {
                            key: format!("limit/{actor}/{joint}"),
                            frame: f.frame,
                            value: m.over_deg,
                            issue: Issue::block(
                                codes::JOINT_LIMIT_EXCEEDED,
                                "Góc khớp vượt giới hạn giải phẫu khai báo trong rig",
                            )
                            .ids([actor.as_str(), joint])
                            .evidence(format!(
                                "joint={joint} flexDeg={:.2} devDeg={:.2} twistDeg={:.2} swingDeg={:.2} overDeg={:.2}",
                                m.flex_deg, m.dev_deg, m.twist_deg, m.swing_deg, m.over_deg
                            ))
                            .evidence(range),
                        });
                    }
                }
            }
        }
        // Tay mang hướng khóa mà cổ tay không có giới hạn: không đo được, không được báo đạt.
        let mut uncovered: Vec<String> = Vec::new();
        let mut need = |actor: &str, chain: LimbChain| {
            let Some(c) = self.character(actor) else {
                return;
            };
            let Some(end) = c.limb(chain).map(|l| l.joints[2].clone()) else {
                return;
            };
            if limit::swing_limit(c, &end).is_none() {
                let tag = format!("{actor}/{end}");
                if !uncovered.contains(&tag) {
                    uncovered.push(tag);
                }
            }
        };
        for contact in self.take.contacts.iter().filter(|c| c.mode.locks_rotation()) {
            for end in [&contact.source, &contact.target] {
                if let Some(chain) = self
                    .character(&end.owner)
                    .and_then(|c| c.chain_of_socket(&end.socket))
                    .filter(|ch| is_arm(*ch))
                {
                    need(&end.owner, chain);
                }
            }
        }
        for track in &self.take.actors {
            for t in &track.ik_targets {
                if is_arm(t.chain) && t.keys.iter().any(|k| k.rotation.is_some()) {
                    need(&track.id, t.chain);
                }
            }
        }
        let issues = merge(self.fps, violations);
        let examined = !over.is_empty() && uncovered.is_empty();
        let nothing = if uncovered.is_empty() {
            "rig không khai báo giới hạn lắc/xoắn nào để đo".to_string()
        } else {
            format!(
                "tay mang hướng khóa nhưng rig không khai báo giới hạn cổ tay: [{}]",
                uncovered.join(", ")
            )
        };
        result_of(
            checks::JOINT_LIMITS,
            vec![
                Metric::from_samples("swing.angleDeg", "°", None, &swing),
                Metric::from_samples("swing.twistDeg", "°", None, &swing_twist),
                Metric::from_samples("twist.absDeg", "°", None, &twist),
                Metric::from_samples("jointLimit.overDeg", "°", Some(0.0), &over),
            ],
            issues,
            "",
            examined,
            &nothing,
        )
    }

    /// Ngưỡng trôi hiệu lực của một khoảng chân trụ: `min(tolerance, 0,005·H)`.
    fn support_threshold(span: &SupportSpan, h: f64) -> f64 {
        if span.tolerance > 0.0 {
            span.tolerance.min(SUPPORT_DRIFT_RATIO * h)
        } else {
            SUPPORT_DRIFT_RATIO * h
        }
    }

    fn foot_lock(&self) -> CheckResult {
        // span id → [(khung, khung lời giải)]
        let mut runs: BTreeMap<&str, Vec<(&WorldFrame, usize)>> = BTreeMap::new();
        for f in &self.sol.frames {
            for (i, s) in f.supports.iter().enumerate() {
                runs.entry(s.id.as_str()).or_default().push((f, i));
            }
        }
        let enforce = self.sol.options.enforce_supports;
        let mut drift: BTreeMap<FootPart, Vec<(i64, f64)>> = BTreeMap::new();
        let mut part_threshold: BTreeMap<FootPart, f64> = BTreeMap::new();
        let mut min_threshold = f64::INFINITY;
        let (mut anchor_err, mut boundary, mut authored) = (Vec::new(), Vec::new(), Vec::new());
        let mut violations = Vec::new();
        let mut notes = Vec::new();
        let mut wrong = Vec::new();
        for (id, entries) in &runs {
            let Some((actor, span)) = self.take.actors.iter().find_map(|a| {
                a.supports.iter().find(|s| s.id == *id).map(|s| (a.id.as_str(), s))
            }) else {
                continue;
            };
            let h = self.height(actor);
            let threshold = Self::support_threshold(span, h);
            let t = part_threshold.entry(span.part).or_insert(f64::INFINITY);
            *t = t.min(threshold);
            min_threshold = min_threshold.min(threshold);
            let chain = leg_chain(span.side);
            // Tách thành các pha liên tiếp; mốc so sánh là khung đầu mỗi pha.
            let mut start: Option<(i64, Vec3)> = None;
            let mut authored_start: Option<Vec3> = None;
            let mut last: Option<(i64, Vec3)> = None;
            let mut max_step: f64 = 0.0;
            for (f, i) in entries {
                let s = &f.supports[*i];
                let p = s.local.translation;
                let fresh = !matches!(last, Some((lf, _)) if lf + 1 == f.frame);
                if fresh {
                    start = Some((f.frame, p));
                    authored_start = s.authored_local.map(|t| t.translation);
                    max_step = 0.0;
                } else if let Some((_, lp)) = last {
                    max_step = max_step.max(p.distance(lp));
                }
                last = Some((f.frame, p));
                let d = start.map_or(0.0, |(_, s0)| p.distance(s0));
                drift.entry(span.part).or_default().push((f.frame, d));
                if d > threshold {
                    violations.push(Violation {
                        key: format!("slide/{id}"),
                        frame: f.frame,
                        value: d,
                        issue: Issue::block(
                            codes::FOOT_SLIDE,
                            "Mốc chân trụ trôi khỏi vị trí đầu pha quá dung sai",
                        )
                        .ids([actor, *id, s.socket.as_str()])
                        .evidence(format!(
                            "part={} drift={d:.4e} maxStep={max_step:.4e} threshold={threshold:.4e} phaseStart={}",
                            part_name(span.part),
                            start.map_or(f.frame, |s| s.0)
                        )),
                    });
                }
                // Lệch khỏi mốc KHAI BÁO theo mặt đỡ (tiếp tuyến; độ sâu do NON_PENETRATION đo).
                // Khung mà chính ràng buộc này vô nghiệm đã có lỗi IK_* của IK_REACH.
                let infeasible = f
                    .actors
                    .get(actor)
                    .and_then(|a| a.limbs.get(&chain))
                    .and_then(|l| l.infeasible.as_ref())
                    .is_some_and(|i| i.constraint == span.id);
                if !infeasible {
                    let e = floor_xy(p - s.anchor.translation).length();
                    anchor_err.push((f.frame, e));
                    if e > threshold {
                        violations.push(Violation {
                            key: format!("anchor/{id}"),
                            frame: f.frame,
                            value: e,
                            issue: Issue::block(
                                codes::FOOT_SLIDE,
                                "Mốc chân trụ nằm lệch khỏi mốc đã khai báo (theo mặt đỡ) quá dung sai",
                            )
                            .ids([actor, *id, s.socket.as_str()])
                            .evidence(format!(
                                "part={} anchorError={e:.4e} threshold={threshold:.4e} enforced={}",
                                part_name(span.part),
                                s.enforced
                            )),
                        });
                    }
                }
                // Bộ giải ép khóa: chuyển động DỰNG vẫn được đo để trượt chậm không bị giấu.
                if enforce {
                    if let (Some(a0), Some(a)) = (authored_start, s.authored_local) {
                        let d = a.translation.distance(a0);
                        authored.push((f.frame, d));
                        if d > threshold {
                            notes.push(Violation {
                                key: format!("authored/{id}"),
                                frame: f.frame,
                                value: d,
                                issue: Issue::note(
                                    codes::AUTHORED_FOOT_DRIFT,
                                    "Chuyển động dựng của mốc chân trụ trôi quá dung sai; bộ giải đã ép khóa (chạy lại với --measure-supports để xem chuyển động gốc)",
                                )
                                .ids([actor, *id, s.socket.as_str()])
                                .evidence(format!(
                                    "part={} authoredDrift={d:.4e} threshold={threshold:.4e}",
                                    part_name(span.part)
                                )),
                            });
                        }
                    }
                }
            }
            if let Some(issue) = self.wrong_foot(actor, span, entries, h) {
                wrong.push(issue);
            }
        }
        // Biên giữa hai pha trụ liền nhau của cùng bàn chân: điểm tiếp xúc chung (gót qua gót→đế,
        // mũi qua đế→mũi…) phải đứng yên giữa khung cuối pha trước và khung đầu pha sau.
        for track in &self.take.actors {
            let Some(c) = self.character(&track.id) else {
                continue;
            };
            let h = self.height(&track.id);
            let mut spans: Vec<&SupportSpan> = track.supports.iter().collect();
            spans.sort_by(|a, b| (a.range.start, &a.id).cmp(&(b.range.start, &b.id)));
            for a in &spans {
                for b in &spans {
                    if a.id == b.id || a.side != b.side || a.range.end != b.range.start {
                        continue;
                    }
                    let Some(part) = shared_part(a.part, b.part) else {
                        continue;
                    };
                    let Some(socket) = c.foot_socket(a.side, part).map(|s| s.id.as_str()) else {
                        continue;
                    };
                    let Ok(k) = self.fps.tick_to_frame(b.range.start) else {
                        continue;
                    };
                    let (Some(f0), Some(f1)) = (self.sol.frame(k - 1), self.sol.frame(k)) else {
                        continue;
                    };
                    let local = |f: &WorldFrame, span: &str| -> Option<Vec3> {
                        let surface = f.supports.iter().find(|s| s.id == span)?.surface;
                        let world = f.actors.get(&track.id)?.sockets.get(socket)?;
                        Some(surface.inverse()?.apply_point(world.translation))
                    };
                    let (Some(p0), Some(p1)) = (local(f0, &a.id), local(f1, &b.id)) else {
                        continue;
                    };
                    let jump = floor_xy(p1 - p0).length();
                    let threshold =
                        Self::support_threshold(a, h).min(Self::support_threshold(b, h));
                    min_threshold = min_threshold.min(threshold);
                    boundary.push((k, jump));
                    if jump > threshold {
                        violations.push(Violation {
                            key: format!("boundary/{}/{}", a.id, b.id),
                            frame: k,
                            value: jump,
                            issue: Issue::block(
                                codes::FOOT_SLIDE,
                                "Bàn chân trượt tại biên hai pha trụ liền nhau: điểm tiếp xúc chung không đứng yên",
                            )
                            .ids([track.id.as_str(), a.id.as_str(), b.id.as_str(), socket])
                            .evidence(format!(
                                "part={} jump={jump:.4e} threshold={threshold:.4e} from={} to={}",
                                part_name(part),
                                part_name(a.part),
                                part_name(b.part)
                            )),
                        });
                    }
                }
            }
        }
        let mut issues = merge(self.fps, violations);
        issues.extend(wrong);
        issues.extend(merge(self.fps, notes));
        let fallback = SUPPORT_DRIFT_RATIO * self.scene_h;
        let effective = if min_threshold.is_finite() {
            min_threshold
        } else {
            fallback
        };
        let metric = |part: FootPart| {
            Metric::from_samples(
                format!("drift.{}", part_name(part)),
                "m",
                Some(part_threshold.get(&part).copied().unwrap_or(fallback)),
                drift.get(&part).map_or(&[][..], |v| &v[..]),
            )
        };
        let mut metrics = vec![
            metric(FootPart::Heel),
            metric(FootPart::Sole),
            metric(FootPart::Toe),
            Metric::from_samples("anchor.errorXY", "m", Some(effective), &anchor_err),
            Metric::from_samples("boundary.jump", "m", Some(effective), &boundary),
        ];
        if enforce {
            metrics.push(Metric::from_samples(
                "authoredDrift",
                "m",
                Some(effective),
                &authored,
            ));
        }
        result_of(
            checks::FOOT_LOCK,
            metrics,
            issues,
            if enforce {
                ""
            } else {
                "bộ giải KHÔNG ép khóa chân trụ: số đo là của chuyển động dựng"
            },
            !runs.is_empty(),
            "take không có khoảng chân trụ nào trong khoảng giải",
        )
    }

    /// `SUPPORT_WRONG_FOOT`: theo pose dựng, bàn chân khai báo không đứng ở mốc trong khi bàn chân
    /// bên kia (cùng phần) đứng yên trên mặt suốt khoảng.
    fn wrong_foot(
        &self,
        actor: &str,
        span: &crate::model::SupportSpan,
        entries: &[(&WorldFrame, usize)],
        h: f64,
    ) -> Option<Issue> {
        let c = self.character(actor)?;
        let other = c.foot_socket(span.side.opposite(), span.part)?.id.as_str();
        let mut own = Vec::new();
        let mut opp = Vec::new();
        for (f, i) in entries {
            let s = &f.supports[*i];
            own.push((f.frame, s.authored_local?.translation));
            let world = f.actors.get(actor)?.authored_sockets.get(other)?;
            opp.push((f.frame, s.surface.inverse()?.compose(world).translation));
        }
        let measure = |marks: &[(i64, Vec3)]| -> (f64, i64) {
            let p0 = marks.first().map_or(Vec3::ZERO, |m| m.1);
            let mut worst = (0.0, marks.first().map_or(0, |m| m.0));
            for (f, p) in marks {
                let dev = p.z.abs().max(floor_xy(*p - p0).length());
                if dev > worst.0 {
                    worst = (dev, *f);
                }
            }
            worst
        };
        let (own_dev, own_frame) = measure(&own);
        let (opp_dev, _) = measure(&opp);
        (own_dev > WRONG_FOOT_MISFIT_RATIO * h && opp_dev <= WRONG_FOOT_FIT_RATIO * h).then(|| {
            let (first, last) = (entries[0].0.frame, entries[entries.len() - 1].0.frame);
            Issue::block(
                codes::SUPPORT_WRONG_FOOT,
                "Khoảng chân trụ khai báo cho bàn chân đang không đứng; bàn chân bên kia mới đứng ở đó",
            )
            .ids([actor, span.id.as_str()])
            .range(TickRange::from_frames(self.fps, first, last + 1))
            .frame(own_frame)
            .evidence(format!(
                "declared={} part={} declaredDeviation={own_dev:.4e} oppositeDeviation={opp_dev:.4e} fit={:.4e} misfit={:.4e}",
                side_name(span.side),
                part_name(span.part),
                WRONG_FOOT_FIT_RATIO * h,
                WRONG_FOOT_MISFIT_RATIO * h
            ))
        })
    }

    fn contact_residual(&self) -> CheckResult {
        let mut pos = Vec::new();
        let mut ang = Vec::new();
        let mut release = Vec::new();
        let mut engage = Vec::new();
        let mut violations = Vec::new();
        let mut extra = Vec::new();
        // Ngưỡng hiệu lực chặt nhất đã dùng (cho số đo).
        let (mut pos_limit, mut ang_limit, mut jump_limit) =
            (f64::INFINITY, f64::INFINITY, f64::INFINITY);
        for f in &self.sol.frames {
            for cf in &f.contacts {
                let Some(c) = self.take.contact(&cf.id) else {
                    continue;
                };
                if !c.mode.is_locking() {
                    continue;
                }
                let h = self.height(&c.source.owner);
                let pt = position_tol(c.tolerance.position, h);
                let at = angle_tol(c.tolerance.angle_deg);
                pos_limit = pos_limit.min(pt);
                pos.push((f.frame, cf.position_error));
                if cf.position_error > pt {
                    violations.push(Violation {
                        key: format!("pos/{}", c.id),
                        frame: f.frame,
                        value: cf.position_error,
                        issue: Issue::block(
                            codes::CONTACT_POSITION_ERROR,
                            "Mốc nắm lệch khỏi đích của tiếp xúc khóa quá dung sai vị trí",
                        )
                        .ids([c.id.as_str(), c.source.owner.as_str()])
                        .evidence(format!(
                            "error={:.4e} threshold={pt:.4e}",
                            cf.position_error
                        )),
                    });
                }
                if c.mode.locks_rotation() {
                    ang_limit = ang_limit.min(at);
                    ang.push((f.frame, cf.angle_error_deg));
                    if cf.angle_error_deg > at {
                        violations.push(Violation {
                            key: format!("ang/{}", c.id),
                            frame: f.frame,
                            value: cf.angle_error_deg,
                            issue: Issue::block(
                                codes::CONTACT_ANGLE_ERROR,
                                "Hướng mốc nắm lệch khỏi đích của tiếp xúc khóa quá dung sai góc",
                            )
                            .ids([c.id.as_str(), c.source.owner.as_str()])
                            .evidence(format!(
                                "errorDeg={} thresholdDeg={at}",
                                cf.angle_error_deg
                            )),
                        });
                    }
                }
            }
        }
        for c in &self.take.contacts {
            if !c.mode.is_locking() {
                continue;
            }
            let at = |k: i64| {
                self.sol
                    .frame(k)
                    .and_then(|f| self.socket_in(f, &c.source))
                    .map(|t| t.translation)
            };
            let limit = RELEASE_JUMP_RATIO * self.height(&c.source.owner);
            // Khung bắt đầu: gia tốc rời rạc của socket nguồn quanh khung đầu tiên của tiếp xúc
            // (tâm ở khung trước và chính khung đó), để tay "nhảy" vào điểm nắm không bị bỏ qua.
            if let Ok(s) = self.fps.tick_to_frame(c.range.start) {
                let mut worst: Option<(i64, f64)> = None;
                for k in [s - 1, s] {
                    if let (Some(p0), Some(p1), Some(p2)) = (at(k - 1), at(k), at(k + 1)) {
                        let a = (p2 - p1 * 2.0 + p0).length();
                        if worst.is_none_or(|w| a > w.1) {
                            worst = Some((k, a));
                        }
                    }
                }
                if let Some((k, jump)) = worst {
                    jump_limit = jump_limit.min(limit);
                    engage.push((s, jump));
                    if jump > limit {
                        extra.push(
                            Issue::block(
                                codes::CONTACT_ENGAGE_JUMP,
                                "Socket nguồn nhảy vào điểm nắm ngay tại khung bắt đầu tiếp xúc",
                            )
                            .ids([c.id.as_str(), c.source.owner.as_str()])
                            .range(TickRange::from_frames(self.fps, s - 1, s + 1))
                            .frame(s)
                            .evidence(format!(
                                "accel={jump:.4e} threshold={limit:.4e} centerFrame={k}"
                            )),
                        );
                    }
                }
            }
            // Khung nhả: gia tốc rời rạc của socket nguồn tại khung đầu tiên sau tiếp xúc.
            if let Ok(r) = self.fps.tick_to_frame(c.range.end) {
                if let (Some(p0), Some(p1), Some(p2)) = (at(r - 2), at(r - 1), at(r)) {
                    let jump = (p2 - p1 * 2.0 + p0).length();
                    jump_limit = jump_limit.min(limit);
                    release.push((r, jump));
                    if jump > limit {
                        extra.push(
                            Issue::block(
                                codes::CONTACT_RELEASE_JUMP,
                                "Socket nguồn nhảy ngay tại khung nhả",
                            )
                            .ids([c.id.as_str(), c.source.owner.as_str()])
                            .range(TickRange::from_frames(self.fps, r, r + 1))
                            .frame(r)
                            .evidence(format!("accel={jump:.4e} threshold={limit:.4e}")),
                        );
                    }
                }
            }
            // Lịch tiếp xúc so với sự kiện khai báo cho nó.
            for e in &self.take.events {
                if !e.refs.iter().any(|r| *r == c.id) {
                    continue;
                }
                let want = match e.kind.as_str() {
                    "contact.begin" => c.range.start,
                    "contact.end" => c.range.end,
                    _ => continue,
                };
                let relevant = self.sol.range.contains(e.tick) || self.sol.range.contains(want);
                if e.tick != want && relevant {
                    let ef = self.fps.frame_containing(e.tick);
                    let cf = self.fps.frame_containing(want);
                    extra.push(
                        Issue::block(
                            codes::CONTACT_EVENT_MISMATCH,
                            "Biên của tiếp xúc lệch sự kiện đã khai báo cho nó",
                        )
                        .ids([c.id.as_str(), e.id.as_str()])
                        .range(TickRange::new(e.tick.min(want), e.tick.max(want)))
                        .frame(cf)
                        .evidence(format!(
                            "event={} eventFrame={ef} contactFrame={cf}",
                            e.kind
                        )),
                    );
                }
            }
        }
        let h = self.scene_h;
        let or = |v: f64, d: f64| if v.is_finite() { v } else { d };
        let examined = !pos.is_empty() || !release.is_empty() || !engage.is_empty();
        let mut issues = merge(self.fps, violations);
        issues.extend(extra);
        let jump = or(jump_limit, RELEASE_JUMP_RATIO * h);
        result_of(
            checks::CONTACT_RESIDUAL,
            vec![
                Metric::from_samples(
                    "grip.position",
                    "m",
                    Some(or(pos_limit, GRIP_POSITION_RATIO * h)),
                    &pos,
                ),
                Metric::from_samples("grip.angle", "°", Some(or(ang_limit, GRIP_ANGLE_DEG)), &ang),
                Metric::from_samples("engage.accel", "m", Some(jump), &engage),
                Metric::from_samples("release.accel", "m", Some(jump), &release),
            ],
            issues,
            "",
            examined,
            "take không có tiếp xúc khóa nào trong khoảng giải",
        )
    }

    fn driver_continuity(&self) -> CheckResult {
        let ik_codes = [
            codes::IK_TOO_FAR,
            codes::IK_TOO_NEAR,
            codes::IK_SINGULAR,
            codes::IK_JOINT_LIMIT,
            codes::IK_POLE_DEGENERATE,
            codes::IK_BRANCH_HELD,
            codes::IK_ORIENTATION_LIMIT,
        ];
        // Lỗi khác của bộ giải (vòng phụ thuộc, thiếu tiếp xúc dẫn, thiếu tham chiếu).
        let mut issues: Vec<Issue> = self
            .sol
            .issues
            .iter()
            .filter(|i| !ik_codes.contains(&i.code.as_str()))
            .cloned()
            .collect();
        let mut switch_pos = Vec::new();
        let mut switch_ang = Vec::new();
        let mut accel = Vec::new();
        let mut violations = Vec::new();
        let limit = PROP_JUMP_RATIO * self.scene_h;
        let dt = 1.0 / self.fps.as_u32() as f64;
        for track in &self.take.props {
            let mut spans: Vec<&PropDriverSpan> = track.drivers.iter().collect();
            spans.sort_by_key(|s| s.range.start);
            for pair in spans.windows(2) {
                let (old, new) = (pair[0], pair[1]);
                if old.range.end != new.range.start {
                    continue;
                }
                let Some(f) = self
                    .fps
                    .tick_to_frame(new.range.start)
                    .ok()
                    .and_then(|k| self.sol.frame(k))
                else {
                    continue;
                };
                let (Some(a), Some(b)) = (
                    self.eval_driver(track, old, f),
                    f.props.get(&track.id).map(|p| p.transform),
                ) else {
                    continue;
                };
                let dp = a.translation.distance(b.translation);
                let da = a.rotation.angle_to(b.rotation).to_degrees();
                switch_pos.push((f.frame, dp));
                switch_ang.push((f.frame, da));
                if dp > DRIVER_POSITION_TOL || da > DRIVER_ANGLE_TOL_DEG {
                    issues.push(
                        Issue::block(
                            codes::DRIVER_JUMP,
                            "Biến đổi của vật nhảy tại biên đổi nguồn điều khiển",
                        )
                        .ids([track.id.as_str()])
                        .range(TickRange::from_frames(self.fps, f.frame, f.frame + 1))
                        .frame(f.frame)
                        .evidence(format!(
                            "from={} to={} position={dp:.4e} angleDeg={da:.4e} tolerance=({DRIVER_POSITION_TOL}, {DRIVER_ANGLE_TOL_DEG})",
                            DriverKind::of(&old.driver).as_str(),
                            DriverKind::of(&new.driver).as_str()
                        )),
                    );
                }
            }
            // Nhảy giữa đường: gia tốc rời rạc (trừ trọng lực của quỹ đạo tự do).
            for w in self.sol.frames.windows(3) {
                if w[0].frame + 2 != w[2].frame {
                    continue;
                }
                let (Some(p0), Some(p1), Some(p2)) = (
                    w[0].props.get(&track.id),
                    w[1].props.get(&track.id),
                    w[2].props.get(&track.id),
                ) else {
                    continue;
                };
                let mut a = p2.transform.translation - p1.transform.translation * 2.0
                    + p0.transform.translation;
                if let Some(PropDriver::Free { gravity, .. }) =
                    track.drivers.get(p1.span).map(|s| &s.driver)
                {
                    a = a - *gravity * (dt * dt);
                }
                let a = a.length();
                accel.push((w[1].frame, a));
                if a > limit {
                    violations.push(Violation {
                        key: format!("path/{}", track.id),
                        frame: w[1].frame,
                        value: a,
                        issue: Issue::block(
                            codes::DRIVER_JUMP,
                            "Đường đi của vật nhảy (gia tốc rời rạc vượt ngưỡng)",
                        )
                        .ids([track.id.as_str(), "path"])
                        .evidence(format!("accel={a:.4e} threshold={limit:.4e}")),
                    });
                }
            }
        }
        issues.extend(merge(self.fps, violations));
        let examined = !switch_pos.is_empty()
            || !accel.is_empty()
            || self.sol.frames.iter().any(|f| !f.props.is_empty());
        result_of(
            checks::DRIVER_CONTINUITY,
            vec![
                Metric::from_samples(
                    "switch.position",
                    "m",
                    Some(DRIVER_POSITION_TOL),
                    &switch_pos,
                ),
                Metric::from_samples("switch.angle", "°", Some(DRIVER_ANGLE_TOL_DEG), &switch_ang),
                Metric::from_samples("path.accel", "m", Some(limit), &accel),
            ],
            issues,
            "",
            examined,
            "take không có đạo cụ nào trong khoảng giải",
        )
    }

    /// Diễn viên `actor` đang giữ đạo cụ `prop` bằng chi `chain` ở khung `f` (tiếp xúc khóa từ một
    /// socket của chi vào vật, hoặc chi đang dẫn vật bằng nguồn tay dẫn).
    fn holds(&self, f: &WorldFrame, c: &Character, actor: &str, chain: LimbChain, prop: &str) -> bool {
        let on_chain = |socket: &str| c.chain_of_socket(socket) == Some(chain);
        let by_contact = self.take.contacts_at(f.tick).any(|k| {
            k.mode.is_locking()
                && k.source.owner == actor
                && k.target.owner == prop
                && on_chain(&k.source.socket)
        });
        let by_driver = f
            .props
            .get(prop)
            .and_then(|pf| self.take.prop(prop)?.drivers.get(pf.span))
            .is_some_and(|s| {
                matches!(&s.driver, PropDriver::Hand { socket, .. }
                    if socket.owner == actor && on_chain(&socket.socket))
            });
        by_contact || by_driver
    }

    fn non_penetration(&self, config: &CheckConfig) -> CheckResult {
        let limit = PENETRATION_RATIO * self.scene_h;
        let reach = PENETRATION_REACH_RATIO * self.scene_h;
        let (mut feet, mut boxes, mut pairs, mut limbs) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut violations = Vec::new();
        let surfaces: Vec<(&str, Transform, Transform, Option<[f64; 2]>)> = self
            .take
            .stage
            .surfaces
            .iter()
            .filter_map(|s| Some((s.id.as_str(), s.frame, s.frame.inverse()?, s.half_extents)))
            .collect();
        let depth_below = |p: Vec3| -> Vec<(&str, f64)> {
            surfaces
                .iter()
                .filter_map(|(id, _, inv, half)| {
                    let l = inv.apply_point(p);
                    match half {
                        // Mặt hữu hạn (mặt bàn…): chỉ tính điểm nằm trong biên và không quá sâu
                        // dưới mặt, để mặt ở cao phía trên một mốc không bị coi là bị xuyên.
                        Some([hx, hy]) => {
                            if l.x.abs() > *hx || l.y.abs() > *hy || -l.z > reach {
                                return None;
                            }
                        }
                        // Mặt vô hạn (sàn): mọi điểm dưới mặt đều xuyên, sâu bao nhiêu cũng tính.
                        None => {}
                    }
                    (l.z < 0.0).then_some((*id, -l.z))
                })
                .collect()
        };
        for f in &self.sol.frames {
            for (actor, a) in &f.actors {
                let Some(c) = self.character(actor) else {
                    continue;
                };
                let mut worst: f64 = 0.0;
                for foot in &c.feet {
                    for part in [FootPart::Heel, FootPart::Sole, FootPart::Toe] {
                        let Some(sid) = foot.socket(part) else {
                            continue;
                        };
                        let Some(t) = a.sockets.get(sid) else {
                            continue;
                        };
                        for (surface, d) in depth_below(t.translation) {
                            worst = worst.max(d);
                            if d > limit {
                                violations.push(Violation {
                                    key: format!("foot/{actor}/{sid}/{surface}"),
                                    frame: f.frame,
                                    value: d,
                                    issue: Issue::block(
                                        codes::PENETRATION,
                                        "Mốc bàn chân xuyên qua mặt đỡ",
                                    )
                                    .ids([actor.as_str(), sid, surface])
                                    .evidence(format!("depth={d:.4e} threshold={limit:.4e}")),
                                });
                            }
                        }
                    }
                }
                feet.push((f.frame, worst));
                // Cặp bị cấm mặc định: mọi đoạn xương của tay (vai→khuỷu, khuỷu→cổ tay, cổ tay→
                // socket của bàn tay) với hộp va chạm của mọi đạo cụ, trừ chi đang giữ chính vật đó.
                for limb in c.limbs.iter().filter(|l| is_arm(l.chain)) {
                    let [j0, j1, j2] = &limb.joints;
                    let pos = |id: &str| a.bones.get(id).map(|t| t.translation);
                    let mut segments: Vec<(String, Vec3, Vec3)> = Vec::new();
                    for (x, y) in [(j0, j1), (j1, j2)] {
                        if let (Some(p), Some(q)) = (pos(x), pos(y)) {
                            segments.push((format!("{x}->{y}"), p, q));
                        }
                    }
                    for s in c.sockets.iter().filter(|s| s.parent == *j2) {
                        if let (Some(p), Some(q)) = (pos(j2), a.sockets.get(&s.id)) {
                            segments.push((format!("{j2}->{}", s.id), p, q.translation));
                        }
                    }
                    for (pid, pf) in &f.props {
                        let Some(prop) = self.lib.prop_of(self.take, pid) else {
                            continue;
                        };
                        if self.holds(f, c, actor, limb.chain, pid) {
                            continue;
                        }
                        let Some(inv) = pf.transform.inverse() else {
                            continue;
                        };
                        let mut deepest: (f64, &str) = (0.0, "");
                        for (name, p, q) in &segments {
                            let d = segment_box_depth(
                                inv.apply_point(*p) - prop.collision.center,
                                inv.apply_point(*q) - prop.collision.center,
                                prop.collision.half_extents,
                            );
                            if d > deepest.0 || deepest.1.is_empty() {
                                deepest = (d, name.as_str());
                            }
                        }
                        let chain_id = super::ik::chain_name(limb.chain);
                        limbs.push((f.frame, deepest.0));
                        if deepest.0 > limit {
                            violations.push(Violation {
                                key: format!("limb/{actor}/{chain_id}/{pid}"),
                                frame: f.frame,
                                value: deepest.0,
                                issue: Issue::block(
                                    codes::PENETRATION,
                                    "Xương tay xuyên vào hộp va chạm của đạo cụ mà tay không giữ",
                                )
                                .ids([actor.as_str(), chain_id, pid.as_str()])
                                .evidence(format!(
                                    "depth={:.4e} segment={} threshold={limit:.4e}",
                                    deepest.0, deepest.1
                                )),
                            });
                        }
                    }
                }
            }
            for (pid, pf) in &f.props {
                let Some(prop) = self.lib.prop_of(self.take, pid) else {
                    continue;
                };
                let mut worst: f64 = 0.0;
                for corner in corners(&prop.collision.center, &prop.collision.half_extents) {
                    let p = pf.transform.apply_point(corner);
                    for (surface, d) in depth_below(p) {
                        worst = worst.max(d);
                        if d > limit {
                            violations.push(Violation {
                                key: format!("prop/{pid}/{surface}"),
                                frame: f.frame,
                                value: d,
                                issue: Issue::block(
                                    codes::PENETRATION,
                                    "Hộp va chạm của vật xuyên qua mặt đỡ",
                                )
                                .ids([pid.as_str(), surface])
                                .evidence(format!("depth={d:.4e} threshold={limit:.4e}")),
                            });
                        }
                    }
                }
                boxes.push((f.frame, worst));
            }
            for pair in &config.forbidden_pairs {
                let (Some(point), Some(pf), Some(prop)) = (
                    self.socket_in(f, &pair.point),
                    f.props.get(&pair.prop),
                    self.lib.prop_of(self.take, &pair.prop),
                ) else {
                    continue;
                };
                let Some(inv) = pf.transform.inverse() else {
                    continue;
                };
                let l = inv.apply_point(point.translation) - prop.collision.center;
                let he = prop.collision.half_extents;
                let d = (he.x - l.x.abs())
                    .min(he.y - l.y.abs())
                    .min(he.z - l.z.abs())
                    .max(0.0);
                pairs.push((f.frame, d));
                if d > limit {
                    violations.push(Violation {
                        key: format!("pair/{}/{}", pair.point, pair.prop),
                        frame: f.frame,
                        value: d,
                        issue: Issue::block(codes::PENETRATION, "Cặp bị cấm xuyên vào nhau")
                            .ids([pair.point.to_string(), pair.prop.clone()])
                            .evidence(format!("depth={d:.4e} threshold={limit:.4e}")),
                    });
                }
            }
        }
        let examined =
            !feet.is_empty() || !boxes.is_empty() || !pairs.is_empty() || !limbs.is_empty();
        let note = if limbs.is_empty() && pairs.is_empty() {
            "không có cặp tay–đạo cụ nào để đo (take không có đạo cụ hoặc rig không có tay)"
        } else {
            ""
        };
        result_of(
            checks::NON_PENETRATION,
            vec![
                Metric::from_samples("feet.depth", "m", Some(limit), &feet),
                Metric::from_samples("prop.depth", "m", Some(limit), &boxes),
                Metric::from_samples("limbs.depth", "m", Some(limit), &limbs),
                Metric::from_samples("pairs.depth", "m", Some(limit), &pairs),
            ],
            merge(self.fps, violations),
            note,
            examined,
            "không có diễn viên hay đạo cụ nào trong khoảng giải",
        )
    }

    fn floating_prop(&self) -> CheckResult {
        let rest = RESTING_RATIO * self.scene_h;
        let reach = PENETRATION_REACH_RATIO * self.scene_h;
        let mut heights = Vec::new();
        let mut checked = 0usize;
        let mut floating: Vec<(String, i64, f64, String)> = Vec::new();
        for track in &self.take.props {
            let prop = self.lib.prop_of(self.take, &track.id);
            for f in &self.sol.frames {
                checked += 1;
                let Some(pf) = f.props.get(&track.id) else {
                    floating.push((track.id.clone(), f.frame, f64::INFINITY, "none".into()));
                    continue;
                };
                let lowest = prop.map_or(pf.transform.translation, |p| {
                    corners(&p.collision.center, &p.collision.half_extents)
                        .into_iter()
                        .map(|c| pf.transform.apply_point(c))
                        .fold(Vec3::new(0.0, 0.0, f64::INFINITY), |a, b| {
                            if b.z < a.z {
                                b
                            } else {
                                a
                            }
                        })
                });
                let mut height = f64::INFINITY;
                // Điểm thấp nhất nằm DƯỚI một mặt đỡ (sàn vô hạn, hoặc mặt hữu hạn trong tầm): vật
                // đang xuyên, không lơ lửng; NON_PENETRATION báo lỗi đó.
                let mut buried = false;
                for s in &self.take.stage.surfaces {
                    let Some(inv) = s.frame.inverse() else {
                        continue;
                    };
                    let l = inv.apply_point(lowest);
                    if let Some([hx, hy]) = s.half_extents {
                        if l.x.abs() > hx || l.y.abs() > hy {
                            continue;
                        }
                    }
                    if l.z >= -rest {
                        height = height.min(l.z.max(0.0));
                    } else if s.half_extents.is_none() || -l.z <= reach {
                        buried = true;
                    }
                }
                let held = self.take.contacts_at(f.tick).any(|c| {
                    c.mode.is_locking()
                        && c.target.owner == track.id
                        && f.actors.contains_key(&c.source.owner)
                });
                let moving = matches!(
                    track.drivers.get(pf.span).map(|s| &s.driver),
                    Some(PropDriver::Free { velocity, angular_velocity, gravity, .. })
                        if velocity.length() > 0.0
                            || angular_velocity.length() > 0.0
                            || gravity.length() > 0.0
                );
                let supported = held
                    || moving
                    || buried
                    || matches!(pf.kind, DriverKind::Hand | DriverKind::Surface)
                    || height <= rest;
                if !supported {
                    heights.push((f.frame, height));
                    floating.push((
                        track.id.clone(),
                        f.frame,
                        height,
                        pf.kind.as_str().to_string(),
                    ));
                }
            }
        }
        // Miễn trừ dải có sự kiện `prop.unsupported`.
        let mut violations = Vec::new();
        let mut i = 0;
        while i < floating.len() {
            let mut j = i;
            while j + 1 < floating.len()
                && floating[j + 1].0 == floating[i].0
                && floating[j + 1].1 == floating[j].1 + 1
            {
                j += 1;
            }
            let (prop, first, last) = (&floating[i].0, floating[i].1, floating[j].1);
            let excused = self.take.events.iter().any(|e| {
                e.kind == UNSUPPORTED_EVENT
                    && e.refs.iter().any(|r| r == prop)
                    && (first..=last).contains(&self.fps.frame_containing(e.tick))
            });
            if !excused {
                for (id, frame, h, kind) in &floating[i..=j] {
                    let message = if kind == "none" {
                        "Vật không có nguồn điều khiển ở khung này"
                    } else {
                        "Vật đứng giữa không trung mà không có tay giữ, mặt đỡ hay lý do khai báo"
                    };
                    violations.push(Violation {
                        key: format!("float/{id}"),
                        frame: *frame,
                        value: if h.is_finite() { *h } else { f64::MAX },
                        issue: Issue::block(codes::PROP_FLOATING, message)
                            .ids([id.as_str()])
                            .evidence(format!("driver={kind} heightAboveSurface={h:.4e}")),
                    });
                }
            }
            i = j + 1;
        }
        result_of(
            checks::FLOATING_PROP,
            vec![Metric::from_samples("unsupported.height", "m", None, &heights)],
            merge(self.fps, violations),
            "",
            checked > 0,
            "take không có đạo cụ nào trong khoảng giải",
        )
    }

    fn travel_direction(&self) -> CheckResult {
        let dt = 1.0 / self.fps.as_u32() as f64;
        let mut angles = Vec::new();
        let mut violations = Vec::new();
        for track in &self.take.actors {
            let h = self.height(&track.id);
            let roots: Vec<(i64, Tick, Transform)> = self
                .sol
                .frames
                .iter()
                .filter_map(|f| Some((f.frame, f.tick, f.actors.get(&track.id)?.root)))
                .collect();
            for i in 0..roots.len() {
                let lo = if i > 0 && roots[i - 1].0 + 1 == roots[i].0 { i - 1 } else { i };
                let hi = if i + 1 < roots.len() && roots[i + 1].0 == roots[i].0 + 1 {
                    i + 1
                } else {
                    i
                };
                if lo == hi {
                    continue;
                }
                let span_t = (hi - lo) as f64 * dt;
                let v =
                    floor_xy(roots[hi].2.translation - roots[lo].2.translation) * (1.0 / span_t);
                let speed = v.length();
                let fwd0 = floor_xy(roots[lo].2.rotation.rotate(Vec3::Y));
                let fwd1 = floor_xy(roots[hi].2.rotation.rotate(Vec3::Y));
                let yaw_rate = fwd0
                    .normalized()
                    .zip(fwd1.normalized())
                    .map_or(0.0, |(a, b)| a.dot(b).clamp(-1.0, 1.0).acos().to_degrees() / span_t);
                let (frame, tick, root) = roots[i];
                if speed < TRAVEL_MIN_SPEED_RATIO * h || yaw_rate > TRAVEL_MAX_YAW_RATE_DEG {
                    continue;
                }
                let span = track.travel_at(tick);
                let intent = span.map_or(TravelIntent::Forward, |s| s.intent);
                let forward = floor_xy(root.rotation.rotate(Vec3::Y)).normalized();
                let right = floor_xy(root.rotation.rotate(Vec3::X)).normalized();
                let Some(dir) = v.normalized() else {
                    continue;
                };
                let angle_to = |e: Vec3| dir.dot(e).clamp(-1.0, 1.0).acos().to_degrees();
                let declared = span
                    .and_then(|s| s.direction)
                    .and_then(|d| floor_xy(d).normalized());
                let angle = match (intent, declared) {
                    (TravelIntent::Free, _) => continue,
                    (TravelIntent::InPlace, _) => 180.0,
                    (_, Some(d)) => angle_to(d),
                    (TravelIntent::Forward, None) => match forward {
                        Some(f) => angle_to(f),
                        None => continue,
                    },
                    (TravelIntent::Backward, None) => match forward {
                        Some(f) => angle_to(-f),
                        None => continue,
                    },
                    (TravelIntent::Sideways, None) => match right {
                        Some(r) => angle_to(r).min(angle_to(-r)),
                        None => continue,
                    },
                };
                let measured = if intent == TravelIntent::InPlace { 0.0 } else { angle };
                angles.push((frame, measured));
                let intent_name = match intent {
                    TravelIntent::Forward => "forward",
                    TravelIntent::Backward => "backward",
                    TravelIntent::Sideways => "sideways",
                    TravelIntent::InPlace => "in_place",
                    TravelIntent::Free => "free",
                };
                let declared_note = if span.is_none() {
                    " (không khai báo, mặc định forward)"
                } else {
                    ""
                };
                let evidence = format!(
                    "intent={intent_name}{declared_note} angleDeg={angle:.2} speed={speed:.4} minSpeed={:.4}",
                    TRAVEL_MIN_SPEED_RATIO * h
                );
                let issue = if intent == TravelIntent::InPlace {
                    Some(Issue::review(
                        codes::TRAVEL_MISMATCH,
                        "Root di chuyển trong khoảng khai báo đứng tại chỗ",
                    ))
                } else if angle >= TRAVEL_REVERSED_DEG {
                    Some(Issue::block(
                        codes::TRAVEL_REVERSED,
                        "Root đi ngược hướng dự định (đi lùi không khai báo hoặc ngược lại)",
                    ))
                } else if angle > TRAVEL_MISMATCH_DEG {
                    Some(Issue::review(
                        codes::TRAVEL_MISMATCH,
                        "Root đi lệch hướng dự định quá 45°",
                    ))
                } else {
                    None
                };
                if let Some(issue) = issue {
                    violations.push(Violation {
                        key: format!("travel/{}/{}", track.id, issue.code),
                        frame,
                        value: angle,
                        issue: issue.ids([track.id.as_str()]).evidence(evidence),
                    });
                }
            }
        }
        let examined = !angles.is_empty();
        result_of(
            checks::TRAVEL_DIRECTION,
            vec![Metric::from_samples(
                "travel.angleDeg",
                "°",
                Some(TRAVEL_MISMATCH_DEG),
                &angles,
            )],
            merge(self.fps, violations),
            "",
            examined,
            "không có khung nào root di chuyển đủ nhanh (≥ 0,1·H/s, không xoay thân nhanh) để so hướng đi",
        )
    }
}

fn fk_tolerance() -> f64 {
    super::fk::BONE_LENGTH_REL_TOLERANCE
}

fn position_tol(declared: f64, h: f64) -> f64 {
    let base = GRIP_POSITION_RATIO * h;
    if declared > 0.0 {
        declared.min(base)
    } else {
        base
    }
}

fn angle_tol(declared: f64) -> f64 {
    if declared > 0.0 {
        declared.min(GRIP_ANGLE_DEG)
    } else {
        GRIP_ANGLE_DEG
    }
}

fn corners(center: &Vec3, half: &Vec3) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(8);
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                out.push(*center + Vec3::new(sx * half.x, sy * half.y, sz * half.z));
            }
        }
    }
    out
}

pub(crate) fn part_name(part: FootPart) -> &'static str {
    match part {
        FootPart::Heel => "heel",
        FootPart::Sole => "sole",
        FootPart::Toe => "toe",
    }
}

fn side_name(side: BodySide) -> &'static str {
    match side {
        BodySide::Left => "left",
        BodySide::Right => "right",
    }
}

/// Chuỗi chân của một bên cơ thể.
fn leg_chain(side: BodySide) -> LimbChain {
    match side {
        BodySide::Left => LimbChain::LegLeft,
        BodySide::Right => LimbChain::LegRight,
    }
}

/// Phần bàn chân giữ nguyên trên mặt khi chuyển từ pha `a` sang pha `b` liền sau: gót qua gót↔đế,
/// mũi qua đế↔mũi, chính phần đó khi hai pha cùng phần. Gót↔mũi không có điểm chung.
fn shared_part(a: FootPart, b: FootPart) -> Option<FootPart> {
    use FootPart::*;
    match (a, b) {
        (Heel, Sole) | (Sole, Heel) | (Heel, Heel) => Some(Heel),
        (Toe, Sole) | (Sole, Toe) | (Toe, Toe) => Some(Toe),
        (Sole, Sole) => Some(Sole),
        (Heel, Toe) | (Toe, Heel) => None,
    }
}

fn is_arm(chain: LimbChain) -> bool {
    matches!(chain, LimbChain::ArmLeft | LimbChain::ArmRight)
}

/// Độ sâu lớn nhất (mét, ≥ 0) mà đoạn thẳng `p → q` lọt vào hộp tâm gốc, nửa cạnh `half` (mọi tọa
/// độ trong hệ của hộp). Độ sâu của một điểm là khoảng tới mặt hộp gần nhất,
/// `g(t) = min_i(half_i − |x_i(t)|)`; `g` lõm theo `t` nên tìm cực đại bằng chia ba (tất định).
pub(crate) fn segment_box_depth(p: Vec3, q: Vec3, half: Vec3) -> f64 {
    let g = |t: f64| {
        let x = p + (q - p) * t;
        (half.x - x.x.abs())
            .min(half.y - x.y.abs())
            .min(half.z - x.z.abs())
    };
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..100 {
        let m1 = lo + (hi - lo) / 3.0;
        let m2 = hi - (hi - lo) / 3.0;
        if g(m1) < g(m2) {
            lo = m1;
        } else {
            hi = m2;
        }
    }
    g(0.0).max(g(1.0)).max(g(0.5 * (lo + hi))).max(0.0)
}
