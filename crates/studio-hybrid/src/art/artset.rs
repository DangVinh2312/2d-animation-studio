//! Nhập bộ tranh (E02): đọc thư mục bộ tranh an toàn, lập kế hoạch nhập (không ghi gì), rồi áp
//! kế hoạch vào kho bất biến và manifest hybrid.
//!
//! Đường nhập duy nhất cho mọi bộ tranh — kể cả tranh thử sinh bằng mã (`fixture::art`): tranh
//! thử được ghi ra đĩa như một bộ tranh thật rồi đi qua đúng [`plan_import`] + [`apply_import`].
use super::png::{decode_rgba8, enclosed_holes, probe_png, Rgba8};
use super::{draft, mesh, svg, ARTSET_FILE, ART_HOLE_MAX_RATIO, ART_HOLE_MIN_AREA};
use crate::canon;
use crate::ids::{Digest, DocRef, Pin};
use crate::issue::{codes, Issue, Severity, ValidationReport};
use crate::library::{Bundle, Library};
use crate::model::{
    Approval, ArtSetFile, ArtSetIndex, ArtSetManifest, ArtSetMesh, Asset, Drawing, DrawingDraft,
    DrawingLayer, HybridManifest, LayerKind, Style, ViewSpec, ARTSET_INDEX_SCHEMA, ARTSET_SCHEMA,
};
use crate::store::HybridStore;
use crate::validate::{self, check_for, checks};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Nhãn của chỉ mục bộ tranh trong danh sách đối tượng cần ghi.
pub const INDEX_OBJECT: &str = "@index";

fn unsafe_path(rel: &str, why: &str) -> Issue {
    Issue::block(
        codes::ART_PATH_UNSAFE,
        format!("Đường dẫn trong bộ tranh không an toàn: {why}"),
    )
    .id(rel)
}

/// Ghép đường dẫn tương đối `rel` của bộ tranh vào `root` an toàn: chỉ ký tự `[A-Za-z0-9._@/-]`,
/// không rỗng, không bắt đầu bằng `/`, mỗi đoạn qua `ids::path_segment_problem` (nên không có
/// `.`/`..`), và nếu tệp tồn tại thì đường dẫn thật (đã giải symlink) phải nằm dưới `root`.
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, Issue> {
    if rel.is_empty() {
        return Err(unsafe_path(rel, "rỗng"));
    }
    if rel.starts_with('/') {
        return Err(unsafe_path(rel, "đường dẫn tuyệt đối"));
    }
    if !rel
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '-' | '/'))
    {
        return Err(unsafe_path(rel, "có ký tự ngoài [A-Za-z0-9._@/-]"));
    }
    for seg in rel.split('/') {
        if seg == "." || seg == ".." {
            return Err(unsafe_path(rel, "có đoạn `.` hoặc `..`"));
        }
        if let Some(why) = crate::ids::path_segment_problem(seg) {
            return Err(unsafe_path(rel, &format!("đoạn '{seg}' {why}")));
        }
    }
    let path = root.join(rel);
    // Tệp chưa có: không thể trỏ ra ngoài; lỗi "thiếu tệp" do người đọc báo.
    if fs::symlink_metadata(&path).is_err() {
        return Ok(path);
    }
    let real_root = fs::canonicalize(root).map_err(|e| {
        Issue::block(codes::IO_ERROR, format!("Không giải được thư mục bộ tranh: {e}"))
            .evidence(root.display().to_string())
    })?;
    match fs::canonicalize(&path) {
        Ok(real) if real.starts_with(&real_root) => Ok(path),
        Ok(real) => Err(unsafe_path(rel, "trỏ ra ngoài thư mục bộ tranh (symlink)")
            .evidence(real.display().to_string())),
        // Symlink treo: coi như trỏ ra ngoài, không đọc.
        Err(_) => Err(unsafe_path(rel, "symlink treo hoặc không giải được")),
    }
}

