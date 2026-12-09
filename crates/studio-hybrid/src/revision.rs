//! Lịch sử revision bất biến của dự án hybrid và đường ghi duy nhất của nó.
//!
//! # Bố cục
//!
//! - Mỗi trạng thái manifest ([`HybridManifest::state`], tức manifest bỏ con trỏ `revision`) được
//!   lưu làm đối tượng trong kho theo SHA-256; tài liệu mới (take, nhân vật…) cũng vậy.
//! - Mỗi revision là một bản ghi [`Revision`] bất biến trong kho; ID = SHA-256 của bản ghi. Bản ghi
//!   trỏ cha, nên lịch sử là chuỗi chỉ nối thêm.
//! - Con trỏ hiện hành là trường `revision` của `hybrid/project.json`. Manifest được ghi nguyên tử
//!   (tệp tạm + đổi tên) SAU khi mọi đối tượng đã nằm trên đĩa, nên lỗi I/O hay hủy giữa chừng chỉ
//!   để lại đối tượng mồ côi vô hại; revision hiện hành không bao giờ trỏ tới thứ chưa ghi xong.
//!
//! # Một writer
//!
//! [`apply`] và [`revert`] giữ [`crate::store::WriterLock`] suốt từ lúc đọc tới lúc ghi; người thứ
//! hai nhận `PROJECT_LOCKED` ngay. Người tới sau khi người trước đã ghi xong thì đọc trạng thái mới
//! và bản vá dựa trên base cũ bị cổng từ chối bằng `PATCH_STALE`. Trước khi ghi manifest, byte
//! manifest được đọc lại và so với lúc đầu (so-và-đổi) để bắt đường ghi không giữ khóa
//! (`REVISION_CONFLICT`).
//!
//! # Hoàn tác và duyệt
//!
//! Hoàn tác tạo revision MỚI có trạng thái `after` bằng trạng thái của một revision trước; lịch sử
//! không bị xóa và hoạt động sau khi mở lại dự án vì mọi thứ được đọc từ đĩa. Revision đã duyệt
//! không bao giờ bị ghi đè: bản ghi và trạng thái là đối tượng bất biến; bản vá đổi nội dung một
//! cảnh đã duyệt thì trạng thái MỚI đưa cảnh đó về `review` (bỏ dấu duyệt), còn revision đã duyệt
//! vẫn nguyên trong lịch sử và lấy lại được bằng hoàn tác.
//!
//! Thời điểm (`at`) do người gọi truyền vào; crate không đọc đồng hồ.
use crate::canon;
use crate::ids::{Digest, Pin};
use crate::issue::{codes, Issue};
use crate::model::{HybridManifest, Patch, Revision, RevisionChange, RevisionKind, V5Snapshot};
use crate::patch::{preview_patch, PatchPreview};
use crate::store::{HybridStore, MANIFEST_PATH};
use std::collections::BTreeMap;

/// Ai, khi nào, vì sao: phần do người gọi cung cấp của một revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionMeta {
    pub author: String,
    /// ISO-8601, do người gọi cung cấp.
    pub at: String,
    pub note: String,
}

/// Một revision cùng ID (digest của bản ghi).
#[derive(Debug, Clone, PartialEq)]
pub struct RevisionEntry {
    pub id: Digest,
    pub record: Revision,
}

/// Trạng thái hiện hành đọc từ đĩa.
#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    pub manifest: HybridManifest,
    /// Byte manifest đúng như trên đĩa (cho so-và-đổi).
    pub raw: Vec<u8>,
    /// Digest trạng thái của manifest hiện hành.
    pub state: Digest,
    /// Revision mà manifest trỏ tới, nếu có.
    pub head: Option<RevisionEntry>,
    /// Manifest đã bị đổi ngoài đường revision (trạng thái khác `head.after`) hoặc chưa có lịch sử.
    pub drift: bool,
}

/// Kết quả ghi một revision.
#[derive(Debug, Clone, PartialEq)]
pub struct Committed {
    /// Revision ghi nhận trạng thái chưa có bản ghi (lần đầu hoặc sau khi manifest bị đổi ngoài
    /// đường revision), tạo trước revision chính.
    pub snapshot: Option<RevisionEntry>,
    pub revision: RevisionEntry,
}

