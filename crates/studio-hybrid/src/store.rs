//! Kho hybrid trong thư mục `<project>.studio`.
//!
//! Bố cục trên đĩa:
//!
//! ```text
//! <project>.studio/
//!   project.json                       dự án v5; module này chỉ ĐỌC
//!   hybrid/project.json                manifest hybrid (JSON chuẩn, thụt lề)
//!   hybrid/objects/sha256/ab/abcdef…   đối tượng bất biến, tên là SHA-256 của nội dung
//!   hybrid/.writer.lock                khóa ghi giữa các tiến trình (xem [`WriterLock`])
//!   cache/hybrid/                      cache xóa được, không thuộc nguồn chân lý
//! ```
//!
//! Tài liệu có phiên bản (take, nhân vật, đạo cụ, tranh, phong cách, tài sản) được ghi thành JSON
//! chuẩn rồi lưu làm đối tượng; manifest ghim chúng bằng `{id, version, digest}`. Mọi lần ghi đều
//! qua tệp tạm cùng thư mục rồi đổi tên nguyên tử, nên người đọc không bao giờ thấy tệp dở dang.
//!
//! Một writer cho một dự án: các đường ghi có lịch sử (áp bản vá, hoàn tác — [`crate::revision`])
//! giữ [`WriterLock`], một khóa tệp của hệ điều hành trên `hybrid/.writer.lock`; khóa tự nhả khi
//! tiến trình chết nên không có khóa "mồ côi". Lịch sử revision nằm trong [`crate::revision`].
//! Các đường ghi cũ (`fixture`, `import-drawing`) chưa giữ khóa; đường áp bản vá phát hiện thay
//! đổi của chúng bằng so-và-đổi trên byte manifest trước khi ghi.
use crate::canon;
use crate::ids::{Digest, Pin};
use crate::issue::{codes, Issue, ValidationReport};
use crate::library::{Bundle, Library, Versioned};
use crate::model::{HybridManifest, RightPurpose, V5Snapshot, SCHEMA_VERSION};
use crate::validate;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Đường dẫn tương đối của manifest hybrid trong thư mục `.studio`.
pub const MANIFEST_PATH: &str = "hybrid/project.json";
/// Thư mục đối tượng bất biến.
pub const OBJECTS_DIR: &str = "hybrid/objects/sha256";
/// Thư mục cache của chế độ hybrid.
pub const CACHE_DIR: &str = "cache/hybrid";
/// Tệp dự án v5.
pub const V5_PROJECT_PATH: &str = "project.json";
/// Tên phép kiểm kho đối tượng trong báo cáo của [`HybridStore::check`].
pub const CHECK_OBJECT_STORE: &str = "OBJECT_STORE";
/// Tên phép kiểm đọc `project.json` v5 trong báo cáo của [`HybridStore::check`].
pub const CHECK_V5_PROJECT_READ: &str = "V5_PROJECT_READ";
/// Tên phép kiểm đọc manifest hybrid trong báo cáo của [`HybridStore::check_report`].
pub const CHECK_MANIFEST_READ: &str = "MANIFEST_READ";
/// Tệp khóa ghi của dự án.
pub const LOCK_PATH: &str = "hybrid/.writer.lock";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn io_issue(what: &str, path: &Path, err: &std::io::Error) -> Issue {
    Issue::block(codes::IO_ERROR, format!("{what}: {err}")).evidence(path.display().to_string())
}

/// Ghi `bytes` vào `path` qua tệp tạm cùng thư mục rồi đổi tên nguyên tử.
/// Tệp tạm bị xóa nếu có lỗi; tệp đích cũ (nếu có) giữ nguyên cho tới khi đổi tên thành công.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Issue> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .ok_or_else(|| {
            Issue::block(codes::IO_ERROR, "Đường dẫn ghi không có thư mục cha")
                .evidence(path.display().to_string())
        })?;
    fs::create_dir_all(dir).map_err(|e| io_issue("Không tạo được thư mục", dir, &e))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("tep");
    let tmp = dir.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let write = || -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io_issue("Không ghi được tệp", path, &e)
    })
}

/// Khóa ghi của một dự án, giữa các tiến trình và giữa các luồng: khóa tệp độc quyền của hệ điều
/// hành (`flock`/`LockFileEx` qua `std::fs::File::try_lock`) trên [`LOCK_PATH`]. Không chờ: nếu
/// đang có người giữ thì trả `PROJECT_LOCKED` ngay, kèm nội dung tệp khóa (PID, chủ) làm bằng
/// chứng. Khóa nhả khi giá trị bị drop hoặc tiến trình kết thúc (kể cả khi chết giữa chừng). Tệp
/// khóa không bao giờ bị xóa: xóa rồi tạo lại sẽ cho hai tiến trình khóa hai tệp khác nhau.
#[derive(Debug)]
pub struct WriterLock {
    file: fs::File,
    path: PathBuf,
}

