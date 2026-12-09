//! M2 bước III: hình cuối của T02/T03 trên bộ tranh thử (do dự án sở hữu, chưa duyệt mỹ thuật).
//!
//! Mỗi hành vi có ca đạt và ca hỏng: lỗi cố ý của bộ tranh (lỗ alpha, vòng khớp, khớp lộ, tóc đè
//! tay, hình bù dời mốc nắm), lật pole, máy ngoài miền góc; tất định từng byte; mã hóa độ sâu và
//! mã vùng.
use std::collections::BTreeSet;
use std::path::PathBuf;

use studio_hybrid::art::check::render_results;
use studio_hybrid::art::plan::{plan_view_raw, ViewPlan};
use studio_hybrid::art::select::{RenderPurpose, SelectOptions};
use studio_hybrid::fixture::art::ArtFaults;
use studio_hybrid::fixture::scenes::{ElbowOptions, HandoffOptions, Proportions};
use studio_hybrid::fixture::staged::{t02_staged, t03_staged, StagedArt};
use studio_hybrid::ids::Digest;
use studio_hybrid::issue::{codes, CheckStatus, Issue, Severity};
use studio_hybrid::model::ImageSize;
use studio_hybrid::projection::{project_shots, ProjectOptions};
use studio_hybrid::solve::check::CheckResult;
use studio_hybrid::solve::solve_take;
use studio_hybrid::validate::checks;
use studio_renderer::hybrid_final::*;

const W: u32 = 960;
const H: u32 = 540;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-final-m2-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

struct Run {
    images: Vec<(FrameImages, Vec<PixelEvent>)>,
    results: Vec<CheckResult>,
    plan: ViewPlan,
    legend: Legend,
}

impl Run {
    fn check(&self, name: &str) -> &CheckResult {
        self.results.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("thiếu {name}"))
    }

    fn issues(&self) -> impl Iterator<Item = &Issue> {
        self.results.iter().flat_map(|r| r.issues.iter())
    }

    fn with_code<'a>(&'a self, code: &'a str) -> Vec<&'a Issue> {
        self.issues().filter(|i| i.code == code).collect()
    }

    fn image(&self, frame: i64) -> &FrameImages {
        &self.images.iter().find(|(i, _)| i.frame == frame).expect("khung").0
    }
}

/// Giải, chiếu, chọn tranh, biến dạng và dựng `frames` (mặc định cả shot) của cảnh `scene`.
fn render(s: &StagedArt, scene: &str, frames: Option<&[i64]>, threads: usize) -> Run {
    let lib = &s.library;
    let sol = solve_take(lib, &s.take, s.take.range, s.take.fps).expect("giải take");
    let shots = s.shots(scene);
    let opts = ProjectOptions {
        image: Some(ImageSize {
            width: W,
            height: H,
        }),
    };
    let projected = project_shots(lib, &s.take, &sol, &shots, &opts).expect("chiếu");
    let select = SelectOptions {
        purpose: RenderPurpose::Preview,
    };
    let (plan, _) = plan_view_raw(lib, &s.take, &shots, &projected, None, &select);
    let items: Vec<_> = projected
        .iter()
        .zip(&plan.frames)
        .filter(|(f, _)| frames.is_none_or(|l| l.contains(&f.frame)))
        .collect();
    let ids: BTreeSet<String> = items
        .iter()
        .flat_map(|(_, p)| p.regions.iter().filter_map(|r| r.drawing.clone()))
        .collect();
    let objects = s.objects.clone();
    let load = move |d: &Digest| {
        objects
            .get(d.as_str())
            .cloned()
            .ok_or_else(|| Issue::block(codes::OBJECT_MISSING, "thiếu đối tượng"))
    };
    let art = prepare_art(lib, &ids, &load);
    assert!(art.issues.is_empty(), "{:?}", art.issues);
    let legend = Legend::of(lib, &s.take);
    let (posed, mut ledger) = pose_frames(lib, &s.take, &items, &art);
    let work: Vec<_> = items.iter().zip(&posed).map(|((f, p), x)| (*f, *p, x)).collect();
    let images = render_many(lib, &s.take, &shots, &work, &art, &legend, threads);
    for (img, events) in &images {
        apply_events(&mut ledger, img.frame, events);
    }
    Run {
        images,
        results: render_results(&ledger, s.take.fps),
        plan,
        legend,
    }
}