/// Áp bản vá bị từ chối (xem trước có lỗi chặn) hoặc thất bại (khóa, I/O, xung đột).
#[derive(Debug, Clone, PartialEq)]
pub enum ApplyError {
    /// Cổng bản vá hoặc phép xem trước có lỗi chặn; không ghi gì.
    Rejected(Box<PatchPreview>),
    /// Không ghi được; revision hiện hành giữ nguyên.
    Failed(Issue),
}

impl ApplyError {
    /// Lỗi chính: lỗi chặn đầu tiên của xem trước, hoặc lỗi thất bại.
    pub fn issue(&self) -> Issue {
        match self {
            ApplyError::Failed(i) => i.clone(),
            ApplyError::Rejected(p) => p
                .issues
                .iter()
                .find(|i| i.severity == crate::issue::Severity::Block)
                .cloned()
                .unwrap_or_else(|| Issue::block(codes::PATCH_RESULT_INVALID, "Bản vá bị từ chối")),
        }
    }
}

fn digest(doc: &impl serde::Serialize) -> Result<Digest, Issue> {
    canon::digest_of(doc).map_err(|e| e.to_issue())
}

/// Digest trạng thái của manifest (bỏ con trỏ `revision`).
pub fn state_digest(m: &HybridManifest) -> Result<Digest, Issue> {
    digest(&m.state())
}

/// Đọc một bản ghi revision; `REVISION_NOT_FOUND` nếu không có trong kho.
pub fn read_revision(store: &HybridStore, id: &Digest) -> Result<Revision, Issue> {
    store.get_doc::<Revision>(id).map_err(|i| {
        if i.code == codes::OBJECT_MISSING {
            Issue::block(codes::REVISION_NOT_FOUND, "Không có revision này trong kho")
                .id(id.as_str())
        } else {
            i
        }
    })
}

/// Đọc trạng thái manifest đã lưu của một digest trạng thái.
pub fn read_state(store: &HybridStore, state: &Digest) -> Result<HybridManifest, Issue> {
    store.get_doc::<HybridManifest>(state)
}

/// Đọc trạng thái hiện hành.
pub fn read_head(store: &HybridStore) -> Result<Head, Issue> {
    let path = store.manifest_path();
    let raw = std::fs::read(&path).map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            codes::OBJECT_MISSING
        } else {
            codes::IO_ERROR
        };
        Issue::block(code, format!("Không đọc được manifest hybrid: {e}")).id(MANIFEST_PATH)
    })?;
    let manifest = store.load_manifest()?;
    let state = state_digest(&manifest)?;
    let head = match &manifest.revision {
        Some(id) => Some(RevisionEntry {
            id: id.clone(),
            record: read_revision(store, id)?,
        }),
        None => None,
    };
    let drift = head.as_ref().is_none_or(|h| h.record.after != state);
    Ok(Head {
        manifest,
        raw,
        state,
        head,
        drift,
    })
}

/// Lịch sử từ revision hiện hành lùi về gốc (mới nhất trước), tối đa `limit` mục.
pub fn history(store: &HybridStore, limit: Option<usize>) -> Result<(Head, Vec<RevisionEntry>), Issue> {
    let head = read_head(store)?;
    let mut out = Vec::new();
    let mut next = head.head.as_ref().map(|h| h.id.clone());
    while let Some(id) = next {
        if limit.is_some_and(|n| out.len() >= n) {
            break;
        }
        let record = read_revision(store, &id)?;
        next = record.parent.clone();
        out.push(RevisionEntry { id, record });
    }
    Ok((head, out))
}

fn pins_of(m: &HybridManifest) -> BTreeMap<(String, String), Digest> {
    let mut out = BTreeMap::new();
    for s in &m.scenes {
        out.insert(("takes".to_string(), s.take.to_string()), s.take.digest.clone());
    }
    for (group, pins) in m.library.groups() {
        for p in pins {
            out.insert((group.to_string(), p.to_string()), p.digest.clone());
        }
    }
    for p in &m.drafts {
        out.insert(("drafts".to_string(), p.to_string()), p.digest.clone());
    }
    for s in &m.scenes {
        if let Ok(d) = digest(s) {
            out.insert(("scenes".to_string(), s.scene_id.clone()), d);
        }
    }
    out
}