impl WriterLock {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for WriterLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// Kho hybrid gắn với một thư mục `.studio`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridStore {
    root: PathBuf,
}

impl HybridStore {
    /// `root` là thư mục `<project>.studio`. Không tạo gì trên đĩa cho tới lần ghi đầu tiên.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        HybridStore { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST_PATH)
    }

    pub fn objects_dir(&self) -> PathBuf {
        self.root.join(OBJECTS_DIR)
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join(CACHE_DIR)
    }

    pub fn v5_project_path(&self) -> PathBuf {
        self.root.join(V5_PROJECT_PATH)
    }

    pub fn lock_path(&self) -> PathBuf {
        self.root.join(LOCK_PATH)
    }

    /// Giành khóa ghi của dự án (xem [`WriterLock`]). `owner` là mô tả ngắn của người giữ (lệnh,
    /// tác giả), được ghi vào tệp khóa cùng PID để người bị từ chối biết ai đang ghi.
    pub fn lock_writer(&self, owner: &str) -> Result<WriterLock, Issue> {
        let path = self.lock_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| io_issue("Không tạo được thư mục", dir, &e))?;
        }
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| io_issue("Không mở được tệp khóa", &path, &e))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => {
                let holder = fs::read_to_string(&path).unwrap_or_default();
                return Err(Issue::block(
                    codes::PROJECT_LOCKED,
                    "Dự án đang được một tiến trình khác ghi; không ghi gì, hãy thử lại sau",
                )
                .id(LOCK_PATH)
                .evidence(format!("holder={}", holder.trim())));
            }
            Err(fs::TryLockError::Error(e)) => {
                return Err(io_issue("Không khóa được tệp khóa", &path, &e));
            }
        }
        // Chỉ người giữ khóa mới ghi nội dung; lỗi ghi phần mô tả không làm mất khóa.
        let mut f = &file;
        let _ = f.set_len(0);
        let _ = f.write_all(format!("pid={} owner={owner}\n", std::process::id()).as_bytes());
        let _ = f.sync_all();
        Ok(WriterLock { file, path })
    }

    /// `hybrid/objects/sha256/<2 ký tự đầu>/<hex đầy đủ>`.
    pub fn object_path(&self, digest: &Digest) -> PathBuf {
        let hex = digest.as_str();
        self.objects_dir().join(&hex[..2]).join(hex)
    }

    /// Dự án này đã bật chế độ hybrid chưa (đã có manifest).
    pub fn has_manifest(&self) -> bool {
        self.manifest_path().is_file()
    }

    pub fn has_object(&self, digest: &Digest) -> bool {
        self.object_path(digest).is_file()
    }

    /// Lưu một dãy byte làm đối tượng bất biến, trả digest. Ghi lại cùng nội dung không đổi gì;
    /// đối tượng đang hỏng trên đĩa được thay bằng nội dung đúng.
    pub fn put_object(&self, bytes: &[u8]) -> Result<Digest, Issue> {
        let digest = canon::digest_bytes(bytes);
        let path = self.object_path(&digest);
        if fs::read(&path).is_ok_and(|old| old == bytes) {
            return Ok(digest);
        }
        write_atomic(&path, bytes)?;
        Ok(digest)
    }

    /// Đọc một đối tượng và kiểm lại SHA-256. `OBJECT_MISSING` nếu không có, `OBJECT_CORRUPT`
    /// nếu nội dung không còn khớp tên.
    pub fn get_object(&self, digest: &Digest) -> Result<Vec<u8>, Issue> {
        let path = self.object_path(digest);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Issue::block(
                    codes::OBJECT_MISSING,
                    "Không tìm thấy đối tượng trong kho hybrid",
                )
                .id(digest.as_str()))
            }
            Err(e) => return Err(io_issue("Không đọc được đối tượng", &path, &e)),
        };
        let actual = canon::digest_bytes(&bytes);
        if actual != *digest {
            return Err(Issue::block(
                codes::OBJECT_CORRUPT,
                "Nội dung đối tượng không khớp SHA-256 trong tên tệp",
            )
            .id(digest.as_str())
            .evidence(format!("actual={actual}")));
        }
        Ok(bytes)
    }

    /// Ghi một tài liệu thành JSON chuẩn và lưu làm đối tượng. Digest trả về chính là digest để
    /// ghim trong manifest (bằng `canon::digest_of`).
    pub fn put_doc<T: Serialize>(&self, doc: &T) -> Result<Digest, Issue> {
        let bytes = canon::canonical_bytes(doc).map_err(|e| e.to_issue())?;
        self.put_object(&bytes)
    }

    /// Đọc một tài liệu theo digest với schema nghiêm.
    pub fn get_doc<T: DeserializeOwned>(&self, digest: &Digest) -> Result<T, Issue> {
        let bytes = self.get_object(digest)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| {
            Issue::block(codes::JSON_SYNTAX, "Đối tượng không phải văn bản UTF-8")
                .id(digest.as_str())
        })?;
        canon::from_str_strict(text).map_err(|e| e.to_issue().id(digest.as_str()))
    }

    /// Lưu tài liệu và trả ghim `{id, version, digest}` cho manifest.
    pub fn pin_doc<T: Serialize>(&self, id: &str, version: u32, doc: &T) -> Result<Pin, Issue> {
        Ok(Pin {
            id: id.to_string(),
            version,
            digest: self.put_doc(doc)?,
        })
    }

    /// Lưu một tài liệu có phiên bản và trả ghim của nó; `id@version` lấy từ chính tài liệu nên
    /// ghim không thể lệch với nội dung.
    pub fn pin<T: Serialize + Versioned>(&self, doc: &T) -> Result<Pin, Issue> {
        let r = doc.doc_ref();
        self.pin_doc(&r.id, r.version, doc)
    }

    /// Đọc manifest với schema nghiêm. `OBJECT_MISSING` nếu dự án chưa bật hybrid;
    /// `SCHEMA_VERSION_UNSUPPORTED` (kèm phiên bản tìm thấy và phiên bản hỗ trợ) nếu manifest
    /// thuộc phiên bản schema khác, được xét TRƯỚC khi so hình dạng để người dùng nhận đúng lý do.
    pub fn load_manifest(&self) -> Result<HybridManifest, Issue> {
        let path = self.manifest_path();
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Issue::block(
                    codes::OBJECT_MISSING,
                    "Dự án chưa có manifest hybrid",
                )
                .id(MANIFEST_PATH))
            }
            Err(e) => return Err(io_issue("Không đọc được manifest hybrid", &path, &e)),
        };
        let value = canon::parse_strict(&text).map_err(|e| e.to_issue().id(MANIFEST_PATH))?;
        if let Some(found) = value.get("schemaVersion").filter(|v| v.is_number()) {
            if found.as_u64() != Some(SCHEMA_VERSION as u64) {
                return Err(Issue::block(
                    codes::SCHEMA_VERSION_UNSUPPORTED,
                    format!("Manifest hybrid có schemaVersion {found} chưa được hỗ trợ"),
                )
                .id(MANIFEST_PATH)
                .evidence(format!("found={found} supported={SCHEMA_VERSION}")));
            }
        }
        canon::from_value_strict(value).map_err(|e| e.to_issue().id(MANIFEST_PATH))
    }

    /// Ghi manifest dạng JSON chuẩn có thụt lề, nguyên tử.
    pub fn save_manifest(&self, manifest: &HybridManifest) -> Result<(), Issue> {
        let value = canon::to_value_checked(manifest).map_err(|e| e.to_issue().id(MANIFEST_PATH))?;
        write_atomic(
            &self.manifest_path(),
            canon::to_pretty_string(&value).as_bytes(),
        )
    }

    /// Đọc ảnh chụp `project.json` v5 mà không chuẩn hóa hay ghi lại tệp (không qua `Studio::open`).
    pub fn read_v5_snapshot(&self) -> Result<V5Snapshot, Issue> {
        let path = self.v5_project_path();
        let text = fs::read_to_string(&path)
            .map_err(|e| io_issue("Không đọc được project.json v5", &path, &e))?;
        let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
            Issue::block(
                codes::JSON_SYNTAX,
                format!("project.json v5 không phải JSON hợp lệ: {e}"),
            )
            .id(V5_PROJECT_PATH)
        })?;
        V5Snapshot::from_project_value(&value).map_err(|i| i.id(V5_PROJECT_PATH))
    }

    /// Nạp manifest và mọi tài liệu nó ghim. Lỗi manifest là lỗi cứng; đối tượng thiếu, hỏng hoặc
    /// sai schema được gom vào danh sách trả kèm để báo cáo nêu đủ, tài liệu đó bị bỏ khỏi gói.
    pub fn load_bundle(&self) -> Result<(Bundle, Vec<Issue>), Issue> {
        let manifest = self.load_manifest()?;
        let mut issues = Vec::new();
        let mut library = Library::default();
        fn load<T: DeserializeOwned>(
            store: &HybridStore,
            pins: &[Pin],
            into: &mut Vec<T>,
            issues: &mut Vec<Issue>,
        ) {
            let mut seen: Vec<&Digest> = Vec::new();
            for pin in pins {
                if seen.contains(&&pin.digest) {
                    continue;
                }
                seen.push(&pin.digest);
                match store.get_doc(&pin.digest) {
                    Ok(doc) => into.push(doc),
                    Err(mut issue) => {
                        // `ids = [ghim, digest]`: tài liệu trước, đối tượng sau.
                        issue.ids.insert(0, pin.to_string());
                        issues.push(issue);
                    }
                }
            }
        }
        let pins = &manifest.library;
        load(self, &pins.characters, &mut library.characters, &mut issues);
        load(self, &pins.props, &mut library.props, &mut issues);
        load(self, &pins.styles, &mut library.styles, &mut issues);
        load(self, &pins.drawings, &mut library.drawings, &mut issues);
        load(self, &pins.assets, &mut library.assets, &mut issues);
        let take_pins: Vec<Pin> = manifest.scenes.iter().map(|s| s.take.clone()).collect();
        let mut takes = Vec::new();
        load(self, &take_pins, &mut takes, &mut issues);
        let mut drafts = Vec::new();
        load(self, &manifest.drafts, &mut drafts, &mut issues);
        Ok((
            Bundle {
                manifest,
                takes,
                library,
                drafts,
            },
            issues,
        ))
    }

    /// Nạp gói từ đĩa và chạy toàn bộ phép kiểm tĩnh, kể cả liên kết v5.
    ///
    /// Báo cáo có thêm hai phép kiểm của kho: `OBJECT_STORE` (đối tượng thiếu, hỏng, sai schema)
    /// và `V5_PROJECT_READ` (đọc `project.json`). Nếu không đọc được `project.json` thì phép kiểm
    /// đọc là `FAILED` và `V5_LINK` là `NOT_RUN`; không bao giờ coi là đạt. Chỉ lỗi manifest mới
    /// trả `Err`.
    pub fn check(&self) -> Result<ValidationReport, Issue> {
        self.check_for(None)
    }

    /// Như [`HybridStore::check`], thêm cổng quyền `RIGHTS_PURPOSE` cho mục đích `purpose` (ví dụ
    /// `commercial_film` trước khi xuất phim).
    pub fn check_for(&self, purpose: Option<RightPurpose>) -> Result<ValidationReport, Issue> {
        let (bundle, load_issues) = self.load_bundle()?;
        let v5 = self.read_v5_snapshot();
        let mut report = validate::validate_bundle_for(&bundle, v5.as_ref().ok(), purpose);
        report.record(
            CHECK_OBJECT_STORE,
            format!("Đọc và kiểm SHA-256 các đối tượng được ghim dưới {OBJECTS_DIR}"),
            load_issues,
        );
        report.record(
            CHECK_V5_PROJECT_READ,
            format!("Đọc {V5_PROJECT_PATH} của dự án v5 (chỉ đọc)"),
            v5.err().into_iter().collect(),
        );
        let drawings = bundle.library.drawings.len();
        let drafts = bundle.drafts.len();
        if drawings + drafts == 0 {
            report.not_run(
                validate::checks::ART_OBJECTS,
                "Không có tranh hay bản nháp nào nên chưa có ảnh nào để đọc",
            );
        } else {
            report.record(
                validate::checks::ART_OBJECTS,
                format!(
                    "Đọc, kiểm SHA-256 và dò PNG của mọi lớp, mặt nạ ({drawings} tranh) và ảnh \
                     phẳng ({drafts} bản nháp)"
                ),
                self.art_object_issues(&bundle),
            );
        }
        Ok(report)
    }

    /// Lỗi của các ảnh mà tranh và bản nháp trỏ tới: thiếu/hỏng trong kho, không phải PNG RGBA
    /// 8 bit, hoặc khác kích thước canvas.
    pub fn art_object_issues(&self, bundle: &Bundle) -> Vec<Issue> {
        let mut issues = Vec::new();
        let mut probe = |doc: String, part: &str, digest: &Digest, w: u32, h: u32| {
            let at = |i: Issue| i.ids([doc.clone(), part.to_string()]);
            let bytes = match self.get_object(digest) {
                Ok(b) => b,
                Err(i) => {
                    let mut i = at(i);
                    i.ids.truncate(2);
                    issues.push(i.evidence(digest.as_str()));
                    return;
                }
            };
            match crate::art::png::probe_png(&bytes) {
                Err(i) => issues.push(at(i)),
                Ok(info) if info.width != w || info.height != h => issues.push(
                    Issue::block(codes::PNG_SIZE_MISMATCH, "Ảnh trong kho khác kích thước canvas")
                        .ids([doc.clone(), part.to_string()])
                        .evidence(format!(
                            "png={}x{} canvas={w}x{h}",
                            info.width, info.height
                        )),
                ),
                Ok(_) => {}
            }
        };
        for d in &bundle.library.drawings {
            let (w, h) = (d.canvas.width, d.canvas.height);
            for l in &d.layers {
                if let Some(p) = &l.pixels {
                    probe(d.doc_ref().to_string(), &l.id, p, w, h);
                }
            }
            for m in &d.masks {
                if let Some(p) = &m.pixels {
                    probe(d.doc_ref().to_string(), &m.id, p, w, h);
                }
            }
        }
        for d in &bundle.drafts {
            probe(
                d.doc_ref().to_string(),
                "source",
                &d.source,
                d.canvas.width,
                d.canvas.height,
            );
        }
        // Phát lại phát hiện lúc nhập đã lưu trong chỉ mục bộ tranh (Asset.sha256 → "@index").
        for a in &bundle.library.assets {
            let Some(sha) = &a.sha256 else { continue };
            let Ok(bytes) = self.get_object(sha) else { continue };
            let Ok(index) = serde_json::from_slice::<crate::model::ArtSetIndex>(&bytes) else {
                continue;
            };
            if index.schema != crate::model::ARTSET_INDEX_SCHEMA {
                continue;
            }
            for i in index.import_issues {
                let mut i = i.evidence(format!("ghi lúc nhập bộ tranh {}", a.doc_ref()));
                i.check = validate::checks::ART_OBJECTS.to_string();
                issues.push(i);
            }
        }
        issues
    }

    /// Như [`HybridStore::check`] nhưng LUÔN trả báo cáo: manifest không đọc được thành phép kiểm
    /// `MANIFEST_READ` ở trạng thái `FAILED`, các phép kiểm còn lại là `NOT_RUN`. Dùng cho UI và
    /// CLI, nơi cần một kết quả để hiển thị thay vì một lỗi rời.
    pub fn check_report(&self) -> ValidationReport {
        self.check_report_for(None)
    }

    /// Như [`HybridStore::check_report`] với cổng quyền cho mục đích `purpose`.
    pub fn check_report_for(&self, purpose: Option<RightPurpose>) -> ValidationReport {
        match self.check_for(purpose) {
            Ok(mut report) => {
                report.record(
                    CHECK_MANIFEST_READ,
                    format!("Đọc {MANIFEST_PATH} với schema nghiêm"),
                    Vec::new(),
                );
                report
            }
            Err(issue) => {
                let mut report = ValidationReport::default();
                report.record(
                    CHECK_MANIFEST_READ,
                    format!("Đọc {MANIFEST_PATH} với schema nghiêm"),
                    vec![issue],
                );
                let reason = "Manifest hybrid không đọc được nên phép kiểm này chưa chạy";
                for name in validate::checks::STATIC {
                    report.not_run(name, reason);
                }
                for name in [
                    validate::checks::V5_LINK,
                    validate::checks::APPROVAL,
                    validate::checks::RIGHTS_PURPOSE,
                    CHECK_OBJECT_STORE,
                    CHECK_V5_PROJECT_READ,
                    validate::checks::ART_OBJECTS,
                ] {
                    report.not_run(name, reason);
                }
                report.mark_deferred(validate::checks::DEFERRED);
                report
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Fps;
    use crate::fixture::world::{build_world, DiagramMap};
    use crate::issue::CheckStatus;
    use crate::model::{Approval, HybridScene, Take, V5Link};

    /// Thư mục thử riêng cho từng test, tự xóa khi xong.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "studio-hybrid-{name}-{}-{}",
                std::process::id(),
                TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    out.extend(files_under(&p));
                } else {
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    const V5_PROJECT: &str = r#"{
        "version": "5.0", "id": "phim_1", "title": "Trao hộp",
        "settings": {"width": 1920, "height": 1080, "fps": 24},
        "scenes": [{"id": "scene_handoff", "duration": 4.0, "actors": []}]
    }"#;

    /// Ghi fixture trao hộp vào kho và trả manifest đã lưu.
    fn seed(store: &HybridStore) -> HybridManifest {
        let w = build_world(&crate::fixture::transfer(), &DiagramMap::declared()).unwrap();
        let mut m = HybridManifest::new(V5Link {
            project_id: "phim_1".into(),
            title: "Trao hộp".into(),
            fps: Fps::F24,
        });
        for c in &w.characters {
            m.library
                .characters
                .push(store.pin_doc(&c.id, c.version, c).unwrap());
        }
        m.library
            .props
            .push(store.pin_doc(&w.prop.id, w.prop.version, &w.prop).unwrap());
        m.library
            .styles
            .push(store.pin_doc(&w.style.id, w.style.version, &w.style).unwrap());
        m.scenes.push(HybridScene {
            scene_id: "scene_handoff".into(),
            take: store.pin_doc(&w.take.id, w.take.version, &w.take).unwrap(),
            take_range: w.take.range,
            shots: w.shots(),
            beats: vec![],
            approval: Approval::Draft,
            v5_scene_digest: None,
            approved_by: None,
        });
        store.save_manifest(&m).unwrap();
        m
    }

    #[test]
    fn layout_matches_the_documented_paths() {
        let store = HybridStore::new("/phim/demo.studio");
        let d = canon::digest_bytes(b"abc");
        assert_eq!(
            store.manifest_path(),
            Path::new("/phim/demo.studio/hybrid/project.json")
        );
        assert_eq!(
            store.object_path(&d),
            Path::new("/phim/demo.studio/hybrid/objects/sha256/ba").join(d.as_str())
        );
        assert_eq!(d.as_str().len(), 64);
        assert_eq!(
            store.cache_dir(),
            Path::new("/phim/demo.studio/cache/hybrid")
        );
        assert!(!store.cache_dir().starts_with(store.root().join("hybrid")));
        assert_eq!(
            store.v5_project_path(),
            Path::new("/phim/demo.studio/project.json")
        );
    }

    #[test]
    fn objects_are_content_addressed_and_verified() {
        let tmp = TempDir::new("objects");
        let store = HybridStore::new(&tmp.0);
        let d = store.put_object(b"noi dung").unwrap();
        assert_eq!(d, canon::digest_bytes(b"noi dung"));
        assert!(store.has_object(&d));
        assert_eq!(store.get_object(&d).unwrap(), b"noi dung");
        // Ghi lại cùng nội dung: vẫn một tệp, không để lại tệp tạm.
        assert_eq!(store.put_object(b"noi dung").unwrap(), d);
        assert_eq!(files_under(&tmp.0), vec![store.object_path(&d)]);
        let missing = canon::digest_bytes(b"khong co");
        assert_eq!(
            store.get_object(&missing).unwrap_err().code,
            "OBJECT_MISSING"
        );
        // Hỏng trên đĩa: đọc báo OBJECT_CORRUPT, ghi lại thì tự sửa.
        fs::write(store.object_path(&d), b"da bi sua").unwrap();
        let err = store.get_object(&d).unwrap_err();
        assert_eq!(err.code, "OBJECT_CORRUPT");
        assert_eq!(err.ids, vec![d.as_str()]);
        store.put_object(b"noi dung").unwrap();
        assert_eq!(store.get_object(&d).unwrap(), b"noi dung");
    }

    #[test]
    fn atomic_write_replaces_whole_file_and_cleans_up() {
        let tmp = TempDir::new("atomic");
        let path = tmp.0.join("a/b/tep.json");
        write_atomic(&path, b"mot").unwrap();
        write_atomic(&path, b"hai").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hai");
        assert_eq!(files_under(&tmp.0), vec![path.clone()]);
        // Đích là thư mục: đổi tên thất bại, tệp tạm bị dọn, không còn rác.
        let dir_target = tmp.0.join("a/b/thu-muc");
        fs::create_dir_all(dir_target.join("con")).unwrap();
        let err = write_atomic(&dir_target, b"x").unwrap_err();
        assert_eq!(err.code, "IO_ERROR");
        assert_eq!(files_under(&tmp.0), vec![path]);
        assert_eq!(
            write_atomic(Path::new("tep-tran"), b"x").unwrap_err().code,
            "IO_ERROR"
        );
    }

    #[test]
    fn docs_round_trip_with_stable_digest() {
        let tmp = TempDir::new("docs");
        let store = HybridStore::new(&tmp.0);
        let w = build_world(&crate::fixture::transfer(), &DiagramMap::declared()).unwrap();
        let d = store.put_doc(&w.take).unwrap();
        assert_eq!(d, canon::digest_of(&w.take).unwrap());
        let back: Take = store.get_doc(&d).unwrap();
        assert_eq!(back, w.take);
        // Đọc rồi ghi lại cho đúng digest cũ: JSON chuẩn là điểm bất động.
        assert_eq!(store.put_doc(&back).unwrap(), d);
        // Đọc sai kiểu bị schema nghiêm từ chối.
        let err = store
            .get_doc::<crate::model::Character>(&d)
            .unwrap_err();
        assert_eq!(err.code, "SCHEMA_MISMATCH");
        // Số không hữu hạn không bao giờ xuống đĩa.
        let mut bad = w.take.clone();
        bad.contacts[0].tolerance.position = f64::NAN;
        assert_eq!(store.put_doc(&bad).unwrap_err().code, "NON_FINITE_NUMBER");
        let raw = store.put_object(b"\xff\xfe").unwrap();
        assert_eq!(store.get_doc::<Take>(&raw).unwrap_err().code, "JSON_SYNTAX");
    }

    #[test]
    fn manifest_round_trips_and_rejects_unknown_fields() {
        let tmp = TempDir::new("manifest");
        let store = HybridStore::new(&tmp.0);
        assert!(!store.has_manifest());
        assert_eq!(store.load_manifest().unwrap_err().code, "OBJECT_MISSING");
        let m = seed(&store);
        assert!(store.has_manifest());
        assert_eq!(store.load_manifest().unwrap(), m);
        let text = fs::read_to_string(store.manifest_path()).unwrap();
        assert!(text.starts_with("{\n  \"library\""), "{text}");
        assert!(text.ends_with("}\n"));
        // Ghi lại không đổi byte nào.
        store.save_manifest(&m).unwrap();
        assert_eq!(fs::read_to_string(store.manifest_path()).unwrap(), text);
        let extra = text.replacen(
            "\"schemaVersion\"",
            "\"futureField\": 1,\n  \"schemaVersion\"",
            1,
        );
        fs::write(store.manifest_path(), extra).unwrap();
        let err = store.load_manifest().unwrap_err();
        assert_eq!(err.code, "SCHEMA_MISMATCH");
        assert_eq!(err.ids, vec![MANIFEST_PATH]);
        fs::write(store.manifest_path(), "{\"schemaVersion\": 1,").unwrap();
        assert_eq!(store.load_manifest().unwrap_err().code, "JSON_SYNTAX");
    }

    /// Manifest của phiên bản schema khác (kể cả khi hình dạng đã đổi) phải báo đúng lý do là
    /// phiên bản, không phải `SCHEMA_MISMATCH` chung chung.
    #[test]
    fn unsupported_schema_version_is_named_before_shape_errors() {
        let tmp = TempDir::new("version");
        let store = HybridStore::new(&tmp.0);
        seed(&store);
        let text = fs::read_to_string(store.manifest_path()).unwrap();
        let current = format!("\"schemaVersion\": {SCHEMA_VERSION}");
        assert!(text.contains(&current));
        // Phiên bản tương lai với một trường mà bản này chưa biết.
        let future = text
            .replacen(&current, "\"schemaVersion\": 99", 1)
            .replacen("\"scenes\"", "\"renderFarm\": {},\n  \"scenes\"", 1);
        fs::write(store.manifest_path(), future).unwrap();
        let err = store.load_manifest().unwrap_err();
        assert_eq!(err.code, "SCHEMA_VERSION_UNSUPPORTED");
        assert_eq!(err.ids, vec![MANIFEST_PATH]);
        assert_eq!(err.evidence, vec![format!("found=99 supported={SCHEMA_VERSION}")]);
        let report = store.check_report();
        assert_eq!(report.badge(), CheckStatus::Failed);
        assert!(report.has_code("SCHEMA_VERSION_UNSUPPORTED"));
        // Phiên bản cũ hơn cũng vậy; schemaVersion sai kiểu thì là lỗi schema.
        fs::write(store.manifest_path(), text.replacen(&current, "\"schemaVersion\": 0", 1)).unwrap();
        assert_eq!(store.load_manifest().unwrap_err().code, "SCHEMA_VERSION_UNSUPPORTED");
        fs::write(store.manifest_path(), text.replacen(&current, "\"schemaVersion\": \"1\"", 1))
            .unwrap();
        assert_eq!(store.load_manifest().unwrap_err().code, "SCHEMA_MISMATCH");
    }

    #[test]
    fn versioned_documents_pin_themselves() {
        let tmp = TempDir::new("pin");
        let store = HybridStore::new(&tmp.0);
        let w = build_world(&crate::fixture::transfer(), &DiagramMap::declared()).unwrap();
        let pin = store.pin(&w.take).unwrap();
        assert_eq!(pin.to_string(), "transfer@1");
        assert_eq!(pin, store.pin_doc("transfer", 1, &w.take).unwrap());
        assert_eq!(store.get_doc::<Take>(&pin.digest).unwrap(), w.take);
        assert_eq!(store.pin(&w.prop).unwrap().to_string(), "box@1");
    }

    #[test]
    fn bundle_loads_validates_and_links_to_v5_without_touching_it() {
        let tmp = TempDir::new("bundle");
        let store = HybridStore::new(&tmp.0);
        fs::write(store.v5_project_path(), V5_PROJECT).unwrap();
        seed(&store);
        let (bundle, issues) = store.load_bundle().unwrap();
        assert!(issues.is_empty(), "{issues:#?}");
        assert_eq!(
            (bundle.takes.len(), bundle.library.characters.len(), bundle.library.props.len()),
            (1, 2, 1)
        );
        let v5 = store.read_v5_snapshot().unwrap();
        assert_eq!((v5.project_id.as_str(), v5.fps, v5.scenes.len()), ("phim_1", 24, 1));
        let report = validate::validate_bundle(&bundle, Some(&v5));
        assert!(!report.has_blocking(), "{:#?}", report.issues);
        assert_eq!(
            report.check(validate::checks::V5_LINK).unwrap().status,
            CheckStatus::Validated
        );
        // project.json v5 không bị đụng tới, kể cả khoảng trắng.
        assert_eq!(fs::read_to_string(store.v5_project_path()).unwrap(), V5_PROJECT);
        // Chỉ có manifest và đối tượng dưới hybrid/, không có tệp tạm.
        let files = files_under(&tmp.0.join("hybrid"));
        assert_eq!(files.len(), 1 + 5);
        assert!(files
            .iter()
            .all(|f| !f.file_name().unwrap().to_str().unwrap().starts_with('.')));
        assert!(!store.cache_dir().exists());

        // v5 đổi fps và độ dài cảnh: link lệch được báo, dữ liệu hybrid không bị sửa ngầm.
        let changed = V5_PROJECT
            .replace("\"fps\": 24", "\"fps\": 30")
            .replace("4.0", "5.0");
        fs::write(store.v5_project_path(), changed).unwrap();
        let v5 = store.read_v5_snapshot().unwrap();
        let report = validate::validate_bundle(&bundle, Some(&v5));
        assert!(report.has_code("LINK_FPS_MISMATCH") && report.has_code("LINK_DURATION_MISMATCH"));
        assert_eq!(
            report.check(validate::checks::V5_LINK).unwrap().status,
            CheckStatus::Failed
        );
        fs::write(store.v5_project_path(), "khong phai json").unwrap();
        assert_eq!(store.read_v5_snapshot().unwrap_err().code, "JSON_SYNTAX");
        fs::remove_file(store.v5_project_path()).unwrap();
        assert_eq!(store.read_v5_snapshot().unwrap_err().code, "IO_ERROR");
    }

    #[test]
    fn check_runs_everything_from_disk_and_never_passes_silently() {
        let tmp = TempDir::new("check");
        let store = HybridStore::new(&tmp.0);
        assert_eq!(store.check().unwrap_err().code, "OBJECT_MISSING");
        // `check_report` luôn trả báo cáo: manifest hỏng là FAILED, phần còn lại NOT_RUN.
        let broken = store.check_report();
        assert_eq!(broken.badge(), CheckStatus::Failed);
        assert_eq!(broken.check(CHECK_MANIFEST_READ).unwrap().status, CheckStatus::Failed);
        assert_eq!(broken.issues[0].code, "OBJECT_MISSING");
        assert_eq!(broken.check(validate::checks::CONTACTS).unwrap().status, CheckStatus::NotRun);
        assert_eq!(broken.check(CHECK_OBJECT_STORE).unwrap().status, CheckStatus::NotRun);
        fs::write(store.v5_project_path(), V5_PROJECT).unwrap();
        let m = seed(&store);
        let report = store.check().unwrap();
        let status = |r: &ValidationReport, name: &str| r.check(name).unwrap().status;
        assert!(!report.has_blocking(), "{:#?}", report.issues);
        assert_eq!(status(&report, CHECK_OBJECT_STORE), CheckStatus::Validated);
        assert_eq!(status(&report, CHECK_V5_PROJECT_READ), CheckStatus::Validated);
        assert_eq!(status(&report, validate::checks::V5_LINK), CheckStatus::Validated);
        // Fixture chưa có tranh; các phép cần bộ giải vẫn hiện là NOT_RUN.
        assert_eq!(report.badge(), CheckStatus::NeedDrawing);
        // NOT_RUN: các phép cần bộ giải/camera/renderer, cùng 6 phép chưa có đối tượng để kiểm
        // (tranh, tài sản, nhịp kể, cảnh đã duyệt, mục đích sử dụng, ảnh của tranh).
        assert_eq!(report.not_run_checks().len(), validate::checks::DEFERRED.len() + 6);
        assert_eq!(
            status(&report, validate::checks::ART_OBJECTS),
            CheckStatus::NotRun
        );
        let full = store.check_report();
        assert_eq!(status(&full, CHECK_MANIFEST_READ), CheckStatus::Validated);
        assert_eq!(full.checks.len(), report.checks.len() + 1);
        // Mất project.json: đọc v5 FAILED, liên kết NOT_RUN.
        fs::remove_file(store.v5_project_path()).unwrap();
        let report = store.check().unwrap();
        assert_eq!(status(&report, CHECK_V5_PROJECT_READ), CheckStatus::Failed);
        assert_eq!(status(&report, validate::checks::V5_LINK), CheckStatus::NotRun);
        assert_eq!(report.badge(), CheckStatus::Failed);
        // Mất một đối tượng: kho FAILED và tham chiếu FAILED.
        fs::write(store.v5_project_path(), V5_PROJECT).unwrap();
        fs::remove_file(store.object_path(&m.library.styles[0].digest)).unwrap();
        let report = store.check().unwrap();
        assert_eq!(status(&report, CHECK_OBJECT_STORE), CheckStatus::Failed);
        assert_eq!(status(&report, validate::checks::REFERENCES), CheckStatus::Failed);
        assert!(report.has_code("OBJECT_MISSING") && report.has_code("BAD_REFERENCE"));
    }

    #[test]
    fn bundle_reports_missing_and_corrupt_objects() {
        let tmp = TempDir::new("broken");
        let store = HybridStore::new(&tmp.0);
        let m = seed(&store);
        fs::remove_file(store.object_path(&m.library.props[0].digest)).unwrap();
        fs::write(store.object_path(&m.scenes[0].take.digest), b"{}").unwrap();
        let (bundle, issues) = store.load_bundle().unwrap();
        let mut codes: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
        codes.sort();
        assert_eq!(codes, vec!["OBJECT_CORRUPT", "OBJECT_MISSING"]);
        // `ids = [ghim, digest]`: tài liệu đứng trước, đối tượng đứng sau.
        for i in &issues {
            assert_eq!(i.ids.len(), 2, "{i:?}");
            assert!(i.ids[0].contains('@') && i.ids[1].len() == 64, "{:?}", i.ids);
        }
        assert!(issues.iter().any(|i| i.ids[0] == "box@1"));
        assert!(bundle.takes.is_empty() && bundle.library.props.is_empty());
        // Gói thiếu tài liệu không bao giờ được báo đạt.
        let report = validate::validate_bundle(&bundle, None);
        assert!(report.has_blocking());
        assert_eq!(report.badge(), CheckStatus::Failed);
    }
}
