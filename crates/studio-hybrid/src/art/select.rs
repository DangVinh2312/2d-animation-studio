//! Chọn tranh theo góc nhìn, tư thế và trạng thái nắm (M2 bước II, E06).
//!
//! Đầu vào là khung đã chiếu [`ShotFrame`] (góc camera so với hệ thân/đầu/tay đã tính ở
//! `projection`); đầu ra là [`FrameChoice`]: mỗi vùng tranh (`Drawing.region`) của mỗi thực thể
//! được gán đúng một tranh, hoặc một mẫu thiếu tranh [`NeedSample`] (`NEED_DRAWING`).
//!
//! # Quy tắc chọn cho một vùng
//!
//! 1. **Góc.** Hệ của vùng là `ViewSpec.space` của góc mà các tranh của vùng thuộc về. Góc của hệ
//!    được chọn bằng [`select_view`] (giữ góc cũ trong dải trễ `hysteresisDeg` của nó). Đạo cụ
//!    dùng hệ thô của vật (`PropView.transform`), cùng quy ước yaw/pitch với nhân vật.
//! 2. **Gương.** Góc có `mirrorOf` dùng tranh của góc nguồn, lật ngang. Chính sách gương là mức
//!    chặt nhất của nhân vật và của các tranh nguồn: `forbid` → `NEED_DRAWING(mirror)` và không
//!    lật; `review` → `MIRROR_USED` cần duyệt; `allow` → `MIRROR_USED` ghi chú.
//! 3. **Quyền.** `preview`: loại tranh có `adapt = no`, giữ tranh `adapt = unknown` kèm
//!    `RIGHTS_UNKNOWN`. `export`: mọi lỗi của `check_rights` (adapt + commercial_film, tài sản
//!    chưa duyệt) loại tranh, ghi chú `RIGHTS_EXCLUDED`; vùng hết tranh là
//!    `NEED_DRAWING(excluded)`. Tranh `rejected` luôn bị loại.
//! 4. **Nắm.** Mọi `GripCondition` của tranh phải khớp trạng thái nắm của socket (một tiếp xúc
//!    khóa đang hoạt động có socket đó ở một đầu).
//! 5. **Tư thế.** Góc gập đo được của khớp giữa mỗi chi nằm trong `PoseDomain.angleDeg`; tranh
//!    đang dùng được nới thêm [`POSE_HYSTERESIS_DEG`] (trễ tư thế). Khớp không đo được không ràng
//!    buộc. `bendSign` được so với phía gập trên ảnh khi gập đủ rõ (≥ [`BEND_SIGN_MIN_DEG`] trên
//!    ảnh); chỉ sai phía gập thì vẫn chọn tranh gần nhất và báo `BEND_SIDE_MISMATCH`.
//! 6. **Ưu tiên.** Tranh đang dùng còn hợp lệ (có trễ) được giữ, trừ khi một hình bù ĐÃ DUYỆT của
//!    nó đang hoạt động và trỏ tới tranh thay thế hợp lệ. Nếu không, xếp các ứng viên theo:
//!    (a) là tranh thay thế đã duyệt của một hình bù đang hoạt động, (b) duyệt `approved` >
//!    `review` > `draft`, (c) có `correctiveOf`, (d) tổng bề rộng miền tư thế hẹp hơn, (e) thứ tự
//!    trong thư viện (thứ tự ghim), (f) `id@version`.
//! 7. **Lớp.** Tranh tay đang nắm phải có các lớp `FingerZone.layers` của vùng ngón trên vật;
//!    thiếu thì vẫn dùng tranh nhưng ra `NEED_DRAWING(layers)`.
//!
//! # Trạng thái
//!
//! Trễ cần biết lựa chọn của khung trước, nên mọi trạng thái nằm trong [`SelectionState`] truyền
//! tường minh. Trạng thái về rỗng ở đầu mỗi shot: lựa chọn tại một khung chỉ phụ thuộc các khung
//! từ đầu shot của nó, nên giải một đoạn con bắt đầu từ đầu shot (hoặc từ một trạng thái đã lưu)
//! cho đúng kết quả của lần giải cả take.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ids::DocRef;
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::model::view::{
    pitch_in_domain, select_view, view_angles_toward, wrap_deg, yaw_in_domain,
};
use crate::model::{
    Approval, CameraPose, Character, Drawing, DrawingCorrective, MirrorPolicy, RightPurpose,
    RightState, Take, ViewSpace, ViewSpec,
};
use crate::projection::{ActorView, ShotFrame};
use crate::solve::chain_name;
use crate::validate::{check_rights, POSE_HYSTERESIS_DEG};

/// Cửa sổ (khung) để phát hiện nháy tranh: đổi tranh quá một lần trong cửa sổ là
/// `SELECTION_FLICKER`.
pub const FLICKER_WINDOW_FRAMES: i64 = 6;
/// Phía gập trên ảnh chỉ được so với `bendSign` khi góc giữa hai đoạn trên ảnh đạt ngưỡng này (độ).
pub const BEND_SIGN_MIN_DEG: f64 = 20.0;
/// Vùng giả của thực thể chưa có tranh nào.
pub const ALL_REGIONS: &str = "all";

/// Mục đích của lần dựng: quyết định cổng quyền khi chọn tranh.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize, TS,
)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "hybrid/")]
pub enum RenderPurpose {
    #[default]
    Preview,
    Export,
}

impl RenderPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            RenderPurpose::Preview => "preview",
            RenderPurpose::Export => "export",
        }
    }
}

/// Lý do thiếu tranh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "hybrid/")]
pub enum NeedKind {
    /// Không góc nào của hệ chứa hướng nhìn, góc khai báo thiếu vùng, hoặc góc chưa có tranh
    /// cho vùng.
    View,
    /// Góc cần lật gương nhưng chính sách cấm.
    Mirror,
    /// Có tranh cho góc nhưng không tranh nào phủ góc gập hiện tại.
    Pose,
    /// Có tranh cho góc nhưng không tranh nào khớp trạng thái nắm.
    Grip,
    /// Tranh tay đang nắm thiếu lớp của vùng ngón.
    Layers,
    /// Mọi tranh hợp lệ đều bị loại vì quyền, duyệt hoặc bị từ chối.
    Excluded,
}

impl NeedKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NeedKind::View => "view",
            NeedKind::Mirror => "mirror",
            NeedKind::Pose => "pose",
            NeedKind::Grip => "grip",
            NeedKind::Layers => "layers",
            NeedKind::Excluded => "excluded",
        }
    }
}

/// Vì sao vùng có tranh này ở khung này.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "hybrid/")]
pub enum ChoiceReason {
    /// Khung đầu shot (hoặc vùng chưa có tranh ở khung trước): chọn theo thứ tự ưu tiên.
    ShotStart,
    /// Giữ tranh của khung trước (còn trong miền nới trễ).
    Kept,
    /// Tranh trước ra khỏi miền: chọn lại theo thứ tự ưu tiên.
    Entered,
    /// Hình bù đã duyệt của tranh trước trỏ tới tranh thay thế này.
    Replacement,
}

