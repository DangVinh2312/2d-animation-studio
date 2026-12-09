//! M2 bước III: phép kiểm véc-tơ trên tranh đã biến dạng (E07) — lật/gập lưới, liền nét ở mối
//! nối, rung nét sau bù chuyển động, mốc ảnh sau biến dạng. Mỗi hành vi có ca đạt (T02 đúng, bộ
//! tranh thử do dự án sở hữu, chưa duyệt mỹ thuật) và ca hỏng (biến dạng/nét bị làm hỏng có chủ ý
//! ngay trên kết quả biến dạng thật).
use std::collections::BTreeMap;

use studio_hybrid::art::check::{render_results, RenderLedger};
use studio_hybrid::art::deform::{deform, prepare, Affine2, Prepared};
use studio_hybrid::art::plan::{plan_view_raw, PlanFrame};
use studio_hybrid::art::posed::{drawing_of, hand_axis_checks, pose_frame, vector_checks, PosedFrame};
use studio_hybrid::art::select::{RenderPurpose, SelectOptions};
use studio_hybrid::fixture::art::ArtFaults;
use studio_hybrid::fixture::scenes::{ElbowOptions, Proportions};
use studio_hybrid::fixture::staged::{t02_staged, StagedArt};
use studio_hybrid::issue::{codes, CheckStatus, Issue, Severity};
use studio_hybrid::model::{ImageSize, JoinKind};
use studio_hybrid::projection::{project_shots, ProjectOptions, ShotFrame};
use studio_hybrid::solve::check::CheckResult;
use studio_hybrid::solve::solve_take;
use studio_hybrid::validate::checks;

struct Setup {
    staged: StagedArt,
    frames: Vec<ShotFrame>,
    plan: Vec<PlanFrame>,
    prepared: BTreeMap<String, Prepared>,
}

