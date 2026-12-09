//! Đối chiếu phép chiếu của Rust với tham chiếu ĐỘC LẬP theo mô hình camera Blender (M0-C, cổng
//! M1 "đối chiếu Blender trong 1 px ở 1080p").
//!
//! Dữ liệu nằm ở `crates/studio-hybrid/fixtures/projection/`:
//!
//! - `<ca>.landmarks.json`: đầu ra `studio-hybrid/landmarks@1` của Rust cho fixture T03 (tall,
//!   chibi) ở 1920×1080, khung 0/36/47/48/74/95, qua ba camera: `s01.camera` và `s02.camera` của
//!   cảnh (trực giao, nhìn ngang) cộng camera sân khấu `q34.camera` (phối cảnh, ba phần tư, hơi từ
//!   trên) dựng trong test này.
//! - `<ca>.reference.json`: đầu ra của `tools/blender/reference_projection.py` (Python thuần, viết
//!   lại công thức camera Blender, chỉ đọc camera + mốc thế giới của tệp trên).
//!
//! Test dựng lại fixture từ đầu (ghi dự án, giải take, chiếu) và:
//!
//! 1. đòi mốc thế giới và camera hiện tại trùng tệp `landmarks.json` đã lưu (khác là fixture cũ);
//! 2. so pixel Rust hiện tại với pixel tham chiếu: tối đa phải ≤ 1 px, in tối đa/p95/khung tệ nhất;
//! 3. cài lỗi — đổi trục Y/Z, lật X (sai bên), lệch một khung, đọc quaternion sai thứ tự — và đòi
//!    sai lệch vượt ngưỡng.
//!
//! Sinh lại tệp: `STUDIO_REGEN_PROJECTION_FIXTURES=1 cargo test -p studio-mcp --test
//! blender_reference`, rồi chạy `python3 -I tools/blender/reference_projection.py` cho từng ca
//! (xem `docs/nghiem-thu/M1-blender.md`). Blender thật KHÔNG được chạy ở đây.
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use studio_hybrid::model::{
    CameraPose, HybridCamera, HybridShot, ImageSize, Interp, Projection, TransformKey,
};
use studio_hybrid::projection::{
    export_landmarks, project_frame, ProjectOptions, ShotFrame, DEFAULT_LANDMARK_FRAMES,
};
use studio_hybrid::solve::{solve_take_with, SolveOptions, TakeSolution};
use studio_hybrid::{Bundle, HybridStore, Quat, Transform, Vec3};
use studio_mcp::hybrid::{fixture, FixtureCase, FixtureRequest, FixtureVariant};

/// Ngưỡng của cổng M1: 1 px ở 1080p.
const THRESHOLD_PX: f64 = 1.0;
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
/// Sai lệch mốc thế giới cho phép giữa lần chạy hiện tại và tệp đã lưu (mét).
const WORLD_EPS_M: f64 = 1e-9;
const REGEN_ENV: &str = "STUDIO_REGEN_PROJECTION_FIXTURES";
const REFERENCE_SCHEMA: &str = "studio-hybrid/camera-landmarks@1";

/// (tên ca, người cao?)
const CASES: [(&str, bool); 2] = [("t03-tall", true), ("t03-chibi", false)];

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../studio-hybrid/fixtures/projection")
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("không đọc được {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{} không phải JSON: {e}", path.display()))
}

/// Camera sân khấu ba phần tư, hơi từ trên: phối cảnh, pixel vuông, tâm quang ở giữa ảnh
/// (shift = 0), tiêu cự 2000 px ở 1920 px ngang (37,5 mm với cảm biến 36 mm).
fn three_quarter_shot(range: studio_hybrid::TickRange) -> HybridShot {
    let eye = Vec3::new(3.0, -4.0, 2.2);
    let target = Vec3::new(0.0, 0.1, 0.8);
    let transform = Transform::look_at(eye, target, Vec3::new(0.0, 0.0, 1.0)).unwrap();
    HybridShot {
        id: "q34".into(),
        range,
        camera: HybridCamera {
            id: "q34.camera".into(),
            version: 1,
            image: ImageSize {
                width: WIDTH,
                height: HEIGHT,
            },
            projection: Projection::Perspective {
                fx: 2000.0,
                fy: 2000.0,
                cx: 960.0,
                cy: 540.0,
                near: 0.1,
                far: 30.0,
            },
            keys: vec![TransformKey {
                tick: range.start,
                transform,
                interp: Interp::Hold,
            }],
        },
        axis: None,
        look_at: None,
        layer_order: Vec::new(),
        exposure: Vec::new(),
        note: "Camera sân khấu Blender M0 (ba phần tư, hơi từ trên)".into(),
    }
}