/// Tùy chọn của bộ chọn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SelectOptions {
    pub purpose: RenderPurpose,
}

/// Lựa chọn cho một vùng tại một khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct RegionChoice {
    /// ID diễn viên hoặc vật trong take.
    pub entity: String,
    pub region: String,
    pub space: ViewSpace,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    /// Góc tranh đã chọn (có thể là góc gương).
    pub view: Option<String>,
    /// `id@version` của tranh; `None` khi thiếu tranh.
    pub drawing: Option<String>,
    /// Tranh được lật ngang (góc gương).
    pub mirrored: bool,
    /// Các hình bù của tranh đang hoạt động ở góc gập hiện tại.
    pub correctives: Vec<String>,
    pub reason: ChoiceReason,
    pub need: Option<NeedKind>,
    /// Số lần vùng đổi tranh trong cửa sổ `FLICKER_WINDOW_FRAMES` khung tính tới khung này.
    pub switches: u32,
}

/// Một khung thiếu tranh của một vùng: dữ liệu cho phiếu yêu cầu vẽ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct NeedSample {
    #[ts(type = "number")]
    pub frame: i64,
    pub shot: String,
    pub entity: String,
    /// `id@version` của nhân vật hoặc vật sở hữu tranh.
    pub owner: String,
    pub region: String,
    pub kind: NeedKind,
    pub space: ViewSpace,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    /// Góc gập đo được theo khớp (độ).
    pub joints: BTreeMap<String, f64>,
    /// Trạng thái nắm theo socket.
    pub grips: BTreeMap<String, bool>,
    /// Góc tranh đang chọn (nếu có).
    pub view: Option<String>,
    /// Góc hoặc tranh gần nhất có thể dùng làm mẫu.
    pub nearest: Option<String>,
    /// Khoảng cách (độ) từ góc nhìn/góc gập tới miền gần nhất; 0 khi không đo theo góc.
    pub outside_deg: f64,
    /// Lớp tranh phải có (lớp vùng ngón còn thiếu, hoặc lớp của các tranh đã có của vùng).
    pub layers: Vec<String>,
    pub detail: String,
}

/// Lựa chọn của một khung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct FrameChoice {
    #[ts(type = "number")]
    pub frame: i64,
    pub shot: String,
    pub regions: Vec<RegionChoice>,
    pub needs: Vec<NeedSample>,
    /// Lỗi theo khung (chưa gộp khoảng); kế hoạch gộp chúng thành `ViewPlan.issues`.
    #[serde(skip)]
    #[ts(skip)]
    pub issues: Vec<Issue>,
}

impl FrameChoice {
    pub fn region(&self, entity: &str, region: &str) -> Option<&RegionChoice> {
        self.regions
            .iter()
            .find(|r| r.entity == entity && r.region == region)
    }
}

/// Trạng thái của bộ chọn sau một khung. Lưu lại để giải tiếp một đoạn con cho đúng kết quả.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "hybrid/")]
pub struct SelectionState {
    pub shot: Option<String>,
    #[ts(type = "number | null")]
    pub frame: Option<i64>,
    /// `thực thể/hệ` → ID góc đang dùng.
    pub views: BTreeMap<String, String>,
    /// `thực thể/vùng` → `id@version` của tranh đang dùng.
    pub drawings: BTreeMap<String, String>,
    /// `thực thể/vùng` → độ sâu hiệu dụng (mét) sau vùng chết của bộ xếp lớp.
    pub depths: BTreeMap<String, f64>,
    /// `thực thể/vùng` → các khung đổi tranh còn trong cửa sổ nháy.
    #[ts(type = "Record<string, Array<number>>")]
    pub switches: BTreeMap<String, Vec<i64>>,
}

/// Tên hệ góc như trong JSON.
pub fn space_name(s: ViewSpace) -> &'static str {
    match s {
        ViewSpace::Body => "body",
        ViewSpace::Head => "head",
        ViewSpace::ArmLeft => "arm_left",
        ViewSpace::ArmRight => "arm_right",
        ViewSpace::Prop => "prop",
    }
}

fn key(entity: &str, part: &str) -> String {
    format!("{entity}/{part}")
}

/// Góc gập đo được của khớp giữa mỗi chi (theo tên khớp, ví dụ `elbow.R`).
pub fn joint_angles(character: &Character, actor: &ActorView) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for limb in &character.limbs {
        if let Some(l) = actor.limbs.get(chain_name(limb.chain)) {
            out.insert(limb.joints[1].clone(), l.flex_deg);
        }
    }
    out
}

/// Phía gập trên ảnh của khớp giữa mỗi chi: dấu của `(khuỷu − vai) × (cổ tay − khuỷu)` trên ảnh
/// (Y xuống, cùng quy ước với `PoseDomain.bendSign`). Bỏ khớp gập trên ảnh dưới
/// [`BEND_SIGN_MIN_DEG`] hoặc thiếu điểm ảnh.
pub fn bend_signs(character: &Character, actor: &ActorView) -> BTreeMap<String, i8> {
    let min = BEND_SIGN_MIN_DEG;
    bend_angles(character, actor)
        .into_iter()
        .filter(|(_, a)| a.abs() >= min)
        .map(|(k, a)| (k, if a >= 0.0 { 1 } else { -1 }))
        .collect()
}

/// Góc gập có dấu trên ảnh (độ, `asin` của tích có hướng chuẩn hóa) của khớp giữa mỗi chi; dấu
/// cùng quy ước với [`bend_signs`]. Không lọc theo [`BEND_SIGN_MIN_DEG`] (để bộ chọn áp trễ).
pub fn bend_angles(character: &Character, actor: &ActorView) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let px = |bone: &str| actor.bones.get(bone).and_then(|b| b.at.px);
    for limb in &character.limbs {
        let [a, b, c] = &limb.joints;
        let (Some(s), Some(e), Some(w)) = (px(a), px(b), px(c)) else {
            continue;
        };
        let u = [e[0] - s[0], e[1] - s[1]];
        let v = [w[0] - e[0], w[1] - e[1]];
        let len = (u[0].hypot(u[1])) * (v[0].hypot(v[1]));
        if len <= 1e-9 {
            continue;
        }
        let sin = ((u[0] * v[1] - u[1] * v[0]) / len).clamp(-1.0, 1.0);
        out.insert(b.clone(), sin.asin().to_degrees());
    }
    out
}