fn t02(p: &Proportions, opt: &ElbowOptions, faults: &ArtFaults, tag: &str) -> StagedArt {
    let dir = scratch(tag);
    let s = t02_staged(p, opt, faults, &dir).expect("dựng T02");
    let _ = std::fs::remove_dir_all(&dir);
    s
}

fn t03(p: &Proportions, faults: &ArtFaults, tag: &str) -> StagedArt {
    let dir = scratch(tag);
    let s = t03_staged(p, &HandoffOptions::default(), faults, &dir).expect("dựng T03");
    let _ = std::fs::remove_dir_all(&dir);
    s
}

/// Mọi phép kiểm hình cuối ghi max, p95 và khung tệ nhất; EXPOSURE_ANCHOR luôn NOT_RUN ở v1.
fn assert_metrics_recorded(run: &Run) {
    for r in &run.results {
        if r.name == checks::EXPOSURE_ANCHOR {
            assert_eq!(r.status, CheckStatus::NotRun, "{}", r.detail);
            assert!(r.metrics.is_empty());
            continue;
        }
        assert_ne!(r.status, CheckStatus::NotRun, "{} phải chạy: {}", r.name, r.detail);
        assert!(!r.metrics.is_empty(), "{} không có số đo", r.name);
        for m in &r.metrics {
            assert!(m.samples > 0 && m.max.is_finite() && m.p95 <= m.max + 1e-12, "{m:?}");
            assert!(m.worst_frame.is_some(), "{m:?}");
        }
    }
}

// =============================================================================================
// Ca đúng: T02 máy 3/4, hai tỷ lệ.

#[test]
fn t02_clean_3q_passes_anchor_layer_joint_and_boil_on_both_proportions() {
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let s = t02(&p, &ElbowOptions::default(), &ArtFaults::default(), p.name);
        let run = render(&s, "elbow-3q", None, default_threads());
        assert_eq!(run.images.len(), 48, "{}", p.name);
        assert!(run.plan.needs.is_empty(), "{}: {:?}", p.name, run.plan.needs.first());
        assert_metrics_recorded(&run);
        for name in [
            checks::LAYER_ORDER,
            checks::JOINT_EXPOSURE,
            checks::INK_STABILITY,
            checks::PRESENTATION,
        ] {
            let c = run.check(name);
            assert_eq!(c.status, CheckStatus::Validated, "{} {name}: {:?}", p.name, c.issues);
        }
        // Mốc đo trên lưới đã biến dạng (review M2, đúng đắn 1), ngưỡng max(1 px, 0,003h) với h là
        // chiều cao RIG trên ảnh. Người cao đạt; chibi gập sâu lệch mốc khuỷu đúng ở các khung lưới
        // lật (MESH_FLIP, chặn theo SPEC 464) — giới hạn đã biết của tranh thử chibi (cổng T02
        // chibi FAIL), không có lỗi chặn nào khác.
        let anchor = run.check(checks::IMAGE_ANCHOR);
        let lm = anchor.metrics.iter().find(|m| m.name == "landmark.imagePx").unwrap();
        let flips = run.with_code(codes::MESH_FLIP);
        if p.name == "ink_tall" {
            assert_eq!(anchor.status, CheckStatus::Validated, "{:?}", anchor.issues);
            assert!(lm.max <= (0.003 * H as f64).max(1.0), "{}: {lm:?}", p.name);
        } else {
            assert_eq!(anchor.status, CheckStatus::Failed);
            for i in &anchor.issues {
                assert!(i.ids.iter().any(|x| x == "elbow.R"), "{i:?}");
                let t = studio_hybrid::clock::Fps::F24.frame_to_tick(i.worst_frame.unwrap());
                assert!(flips.iter().any(|f| f.range.is_some_and(|r| r.contains(t))), "{i:?}");
            }
        }
        assert!(
            run.issues().all(|i| i.severity != Severity::Block
                || (p.name == "chibi"
                    && [codes::IMAGE_ANCHOR_ERROR, codes::MESH_FLIP].contains(&i.code.as_str()))),
            "{}: {:?}",
            p.name,
            run.issues().find(|i| i.severity == Severity::Block)
        );
        // Không chỗ giữ: mọi vùng đều có tranh.
        assert!(run.images.iter().all(|(i, _)| !i.region.contains(&PLACEHOLDER_ID)));
    }
}