/// Tài liệu đổi digest giữa hai trạng thái manifest (ghim take, ghim thư viện, bản nháp, cảnh).
pub fn state_changes(before: Option<&HybridManifest>, after: &HybridManifest) -> Vec<RevisionChange> {
    let a = before.map(pins_of).unwrap_or_default();
    let b = pins_of(after);
    let mut keys: Vec<&(String, String)> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| a.get(*k) != b.get(*k))
        .map(|k| RevisionChange {
            group: k.0.clone(),
            id: k.1.clone(),
            before: a.get(k).cloned(),
            after: b.get(k).cloned(),
        })
        .collect()
}

/// Mọi đối tượng mà một trạng thái ghim phải có trong kho.
fn missing_objects(store: &HybridStore, m: &HybridManifest) -> Vec<String> {
    let mut pins: Vec<&Pin> = m.scenes.iter().map(|s| &s.take).collect();
    for (_, list) in m.library.groups() {
        pins.extend(list.iter());
    }
    pins.extend(m.drafts.iter());
    pins.into_iter()
        .filter(|p| !store.has_object(&p.digest))
        .map(|p| format!("{p} {}", p.digest))
        .collect()
}

/// Ghi một revision: (nếu cần) revision ghi nhận trạng thái chưa có bản ghi, trạng thái mới, bản
/// ghi mới, rồi so-và-đổi và ghi manifest nguyên tử. Người gọi giữ khóa ghi.
fn commit(
    store: &HybridStore,
    head: &Head,
    next: &HybridManifest,
    kind: RevisionKind,
    patch: Option<&Patch>,
    restores: Option<Digest>,
    approval_reset: Vec<String>,
    meta: &RevisionMeta,
) -> Result<Committed, Issue> {
    let mut parent = head.head.clone();
    let mut snapshot = None;
    if head.drift {
        let prev_state = match &parent {
            Some(p) => Some(read_state(store, &p.record.after)?),
            None => None,
        };
        let current = head.manifest.state();
        let after = store.put_doc(&current)?;
        let record = Revision {
            seq: parent.as_ref().map_or(1, |p| p.record.seq + 1),
            kind: RevisionKind::Snapshot,
            parent: parent.as_ref().map(|p| p.id.clone()),
            before: parent.as_ref().map(|p| p.record.after.clone()),
            after,
            patch: None,
            patch_id: None,
            restores: None,
            changes: state_changes(prev_state.as_ref(), &current),
            approval_reset: Vec::new(),
            author: meta.author.clone(),
            at: meta.at.clone(),
            note: "Ghi nhận trạng thái chưa có revision".to_string(),
        };
        let id = store.put_doc(&record)?;
        let entry = RevisionEntry { id, record };
        snapshot = Some(entry.clone());
        parent = Some(entry);
    }
    let state = next.state();
    let after = store.put_doc(&state)?;
    let patch_digest = match patch {
        Some(p) => Some(store.put_doc(p)?),
        None => None,
    };
    let record = Revision {
        seq: parent.as_ref().map_or(1, |p| p.record.seq + 1),
        kind,
        parent: parent.as_ref().map(|p| p.id.clone()),
        before: Some(head.state.clone()),
        after,
        patch: patch_digest,
        patch_id: patch.map(|p| p.id.clone()),
        restores,
        changes: state_changes(Some(&head.manifest.state()), &state),
        approval_reset,
        author: meta.author.clone(),
        at: meta.at.clone(),
        note: meta.note.clone(),
    };
    let id = store.put_doc(&record)?;
    // So-và-đổi: manifest không được đổi kể từ lúc đọc.
    let now = std::fs::read(store.manifest_path()).map_err(|e| {
        Issue::block(codes::IO_ERROR, format!("Không đọc lại được manifest: {e}")).id(MANIFEST_PATH)
    })?;
    if now != head.raw {
        return Err(Issue::block(
            codes::REVISION_CONFLICT,
            "Manifest hybrid bị đổi giữa lúc đọc và lúc ghi (một đường ghi không giữ khóa); không \
             ghi gì",
        )
        .id(MANIFEST_PATH));
    }
    let mut manifest = state;
    manifest.revision = Some(id.clone());
    store.save_manifest(&manifest)?;
    Ok(Committed {
        snapshot,
        revision: RevisionEntry { id, record },
    })
}