/// Góc quay có dấu đầy đủ (độ, `atan2`, cùng dấu với [`bend_angles`]) giữa đoạn gốc→giữa và
/// giữa→ngọn của mỗi chi trên ảnh. Khác [`bend_angles`] (`asin`, chỉ đến ±90°): giữ được độ lớn của
/// gập sâu để so với góc giữa hai khung của tranh (cổng chênh gập, [`turn_gate`]).
pub fn bend_turns(character: &Character, actor: &ActorView) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let px = |bone: &str| actor.bones.get(bone).and_then(|b| b.at.px);
    for limb in &character.limbs {
        let [a, b, c] = &limb.joints;
        let (Some(s), Some(e), Some(w)) = (px(a), px(b), px(c)) else {
            continue;
        };
        if let Some(t) = signed_turn(s, e, w) {
            out.insert(b.clone(), t);
        }
    }
    out
}

fn signed_turn(s: [f64; 2], e: [f64; 2], w: [f64; 2]) -> Option<f64> {
    let u = [e[0] - s[0], e[1] - s[1]];
    let v = [w[0] - e[0], w[1] - e[1]];
    if u[0].hypot(u[1]) <= 1e-9 || v[0].hypot(v[1]) <= 1e-9 {
        return None;
    }
    Some((u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).to_degrees())
}

/// Hệ số an toàn của ước lượng gấp LBS (chẩn đoán T02 (b)/(d)): dải khớp trộn hai affine bằng
/// smoothstep (dốc nhất `1,5/(2b)`), mép lõm cách khớp `r` bị gấp khi `tan(Δ/2) > b/(1,5·r)`.
pub const TURN_GATE_SLOPE: f64 = 1.5;

/// Cổng chênh gập của tranh `d` tại khớp `joint`: `(góc quay giữa hai khung trên canvas, giới hạn
/// Δ = 2·atan(b / (1,5·r)))`, với `b` dải khớp của lưới ([`super::mesh::joint_band`]) và `r` khoảng
/// từ mốc khớp tới mẫu nét ngoài gần nhất (bề dày chi ở khớp, [`super::mesh::limb_radius`]). Vượt giới hạn, bộ biến dạng gấp lưới (lật tam giác, nét gãy) thay vì uốn tranh,
/// nên tranh coi như không phủ tư thế đó. `None` khi tranh không có cặp khung nối ở `joint` hoặc
/// không có nét ngoài.
pub fn turn_gate(d: &Drawing, joint: &str) -> Option<(f64, f64)> {
    let bone_at = |id: &str| d.landmark(id).and_then(|l| l.bone.clone());
    let fi = d.frames.iter().find(|f| bone_at(&f.axis).as_deref() == Some(joint))?;
    let fj = d
        .frames
        .iter()
        .find(|f| bone_at(&f.origin).as_deref() == Some(joint) && f.origin == fi.axis)?;
    let (o, j, x) = (
        d.landmark(&fi.origin)?.position,
        d.landmark(&fi.axis)?.position,
        d.landmark(&fj.axis)?.position,
    );
    let turn = signed_turn(o, j, x)?;
    let li = super::curve::dist(o, j);
    let lj = super::curve::dist(j, x);
    let r = super::mesh::limb_radius(d, j)?;
    let b = super::mesh::joint_band(li, lj, Some(r));
    if !(r > 1e-6 && b > 0.0) {
        return None;
    }
    Some((turn, 2.0 * (b / (TURN_GATE_SLOPE * r)).atan().to_degrees()))
}

/// Trạng thái nắm theo socket của thực thể: socket ở một đầu của tiếp xúc khóa đang hoạt động.
pub fn grip_states(frame: &ShotFrame, entity: &str) -> BTreeMap<String, bool> {
    let mut out = BTreeMap::new();
    for c in frame.contacts.iter().filter(|c| c.mode.is_locking()) {
        for s in [&c.source, &c.target] {
            if s.owner == entity {
                out.insert(s.socket.clone(), true);
            }
        }
    }
    out
}

/// Khoảng cách (độ) từ góc tới miền góc; 0 khi nằm trong.
fn outside_domain(view_yaw: [f64; 2], view_pitch: [f64; 2], yaw: f64, pitch: f64) -> f64 {
    let dy = if yaw_in_domain(view_yaw, yaw, 0.0) {
        0.0
    } else {
        wrap_deg(yaw - view_yaw[0])
            .abs()
            .min(wrap_deg(yaw - view_yaw[1]).abs())
    };
    let dp = (view_pitch[0] - pitch).max(pitch - view_pitch[1]).max(0.0);
    dy.hypot(dp)
}

fn outside_band(band: [f64; 2], v: f64) -> f64 {
    (band[0] - v).max(v - band[1]).max(0.0)
}

/// Thực thể đang chọn tranh.
struct Subject<'a> {
    id: String,
    owner: DocRef,
    views: &'a [ViewSpec],
    policy: MirrorPolicy,
    angles: Vec<(ViewSpace, f64, f64)>,
    joints: BTreeMap<String, f64>,
    /// Góc gập có dấu trên ảnh (độ), xem [`bend_angles`].
    bends: BTreeMap<String, f64>,
    /// Góc quay có dấu đầy đủ `(−180°, 180°]` giữa hai đoạn xương trên ảnh, xem [`bend_turns`].
    turns: BTreeMap<String, f64>,
    grips: BTreeMap<String, bool>,
}

fn subjects<'a>(lib: &'a Library, take: &Take, frame: &ShotFrame) -> Vec<Subject<'a>> {
    let mut out = Vec::new();
    for a in &frame.actors {
        let Some(c) = lib.character_of(take, &a.id) else {
            continue;
        };
        out.push(Subject {
            id: a.id.clone(),
            owner: c.doc_ref(),
            views: &c.views,
            policy: c.mirror_policy,
            angles: a
                .views
                .iter()
                .map(|v| (v.space, v.yaw_deg, v.pitch_deg))
                .collect(),
            joints: joint_angles(c, a),
            bends: bend_angles(c, a),
            turns: bend_turns(c, a),
            grips: grip_states(frame, &a.id),
        });
    }
    let camera = CameraPose {
        transform: frame.camera.transform.clone(),
        projection: frame.camera.projection.clone(),
        image: frame.camera.image.clone(),
    };
    for p in &frame.props {
        let Some(prop) = lib.prop_of(take, &p.id) else {
            continue;
        };
        let toward = camera.toward_camera(p.center.world);
        let angles = view_angles_toward(toward, &p.transform)
            .map(|(y, pi)| vec![(ViewSpace::Prop, y, pi)])
            .unwrap_or_default();
        out.push(Subject {
            id: p.id.clone(),
            owner: prop.doc_ref(),
            views: &prop.views,
            policy: MirrorPolicy::Allow,
            angles,
            joints: BTreeMap::new(),
            bends: BTreeMap::new(),
            turns: BTreeMap::new(),
            grips: grip_states(frame, &p.id),
        });
    }
    out
}