// =============================================================================================
// Nét hở chủ ý → ghi chú; khe không khai báo thì không có trên hình đúng.

#[test]
fn declared_open_stroke_is_accepted_as_note() {
    let p = Proportions::ink_tall();
    let s = t02(&p, &ElbowOptions::default(), &ArtFaults::default(), "open");
    let run = render(&s, "elbow-3q", None, default_threads());
    let open = run.with_code(codes::INK_OPEN_ALLOWED);
    assert!(!open.is_empty(), "phải có ghi chú nét hở chủ ý");
    assert!(open.iter().all(|i| i.severity == Severity::Note));
    let ink = run.check(checks::INK_CONTINUITY);
    let gap = ink.metrics.iter().find(|m| m.name == "ink.gapW").unwrap();
    // Mối hở đã khai báo không vào số đo khe (đo riêng ở `ink.openGapW`).
    assert!(gap.max <= 0.5, "{gap:?}");
    assert!(ink.metrics.iter().any(|m| m.name == "ink.openGapW" && m.max > 0.5));
    assert!(run.with_code(codes::INK_GAP).is_empty());
    // Review M2 (đặc tả): khe hở chủ ý không được bị biến dạng nới quá `gapW` so với hình nghỉ.
    let growth = ink.metrics.iter().find(|m| m.name == "ink.openGrowthW").expect("đo độ nới");
    assert!(growth.max <= 0.5, "{growth:?}");
    assert!(run.with_code(codes::INK_OPEN_TOO_WIDE).is_empty());
    // Siết ngưỡng xuống dưới độ nới đo được → INK_OPEN_TOO_WIDE (review), không còn là ghi chú.
    let mut tight = t02(&p, &ElbowOptions::default(), &ArtFaults::default(), "open-tight");
    for st in &mut tight.library.styles {
        st.tolerances.gap_w = (growth.max * 0.5).max(1e-6);
    }
    let run = render(&tight, "elbow-3q", None, default_threads());
    let wide = run.with_code(codes::INK_OPEN_TOO_WIDE);
    assert!(growth.max > 0.0 && !wide.is_empty(), "{growth:?}");
    assert!(wide.iter().all(|i| i.severity == Severity::Review && i.worst_frame.is_some()));
}

// =============================================================================================
// Lỗi cố ý của bộ tranh.

fn faulted(f: impl Fn(&mut ArtFaults), tag: &str) -> Run {
    let mut faults = ArtFaults::default();
    f(&mut faults);
    let p = Proportions::ink_tall();
    let s = t02(&p, &ElbowOptions::default(), &faults, tag);
    render(&s, "elbow-3q", None, default_threads())
}

#[test]
fn exposed_joint_is_caught_as_joint_seam() {
    let run = faulted(|f| f.exposed_joint = true, "seam");
    let seams = run.with_code(codes::JOINT_SEAM);
    assert!(!seams.is_empty(), "khớp lộ phải bị bắt");
    assert!(seams.iter().all(|i| i.ids.iter().any(|x| x == "sleeve.seam")), "{seams:?}");
    assert!(seams.iter().all(|i| i.ids.iter().any(|x| x == "arm.R")));
    assert!(seams[0].range.is_some() && !seams[0].evidence.is_empty());
    assert_eq!(run.check(checks::JOINT_EXPOSURE).status, CheckStatus::Review);
}

#[test]
fn joint_ring_fault_is_caught() {
    let run = faulted(|f| f.joint_ring = true, "ring");
    let rings = run.with_code(codes::JOINT_RING);
    assert!(!rings.is_empty(), "vòng khớp phải bị bắt");
    assert!(rings.iter().all(|i| i.ids.iter().any(|x| x == "arm.R")));
    assert_eq!(run.check(checks::JOINT_EXPOSURE).status, CheckStatus::Review);
}

