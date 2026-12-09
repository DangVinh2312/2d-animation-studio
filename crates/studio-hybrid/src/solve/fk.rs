//! Động học thuận (FK): từ rig, biến đổi gốc và pose cục bộ ra biến đổi thế giới.
//!
//! Quy ước pose: `pose[khớp]` là phép xoay của khớp SO VỚI TƯ THẾ NGHỈ, viết trong hệ cục bộ của
//! chính khớp đó (cùng quy ước với [`crate::model::track::sample_pose`]). Khớp vắng mặt là ở tư thế
//! nghỉ. Với `W(x)` là biến đổi thế giới của khớp `x`:
//!
//! ```text
//! W(khớp) = W(cha) ∘ rest(khớp) ∘ R(pose[khớp])        W(không cha) = root ∘ rest ∘ R(pose)
//! W(socket) = W(khớp cha) ∘ (offset, rotation)
//! ```
//!
//! Vị trí một khớp chỉ phụ thuộc phép xoay của các khớp TỔ TIÊN; phép xoay của chính nó quay các
//! khớp con. Mọi biến đổi là cứng (`scale = 1`), nên chiều dài xương không đổi theo pose.
use crate::issue::{codes, Issue};
use crate::math::{Quat, Transform, Vec3, UNIT_EPS};
use crate::model::{Bone, Character};
use std::collections::BTreeMap;

/// Pose cục bộ: ID khớp → phép xoay so với tư thế nghỉ.
pub type Pose = BTreeMap<String, Quat>;

/// Sai lệch `scale` tối đa để một biến đổi còn được coi là cứng (cùng ngưỡng với bộ kiểm).
pub const RIGID_EPS: f64 = 1e-9;

/// Ngưỡng nghiệm thu v1 cho chiều dài xương: sai tối đa 0,5 %.
pub const BONE_LENGTH_REL_TOLERANCE: f64 = 0.005;

/// Kết quả FK: biến đổi thế giới của mọi khớp và mọi socket.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FkPose {
    pub bones: BTreeMap<String, Transform>,
    pub sockets: BTreeMap<String, Transform>,
}

impl FkPose {
    pub fn bone(&self, id: &str) -> Option<&Transform> {
        self.bones.get(id)
    }

    pub fn socket(&self, id: &str) -> Option<&Transform> {
        self.sockets.get(id)
    }

    /// Vị trí thế giới của khớp `id`.
    pub fn position(&self, id: &str) -> Option<Vec3> {
        self.bones.get(id).map(|t| t.translation)
    }

    /// Vị trí thế giới của mọi khớp, dùng cho [`measure_bone_lengths`].
    pub fn positions(&self) -> BTreeMap<String, Vec3> {
        self.bones
            .iter()
            .map(|(id, t)| (id.clone(), t.translation))
            .collect()
    }
}

fn rigid(t: &Transform, doc: &str, what: &str) -> Result<Transform, Issue> {
    if !t.is_finite() {
        return Err(
            Issue::block(codes::NON_FINITE_NUMBER, "Biến đổi chứa số không hữu hạn")
                .ids([doc, what]),
        );
    }
    let Some(rotation) = t
        .rotation
        .normalize()
        .filter(|_| t.rotation.is_unit(UNIT_EPS))
    else {
        return Err(Issue::block(
            codes::QUAT_NOT_UNIT,
            "Quaternion của biến đổi không có độ dài đơn vị",
        )
        .ids([doc, what])
        .evidence(format!("norm={}", t.rotation.norm())));
    };
    if (t.scale - 1.0).abs() > RIGID_EPS {
        return Err(Issue::block(
            codes::BAD_VALUE,
            "Biến đổi phải cứng (scale = 1); FK không co giãn xương",
        )
        .ids([doc, what])
        .evidence(format!("scale={}", t.scale)));
    }
    Ok(Transform::new(t.translation, rotation))
}

fn pose_rotation(pose: &Pose, joint: &str, doc: &str) -> Result<Quat, Issue> {
    let Some(q) = pose.get(joint) else {
        return Ok(Quat::IDENTITY);
    };
    q.normalize()
        .filter(|_| q.is_unit(UNIT_EPS))
        .ok_or_else(|| {
            Issue::block(
                codes::QUAT_NOT_UNIT,
                "Phép xoay của khớp trong pose không có độ dài đơn vị",
            )
            .ids([doc, joint])
            .evidence(format!("norm={}", q.norm()))
        })
}