fn setup(p: &Proportions, tag: &str) -> Setup {
    let dir = std::env::temp_dir().join(format!("render-checks-m2-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let staged =
        t02_staged(p, &ElbowOptions::default(), &ArtFaults::default(), &dir).expect("dựng T02");
    let _ = std::fs::remove_dir_all(&dir);
    let lib = &staged.library;
    let sol = solve_take(lib, &staged.take, staged.take.range, staged.take.fps).expect("giải");
    let shots = staged.shots("elbow-3q");
    let opts = ProjectOptions {
        image: Some(ImageSize {
            width: 960,
            height: 540,
        }),
    };
    let frames = project_shots(lib, &staged.take, &sol, &shots, &opts).expect("chiếu");
    let select = SelectOptions {
        purpose: RenderPurpose::Preview,
    };
    let (plan, _) = plan_view_raw(lib, &staged.take, &shots, &frames, None, &select);
    let mut prepared = BTreeMap::new();
    for d in &lib.drawings {
        if d.mesh.is_some() {
            if let Ok(p) = prepare(d) {
                prepared.insert(d.doc_ref().to_string(), p);
            }
        }
    }
    Setup {
        staged,
        frames,
        plan: plan.frames,
        prepared,
    }
}

impl Setup {
    fn pose(&self, k: usize, prev: Option<&PosedFrame>) -> PosedFrame {
        let s = &self.staged;
        pose_frame(&s.library, &s.take, &self.frames[k], &self.plan[k], &self.prepared, prev)
    }

    /// Chạy phép kiểm véc-tơ trên chuỗi khung đã đặt (liền nhau thì có so rung nét).
    fn check(&self, ks: &[usize], posed: &[PosedFrame]) -> Vec<CheckResult> {
        let s = &self.staged;
        let mut ledger = RenderLedger::default();
        for (i, (k, p)) in ks.iter().zip(posed).enumerate() {
            let prev = i.checked_sub(1).map(|j| &posed[j]);
            vector_checks(&s.library, &s.take, &self.frames[*k], p, &self.prepared, prev, &mut ledger);
        }
        render_results(&ledger, s.take.fps)
    }
}

fn issues<'a>(r: &'a [CheckResult], code: &'a str) -> Vec<&'a Issue> {
    r.iter().flat_map(|c| c.issues.iter()).filter(|i| i.code == code).collect()
}

fn status(r: &[CheckResult], name: &str) -> CheckStatus {
    r.iter().find(|c| c.name == name).expect("phép kiểm").status
}

/// Đặt lại tranh `arm.R` với khung cẳng tay `f` thay bằng `g ∘ f`.
fn redeform_arm(s: &Setup, posed: &mut PosedFrame, g: impl Fn([f64; 2]) -> [f64; 2]) {
    let lib = &s.staged.library;
    let r = posed.regions.iter_mut().find(|r| r.region == "arm.R").expect("arm.R");
    let d = drawing_of(lib, &r.drawing).expect("tranh");
    let frame = r.pose.frames.iter_mut().find(|f| f.bone == "elbow.R").expect("khung cẳng tay");
    let (o, x) = (frame.canvas_o, frame.canvas_x);
    let y = [o[0] - (x[1] - o[1]), o[1] + (x[0] - o[0])];
    let src = [o, x, y];
    let dst = src.map(|p| frame.affine.apply(g(p)));
    frame.affine = Affine2::from_triangles(src, dst).expect("affine");
    r.deformed = deform(d, &s.prepared[&r.drawing], &r.pose);
}

/// Mốc đo trên LƯỚI đã biến dạng (review M2, đúng đắn 1): người cao đạt; chibi gập sâu lệch mốc
/// khuỷu 1–2 px đúng ở các khung lưới đã lật (`MESH_FLIP`) — giới hạn đã biết của tranh thử chibi
/// (cổng T02 chibi FAIL trong M2-ket-qua.md), không phải lỗi đo. Không mốc nào khác lệch.
fn assert_chibi_elbow_anchor_only(r: &[CheckResult], name: &str) {
    let anchor = issues(r, codes::IMAGE_ANCHOR_ERROR);
    if name == "ink_tall" {
        assert_eq!(status(r, checks::IMAGE_ANCHOR), CheckStatus::Validated, "{anchor:?}");
        return;
    }
    assert!(!anchor.is_empty(), "chibi gập sâu phải lộ lệch mốc khuỷu");
    let flips = issues(r, codes::MESH_FLIP);
    for i in &anchor {
        assert!(i.ids.iter().any(|x| x == "elbow.R"), "{i:?}");
        let w = i.worst_frame.unwrap();
        assert!(
            flips.iter().any(|f| f.range.is_some_and(|rg| {
                let t = studio_hybrid::clock::Fps::F24.frame_to_tick(w);
                rg.contains(t)
            })),
            "khung {w} lệch mốc nhưng lưới không lật: {i:?}"
        );
    }
}

#[test]
fn clean_t02_vector_checks_pass_anchor_boil_and_joint() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let s = setup(&p, p.name);
        let ks: Vec<usize> = (0..s.frames.len()).collect();
        let mut posed: Vec<PosedFrame> = Vec::new();
        for k in &ks {
            let next = s.pose(*k, posed.last());
            posed.push(next);
        }
        assert!(posed.iter().all(|f| f.issues.is_empty()), "{}", p.name);
        let r = s.check(&ks, &posed);
        for name in [checks::INK_STABILITY, checks::JOINT_EXPOSURE] {
            assert_eq!(status(&r, name), CheckStatus::Validated, "{} {name}", p.name);
        }
        assert_chibi_elbow_anchor_only(&r, p.name);
        assert!(issues(&r, codes::INK_BOIL).is_empty());
        assert!(issues(&r, codes::INK_GAP).is_empty());
        assert!(issues(&r, codes::INK_WIDTH_JUMP).is_empty());
        // Mối hở chủ ý của phong cách: được chấp nhận, chỉ ghi chú.
        let open = issues(&r, codes::INK_OPEN_ALLOWED);
        assert!(open.iter().all(|i| i.severity == Severity::Note));
        // Phép kiểm pixel chưa chạy ở mức véc-tơ: NOT_RUN có lý do, không tự nhận đạt.
        let layer = r.iter().find(|c| c.name == checks::LAYER_ORDER).unwrap();
        assert_eq!(layer.status, CheckStatus::NotRun);
        assert!(!layer.detail.is_empty());
    }
}

#[test]
fn mirrored_forearm_frame_flips_mesh() {
    let s = setup(&Proportions::ink_tall(), "flip");
    let mut posed = s.pose(2, None);
    let ok = s.check(&[2], std::slice::from_ref(&posed));
    assert!(issues(&ok, codes::MESH_FLIP).is_empty());
    // Phản xạ cẳng tay qua trục xương trên canvas: tam giác cẳng tay đổi chiều.
    let frame = posed.region("lan", "arm.R").unwrap().pose.frames.iter().find(|f| f.bone == "elbow.R").unwrap().clone();
    let (o, x) = (frame.canvas_o, frame.canvas_x);
    let len = ((x[0] - o[0]).powi(2) + (x[1] - o[1]).powi(2)).sqrt();
    let u = [(x[0] - o[0]) / len, (x[1] - o[1]) / len];
    redeform_arm(&s, &mut posed, |p| {
        let v = [p[0] - o[0], p[1] - o[1]];
        let a = v[0] * u[0] + v[1] * u[1];
        let n = [v[0] - a * u[0], v[1] - a * u[1]];
        [o[0] + a * u[0] - n[0], o[1] + a * u[1] - n[1]]
    });
    let r = s.check(&[2], std::slice::from_ref(&posed));
    let flips = issues(&r, codes::MESH_FLIP);
    assert!(!flips.is_empty(), "lật lưới phải bị bắt");
    assert!(flips[0].ids.iter().any(|x| x == "arm.R"));
    assert!(flips[0].evidence.iter().any(|e| e.contains("triangle=")));
    // SPEC 464: lật mặt là lỗi → chặn.
    assert_eq!(flips[0].severity, Severity::Block);
    assert_eq!(status(&r, checks::DEFORMATION), CheckStatus::Failed);
}