#[test]
fn alpha_hole_fault_is_caught_on_final_image() {
    let run = faulted(|f| f.alpha_hole = true, "hole");
    let holes = run.with_code(codes::ALPHA_HOLE);
    assert!(!holes.is_empty(), "lỗ alpha phải bị bắt");
    assert!(holes.iter().all(|i| i.ids.iter().any(|x| x == "arm.R")), "{holes:?}");
    let c = run.check(checks::JOINT_EXPOSURE);
    let m = c.metrics.iter().find(|m| m.name == "alpha.holePx").unwrap();
    assert!(m.max > 0.0 && m.worst_frame.is_some(), "{m:?}");
}

#[test]
fn hair_over_hand_is_a_layer_order_conflict() {
    let run = faulted(|f| f.hair_over_hand = true, "hair");
    let conflicts = run.with_code(codes::LAYER_ORDER_DEPTH_CONFLICT);
    assert!(!conflicts.is_empty(), "tóc đè tay phải bị bắt");
    assert!(
        conflicts.iter().any(|i| i.ids.iter().any(|x| x == "head") && i.ids.iter().any(|x| x.starts_with("hand.R") || x.starts_with("arm.R"))),
        "{conflicts:?}"
    );
    assert_ne!(run.check(checks::LAYER_ORDER).status, CheckStatus::Validated);
}

#[test]
fn grip_corrective_moves_grip_landmark_and_is_caught() {
    let p = Proportions::ink_tall();
    let clean = t03(&p, &ArtFaults::default(), "grip-clean");
    let bad = t03(
        &p,
        &ArtFaults {
            grip_corrective: true,
            ..ArtFaults::default()
        },
        "grip-bad",
    );
    let frames: Vec<i64> = (16..40).collect();
    let ok = render(&clean, "handoff", Some(&frames), default_threads());
    let anchor = ok.check(checks::IMAGE_ANCHOR);
    assert_eq!(anchor.status, CheckStatus::Validated, "{:?}", anchor.issues);
    let grip = anchor.metrics.iter().find(|m| m.name == "grip.imagePx").expect("đo điểm nắm");
    // Ngưỡng là của tiếp xúc: max(1 px, 0,003h) với h = chiều cao RIG trên ảnh (không phải chiều
    // cao ảnh `H`; review M2, R2-m3).
    assert!(grip.threshold.is_some_and(|t| grip.max <= t), "{grip:?}");
    let run = render(&bad, "handoff", Some(&frames), default_threads());
    let errs = run.with_code(codes::IMAGE_ANCHOR_ERROR);
    assert!(!errs.is_empty(), "hình bù dời mốc nắm phải bị bắt");
    assert!(errs.iter().all(|i| i.severity == Severity::Block));
    assert_eq!(run.check(checks::IMAGE_ANCHOR).status, CheckStatus::Failed);
}

// =============================================================================================
// Lật pole và máy ngoài miền góc → phiếu yêu cầu tranh + chỗ giữ trên hình cuối.

#[test]
fn pole_flip_and_back_camera_need_drawings_and_draw_placeholders() {
    let p = Proportions::ink_tall();
    let flip = t02(
        &p,
        &ElbowOptions {
            pole_flip: true,
            ..ElbowOptions::default()
        },
        &ArtFaults::default(),
        "pole",
    );
    let run = render(&flip, "elbow-3q", Some(&[0, 20, 40]), 2);
    assert!(
        run.plan.needs.iter().any(|n| n.region == "arm.R"),
        "lật pole: tay ra ngoài miền góc tranh"
    );
    assert!(run.images.iter().all(|(i, _)| i.region.contains(&PLACEHOLDER_ID)));
    // Review M2 (đặc tả m7, đối kháng C8): ghi chú nghi pole lật, không chỉ "thiếu tranh".
    let suspect: Vec<&Issue> =
        run.plan.issues.iter().filter(|i| i.code == codes::POSE_FLIP_SUSPECT).collect();
    assert!(!suspect.is_empty(), "lật pole phải có ghi chú POSE_FLIP_SUSPECT");
    assert!(
        suspect.iter().all(|i| i.severity == Severity::Note
            && i.ids.iter().any(|x| x == "arm.R" || x == "hand.R")),
        "{suspect:?}"
    );

    let back = t02(
        &p,
        &ElbowOptions {
            back_camera: true,
            ..ElbowOptions::default()
        },
        &ArtFaults::default(),
        "back",
    );
    let run = render(&back, "elbow-back", Some(&[0, 40]), 2);
    assert!(!run.plan.needs.is_empty(), "máy sau lưng phải ra phiếu");
    // Máy sau lưng: tay và thân cùng quay, không nghi pole lật.
    assert!(run.plan.issues.iter().all(|i| i.code != codes::POSE_FLIP_SUSPECT));
    let img = run.image(40);
    assert!(img.region.contains(&PLACEHOLDER_ID));
    let rgba = img.final_rgba();
    let k = img.region.iter().position(|r| *r == PLACEHOLDER_ID).unwrap();
    assert_eq!(&rgba.data[k * 4..k * 4 + 3], &PLACEHOLDER_RGB);
    // Ca đúng (máy 3/4) không có phiếu: xem `t02_clean_3q_...`.
}