/// Giới hạn byte của `artset.json`.
pub const ARTSET_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// Giới hạn byte của một tệp PNG (đã nén) trong bộ tranh.
pub const PNG_FILE_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Tổng điểm ảnh đã giải nén của mọi lớp một tranh (ngân sách bộ nhớ: lớp của một tranh được giữ
/// cùng lúc để dựng lưới).
pub const DRAWING_MAX_PIXELS: u64 = 2 * crate::art::png::PNG_MAX_PIXELS;

/// Giới hạn byte theo loại tệp (đuôi): `.svg` → `SVG_MAX_BYTES`, `.json` → [`ARTSET_MAX_BYTES`],
/// còn lại (PNG) → [`PNG_FILE_MAX_BYTES`].
pub fn file_byte_cap(rel: &str) -> u64 {
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        svg::SVG_MAX_BYTES as u64
    } else if lower.ends_with(".json") {
        ARTSET_MAX_BYTES
    } else {
        PNG_FILE_MAX_BYTES
    }
}

/// Thư mục bộ tranh trên đĩa (chỉ đọc).
#[derive(Debug, Clone)]
pub struct ArtSource {
    root: PathBuf,
}

impl ArtSource {
    /// `IO_ERROR` nếu `dir` không phải thư mục.
    pub fn open(dir: &Path) -> Result<ArtSource, Issue> {
        if !dir.is_dir() {
            return Err(Issue::block(
                codes::IO_ERROR,
                "Đường dẫn bộ tranh không phải thư mục",
            )
            .evidence(dir.display().to_string()));
        }
        Ok(ArtSource {
            root: dir.to_path_buf(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Tên thư mục bộ tranh (chỉ để hiển thị; KHÔNG vào `Asset.source` để digest không phụ thuộc tên).
    pub fn name(&self) -> String {
        fs::canonicalize(&self.root)
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default()
    }

    /// Đọc một tệp của bộ tranh: `ART_PATH_UNSAFE` (kể cả không phải tệp thường: FIFO, thiết bị,
    /// thư mục — kiểm TRƯỚC khi mở để không treo), `ART_FILE_MISSING`, `ART_FILE_TOO_LARGE` (giới
    /// hạn byte theo loại tệp, xem [`file_byte_cap`], kiểm trước khi đọc và khi đọc) hoặc
    /// `IO_ERROR`.
    pub fn read(&self, rel: &str) -> Result<Vec<u8>, Issue> {
        use std::io::Read;
        let path = safe_join(&self.root, rel)?;
        let io = |e: std::io::Error| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Issue::block(codes::ART_FILE_MISSING, "Bộ tranh thiếu tệp được tham chiếu").id(rel)
            } else {
                Issue::block(codes::IO_ERROR, format!("Không đọc được tệp của bộ tranh: {e}"))
                    .id(rel)
            }
        };
        let meta = fs::metadata(&path).map_err(io)?;
        if !meta.is_file() {
            return Err(unsafe_path(rel, "không phải tệp thường (thư mục, FIFO hay thiết bị)"));
        }
        let cap = file_byte_cap(rel);
        let too_large = |n: u64| {
            Issue::block(codes::ART_FILE_TOO_LARGE, "Tệp của bộ tranh vượt giới hạn byte")
                .id(rel)
                .evidence(format!("bytes={n} cap={cap}"))
        };
        if meta.len() > cap {
            return Err(too_large(meta.len()));
        }
        let mut buf = Vec::with_capacity(meta.len() as usize);
        fs::File::open(&path)
            .map_err(io)?
            .take(cap + 1)
            .read_to_end(&mut buf)
            .map_err(io)?;
        if buf.len() as u64 > cap {
            return Err(too_large(buf.len() as u64));
        }
        Ok(buf)
    }

    /// Đọc `artset.json` nghiêm: `SCHEMA_VERSION_UNSUPPORTED` nếu `schema` khác
    /// [`ARTSET_SCHEMA`] (xét trước hình dạng), `JSON_SYNTAX`/`SCHEMA_MISMATCH` nếu sai.
    pub fn manifest(&self) -> Result<(ArtSetManifest, Vec<u8>), Issue> {
        let bytes = self.read(ARTSET_FILE)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| {
            Issue::block(codes::JSON_SYNTAX, "artset.json không phải văn bản UTF-8").id(ARTSET_FILE)
        })?;
        let value = canon::parse_strict(text).map_err(|e| e.to_issue().id(ARTSET_FILE))?;
        if let Some(found) = value.get("schema").and_then(|v| v.as_str()) {
            if found != ARTSET_SCHEMA {
                return Err(Issue::block(
                    codes::SCHEMA_VERSION_UNSUPPORTED,
                    format!("Bộ tranh có schema '{found}' chưa được hỗ trợ"),
                )
                .id(ARTSET_FILE)
                .evidence(format!("found={found} supported={ARTSET_SCHEMA}")));
            }
        }
        let m: ArtSetManifest =
            canon::from_value_strict(value).map_err(|e| e.to_issue().id(ARTSET_FILE))?;
        Ok((m, bytes))
    }
}

/// Kế hoạch nhập: mọi tài liệu và byte cần ghi, chưa ghi gì.
#[derive(Debug, Clone)]
pub struct ImportPlan {
    pub index: ArtSetIndex,
    pub asset: Asset,
    pub style: Option<Style>,
    pub drawings: Vec<Drawing>,
    pub drafts: Vec<DrawingDraft>,
    /// Byte cần ghi vào kho (`artset.json`, PNG, SVG, ảnh phẳng, tệp gốc, chỉ mục), theo thứ tự
    /// đường dẫn.
    pub objects: Vec<(String, Digest, Vec<u8>)>,
}

/// Kết quả áp kế hoạch.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportOutcome {
    /// `(nhóm, ghim)` mới được thêm vào manifest; nhóm là `assets|styles|drawings|drafts`.
    pub pinned: Vec<(String, Pin)>,
    /// Ghim đã có y hệt trong manifest (nhập lại không đổi gì).
    pub unchanged: Vec<Pin>,
    /// Số đối tượng (byte) đã đưa vào kho, kể cả đối tượng đã có sẵn.
    pub objects_written: usize,
}