/// Áp bản vá và ghi revision mới. Giữ khóa ghi suốt quá trình. Xem trước có lỗi chặn (base cũ,
/// chạm khóa, lan ra ngoài phạm vi, lỗi chặn mới…) → [`ApplyError::Rejected`]; khóa bận, I/O,
/// xung đột → [`ApplyError::Failed`]. Trong mọi trường hợp lỗi, manifest và revision hiện hành
/// giữ nguyên.
pub fn apply(
    store: &HybridStore,
    patch: &Patch,
    meta: &RevisionMeta,
) -> Result<(Committed, PatchPreview), ApplyError> {
    let _lock = store
        .lock_writer(&format!("apply {} ({})", patch.id, meta.author))
        .map_err(ApplyError::Failed)?;
    let head = read_head(store).map_err(ApplyError::Failed)?;
    let (bundle, load_issues) = store.load_bundle().map_err(ApplyError::Failed)?;
    if let Some(first) = load_issues.first() {
        let mut i = first.clone();
        i.evidence
            .extend(load_issues.iter().skip(1).map(|x| format!("{}: {}", x.code, x.message)));
        return Err(ApplyError::Failed(i));
    }
    let v5: Option<V5Snapshot> = store.read_v5_snapshot().ok();
    let preview = preview_patch(&bundle, patch, v5.as_ref());
    let Some(applied) = preview.applied.clone().filter(|_| preview.applicable) else {
        return Err(ApplyError::Rejected(Box::new(preview)));
    };
    // Lưu mọi tài liệu mới trước; digest phải trùng ghim mà manifest mới sẽ trỏ tới.
    for t in &applied.bundle.takes {
        let d = digest(t).map_err(ApplyError::Failed)?;
        if !store.has_object(&d) {
            let got = store.put_doc(t).map_err(ApplyError::Failed)?;
            debug_assert_eq!(got, d);
        }
    }
    for c in &applied.bundle.library.characters {
        let d = digest(c).map_err(ApplyError::Failed)?;
        if !store.has_object(&d) {
            store.put_doc(c).map_err(ApplyError::Failed)?;
        }
    }
    let missing = missing_objects(store, &applied.bundle.manifest);
    if !missing.is_empty() {
        let mut i = Issue::block(
            codes::OBJECT_MISSING,
            "Trạng thái mới ghim tài liệu chưa có trong kho; không ghi manifest",
        );
        i.evidence = missing;
        return Err(ApplyError::Failed(i));
    }
    let committed = commit(
        store,
        &head,
        &applied.bundle.manifest,
        RevisionKind::Patch,
        Some(patch),
        None,
        applied.approval_reset.clone(),
        meta,
    )
    .map_err(ApplyError::Failed)?;
    Ok((committed, preview))
}