/// Bản ghi tạm của một khung.
struct Out {
    take: String,
    frame: i64,
    shot: String,
    needs: Vec<NeedSample>,
    issues: Vec<Issue>,
}

impl Out {
    /// `ids = [take@v, shot, …ids]`: có shot để dải lỗi không gộp qua cú cắt.
    fn issue(&mut self, issue: Issue, ids: &[&str]) {
        let mut all = vec![self.take.clone(), self.shot.clone()];
        all.extend(ids.iter().map(|s| s.to_string()));
        self.issues.push(issue.ids(all).frame(self.frame));
    }
}

fn approval_rank(a: Approval) -> u8 {
    match a {
        Approval::Approved => 0,
        Approval::Review => 1,
        Approval::Draft => 2,
        Approval::Rejected => 3,
    }
}

/// Quyền của tranh cho mục đích dựng: `Ok(None)` dùng được, `Ok(Some(issue))` dùng được kèm
/// cảnh báo, `Err(evidence)` bị loại.
fn rights_gate(
    lib: &Library,
    d: &Drawing,
    purpose: RenderPurpose,
) -> Result<Option<Issue>, String> {
    let asset = lib.asset(&d.asset);
    match purpose {
        RenderPurpose::Preview => match asset.map(|a| a.rights.adapt) {
            Some(RightState::Yes) => Ok(None),
            Some(RightState::No) => Err(format!("asset={} adapt=no", d.asset)),
            Some(RightState::Unknown) | None => Ok(Some(
                Issue::review(
                    codes::RIGHTS_UNKNOWN,
                    "Quyền sửa tranh chưa rõ; chỉ dùng cho bản xem thử",
                )
                .evidence(format!("asset={} purpose=preview", d.asset)),
            )),
        },
        RenderPurpose::Export => {
            let Some(a) = asset else {
                return Err(format!("asset={} không có trong thư viện", d.asset));
            };
            let one = std::slice::from_ref(a);
            let mut found: Vec<String> = check_rights(one, RightPurpose::Adapt)
                .into_iter()
                .chain(check_rights(one, RightPurpose::CommercialFilm))
                .map(|i| format!("{}:{}", i.code, i.ids.join(",")))
                .collect();
            found.dedup();
            if found.is_empty() {
                Ok(None)
            } else {
                Err(found.join("; "))
            }
        }
    }
}

/// Tranh có thỏa miền tư thế (nới `margin`) không; trả thêm cờ "chỉ sai phía gập".
///
/// `bendSign` khai trên canvas của tranh nguồn; tranh lật gương (`mirrored`) đổi phía gập trên
/// ảnh nên dấu mong đợi bị đảo. Phía gập chỉ được so khi góc gập trên ảnh đạt
/// [`BEND_SIGN_MIN_DEG`] (cộng `margin` cho tranh đang dùng: trễ, để không nháy quanh ngưỡng).
fn pose_fit(d: &Drawing, s: &Subject, margin: f64, mirrored: bool) -> (bool, bool) {
    let mut bend_ok = true;
    for p in &d.domain.poses {
        let Some(angle) = s.joints.get(&p.joint) else {
            continue;
        };
        if angle < &(p.angle_deg[0] - margin) || angle > &(p.angle_deg[1] + margin) {
            return (false, true);
        }
        // Cổng chênh gập: tranh bị ép xoay quá giới hạn của bộ biến dạng thì không phủ tư thế.
        if let (Some(turn), Some((canvas, limit))) = (s.turns.get(&p.joint), turn_gate(d, &p.joint)) {
            let want = if mirrored { -canvas } else { canvas };
            let mut delta = (turn - want) % 360.0;
            if delta > 180.0 {
                delta -= 360.0;
            } else if delta < -180.0 {
                delta += 360.0;
            }
            if delta.abs() > limit + margin {
                return (false, true);
            }
        }
        if let (Some(sign), Some(bend)) = (p.bend_sign, s.bends.get(&p.joint)) {
            let want = if mirrored { -sign } else { sign };
            let got = if *bend >= 0.0 { 1 } else { -1 };
            if bend.abs() >= BEND_SIGN_MIN_DEG + margin && want != got {
                bend_ok = false;
            }
        }
    }
    (true, bend_ok)
}

/// Độ lệch yaw giữa hệ tay và hệ thân từ đó một góc tay ngoài miền bị nghi là pole lật.
pub const POSE_FLIP_YAW_DEG: f64 = 90.0;

/// Tranh có phủ góc nhìn hiện tại theo miền riêng `domain.yawDeg/pitchDeg` của nó không (nới
/// `margin`, cùng trễ với góc tranh). `yaw` là góc trong hệ của tranh nguồn (đã phản chiếu nếu
/// dùng gương, xem [`source_yaw`]).
fn drawing_covers(d: &Drawing, yaw: f64, pitch: f64, margin: f64) -> bool {
    yaw_in_domain(d.domain.yaw_deg, yaw, margin) && pitch_in_domain(d.domain.pitch_deg, pitch, margin)
}

/// Góc yaw của máy quy về hệ của góc tranh nguồn. Góc gương `view` là ảnh phản chiếu của nguồn
/// qua một mặt phẳng đứng: `y ↦ 2φ − y`, với `2φ` lấy từ cặp miền (đầu dưới của gương ứng đầu
/// trên của nguồn). Thân trái/phải: `2φ = 0` (`y ↦ −y`); hộp trước/sau: `2φ = 180°`.
fn source_yaw(views: &[ViewSpec], view: &ViewSpec, yaw: f64) -> f64 {
    match view.mirror_of.as_deref() {
        None => yaw,
        Some(src) => views
            .iter()
            .find(|v| v.id == src)
            .map_or(-yaw, |sv| view.yaw_deg[0] + sv.yaw_deg[1] - yaw),
    }
}

fn grips_fit(d: &Drawing, s: &Subject) -> bool {
    d.domain
        .grips
        .iter()
        .all(|g| s.grips.get(&g.socket).copied().unwrap_or(false) == g.gripping)
}

/// Hình bù đang hoạt động: cùng quy tắc với bộ biến dạng (`k(θ) > 0`, xem
/// [`super::deform::corrective_weight`]), để kế hoạch và hình cuối không lệch nhau.
fn corrective_active(s: &Subject, c: &DrawingCorrective) -> bool {
    s.joints
        .get(&c.joint)
        .is_some_and(|a| super::deform::corrective_weight(c, *a) > 0.0)
}

/// `d` là tranh thay thế đã duyệt của một hình bù đang hoạt động trên một tranh trong `pool`.
fn approved_replacement(d: &Drawing, pool: &[&Drawing], s: &Subject) -> bool {
    let r = d.doc_ref();
    pool.iter().any(|o| {
        o.correctives.iter().any(|c| {
            c.approved && c.replacement.as_ref() == Some(&r) && corrective_active(s, c)
        })
    })
}