// =============================================================================================
// Tất định và mã hóa.

#[test]
fn renders_are_byte_identical_across_runs_and_thread_counts() {
    let p = Proportions::chibi();
    let s = t02(&p, &ElbowOptions::default(), &ArtFaults::default(), "det");
    let frames = [0, 27, 28, 47];
    let a = render(&s, "elbow-3q", Some(&frames), 1);
    let b = render(&s, "elbow-3q", Some(&frames), 4);
    assert_eq!(a.images.len(), frames.len());
    for ((x, ex), (y, ey)) in a.images.iter().zip(&b.images) {
        assert_eq!(x.encode(Outputs::ALL).unwrap(), y.encode(Outputs::ALL).unwrap(), "khung {}", x.frame);
        assert_eq!(ex, ey);
    }
    assert_eq!(a.results, b.results);
    let refs: Vec<&FrameImages> = a.images.iter().map(|(i, _)| i).collect();
    let s1 = sheet(&refs, 4, 2, SheetBackground::Checker).unwrap();
    let s2 = sheet(&refs, 4, 2, SheetBackground::Checker).unwrap();
    assert_eq!(s1, s2);
    // Hai cột × hai hàng ở 25%, cộng lề.
    assert!(s1.width >= 2 * W / 4 && s1.height >= 2 * H / 4 && s1.width < W && s1.height < H);
}

#[test]
fn depth_and_region_outputs_are_consistent() {
    let p = Proportions::ink_tall();
    let s = t02(&p, &ElbowOptions::default(), &ArtFaults::default(), "depth");
    let run = render(&s, "elbow-3q", Some(&[40]), 2);
    let img = run.image(40);
    let depth = img.depth16();
    let alpha = img.alpha8();
    assert_eq!(depth.len(), 2 * (W * H) as usize);
    let mut covered = 0usize;
    for (k, r) in img.region.iter().enumerate() {
        let mm = u16::from_be_bytes([depth[2 * k], depth[2 * k + 1]]);
        if *r == 0 {
            // Không có vùng → độ sâu 0 (không dữ liệu).
            assert_eq!(mm, 0, "điểm {k}");
        } else {
            covered += 1;
            assert!(alpha[k] >= 127, "vùng chỉ ghi ở α ≥ 0,5");
            // Máy 3/4 cách tâm 2,6H ≈ 4,3 m: độ sâu nằm trong [3 m, 6 m].
            assert!((3000..=6000).contains(&mm), "điểm {k}: {mm} mm {:?} {}", run.legend.entry(*r), img.depth[k]);
            assert!(run.legend.entry(*r).is_some(), "mã vùng {r} không có trong chú giải");
        }
    }
    assert!(covered > 1000);
    // Bàn tay ở trước mặt tại khung 40: độ sâu của tay nhỏ hơn của mặt ở điểm gần nhất.
    let hand = run.legend.id("lan", "hand.R", "skin.hand");
    let face = run.legend.id("lan", "head", "skin.face");
    let mean = |id: u16| {
        let v: Vec<f64> = img
            .region
            .iter()
            .enumerate()
            .filter(|(_, r)| **r == id)
            .map(|(k, _)| u16::from_be_bytes([depth[2 * k], depth[2 * k + 1]]) as f64)
            .collect();
        assert!(!v.is_empty(), "vùng {id} không thấy");
        v.iter().sum::<f64>() / v.len() as f64
    };
    assert!(mean(hand) < mean(face), "tay phải ở trước mặt");
    let png = img.encode(Outputs::parse("depth,region").unwrap()).unwrap();
    assert_eq!(png.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["region.png", "depth.png"]);
}