struct Stage {
    bundle: Bundle,
    scene_id: String,
    take_index: usize,
    shots: Vec<HybridShot>,
    solution: TakeSolution,
}

impl Stage {
    /// Ghi fixture T03 sạch ra thư mục tạm, đọc lại qua kho, giải toàn take (khởi động từ đầu take
    /// như CLI) và chuẩn bị ba camera. Thư mục tạm riêng theo tên test để các test chạy song song
    /// không xóa dự án của nhau.
    fn build(name: &str, tall: bool) -> Stage {
        let test = std::thread::current()
            .name()
            .unwrap_or("main")
            .replace("::", "-");
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("blender-reference")
            .join(format!("{}-{test}", std::process::id()))
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let req = FixtureRequest {
            case: FixtureCase::T03,
            tall,
            variant: FixtureVariant::Clean,
            force: true,
        };
        fixture(&dir, &req).unwrap_or_else(|f| panic!("fixture {name}: {f:?}"));
        let (bundle, _) = HybridStore::new(&dir).load_bundle().unwrap();
        let scene = bundle.manifest.scenes[0].clone();
        let take = bundle.take_by_pin(&scene.take).unwrap();
        let take_index = bundle
            .takes
            .iter()
            .position(|t| std::ptr::eq(t, take))
            .unwrap();
        let options = SolveOptions {
            enforce_supports: true,
        };
        let solution =
            solve_take_with(&bundle.library, take, take.range, take.fps, options).unwrap();
        let mut shots = scene.shots.clone();
        shots.push(three_quarter_shot(take.range));
        Stage {
            scene_id: scene.scene_id.clone(),
            take_index,
            shots,
            solution,
            bundle,
        }
    }

    fn last_frame(&self) -> i64 {
        self.solution.frames.last().unwrap().frame
    }

    /// Chiếu khung `source` của lời giải qua mọi camera ở 1080p, ghi nhãn là khung `label`.
    fn views_at(&self, source: i64, label: i64) -> Vec<ShotFrame> {
        let take = &self.bundle.takes[self.take_index];
        let world = self.solution.frame(source).unwrap();
        let opts = ProjectOptions {
            image: Some(ImageSize {
                width: WIDTH,
                height: HEIGHT,
            }),
        };
        self.shots
            .iter()
            .map(|shot| {
                let mut v = project_frame(&self.bundle.library, take, world, shot, &opts).unwrap();
                v.frame = label;
                v
            })
            .collect()
    }

    fn views(&self, frames: &[i64]) -> Vec<ShotFrame> {
        frames.iter().flat_map(|f| self.views_at(*f, *f)).collect()
    }

    fn doc(&self, views: &[ShotFrame]) -> Value {
        export_landmarks(views, Some(&self.scene_id))
    }
}

// =============================================================================================
// So pixel

/// Kết quả so một tài liệu mốc của Rust với tài liệu pixel tham chiếu.
#[derive(Debug, Default)]
struct Diff {
    compared: usize,
    /// Rust chiếu được nhưng tham chiếu không có hoặc null (tính là trượt).
    missing: usize,
    /// Rust null (ngoài near/far) nhưng tham chiếu có pixel: không so được.
    rust_null: usize,
    failures: usize,
    max: f64,
    p95: f64,
    worst: Option<(i64, String, String)>,
    /// Sai lệch tối đa theo (khung, camera).
    per_view: BTreeMap<(i64, String), f64>,
}