fn pose_width(d: &Drawing) -> f64 {
    d.domain
        .poses
        .iter()
        .map(|p| p.angle_deg[1] - p.angle_deg[0])
        .sum()
}

/// Xếp ứng viên theo thứ tự ưu tiên (đầu là tốt nhất).
fn rank<'a>(
    lib: &Library,
    mut c: Vec<&'a Drawing>,
    pool: &[&Drawing],
    s: &Subject,
) -> Vec<&'a Drawing> {
    let index = |d: &Drawing| {
        lib.drawings
            .iter()
            .position(|x| x.doc_ref() == d.doc_ref())
            .unwrap_or(usize::MAX)
    };
    c.sort_by(|a, b| {
        (!approved_replacement(a, pool, s))
            .cmp(&!approved_replacement(b, pool, s))
            .then(approval_rank(a.approval).cmp(&approval_rank(b.approval)))
            .then(a.corrective_of.is_none().cmp(&b.corrective_of.is_none()))
            .then(pose_width(a).total_cmp(&pose_width(b)))
            .then(index(a).cmp(&index(b)))
            .then(a.doc_ref().to_string().cmp(&b.doc_ref().to_string()))
    });
    c
}

struct Ctx<'a, 'b> {
    lib: &'a Library,
    frame: &'b ShotFrame,
    take: &'b Take,
    opts: SelectOptions,
}

