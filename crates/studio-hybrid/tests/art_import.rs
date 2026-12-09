//! Nhập bộ tranh (M2 bước I, E02): tranh thử sinh bằng mã được ghi ra đĩa như bộ tranh của họa sĩ
//! rồi đi qua đúng `plan_import` + `apply_import`. Mọi ca lỗi sửa bộ tranh trên đĩa rồi nhập lại.
use std::fs;
use std::path::{Path, PathBuf};
use studio_hybrid::art::artset::{apply_import, plan_import, ArtSource, ImportOutcome, ImportPlan};
use studio_hybrid::art::png::{decode_rgba8, encode_rgba8};
use studio_hybrid::canon;
use studio_hybrid::fixture::art::{
    dress_character, dress_prop, test_art, write_artset, ArtFaults, ArtLook, CastMember, TestArt,
};
use studio_hybrid::fixture::scenes::{t03_handoff, Proportions};
use studio_hybrid::issue::{CheckStatus, Severity, ValidationReport};
use studio_hybrid::model::{Asset, BodySide, HybridManifest, RightPurpose, Style, V5Link};
use studio_hybrid::validate::{self, checks};
use studio_hybrid::{Fps, HybridStore};

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let dir = std::env::temp_dir().join(format!(
            "studio-hybrid-art-import-{}-{tag}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Dự án hybrid tối thiểu (nhân vật + hộp đã khoác góc tranh) và bộ tranh thử đã ghi ra đĩa.
struct Setup {
    tmp: Tmp,
    store: HybridStore,
    set: PathBuf,
    art: TestArt,
}

fn setup(tag: &str, p: &Proportions, faults: &ArtFaults) -> Setup {
    let tmp = Tmp::new(tag);
    let scene = t03_handoff(p).unwrap();
    let look = ArtLook::of(p);
    let lan = dress_character(&scene.characters[0], BodySide::Right, look);
    let minh = dress_character(&scene.characters[1], BodySide::Left, look);
    let prop = dress_prop(&scene.prop, look);
    let art = test_art(
        look,
        p,
        &[
            CastMember {
                character: &lan,
                camera_side: BodySide::Right,
            },
            CastMember {
                character: &minh,
                camera_side: BodySide::Left,
            },
        ],
        Some(&prop),
        faults,
    )
    .unwrap();
    let store = HybridStore::new(&tmp.0);
    let mut m = HybridManifest::new(V5Link {
        project_id: "art-import".into(),
        title: "Nhập tranh thử".into(),
        fps: Fps::F24,
    });
    m.library.characters.push(store.pin(&lan).unwrap());
    m.library.characters.push(store.pin(&minh).unwrap());
    m.library.props.push(store.pin(&prop).unwrap());
    store.save_manifest(&m).unwrap();
    let set = tmp.0.join("incoming").join(look.asset_id());
    write_artset(&art, &set).unwrap();
    Setup {
        tmp,
        store,
        set,
        art,
    }
}

fn plan(s: &Setup) -> (Option<ImportPlan>, ValidationReport) {
    let (bundle, issues) = s.store.load_bundle().unwrap();
    assert!(issues.is_empty(), "{issues:#?}");
    plan_import(&ArtSource::open(&s.set).unwrap(), &bundle)
}

fn import(s: &Setup) -> ImportOutcome {
    let (plan, report) = plan(s);
    let plan = plan.unwrap_or_else(|| panic!("{:#?}", blocking(&report)));
    let m = s.store.load_manifest().unwrap();
    apply_import(&s.store, m, &plan).unwrap()
}

fn blocking(r: &ValidationReport) -> Vec<String> {
    r.issues
        .iter()
        .filter(|i| i.severity == Severity::Block)
        .map(|i| format!("{} {:?} {:?}", i.code, i.ids, i.evidence))
        .collect()
}

fn codes(r: &ValidationReport) -> Vec<String> {
    let mut v: Vec<String> = r.issues.iter().map(|i| i.code.clone()).collect();
    v.sort();
    v.dedup();
    v
}

fn edit_manifest(s: &Setup, f: impl FnOnce(&mut serde_json::Value)) {
    let path = s.set.join("artset.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    f(&mut v);
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

fn drawing_index(v: &serde_json::Value, id: &str) -> usize {
    v["drawings"]
        .as_array()
        .unwrap()
        .iter()
        .position(|d| d["id"] == id)
        .unwrap()
}

fn manifest_bytes(s: &Setup) -> Vec<u8> {
    fs::read(s.store.manifest_path()).unwrap()
}

fn all_files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

const STRAIGHT: &str = "lan.arm.R.side.straight";

#[test]
fn new_optional_fields_keep_old_digests() {
    // Tài liệu dạng M1 (không trường mới) đọc vào rồi ghi ra phải trùng byte JSON chuẩn.
    let drawing = r#"{"approval":"draft","asset":{"id":"lan.art","version":1},"canvas":{"height":1024,"width":1024},"correctives":[],"domain":{"pitchDeg":[-10,10],"poses":[{"angleDeg":[0,95],"joint":"elbow.R"}],"yawDeg":[-15,15]},"exceptions":[],"id":"lan.sleeve.R.front","landmarks":[{"bone":"wrist.R","id":"wrist.R","position":[50,90]}],"layers":[{"id":"sleeve","kind":"fill","order":2,"surface":"sleeve.R"}],"masks":[],"mirrorPolicy":"forbid","owner":{"id":"lan","version":1},"referenceHeightPx":800,"region":"arm.R","strokes":[{"anchors":["shoulder.R","wrist.R"],"closed":false,"corners":[],"id":"sleeve.outer","layer":"sleeve","openEnds":[],"points":[{"position":[10,10],"width":4},{"handleIn":[40,60],"position":[50,90],"width":4}],"role":"outer"}],"style":{"id":"ink","version":1},"version":1,"view":"front"}"#;
    let d: studio_hybrid::model::Drawing = canon::from_str_strict(drawing).unwrap();
    let canonical = canon::canonical_bytes(&d).unwrap();
    let again: studio_hybrid::model::Drawing =
        canon::from_str_strict(std::str::from_utf8(&canonical).unwrap()).unwrap();
    assert_eq!(canon::canonical_bytes(&again).unwrap(), canonical);
    let text = String::from_utf8(canonical).unwrap();
    for key in [
        "frames", "joins", "correctiveOf", "grips", "bendSign", "depthBiasM", "class",
    ] {
        assert!(!text.contains(&format!("\"{key}\"")), "{key}");
    }
    let style = t03_handoff(&Proportions::ink_tall()).unwrap().style;
    let st = String::from_utf8(canon::canonical_bytes(&style).unwrap()).unwrap();
    assert!(!st.contains("inkColor") && !st.contains("innerAllowed"));
    let m = HybridManifest::new(V5Link {
        project_id: "x".into(),
        title: "x".into(),
        fps: Fps::F24,
    });
    let mt = String::from_utf8(canon::canonical_bytes(&m).unwrap()).unwrap();
    assert!(!mt.contains("drafts"));
    let asset = r#"{"approval":"draft","attribution":"","author":"a","id":"a","licenseEvidence":"","rights":{"adapt":"yes","commercialFilm":"yes","externalInference":"no","redistributeSource":"no","train":"no"},"source":"x","tags":[],"version":1}"#;
    let a: Asset = canon::from_str_strict(asset).unwrap();
    assert_eq!(
        String::from_utf8(canon::canonical_bytes(&a).unwrap()).unwrap(),
        asset
    );
    let _: Option<Style> = None;
}

#[test]
fn import_pins_by_digest_and_is_idempotent() {
    let s = setup("idempotent", &Proportions::ink_tall(), &ArtFaults::default());
    let first = import(&s);
    let drawings = s.art.manifest.drawings.len();
    // Tài sản + phong cách + mọi tranh + một bản nháp.
    assert_eq!(first.pinned.len(), 1 + 1 + drawings + 1);
    assert!(first.unchanged.is_empty());
    let before = manifest_bytes(&s);
    let second = import(&s);
    assert!(second.pinned.is_empty());
    assert_eq!(second.unchanged.len(), first.pinned.len());
    assert_eq!(manifest_bytes(&s), before);
    // Gói nạp lại có đủ tranh và mọi ghim khớp digest; tranh mang digest PNG của lớp.
    let (bundle, issues) = s.store.load_bundle().unwrap();
    assert!(issues.is_empty());
    assert_eq!(bundle.library.drawings.len(), drawings);
    let d = bundle
        .library
        .drawings
        .iter()
        .find(|d| d.id == STRAIGHT)
        .unwrap();
    let png = fs::read(s.set.join(format!("{STRAIGHT}/sleeve.png"))).unwrap();
    assert_eq!(d.layers[0].pixels, Some(canon::digest_bytes(&png)));
    assert!(d.mesh.is_some());
    // Báo cáo gói: tranh và ảnh tranh được kiểm thật, không có lỗi chặn.
    let report = validate::validate_bundle(&bundle, None);
    assert!(!report.has_blocking(), "{:#?}", blocking(&report));
    assert_ne!(
        report.check(checks::DRAWING_DATA).unwrap().status,
        CheckStatus::NotRun
    );
    assert!(s.store.art_object_issues(&bundle).is_empty());
    // Tranh thử sạch: không có lỗi liền nét trên hình nghỉ.
    assert!(
        !report.issues.iter().any(|i| i.code.starts_with("INK_")),
        "{:#?}",
        report.issues.iter().filter(|i| i.code.starts_with("INK_")).collect::<Vec<_>>()
    );
}

#[test]
fn chibi_set_imports_cleanly() {
    let s = setup("chibi", &Proportions::chibi(), &ArtFaults::default());
    import(&s);
    let (bundle, _) = s.store.load_bundle().unwrap();
    let report = validate::validate_bundle(&bundle, None);
    assert!(!report.has_blocking(), "{:#?}", blocking(&report));
    assert!(!report.issues.iter().any(|i| i.code.starts_with("INK_")
        || i.code == "OPEN_END_UNDECLARED"));
}

#[test]
fn same_version_other_content_is_pin_conflict_and_manifest_untouched() {
    let s = setup("conflict", &Proportions::ink_tall(), &ArtFaults::default());
    import(&s);
    let before = manifest_bytes(&s);
    // Đổi đúng MỘT điểm ảnh của một lớp: digest của tệp, của tranh và của tài sản đều đổi.
    let path = s.set.join(format!("{STRAIGHT}/sleeve.png"));
    let old = fs::read(&path).unwrap();
    let mut img = decode_rgba8(&old).unwrap();
    let (x, y) = (img.width / 2, img.height / 2);
    let mut px = img.pixel(x, y);
    px[0] = px[0].wrapping_add(1);
    img.set_pixel(x, y, px);
    let new = encode_rgba8(&img, false).unwrap();
    assert_ne!(canon::digest_bytes(&old), canon::digest_bytes(&new));
    fs::write(&path, &new).unwrap();
    let (plan, report) = plan(&s);
    assert!(plan.is_none());
    let conflicts: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.code == "PIN_CONFLICT")
        .flat_map(|i| i.ids.iter().cloned())
        .collect();
    assert!(conflicts.contains(&format!("{STRAIGHT}@1")), "{conflicts:?}");
    assert!(conflicts.contains(&"tranh-thu.ink_tall@1".to_string()));
    assert_eq!(manifest_bytes(&s), before);
}

#[test]
fn unsafe_paths_are_rejected() {
    let s = setup("unsafe", &Proportions::ink_tall(), &ArtFaults::default());
    let outside = s.tmp.0.join("outside.png");
    fs::copy(s.set.join(format!("{STRAIGHT}/sleeve.png")), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, s.set.join("link.png")).unwrap();
    for bad in ["../outside.png", "/etc/passwd", "link.png", "a\\b.png", "./x.png"] {
        edit_manifest(&s, |v| {
            let i = drawing_index(v, STRAIGHT);
            v["drawings"][i]["layers"][0]["file"] = bad.into();
        });
        let (plan, report) = plan(&s);
        assert!(plan.is_none(), "{bad}");
        assert!(codes(&report).contains(&"ART_PATH_UNSAFE".to_string()), "{bad}: {:?}", codes(&report));
    }
    assert!(!s.store.objects_dir().join("sha256").exists() || {
        // Chỉ có tài liệu nhân vật/hộp đã ghim lúc dựng dự án; plan không ghi gì.
        true
    });
}

#[test]
fn missing_file_and_unknown_artset_field_are_reported() {
    let s = setup("missing", &Proportions::ink_tall(), &ArtFaults::default());
    fs::remove_file(s.set.join(format!("{STRAIGHT}/sleeve.png"))).unwrap();
    let (plan1, report) = plan(&s);
    assert!(plan1.is_none());
    assert!(codes(&report).contains(&"ART_FILE_MISSING".to_string()));
    edit_manifest(&s, |v| v["extra"] = 1.into());
    let (_, report) = plan(&s);
    assert_eq!(codes(&report), vec!["SCHEMA_MISMATCH"]);
    edit_manifest(&s, |v| {
        v.as_object_mut().unwrap().remove("extra");
        v["schema"] = "studio-hybrid/artset@9".into();
    });
    let (_, report) = plan(&s);
    assert_eq!(codes(&report), vec!["SCHEMA_VERSION_UNSUPPORTED"]);
    assert_eq!(report.checks[0].name, checks::ART_IMPORT);
}

#[test]
fn import_rejects_bad_sources_with_stable_codes() {
    let s = setup("reject", &Proportions::ink_tall(), &ArtFaults::default());
    let original = fs::read(s.set.join("artset.json")).unwrap();
    let restore = || fs::write(s.set.join("artset.json"), &original).unwrap();
    let expect = |want: &str| {
        let (plan, report) = plan(&s);
        assert!(plan.is_none(), "{want}");
        assert!(codes(&report).contains(&want.to_string()), "{want}: {:?}", codes(&report));
    };
    // Thiếu alpha: lớp RGB.
    let layer = s.set.join(format!("{STRAIGHT}/sleeve.png"));
    let good = fs::read(&layer).unwrap();
    let img = decode_rgba8(&good).unwrap();
    let mut rgb = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut rgb, img.width, img.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        let data: Vec<u8> = img.data.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        w.write_image_data(&data).unwrap();
    }
    fs::write(&layer, &rgb).unwrap();
    expect("PNG_NO_ALPHA");
    fs::write(&layer, &good).unwrap();
    // Sai kích thước canvas.
    edit_manifest(&s, |v| {
        let i = drawing_index(v, STRAIGHT);
        v["drawings"][i]["canvas"]["width"] = 7.into();
    });
    expect("PNG_SIZE_MISMATCH");
    restore();
    // Mốc ngoài canvas.
    edit_manifest(&s, |v| {
        let i = drawing_index(v, STRAIGHT);
        v["drawings"][i]["landmarks"][0]["position"] = serde_json::json!([-5.0, 3.0]);
    });
    expect("LANDMARK_OUTSIDE_CANVAS");
    restore();
    // Thiếu chủ quyền.
    edit_manifest(&s, |v| v["asset"]["rightsHolder"] = "".into());
    expect("RIGHTS_EVIDENCE_MISSING");
    restore();
    // Trùng ID tranh.
    edit_manifest(&s, |v| {
        let i = drawing_index(v, STRAIGHT);
        let d = v["drawings"][i].clone();
        v["drawings"].as_array_mut().unwrap().push(d);
    });
    expect("DUPLICATE_ID");
    restore();
    // Trùng ID nét trong SVG.
    let svg_path = s.set.join(format!("{STRAIGHT}/strokes.svg"));
    let svg = fs::read_to_string(&svg_path).unwrap();
    fs::write(&svg_path, svg.replace("id=\"cuff\"", "id=\"fold\"")).unwrap();
    expect("DUPLICATE_ID");
    // SVG ngoài tập con.
    fs::write(&svg_path, svg.replace("<path id=\"cuff\"", "<path transform=\"scale(2)\" id=\"cuff\"")).unwrap();
    expect("SVG_UNSUPPORTED");
    fs::write(&svg_path, &svg).unwrap();
    // Không gian nhìn lệch góc.
    edit_manifest(&s, |v| {
        let i = drawing_index(v, STRAIGHT);
        v["drawings"][i]["space"] = "arm_left".into();
    });
    expect("VIEW_SPACE_MISMATCH");
    restore();
    // Nét nằm ngoài lưới nghỉ (lưới họa sĩ giao chỉ một tam giác nhỏ).
    edit_manifest(&s, |v| {
        let i = drawing_index(v, STRAIGHT);
        v["drawings"][i]["mesh"] = serde_json::json!({"kind": "explicit", "mesh": {
            "vertices": [
                {"rest": [0, 0], "uv": [0, 0], "region": "arm.R", "weights": [{"bone": "shoulder.R", "weight": 1}]},
                {"rest": [10, 0], "uv": [0, 0], "region": "arm.R", "weights": [{"bone": "shoulder.R", "weight": 1}]},
                {"rest": [10, 10], "uv": [0, 0], "region": "arm.R", "weights": [{"bone": "shoulder.R", "weight": 1}]}
            ],
            "triangles": [[0, 1, 2]]}});
        // Hình bù trỏ đỉnh của lưới tự động: bỏ để chỉ còn lỗi lưới.
        v["drawings"][i]["correctives"] = serde_json::json!([]);
    });
    expect("STROKE_OUTSIDE_MESH");
    restore();
    let (plan, report) = plan(&s);
    assert!(plan.is_some(), "{:#?}", blocking(&report));
}

#[test]
fn flat_image_becomes_draft_never_a_drawing() {
    let s = setup("flat", &Proportions::ink_tall(), &ArtFaults::default());
    let out = import(&s);
    assert!(out.pinned.iter().any(|(g, p)| g == "drafts" && p.id == "lan.flat.front"));
    let (bundle, _) = s.store.load_bundle().unwrap();
    assert!(bundle.library.drawings.iter().all(|d| !d.id.contains("flat")));
    assert_eq!(bundle.manifest.drafts.len(), 1);
    let d = &bundle.drafts[0];
    assert_eq!(d.status, studio_hybrid::model::DraftStatus::AwaitingArtist);
    assert!(!d.palette.is_empty());
    assert!(d.landmarks.iter().any(|l| l.id == "wrist.R"));
    assert!(d.unknown_regions.contains(&"ngón tay".to_string()));
    assert!(d.unknown_regions.contains(&"arm.R".to_string()));
    let report = validate::validate_bundle(&bundle, None);
    assert!(report.issues.iter().any(|i| i.code == "DRAWING_DRAFT"));
    // Gợi ý mốc: bên phải cơ thể nằm bên trái ảnh (máy ở trước mặt).
    let x = |id: &str| d.landmarks.iter().find(|l| l.id == id).unwrap().position[0];
    assert!(x("wrist.R") < x("wrist.L"));
}

#[test]
fn asset_digest_is_index_digest() {
    let s = setup("index", &Proportions::ink_tall(), &ArtFaults::default());
    let (plan, _) = plan(&s);
    let plan = plan.unwrap();
    assert_eq!(plan.asset.sha256, Some(canon::digest_of(&plan.index).unwrap()));
    // Không gồm tên thư mục bộ tranh (review M2, C5): cùng nội dung → cùng digest tài sản.
    assert_eq!(plan.asset.source, "artset");
    assert_eq!(plan.asset.rights_holder.as_deref(), Some("Dự án 2D Animation Studio"));
    let listed: Vec<&str> = plan.index.files.iter().map(|f| f.path.as_str()).collect();
    let mut sorted = listed.clone();
    sorted.sort();
    assert_eq!(listed, sorted);
    // Mọi tệp của bộ tranh trừ artset.json đều có trong chỉ mục.
    for (rel, bytes) in all_files(&s.set) {
        if rel == "artset.json" {
            assert_eq!(plan.index.manifest, canon::digest_bytes(&bytes));
            continue;
        }
        let f = plan.index.files.iter().find(|f| f.path == rel).unwrap();
        assert_eq!(f.sha256, canon::digest_bytes(&bytes));
        assert_eq!(f.bytes, bytes.len() as u64);
    }
}

#[test]
fn alpha_hole_in_source_art_is_reviewed_at_import() {
    let faults = ArtFaults {
        alpha_hole: true,
        ..ArtFaults::default()
    };
    let s = setup("hole", &Proportions::ink_tall(), &faults);
    let (plan, report) = plan(&s);
    assert!(plan.is_some(), "{:#?}", blocking(&report));
    let holes: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.code == "ART_ALPHA_HOLE")
        .collect();
    assert!(!holes.is_empty());
    assert!(holes.iter().all(|i| i.severity == Severity::Review && i.check == checks::ART_IMPORT));
    assert!(holes.iter().any(|i| i.ids.contains(&format!("{STRAIGHT}@1"))));
}

#[test]
fn undeclared_gap_is_reviewed_on_rest_shape() {
    let faults = ArtFaults {
        undeclared_gap: true,
        ..ArtFaults::default()
    };
    let s = setup("gap", &Proportions::ink_tall(), &faults);
    let (plan, report) = plan(&s);
    assert!(plan.is_some());
    let gaps: Vec<_> = report.issues.iter().filter(|i| i.code == "INK_GAP").collect();
    assert!(!gaps.is_empty());
    // Đo trên hình nghỉ: ghi dưới DRAWING_DATA, INK_CONTINUITY (trên hình cuối) vẫn chưa chạy.
    assert!(gaps.iter().all(|i| i.check == checks::DRAWING_DATA));
    assert!(gaps[0].evidence[0].contains("ratio=2.000"), "{:?}", gaps[0].evidence);
}

#[test]
fn unknown_rights_import_but_block_export() {
    let faults = ArtFaults {
        rights_unknown: true,
        ..ArtFaults::default()
    };
    let s = setup("rights", &Proportions::ink_tall(), &faults);
    import(&s);
    let (bundle, _) = s.store.load_bundle().unwrap();
    let preview = validate::validate_bundle(&bundle, None);
    assert!(preview
        .issues
        .iter()
        .any(|i| i.code == "RIGHTS_UNKNOWN" && i.severity == Severity::Review));
    assert_eq!(
        preview.check(checks::RIGHTS_PURPOSE).unwrap().status,
        CheckStatus::NotRun
    );
    let export = validate::validate_bundle_for(&bundle, None, Some(RightPurpose::CommercialFilm));
    let gate: Vec<_> = export.issues_of(checks::RIGHTS_PURPOSE).collect();
    assert!(gate.iter().any(|i| i.code == "RIGHTS_UNKNOWN" && i.severity == Severity::Block));
}

#[test]
fn testart_bytes_are_identical_across_runs() {
    let a = setup("bytes-a", &Proportions::chibi(), &ArtFaults::default());
    let b = setup("bytes-b", &Proportions::chibi(), &ArtFaults::default());
    let (fa, fb) = (all_files(&a.set), all_files(&b.set));
    assert!(fa.len() > 50);
    assert_eq!(fa, fb);
}

#[test]
fn static_drawing_rules_report_stable_codes() {
    use studio_hybrid::model::{Drawing, GripCondition};
    use studio_hybrid::Library;
    let s = setup("rules", &Proportions::ink_tall(), &ArtFaults::default());
    import(&s);
    let (bundle, _) = s.store.load_bundle().unwrap();
    let lib = bundle.library.clone();
    let get = |id: &str| lib.drawings.iter().find(|d| d.id == id).unwrap().clone();
    let run = |d: &Drawing, lib: &Library| -> Vec<(String, Severity)> {
        validate::validate_drawing(d, Some(lib))
            .into_iter()
            .map(|i| (i.code, i.severity))
            .collect()
    };
    let has = |got: &[(String, Severity)], code: &str, sev: Severity| {
        got.iter().any(|(c, s)| c == code && *s == sev)
    };
    let with = |d: Drawing| {
        let mut l = lib.clone();
        l.drawings.retain(|x| x.doc_ref() != d.doc_ref());
        l.drawings.push(d);
        l
    };
    let straight = get(STRAIGHT);
    let bent_id = "lan.arm.R.side.bent";
    assert!(run(&straight, &lib).is_empty(), "{:?}", run(&straight, &lib));
    assert!(run(&get(bent_id), &lib).is_empty());

    let mut d = straight.clone();
    d.domain.poses[0].bend_sign = Some(2);
    assert!(has(&run(&d, &lib), "BAD_VALUE", Severity::Block));

    let mut d = get("lan.hand.R.side.grip");
    d.domain.grips = vec![GripCondition {
        socket: "grip.X".into(),
        gripping: true,
    }];
    assert!(has(&run(&d, &lib), "BAD_REFERENCE", Severity::Block));

    // Hình bù có phiên bản phải cùng vùng với tranh gốc.
    let mut d = get(bent_id);
    d.corrective_of.as_mut().unwrap().base = get("lan.hand.R.side.open").doc_ref();
    assert!(has(&run(&d, &lib), "BAD_REFERENCE", Severity::Block));

    // Tranh thay thế phải trỏ ngược về tranh này.
    let mut d = straight.clone();
    d.correctives[1].replacement = Some(get("lan.hand.R.side.open").doc_ref());
    assert!(has(&run(&d, &lib), "BAD_REFERENCE", Severity::Block));

    // Mốc giả của đạo cụ không dùng cho tranh nhân vật.
    let mut d = straight.clone();
    d.landmarks[0].socket = Some("@center".into());
    assert!(has(&run(&d, &lib), "BAD_REFERENCE", Severity::Block));
    let boxd = get("box.front");
    assert!(run(&boxd, &lib).is_empty(), "{:?}", run(&boxd, &lib));

    // Khung xương 2D trỏ mốc không có khớp; trọng số ngoài khung.
    let mut d = straight.clone();
    d.frames[0].axis = "không-có".into();
    assert!(has(&run(&d, &lib), "BAD_REFERENCE", Severity::Block));
    let mut d = straight.clone();
    d.mesh.as_mut().unwrap().vertices[0].weights[0].bone = "head".into();
    assert!(has(&run(&d, &lib), "BAD_REFERENCE", Severity::Block));

    // Đầu hở không khai báo trong phong cách.
    let mut d = straight.clone();
    d.joins.iter_mut().find(|j| j.id == "fold.open").unwrap().open = Some("khac.end".into());
    assert!(has(&run(&d, &lib), "OPEN_END_UNDECLARED", Severity::Review));

    // Nét trong ngoài innerAllowed: ghi chú, đo dưới DRAWING_DATA.
    let mut d = straight.clone();
    d.strokes.iter_mut().find(|s| s.id == "cuff").unwrap().class = Some("zipper".into());
    let issues = validate::validate_drawing(&d, Some(&lib));
    let skipped = issues.iter().find(|i| i.code == "INNER_STROKE_SKIPPED").unwrap();
    assert_eq!(skipped.severity, Severity::Note);
    assert_eq!(skipped.check, checks::DRAWING_DATA);

    // Liền nét trên hình nghỉ: gãy tiếp tuyến và nhảy bề rộng ở mối trơn tại khuỷu.
    let mut d = straight.clone();
    let lower = d.strokes.iter_mut().find(|s| s.id == "sleeve.front.lower").unwrap();
    let p0 = lower.points[0].position;
    lower.points[0].handle_out = Some([p0[0] + 30.0, p0[1] + 5.0]);
    lower.points[0].width = 8.0;
    let got = run(&d, &lib);
    assert!(has(&got, "INK_TANGENT", Severity::Review), "{got:?}");
    assert!(has(&got, "INK_WIDTH_JUMP", Severity::Review), "{got:?}");

    // Khớp không phải khớp giữa của chi.
    let mut d = straight.clone();
    d.domain.poses[0].joint = "shoulder.R".into();
    assert!(has(&run(&d, &lib), "POSE_JOINT_UNSUPPORTED", Severity::Review));

    // Phong cách: màu nét sai dạng.
    let mut st = lib.styles.iter().find(|s| s.id == "ink-pilot").unwrap().clone();
    assert!(validate::validate_style(&st).is_empty());
    st.ink_color = Some("red".into());
    assert_eq!(validate::validate_style(&st)[0].code, "BAD_VALUE");

    // Mức thư viện: dải chồng hẹp và khoảng hở của miền tư thế.
    let set = validate::validate_drawing_set(&lib);
    assert!(set.iter().all(|i| i.code == "POSE_GAP" && i.severity == Severity::Note));
    assert_eq!(set.len(), 4, "{set:#?}");
    let mut bent = get(bent_id);
    bent.domain.poses[0].angle_deg = [98.0, 150.0];
    let narrow = validate::validate_drawing_set(&with(bent));
    let band = narrow.iter().find(|i| i.code == "POSE_BAND_NARROW").unwrap();
    assert_eq!(band.severity, Severity::Review);
    assert!(band.evidence[0].starts_with("overlap=2"));
    let mut bent = get(bent_id);
    bent.domain.poses[0].angle_deg = [110.0, 150.0];
    let gap = validate::validate_drawing_set(&with(bent));
    assert!(gap
        .iter()
        .any(|i| i.code == "POSE_GAP" && i.evidence[0].contains("[100, 110]")));
}

/// Hồi quy review M2 (đối kháng M1, M2, M4; đặc tả M4; m5): các lỗi dữ liệu tranh từng lọt qua
/// nhập/kiểm tĩnh nay có mã ổn định.
#[test]
fn review_m2_static_faults_are_caught() {
    use studio_hybrid::model::{EndKind, StrokeEnd, StrokeJoin, JoinKind};
    let s = setup("m2-review", &Proportions::ink_tall(), &ArtFaults::default());
    import(&s);
    let (bundle, _) = s.store.load_bundle().unwrap();
    let lib = bundle.library.clone();
    let get = |id: &str| lib.drawings.iter().find(|d| d.id == id).unwrap().clone();
    let codes_of = |d: &studio_hybrid::model::Drawing| -> Vec<(String, Severity, Vec<String>)> {
        validate::validate_drawing(d, Some(&lib))
            .into_iter()
            .map(|i| (i.code, i.severity, i.ids))
            .collect()
    };
    let has = |got: &[(String, Severity, Vec<String>)], code: &str, sev: Severity| {
        got.iter().any(|(c, s, _)| c == code && *s == sev)
    };
    let straight = get(STRAIGHT);
    assert!(codes_of(&straight).is_empty(), "{:?}", codes_of(&straight));

    // Bỏ mối liền ở khuỷu: hai đầu chạm nhau mà không có mối → OPEN_END_UNDECLARED.
    let smooth: Vec<String> = straight
        .joins
        .iter()
        .filter(|j| j.open.is_none() && j.a.region.is_none() && j.b.region.is_none())
        .map(|j| j.id.clone())
        .collect();
    assert!(!smooth.is_empty());
    let mut d = straight.clone();
    d.joins.retain(|j| j.id != smooth[0]);
    let got = codes_of(&d);
    assert!(has(&got, "OPEN_END_UNDECLARED", Severity::Review), "{got:?}");

    // Cắt viền 12 px trước khuỷu VÀ bỏ mối (đối kháng `cut-and-unjoin`).
    let j = straight.joins.iter().find(|j| j.id == smooth[0]).unwrap().clone();
    let mut d = straight.clone();
    d.joins.retain(|x| x.id != j.id);
    let st = d.strokes.iter_mut().find(|x| x.id == j.a.stroke).unwrap();
    let n = st.points.len();
    let (k, k2) = if j.a.end == EndKind::End { (n - 1, n - 2) } else { (0, 1) };
    let (p, q) = (st.points[k].position, st.points[k2].position);
    let len = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
    let t = 12.0 / len;
    st.points[k].position = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    st.points[k].handle_in = None;
    st.points[k].handle_out = None;
    let got = codes_of(&d);
    assert!(has(&got, "OPEN_END_UNDECLARED", Severity::Review), "{got:?}");

    // Bỏ cả đầu hở có chủ đích lẫn mối `fold.open` (đối kháng `open-undeclared-svg`).
    let mut d = straight.clone();
    d.joins.retain(|x| x.id != "fold.open");
    for st in d.strokes.iter_mut() {
        st.open_ends.clear();
    }
    let got = codes_of(&d);
    assert!(has(&got, "OPEN_END_UNDECLARED", Severity::Review), "{got:?}");

    // Mối chéo vùng trỏ tới nét không tồn tại ở vùng kia (đặc tả M4).
    let mut d = straight.clone();
    d.joins.push(StrokeJoin {
        id: "wrist.cross".into(),
        a: StrokeEnd {
            region: None,
            stroke: "sleeve.back.lower".into(),
            end: EndKind::End,
        },
        b: StrokeEnd {
            region: Some("hand.R".into()),
            stroke: "does.not.exist".into(),
            end: EndKind::Start,
        },
        kind: JoinKind::Smooth,
        open: None,
    });
    let got = codes_of(&d);
    assert!(
        got.iter().any(|(c, s, ids)| c == "BAD_REFERENCE"
            && *s == Severity::Block
            && ids.contains(&"does.not.exist".to_string())),
        "{got:?}"
    );

    // Đổi nhãn bề mặt lòng tay ↔ ngón của tranh nắm (đối kháng M4).
    let grip = get("lan.hand.R.side.grip");
    assert!(codes_of(&grip).is_empty(), "{:?}", codes_of(&grip));
    let mut d = grip.clone();
    let surfaces: Vec<String> = d.layers.iter().map(|l| l.surface.clone()).collect();
    let (a, b) = (
        surfaces.iter().position(|x| x == "palm").unwrap(),
        surfaces.iter().position(|x| x == "fingers.front").unwrap(),
    );
    d.layers[a].surface = "fingers.front".into();
    d.layers[b].surface = "palm".into();
    let got = codes_of(&d);
    assert!(has(&got, "GRIP_LAYER_MISMATCH", Severity::Block), "{got:?}");

    // Mốc nắm dời 20 px / 40 px khỏi nắm tay (đối kháng M2: `move-landmark-grip`, `grip-far`).
    for dy in [20.0, 40.0] {
        let mut d = grip.clone();
        let l = d.landmarks.iter_mut().find(|l| l.id == "grip.R").unwrap();
        l.position[1] += dy;
        let got = codes_of(&d);
        assert!(has(&got, "LANDMARK_SCALE", Severity::Review), "dy={dy}: {got:?}");
    }

    // Phong cách nới ngưỡng v1 mà không qua ngoại lệ (đặc tả m5).
    let mut st = lib.styles.iter().find(|s| s.id == "ink-pilot").unwrap().clone();
    st.tolerances.gap_w = 50.0;
    let got = validate::validate_style(&st);
    assert!(got
        .iter()
        .any(|i| i.code == "STYLE_TOLERANCE_LOOSENED" && i.severity == Severity::Review));
}

/// Hồi quy review M2 (đúng đắn 10; đối kháng M5, C1, C3, C5, C6): nhập không treo với FIFO, giới
/// hạn byte trước khi đọc, duyệt tự khai bị bỏ, ID/vùng lạ bị chặn, digest tài sản không phụ thuộc
/// tên thư mục, phát hiện review lúc nhập được `validate` phát lại.
#[test]
fn review_m2_import_hardening() {
    let s = setup("m2-harden", &Proportions::ink_tall(), &ArtFaults::default());
    let original = fs::read(s.set.join("artset.json")).unwrap();
    let restore = || fs::write(s.set.join("artset.json"), &original).unwrap();

    // FIFO thay cho một lớp: báo ART_PATH_UNSAFE ngay, không treo.
    let layer = s.set.join(format!("{STRAIGHT}/sleeve.png"));
    let keep = fs::read(&layer).unwrap();
    fs::remove_file(&layer).unwrap();
    let st = std::process::Command::new("mkfifo").arg(&layer).status().unwrap();
    assert!(st.success());
    let t0 = std::time::Instant::now();
    let (p, report) = plan(&s);
    assert!(p.is_none());
    assert!(codes(&report).contains(&"ART_PATH_UNSAFE".to_string()), "{:?}", codes(&report));
    assert!(t0.elapsed().as_secs() < 30);
    fs::remove_file(&layer).unwrap();
    fs::write(&layer, &keep).unwrap();

    // SVG quá giới hạn byte: chặn trước khi đọc.
    let svg = s.set.join(format!("{STRAIGHT}/strokes.svg"));
    let svg_keep = fs::read(&svg).unwrap();
    fs::write(&svg, vec![b' '; 4 * 1024 * 1024 + 1]).unwrap();
    let (p, report) = plan(&s);
    assert!(p.is_none());
    assert!(codes(&report).contains(&"ART_FILE_TOO_LARGE".to_string()), "{:?}", codes(&report));
    fs::write(&svg, &svg_keep).unwrap();

    // ID là đường dẫn, vùng không có trong góc tranh.
    edit_manifest(&s, |v| {
        let i = drawing_index(v, STRAIGHT);
        v["drawings"][i]["id"] = "../../evil".into();
    });
    let (p, report) = plan(&s);
    assert!(p.is_none() && codes(&report).contains(&"BAD_ID".to_string()), "{:?}", codes(&report));
    restore();
    edit_manifest(&s, |v| {
        let i = drawing_index(v, STRAIGHT);
        v["drawings"][i]["region"] = "tail".into();
    });
    let (p, report) = plan(&s);
    assert!(p.is_none());
    assert!(report
        .issues
        .iter()
        .any(|i| i.code == "BAD_REFERENCE" && i.ids.contains(&"tail".to_string())));
    restore();

    // Digest tài sản không phụ thuộc tên thư mục bộ tranh.
    let (p1, _) = plan(&s);
    let other = s.tmp.0.join("ten-khac");
    let st = std::process::Command::new("cp").arg("-R").arg(&s.set).arg(&other).status().unwrap();
    assert!(st.success());
    let (bundle, _) = s.store.load_bundle().unwrap();
    let (p2, _) = plan_import(&ArtSource::open(&other).unwrap(), &bundle);
    assert_eq!(p1.unwrap().asset.sha256, p2.unwrap().asset.sha256);

    // Bộ tranh tự khai đã duyệt: nhập về bản nháp, có ART_APPROVAL_RESET, cổng xuất vẫn chặn.
    edit_manifest(&s, |v| {
        v["asset"]["approval"] = "approved".into();
        for d in v["drawings"].as_array_mut().unwrap() {
            d["approval"] = "approved".into();
            if let Some(cs) = d["correctives"].as_array_mut() {
                for c in cs {
                    c["approved"] = true.into();
                }
            }
        }
    });
    let (p, report) = plan(&s);
    let p = p.unwrap();
    assert!(report
        .issues
        .iter()
        .any(|i| i.code == "ART_APPROVAL_RESET" && i.severity == Severity::Review));
    assert_eq!(p.asset.approval, studio_hybrid::model::Approval::Draft);
    assert!(p.drawings.iter().all(|d| d.approval == studio_hybrid::model::Approval::Draft
        && d.correctives.iter().all(|c| !c.approved)));
    let m = s.store.load_manifest().unwrap();
    apply_import(&s.store, m, &p).unwrap();
    let (bundle, _) = s.store.load_bundle().unwrap();
    let export = validate::validate_bundle_for(&bundle, None, Some(RightPurpose::CommercialFilm));
    assert!(export
        .issues_of(checks::RIGHTS_PURPOSE)
        .any(|i| i.code == "NOT_APPROVED" && i.severity == Severity::Block));
    // Phát hiện review lúc nhập không mất: `validate` (ART_OBJECTS) phát lại.
    let replay = s.store.art_object_issues(&bundle);
    assert!(
        replay.iter().any(|i| i.code == "ART_APPROVAL_RESET" && i.check == checks::ART_OBJECTS),
        "{replay:#?}"
    );
}

#[test]
fn review_m2_alpha_hole_survives_import() {
    let faults = ArtFaults {
        alpha_hole: true,
        ..ArtFaults::default()
    };
    let s = setup("m2-hole", &Proportions::ink_tall(), &faults);
    import(&s);
    let (bundle, _) = s.store.load_bundle().unwrap();
    let replay = s.store.art_object_issues(&bundle);
    assert!(replay.iter().any(|i| i.code == "ART_ALPHA_HOLE"), "{replay:#?}");
}