impl Diff {
    fn passes(&self) -> bool {
        self.failures == 0 && self.compared > 0 && self.rust_null == 0
    }

    fn line(&self) -> String {
        format!(
            "so={} thiếu={} rustNull={} trượt={} max={:.3e} px p95={:.3e} px tệ nhất={:?}",
            self.compared,
            self.missing,
            self.rust_null,
            self.failures,
            self.max,
            self.p95,
            self.worst
        )
    }
}

fn pixel(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

/// Chỉ mục (khung, camera, phiên bản) → map pixel của tài liệu tham chiếu.
fn reference_index(reference: &Value) -> BTreeMap<(i64, String, u64), &Map<String, Value>> {
    let mut out = BTreeMap::new();
    for f in reference["frames"].as_array().unwrap() {
        let frame = f["frame"].as_i64().unwrap();
        for v in f["views"].as_array().unwrap() {
            let key = (
                frame,
                v["camera"].as_str().unwrap().to_string(),
                v["version"].as_u64().unwrap(),
            );
            out.insert(key, v["pixels"].as_object().unwrap());
        }
    }
    out
}

fn compare(rust: &Value, reference: &Value) -> Diff {
    let index = reference_index(reference);
    let mut diff = Diff::default();
    let mut errors = Vec::new();
    for f in rust["frames"].as_array().unwrap() {
        let frame = f["frame"].as_i64().unwrap();
        for v in f["views"].as_array().unwrap() {
            let camera = v["camera"].as_str().unwrap().to_string();
            let key = (frame, camera.clone(), v["version"].as_u64().unwrap());
            let theirs = index.get(&key);
            let entry = diff.per_view.entry((frame, camera.clone())).or_insert(0.0);
            for (name, px) in v["pixels"].as_object().unwrap() {
                let ref_px = theirs.and_then(|m| m.get(name)).and_then(pixel);
                let (Some(p), Some(q)) = (pixel(px), ref_px) else {
                    match (pixel(px), ref_px) {
                        (Some(_), None) => {
                            diff.missing += 1;
                            diff.failures += 1;
                            *entry = f64::INFINITY;
                        }
                        (None, Some(_)) => diff.rust_null += 1,
                        _ => {}
                    }
                    continue;
                };
                let err = (p[0] - q[0]).hypot(p[1] - q[1]);
                if err.is_nan() || err > THRESHOLD_PX {
                    diff.failures += 1;
                }
                if diff.worst.is_none() || err > diff.max {
                    diff.max = err;
                    diff.worst = Some((frame, camera.clone(), name.clone()));
                }
                *entry = entry.max(err);
                errors.push(err);
            }
        }
    }
    errors.sort_by(|a, b| a.total_cmp(b));
    diff.compared = errors.len();
    if !errors.is_empty() {
        diff.p95 = errors[((0.95 * errors.len() as f64).ceil() as usize).max(1) - 1];
    }
    if diff.missing > 0 {
        diff.max = f64::INFINITY;
    }
    diff
}

/// Chiếu lại mốc thế giới của `doc` qua camera của `views` sau khi biến đổi điểm bằng `point`
/// và quaternion camera bằng `rotation` (dùng để cài lỗi quy đổi).
fn reproject(
    doc: &Value,
    views: &[ShotFrame],
    point: impl Fn(Vec3) -> Vec3,
    rotation: impl Fn(Quat) -> Quat,
) -> Value {
    let poses: BTreeMap<(i64, String), CameraPose> = views
        .iter()
        .map(|v| {
            let mut transform = v.camera.transform;
            transform.rotation = rotation(transform.rotation);
            let pose = CameraPose {
                transform,
                projection: v.camera.projection.clone(),
                image: v.image.clone(),
            };
            ((v.frame, v.camera.id.clone()), pose)
        })
        .collect();
    let mut out = doc.clone();
    for f in out["frames"].as_array_mut().unwrap() {
        let frame = f["frame"].as_i64().unwrap();
        let world = f["world"].as_object().unwrap().clone();
        for v in f["views"].as_array_mut().unwrap() {
            let pose = &poses[&(frame, v["camera"].as_str().unwrap().to_string())];
            let mut pixels = Map::new();
            for (name, w) in &world {
                let a = w.as_array().unwrap();
                let p = Vec3::new(
                    a[0].as_f64().unwrap(),
                    a[1].as_f64().unwrap(),
                    a[2].as_f64().unwrap(),
                );
                let px = pose.project(point(p)).map(|q| q.px);
                pixels.insert(name.clone(), json!(px));
            }
            v["pixels"] = Value::Object(pixels);
        }
    }
    out
}

// =============================================================================================
// Kiểm tệp đã lưu

/// So hai giá trị JSON, số được phép lệch `WORLD_EPS_M` (serde_json không bật `float_roundtrip`
/// nên đọc lại số đã ghi có thể lệch 1 ULP).
fn close(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= WORLD_EPS_M
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| close(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| close(p, q)))
        }
        _ => a == b,
    }
}