#[allow(clippy::too_many_arguments)]
fn choose_region(
    x: &Ctx,
    s: &Subject,
    region: &str,
    space: ViewSpace,
    angle: Option<(f64, f64)>,
    view: Option<&ViewSpec>,
    prev: Option<&str>,
    out: &mut Out,
) -> RegionChoice {
    let (yaw, pitch) = angle.unwrap_or((0.0, 0.0));
    let mut choice = RegionChoice {
        entity: s.id.clone(),
        region: region.to_string(),
        space,
        yaw_deg: yaw,
        pitch_deg: pitch,
        view: view.map(|v| v.id.clone()),
        drawing: None,
        mirrored: false,
        correctives: Vec::new(),
        reason: if prev.is_some() {
            ChoiceReason::Entered
        } else {
            ChoiceReason::ShotStart
        },
        need: None,
        switches: 0,
    };
    let region_layers = |owner: &DocRef| -> Vec<String> {
        let mut v: Vec<String> = x
            .lib
            .drawings_of(owner)
            .filter(|d| d.region == region)
            .flat_map(|d| d.layers.iter().map(|l| l.surface.clone()))
            .collect();
        v.sort();
        v.dedup();
        v
    };
    let need = |out: &mut Out,
                    choice: &mut RegionChoice,
                    kind: NeedKind,
                    nearest: Option<String>,
                    outside: f64,
                    layers: Vec<String>,
                    detail: String| {
        choice.need = Some(kind);
        out.needs.push(NeedSample {
            frame: out.frame,
            shot: out.shot.clone(),
            entity: s.id.clone(),
            owner: s.owner.to_string(),
            region: region.to_string(),
            kind,
            space,
            yaw_deg: yaw,
            pitch_deg: pitch,
            joints: s.joints.clone(),
            grips: s.grips.clone(),
            view: choice.view.clone(),
            nearest,
            outside_deg: outside,
            layers,
            detail,
        });
    };

    // 1. Góc.
    let Some(view) = view else {
        // Hệ tay lệch hẳn hệ thân (> POSE_FLIP_YAW_DEG) mà rơi ra ngoài miền: thường là pole bị
        // lật (lỗi tư thế), không chỉ thiếu tranh — ghi chú để người làm không vội gửi phiếu vẽ
        // (review M2, đặc tả m7 / đối kháng C8).
        if matches!(space, ViewSpace::ArmLeft | ViewSpace::ArmRight) && angle.is_some() {
            if let Some(&(_, body_yaw, _)) = s.angles.iter().find(|a| a.0 == ViewSpace::Body) {
                let diff = (yaw - body_yaw + 540.0).rem_euclid(360.0) - 180.0;
                if diff.abs() > POSE_FLIP_YAW_DEG {
                    out.issue(
                        Issue::note(
                            codes::POSE_FLIP_SUSPECT,
                            "Hệ tay lệch hẳn hệ thân và ra ngoài miền góc: kiểm pole/mặt phẳng gập \
                             trước khi yêu cầu vẽ thêm",
                        )
                        .evidence(format!(
                            "armYaw={yaw:.1}° bodyYaw={body_yaw:.1}° lệch={:.1}° ngưỡng={POSE_FLIP_YAW_DEG}°",
                            diff.abs()
                        )),
                        &[&s.id, region],
                    );
                }
            }
        }
        let mut best: Option<(f64, &ViewSpec)> = None;
        if angle.is_some() {
            for v in s.views.iter().filter(|v| v.space == space) {
                let d = outside_domain(v.yaw_deg, v.pitch_deg, yaw, pitch);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, v));
                }
            }
        }
        let detail = match angle {
            None => format!("Không đo được góc nhìn của hệ {}", space_name(space)),
            Some(_) => format!(
                "Hệ {} nhìn từ yaw {yaw:.1}°, pitch {pitch:.1}°: không góc tranh nào chứa",
                space_name(space)
            ),
        };
        need(
            out,
            &mut choice,
            NeedKind::View,
            best.map(|(_, v)| v.id.clone()),
            best.map_or(0.0, |(d, _)| d),
            region_layers(&s.owner),
            detail,
        );
        return choice;
    };
    if view.missing.iter().any(|m| m == region) {
        need(
            out,
            &mut choice,
            NeedKind::View,
            Some(view.id.clone()),
            0.0,
            region_layers(&s.owner),
            format!("Góc {} khai báo thiếu vùng {region}", view.id),
        );
        return choice;
    }

    // 2. Gương.
    let source = view.mirror_of.as_deref().unwrap_or(view.id.as_str());
    let pool: Vec<&Drawing> = x
        .lib
        .drawings_for(&s.owner, source)
        .filter(|d| d.region == region)
        .collect();
    if pool.is_empty() {
        need(
            out,
            &mut choice,
            NeedKind::View,
            Some(view.id.clone()),
            0.0,
            region_layers(&s.owner),
            format!("Góc {source} chưa có tranh cho vùng {region}"),
        );
        return choice;
    }
    if view.mirror_of.is_some() {
        let policy = pool
            .iter()
            .map(|d| d.mirror_policy)
            .chain([s.policy])
            .min_by_key(|p| match p {
                MirrorPolicy::Forbid => 0,
                MirrorPolicy::Review => 1,
                MirrorPolicy::Allow => 2,
            })
            .unwrap_or(MirrorPolicy::Forbid);
        match policy {
            MirrorPolicy::Forbid => {
                out.issue(
                    Issue::block(
                        codes::MIRROR_FORBIDDEN,
                        "Góc cần lật gương nhưng chính sách gương cấm; không lật",
                    )
                    .evidence(format!("view={} mirrorOf={source}", view.id)),
                    &[&s.id, region],
                );
                need(
                    out,
                    &mut choice,
                    NeedKind::Mirror,
                    Some(source.to_string()),
                    0.0,
                    region_layers(&s.owner),
                    format!("Góc {} là gương của {source} nhưng cấm lật gương", view.id),
                );
                return choice;
            }
            MirrorPolicy::Review => out.issue(
                Issue::review(codes::MIRROR_USED, "Dùng tranh lật gương; cần duyệt")
                    .evidence(format!("view={} mirrorOf={source}", view.id)),
                &[&s.id, region],
            ),
            MirrorPolicy::Allow => out.issue(
                Issue::note(codes::MIRROR_USED, "Dùng tranh lật gương (được phép)")
                    .evidence(format!("view={} mirrorOf={source}", view.id)),
                &[&s.id, region],
            ),
        }
        choice.mirrored = true;
    }

    // 2b. Miền góc riêng của từng tranh (có thể hẹp hơn miền của góc tranh): tranh không phủ góc
    // hiện tại không được dùng. Nới bằng trễ của góc để không nháy cùng lúc với bộ chọn góc.
    let margin = view.hysteresis_deg.max(0.0);
    let src_yaw = source_yaw(s.views, view, yaw);
    let covering: Vec<&Drawing> = pool
        .iter()
        .copied()
        .filter(|d| drawing_covers(d, src_yaw, pitch, margin))
        .collect();
    if covering.is_empty() {
        let mut best: Option<(f64, &Drawing)> = None;
        for d in &pool {
            let dist = outside_domain(d.domain.yaw_deg, d.domain.pitch_deg, src_yaw, pitch);
            if best.is_none_or(|(b, _)| dist < b) {
                best = Some((dist, d));
            }
        }
        need(
            out,
            &mut choice,
            NeedKind::View,
            best.map(|(_, d)| d.doc_ref().to_string()),
            best.map_or(0.0, |(d, _)| d),
            region_layers(&s.owner),
            format!(
                "Góc {} có tranh cho vùng {region} nhưng miền riêng của mọi tranh không chứa yaw \
                 {yaw:.1}°, pitch {pitch:.1}°",
                view.id
            ),
        );
        return choice;
    }
    let pool = covering;

    // 3. Quyền và duyệt.
    let mut usable: Vec<&Drawing> = Vec::new();
    let mut excluded: Vec<String> = Vec::new();
    for d in &pool {
        let id = d.doc_ref().to_string();
        if d.approval == Approval::Rejected {
            excluded.push(format!("{id}: rejected"));
            continue;
        }
        match rights_gate(x.lib, d, x.opts.purpose) {
            Ok(warn) => {
                if let Some(w) = warn {
                    out.issue(w, &[&s.id, region, &id]);
                }
                usable.push(d);
            }
            Err(why) => {
                // Ghi chú: cổng quyền làm đúng việc. Nếu vùng không còn tranh nào thì
                // `NEED_DRAWING(excluded)` mới là lỗi chặn.
                out.issue(
                    Issue::note(
                        codes::RIGHTS_EXCLUDED,
                        format!("Tranh bị loại khỏi lần dựng {}", x.opts.purpose.as_str()),
                    )
                    .evidence(why.clone()),
                    &[&s.id, region, &id],
                );
                excluded.push(format!("{id}: {why}"));
            }
        }
    }
    if usable.is_empty() {
        need(
            out,
            &mut choice,
            NeedKind::Excluded,
            pool.first().map(|d| d.doc_ref().to_string()),
            0.0,
            region_layers(&s.owner),
            format!("Mọi tranh của vùng bị loại: {}", excluded.join("; ")),
        );
        return choice;
    }

    // 4. Nắm.
    let gripped: Vec<&Drawing> = usable.iter().copied().filter(|d| grips_fit(d, s)).collect();
    if gripped.is_empty() {
        let state: Vec<String> = s.grips.keys().map(|k| format!("{k}=true")).collect();
        need(
            out,
            &mut choice,
            NeedKind::Grip,
            usable.first().map(|d| d.doc_ref().to_string()),
            0.0,
            region_layers(&s.owner),
            format!(
                "Không tranh nào khớp trạng thái nắm [{}]",
                if state.is_empty() { "không nắm".to_string() } else { state.join(", ") }
            ),
        );
        return choice;
    }

    // 5. Tư thế (tranh đang dùng được nới trễ).
    let margin_of = |d: &Drawing| {
        if prev == Some(d.doc_ref().to_string().as_str()) {
            POSE_HYSTERESIS_DEG
        } else {
            0.0
        }
    };
    let fits: Vec<(&Drawing, bool)> = gripped
        .iter()
        .filter_map(|d| {
            let (ok, bend) = pose_fit(d, s, margin_of(d), choice.mirrored);
            ok.then_some((*d, bend))
        })
        .collect();
    if fits.is_empty() {
        let mut best: Option<(f64, &Drawing)> = None;
        for d in &gripped {
            let dist = d
                .domain
                .poses
                .iter()
                .filter_map(|p| s.joints.get(&p.joint).map(|a| outside_band(p.angle_deg, *a)))
                .fold(0.0, f64::max);
            if best.is_none_or(|(b, _)| dist < b) {
                best = Some((dist, d));
            }
        }
        let joints: Vec<String> = s
            .joints
            .iter()
            .map(|(j, a)| format!("{j}={a:.1}°"))
            .collect();
        need(
            out,
            &mut choice,
            NeedKind::Pose,
            best.map(|(_, d)| d.doc_ref().to_string()),
            best.map_or(0.0, |(d, _)| d),
            region_layers(&s.owner),
            format!("Không tranh nào phủ góc gập [{}]", joints.join(", ")),
        );
        return choice;
    }
    let good: Vec<&Drawing> = fits.iter().filter(|f| f.1).map(|f| f.0).collect();
    let bend_mismatch = good.is_empty();
    let pick_from: Vec<&Drawing> = if bend_mismatch {
        fits.iter().map(|f| f.0).collect()
    } else {
        good
    };

    // 6. Ưu tiên và trễ.
    let ranked = rank(x.lib, pick_from.clone(), &pool, s);
    let kept = prev.and_then(|p| ranked.iter().find(|d| d.doc_ref().to_string() == p));
    let chosen: &Drawing = match kept {
        Some(k) => {
            // Hình bù đã duyệt của tranh đang dùng trỏ tới tranh thay thế hợp lệ: đổi.
            let replacement = k
                .correctives
                .iter()
                .filter(|c| c.approved && corrective_active(s, c))
                .filter_map(|c| c.replacement.as_ref())
                .find_map(|r| ranked.iter().find(|d| d.doc_ref() == *r));
            match replacement {
                Some(r) => {
                    choice.reason = ChoiceReason::Replacement;
                    r
                }
                None => {
                    choice.reason = ChoiceReason::Kept;
                    k
                }
            }
        }
        None => ranked[0],
    };
    choice.drawing = Some(chosen.doc_ref().to_string());
    let chosen_id = chosen.doc_ref().to_string();
    if bend_mismatch {
        let joints: Vec<String> = s
            .bends
            .iter()
            .map(|(j, b)| format!("{j}={b:+.1}°"))
            .collect();
        out.issue(
            Issue::block(
                codes::BEND_SIDE_MISMATCH,
                "Phía gập trên ảnh ngược bendSign của mọi tranh hợp miền tư thế; dùng tranh gần \
                 nhất",
            )
            .evidence(format!(
                "góc gập có dấu trên ảnh [{}]; mirrored={}",
                joints.join(", "),
                choice.mirrored
            )),
            &[&s.id, region, &chosen_id],
        );
    }
    // Hình bù đang hoạt động (cùng quy tắc với bộ biến dạng). Hình bù chưa duyệt (SPEC 475): bản
    // xem thử vẫn áp, ghi chú như mọi tranh nháp (`VIEW_NOT_APPROVED`); bản xuất KHÔNG áp và báo
    // review vì hình xuất khác hình xem thử.
    for c in chosen.correctives.iter().filter(|c| corrective_active(s, c)) {
        let effective = !c.offsets.is_empty() || c.width_scale != 1.0;
        if !c.approved && effective {
            let detail = format!(
                "corrective={} joint={} angleDeg=[{}, {}] θ={:.1}°",
                c.id,
                c.joint,
                c.angle_deg[0],
                c.angle_deg[1],
                s.joints.get(&c.joint).copied().unwrap_or(f64::NAN)
            );
            let at: [&str; 4] = [&s.id, region, &chosen_id, &c.id];
            if x.opts.purpose == RenderPurpose::Export {
                out.issue(
                    Issue::review(
                        codes::CORRECTIVE_NOT_APPROVED,
                        "Hình bù chưa được người vẽ duyệt: bản xuất KHÔNG áp (khác bản xem thử)",
                    )
                    .evidence(detail),
                    &at,
                );
                continue;
            }
            out.issue(
                Issue::note(
                    codes::CORRECTIVE_NOT_APPROVED,
                    "Hình bù chưa được người vẽ duyệt: chỉ áp cho bản xem thử",
                )
                .evidence(detail),
                &at,
            );
        }
        choice.correctives.push(c.id.clone());
    }

    // 7. Lớp của vùng ngón khi tranh đang nắm.
    let surfaces: Vec<&str> = chosen.layers.iter().map(|l| l.surface.as_str()).collect();
    for g in chosen.domain.grips.iter().filter(|g| g.gripping) {
        for c in x.frame.contacts.iter().filter(|c| c.mode.is_locking()) {
            let other = if c.source.owner == s.id && c.source.socket == g.socket {
                &c.target
            } else if c.target.owner == s.id && c.target.socket == g.socket {
                &c.source
            } else {
                continue;
            };
            let Some(prop) = x.lib.prop_of(x.take, &other.owner) else {
                continue;
            };
            for zone in prop.finger_zones.iter().filter(|z| z.socket == other.socket) {
                let missing: Vec<String> = zone
                    .layers
                    .iter()
                    .filter(|l| !surfaces.contains(&l.as_str()))
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    need(
                        out,
                        &mut choice,
                        NeedKind::Layers,
                        Some(chosen.doc_ref().to_string()),
                        0.0,
                        missing.clone(),
                        format!(
                            "Tranh {} nắm {}.{} nhưng thiếu lớp vùng ngón [{}] của {}",
                            chosen.doc_ref(),
                            other.owner,
                            other.socket,
                            missing.join(", "),
                            zone.id
                        ),
                    );
                }
            }
        }
    }
    choice
}