/// Hoàn tác bằng một revision MỚI. `to = None`: quay về trạng thái trước revision hiện hành (hoặc
/// trước thay đổi chưa có bản ghi, nếu manifest bị đổi ngoài đường revision). `to = Some(id)`: lấy
/// lại trạng thái sau revision `id`, phải nằm trong lịch sử hiện hành.
pub fn revert(
    store: &HybridStore,
    to: Option<&Digest>,
    meta: &RevisionMeta,
) -> Result<Committed, Issue> {
    let _lock = store.lock_writer(&format!("revert ({})", meta.author))?;
    let head = read_head(store)?;
    let Some(current) = &head.head else {
        return Err(Issue::block(
            codes::REVISION_NOT_FOUND,
            "Dự án chưa có lịch sử revision nên không có gì để hoàn tác",
        )
        .id(MANIFEST_PATH));
    };
    let (target, restores) = match to {
        Some(id) => {
            let mut cursor = Some(current.id.clone());
            let mut found = None;
            while let Some(c) = cursor {
                let rec = read_revision(store, &c)?;
                if c == *id {
                    found = Some(rec);
                    break;
                }
                cursor = rec.parent;
            }
            let rec = found.ok_or_else(|| {
                Issue::block(
                    codes::REVISION_NOT_FOUND,
                    "Revision không nằm trong lịch sử hiện hành",
                )
                .id(id.as_str())
            })?;
            (rec.after, Some(id.clone()))
        }
        None if head.drift => (current.record.after.clone(), Some(current.id.clone())),
        None => match &current.record.before {
            Some(before) => (before.clone(), current.record.parent.clone()),
            None => {
                return Err(Issue::block(
                    codes::REVISION_NOT_FOUND,
                    "Revision hiện hành là gốc của lịch sử; không còn gì để hoàn tác",
                )
                .id(current.id.as_str()))
            }
        },
    };
    let state = read_state(store, &target)?;
    let missing = missing_objects(store, &state);
    if !missing.is_empty() {
        let mut i = Issue::block(
            codes::OBJECT_MISSING,
            "Trạng thái cần lấy lại ghim tài liệu không còn trong kho",
        )
        .id(target.as_str());
        i.evidence = missing;
        return Err(i);
    }
    commit(
        store,
        &head,
        &state,
        RevisionKind::Revert,
        None,
        restores,
        Vec::new(),
        meta,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Approval, ApprovalStamp};
    use crate::patch::tests::{arc_patch, handoff_bundle};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static N: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "studio-hybrid-rev-{name}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Ghi gói T03 xuống `dir` như `hybrid fixture` (chưa có lịch sử revision).
    fn seed(dir: &Path, approved: bool) -> HybridStore {
        let store = HybridStore::new(dir);
        let mut b = handoff_bundle();
        for t in &b.takes {
            store.put_doc(t).unwrap();
        }
        for c in &b.library.characters {
            store.put_doc(c).unwrap();
        }
        for p in &b.library.props {
            store.put_doc(p).unwrap();
        }
        for s in &b.library.styles {
            store.put_doc(s).unwrap();
        }
        if approved {
            b.manifest.scenes[0].approval = Approval::Approved;
            b.manifest.scenes[0].approved_by = Some(ApprovalStamp {
                by: "nguoi-duyet".into(),
                at: "2026-12-09T10:00:00Z".into(),
                note: String::new(),
            });
        }
        store.save_manifest(&b.manifest).unwrap();
        store
    }

    fn meta(at: &str) -> RevisionMeta {
        RevisionMeta {
            author: "test".into(),
            at: at.into(),
            note: String::new(),
        }
    }

    fn manifest_bytes(store: &HybridStore) -> Vec<u8> {
        std::fs::read(store.manifest_path()).unwrap()
    }

    fn current_patch(store: &HybridStore) -> Patch {
        let (b, _) = store.load_bundle().unwrap();
        arc_patch(&b, 12, 36, 0.05)
    }

    #[test]
    fn apply_then_revert_restores_the_original_digest_even_after_reopening() {
        let dir = TempDir::new("apply-revert");
        let store = seed(&dir.0, false);
        let original = state_digest(&store.load_manifest().unwrap()).unwrap();
        let original_take = store.load_manifest().unwrap().scenes[0].take.clone();
        let patch = current_patch(&store);
        let (c, preview) = apply(&store, &patch, &meta("2026-12-09T10:00:00Z")).unwrap();
        assert!(preview.applicable);
        // Lần đầu: một revision ghi nhận trạng thái gốc rồi revision của bản vá.
        let snap = c.snapshot.as_ref().unwrap();
        assert_eq!((snap.record.seq, snap.record.kind), (1, RevisionKind::Snapshot));
        assert_eq!(snap.record.after, original);
        assert_eq!((c.revision.record.seq, c.revision.record.kind), (2, RevisionKind::Patch));
        assert_eq!(c.revision.record.before.as_ref(), Some(&original));
        assert_eq!(c.revision.record.patch_id.as_deref(), Some("nang-hop"));
        assert!(c.revision.record.changes.iter().any(|x| x.group == "takes"));
        let m = store.load_manifest().unwrap();
        assert_eq!(m.revision.as_ref(), Some(&c.revision.id));
        assert_ne!(state_digest(&m).unwrap(), original);
        assert_ne!(m.scenes[0].take.digest, original_take.digest);
        // Bản ghi là đối tượng bất biến: ID là digest của chính nó.
        assert_eq!(canon::digest_of(&c.revision.record).unwrap(), c.revision.id);
        // Mở lại dự án từ đĩa (kho mới, cùng thư mục) rồi hoàn tác.
        drop(store);
        let reopened = HybridStore::new(&dir.0);
        let r = revert(&reopened, None, &meta("2026-12-09T10:05:00Z")).unwrap();
        assert!(r.snapshot.is_none());
        assert_eq!(r.revision.record.kind, RevisionKind::Revert);
        assert_eq!(r.revision.record.seq, 3);
        assert_eq!(r.revision.record.restores.as_ref(), Some(&snap.id));
        let m = reopened.load_manifest().unwrap();
        assert_eq!(state_digest(&m).unwrap(), original);
        assert_eq!(m.scenes[0].take, original_take);
        // Lịch sử không bị xóa: ba revision, mới nhất trước.
        let (head, list) = history(&reopened, None).unwrap();
        assert!(!head.drift);
        let kinds: Vec<RevisionKind> = list.iter().map(|e| e.record.kind).collect();
        assert_eq!(
            kinds,
            vec![RevisionKind::Revert, RevisionKind::Patch, RevisionKind::Snapshot]
        );
        // Gói nạp lại sạch: take gốc đọc được từ kho.
        let (b, load) = reopened.load_bundle().unwrap();
        assert!(load.is_empty());
        assert_eq!(canon::digest_of(&b.takes[0]).unwrap(), original_take.digest);
        // Hoàn tác lần nữa = làm lại bản vá (lấy lại trạng thái sau revision 2).
        let redo = revert(&reopened, None, &meta("2026-12-09T10:06:00Z")).unwrap();
        assert_eq!(redo.revision.record.after, c.revision.record.after);
        // Lấy lại đích danh trạng thái gốc.
        let back = revert(&reopened, Some(&snap.id), &meta("2026-12-09T10:07:00Z")).unwrap();
        assert_eq!(back.revision.record.after, original);
        let unknown = revert(
            &reopened,
            Some(&canon::digest_bytes(b"khong co")),
            &meta("2026-12-09T10:08:00Z"),
        )
        .unwrap_err();
        assert_eq!(unknown.code, codes::REVISION_NOT_FOUND);
    }

    #[test]
    fn stale_and_locked_patches_leave_the_revision_untouched() {
        let dir = TempDir::new("stale");
        let store = seed(&dir.0, false);
        let patch = current_patch(&store);
        apply(&store, &patch, &meta("t1")).unwrap();
        let bytes = manifest_bytes(&store);
        // Cùng bản vá lần nữa: base đã cũ.
        let err = apply(&store, &patch, &meta("t2")).unwrap_err();
        assert_eq!(err.issue().code, codes::PATCH_STALE);
        assert!(matches!(err, ApplyError::Rejected(_)));
        assert_eq!(manifest_bytes(&store), bytes);
        // Chạm khóa [0, 12).
        let locked = {
            let (b, _) = store.load_bundle().unwrap();
            arc_patch(&b, 10, 17, 0.05)
        };
        let err = apply(&store, &locked, &meta("t3")).unwrap_err();
        assert_eq!(err.issue().code, codes::PATCH_LOCKED);
        assert_eq!(manifest_bytes(&store), bytes);
    }

    #[test]
    fn a_held_writer_lock_refuses_other_writers() {
        let dir = TempDir::new("lock");
        let store = seed(&dir.0, false);
        let bytes = manifest_bytes(&store);
        let held = store.lock_writer("test giữ khóa").unwrap();
        let err = apply(&store, &current_patch(&store), &meta("t1")).unwrap_err();
        let issue = err.issue();
        assert_eq!(issue.code, codes::PROJECT_LOCKED);
        assert!(issue.evidence[0].contains("test giữ khóa"), "{issue:?}");
        assert_eq!(
            revert(&store, None, &meta("t2")).unwrap_err().code,
            codes::PROJECT_LOCKED
        );
        assert_eq!(manifest_bytes(&store), bytes);
        drop(held);
        apply(&store, &current_patch(&store), &meta("t3")).unwrap();
    }

    #[test]
    fn two_competing_writers_exactly_one_wins() {
        for round in 0..4 {
            let dir = TempDir::new(&format!("race-{round}"));
            let store = seed(&dir.0, false);
            let patch = current_patch(&store);
            let barrier = std::sync::Barrier::new(2);
            let results: Vec<Result<(), Issue>> = std::thread::scope(|s| {
                let hs: Vec<_> = (0..2)
                    .map(|k| {
                        let (store, patch, barrier) = (store.clone(), patch.clone(), &barrier);
                        s.spawn(move || {
                            barrier.wait();
                            apply(&store, &patch, &meta(&format!("t{k}")))
                                .map(|_| ())
                                .map_err(|e| e.issue())
                        })
                    })
                    .collect();
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let wins = results.iter().filter(|r| r.is_ok()).count();
            assert_eq!(wins, 1, "vòng {round}: {results:?}");
            let lost = results.iter().find_map(|r| r.as_ref().err()).unwrap();
            assert!(
                [codes::PROJECT_LOCKED, codes::PATCH_STALE].contains(&lost.code.as_str()),
                "{lost:?}"
            );
            let (_, list) = history(&store, None).unwrap();
            assert_eq!(list.len(), 2, "snapshot + đúng một bản vá");
        }
    }

    #[test]
    fn io_failure_mid_apply_keeps_the_current_revision() {
        let dir = TempDir::new("io");
        let store = seed(&dir.0, false);
        let patch = current_patch(&store);
        // Revision đầu để có con trỏ hiện hành.
        apply(&store, &patch, &meta("t1")).unwrap();
        let bytes = manifest_bytes(&store);
        let head = read_head(&store).unwrap();
        // Bản vá kế tiếp: chặn thư mục đối tượng mà take mới cần bằng một TỆP cùng tên.
        let (b, _) = store.load_bundle().unwrap();
        let next = {
            let mut p = arc_patch(&b, 12, 36, 0.02);
            p.id = "nang-them".into();
            p
        };
        let applied = crate::patch::apply_patch(&b, &next).unwrap();
        let new_take = canon::digest_of(&applied.bundle.takes[0]).unwrap();
        let blocker = store.object_path(&new_take).parent().unwrap().to_path_buf();
        assert!(!blocker.exists(), "thư mục con đã có sẵn; đổi delta của bài thử");
        std::fs::write(&blocker, b"chan").unwrap();
        let err = apply(&store, &next, &meta("t2")).unwrap_err();
        assert_eq!(err.issue().code, codes::IO_ERROR);
        assert_eq!(manifest_bytes(&store), bytes);
        assert_eq!(read_head(&store).unwrap().head, head.head);
        // Gỡ chặn: lần thử lại thành công.
        std::fs::remove_file(&blocker).unwrap();
        apply(&store, &next, &meta("t3")).unwrap();
    }

    #[test]
    fn approved_revision_is_never_overwritten() {
        let dir = TempDir::new("approved");
        let store = seed(&dir.0, true);
        let approved_state = state_digest(&store.load_manifest().unwrap()).unwrap();
        let (c, preview) = apply(&store, &current_patch(&store), &meta("t1")).unwrap();
        assert_eq!(preview.approval_reset, vec!["handoff".to_string()]);
        assert_eq!(c.revision.record.approval_reset, vec!["handoff".to_string()]);
        let m = store.load_manifest().unwrap();
        assert_eq!(m.scenes[0].approval, Approval::Review);
        // Trạng thái đã duyệt vẫn đọc được nguyên vẹn từ kho.
        let old = read_state(&store, &approved_state).unwrap();
        assert_eq!(old.scenes[0].approval, Approval::Approved);
        assert_eq!(c.snapshot.as_ref().unwrap().record.after, approved_state);
        // Hoàn tác lấy lại đúng trạng thái đã duyệt, kể cả dấu duyệt.
        revert(&store, None, &meta("t2")).unwrap();
        let m = store.load_manifest().unwrap();
        assert_eq!(state_digest(&m).unwrap(), approved_state);
        assert_eq!(m.scenes[0].approval, Approval::Approved);
    }

    #[test]
    fn manifest_edited_outside_the_history_is_recorded_before_the_next_revision() {
        let dir = TempDir::new("drift");
        let store = seed(&dir.0, false);
        let (first, _) = apply(&store, &current_patch(&store), &meta("t1")).unwrap();
        // Một đường ghi cũ (ví dụ import-drawing) đổi manifest mà không qua revision.
        let mut m = store.load_manifest().unwrap();
        m.link.title = "Trao hộp (đổi tên)".into();
        store.save_manifest(&m).unwrap();
        let head = read_head(&store).unwrap();
        assert!(head.drift);
        // Hoàn tác khi có thay đổi chưa ghi nhận: ghi nhận nó trước, rồi quay về trước nó.
        let r = revert(&store, None, &meta("t2")).unwrap();
        let snap = r.snapshot.unwrap();
        assert_eq!(snap.record.kind, RevisionKind::Snapshot);
        assert_eq!(snap.record.after, head.state);
        assert_eq!(snap.record.parent.as_ref(), Some(&first.revision.id));
        assert_eq!(r.revision.record.after, first.revision.record.after);
        assert_eq!(store.load_manifest().unwrap().link.title, "Trao hộp");
    }
}