/// Mốc thế giới và camera hiện tại phải trùng tệp đã lưu; nếu không, tệp tham chiếu đã cũ.
fn assert_matches_stored(name: &str, current: &Value, stored: &Value) {
    let hint = format!(
        "fixture {name} đã cũ: chạy {REGEN_ENV}=1 cargo test -p studio-mcp --test \
         blender_reference rồi chạy lại tools/blender/reference_projection.py"
    );
    assert_eq!(current["schema"], stored["schema"], "{hint}");
    assert_eq!(current["take"], stored["take"], "{hint}");
    assert!(close(&current["cameras"], &stored["cameras"]), "camera khác. {hint}");
    let (a, b) = (current["frames"].as_array().unwrap(), stored["frames"].as_array().unwrap());
    assert_eq!(a.len(), b.len(), "{hint}");
    for (fa, fb) in a.iter().zip(b) {
        assert_eq!(fa["frame"], fb["frame"], "{hint}");
        let (wa, wb) = (fa["world"].as_object().unwrap(), fb["world"].as_object().unwrap());
        assert_eq!(
            wa.keys().collect::<Vec<_>>(),
            wb.keys().collect::<Vec<_>>(),
            "tên mốc khác ở khung {}. {hint}",
            fa["frame"]
        );
        for (k, pa) in wa {
            let (pa, pb) = (pa.as_array().unwrap(), wb[k].as_array().unwrap());
            for i in 0..3 {
                let d = (pa[i].as_f64().unwrap() - pb[i].as_f64().unwrap()).abs();
                assert!(d <= WORLD_EPS_M, "mốc {k} khung {} lệch {d} m. {hint}", fa["frame"]);
            }
        }
        let (va, vb) = (fa["views"].as_array().unwrap(), fb["views"].as_array().unwrap());
        assert_eq!(va.len(), vb.len(), "{hint}");
        for (x, y) in va.iter().zip(vb) {
            for key in ["camera", "version", "shot", "position", "quaternionXyzw"] {
                assert!(close(&x[key], &y[key]), "khung {} trường {key}. {hint}", fa["frame"]);
            }
        }
    }
}

fn assert_reference_shape(name: &str, reference: &Value, stored: &Value) {
    assert_eq!(reference["schema"], REFERENCE_SCHEMA, "{name}");
    assert_eq!(reference["source"], "python-reference", "{name}");
    assert_eq!(reference["take"], stored["take"], "{name}");
    let frames = |d: &Value| -> Vec<i64> {
        d["frames"].as_array().unwrap().iter().map(|f| f["frame"].as_i64().unwrap()).collect()
    };
    assert_eq!(frames(reference), frames(stored), "{name}: khung của tham chiếu khác đầu vào");
    assert_eq!(frames(stored), DEFAULT_LANDMARK_FRAMES.to_vec(), "{name}");
    let kinds: Vec<&str> = reference["cameras"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"orthographic") && kinds.contains(&"perspective"), "{kinds:?}");
}

// =============================================================================================
// Test