/// Chọn tranh cho mọi vùng của mọi thực thể tại một khung. `state` là trạng thái sau khung trước
/// (rỗng hoặc của shot khác → coi như đầu shot). Trả lựa chọn và trạng thái mới.
pub fn select_frame(
    lib: &Library,
    take: &Take,
    frame: &ShotFrame,
    state: &SelectionState,
    opts: &SelectOptions,
) -> (FrameChoice, SelectionState) {
    let fresh = SelectionState::default();
    let prev = if state.shot.as_deref() == Some(frame.shot.as_str()) {
        state
    } else {
        &fresh
    };
    let mut next = SelectionState {
        shot: Some(frame.shot.clone()),
        frame: Some(frame.frame),
        views: BTreeMap::new(),
        drawings: BTreeMap::new(),
        depths: prev.depths.clone(),
        switches: BTreeMap::new(),
    };
    let mut out = Out {
        take: take.doc_ref().to_string(),
        frame: frame.frame,
        shot: frame.shot.clone(),
        needs: Vec::new(),
        issues: Vec::new(),
    };
    let x = Ctx {
        lib,
        frame,
        take,
        opts: *opts,
    };
    let mut regions = Vec::new();
    for s in subjects(lib, take, frame) {
        // Vùng → hệ góc, theo góc của các tranh của thực thể.
        let mut spaces: BTreeMap<String, ViewSpace> = BTreeMap::new();
        for d in lib.drawings_of(&s.owner) {
            if let Some(v) = s.views.iter().find(|v| v.id == d.view) {
                spaces.entry(d.region.clone()).or_insert(v.space);
            }
        }
        if spaces.is_empty() {
            // Chưa có tranh nào: một phiếu cho cả thực thể theo hệ thân (vật: hệ vật).
            let space = s
                .angles
                .iter()
                .map(|a| a.0)
                .find(|sp| matches!(sp, ViewSpace::Body | ViewSpace::Prop))
                .unwrap_or(ViewSpace::Body);
            spaces.insert(ALL_REGIONS.to_string(), space);
        }
        let mut chosen_views: BTreeMap<ViewSpace, Option<&ViewSpec>> = BTreeMap::new();
        for (region, space) in &spaces {
            let angle = s
                .angles
                .iter()
                .find(|a| a.0 == *space)
                .map(|a| (a.1, a.2));
            let vkey = key(&s.id, space_name(*space));
            let view = *chosen_views.entry(*space).or_insert_with(|| {
                let v = angle.and_then(|(y, p)| {
                    select_view(s.views, *space, y, p, prev.views.get(&vkey).map(String::as_str))
                });
                if let (Some(v), Some(old)) = (v, prev.views.get(&vkey)) {
                    if *old != v.id {
                        out.issue(
                            Issue::note(codes::VIEW_SWITCH_IN_SHOT, "Đổi góc tranh giữa shot")
                                .evidence(format!(
                                    "{} → {} tại yaw {:.1}°, pitch {:.1}°",
                                    old,
                                    v.id,
                                    angle.map_or(0.0, |a| a.0),
                                    angle.map_or(0.0, |a| a.1)
                                )),
                            &[&s.id, space_name(*space)],
                        );
                    }
                }
                v
            });
            if let Some(v) = view {
                next.views.insert(vkey, v.id.clone());
            }
            let rkey = key(&s.id, region);
            let prev_drawing = prev.drawings.get(&rkey).map(String::as_str);
            let mut c = if region == ALL_REGIONS {
                let (yaw, pitch) = angle.unwrap_or((0.0, 0.0));
                out.needs.push(NeedSample {
                    frame: frame.frame,
                    shot: frame.shot.clone(),
                    entity: s.id.clone(),
                    owner: s.owner.to_string(),
                    region: region.clone(),
                    kind: NeedKind::View,
                    space: *space,
                    yaw_deg: yaw,
                    pitch_deg: pitch,
                    joints: s.joints.clone(),
                    grips: s.grips.clone(),
                    view: view.map(|v| v.id.clone()),
                    nearest: None,
                    outside_deg: 0.0,
                    layers: Vec::new(),
                    detail: format!("{} chưa có tranh nào", s.owner),
                });
                RegionChoice {
                    entity: s.id.clone(),
                    region: region.clone(),
                    space: *space,
                    yaw_deg: yaw,
                    pitch_deg: pitch,
                    view: view.map(|v| v.id.clone()),
                    drawing: None,
                    mirrored: false,
                    correctives: Vec::new(),
                    reason: ChoiceReason::ShotStart,
                    need: Some(NeedKind::View),
                    switches: 0,
                }
            } else {
                choose_region(&x, &s, region, *space, angle, view, prev_drawing, &mut out)
            };
            // Nháy: đếm lần đổi tranh trong cửa sổ.
            let mut recent: Vec<i64> = prev
                .switches
                .get(&rkey)
                .map(|v| {
                    v.iter()
                        .copied()
                        .filter(|f| frame.frame - f < FLICKER_WINDOW_FRAMES)
                        .collect()
                })
                .unwrap_or_default();
            if let (Some(old), Some(new)) = (prev_drawing, c.drawing.as_deref()) {
                if old != new {
                    recent.push(frame.frame);
                }
            }
            c.switches = recent.len() as u32;
            if recent.len() > 1 {
                out.issue(
                    Issue::review(
                        codes::SELECTION_FLICKER,
                        format!(
                            "Vùng đổi tranh {} lần trong {FLICKER_WINDOW_FRAMES} khung",
                            recent.len()
                        ),
                    )
                    .evidence(format!("frames={recent:?}")),
                    &[&s.id, region],
                );
            }
            if !recent.is_empty() {
                next.switches.insert(rkey.clone(), recent);
            }
            if let Some(d) = &c.drawing {
                next.drawings.insert(rkey, d.clone());
            }
            regions.push(c);
        }
    }
    (
        FrameChoice {
            frame: frame.frame,
            shot: frame.shot.clone(),
            regions,
            needs: out.needs,
            issues: out.issues,
        },
        next,
    )
}