/// Mô tả phạm vi của báo cáo nhập.
fn scope(m: Option<&ArtSetManifest>) -> String {
    match m {
        Some(m) => format!(
            "Bộ tranh '{}@{}': {} tranh, {} ảnh phẳng",
            m.asset.id,
            m.asset.version,
            m.drawings.len(),
            m.flat.len()
        ),
        None => "Bộ tranh chưa đọc được".to_string(),
    }
}

/// Ghi các lỗi vào báo cáo: `ART_IMPORT` luôn được ghi (phép đã chạy), các phép khác theo
/// `check_of`, thứ tự cố định.
fn report_of(issues: Vec<Issue>, m: Option<&ArtSetManifest>) -> ValidationReport {
    let mut by: BTreeMap<&'static str, Vec<Issue>> = BTreeMap::new();
    for i in issues {
        by.entry(check_for(&i)).or_default().push(i);
    }
    let detail = scope(m);
    let mut report = ValidationReport::default();
    report.record(
        checks::ART_IMPORT,
        detail.clone(),
        by.remove(checks::ART_IMPORT).unwrap_or_default(),
    );
    for name in checks::STATIC {
        if let Some(issues) = by.remove(name) {
            report.record(name, detail.clone(), issues);
        }
    }
    for (name, issues) in by {
        report.record(name, detail.clone(), issues);
    }
    report
}

fn view_of<'a>(lib: &'a Library, owner: &DocRef, view: &str) -> Option<&'a ViewSpec> {
    lib.character(owner)
        .map(|c| &c.views)
        .or(lib.prop(owner).map(|p| &p.views))
        .and_then(|vs| vs.iter().find(|v| v.id == view))
}

/// Mã lúc nhập được lưu vào chỉ mục và phát lại khi `validate` (xem `ArtSetIndex.importIssues`).
pub const REPLAYED_IMPORT_CODES: [&str; 3] =
    [codes::ART_ALPHA_HOLE, codes::PNG_COLOR_IGNORED, codes::ART_APPROVAL_RESET];

fn approval_name(a: Approval) -> &'static str {
    match a {
        Approval::Draft => "draft",
        Approval::Review => "review",
        Approval::Approved => "approved",
        Approval::Rejected => "rejected",
    }
}