#[test]
fn rust_landmarks_match_the_independent_blender_camera_reference_within_one_pixel() {
    let regen = std::env::var_os(REGEN_ENV).is_some();
    for (name, tall) in CASES {
        let stage = Stage::build(name, tall);
        let views = stage.views(&DEFAULT_LANDMARK_FRAMES);
        let current = stage.doc(&views);
        let input_path = fixtures_dir().join(format!("{name}.landmarks.json"));
        if regen {
            std::fs::create_dir_all(fixtures_dir()).unwrap();
            let text = serde_json::to_string_pretty(&current).unwrap() + "\n";
            std::fs::write(&input_path, text).unwrap();
            eprintln!(
                "{name}: đã ghi {}; chạy reference_projection.py để cập nhật tham chiếu",
                input_path.display()
            );
            continue;
        }
        let stored = read_json(&input_path);
        assert_matches_stored(name, &current, &stored);
        let reference = read_json(&fixtures_dir().join(format!("{name}.reference.json")));
        assert_reference_shape(name, &reference, &stored);

        let diff = compare(&current, &reference);
        println!("{name} Rust ↔ tham chiếu Python: {}", diff.line());
        for ((frame, camera), max) in &diff.per_view {
            println!("  khung {frame:>2} {camera:<11} max={max:.3e} px");
        }
        assert!(diff.passes(), "{name}: {}", diff.line());
        assert!(diff.max <= THRESHOLD_PX, "{name}: {}", diff.line());
        // Ba camera × sáu khung đều đã so.
        assert_eq!(diff.per_view.len(), 3 * DEFAULT_LANDMARK_FRAMES.len(), "{name}");
    }
}

#[test]
fn axis_swap_mirror_off_by_one_and_quaternion_order_faults_exceed_one_pixel() {
    if std::env::var_os(REGEN_ENV).is_some() {
        return;
    }
    for (name, tall) in CASES {
        let stage = Stage::build(name, tall);
        let views = stage.views(&DEFAULT_LANDMARK_FRAMES);
        let current = stage.doc(&views);
        let reference = read_json(&fixtures_dir().join(format!("{name}.reference.json")));
        assert!(compare(&current, &reference).passes(), "{name}: dữ liệu sạch phải đạt");

        // Sai trục: đổi Y và Z của thế giới (ví dụ quên rằng Blender cũng Z lên).
        let swap = reproject(&current, &views, |p| Vec3::new(p.x, p.z, p.y), |q| q);
        let d = compare(&swap, &reference);
        println!("{name} cài lỗi đổi Y/Z: {}", d.line());
        assert!(d.max > THRESHOLD_PX && d.failures > 0, "{name} Y/Z: {}", d.line());
        for ((frame, camera), max) in &d.per_view {
            assert!(*max > THRESHOLD_PX, "{name} Y/Z khung {frame} {camera}: {max}");
        }

        // Sai bên: lật X (gương trái/phải).
        let mirror = reproject(&current, &views, |p| Vec3::new(-p.x, p.y, p.z), |q| q);
        let d = compare(&mirror, &reference);
        println!("{name} cài lỗi lật X: {}", d.line());
        assert!(d.max > THRESHOLD_PX && d.failures > 0, "{name} lật X: {}", d.line());
        for ((frame, camera), max) in &d.per_view {
            assert!(*max > THRESHOLD_PX, "{name} lật X khung {frame} {camera}: {max}");
        }

        // Quaternion đọc nhầm thứ tự (xyzw coi như wxyz khi đặt rotation_quaternion).
        let order = reproject(&current, &views, |p| p, |q| Quat::new(q.w, q.x, q.y, q.z));
        let d = compare(&order, &reference);
        println!("{name} cài lỗi thứ tự quaternion: {}", d.line());
        assert!(d.failures > 0, "{name} quaternion: {}", d.line());

        // Lệch một khung: pose của khung f + 1 (khung cuối dùng f − 1) gắn nhãn f.
        let last = stage.last_frame();
        let mut shifted = Vec::new();
        for f in DEFAULT_LANDMARK_FRAMES {
            let source = if f < last { f + 1 } else { f - 1 };
            shifted.extend(stage.views_at(source, f));
        }
        let d = compare(&stage.doc(&shifted), &reference);
        println!("{name} cài lỗi lệch một khung: {}", d.line());
        assert!(d.max > THRESHOLD_PX && d.failures > 0, "{name} lệch khung: {}", d.line());
        for f in DEFAULT_LANDMARK_FRAMES {
            let source = if f < last { f + 1 } else { f - 1 };
            let seen = d
                .per_view
                .iter()
                .filter(|((g, _), _)| *g == f)
                .map(|(_, m)| *m)
                .fold(0.0_f64, f64::max);
            // Khung giữ pose (pose f ± 1 trùng pose f) thì lệch một khung không thể thấy trên
            // ảnh; mọi khung còn lại phải bị bắt.
            let still = still_pose(&stage, f, source);
            println!(
                "  khung {f:>2} (pose {source:>2}) max={seen:.3} px{}",
                if still { " — pose đứng yên, không quan sát được" } else { "" }
            );
            if !still {
                assert!(seen > THRESHOLD_PX, "{name}: lệch khung {f}→{source} chỉ {seen} px");
            }
        }
        // Khung 47 (khung cuối trước cú trao ở 48) phải bị bắt ở mọi ca.
        let at_cut = d
            .per_view
            .iter()
            .filter(|((g, _), _)| *g == 47)
            .map(|(_, m)| *m)
            .fold(0.0_f64, f64::max);
        assert!(at_cut > THRESHOLD_PX, "{name}: lệch khung tại 47 chỉ {at_cut} px");
    }
}