#[test]
fn squashed_forearm_collapses_mesh() {
    let s = setup(&Proportions::ink_tall(), "collapse");
    let mut posed = s.pose(2, None);
    let frame = posed.region("lan", "arm.R").unwrap().pose.frames.iter().find(|f| f.bone == "elbow.R").unwrap().clone();
    let (o, x) = (frame.canvas_o, frame.canvas_x);
    let len = ((x[0] - o[0]).powi(2) + (x[1] - o[1]).powi(2)).sqrt();
    let u = [(x[0] - o[0]) / len, (x[1] - o[1]) / len];
    // Ép bề ngang cẳng tay còn 2%.
    redeform_arm(&s, &mut posed, |p| {
        let v = [p[0] - o[0], p[1] - o[1]];
        let a = v[0] * u[0] + v[1] * u[1];
        let n = [v[0] - a * u[0], v[1] - a * u[1]];
        [o[0] + a * u[0] + 0.02 * n[0], o[1] + a * u[1] + 0.02 * n[1]]
    });
    let r = s.check(&[2], std::slice::from_ref(&posed));
    assert!(!issues(&r, codes::MESH_COLLAPSE).is_empty(), "gập lưới phải bị bắt");
    assert!(issues(&r, codes::MESH_FLIP).is_empty());
}

#[test]
fn jittered_strokes_boil_after_motion_compensation() {
    let s = setup(&Proportions::ink_tall(), "boil");
    let a = s.pose(20, None);
    let mut b = s.pose(21, Some(&a));
    let ok = s.check(&[20, 21], &[a.clone(), b.clone()]);
    assert!(issues(&ok, codes::INK_BOIL).is_empty(), "chuyển động cứng đã bù không phải rung");
    // Rung: mẫu xen kẽ lệch ±0,8w theo pháp tuyến ở khung sau.
    let r = b.regions.iter_mut().find(|r| r.region == "torso").unwrap();
    for st in &mut r.deformed.strokes {
        let n = st.points.len();
        for i in 1..n.saturating_sub(1) {
            let t = [st.points[i + 1][0] - st.points[i - 1][0], st.points[i + 1][1] - st.points[i - 1][1]];
            let l = (t[0] * t[0] + t[1] * t[1]).sqrt().max(1e-9);
            let sgn = if i % 2 == 0 { 0.8 } else { -0.8 };
            let k = sgn * st.widths[i];
            st.points[i] = [st.points[i][0] - t[1] / l * k, st.points[i][1] + t[0] / l * k];
        }
    }
    let bad = s.check(&[20, 21], &[a, b]);
    let boil = issues(&bad, codes::INK_BOIL);
    assert!(!boil.is_empty(), "rung nét phải bị bắt");
    assert!(boil.iter().all(|i| i.ids.iter().any(|x| x == "torso")));
    let m = bad
        .iter()
        .find(|c| c.name == checks::INK_STABILITY)
        .unwrap()
        .metrics
        .iter()
        .find(|m| m.name == "ink.boilW")
        .unwrap()
        .clone();
    assert!(m.max > 0.5 && m.worst_frame == Some(21), "{m:?}");
}

#[test]
fn broken_smooth_join_reports_gap_and_width_jump() {
    let s = setup(&Proportions::ink_tall(), "join");
    let lib = &s.staged.library;
    let base = s.pose(0, None);
    // Tìm một mối Smooth không hở chủ ý trong một vùng bất kỳ.
    let (ri, join) = base
        .regions
        .iter()
        .enumerate()
        .find_map(|(i, r)| {
            let d = drawing_of(lib, &r.drawing)?;
            d.joins
                .iter()
                .find(|j| j.kind == JoinKind::Smooth && j.open.is_none() && j.a.region.is_none() && j.b.region.is_none())
                .map(|j| (i, j.clone()))
        })
        .expect("có mối Smooth");
    let ok = s.check(&[0], std::slice::from_ref(&base));
    assert!(issues(&ok, codes::INK_GAP).is_empty());

    // Hở: dời cả nét `a` 2w.
    let mut gap = base.clone();
    let st = gap.regions[ri].deformed.strokes.iter_mut().find(|x| x.id == join.a.stroke).unwrap();
    let w = st.widths.iter().cloned().fold(0.0, f64::max);
    for p in &mut st.points {
        p[0] += 2.0 * w;
        p[1] += 1.0 * w;
    }
    let r = s.check(&[0], std::slice::from_ref(&gap));
    let g = issues(&r, codes::INK_GAP);
    assert!(!g.is_empty(), "hở mối nối phải bị bắt");
    assert!(g[0].ids.iter().any(|x| *x == join.id), "{:?}", g[0].ids);

    // Nhảy bề rộng: nét `a` dày gấp 1,6.
    let mut thick = base.clone();
    let st = thick.regions[ri].deformed.strokes.iter_mut().find(|x| x.id == join.a.stroke).unwrap();
    for w in &mut st.widths {
        *w *= 1.6;
    }
    let r = s.check(&[0], std::slice::from_ref(&thick));
    assert!(!issues(&r, codes::INK_WIDTH_JUMP).is_empty(), "nhảy bề rộng phải bị bắt");
    assert_eq!(status(&r, checks::INK_CONTINUITY), CheckStatus::Review);
}