/// Chọn tranh cho một chuỗi khung liên tiếp (tăng dần). `start` là trạng thái đã lưu trước khung
/// đầu (hoặc `None`). Trả lựa chọn từng khung và trạng thái sau khung cuối.
pub fn select_frames(
    lib: &Library,
    take: &Take,
    frames: &[ShotFrame],
    start: Option<&SelectionState>,
    opts: &SelectOptions,
) -> (Vec<FrameChoice>, SelectionState) {
    let mut state = start.cloned().unwrap_or_default();
    let mut out = Vec::with_capacity(frames.len());
    for f in frames {
        let (c, next) = select_frame(lib, take, f, &state, opts);
        out.push(c);
        state = next;
    }
    (out, state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::art::{box_views, dress_character, test_art, ArtFaults, ArtLook, CastMember};
    use crate::fixture::scenes::{t03_handoff, Proportions};
    use crate::model::BodySide;

    #[test]
    fn mirrored_drawing_expects_flipped_bend_side() {
        // Review M2 (đúng đắn 3): tranh lật gương đổi phía gập trên ảnh.
        let p = Proportions::ink_tall();
        let sc = t03_handoff(&p).unwrap();
        let look = ArtLook::of(&p);
        let lan = dress_character(&sc.characters[0], BodySide::Right, look);
        let cast = [CastMember {
            character: &lan,
            camera_side: BodySide::Right,
        }];
        let art = test_art(look, &p, &cast, None, &ArtFaults::default()).unwrap();
        let drawings = art.selection_drawings();
        let (d, pd) = drawings
            .iter()
            .find_map(|d| d.domain.poses.iter().find(|q| q.bend_sign.is_some()).map(|q| (d, q)))
            .expect("tranh có bendSign");
        let sign = f64::from(pd.bend_sign.unwrap());
        let mid = 0.5 * (pd.angle_deg[0] + pd.angle_deg[1]);
        let subject = |bend: f64| Subject {
            id: "lan".into(),
            owner: lan.doc_ref(),
            views: &[],
            policy: MirrorPolicy::Allow,
            angles: Vec::new(),
            joints: [(pd.joint.clone(), mid)].into_iter().collect(),
            bends: [(pd.joint.clone(), bend)].into_iter().collect(),
            turns: BTreeMap::new(),
            grips: BTreeMap::new(),
        };
        let same = subject(sign * 40.0);
        let flipped = subject(-sign * 40.0);
        assert_eq!(pose_fit(d, &same, 0.0, false), (true, true));
        assert_eq!(pose_fit(d, &same, 0.0, true), (true, false));
        assert_eq!(pose_fit(d, &flipped, 0.0, true), (true, true));
        assert_eq!(pose_fit(d, &flipped, 0.0, false), (true, false));
        // Gần thẳng: không so phía gập (cả hai chiều đều đạt).
        assert_eq!(pose_fit(d, &subject(-sign * 2.0), 0.0, false), (true, true));
    }

    #[test]
    fn mirror_yaw_reflects_through_the_view_pair() {
        let asset = DocRef::new("box".to_string(), 1);
        let views = box_views(&asset);
        let back = views.iter().find(|v| v.id == "box.back").unwrap();
        let side_l = views.iter().find(|v| v.id == "box.side.L").unwrap();
        // Hộp trước/sau: y ↦ 180° − y; trái/phải: y ↦ −y.
        assert!((source_yaw(&views, back, 0.0) - 180.0).abs() < 1e-9);
        assert!((source_yaw(&views, back, 50.0) - 130.0).abs() < 1e-9);
        assert!((source_yaw(&views, side_l, -90.0) - 90.0).abs() < 1e-9);
        let front = views.iter().find(|v| v.id == "box.front").unwrap();
        assert_eq!(source_yaw(&views, front, 200.0), 200.0);
    }
}