/// Lập kế hoạch nhập bộ tranh `src` vào gói `bundle` (không ghi gì). Trả `None` nếu báo cáo có
/// lỗi chặn.
pub fn plan_import(src: &ArtSource, bundle: &Bundle) -> (Option<ImportPlan>, ValidationReport) {
    let (m, manifest_bytes) = match src.manifest() {
        Ok(x) => x,
        Err(i) => return (None, report_of(vec![i], None)),
    };
    let mut issues: Vec<Issue> = Vec::new();
    // Tệp đã đọc: đường dẫn → byte (đọc mỗi tệp một lần).
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut fetch = |rel: &str, issues: &mut Vec<Issue>| -> Option<Vec<u8>> {
        if let Some(b) = files.get(rel) {
            return Some(b.clone());
        }
        match src.read(rel) {
            Ok(b) => {
                files.insert(rel.to_string(), b.clone());
                Some(b)
            }
            Err(i) => {
                issues.push(i);
                None
            }
        }
    };

    // Tài sản: chủ quyền, giấy phép và bằng chứng là bắt buộc khi nhập.
    let a = &m.asset;
    let asset_ref = DocRef::new(a.id.clone(), a.version);
    for (what, id) in [("tài sản", &a.id)]
        .into_iter()
        .chain(m.flat.iter().map(|f| ("ảnh phẳng", &f.id)))
    {
        if let Some(why) = crate::ids::path_segment_problem(id) {
            issues.push(
                Issue::block(codes::BAD_ID, format!("ID {what} '{id}' không hợp lệ: {why}"))
                    .id(ARTSET_FILE),
            );
        }
    }
    if a.approval != Approval::Draft {
        issues.push(
            Issue::review(
                codes::ART_APPROVAL_RESET,
                "Tài sản của bộ tranh tự khai đã duyệt; khi nhập về bản nháp, cần người duyệt thật",
            )
            .ids([asset_ref.to_string()])
            .evidence(format!("approval={}", approval_name(a.approval))),
        );
    }
    for (field, value) in [
        ("rightsHolder", &a.rights_holder),
        ("license", &a.license),
        ("licenseEvidence", &a.license_evidence),
    ] {
        if value.trim().is_empty() {
            issues.push(
                Issue::block(
                    codes::RIGHTS_EVIDENCE_MISSING,
                    "Bộ tranh phải nêu chủ quyền, giấy phép và bằng chứng điều khoản",
                )
                .ids([asset_ref.to_string(), field.to_string()]),
            );
        }
    }
    for s in &a.sources {
        fetch(s, &mut issues);
    }

    // Tranh.
    let lib = &bundle.library;
    let mut drawings: Vec<Drawing> = Vec::new();
    let mut seen: BTreeMap<(String, u32), usize> = BTreeMap::new();
    for ad in &m.drawings {
        let doc = format!("{}@{}", ad.id, ad.version);
        if seen.insert((ad.id.clone(), ad.version), 0).is_some() {
            issues.push(
                Issue::block(codes::DUPLICATE_ID, format!("Bộ tranh có hai tranh '{doc}'"))
                    .id(ARTSET_FILE)
                    .id(doc.clone()),
            );
            continue;
        }
        let owner_char = lib.character(&ad.owner);
        let style_ref = match (&m.style, owner_char) {
            (Some(s), _) => s.doc_ref(),
            (None, Some(c)) => c.style.clone(),
            (None, None) => {
                issues.push(
                    Issue::block(
                        codes::BAD_REFERENCE,
                        "Tranh của đạo cụ hoặc chủ chưa có trong gói cần `style` trong artset.json",
                    )
                    .ids([doc.clone(), ad.owner.to_string()]),
                );
                continue;
            }
        };
        // Mọi ID của bộ tranh đi vào đường dẫn và báo cáo: phải là một đoạn đường dẫn an toàn.
        let mut bad_ids: Vec<(String, &str)> = Vec::new();
        for (what, id) in [("tranh", &ad.id), ("vùng", &ad.region)]
            .into_iter()
            .chain(ad.layers.iter().map(|l| ("lớp", &l.id)))
            .chain(ad.landmarks.iter().map(|l| ("mốc", &l.id)))
        {
            if let Some(why) = crate::ids::path_segment_problem(id) {
                bad_ids.push((format!("{what} '{id}'"), why));
            }
        }
        if !bad_ids.is_empty() {
            for (what, why) in bad_ids {
                issues.push(
                    Issue::block(codes::BAD_ID, format!("ID {what} không hợp lệ: {why}"))
                        .ids([ARTSET_FILE.to_string(), doc.clone()]),
                );
            }
            continue;
        }
        if let Some(v) = view_of(lib, &ad.owner, &ad.view) {
            if !v.visible.is_empty() && !v.visible.contains(&ad.region) {
                issues.push(
                    Issue::block(
                        codes::BAD_REFERENCE,
                        "Vùng của tranh không có trong danh sách vùng thấy được của góc tranh",
                    )
                    .ids([doc.clone(), ad.view.clone(), ad.region.clone()])
                    .evidence(format!("visible=[{}]", v.visible.join(", "))),
                );
            }
            if v.space != ad.space {
                issues.push(
                    Issue::block(
                        codes::VIEW_SPACE_MISMATCH,
                        "Không gian nhìn của tranh khác không gian của góc tranh",
                    )
                    .ids([doc.clone(), ad.view.clone()])
                    .evidence(format!("drawing={:?} view={:?}", ad.space, v.space)),
                );
            }
        }
        let mut layers = Vec::new();
        let mut images: Vec<(String, Rgba8)> = Vec::new();
        let mut layer_ok = true;
        let px = ad.canvas.width as u64 * ad.canvas.height as u64 * ad.layers.len() as u64;
        if px > DRAWING_MAX_PIXELS {
            issues.push(
                Issue::block(
                    codes::PNG_TOO_LARGE,
                    "Tổng điểm ảnh các lớp của tranh vượt ngân sách bộ nhớ khi nhập",
                )
                .ids([doc.clone()])
                .evidence(format!(
                    "canvas={}x{} layers={} pixels={px} budget={DRAWING_MAX_PIXELS}",
                    ad.canvas.width,
                    ad.canvas.height,
                    ad.layers.len()
                )),
            );
            continue;
        }
        for l in &ad.layers {
            let Some(bytes) = fetch(&l.file, &mut issues) else {
                layer_ok = false;
                continue;
            };
            let info = match probe_png(&bytes) {
                Ok(i) => i,
                Err(i) => {
                    issues.push(i.ids([doc.clone(), l.file.clone()]));
                    layer_ok = false;
                    continue;
                }
            };
            if info.width != ad.canvas.width || info.height != ad.canvas.height {
                issues.push(
                    Issue::block(
                        codes::PNG_SIZE_MISMATCH,
                        "Ảnh lớp khác kích thước canvas của tranh",
                    )
                    .ids([doc.clone(), l.file.clone()])
                    .evidence(format!(
                        "png={}x{} canvas={}x{}",
                        info.width, info.height, ad.canvas.width, ad.canvas.height
                    )),
                );
                layer_ok = false;
                continue;
            }
            if !info.color_chunks.is_empty() {
                issues.push(
                    Issue::note(
                        codes::PNG_COLOR_IGNORED,
                        "Ảnh lớp có chunk màu; bộ dựng coi điểm ảnh là sRGB 8 bit và bỏ qua chunk",
                    )
                    .ids([doc.clone(), l.file.clone()])
                    .evidence(info.color_chunks.join(",")),
                );
            }
            let img = match decode_rgba8(&bytes) {
                Ok(i) => i,
                Err(i) => {
                    issues.push(i.ids([doc.clone(), l.file.clone()]));
                    layer_ok = false;
                    continue;
                }
            };
            if l.kind == LayerKind::Fill {
                let side = ART_HOLE_MAX_RATIO * ad.reference_height_px;
                let max = (side * side).clamp(0.0, u32::MAX as f64) as u32;
                for hole in enclosed_holes(&img, ART_HOLE_MIN_AREA, max) {
                    issues.push(
                        Issue::review(
                            codes::ART_ALPHA_HOLE,
                            "Lớp tô có lỗ trong suốt kín bên trong (có thể là lỗi tô)",
                        )
                        .ids([doc.clone(), l.id.clone()])
                        .evidence(format!(
                            "bbox=[{}, {}, {}, {}] area={} centroid=[{:.1}, {:.1}]",
                            hole.bbox[0],
                            hole.bbox[1],
                            hole.bbox[2],
                            hole.bbox[3],
                            hole.area,
                            hole.centroid[0],
                            hole.centroid[1]
                        )),
                    );
                }
            }
            layers.push(DrawingLayer {
                id: l.id.clone(),
                surface: l.surface.clone(),
                kind: l.kind,
                order: l.order,
                parent: l.parent.clone(),
                pixels: Some(canon::digest_bytes(&bytes)),
                depth_bias_m: l.depth_bias_m,
            });
            images.push((l.id.clone(), img));
        }
        let mut strokes = Vec::new();
        if let Some(file) = &ad.strokes {
            if let Some(bytes) = fetch(file, &mut issues) {
                match std::str::from_utf8(&bytes) {
                    Err(_) => issues.push(
                        Issue::block(codes::SVG_SYNTAX, "SVG nét không phải văn bản UTF-8")
                            .ids([doc.clone(), file.clone()]),
                    ),
                    Ok(text) => {
                        let ids: Vec<String> = ad.layers.iter().map(|l| l.id.clone()).collect();
                        match svg::parse_strokes(text, ad.canvas.clone(), &ids, file) {
                            Ok(s) => {
                                for st in &s {
                                    if let Some(why) = crate::ids::path_segment_problem(&st.id) {
                                        issues.push(
                                            Issue::block(
                                                codes::BAD_ID,
                                                format!("ID nét '{}' không hợp lệ: {why}", st.id),
                                            )
                                            .ids([doc.clone(), file.clone()]),
                                        );
                                    }
                                }
                                strokes = s
                            }
                            Err(errs) => issues.extend(errs.into_iter().map(|mut i| {
                                i.ids.insert(0, doc.clone());
                                i
                            })),
                        }
                    }
                }
            }
        }
        // Trạng thái duyệt tự khai trong bộ tranh không được tin (playbook 01-ingest: đầu ra là bản
        // nháp cho tới khi được duyệt): tranh, hình bù và ngoại lệ về chưa duyệt.
        let mut claims: Vec<String> = Vec::new();
        if ad.approval != Approval::Draft {
            claims.push(format!("approval={}", approval_name(ad.approval)));
        }
        let mut correctives = ad.correctives.clone();
        for c in correctives.iter_mut().filter(|c| c.approved) {
            claims.push(format!("corrective {} approved", c.id));
            c.approved = false;
        }
        let mut exceptions = ad.exceptions.clone();
        for e in exceptions.iter_mut().filter(|e| !e.approver.trim().is_empty()) {
            claims.push(format!("exception {} approver={}", e.id, e.approver));
            e.approver = String::new();
        }
        if !claims.is_empty() {
            issues.push(
                Issue::review(
                    codes::ART_APPROVAL_RESET,
                    "Bộ tranh tự khai đã duyệt; khi nhập mọi trạng thái duyệt về bản nháp, cần người \
                     duyệt thật trong dự án",
                )
                .ids([doc.clone()])
                .evidence(claims.join("; ")),
            );
        }
        let mut d = Drawing {
            id: ad.id.clone(),
            version: ad.version,
            owner: ad.owner.clone(),
            view: ad.view.clone(),
            region: ad.region.clone(),
            asset: asset_ref.clone(),
            style: style_ref,
            canvas: ad.canvas.clone(),
            reference_height_px: ad.reference_height_px,
            layers,
            strokes,
            landmarks: ad.landmarks.clone(),
            masks: ad.masks.clone(),
            mesh: None,
            domain: ad.domain.clone(),
            mirror_policy: ad.mirror_policy,
            correctives,
            exceptions,
            approval: Approval::Draft,
            frames: ad.frames.clone(),
            joins: ad.joins.clone(),
            corrective_of: ad.corrective_of.clone(),
        };
        match &ad.mesh {
            ArtSetMesh::Explicit { mesh } => d.mesh = Some(mesh.clone()),
            ArtSetMesh::Auto { cell_px } if layer_ok => {
                let refs: Vec<(&str, &Rgba8)> =
                    images.iter().map(|(id, img)| (id.as_str(), img)).collect();
                match mesh::auto_mesh(&d, &refs, *cell_px) {
                    Ok(mesh) => d.mesh = Some(mesh),
                    Err(i) => issues.push(i),
                }
            }
            // Lớp hỏng đã được báo; không dựng lưới trên dữ liệu thiếu.
            ArtSetMesh::Auto { .. } => {}
        }
        drawings.push(d);
    }

    // Phong cách và thư viện mới (gói hiện tại + tài liệu của bộ tranh).
    let style = m.style.clone();
    let mut new_lib = lib.clone();

    // Ảnh phẳng → bản nháp.
    let mut drafts = Vec::new();
    for f in &m.flat {
        let Some(owner) = lib.character(&f.owner) else {
            issues.push(
                Issue::block(
                    codes::BAD_REFERENCE,
                    "Chủ của ảnh phẳng phải là nhân vật đã ghim trong gói",
                )
                .ids([f.id.clone(), f.owner.to_string()]),
            );
            continue;
        };
        let Some(bytes) = fetch(&f.file, &mut issues) else {
            continue;
        };
        match draft::draft_from_flat(&f.id, owner, asset_ref.clone(), &bytes, &f.note) {
            // Bản nháp theo phiên bản của bộ tranh: nhập bộ tranh @n cho bản nháp @n.
            Ok(mut d) => {
                d.version = a.version;
                drafts.push(d)
            }
            Err(i) => issues.push(i.ids([f.id.clone(), f.file.clone()])),
        }
    }

    // Chỉ mục: mọi tệp được tham chiếu, theo đường dẫn.
    let index = ArtSetIndex {
        schema: ARTSET_INDEX_SCHEMA.to_string(),
        manifest: canon::digest_bytes(&manifest_bytes),
        files: files
            .iter()
            .map(|(path, bytes)| ArtSetFile {
                path: path.clone(),
                sha256: canon::digest_bytes(bytes),
                bytes: bytes.len() as u64,
            })
            .collect(),
        import_issues: issues
            .iter()
            .filter(|i| REPLAYED_IMPORT_CODES.contains(&i.code.as_str()))
            .cloned()
            .collect(),
    };
    let index_bytes = match canon::canonical_bytes(&index) {
        Ok(b) => b,
        Err(e) => return (None, report_of(vec![e.to_issue()], Some(&m))),
    };
    let asset = Asset {
        id: a.id.clone(),
        version: a.version,
        author: a.author.clone(),
        // Không gồm tên thư mục: cùng nội dung ở thư mục khác tên cho cùng digest tài sản.
        source: "artset".to_string(),
        sha256: Some(canon::digest_bytes(&index_bytes)),
        license_evidence: a.license_evidence.clone(),
        attribution: a.attribution.clone(),
        acquired: a.acquired.clone(),
        rights: a.rights.clone(),
        approval: Approval::Draft,
        tags: a.tags.clone(),
        rights_holder: Some(a.rights_holder.clone()),
        license: Some(a.license.clone()),
    };

    // Thư viện mới: thay tài liệu cùng id@version, thêm tài liệu mới.
    new_lib.assets.retain(|x| x.doc_ref() != asset.doc_ref());
    new_lib.assets.push(asset.clone());
    if let Some(s) = &style {
        new_lib.styles.retain(|x| x.doc_ref() != s.doc_ref());
        new_lib.styles.push(s.clone());
    }
    for d in &drawings {
        new_lib.drawings.retain(|x| x.doc_ref() != d.doc_ref());
    }
    new_lib.drawings.extend(drawings.iter().cloned());

    // Kiểm tài liệu mới bằng đúng các hàm kiểm của gói.
    issues.extend(validate::validate_asset(&asset));
    if let Some(s) = &style {
        issues.extend(validate::validate_style(s));
    }
    for d in &drawings {
        issues.extend(validate::validate_drawing(d, Some(&new_lib)));
    }
    issues.extend(validate::validate_drawing_set(&new_lib));
    for d in &drafts {
        issues.extend(validate::validate_draft(d, Some(&new_lib)));
    }

    // Ghim cùng id@version mà khác nội dung: không bao giờ ghi đè một phiên bản.
    let pins = &bundle.manifest.library;
    let mut conflict = |group: &str, existing: &[Pin], r: DocRef, digest: Option<Digest>| {
        let Some(digest) = digest else { return };
        if let Some(p) = existing
            .iter()
            .find(|p| p.id == r.id && p.version == r.version && p.digest != digest)
        {
            issues.push(
                Issue::block(
                    codes::PIN_CONFLICT,
                    "Bộ tranh có tài liệu trùng id@version với ghim đang có nhưng khác nội dung; \
                     muốn đổi phải tăng version",
                )
                .ids([group.to_string(), r.to_string()])
                .evidence(format!("{} != {}", p.digest, digest)),
            );
        }
    };
    conflict(
        "assets",
        &pins.assets,
        asset.doc_ref(),
        canon::digest_of(&asset).ok(),
    );
    if let Some(s) = &style {
        conflict("styles", &pins.styles, s.doc_ref(), canon::digest_of(s).ok());
    }
    for d in &drawings {
        conflict("drawings", &pins.drawings, d.doc_ref(), canon::digest_of(d).ok());
    }
    for d in &drafts {
        conflict(
            "drafts",
            &bundle.manifest.drafts,
            d.doc_ref(),
            canon::digest_of(d).ok(),
        );
    }

    let blocked = issues.iter().any(|i| i.severity == Severity::Block);
    let report = report_of(issues, Some(&m));
    if blocked {
        return (None, report);
    }
    let mut objects: Vec<(String, Digest, Vec<u8>)> = files
        .into_iter()
        .map(|(p, b)| (p, canon::digest_bytes(&b), b))
        .collect();
    objects.push((
        ARTSET_FILE.to_string(),
        canon::digest_bytes(&manifest_bytes),
        manifest_bytes,
    ));
    objects.push((
        INDEX_OBJECT.to_string(),
        canon::digest_bytes(&index_bytes),
        index_bytes,
    ));
    objects.sort_by(|a, b| a.0.cmp(&b.0));
    (
        Some(ImportPlan {
            index,
            asset,
            style,
            drawings,
            drafts,
            objects,
        }),
        report,
    )
}