// =============================================================================================
// Hồi quy review M2.

#[test]
fn review_m2_vertex_offset_corrective_is_caught_on_the_mesh() {
    // Đúng đắn 1: hình bù dời ĐỈNH lưới (không dời mốc) làm tay lệch khỏi điểm nắm trên ảnh; phép
    // đo trên lưới đã biến dạng phải bắt được (trước đây đo mốc giải tích nên luôn đạt).
    let p = Proportions::ink_tall();
    let mut s = t03(&p, &ArtFaults::default(), "vertex-shift");
    let d = s
        .library
        .drawings
        .iter_mut()
        .find(|d| d.id == "lan.hand.R.side.grip")
        .expect("tranh tay nắm");
    let n = d.mesh.as_ref().expect("lưới").vertices.len();
    d.correctives.push(studio_hybrid::model::DrawingCorrective {
        id: "vertex.shift".into(),
        joint: "elbow.R".into(),
        angle_deg: [0.0, 1.0],
        offsets: (0..n)
            .map(|i| studio_hybrid::model::LandmarkOffset {
                target: format!("vertex:{i}"),
                delta: [12.0, 0.0],
            })
            .collect(),
        width_scale: 1.0,
        replacement: None,
        approved: true,
    });
    let frames: Vec<i64> = (16..40).collect();
    let run = render(&s, "handoff", Some(&frames), default_threads());
    let errs = run.with_code(codes::IMAGE_ANCHOR_ERROR);
    assert!(
        errs.iter().any(|i| i.ids.iter().any(|x| x == "lan.hand.R.side.grip@1")),
        "hình bù dời đỉnh lưới phải bị bắt: {errs:?}"
    );
    assert_eq!(run.check(checks::IMAGE_ANCHOR).status, CheckStatus::Failed);
}

#[test]
fn review_m2_hair_over_hand_fault_works_on_chibi_too() {
    // Đặc tả M6: lỗi cài tóc đè tay phải đổi điểm ảnh và bị bắt ở CẢ hai tỷ lệ.
    let p = Proportions::chibi();
    let clean = t02(&p, &ElbowOptions::default(), &ArtFaults::default(), "hair-chibi-clean");
    let bad = t02(
        &p,
        &ElbowOptions::default(),
        &ArtFaults {
            hair_over_hand: true,
            ..ArtFaults::default()
        },
        "hair-chibi-bad",
    );
    let ok = render(&clean, "elbow-3q", None, default_threads());
    let run = render(&bad, "elbow-3q", None, default_threads());
    let changed = ok
        .images
        .iter()
        .zip(&run.images)
        .filter(|((a, _), (b, _))| a.color != b.color)
        .count();
    assert!(changed > 0, "lỗi cài phải đổi điểm ảnh");
    let conflicts = run.with_code(codes::LAYER_ORDER_DEPTH_CONFLICT);
    assert!(
        conflicts.iter().any(|i| i.ids.iter().any(|x| x == "head")
            && i.ids.iter().any(|x| x.starts_with("hand.R") || x.starts_with("arm.R"))),
        "tóc đè tay chibi phải bị bắt: {conflicts:?}"
    );
    assert!(ok.with_code(codes::LAYER_ORDER_DEPTH_CONFLICT).is_empty());
}