/// Biến đổi cục bộ của khớp dưới pose: `rest ∘ R(pose[khớp])`.
fn local_transform(bone: &Bone, pose: &Pose, doc: &str) -> Result<Transform, Issue> {
    let rest = rigid(&bone.rest, doc, &bone.id)?;
    let q = pose_rotation(pose, &bone.id, doc)?;
    Ok(Transform::new(rest.translation, rest.rotation.mul(q)))
}

fn missing_bone(doc: &str, owner: &str, bone: &str) -> Issue {
    Issue::block(
        codes::BAD_REFERENCE,
        format!("Không tìm thấy khớp `{bone}` trong bộ xương"),
    )
    .ids([doc, owner])
}

fn cycle(doc: &str, bone: &str) -> Issue {
    Issue::block(codes::BONE_CYCLE, "Cây cha của bộ xương có vòng").ids([doc, bone])
}

/// FK cho cả bộ xương.
///
/// `root` là biến đổi thế giới của HỆ NHÂN VẬT (gốc trên sàn giữa hai chân); khớp không có cha
/// đặt `rest` của nó trong hệ này. Lỗi trả về có mã ổn định:
/// `SKELETON_MISSING` (rig không có khớp), `DUPLICATE_ID`, `BAD_REFERENCE` (cha, khớp trong pose
/// hoặc khớp cha của socket không tồn tại), `BONE_CYCLE`, `QUAT_NOT_UNIT`, `BAD_VALUE` (biến đổi
/// không cứng) và `NON_FINITE_NUMBER`. Hàm không bao giờ tự sửa dữ liệu sai.
pub fn solve_fk(character: &Character, root: &Transform, pose: &Pose) -> Result<FkPose, Issue> {
    let doc = character.doc_ref().to_string();
    let root = rigid(root, &doc, "root")?;
    let bones = &character.bones;
    if bones.is_empty() {
        return Err(
            Issue::block(codes::SKELETON_MISSING, "Rig chưa có bộ xương nên không chạy được FK")
                .id(doc),
        );
    }
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, b) in bones.iter().enumerate() {
        if index.insert(b.id.as_str(), i).is_some() {
            return Err(
                Issue::block(codes::DUPLICATE_ID, "Hai khớp trùng ID trong bộ xương")
                    .ids([doc.as_str(), b.id.as_str()]),
            );
        }
    }
    if let Some(joint) = pose.keys().find(|j| !index.contains_key(j.as_str())) {
        return Err(missing_bone(&doc, "pose", joint));
    }
    let locals = bones
        .iter()
        .map(|b| local_transform(b, pose, &doc))
        .collect::<Result<Vec<_>, _>>()?;
    let mut world: Vec<Option<Transform>> = vec![None; bones.len()];
    for start in 0..bones.len() {
        // Leo lên tới khớp đã giải (hoặc gốc), rồi hợp biến đổi ngược xuống.
        let mut path = Vec::new();
        let mut base = root;
        let mut cur = Some(start);
        while let Some(i) = cur {
            if let Some(done) = world[i] {
                base = done;
                break;
            }
            if path.len() >= bones.len() {
                return Err(cycle(&doc, &bones[start].id));
            }
            path.push(i);
            cur = match bones[i].parent.as_deref() {
                None => None,
                Some(p) => Some(
                    *index
                        .get(p)
                        .ok_or_else(|| missing_bone(&doc, &bones[i].id, p))?,
                ),
            };
        }
        for &i in path.iter().rev() {
            base = base.compose(&locals[i]);
            world[i] = Some(base);
        }
    }
    let mut out = FkPose::default();
    for (b, w) in bones.iter().zip(&world) {
        if let Some(w) = w {
            out.bones.insert(b.id.clone(), *w);
        }
    }
    for s in &character.sockets {
        if out.sockets.contains_key(&s.id) {
            return Err(
                Issue::block(codes::DUPLICATE_ID, "Hai socket trùng ID trong rig")
                    .ids([doc.as_str(), s.id.as_str()]),
            );
        }
        let parent = out
            .bones
            .get(&s.parent)
            .ok_or_else(|| missing_bone(&doc, &s.id, &s.parent))?;
        let local = rigid(&Transform::new(s.offset, s.rotation), &doc, &s.id)?;
        out.sockets.insert(s.id.clone(), parent.compose(&local));
    }
    Ok(out)
}