/// Góc cẳng tay–bàn tay trên hình (mốc lưới) so với góc chiếu từ khớp 3D: ca sạch đo được ở cả
/// hai tỷ lệ và không báo; quay tranh bàn tay 40° quanh cổ tay (cổ tay "gãy" trên hình trong khi
/// tư thế 3D thẳng) bị `HAND_AXIS_MISMATCH` chặn.
#[test]
fn broken_wrist_on_the_image_is_caught_against_the_projected_angle() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let s = setup(&p, &format!("wrist-{}", p.name));
        let ks: Vec<usize> = (0..s.frames.len()).collect();
        let mut posed: Vec<PosedFrame> = Vec::new();
        for k in &ks {
            let next = s.pose(*k, posed.last());
            posed.push(next);
        }
        let r = s.check(&ks, &posed);
        assert!(issues(&r, codes::HAND_AXIS_MISMATCH).is_empty(), "{}", p.name);
        let anchor = r.iter().find(|c| c.name == checks::IMAGE_ANCHOR).unwrap();
        let m = anchor
            .metrics
            .iter()
            .find(|m| m.name == "wrist.screenDeltaRatio")
            .expect("đo góc cổ tay trên hình");
        assert!(m.samples > 0 && m.max <= 1.0, "{} {m:?}", p.name);
        // Ca cài lỗi: xoay khung bàn tay 40° quanh mốc cổ tay của tranh bàn tay.
        let k = 2;
        let mut bad = posed[k].clone();
        let lib = &s.staged.library;
        let reg = bad.regions.iter_mut().find(|r| r.region == "hand.R").expect("hand.R");
        let d = drawing_of(lib, &reg.drawing).expect("tranh");
        let frame = reg.pose.frames.iter_mut().find(|f| f.bone == "wrist.R").expect("khung bàn tay");
        let (o, x) = (frame.canvas_o, frame.canvas_x);
        let y = [o[0] - (x[1] - o[1]), o[1] + (x[0] - o[0])];
        let (c, sn) = (40f64.to_radians().cos(), 40f64.to_radians().sin());
        let rot = |q: [f64; 2]| {
            let v = [q[0] - o[0], q[1] - o[1]];
            [o[0] + c * v[0] - sn * v[1], o[1] + sn * v[0] + c * v[1]]
        };
        let src = [o, x, y];
        let dst = src.map(|q| frame.affine.apply(rot(q)));
        frame.affine = Affine2::from_triangles(src, dst).expect("affine");
        reg.deformed = deform(d, &s.prepared[&reg.drawing], &reg.pose);
        let mut ledger = RenderLedger::default();
        hand_axis_checks(lib, &s.staged.take, &s.frames[k], &bad, &mut ledger);
        let r = render_results(&ledger, s.staged.take.fps);
        let hits = issues(&r, codes::HAND_AXIS_MISMATCH);
        assert_eq!(hits.len(), 1, "{} {r:?}", p.name);
        let i = hits[0];
        assert_eq!(i.severity, Severity::Block);
        assert_eq!(i.ids[0], s.staged.take.doc_ref().to_string());
        assert!(i.ids.iter().any(|x| x == "hand.R") && i.ids.iter().any(|x| x == "wrist.R"));
        let delta: f64 = i.evidence[0]
            .split_whitespace()
            .find_map(|t| t.strip_prefix("deltaDeg="))
            .and_then(|v| v.parse().ok())
            .expect("deltaDeg");
        // Lưới nội suy tuyến tính từng mảnh: góc đo trên mốc lưới gần 40°, không đúng tuyệt đối.
        assert!((delta - 40.0).abs() < 2.0, "{:?}", i.evidence);
        assert_eq!(status(&r, checks::IMAGE_ANCHOR), CheckStatus::Failed);
    }
}