/// Thêm ghim vào nhóm nếu chưa có; ghim y hệt → `unchanged`; cùng id@version khác digest → lỗi.
fn add_pin(
    group: &str,
    pins: &mut Vec<Pin>,
    pin: Pin,
    out: &mut ImportOutcome,
) -> Result<(), Issue> {
    match pins
        .iter()
        .find(|p| p.id == pin.id && p.version == pin.version)
    {
        Some(p) if p.digest == pin.digest => out.unchanged.push(pin),
        Some(p) => {
            return Err(Issue::block(
                codes::PIN_CONFLICT,
                "id@version đã được ghim với nội dung khác",
            )
            .ids([group.to_string(), pin.to_string()])
            .evidence(format!("{} != {}", p.digest, pin.digest)))
        }
        None => {
            pins.push(pin.clone());
            out.pinned.push((group.to_string(), pin));
        }
    }
    Ok(())
}

/// Áp kế hoạch: ghi mọi đối tượng (thứ tự cố định), lưu tài liệu, thêm ghim mới vào manifest và
/// ghi manifest một lần, nguyên tử (chỉ khi có ghim mới). Lỗi giữa chừng để lại đối tượng mồ côi
/// vô hại; manifest không đổi.
pub fn apply_import(
    store: &HybridStore,
    mut manifest: HybridManifest,
    plan: &ImportPlan,
) -> Result<ImportOutcome, Issue> {
    let mut out = ImportOutcome {
        pinned: Vec::new(),
        unchanged: Vec::new(),
        objects_written: 0,
    };
    for (path, digest, bytes) in &plan.objects {
        let got = store.put_object(bytes)?;
        if got != *digest {
            return Err(Issue::block(
                codes::OBJECT_CORRUPT,
                "Digest của đối tượng khác digest trong kế hoạch nhập",
            )
            .id(path.clone()));
        }
        out.objects_written += 1;
    }
    let lib = &mut manifest.library;
    let pin = store.pin(&plan.asset)?;
    add_pin("assets", &mut lib.assets, pin, &mut out)?;
    if let Some(s) = &plan.style {
        let pin = store.pin(s)?;
        add_pin("styles", &mut lib.styles, pin, &mut out)?;
    }
    for d in &plan.drawings {
        let pin = store.pin(d)?;
        add_pin("drawings", &mut lib.drawings, pin, &mut out)?;
    }
    for d in &plan.drafts {
        let pin = store.pin(d)?;
        add_pin("drafts", &mut manifest.drafts, pin, &mut out)?;
    }
    if !out.pinned.is_empty() {
        store.save_manifest(&manifest)?;
    }
    Ok(out)
}