/// Các khớp từ `bone_id` lên tới gốc (gồm cả `bone_id`), theo thứ tự con → cha.
fn ancestry<'a>(
    character: &'a Character,
    bone_id: &str,
    doc: &str,
) -> Result<Vec<&'a Bone>, Issue> {
    let mut chain: Vec<&Bone> = Vec::new();
    let mut cur = Some(bone_id);
    let mut owner = "bones";
    while let Some(id) = cur {
        if chain.len() >= character.bones.len() {
            return Err(cycle(doc, bone_id));
        }
        let bone = character
            .bone(id)
            .ok_or_else(|| missing_bone(doc, owner, id))?;
        chain.push(bone);
        owner = bone.id.as_str();
        cur = bone.parent.as_deref();
    }
    Ok(chain)
}

/// Biến đổi thế giới của một khớp, chỉ đi dọc chuỗi tổ tiên của nó (không giải cả bộ xương).
/// Cho cùng kết quả với [`solve_fk`] trên khớp đó.
pub fn bone_world(
    character: &Character,
    root: &Transform,
    pose: &Pose,
    bone_id: &str,
) -> Result<Transform, Issue> {
    let doc = character.doc_ref().to_string();
    let mut world = rigid(root, &doc, "root")?;
    for bone in ancestry(character, bone_id, &doc)?.into_iter().rev() {
        world = world.compose(&local_transform(bone, pose, &doc)?);
    }
    Ok(world)
}

/// Biến đổi thế giới của khớp CHA của `bone_id`; là `root` nếu khớp không có cha. Đây là hệ mà
/// `rest` của `bone_id` được viết trong đó, tức hệ gốc của một chi có khớp đầu là `bone_id`.
pub fn parent_world(
    character: &Character,
    root: &Transform,
    pose: &Pose,
    bone_id: &str,
) -> Result<Transform, Issue> {
    let doc = character.doc_ref().to_string();
    let bone = character
        .bone(bone_id)
        .ok_or_else(|| missing_bone(&doc, "bones", bone_id))?;
    match bone.parent.as_deref() {
        Some(parent) => bone_world(character, root, pose, parent),
        None => rigid(root, &doc, "root"),
    }
}

/// Biến đổi của socket viết trong hệ của khớp `bone_id` dưới pose. `bone_id` phải là khớp cha của
/// socket hoặc một tổ tiên của khớp cha đó (ví dụ cổ tay khi socket gắn vào xương bàn tay).
///
/// Dùng để tính ngược đầu mút chi từ mốc nắm: `W(cổ tay) = W(socket) ∘ inverse(kết quả)`. Kết quả
/// là biến đổi trong hệ ĐÃ XOAY của `bone_id`, nên không phụ thuộc `pose[bone_id]`; các khớp nằm
/// GIỮA `bone_id` và socket lấy phép xoay từ `pose`.
pub fn socket_in_bone(
    character: &Character,
    pose: &Pose,
    bone_id: &str,
    socket_id: &str,
) -> Result<Transform, Issue> {
    let doc = character.doc_ref().to_string();
    let socket = character.socket(socket_id).ok_or_else(|| {
        Issue::block(
            codes::BAD_REFERENCE,
            format!("Không tìm thấy socket `{socket_id}` trong rig"),
        )
        .id(doc.as_str())
    })?;
    let chain = ancestry(character, &socket.parent, &doc)?;
    let Some(depth) = chain.iter().position(|b| b.id == bone_id) else {
        return Err(Issue::block(
            codes::BAD_REFERENCE,
            format!("Socket `{socket_id}` không gắn vào khớp `{bone_id}` hay hậu duệ của nó"),
        )
        .ids([doc.as_str(), socket_id]));
    };
    let mut local = Transform::IDENTITY;
    for bone in chain[..depth].iter().rev() {
        local = local.compose(&local_transform(bone, pose, &doc)?);
    }
    let own = rigid(&Transform::new(socket.offset, socket.rotation), &doc, socket_id)?;
    Ok(local.compose(&own))
}