#[test]
fn review_m2_layer_rule_only_sanctions_its_own_layers() {
    // Đối kháng: luật thứ tự lớp của shot chỉ hợp thức hóa ĐÚNG cặp lớp nó nêu, không mọi lớp
    // cùng chủ.
    use studio_hybrid::model::{LayerOrderRule, LayerRef};
    let p = Proportions::ink_tall();
    let faults = ArtFaults {
        hair_over_hand: true,
        ..ArtFaults::default()
    };
    let with_rules = |pairs: &[(&str, &str)], tag: &str| {
        let mut s = t02(&p, &ElbowOptions::default(), &faults, tag);
        let range = s.take.range;
        for (_, shots) in &mut s.scenes {
            for shot in shots {
                for (front, behind) in pairs {
                    shot.layer_order.push(LayerOrderRule {
                        range,
                        front: LayerRef {
                            owner: "lan".into(),
                            layer: front.to_string(),
                        },
                        behind: LayerRef {
                            owner: "lan".into(),
                            layer: behind.to_string(),
                        },
                        region: None,
                        reason: "test".into(),
                    });
                }
            }
        }
        render(&s, "elbow-3q", None, default_threads())
    };
    let hair_conflicts = |run: &Run| {
        run.with_code(codes::LAYER_ORDER_DEPTH_CONFLICT)
            .into_iter()
            .filter(|i| i.ids.iter().any(|x| x == "head"))
            .count()
    };
    // Luật về hai lớp khác (thân trước tay trái): KHÔNG che xung đột tóc–tay.
    let unrelated = with_rules(&[("torso", "arm.L")], "rule-unrelated");
    assert!(hair_conflicts(&unrelated) > 0);
    // Luật nêu đúng tóc trước tay/cánh tay phải: xung đột được hợp thức hóa.
    let sanctioned = with_rules(&[("head", "hand.R"), ("head", "arm.R")], "rule-hair");
    assert_eq!(hair_conflicts(&sanctioned), 0);
}

/// Màu áo tràn ra ngoài nét ở đầu ống tay (dữ liệu ống tay cũ: mảng tô khép bằng cạnh không nét,
/// lòng bàn tay hẹp không che): `FILL_EDGE_UNINKED` bắt ở cả hai tỷ lệ và hai cảnh. Dữ liệu sạch
/// (ống tay khép bằng nét ngoài, lòng bàn tay chạm đầu ống) không báo ở vùng tay/bàn tay.
#[test]
fn uninked_cuff_fill_is_caught_and_clean_cuff_is_not_flagged() {

    let uninked = |run: &Run| -> Vec<Issue> {
        run.results
            .iter()
            .flat_map(|r| r.issues.iter())
            .filter(|i| i.code == codes::FILL_EDGE_UNINKED)
            .cloned()
            .collect()
    };
    let on_arm = |i: &Issue| i.ids.iter().any(|x| x.starts_with("arm.") || x.starts_with("hand."));
    for p in [Proportions::ink_tall(), Proportions::chibi()] {
        let clean = render(
            &t02(&p, &ElbowOptions::default(), &ArtFaults::default(), &format!("cuff-ok-{}", p.name)),
            "elbow-3q",
            Some(&[0, 36, 47]),
            default_threads(),
        );
        let ink = clean.results.iter().find(|r| r.name == checks::INK_CONTINUITY).unwrap();
        let m = ink.metrics.iter().find(|m| m.name == "fill.uninkedRunW").expect("đo mép tô");
        assert!(m.samples == 3, "{m:?}");
        let arm: Vec<_> = uninked(&clean).into_iter().filter(|i| on_arm(i)).collect();
        assert!(arm.is_empty(), "{} {arm:#?}", p.name);
        let faults = ArtFaults {
            open_cuff: true,
            ..ArtFaults::default()
        };
        let bad = render(
            &t02(&p, &ElbowOptions::default(), &faults, &format!("cuff-bad-{}", p.name)),
            "elbow-3q",
            Some(&[0, 36, 47]),
            default_threads(),
        );
        let hits: Vec<_> = uninked(&bad).into_iter().filter(|i| on_arm(i)).collect();
        assert!(!hits.is_empty(), "{} đầu ống tay hở phải bị bắt", p.name);
        let i = &hits[0];
        assert_eq!(i.severity, studio_hybrid::issue::Severity::Review);
        assert!(i.ids.iter().any(|x| x == "arm.R"), "{:?}", i.ids);
        assert!(i.evidence[0].contains("runW="), "{:?}", i.evidence);
    }
}