/// Hai khung có cùng mốc thế giới (sai khác ≤ `WORLD_EPS_M`).
fn still_pose(stage: &Stage, a: i64, b: i64) -> bool {
    let doc = |f: i64| stage.doc(&stage.views_at(f, f));
    let (da, db) = (doc(a), doc(b));
    let (wa, wb) = (&da["frames"][0]["world"], &db["frames"][0]["world"]);
    wa.as_object().unwrap().iter().all(|(k, p)| {
        let (p, q) = (p.as_array().unwrap(), wb[k].as_array().unwrap());
        (0..3).all(|i| (p[i].as_f64().unwrap() - q[i].as_f64().unwrap()).abs() <= WORLD_EPS_M)
    })
}

/// Hồi quy (lỗi đã sửa ở `projection::landmarks`): với `sensor_fit = 'HORIZONTAL'` Blender tính
/// shift theo bề NGANG W (`viewfac = W`). Bản cũ ghi `shiftX = (W/2 − cx)/max(W, H)`, làm ảnh dọc
/// có tâm quang lệch giữa lệch `(W/2 − cx)(1 − W/H)` px (37 px ở 1080×1920, cx = 600).
#[test]
fn portrait_perspective_shift_follows_the_blender_horizontal_fit() {
    let stage = Stage::build("t03-tall-portrait", true);
    let take = &stage.bundle.takes[stage.take_index];
    let mut shot = three_quarter_shot(take.range);
    shot.camera.image = ImageSize {
        width: 1080,
        height: 1920,
    };
    shot.camera.projection = Projection::Perspective {
        fx: 1500.0,
        fy: 1500.0,
        cx: 600.0,
        cy: 900.0,
        near: 0.1,
        far: 30.0,
    };
    let world = stage.solution.frame(36).unwrap();
    let view =
        project_frame(&stage.bundle.library, take, world, &shot, &ProjectOptions::default())
            .unwrap();
    let doc = export_landmarks(&[view], None);
    let p = &doc["cameras"][0]["perspective"];
    let (w, h) = (1080.0, 1920.0);
    // Tâm ảnh mà Blender dựng từ shift của tệp (fit HORIZONTAL: shift nhân W).
    let u0 = 0.5 * w - p["shiftX"].as_f64().unwrap() * w;
    let v0 = 0.5 * h + p["shiftY"].as_f64().unwrap() * w;
    let err = (u0 - 600.0).hypot(v0 - 900.0);
    println!("tâm quang Blender ({u0:.3}, {v0:.3}) so với (600, 900): lệch {err:.3} px");
    assert!(err <= 1e-9, "lệch {err} px");
}