/// Biến đổi thế giới mà khớp `bone_id` phải có để socket `socket_id` nằm đúng tại `socket_world`.
/// Đây là phép "tính ngược cổ tay từ mốc lòng bàn tay và hướng cầm" của đặc tả.
pub fn bone_from_socket(
    character: &Character,
    pose: &Pose,
    bone_id: &str,
    socket_id: &str,
    socket_world: &Transform,
) -> Result<Transform, Issue> {
    let doc = character.doc_ref().to_string();
    let world = rigid(socket_world, &doc, socket_id)?;
    let local = socket_in_bone(character, pose, bone_id, socket_id)?;
    let inverse = local.inverse().ok_or_else(|| {
        Issue::block(codes::BAD_VALUE, "Biến đổi của socket không nghịch đảo được")
            .ids([doc.as_str(), socket_id])
    })?;
    Ok(world.compose(&inverse))
}

/// Số đo chiều dài xương của một bộ vị trí khớp so với chiều dài cứng của rig.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LengthReport {
    /// Số đoạn xương (cặp khớp cha–con) đã đo.
    pub checked: usize,
    /// Sai số tuyệt đối lớn nhất (mét).
    pub max_abs: f64,
    /// Sai số tương đối lớn nhất (so với chiều dài nghỉ; đoạn dài 0 không tính).
    pub max_rel: f64,
    /// Khớp con của đoạn sai nhiều nhất theo sai số tuyệt đối.
    pub worst: Option<String>,
}

fn segment_errors<'a>(
    character: &'a Character,
    positions: &'a BTreeMap<String, Vec3>,
) -> impl Iterator<Item = (&'a Bone, f64, f64)> + 'a {
    character.bones.iter().filter_map(move |b| {
        let parent = b.parent.as_deref()?;
        let (child, parent) = (positions.get(&b.id)?, positions.get(parent)?);
        let rest = b.rest.translation.length();
        Some((b, rest, (child.distance(*parent) - rest).abs()))
    })
}

/// Đo chiều dài mọi đoạn xương có cả hai đầu trong `positions` (vị trí thế giới của khớp). Chiều
/// dài cứng của một đoạn là độ dài `rest.translation` của khớp con. Vị trí không hữu hạn cho sai
/// số vô cực, không bị bỏ qua.
pub fn measure_bone_lengths(
    character: &Character,
    positions: &BTreeMap<String, Vec3>,
) -> LengthReport {
    let mut report = LengthReport::default();
    for (bone, rest, abs) in segment_errors(character, positions) {
        let abs = if abs.is_finite() { abs } else { f64::INFINITY };
        report.checked += 1;
        if abs > report.max_abs || report.worst.is_none() {
            report.max_abs = abs;
            report.worst = Some(bone.id.clone());
        }
        if rest > 0.0 {
            report.max_rel = report.max_rel.max(abs / rest);
        }
    }
    report
}

/// Một lỗi `BONE_LENGTH` cho mỗi đoạn xương sai quá `rel_tolerance` (ví dụ
/// [`BONE_LENGTH_REL_TOLERANCE`]). Đoạn có chiều dài nghỉ bằng 0 bị báo khi hai khớp tách nhau.
pub fn check_bone_lengths(
    character: &Character,
    positions: &BTreeMap<String, Vec3>,
    rel_tolerance: f64,
) -> Vec<Issue> {
    let doc = character.doc_ref().to_string();
    segment_errors(character, positions)
        .filter(|(_, rest, abs)| !(*abs <= rel_tolerance * rest))
        .map(|(bone, rest, abs)| {
            Issue::block(
                codes::BONE_LENGTH,
                "Chiều dài đoạn xương lệch khỏi chiều dài cứng của rig",
            )
            .ids([doc.as_str(), bone.id.as_str()])
            .evidence(format!(
                "rest={rest} error={abs:e} tolerance={:e}",
                rel_tolerance * rest
            ))
        })
        .collect()
}
