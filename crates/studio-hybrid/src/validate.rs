//! Kiểm ngữ nghĩa sau khi đọc JSON.
//!
//! Schema nghiêm (`deny_unknown_fields`) chỉ kiểm cấu trúc. Module này kiểm phần còn lại: tham
//! chiếu sai, số không hữu hạn, khoảng sai hoặc đảo, ID trùng, góc tranh thiếu, khóa xung đột,
//! quaternion không đơn vị, fps và độ dài cảnh không khớp v5, tiếp xúc chồng nhau trái phép, nguồn
//! điều khiển vật chồng hoặc hở.
//!
//! Mỗi hàm `validate_*` trả danh sách [`Issue`]. Quy ước `Issue.ids`:
//!
//! - `ids[0]` luôn là tài liệu chứa lỗi: `id@version` của take, nhân vật, đạo cụ, tranh, phong
//!   cách, tài sản; ID của bản vá; hoặc `hybrid/project.json` cho dữ liệu nằm trong manifest.
//! - Với dữ liệu trong manifest thuộc một cảnh (shot, nhịp kể), [`validate_bundle`] đặt `ids[1]`
//!   là `sceneId`.
//! - Các ID sau đó đi từ ngoài vào trong: nút chứa lỗi (ví dụ `box.drivers[1]`, `s01.camera`)
//!   rồi tới các thực thể liên quan. Lỗi của kho đối tượng mang `[ghim, digest]`.
//!
//! [`validate_bundle`] gom tất cả thành [`ValidationReport`], gắn `Issue.check` là phép kiểm
//! sinh ra lỗi và ghi rõ phép nào đã chạy, phép nào `NOT_RUN`. Một phép kiểm chỉ là `VALIDATED`
//! khi nó thực sự có đối tượng để kiểm và kiểm được: gói chưa có tranh, tài sản, nhịp kể, cảnh
//! đã duyệt hay rig chưa khai báo chi đều cho `NOT_RUN` kèm lý do.
use crate::canon;
use crate::clock::{seconds_to_tick, Fps, Tick, TickRange, TICKS_PER_SECOND};
use crate::ids::{side_suffix, Digest, DocRef, Pin, SocketRef};
use crate::issue::{codes, CheckStatus, Issue, ValidationReport};
use crate::library::{Bundle, Library};
use crate::math::{Quat, Transform, Vec3, UNIT_EPS};
use crate::model::view::{pitch_overlap, yaw_domain_is_normal, yaw_domain_within, yaw_overlap};
use crate::model::{
    is_hex_color, is_prop_pseudo_socket, signed_area2, Approval, Asset, BodySide, Character,
    DraftStatus, Drawing, DrawingDraft, DrawingLayer, EndKind, Entity, HybridCamera, JoinKind,
    LayerKind, StrokeEnd, StrokeRole,
    HybridManifest, HybridScene, HybridShot, JointLimit, LimbChain, LockTarget, MirrorPolicy,
    Patch, PatchBase, PatchOp, Projection, Prop, PropDriver, RightPurpose, RightState,
    StagePoint, StateRelation, StoryBeat, Style, SurfaceRef, Take, TargetSpace, V5Snapshot,
    ViewSpace, ViewSpec, SCHEMA_VERSION,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Tên các phép kiểm trong [`ValidationReport`].
pub mod checks {
    pub const FINITE_NUMBERS: &str = "FINITE_NUMBERS";
    pub const UNIQUE_IDS: &str = "UNIQUE_IDS";
    pub const REFERENCES: &str = "REFERENCES";
    pub const TIME_RANGES: &str = "TIME_RANGES";
    pub const UNIT_VECTORS: &str = "UNIT_VECTORS";
    pub const VALUES: &str = "VALUES";
    pub const V5_LINK: &str = "V5_LINK";
    pub const CONTACTS: &str = "CONTACTS";
    pub const PROP_DRIVERS: &str = "PROP_DRIVERS";
    pub const LOCKS: &str = "LOCKS";
    pub const SHOTS: &str = "SHOTS";
    pub const SKELETON: &str = "SKELETON";
    pub const VIEW_SET: &str = "VIEW_SET";
    pub const DRAWING_DATA: &str = "DRAWING_DATA";
    /// Dữ liệu quyền của tài sản: digest, bằng chứng, quyền còn `unknown`. KHÔNG phải cổng quyền
    /// cho một mục đích; cổng đó là [`RIGHTS_PURPOSE`].
    pub const RIGHTS_DATA: &str = "RIGHTS_DATA";
    /// Cổng quyền cho một mục đích cụ thể (xuất phim, gửi dịch vụ ngoài...); chỉ chạy khi người
    /// gọi nêu mục đích qua [`super::validate_bundle_for`].
    pub const RIGHTS_PURPOSE: &str = "RIGHTS_PURPOSE";
    pub const STORY_STATE: &str = "STORY_STATE";
    /// Cảnh `approved` có đủ dấu duyệt, digest cảnh v5, tài liệu đã duyệt và không còn lỗi chặn.
    pub const APPROVAL: &str = "APPROVAL";
    /// Đọc manifest và kho đối tượng (do `HybridStore` ghi nhận).
    pub const OBJECT_STORE: &str = "OBJECT_STORE";
    /// Cổng áp bản vá ([`super::validate_patch`]).
    pub const PATCH_GATE: &str = "PATCH_GATE";
    /// Bài thử trao hộp của phòng thí nghiệm (`fixture`).
    pub const LAB_FIXTURE: &str = "LAB_FIXTURE";
    /// Tầm với, giới hạn khớp và nhánh gập của IK (`solve`); có trong [`DEFERRED`] cho tới khi bộ
    /// giải take ghi kết quả thật bằng `ValidationReport::set`.
    pub const IK_REACH: &str = "IK_REACH";
    /// Góc khớp của lời giải (cổ tay: gập/lệch/xoắn; cẳng tay: xoắn) so với giới hạn giải phẫu
    /// khai báo trong rig (`solve::check`). `NOT_RUN` có lý do khi tay mang hướng khóa (tiếp xúc
    /// `lock_pose`, đích IK có hướng) mà rig không khai báo giới hạn cổ tay.
    pub const JOINT_LIMITS: &str = "JOINT_LIMITS";
    /// Độ trôi chân trụ theo pha (`solve::check`); hoãn cho tới khi có lời giải take.
    pub const FOOT_LOCK: &str = "FOOT_LOCK";
    /// Sai số vị trí/hướng của tiếp xúc khóa, khung nhả và lịch tiếp xúc (`solve::check`).
    pub const CONTACT_RESIDUAL: &str = "CONTACT_RESIDUAL";
    /// Khớp biến đổi của vật tại biên đổi nguồn điều khiển (`solve::check`).
    pub const DRIVER_CONTINUITY: &str = "DRIVER_CONTINUITY";
    /// Xuyên mặt đỡ và cặp bị cấm (`solve::check`).
    pub const NON_PENETRATION: &str = "NON_PENETRATION";
    /// Vật lơ lửng không có nguồn đỡ (`solve::check`).
    pub const FLOATING_PROP: &str = "FLOATING_PROP";
    /// Vận tốc root so với ý định di chuyển (`solve::check`).
    pub const TRAVEL_DIRECTION: &str = "TRAVEL_DIRECTION";
    /// Mốc chiếu ra ảnh qua camera của shot (`projection::check`): điểm không chiếu được và lệch
    /// mốc tiếp xúc trên ảnh so với `max(1 px, 0,003h)`.
    pub const PROJECTION: &str = "PROJECTION";
    /// Phía camera so với trục hành động khai báo, và vượt trục giữa hai shot liền nhau.
    pub const AXIS_SIDE: &str = "AXIS_SIDE";
    /// Liên tục qua cú cắt giữa các shot trên cùng take: người giữ vật, trạng thái vật, hướng thân
    /// trên màn hình. Chỉ có khi các khung đã chiếu chứa ít nhất một cú cắt.
    pub const CUT_CONTINUITY: &str = "CUT_CONTINUITY";
    /// Nhập bộ tranh (`import-drawing`): đường dẫn, PNG, SVG, hệ góc, lỗ alpha của ảnh nguồn,
    /// bản nháp từ ảnh phẳng.
    pub const ART_IMPORT: &str = "ART_IMPORT";
    /// Đối tượng điểm ảnh của tranh và bản nháp trong kho (`HybridStore::check`): có mặt, đúng
    /// SHA-256, là PNG RGBA 8 bit đúng canvas.
    pub const ART_OBJECTS: &str = "ART_OBJECTS";
    /// Góc nhìn thực tế nằm trong miền tranh: bộ chọn tranh (`art::select`) tìm được tranh cho
    /// mọi vùng ở mọi khung, hoặc ra `NEED_DRAWING`.
    pub const VIEW_DOMAIN_COVERAGE: &str = "VIEW_DOMAIN_COVERAGE";
    /// Kế hoạch thứ tự lớp của bộ chọn (`art::order`): độ sâu chiếu, luật của shot, vùng ngón.
    /// Khác `LAYER_ORDER` (đo trên hình cuối của renderer, bước sau).
    pub const LAYER_PLAN: &str = "LAYER_PLAN";
    /// Liền nét tại mối trên hình cuối (`hybrid render`): hở, lệch tiếp tuyến, nhảy bề rộng.
    pub const INK_CONTINUITY: &str = "INK_CONTINUITY";
    /// Điểm nắm trên hình cuối so với đích chiếu (`hybrid render`).
    pub const IMAGE_ANCHOR: &str = "IMAGE_ANCHOR";
    /// Điểm nắm khi lớp tay và lớp vật giữ hình khác nhịp (`hybrid render`).
    pub const EXPOSURE_ANCHOR: &str = "EXPOSURE_ANCHOR";
    /// Lật/gập lưới, độ giãn khung xương 2D (`hybrid render`).
    pub const DEFORMATION: &str = "DEFORMATION";
    /// Khớp lộ, viền vòng, lỗ alpha trong dải khớp (`hybrid render`).
    pub const JOINT_EXPOSURE: &str = "JOINT_EXPOSURE";
    /// Rung nét giữa các khung sau bù chuyển động (`hybrid render`).
    pub const INK_STABILITY: &str = "INK_STABILITY";
    /// Thứ tự lớp trên hình cuối: độ sâu, vùng ngón (`hybrid render`).
    pub const LAYER_ORDER: &str = "LAYER_ORDER";
    /// Trình bày: viền sáng mép alpha, nét ở cỡ 25% (`hybrid render`).
    pub const PRESENTATION: &str = "PRESENTATION";
    pub const OTHER: &str = "OTHER";

    /// Các phép kiểm tĩnh mà [`super::validate_bundle`] chạy, theo thứ tự báo cáo.
    pub const STATIC: &[&str] = &[
        FINITE_NUMBERS,
        UNIQUE_IDS,
        REFERENCES,
        TIME_RANGES,
        UNIT_VECTORS,
        VALUES,
        CONTACTS,
        PROP_DRIVERS,
        LOCKS,
        SHOTS,
        SKELETON,
        VIEW_SET,
        DRAWING_DATA,
        RIGHTS_DATA,
        STORY_STATE,
    ];

    /// Các phép kiểm thuộc mốc sau; luôn được ghi `NOT_RUN` kèm lý do cho tới khi có bộ giải.
    pub const DEFERRED: &[(&str, &str)] = &[
        (
            "IK_REACH",
            "Chưa có bộ giải FK/IK 3D: tầm với, giới hạn khớp và nhánh gập chưa được kiểm",
        ),
        (
            "JOINT_LIMITS",
            "Chưa giải take: góc cổ tay và xoắn cẳng tay chưa được so với giới hạn khớp của rig",
        ),
        ("FOOT_LOCK", "Chưa có bộ giải khóa gót/đế/mũi: độ trôi chân trụ chưa được đo"),
        ("CONTACT_RESIDUAL", "Chưa giải take: sai số vị trí và hướng tại tiếp xúc chưa được đo"),
        ("DRIVER_CONTINUITY", "Chưa giải take: biến đổi của vật tại biên đổi nguồn chưa được so"),
        ("PROJECTION", "Chưa có camera: mốc chưa được chiếu ra ảnh"),
        (
            "VIEW_DOMAIN_COVERAGE",
            "Chưa có camera: chưa biết góc nhìn thực tế có nằm trong miền tranh",
        ),
        ("INK_CONTINUITY", "Chưa có renderer hybrid: liền nét, lộ khớp và rung nét chưa được đo"),
        ("IMAGE_ANCHOR", "Chưa có renderer hybrid: điểm nắm trên hình cuối chưa được đo"),
        (
            "NON_PENETRATION",
            "Chưa giải take: tay, chân và vật xuyên qua nhau hoặc qua mặt đỡ chưa được đo",
        ),
        (
            "FLOATING_PROP",
            "Chưa giải take: vật lơ lửng khi không có tay, mặt đỡ hay quỹ đạo tự do chưa được đo",
        ),
        (
            "TRAVEL_DIRECTION",
            "Chưa giải take: vận tốc root chưa được so với ý định di chuyển và hướng thân",
        ),
        ("AXIS_SIDE", "Chưa có camera: phía của camera so với trục hành động chưa được kiểm"),
        (
            "SWEPT_VOLUME",
            "Chưa giải take: vùng quét của bộ phận có bản lề chưa được so với thân, chân diễn viên",
        ),
        (
            "EXPOSURE_ANCHOR",
            "Chưa có renderer hybrid: điểm nắm khi lớp tay và lớp vật giữ hình khác nhịp chưa được đo",
        ),
        (
            "DEFORMATION",
            "Chưa chạy hybrid render: lật/gập lưới, độ giãn và chiều gập chưa được đo",
        ),
        (
            "JOINT_EXPOSURE",
            "Chưa chạy hybrid render: khớp lộ, viền vòng và lỗ alpha trên hình cuối chưa được đo",
        ),
        ("INK_STABILITY", "Chưa chạy hybrid render: rung nét giữa các khung chưa được đo"),
        (
            "LAYER_ORDER",
            "Chưa chạy hybrid render: thứ tự lớp so với độ sâu và vùng ngón chưa được đo",
        ),
        (
            "PRESENTATION",
            "Chưa chạy hybrid render: viền sáng ở mép alpha và nét ở cỡ 25% chưa được đo",
        ),
    ];
}

/// Phép kiểm mà một lỗi được ghi vào: tên phép tĩnh đã gán sẵn trong `issue.check` (ví dụ phép
/// đo liền nét trên hình nghỉ được ghi dưới `DRAWING_DATA` dù mã thuộc `INK_CONTINUITY`), nếu
/// không thì theo [`check_of`].
pub fn check_for(issue: &Issue) -> &'static str {
    checks::STATIC
        .iter()
        .find(|n| **n == issue.check)
        .copied()
        .unwrap_or_else(|| check_of(&issue.code))
}

/// Dải trễ (độ) giữa hai miền tư thế liền kề của cùng vùng, cùng góc: hai miền phải chồng nhau
/// ít nhất `2·POSE_HYSTERESIS_DEG` để bộ chọn không đổi tranh qua lại quanh biên.
pub const POSE_HYSTERESIS_DEG: f64 = 3.0;

/// Phép kiểm chịu trách nhiệm cho một mã lỗi.
pub fn check_of(code: &str) -> &'static str {
    use codes::*;
    match code {
        NON_FINITE_NUMBER => checks::FINITE_NUMBERS,
        DUPLICATE_ID | EMPTY_ID | BAD_ID => checks::UNIQUE_IDS,
        BAD_REFERENCE | UNPINNED_REFERENCE | PIN_CONFLICT | DIGEST_MISMATCH => checks::REFERENCES,
        // Mọi lỗi đọc đĩa thuộc phép kiểm kho, trùng nơi `HybridStore::check` ghi chúng.
        JSON_SYNTAX | SCHEMA_MISMATCH | IO_ERROR | OBJECT_MISSING | OBJECT_CORRUPT | BAD_DIGEST
        | PROJECT_LOCKED | REVISION_CONFLICT | REVISION_NOT_FOUND => {
            checks::OBJECT_STORE
        }
        BAD_RANGE | RANGE_OUT_OF_TAKE | TICK_OFF_FRAME | KEY_ORDER | MISSING_ROOT
        | SPAN_OVERLAP => checks::TIME_RANGES,
        QUAT_NOT_UNIT | BAD_VECTOR => checks::UNIT_VECTORS,
        BAD_VALUE | BAD_TOLERANCE | BAD_CAMERA | SCHEMA_VERSION_UNSUPPORTED | FPS_UNSUPPORTED
        | UNIT_MISMATCH => checks::VALUES,
        LINK_PROJECT_ID_MISMATCH | LINK_TITLE_CHANGED | LINK_FPS_MISMATCH | LINK_SCENE_MISSING
        | LINK_SCENE_AMBIGUOUS | LINK_SCENE_CHANGED | LINK_DURATION_MISMATCH => checks::V5_LINK,
        CONTACT_OVERLAP | CONTACT_SLIDE_RULE | CONTACT_OFF_LIMB | GRIP_SIDE_MISMATCH => {
            checks::CONTACTS
        }
        PROP_DRIVER_GAP | PROP_DRIVER_OVERLAP | DRIVER_WITHOUT_CONTACT | DRIVER_CYCLE => {
            checks::PROP_DRIVERS
        }
        LOCK_CONFLICT | SUPPORT_OVERLAP => checks::LOCKS,
        SHOT_OVERLAP | SHOT_GAP | LAYER_ORDER_CYCLE => checks::SHOTS,
        SKELETON_MISSING | BONE_CYCLE | LIMB_CHAIN | LIMB_LENGTH_MISMATCH | SIDE_MISMATCH => {
            checks::SKELETON
        }
        VIEW_MISSING | VIEW_INCOMPLETE | VIEW_NOT_APPROVED | MIRROR_FORBIDDEN | VIEW_OVERLAP => {
            checks::VIEW_SET
        }
        MESH_INDEX | MESH_WEIGHTS | MESH_DEGENERATE | EXCEPTION_INCOMPLETE
        | VIEW_DOMAIN_MISMATCH => checks::DRAWING_DATA,
        ASSET_DIGEST_PENDING | RIGHTS_UNKNOWN | RIGHTS_EVIDENCE_MISSING => checks::RIGHTS_DATA,
        RIGHTS_DENIED | NOT_APPROVED => checks::RIGHTS_PURPOSE,
        BEAT_STATE_MISMATCH => checks::STORY_STATE,
        APPROVAL_INCOMPLETE => checks::APPROVAL,
        PATCH_BASE_PENDING | PATCH_STALE | PATCH_SCOPE | PATCH_LOCKED | PATCH_NO_TARGET
        | PATCH_CONTEXT_MISSING | PATCH_NOT_APPLICABLE | PATCH_RESULT_INVALID => checks::PATCH_GATE,
        AXIS_MISMATCH | BONE_LENGTH | BEND_SIDE | CONTACT_RESIDUAL | PHASE_MISMATCH => {
            checks::LAB_FIXTURE
        }
        IK_TOO_FAR | IK_TOO_NEAR | IK_SINGULAR | IK_JOINT_LIMIT | IK_POLE_DEGENERATE
        | IK_BRANCH_HELD | IK_ORIENTATION_LIMIT | BONE_STRETCH | BEND_FLIP | FLEX_OUT_OF_RANGE => {
            checks::IK_REACH
        }
        JOINT_LIMIT_EXCEEDED => checks::JOINT_LIMITS,
        FOOT_SLIDE | SUPPORT_WRONG_FOOT | AUTHORED_FOOT_DRIFT => checks::FOOT_LOCK,
        CONTACT_POSITION_ERROR | CONTACT_ANGLE_ERROR | CONTACT_RELEASE_JUMP
        | CONTACT_ENGAGE_JUMP | CONTACT_EVENT_MISMATCH => checks::CONTACT_RESIDUAL,
        DRIVER_JUMP => checks::DRIVER_CONTINUITY,
        PENETRATION => checks::NON_PENETRATION,
        PROP_FLOATING => checks::FLOATING_PROP,
        TRAVEL_REVERSED | TRAVEL_MISMATCH => checks::TRAVEL_DIRECTION,
        PROJECTION_FAILED | LANDMARK_PIXEL_ERROR | LANDMARK_OFF_FRAME => checks::PROJECTION,
        AXIS_SIDE_MISMATCH | AXIS_CROSSED => checks::AXIS_SIDE,
        CUT_HOLDER_CHANGE | CUT_STATE_JUMP | CUT_SCREEN_FLIP => checks::CUT_CONTINUITY,
        ART_FILE_MISSING | ART_PATH_UNSAFE | PNG_DECODE | PNG_NO_ALPHA | PNG_SIZE_MISMATCH
        | PNG_TOO_LARGE | PNG_COLOR_IGNORED | SVG_SYNTAX | SVG_UNSUPPORTED
        | SVG_WIDTHS_MISMATCH | SVG_STROKE_UNBOUND | VIEW_SPACE_MISMATCH | ART_ALPHA_HOLE
        | ART_APPROVAL_RESET | ART_FILE_TOO_LARGE => {
            checks::ART_IMPORT
        }
        STROKE_OUTSIDE_MESH | LANDMARK_OUTSIDE_CANVAS | OPEN_END_UNDECLARED | POSE_BAND_NARROW
        | POSE_GAP | POSE_JOINT_UNSUPPORTED | DRAWING_DRAFT | GRIP_LAYER_MISMATCH
        | LANDMARK_SCALE | STYLE_TOLERANCE_LOOSENED => checks::DRAWING_DATA,
        INK_GAP | INK_TANGENT | INK_WIDTH_JUMP | INNER_STROKE_SKIPPED | FILL_EDGE_UNINKED => {
            checks::INK_CONTINUITY
        }
        // Bộ chọn tranh ghi mọi lỗi chọn (kể cả quyền theo mục đích dựng và phía gập) dưới một
        // phép kiểm để huy hiệu `NEED_DRAWING` của lần dựng nằm ở một chỗ.
        NEED_DRAWING | MIRROR_USED | SELECTION_FLICKER | VIEW_SWITCH_IN_SHOT | RIGHTS_EXCLUDED
        | BEND_SIDE_MISMATCH | CORRECTIVE_NOT_APPROVED | POSE_FLIP_SUSPECT => {
            checks::VIEW_DOMAIN_COVERAGE
        }
        FINGER_ORDER | LAYER_RULE_OVERRIDES_DEPTH => checks::LAYER_PLAN,
        MESH_FLIP | MESH_COLLAPSE | DEFORM_STRETCH => checks::DEFORMATION,
        JOINT_SEAM | JOINT_RING | ALPHA_HOLE => checks::JOINT_EXPOSURE,
        INK_OPEN_ALLOWED | INK_OPEN_TOO_WIDE => checks::INK_CONTINUITY,
        INK_BOIL => checks::INK_STABILITY,
        LAYER_ORDER_DEPTH_CONFLICT => checks::LAYER_ORDER,
        IMAGE_ANCHOR_ERROR | HAND_AXIS_MISMATCH => checks::IMAGE_ANCHOR,
        ALPHA_FRINGE | INK_TOO_THIN | RENDER_FAILED => checks::PRESENTATION,
        _ => checks::OTHER,
    }
}

// ---------------------------------------------------------------------------------------------
// Hàm phụ dùng chung
// ---------------------------------------------------------------------------------------------

struct Out {
    doc: String,
    issues: Vec<Issue>,
}

impl Out {
    fn new(doc: impl Into<String>) -> Self {
        Out {
            doc: doc.into(),
            issues: Vec::new(),
        }
    }

    /// Thêm lỗi; ID tài liệu luôn đứng đầu `ids`.
    fn push(&mut self, mut issue: Issue) {
        issue.ids.insert(0, self.doc.clone());
        self.issues.push(issue);
    }

    /// Số không hữu hạn làm mọi phép kiểm hình học phía sau mất nghĩa; trả `true` nếu phải dừng.
    fn non_finite<T: Serialize>(&mut self, value: &T) -> bool {
        match canon::first_non_finite(value) {
            Some(path) => {
                self.push(
                    Issue::block(codes::NON_FINITE_NUMBER, "Có số NaN hoặc vô cực trong dữ liệu")
                        .evidence(path),
                );
                true
            }
            None => false,
        }
    }

    fn ids<'a>(&mut self, what: &str, ids: impl IntoIterator<Item = &'a str>) {
        let mut seen = BTreeSet::new();
        let mut reported = BTreeSet::new();
        for id in ids {
            if id.trim().is_empty() {
                self.push(Issue::block(codes::EMPTY_ID, format!("{what} có ID rỗng")));
            } else if !seen.insert(id) && reported.insert(id) {
                self.push(
                    Issue::block(codes::DUPLICATE_ID, format!("{what} trùng ID '{id}'")).id(id),
                );
            }
        }
    }

    /// Kiểm một khoảng: không đảo, nằm trên biên khung, nằm trong `within`. Trả `true` nếu dùng tiếp được.
    fn range(
        &mut self,
        id: &str,
        r: &TickRange,
        fps: Option<Fps>,
        within: Option<&TickRange>,
    ) -> bool {
        if !r.in_domain() {
            self.push(
                Issue::block(
                    codes::BAD_RANGE,
                    "Tick vượt miền hợp lệ ±2^53; mọi phép tính khung phía sau sẽ mất nghĩa",
                )
                .id(id)
                .evidence(format!("start={} end={}", r.start, r.end)),
            );
            return false;
        }
        if !r.is_valid() {
            self.push(
                Issue::block(codes::BAD_RANGE, "Khoảng rỗng hoặc đảo; cần start < end")
                    .id(id)
                    .evidence(format!("start={} end={}", r.start, r.end)),
            );
            return false;
        }
        if let Some(fps) = fps {
            if !fps.is_on_frame(r.start) || !fps.is_on_frame(r.end) {
                self.push(
                    Issue::block(
                        codes::TICK_OFF_FRAME,
                        format!("Khoảng không nằm trên biên khung ở {} fps", fps.as_u32()),
                    )
                    .id(id)
                    .range(*r),
                );
            }
        }
        if let Some(w) = within {
            if !w.contains_range(r) {
                self.push(
                    Issue::block(
                        codes::RANGE_OUT_OF_TAKE,
                        format!("Khoảng {r} vượt ra ngoài khoảng chứa {w}"),
                    )
                    .id(id)
                    .range(*r),
                );
            }
        }
        true
    }

    fn keys(&mut self, id: &str, ticks: &[Tick], fps: Option<Fps>) {
        if let Some(t) = ticks.iter().find(|t| !t.in_domain()) {
            self.push(
                Issue::block(codes::BAD_RANGE, "Tick của khóa vượt miền hợp lệ ±2^53")
                    .id(id)
                    .evidence(format!("tick={t}")),
            );
            return;
        }
        if let Some(w) = ticks.windows(2).find(|w| w[0] >= w[1]) {
            let mut issue =
                Issue::block(codes::KEY_ORDER, "Khóa phải tăng nghiêm ngặt theo tick")
                    .id(id)
                    .evidence(format!("{} rồi {}", w[0], w[1]));
            if let Some(fps) = fps {
                issue = issue.frame(fps.frame_containing(w[1]));
            }
            self.push(issue);
        }
        if let Some(fps) = fps {
            if let Some(t) = ticks.iter().find(|t| !fps.is_on_frame(**t)) {
                self.push(
                    Issue::block(
                        codes::TICK_OFF_FRAME,
                        format!("Khóa không nằm trên biên khung ở {} fps", fps.as_u32()),
                    )
                    .id(id)
                    .frame(fps.frame_containing(*t))
                    .evidence(format!("tick={t}")),
                );
            }
        }
    }

    fn quat(&mut self, id: &str, q: Quat) {
        if !q.is_unit(UNIT_EPS) {
            self.push(
                Issue::block(codes::QUAT_NOT_UNIT, "Quaternion xyzw phải có độ dài đơn vị")
                    .id(id)
                    .evidence(format!("norm={}", q.norm())),
            );
        }
    }

    /// Biến đổi trong take, rig, camera và đạo cụ là CỨNG: quaternion đơn vị và `scale = 1`.
    /// Scale khác 1 làm hỏng mọi phép đo chiều dài chi, mét và độ sâu.
    fn transform(&mut self, id: &str, t: &Transform) {
        self.quat(id, t.rotation);
        if !(t.scale > 0.0) {
            self.push(
                Issue::block(codes::BAD_VALUE, "Scale của biến đổi phải dương")
                    .id(id)
                    .evidence(format!("scale={}", t.scale)),
            );
        } else if (t.scale - 1.0).abs() > 1e-9 {
            self.push(
                Issue::block(
                    codes::BAD_VALUE,
                    "Biến đổi phải cứng (scale = 1); co giãn không được phép ở đây",
                )
                .id(id)
                .evidence(format!("scale={}", t.scale)),
            );
        }
    }

    fn unit(&mut self, id: &str, v: Vec3) {
        if !v.is_unit(UNIT_EPS) {
            self.push(
                Issue::block(codes::BAD_VECTOR, "Vector hướng phải có độ dài đơn vị")
                    .id(id)
                    .evidence(format!("length={}", v.length())),
            );
        }
    }

    fn positive(&mut self, id: &str, what: &str, v: f64) {
        if !(v > 0.0) {
            self.push(
                Issue::block(codes::BAD_VALUE, format!("{what} phải dương"))
                    .id(id)
                    .evidence(format!("{v}")),
            );
        }
    }

    /// Miền `[lo, hi]` theo độ: `lo < hi` (hoặc `lo ≤ hi` nếu `allow_point`) và nằm trong `[min, max]`.
    fn degrees(&mut self, id: &str, r: [f64; 2], min: f64, max: f64, allow_point: bool) {
        let ordered = if allow_point { r[0] <= r[1] } else { r[0] < r[1] };
        if !(ordered && r[0] >= min && r[1] <= max) {
            self.push(
                Issue::block(
                    codes::BAD_RANGE,
                    format!("Miền góc phải tăng dần và nằm trong [{min}, {max}] độ"),
                )
                .id(id)
                .evidence(format!("[{}, {}]", r[0], r[1])),
            );
        }
    }

    fn bad_ref(&mut self, id: &str, what: &str, target: impl std::fmt::Display) {
        self.push(
            Issue::block(
                codes::BAD_REFERENCE,
                format!("{what} trỏ tới '{target}' không tồn tại"),
            )
            .id(id)
            .evidence(target.to_string()),
        );
    }
}

fn frame_of(fps: Fps, tick: Tick) -> i64 {
    fps.frame_containing(tick)
}

/// Thực thể mà một `SocketRef` trỏ tới.
enum Owner<'a> {
    Actor(Option<&'a Character>),
    Prop(Option<&'a Prop>),
    Missing,
}

fn owner_of<'a>(take: &Take, lib: Option<&'a Library>, owner: &str) -> Owner<'a> {
    if let Some(a) = take.actor(owner) {
        Owner::Actor(lib.and_then(|l| l.character(&a.character)))
    } else if let Some(p) = take.prop(owner) {
        Owner::Prop(lib.and_then(|l| l.prop(&p.prop)))
    } else {
        Owner::Missing
    }
}

fn socket_ref(
    out: &mut Out,
    take: &Take,
    lib: Option<&Library>,
    id: &str,
    what: &str,
    r: &SocketRef,
) {
    match owner_of(take, lib, &r.owner) {
        Owner::Missing => out.bad_ref(id, what, r),
        Owner::Actor(Some(c)) if c.socket(&r.socket).is_none() => out.bad_ref(id, what, r),
        Owner::Prop(Some(p)) if p.socket(&r.socket).is_none() => out.bad_ref(id, what, r),
        _ => {}
    }
}

fn surface_ref(out: &mut Out, take: &Take, lib: Option<&Library>, id: &str, r: &SurfaceRef) {
    let label = match &r.owner {
        Some(o) => format!("{o}.{}", r.surface),
        None => r.surface.clone(),
    };
    let ok = match &r.owner {
        None => take.stage.surfaces.iter().any(|s| s.id == r.surface),
        Some(o) => match owner_of(take, lib, o) {
            Owner::Prop(Some(p)) => p.rest_face(&r.surface).is_some(),
            Owner::Prop(None) => true,
            _ => false,
        },
    };
    if !ok {
        out.bad_ref(id, "Mặt đỡ", label);
    }
}

fn stage_point(out: &mut Out, take: Option<&Take>, id: &str, what: &str, p: &StagePoint) {
    let Some(take) = take else { return };
    match p {
        StagePoint::Point { .. } => {}
        StagePoint::Entity { id: e } => {
            if take.actor(e).is_none() && take.prop(e).is_none() {
                out.bad_ref(id, what, e);
            }
        }
        StagePoint::Socket { socket } => socket_ref(out, take, None, id, what, socket),
    }
}

// ---------------------------------------------------------------------------------------------
// Take
// ---------------------------------------------------------------------------------------------

/// Kiểm một take. Có `lib` thì kiểm cả tham chiếu tới nhân vật, đạo cụ và socket của chúng.
pub fn validate_take(take: &Take, lib: Option<&Library>) -> Vec<Issue> {
    let mut out = Out::new(take.doc_ref().to_string());
    if out.non_finite(take) {
        return out.issues;
    }
    let fps = take.fps;
    if !out.range("range", &take.range, Some(fps), None) {
        return out.issues;
    }
    let within = Some(&take.range);
    if take.actors.is_empty() && take.props.is_empty() {
        out.push(
            Issue::block(codes::BAD_VALUE, "Take không có diễn viên và đạo cụ nào").id("actors"),
        );
    }
    out.ids(
        "Diễn viên/đạo cụ",
        take.actors
            .iter()
            .map(|a| a.id.as_str())
            .chain(take.props.iter().map(|p| p.id.as_str())),
    );
    out.ids("Mặt đỡ", take.stage.surfaces.iter().map(|s| s.id.as_str()));
    out.ids("Tiếp xúc", take.contacts.iter().map(|c| c.id.as_str()));
    out.ids("Sự kiện", take.events.iter().map(|e| e.id.as_str()));
    out.ids("Khóa", take.locks.iter().map(|l| l.id.as_str()));

    for s in &take.stage.surfaces {
        out.transform(&s.id, &s.frame);
        if let Some([x, y]) = s.half_extents {
            out.positive(&s.id, "Nửa kích thước mặt đỡ", x.min(y));
        }
    }

    for a in &take.actors {
        let character = lib.and_then(|l| l.character(&a.character));
        if lib.is_some() && character.is_none() {
            out.bad_ref(&a.id, "Nhân vật", &a.character);
        }
        if a.root.is_empty() {
            out.push(
                Issue::block(codes::MISSING_ROOT, "Diễn viên chưa có khóa root nào").id(&a.id),
            );
        }
        let root_id = format!("{}.root", a.id);
        out.keys(&root_id, &a.root.iter().map(|k| k.tick).collect::<Vec<_>>(), Some(fps));
        for k in &a.root {
            out.transform(&root_id, &k.transform);
        }
        let pose_id = format!("{}.poses", a.id);
        out.keys(&pose_id, &a.poses.iter().map(|k| k.tick).collect::<Vec<_>>(), Some(fps));
        for k in &a.poses {
            for (joint, q) in &k.joints {
                out.quat(&format!("{pose_id}.{joint}"), *q);
                if character.is_some_and(|c| !c.bones.is_empty() && c.bone(joint).is_none()) {
                    out.bad_ref(&pose_id, "Pose key", joint);
                }
            }
        }
        out.ids("Đích IK", a.ik_targets.iter().map(|t| t.id.as_str()));
        for t in &a.ik_targets {
            out.range(&t.id, &t.range, Some(fps), within);
            if t.keys.is_empty() {
                out.push(Issue::block(codes::BAD_VALUE, "Đích IK chưa có khóa nào").id(&t.id));
            }
            out.keys(&t.id, &t.keys.iter().map(|k| k.tick).collect::<Vec<_>>(), Some(fps));
            for k in &t.keys {
                if let Some(q) = k.rotation {
                    out.quat(&t.id, q);
                }
            }
            if let Some(p) = t.pole {
                out.unit(&t.id, p);
            }
            if t.blend_in < Tick(0) || t.blend_out < Tick(0) {
                out.push(Issue::block(codes::BAD_VALUE, "Thời gian trộn không được âm").id(&t.id));
            } else if t.range.is_valid()
                && t.blend_in.0.saturating_add(t.blend_out.0) > t.range.len()
            {
                out.push(
                    Issue::block(
                        codes::BAD_VALUE,
                        "blendIn + blendOut vượt độ dài khoảng của đích IK (cửa sổ trộn nằm trong khoảng)",
                    )
                    .id(&t.id)
                    .evidence(format!(
                        "blendIn={} blendOut={} len={}",
                        t.blend_in,
                        t.blend_out,
                        t.range.len()
                    )),
                );
            }
            if let TargetSpace::Socket { socket } = &t.space {
                socket_ref(&mut out, take, lib, &t.id, "Hệ của đích IK", socket);
            }
            if character.is_some_and(|c| c.limb(t.chain).is_none()) {
                out.bad_ref(&t.id, "Đích IK", format!("{:?}", t.chain));
            }
        }
        out.ids("Chân trụ", a.supports.iter().map(|s| s.id.as_str()));
        for s in &a.supports {
            out.range(&s.id, &s.range, Some(fps), within);
            surface_ref(&mut out, take, lib, &s.id, &s.surface);
            if let Some(anchor) = &s.anchor {
                out.transform(&s.id, anchor);
            }
            if !(s.tolerance > 0.0) {
                out.push(
                    Issue::block(codes::BAD_TOLERANCE, "Độ trôi cho phép của chân trụ phải dương")
                        .id(&s.id),
                );
            }
            // Mốc gót/đế/mũi phải được rig khai báo; không suy từ tên socket.
            if character
                .is_some_and(|c| !c.bones.is_empty() && c.foot_socket(s.side, s.part).is_none())
            {
                out.push(
                    Issue::block(
                        codes::BAD_REFERENCE,
                        "Nhân vật chưa khai báo mốc bàn chân (feet) cho khoảng chân trụ này",
                    )
                    .ids([s.id.clone(), a.character.to_string()])
                    .evidence(format!("{:?}.{:?}", s.side, s.part)),
                );
            }
        }
        for (i, x) in a.supports.iter().enumerate() {
            for y in &a.supports[i + 1..] {
                if x.side != y.side || x.part != y.part {
                    continue;
                }
                if let Some(r) = valid_overlap(&x.range, &y.range) {
                    out.push(
                        Issue::block(
                            codes::SUPPORT_OVERLAP,
                            "Hai khoảng chân trụ cùng bên, cùng phần bàn chân chồng nhau",
                        )
                        .ids([a.id.clone(), x.id.clone(), y.id.clone()])
                        .range(r)
                        .frame(frame_of(fps, r.start)),
                    );
                }
            }
        }
        for (i, g) in a.gaze.iter().enumerate() {
            let gid = format!("{}.gaze[{i}]", a.id);
            out.range(&gid, &g.range, Some(fps), within);
            match &g.target {
                crate::model::GazeTarget::Socket { socket } => {
                    socket_ref(&mut out, take, lib, &gid, "Hướng nhìn", socket)
                }
                crate::model::GazeTarget::Direction { direction } => out.unit(&gid, *direction),
                _ => {}
            }
        }
        if !a.gaze.is_empty() && character.is_some_and(|c| !c.bones.is_empty() && c.eyes.is_none())
        {
            out.push(
                Issue::block(
                    codes::BAD_REFERENCE,
                    "Nhân vật chưa khai báo gốc tia nhìn (eyes) nên hướng nhìn không giải được",
                )
                .ids([format!("{}.gaze", a.id), a.character.to_string()]),
            );
        }
        for (i, t) in a.travel.iter().enumerate() {
            let tid = format!("{}.travel[{i}]", a.id);
            out.range(&tid, &t.range, Some(fps), within);
            if let Some(d) = t.direction {
                out.unit(&tid, d);
            }
        }
        // Mỗi tick có nhiều nhất một hướng nhìn và một ý định di chuyển.
        let spans = [
            ("gaze", a.gaze.iter().map(|g| g.range).collect::<Vec<_>>()),
            ("travel", a.travel.iter().map(|t| t.range).collect::<Vec<_>>()),
        ];
        for (what, ranges) in &spans {
            for (i, x) in ranges.iter().enumerate() {
                for (j, y) in ranges.iter().enumerate().skip(i + 1) {
                    if let Some(r) = valid_overlap(x, y) {
                        out.push(
                            Issue::block(
                                codes::SPAN_OVERLAP,
                                "Hai khoảng cùng loại của một diễn viên chồng thời gian",
                            )
                            .ids([format!("{}.{what}[{i}]", a.id), format!("{}.{what}[{j}]", a.id)])
                            .range(r)
                            .frame(frame_of(fps, r.start)),
                        );
                    }
                }
            }
        }
        // Khóa xung đột không cần thư viện: hai đích IK cùng chuỗi, cùng ưu tiên; đích IK của
        // chân trùng khoảng chân trụ cùng bên.
        let conflict = |x: &str, y: &str, r: TickRange, msg: &str| {
            Issue::block(codes::LOCK_CONFLICT, msg)
                .ids([a.id.clone(), x.to_string(), y.to_string()])
                .range(r)
                .frame(frame_of(fps, r.start))
        };
        for (i, x) in a.ik_targets.iter().enumerate() {
            for y in &a.ik_targets[i + 1..] {
                if x.chain != y.chain || x.priority != y.priority {
                    continue;
                }
                if let Some(r) = valid_overlap(&x.range, &y.range) {
                    out.push(conflict(
                        &x.id,
                        &y.id,
                        r,
                        "Hai đích IK cùng chuỗi, cùng ưu tiên chồng thời gian",
                    ));
                }
            }
            if x.chain.is_arm() {
                continue;
            }
            for s in a.supports.iter().filter(|s| s.side == x.chain.side()) {
                if let Some(r) = valid_overlap(&x.range, &s.range) {
                    out.push(conflict(
                        &x.id,
                        &s.id,
                        r,
                        "Đích IK của chân và khoảng chân trụ cùng bên cùng giành một bàn chân",
                    ));
                }
            }
        }
    }

    // Chuỗi chi mà một socket của diễn viên điều khiển (cần thư viện và rig có chi).
    let limb_of = |r: &SocketRef| -> Option<LimbChain> {
        match owner_of(take, lib, &r.owner) {
            Owner::Actor(Some(c)) => c.chain_of_socket(&r.socket),
            _ => None,
        }
    };
    // Nút của đồ thị phụ thuộc: đạo cụ, chi của diễn viên, hoặc socket khi chưa biết chi.
    let node_of = |r: &SocketRef| -> Option<String> {
        match take.entity(&r.owner)? {
            Entity::Prop(_) => Some(r.owner.clone()),
            Entity::Actor(_) => Some(match limb_of(r) {
                Some(chain) => format!("{}/{chain:?}", r.owner),
                None => format!("{}#{}", r.owner, r.socket),
            }),
        }
    };
    // Khoảng mà một tiếp xúc là tiếp xúc DẪN của nguồn tay dẫn: ở đó tay là nguồn, tiếp xúc
    // không ràng buộc ngược lại tay nên không xung đột với đích IK của tay đó. Tiếp xúc cùng cặp
    // socket chỉ phủ một phần khoảng nguồn vẫn được coi là dẫn trong khoảng nguồn; phần thiếu đã
    // có `DRIVER_WITHOUT_CONTACT` báo, không báo thêm vòng phụ thuộc giả.
    let mut lead: BTreeMap<&str, Vec<TickRange>> = BTreeMap::new();
    for p in &take.props {
        for d in p.drivers.iter().filter(|d| usable(&d.range)) {
            if let PropDriver::Hand { socket, grip } = &d.driver {
                for k in take.contacts.iter().filter(|k| {
                    k.mode.is_locking()
                        && k.source == *socket
                        && k.target.owner == p.id
                        && k.target.socket == *grip
                }) {
                    lead.entry(k.id.as_str()).or_default().push(d.range);
                }
            }
        }
    }
    let binding = |k: &crate::model::Contact| -> Vec<TickRange> {
        if !usable(&k.range) {
            return Vec::new();
        }
        subtract(k.range, lead.get(k.id.as_str()).map_or(&[][..], |v| v.as_slice()))
    };
    let mut edges: Vec<(String, String, TickRange)> = Vec::new();

    for c in &take.contacts {
        out.range(&c.id, &c.range, Some(fps), within);
        socket_ref(&mut out, take, lib, &c.id, "Socket nguồn của tiếp xúc", &c.source);
        socket_ref(&mut out, take, lib, &c.id, "Socket đích của tiếp xúc", &c.target);
        out.transform(&c.id, &c.offset);
        if c.source == c.target {
            out.push(
                Issue::block(codes::BAD_VALUE, "Tiếp xúc không được nối một socket với chính nó")
                    .ids([c.id.clone(), c.source.to_string()]),
            );
        }
        if !(c.tolerance.position > 0.0 && c.tolerance.angle_deg > 0.0) {
            out.push(
                Issue::block(codes::BAD_TOLERANCE, "Dung sai tiếp xúc phải dương")
                    .id(&c.id)
                    .evidence(format!(
                        "position={} angleDeg={}",
                        c.tolerance.position, c.tolerance.angle_deg
                    )),
            );
        }
        match (&c.slide, c.mode) {
            (None, crate::model::ContactMode::Slide) => out.push(
                Issue::block(codes::CONTACT_SLIDE_RULE, "Tiếp xúc trượt cần khai báo miền trượt")
                    .id(&c.id),
            ),
            (Some(s), _) => {
                out.unit(&c.id, s.axis);
                if !(s.min <= s.max) {
                    out.push(
                        Issue::block(codes::CONTACT_SLIDE_RULE, "Miền trượt cần min ≤ max")
                            .id(&c.id),
                    );
                }
            }
            _ => {}
        }
        let chain = limb_of(&c.source);
        if c.mode.is_locking() {
            // Tiếp xúc khóa mà socket nguồn không nằm ở đầu mút chi nào: bộ giải IK hai đoạn
            // không có chi để kéo, nên phải có người xem lại.
            if let Owner::Actor(Some(ch)) = owner_of(take, lib, &c.source.owner) {
                if chain.is_none() && !ch.limbs.is_empty() && ch.socket(&c.source.socket).is_some()
                {
                    out.push(
                        Issue::review(
                            codes::CONTACT_OFF_LIMB,
                            "Tiếp xúc khóa một socket không nằm ở đầu mút chi nào; IK không kéo được",
                        )
                        .ids([c.id.clone(), c.source.to_string()]),
                    );
                }
            }
            if let (Some(from), Some(to)) = (node_of(&c.source), node_of(&c.target)) {
                for r in binding(c) {
                    edges.push((from.clone(), to.clone(), r));
                }
            }
        }
        // Tay nắm sai bên so với thiết kế của socket nắm trên vật.
        if let (Some(chain), Owner::Prop(Some(p))) = (chain, owner_of(take, lib, &c.target.owner)) {
            let designed = p.socket(&c.target.socket).and_then(|s| s.hand);
            if chain.is_arm() && designed.is_some_and(|h| h != chain.side()) {
                out.push(
                    Issue::review(
                        codes::GRIP_SIDE_MISMATCH,
                        "Tay nắm khác bên với bàn tay mà socket của vật được thiết kế cho",
                    )
                    .ids([c.id.clone(), c.source.to_string(), c.target.to_string()])
                    .range(c.range)
                    .evidence(format!("tay={:?} socket={:?}", chain.side(), designed)),
                );
            }
        }
    }
    // Một đầu mút chi không bị khóa vào hai đích cùng lúc: so theo chi khi biết chi, nếu không
    // thì theo đúng socket.
    let limb_key = |c: &crate::model::Contact| match limb_of(&c.source) {
        Some(chain) => format!("{}/{chain:?}", c.source.owner),
        None => c.source.to_string(),
    };
    for (i, x) in take.contacts.iter().enumerate() {
        for y in &take.contacts[i + 1..] {
            if !x.mode.is_locking() || !y.mode.is_locking() || limb_key(x) != limb_key(y) {
                continue;
            }
            if let Some(r) = valid_overlap(&x.range, &y.range) {
                out.push(
                    Issue::block(
                        codes::CONTACT_OVERLAP,
                        format!("Đầu mút {} bị khóa vào hai đích cùng lúc", limb_key(x)),
                    )
                    .ids([x.id.clone(), y.id.clone()])
                    .range(r)
                    .frame(frame_of(fps, r.start)),
                );
            }
        }
    }
    // Đích IK và tiếp xúc khóa cùng giành một đầu mút chi (trừ khoảng tiếp xúc là tiếp xúc dẫn).
    for a in &take.actors {
        for t in a.ik_targets.iter().filter(|t| usable(&t.range)) {
            if let TargetSpace::Socket { socket } = &t.space {
                if let Some(to) = node_of(socket) {
                    edges.push((format!("{}/{:?}", a.id, t.chain), to, t.range));
                }
            }
            for k in take.contacts.iter().filter(|k| k.mode.is_locking()) {
                if k.source.owner != a.id || limb_of(&k.source) != Some(t.chain) {
                    continue;
                }
                for r in binding(k).iter().filter_map(|b| b.intersect(&t.range)) {
                    out.push(
                        Issue::block(
                            codes::LOCK_CONFLICT,
                            "Đích IK và tiếp xúc khóa cùng điều khiển một đầu mút chi",
                        )
                        .ids([a.id.clone(), t.id.clone(), k.id.clone()])
                        .range(r)
                        .frame(frame_of(fps, r.start)),
                    );
                }
            }
        }
        for s in a.supports.iter().filter(|s| usable(&s.range)) {
            if let Some(owner) = s.surface.owner.as_ref().filter(|o| take.prop(o).is_some()) {
                let leg = match s.side {
                    BodySide::Left => LimbChain::LegLeft,
                    BodySide::Right => LimbChain::LegRight,
                };
                edges.push((format!("{}/{leg:?}", a.id), owner.clone(), s.range));
            }
        }
    }

    for p in &take.props {
        let doc = lib.and_then(|l| l.prop(&p.prop));
        if lib.is_some() && doc.is_none() {
            out.bad_ref(&p.id, "Đạo cụ", &p.prop);
        }
        // Rãnh góc bản lề: mỗi bản lề nhiều nhất một rãnh, góc nằm trong giới hạn của bản lề.
        for (i, h) in p.hinges.iter().enumerate() {
            let hid = format!("{}.hinges[{i}]", p.id);
            if p.hinges[..i].iter().any(|o| o.hinge == h.hinge) {
                out.push(
                    Issue::block(codes::DUPLICATE_ID, "Một bản lề có hai rãnh góc trong take")
                        .ids([hid.clone(), h.hinge.clone()]),
                );
            }
            if h.keys.is_empty() {
                out.push(
                    Issue::block(codes::BAD_VALUE, "Rãnh góc bản lề chưa có khóa nào").id(&hid),
                );
            }
            out.keys(&hid, &h.keys.iter().map(|k| k.tick).collect::<Vec<_>>(), Some(fps));
            let Some(doc) = doc else { continue };
            let Some(hinge) = doc.hinge(&h.hinge) else {
                out.bad_ref(&hid, "Rãnh góc", &h.hinge);
                continue;
            };
            let [lo, hi] = hinge.range_deg;
            if let Some(k) = h
                .keys
                .iter()
                .find(|k| k.angle_deg < lo - 1e-9 || k.angle_deg > hi + 1e-9)
            {
                let mut issue = Issue::block(
                    codes::BAD_VALUE,
                    "Góc bản lề vượt ra ngoài giới hạn rangeDeg của đạo cụ",
                )
                .ids([hid.clone(), h.hinge.clone()])
                .evidence(format!("angleDeg={} rangeDeg=[{lo}, {hi}]", k.angle_deg));
                if k.tick.in_domain() && fps.is_on_frame(k.tick) {
                    issue = issue.frame(frame_of(fps, k.tick));
                }
                out.push(issue);
            }
        }
        let mut spans: Vec<TickRange> = Vec::new();
        for (i, d) in p.drivers.iter().enumerate() {
            let did = format!("{}.drivers[{i}]", p.id);
            let usable = out.range(&did, &d.range, Some(fps), within);
            if usable {
                // Phần vượt ra ngoài take đã được báo; chỉ phần trong take tham gia phép quét.
                spans.extend(d.range.intersect(&take.range));
            }
            match &d.driver {
                PropDriver::Curve { keys } => {
                    if keys.is_empty() {
                        out.push(
                            Issue::block(codes::BAD_VALUE, "Đường vật chưa có khóa nào").id(&did),
                        );
                    }
                    out.keys(&did, &keys.iter().map(|k| k.tick).collect::<Vec<_>>(), Some(fps));
                    for k in keys {
                        out.transform(&did, &k.transform);
                    }
                }
                PropDriver::Surface { surface, offset } => {
                    surface_ref(&mut out, take, lib, &did, surface);
                    out.transform(&did, offset);
                    if let Some(owner) = surface.owner.as_ref().filter(|_| usable) {
                        if take.prop(owner).is_some() {
                            edges.push((p.id.clone(), owner.clone(), d.range));
                        }
                    }
                }
                PropDriver::Hand { socket, grip } => {
                    socket_ref(&mut out, take, lib, &did, "Tay dẫn", socket);
                    let grip_ref = SocketRef::new(p.id.clone(), grip.clone());
                    socket_ref(&mut out, take, lib, &did, "Socket nắm của vật", &grip_ref);
                    if take.actor(&socket.owner).is_none() && take.prop(&socket.owner).is_some() {
                        out.push(
                            Issue::block(
                                codes::BAD_REFERENCE,
                                "Tay dẫn phải là socket của một diễn viên, không phải của đạo cụ",
                            )
                            .ids([did.clone(), socket.to_string()]),
                        );
                    }
                    if take.lead_contact(&p.id, socket, grip, &d.range).is_none() {
                        out.push(
                            Issue::block(
                                codes::DRIVER_WITHOUT_CONTACT,
                                "Vật do tay dẫn nhưng không có tiếp xúc khóa phủ cả khoảng",
                            )
                            .ids([did.clone(), socket.to_string(), grip_ref.to_string()])
                            .range(d.range),
                        );
                    }
                    if let Some(to) = node_of(socket).filter(|_| usable) {
                        edges.push((p.id.clone(), to, d.range));
                    }
                }
                PropDriver::Free { start, .. } => out.transform(&did, start),
            }
        }
        // Mỗi thời điểm đúng một nguồn: không hở, không chồng trên cả take.
        spans.sort_by_key(|r| (r.start, r.end));
        let mut cursor = take.range.start;
        let gap = |a: Tick, b: Tick| {
            let r = TickRange::new(a, b);
            Issue::block(
                codes::PROP_DRIVER_GAP,
                "Đạo cụ không có nguồn điều khiển trong khoảng này",
            )
            .id(&p.id)
            .range(r)
            .frame(frame_of(fps, a))
        };
        for d in spans {
            if d.start > cursor {
                out.push(gap(cursor, d.start));
            } else if d.start < cursor {
                let r = TickRange::new(d.start, cursor.min(d.end));
                out.push(
                    Issue::block(
                        codes::PROP_DRIVER_OVERLAP,
                        "Đạo cụ có hai nguồn điều khiển cùng lúc",
                    )
                    .id(&p.id)
                    .range(r)
                    .frame(frame_of(fps, r.start)),
                );
            }
            cursor = cursor.max(d.end);
        }
        if cursor < take.range.end {
            out.push(gap(cursor, take.range.end));
        }
    }

    // Vòng phụ thuộc: vật theo tay trong khi tay đó lại bị khóa vào chính vật (hoặc qua một
    // chuỗi mặt đỡ, đích IK trong hệ socket...). Không bộ giải nào có lời giải duy nhất cho vòng.
    for (range, cycle) in dependency_cycles(&edges) {
        out.push(
            Issue::block(
                codes::DRIVER_CYCLE,
                "Nguồn điều khiển tạo thành vòng: mỗi bên vừa dẫn vừa bị dẫn bởi bên kia",
            )
            .ids(cycle.clone())
            .range(range)
            .frame(frame_of(fps, range.start))
            .evidence(cycle.join(" -> ")),
        );
    }

    let known_ref = |id: &str| {
        take.entity(id).is_some()
            || take.contact(id).is_some()
            || take.stage.surfaces.iter().any(|s| s.id == id)
            || take
                .actors
                .iter()
                .any(|a| a.ik_targets.iter().any(|t| t.id == id) || a.supports.iter().any(|s| s.id == id))
    };
    for e in &take.events {
        if !e.tick.in_domain() {
            out.push(
                Issue::block(codes::BAD_RANGE, "Tick của sự kiện vượt miền hợp lệ ±2^53")
                    .id(&e.id)
                    .evidence(format!("tick={}", e.tick)),
            );
            continue;
        }
        if e.tick < take.range.start || e.tick > take.range.end {
            out.push(
                Issue::block(codes::RANGE_OUT_OF_TAKE, "Sự kiện nằm ngoài take")
                    .id(&e.id)
                    .evidence(format!("tick={}", e.tick)),
            );
        }
        if e.tick == take.range.end && e.audio_cue.is_some() {
            out.push(
                Issue::block(
                    codes::BAD_VALUE,
                    "Sự kiện tại take.end không thuộc khung nào của take nên không được mang audioCue",
                )
                .id(&e.id)
                .evidence(format!("tick={}", e.tick)),
            );
        }
        if !fps.is_on_frame(e.tick) {
            out.push(
                Issue::block(codes::TICK_OFF_FRAME, "Sự kiện không nằm trên biên khung")
                    .id(&e.id)
                    .frame(frame_of(fps, e.tick)),
            );
        }
        for r in e.refs.iter().filter(|r| !known_ref(r)) {
            out.bad_ref(&e.id, "Sự kiện", r);
        }
    }

    for l in &take.locks {
        if let Some(r) = &l.range {
            out.range(&l.id, r, Some(fps), within);
        }
        match &l.target {
            LockTarget::PropTransform { prop } if take.prop(prop).is_none() => {
                out.bad_ref(&l.id, "Khóa", prop)
            }
            LockTarget::ActorRoot { actor } | LockTarget::ActorPose { actor }
                if take.actor(actor).is_none() =>
            {
                out.bad_ref(&l.id, "Khóa", actor)
            }
            LockTarget::Contact { contact } if take.contact(contact).is_none() => {
                out.bad_ref(&l.id, "Khóa", contact)
            }
            LockTarget::Region { owner, .. } if take.entity(owner).is_none() => {
                out.bad_ref(&l.id, "Khóa", owner)
            }
            // Khóa tranh trỏ theo `Drawing.id`; có thư viện thì tranh đó phải tồn tại.
            LockTarget::Drawing { drawing }
                if lib.is_some_and(|l| !l.drawings.iter().any(|d| d.id == *drawing)) =>
            {
                out.bad_ref(&l.id, "Khóa", drawing)
            }
            _ => {}
        }
    }
    out.issues
}

/// Khoảng dùng được cho phép tính: không đảo, không rỗng, nằm trong miền tick.
fn usable(r: &TickRange) -> bool {
    r.is_valid() && r.in_domain()
}

/// Phần chung của hai khoảng, chỉ khi cả hai dùng được (khoảng hỏng đã được báo riêng).
fn valid_overlap(a: &TickRange, b: &TickRange) -> Option<TickRange> {
    a.intersect(b).filter(|_| usable(a) && usable(b))
}

/// `r` trừ đi các khoảng `cuts`, theo thứ tự thời gian.
fn subtract(r: TickRange, cuts: &[TickRange]) -> Vec<TickRange> {
    let mut pieces = vec![r];
    for c in cuts {
        let mut next = Vec::new();
        for p in pieces {
            match p.intersect(c) {
                None => next.push(p),
                Some(x) => {
                    if p.start < x.start {
                        next.push(TickRange::new(p.start, x.start));
                    }
                    if x.end < p.end {
                        next.push(TickRange::new(x.end, p.end));
                    }
                }
            }
        }
        pieces = next;
    }
    pieces
}

/// Tìm một vòng trong đồ thị có hướng; trả các nút của vòng theo chiều cạnh. Tất định vì duyệt
/// theo thứ tự khóa.
fn find_cycle(edges: &BTreeMap<String, Vec<String>>) -> Option<Vec<String>> {
    fn visit(
        n: &str,
        edges: &BTreeMap<String, Vec<String>>,
        open: &mut Vec<String>,
        done: &mut BTreeSet<String>,
    ) -> Option<Vec<String>> {
        if let Some(i) = open.iter().position(|x| x == n) {
            return Some(open[i..].to_vec());
        }
        if !done.insert(n.to_string()) {
            return None;
        }
        open.push(n.to_string());
        for next in edges.get(n).into_iter().flatten() {
            if let Some(c) = visit(next, edges, open, done) {
                return Some(c);
            }
        }
        open.pop();
        None
    }
    let mut done = BTreeSet::new();
    edges
        .keys()
        .find_map(|start| visit(start, edges, &mut Vec::new(), &mut done))
}

/// Các vòng phụ thuộc theo thời gian: cạnh `(a, b, khoảng)` nghĩa là `a` được tính từ `b` trong
/// khoảng đó. Mỗi vòng được trả cùng khoảng liên tục dài nhất mà nó tồn tại.
fn dependency_cycles(edges: &[(String, String, TickRange)]) -> Vec<(TickRange, Vec<String>)> {
    let bounds: BTreeSet<Tick> = edges.iter().flat_map(|e| [e.2.start, e.2.end]).collect();
    let bounds: Vec<Tick> = bounds.into_iter().collect();
    let mut found: Vec<(TickRange, Vec<String>)> = Vec::new();
    for w in bounds.windows(2) {
        let mut active: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (from, to, _) in edges.iter().filter(|e| e.2.contains(w[0])) {
            active.entry(from.clone()).or_default().push(to.clone());
        }
        let Some(cycle) = find_cycle(&active) else {
            continue;
        };
        match found.iter_mut().find(|(r, c)| *c == cycle && r.end == w[0]) {
            Some((r, _)) => r.end = w[1],
            None => found.push((TickRange::new(w[0], w[1]), cycle)),
        }
    }
    found
}

/// Các diễn viên có ràng buộc đầu mút chi (đích IK, tiếp xúc khóa, chân trụ) mà rig không có chi
/// để phân giải: thiếu nhân vật trong thư viện, hoặc nhân vật chưa khai báo `limbs`. Với các diễn
/// viên này phép kiểm `LOCKS` không thấy được xung đột IK–tiếp xúc nên không được coi là đã chạy.
pub fn unresolved_limb_owners(take: &Take, lib: Option<&Library>) -> Vec<String> {
    take.actors
        .iter()
        .filter(|a| {
            let constrained = !a.ik_targets.is_empty()
                || !a.supports.is_empty()
                || take
                    .contacts
                    .iter()
                    .any(|k| k.mode.is_locking() && k.source.owner == a.id);
            let limbs = lib
                .and_then(|l| l.character(&a.character))
                .is_some_and(|c| !c.limbs.is_empty());
            constrained && !limbs
        })
        .map(|a| a.id.clone())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Shot, nhịp kể
// ---------------------------------------------------------------------------------------------

fn camera(out: &mut Out, shot: &str, cam: &HybridCamera, fps: Option<Fps>) {
    let id = format!("{shot}.camera");
    let bad = |out: &mut Out, msg: &str| {
        out.push(Issue::block(codes::BAD_CAMERA, msg).id(&id));
    };
    if cam.image.width == 0 || cam.image.height == 0 {
        bad(out, "Kích thước ảnh của camera phải dương");
    }
    match cam.projection {
        Projection::Orthographic { height, near, far } => {
            if !(height > 0.0 && near < far) {
                bad(out, "Camera trực giao cần height > 0 và near < far");
            }
        }
        Projection::Perspective {
            fx,
            fy,
            cx,
            cy,
            near,
            far,
        } => {
            if !(fx > 0.0 && fy > 0.0 && near > 0.0 && near < far) {
                bad(out, "Camera phối cảnh cần fx, fy > 0 và 0 < near < far");
            }
            // Tâm quang lệch khỏi tâm ảnh là hợp lệ (ống kính dịch trục, ảnh cắt), nhưng nằm hẳn
            // ngoài ảnh thường là nhầm đơn vị hoặc nhầm kích thước ảnh tham chiếu.
            let (w, h) = (cam.image.width as f64, cam.image.height as f64);
            let sized = cam.image.width > 0 && cam.image.height > 0;
            if sized && !((0.0..=w).contains(&cx) && (0.0..=h).contains(&cy)) {
                out.push(
                    Issue::review(
                        codes::BAD_CAMERA,
                        "Tâm quang (cx, cy) nằm ngoài ảnh tham chiếu; kiểm lại nội tham",
                    )
                    .id(&id)
                    .evidence(format!("cx={cx} cy={cy} image={w}x{h}")),
                );
            }
        }
    }
    if cam.keys.is_empty() {
        bad(out, "Camera chưa có khóa biến đổi nào");
    }
    out.keys(&id, &cam.keys.iter().map(|k| k.tick).collect::<Vec<_>>(), fps);
    for k in &cam.keys {
        out.transform(&id, &k.transform);
    }
}

/// Tìm vòng trong quan hệ "nằm trước" của các luật đang hiệu lực cùng lúc và cùng vùng.
fn layer_cycle(shot: &HybridShot) -> Option<(TickRange, Vec<String>)> {
    let key = |l: &crate::model::LayerRef| format!("{}/{}", l.owner, l.layer);
    let rules: Vec<_> = shot.layer_order.iter().filter(|r| r.range.is_valid()).collect();
    for probe in &rules {
        let active: Vec<_> = rules
            .iter()
            .filter(|r| r.range.contains(probe.range.start))
            .filter(|r| r.region.is_none() || probe.region.is_none() || r.region == probe.region)
            .collect();
        let mut edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for r in &active {
            edges.entry(key(&r.front)).or_default().push(key(&r.behind));
        }
        // Đi theo chiều "trước → sau"; quay lại nút đang mở là có vòng.
        if let Some(cycle) = find_cycle(&edges) {
            let range = active
                .iter()
                .fold(probe.range, |acc, r| acc.intersect(&r.range).unwrap_or(acc));
            return Some((range, cycle));
        }
    }
    None
}

/// Kiểm các shot của một cảnh: nằm trong `scene_range`, không chồng, camera hợp lệ, thứ tự lớp không vòng.
pub fn validate_shots(
    shots: &[HybridShot],
    scene_range: TickRange,
    take: Option<&Take>,
) -> Vec<Issue> {
    let mut out = Out::new(take.map_or("shots".to_string(), |t| t.doc_ref().to_string()));
    if out.non_finite(&shots) {
        return out.issues;
    }
    let fps = take.map(|t| t.fps);
    out.ids("Shot", shots.iter().map(|s| s.id.as_str()));
    let mut valid: Vec<&HybridShot> = Vec::new();
    for s in shots {
        if out.range(&s.id, &s.range, fps, Some(&scene_range)) {
            valid.push(s);
        }
        camera(&mut out, &s.id, &s.camera, fps);
        if let Some(axis) = &s.axis {
            stage_point(&mut out, take, &s.id, "Trục hành động", &axis.from);
            stage_point(&mut out, take, &s.id, "Trục hành động", &axis.to);
            if axis.from == axis.to {
                out.push(
                    Issue::block(
                        codes::BAD_CAMERA,
                        "Trục hành động suy biến: hai đầu trục là cùng một điểm",
                    )
                    .id(format!("{}.axis", s.id)),
                );
            }
        }
        for (i, e) in s.exposure.iter().enumerate() {
            let eid = format!("{}.exposure[{i}]", s.id);
            if take.is_some_and(|t| t.entity(&e.owner).is_none()) {
                out.bad_ref(&eid, "Nhịp giữ hình", &e.owner);
            }
            if e.hold_frames == 0 || e.offset_frames >= e.hold_frames.max(1) {
                out.push(
                    Issue::block(
                        codes::BAD_VALUE,
                        "Nhịp giữ hình cần holdFrames ≥ 1 và 0 ≤ offsetFrames < holdFrames",
                    )
                    .id(&eid)
                    .evidence(format!("holdFrames={} offsetFrames={}", e.hold_frames, e.offset_frames)),
                );
            }
            let twin = s.exposure[..i]
                .iter()
                .any(|o| o.owner == e.owner && o.layer == e.layer);
            if twin {
                out.push(
                    Issue::block(codes::DUPLICATE_ID, "Một lớp có hai luật giữ hình trong cùng shot")
                        .id(&eid),
                );
            }
        }
        if let Some(p) = &s.look_at {
            stage_point(&mut out, take, &s.id, "Điểm nhìn", p);
        }
        for (i, r) in s.layer_order.iter().enumerate() {
            let rid = format!("{}.layerOrder[{i}]", s.id);
            out.range(&rid, &r.range, fps, Some(&s.range));
            for l in [&r.front, &r.behind] {
                if take.is_some_and(|t| t.actor(&l.owner).is_none() && t.prop(&l.owner).is_none()) {
                    out.bad_ref(&rid, "Lớp tranh", format!("{}/{}", l.owner, l.layer));
                }
            }
        }
        if let Some((range, cycle)) = layer_cycle(s) {
            let mut issue = Issue::block(
                codes::LAYER_ORDER_CYCLE,
                "Thứ tự lớp tạo thành vòng; cần chia mặt trước/sau hoặc dùng mặt nạ cục bộ",
            )
            .id(&s.id)
            .range(range)
            .evidence(cycle.join(" > "));
            if let Some(fps) = fps {
                issue = issue.frame(frame_of(fps, range.start));
            }
            out.push(issue);
        }
    }
    valid.sort_by_key(|s| (s.range.start, s.range.end));
    let mut cursor = scene_range.start;
    let mut last: Option<&str> = None;
    for s in &valid {
        if s.range.start < cursor {
            let r = TickRange::new(s.range.start, cursor.min(s.range.end));
            out.push(
                Issue::block(codes::SHOT_OVERLAP, "Hai shot chồng thời gian trên take")
                    .id(&s.id)
                    .range(r),
            );
        } else if s.range.start > cursor {
            out.push(
                Issue::review(codes::SHOT_GAP, "Có đoạn của cảnh không thuộc shot nào")
                    .id(&s.id)
                    .range(TickRange::new(cursor, s.range.start)),
            );
        }
        if s.range.end >= cursor {
            last = Some(&s.id);
        }
        cursor = cursor.max(s.range.end);
    }
    if cursor < scene_range.end {
        // Đoạn hở ở cuối cảnh mang ID shot đứng ngay trước nó (nếu có) để UI biết chỗ nhảy tới.
        let mut issue = Issue::review(codes::SHOT_GAP, "Có đoạn của cảnh không thuộc shot nào")
            .range(TickRange::new(cursor, scene_range.end));
        if let Some(id) = last {
            issue = issue.id(id);
        }
        out.push(issue);
    }
    if let Some(take) = take {
        let ids: BTreeSet<&str> = shots.iter().map(|s| s.id.as_str()).collect();
        for l in &take.locks {
            if let LockTarget::Shot { shot } = &l.target {
                if !ids.contains(shot.as_str()) {
                    out.bad_ref(&l.id, "Khóa", shot);
                }
            }
        }
    }
    out.issues
}

/// Kiểm chuỗi nhịp kể: ID, khoảng, và trạng thái cuối nhịp trước khớp trạng thái đầu nhịp sau.
///
/// Có `take` thì kiểm thêm: khoảng nằm trên biên khung, `actors` là diễn viên hoặc đạo cụ của
/// take, `events` là sự kiện của take. Có `scene_range` thì khoảng của nhịp phải nằm trong đó.
pub fn validate_beats(
    beats: &[StoryBeat],
    take: Option<&Take>,
    scene_range: Option<TickRange>,
) -> Vec<Issue> {
    let mut out = Out::new(take.map_or("beats".to_string(), |t| t.doc_ref().to_string()));
    out.ids("Nhịp kể", beats.iter().map(|b| b.id.as_str()));
    let within = scene_range.filter(|r| r.is_valid() && r.in_domain());
    for b in beats {
        if let Some(r) = &b.range {
            out.range(&b.id, r, take.map(|t| t.fps), within.as_ref());
        }
        let Some(take) = take else { continue };
        for a in b.actors.iter().filter(|a| take.entity(a).is_none()) {
            out.bad_ref(&b.id, "Nhịp kể", a);
        }
        for e in b.events.iter().filter(|e| take.event(e).is_none()) {
            out.bad_ref(&b.id, "Sự kiện của nhịp kể", e);
        }
    }
    // Khóa so sánh: `holds` theo vật được giữ, các quan hệ khác theo chủ thể.
    type Facts = BTreeMap<(StateRelation, String), BTreeSet<String>>;
    let facts = |list: &[crate::model::StateFact]| -> Facts {
        let mut m = Facts::new();
        for f in list {
            if let (Some(s), Some(r), Some(o)) = (&f.subject, f.relation, &f.object) {
                let (k, v) = if r == StateRelation::Holds { (o, s) } else { (s, o) };
                m.entry((r, k.clone())).or_default().insert(v.clone());
            }
        }
        m
    };
    for w in beats.windows(2) {
        let (after, before) = (facts(&w[0].after), facts(&w[1].before));
        for (key, was) in &after {
            if let Some(now) = before.get(key) {
                if was != now {
                    out.push(
                        Issue::block(
                            codes::BEAT_STATE_MISMATCH,
                            "Trạng thái cuối nhịp trước không khớp trạng thái đầu nhịp sau",
                        )
                        .ids([w[0].id.clone(), w[1].id.clone(), key.1.clone()])
                        .evidence(format!("{:?}: {was:?} -> {now:?}", key.0)),
                    );
                }
            }
        }
    }
    out.issues
}

// ---------------------------------------------------------------------------------------------
// Nhân vật, đạo cụ, tranh, phong cách, tài sản
// ---------------------------------------------------------------------------------------------

fn views(out: &mut Out, views: &[ViewSpec], owner: Option<&Character>, lib: Option<&Library>) {
    let policy = owner.map(|c| c.mirror_policy);
    out.ids("Góc tranh", views.iter().map(|v| v.id.as_str()));
    for (i, v) in views.iter().enumerate() {
        // Miền yaw theo quy ước của `model::view`: −180 ≤ lo < hi ≤ lo + 360.
        if !yaw_domain_is_normal(v.yaw_deg) {
            out.push(
                Issue::block(
                    codes::BAD_RANGE,
                    "Miền yaw phải có dạng −180 ≤ lo < hi ≤ lo + 360 (qua ±180° thì viết hi > 180)",
                )
                .id(&v.id)
                .evidence(format!("[{}, {}]", v.yaw_deg[0], v.yaw_deg[1])),
            );
        }
        out.degrees(&v.id, v.pitch_deg, -90.0, 90.0, false);
        if !(v.hysteresis_deg >= 0.0) {
            out.push(Issue::block(codes::BAD_VALUE, "Độ trễ đổi góc không được âm").id(&v.id));
        }
        // Hệ quy chiếu của góc phải tồn tại: nhân vật khai báo khớp cho đầu/tay, đạo cụ dùng `prop`.
        let frame_ok = match owner {
            Some(c) => {
                v.space != ViewSpace::Prop
                    && (c.bones.is_empty() || c.view_frame_bone(v.space).is_some())
            }
            None => v.space == ViewSpace::Prop || v.space == ViewSpace::Body,
        };
        if !frame_ok {
            out.push(
                Issue::block(
                    codes::BAD_REFERENCE,
                    "Góc tranh dùng hệ quy chiếu mà chủ sở hữu không khai báo (viewFrames)",
                )
                .id(&v.id)
                .evidence(format!("space={:?}", v.space)),
            );
        }
        if lib.is_some_and(|l| !l.has_art(&v.art)) {
            out.bad_ref(&v.id, "Tranh của góc", &v.art);
        }
        if !v.missing.is_empty() {
            out.push(
                Issue::review(codes::VIEW_INCOMPLETE, "Góc tranh còn thiếu vùng; cần tranh bổ sung")
                    .id(&v.id)
                    .evidence(v.missing.join(", ")),
            );
        }
        if !v.approved {
            out.push(Issue::note(codes::VIEW_NOT_APPROVED, "Góc tranh chưa được duyệt").id(&v.id));
        }
        if let Some(src) = &v.mirror_of {
            if *src == v.id || !views.iter().any(|o| o.id == *src) {
                out.bad_ref(&v.id, "Góc lật gương", src);
            }
            if policy == Some(MirrorPolicy::Forbid) {
                out.push(
                    Issue::block(
                        codes::MIRROR_FORBIDDEN,
                        "Nhân vật cấm lật gương nhưng có góc tạo bằng cách lật",
                    )
                    .ids([v.id.clone(), src.clone()]),
                );
            }
        }
        // Hai góc cùng hệ chồng miền quá dải trễ: phép chọn vẫn tất định (góc khai báo trước
        // thắng) nhưng góc khai báo sau có thể không bao giờ được chọn, nên cần người xem lại.
        for o in &views[..i] {
            if o.space != v.space || !yaw_domain_is_normal(o.yaw_deg) || !yaw_domain_is_normal(v.yaw_deg)
            {
                continue;
            }
            let band = o.hysteresis_deg.max(0.0) + v.hysteresis_deg.max(0.0) + 1e-9;
            let (yaw, pitch) = (yaw_overlap(o.yaw_deg, v.yaw_deg), pitch_overlap(o.pitch_deg, v.pitch_deg));
            if yaw > band && pitch > band {
                out.push(
                    Issue::review(
                        codes::VIEW_OVERLAP,
                        "Hai góc tranh cùng hệ chồng miền góc; góc khai báo trước sẽ được chọn",
                    )
                    .ids([o.id.clone(), v.id.clone()])
                    .evidence(format!("yaw={yaw}° pitch={pitch}°")),
                );
            }
        }
    }
}

/// Kiểm một nhân vật: bộ xương, chi, giới hạn khớp, socket, bên cơ thể và bộ góc tranh.
pub fn validate_character(c: &Character, lib: Option<&Library>) -> Vec<Issue> {
    let mut out = Out::new(c.doc_ref().to_string());
    if out.non_finite(c) {
        return out.issues;
    }
    out.positive("height", "Chiều cao đứng H", c.height);
    out.ids("Khớp", c.bones.iter().map(|b| b.id.as_str()));
    out.ids("Socket", c.sockets.iter().map(|s| s.id.as_str()));
    out.ids("Hình bù", c.correctives.iter().map(|x| x.id.as_str()));
    if lib.is_some_and(|l| l.style(&c.style).is_none()) {
        out.bad_ref("style", "Phong cách", &c.style);
    }

    // Nhân vật mới ở mức hợp đồng (chưa có bộ xương) vẫn đọc được, nhưng không được coi là đạt.
    let has_bones = !c.bones.is_empty();
    if !has_bones {
        out.push(Issue::review(
            codes::SKELETON_MISSING,
            "Nhân vật chưa có bộ xương; chưa kiểm được chi, socket và bên cơ thể",
        ));
    }
    let mut acyclic = true;
    for b in &c.bones {
        out.transform(&b.id, &b.rest);
        if let Some(p) = &b.parent {
            if c.bone(p).is_none() {
                out.bad_ref(&b.id, "Khớp cha", p);
            }
        }
    }
    let roots = c.bones.iter().filter(|b| b.parent.is_none()).count();
    if has_bones && roots != 1 {
        out.push(
            Issue::block(codes::BONE_CYCLE, "Bộ xương phải có đúng một khớp gốc")
                .evidence(format!("roots={roots}")),
        );
    }
    for b in &c.bones {
        let mut cur = b.parent.as_deref();
        let mut steps = 0;
        while let Some(id) = cur {
            steps += 1;
            if steps > c.bones.len() {
                acyclic = false;
                out.push(
                    Issue::block(codes::BONE_CYCLE, "Cây khớp có vòng cha–con").id(&b.id),
                );
                break;
            }
            cur = c.bone(id).and_then(|p| p.parent.as_deref());
        }
    }

    for l in &c.limbs {
        let lid = format!("{:?}", l.chain);
        if c.limbs.iter().filter(|o| o.chain == l.chain).count() > 1 {
            out.push(Issue::block(codes::DUPLICATE_ID, "Chuỗi chi khai báo hai lần").id(&lid));
        }
        out.unit(&lid, l.pole);
        out.degrees(&lid, l.flex_deg, 0.0, 180.0, false);
        out.positive(&lid, "Chiều dài đoạn chi", l.lengths[0].min(l.lengths[1]));
        // Miền gập của bộ giải IK không được rộng hơn bản lề của khớp giữa.
        for jl in &c.joint_limits {
            if let JointLimit::Hinge {
                joint, range_deg, ..
            } = jl
            {
                if *joint == l.joints[1]
                    && (l.flex_deg[0] < range_deg[0] - 1e-9 || l.flex_deg[1] > range_deg[1] + 1e-9)
                {
                    out.push(
                        Issue::block(
                            codes::BAD_RANGE,
                            "flexDeg của chi vượt ra ngoài rangeDeg của bản lề khớp giữa",
                        )
                        .ids([lid.clone(), joint.clone()])
                        .evidence(format!(
                            "flexDeg=[{}, {}] rangeDeg=[{}, {}]",
                            l.flex_deg[0], l.flex_deg[1], range_deg[0], range_deg[1]
                        )),
                    );
                }
            }
        }
        let joints: Vec<_> = l.joints.iter().map(|j| c.bone(j)).collect();
        for (j, b) in l.joints.iter().zip(&joints) {
            if b.is_none() {
                out.bad_ref(&lid, "Chi", j);
            }
            if side_suffix(j).is_some_and(|s| s != l.chain.side()) {
                out.push(
                    Issue::block(
                        codes::SIDE_MISMATCH,
                        "Chuỗi chi và khớp của nó thuộc hai bên cơ thể khác nhau",
                    )
                    .ids([lid.clone(), j.clone()]),
                );
            }
        }
        if let [Some(_), Some(mid), Some(end)] = joints[..] {
            if mid.parent.as_deref() != Some(l.joints[0].as_str())
                || end.parent.as_deref() != Some(l.joints[1].as_str())
            {
                out.push(
                    Issue::block(
                        codes::LIMB_CHAIN,
                        "Ba khớp của chi phải nối cha–con liên tiếp: gốc chi → khớp giữa → đầu mút",
                    )
                    .id(&lid),
                );
            } else {
                for (i, b) in [mid, end].into_iter().enumerate() {
                    // Khoảng cách giữa hai khớp trong hệ nhân vật (không phụ thuộc scale của cha).
                    let apart = |x: &str, y: &str| {
                        Some(
                            c.rest_in_character(x)?
                                .translation
                                .distance(c.rest_in_character(y)?.translation),
                        )
                    };
                    let rest = Some(())
                        .filter(|_| acyclic)
                        .and_then(|_| apart(&l.joints[i], &l.joints[i + 1]))
                        .unwrap_or_else(|| b.rest.translation.length());
                    if l.lengths[i] > 0.0 && (rest - l.lengths[i]).abs() > 0.005 * l.lengths[i] {
                        out.push(
                            Issue::block(
                                codes::LIMB_LENGTH_MISMATCH,
                                "Chiều dài chi khai báo lệch quá 0,5% so với tư thế nghỉ của khớp",
                            )
                            .ids([lid.clone(), b.id.clone()])
                            .evidence(format!("declared={} rest={rest}", l.lengths[i])),
                        );
                    }
                }
            }
        }
    }

    for jl in &c.joint_limits {
        let joint = jl.joint();
        if has_bones && c.bone(joint).is_none() {
            out.bad_ref("jointLimits", "Giới hạn khớp", joint);
        }
        match jl {
            JointLimit::Hinge {
                axis, range_deg, ..
            } => {
                out.unit(joint, *axis);
                out.degrees(joint, *range_deg, -360.0, 360.0, true);
            }
            JointLimit::Ball {
                swing_deg,
                twist_deg,
                ..
            } => {
                out.degrees(joint, [0.0, *swing_deg], 0.0, 180.0, true);
                out.degrees(joint, *twist_deg, -360.0, 360.0, true);
            }
            JointLimit::Swing {
                twist_axis,
                flex_axis,
                dev_axis,
                flex_deg,
                dev_deg,
                twist_deg,
                ..
            } => {
                for axis in [*twist_axis, *flex_axis, *dev_axis] {
                    out.unit(joint, axis);
                }
                // Ba trục phải đôi một vuông góc; miền phải chứa 0 (tư thế trung tính).
                let skew = [
                    twist_axis.dot(*flex_axis),
                    twist_axis.dot(*dev_axis),
                    flex_axis.dot(*dev_axis),
                ]
                .into_iter()
                .fold(0.0f64, |m, d| m.max(d.abs()));
                if !(skew <= 1e-6) {
                    out.push(
                        Issue::block(
                            codes::BAD_VECTOR,
                            "Ba trục của giới hạn lắc (xoắn, gập, lệch) phải đôi một vuông góc",
                        )
                        .id(joint)
                        .evidence(format!("maxDot={skew}")),
                    );
                }
                for (name, range, bound) in [
                    ("flexDeg", flex_deg, 180.0),
                    ("devDeg", dev_deg, 180.0),
                    ("twistDeg", twist_deg, 180.0),
                ] {
                    out.degrees(joint, *range, -bound, bound, true);
                    if !(range[0] <= 0.0 && 0.0 <= range[1]) {
                        out.push(
                            Issue::block(
                                codes::BAD_RANGE,
                                "Miền của giới hạn khớp phải chứa 0 (tư thế nghỉ)",
                            )
                            .id(joint)
                            .evidence(format!("{name}=[{}, {}]", range[0], range[1])),
                        );
                    }
                }
            }
            JointLimit::Twist {
                axis, range_deg, ..
            } => {
                out.unit(joint, *axis);
                out.degrees(joint, *range_deg, -180.0, 180.0, true);
                if !(range_deg[0] <= 0.0 && 0.0 <= range_deg[1]) {
                    out.push(
                        Issue::block(
                            codes::BAD_RANGE,
                            "Miền của giới hạn khớp phải chứa 0 (tư thế nghỉ)",
                        )
                        .id(joint)
                        .evidence(format!("rangeDeg=[{}, {}]", range_deg[0], range_deg[1])),
                    );
                }
            }
        }
    }

    for s in &c.sockets {
        out.quat(&s.id, s.rotation);
        if has_bones && c.bone(&s.parent).is_none() {
            out.bad_ref(&s.id, "Socket", &s.parent);
        }
        if let (Some(a), Some(b)) = (side_suffix(&s.id), side_suffix(&s.parent)) {
            if a != b {
                out.push(
                    Issue::block(
                        codes::SIDE_MISMATCH,
                        "Socket và khớp cha thuộc hai bên cơ thể khác nhau",
                    )
                    .ids([s.id.clone(), s.parent.clone()]),
                );
            }
        }
    }
    // +X là bên phải cơ thể: khớp `.R` không được nằm bên −X ở tư thế nghỉ, và ngược lại.
    if acyclic {
        for b in &c.bones {
            let (Some(side), Some(rest)) = (side_suffix(&b.id), c.rest_in_character(&b.id)) else {
                continue;
            };
            if rest.translation.x * side.sign() < -1e-9 {
                let name = if side == BodySide::Right { "phải" } else { "trái" };
                out.push(
                    Issue::block(
                        codes::SIDE_MISMATCH,
                        format!("Khớp bên {name} nằm sai phía trục X ở tư thế nghỉ"),
                    )
                    .id(&b.id)
                    .evidence(format!("x={}", rest.translation.x)),
                );
            }
        }
    }

    if c.views.is_empty() {
        out.push(Issue::review(
            codes::VIEW_MISSING,
            "Nhân vật chưa có góc tranh nào; chỉ kiểm được hình học",
        ));
    }
    views(&mut out, &c.views, Some(c), lib);

    // Vai trò giải phẫu được khai báo: bàn chân, hông, hệ quy chiếu góc nhìn, gốc tia nhìn.
    for (i, f) in c.feet.iter().enumerate() {
        let fid = format!("feet[{i}]");
        if c.feet[..i].iter().any(|o| o.side == f.side) {
            out.push(Issue::block(codes::DUPLICATE_ID, "Một bên chân khai báo hai lần").id(&fid));
        }
        let leg = match f.side {
            BodySide::Left => LimbChain::LegLeft,
            BodySide::Right => LimbChain::LegRight,
        };
        for sock in [&f.heel, &f.sole, &f.toe].into_iter().flatten() {
            if c.socket(sock).is_none() {
                out.bad_ref(&fid, "Mốc bàn chân", sock);
            } else if acyclic && !c.limbs.is_empty() && c.chain_of_socket(sock) != Some(leg) {
                out.push(
                    Issue::block(
                        codes::SIDE_MISMATCH,
                        "Mốc bàn chân phải gắn vào đầu mút của chuỗi chân cùng bên",
                    )
                    .ids([fid.clone(), sock.clone()]),
                );
            }
        }
    }
    if let Some(h) = &c.hip_adjust {
        if has_bones && c.bone(&h.bone).is_none() {
            out.bad_ref("hipAdjust", "Khớp hông", &h.bone);
        }
        if h.max_offset.x.min(h.max_offset.y).min(h.max_offset.z) < 0.0 {
            out.push(
                Issue::block(codes::BAD_VALUE, "Miền chỉnh hông không được âm").id("hipAdjust"),
            );
        }
    }
    for (i, f) in c.view_frames.iter().enumerate() {
        let fid = format!("viewFrames[{i}]");
        if c.view_frames[..i].iter().any(|o| o.space == f.space) {
            out.push(
                Issue::block(codes::DUPLICATE_ID, "Một hệ quy chiếu góc nhìn khai báo hai lần")
                    .id(&fid),
            );
        }
        if f.space == ViewSpace::Prop {
            out.push(
                Issue::block(codes::BAD_VALUE, "Nhân vật không có hệ quy chiếu `prop`").id(&fid),
            );
        }
        if has_bones && c.bone(&f.bone).is_none() {
            out.bad_ref(&fid, "Hệ quy chiếu góc nhìn", &f.bone);
        }
    }
    if let Some(e) = c.eyes.as_ref().filter(|e| c.socket(e).is_none()) {
        out.bad_ref("eyes", "Gốc tia nhìn", e);
    }
    for x in &c.correctives {
        out.degrees(&x.id, x.angle_deg, -360.0, 360.0, false);
        if c.view(&x.view).is_none() {
            out.bad_ref(&x.id, "Hình bù", &x.view);
        }
        if has_bones && c.bone(&x.joint).is_none() {
            out.bad_ref(&x.id, "Hình bù", &x.joint);
        }
        if lib.is_some_and(|l| !l.has_art(&x.art)) {
            out.bad_ref(&x.id, "Tranh của hình bù", &x.art);
        }
    }
    out.issues
}

/// Kiểm một đạo cụ: hệ trục, hộp va chạm, socket, vùng ngón che, mặt tựa.
pub fn validate_prop(p: &Prop, lib: Option<&Library>) -> Vec<Issue> {
    let mut out = Out::new(p.doc_ref().to_string());
    if out.non_finite(p) {
        return out.issues;
    }
    out.unit("front", p.front);
    out.unit("up", p.up);
    if p.front.dot(p.up).abs() > 1e-6 {
        out.push(
            Issue::block(codes::BAD_VECTOR, "Hướng trước và hướng trên của vật phải vuông góc")
                .id("front"),
        );
    }
    let h = p.collision.half_extents;
    out.positive("collision", "Nửa kích thước hộp va chạm", h.x.min(h.y).min(h.z));
    out.ids("Socket", p.sockets.iter().map(|s| s.id.as_str()));
    out.ids("Vùng ngón che", p.finger_zones.iter().map(|z| z.id.as_str()));
    out.ids("Mặt tựa", p.rest_faces.iter().map(|f| f.id.as_str()));
    for s in &p.sockets {
        out.quat(&s.id, s.rotation);
        if let Some(h) = s.hinge.as_ref().filter(|h| p.hinge(h).is_none()) {
            out.bad_ref(&s.id, "Socket", h);
        }
    }
    // Bộ phận quay: trục đơn vị, miền góc chứa tư thế nghỉ 0°, chuỗi cha không vòng.
    out.ids("Bản lề", p.hinges.iter().map(|h| h.id.as_str()));
    for h in &p.hinges {
        out.unit(&h.id, h.axis);
        out.degrees(&h.id, h.range_deg, -360.0, 360.0, false);
        if !(h.range_deg[0] <= 0.0 && 0.0 <= h.range_deg[1]) {
            out.push(
                Issue::block(
                    codes::BAD_RANGE,
                    "Miền góc của bản lề phải chứa 0° (tư thế nghỉ mà hình học được khai báo)",
                )
                .id(&h.id)
                .evidence(format!("rangeDeg=[{}, {}]", h.range_deg[0], h.range_deg[1])),
            );
        }
        if let Some(b) = &h.collision {
            let e = b.half_extents;
            out.positive(&h.id, "Nửa kích thước hộp của bộ phận quay", e.x.min(e.y).min(e.z));
        }
        if let Some(parent) = &h.parent {
            if p.hinge(parent).is_none() {
                out.bad_ref(&h.id, "Bản lề cha", parent);
            }
        }
        let mut cur = h.parent.as_deref();
        let mut steps = 0;
        while let Some(id) = cur {
            steps += 1;
            if steps > p.hinges.len() {
                out.push(
                    Issue::block(codes::BONE_CYCLE, "Chuỗi bản lề cha–con của đạo cụ có vòng")
                        .id(&h.id),
                );
                break;
            }
            cur = p.hinge(id).and_then(|x| x.parent.as_deref());
        }
    }
    for z in &p.finger_zones {
        if p.socket(&z.socket).is_none() {
            out.bad_ref(&z.id, "Vùng ngón che", &z.socket);
        }
        let e = z.region.half_extents;
        out.positive(&z.id, "Nửa kích thước vùng ngón che", e.x.min(e.y).min(e.z));
        if z.layers.is_empty() {
            out.push(Issue::block(codes::BAD_VALUE, "Vùng ngón che chưa nêu lớp tranh").id(&z.id));
        }
    }
    for f in &p.rest_faces {
        out.transform(&f.id, &f.frame);
        out.positive(&f.id, "Nửa kích thước mặt tựa", f.half_extents[0].min(f.half_extents[1]));
    }
    views(&mut out, &p.views, None, lib);
    out.issues
}

/// Miền `inner` (yaw, pitch) có nằm trong miền `outer` không.
fn domain_within(inner: ([f64; 2], [f64; 2]), outer: ([f64; 2], [f64; 2])) -> bool {
    yaw_domain_within(inner.0, outer.0, 1e-9)
        && inner.1[0] >= outer.1[0] - 1e-9
        && inner.1[1] <= outer.1[1] + 1e-9
}

/// Kiểm một tranh: lớp, nét, mốc, mặt nạ, lưới trọng số, miền áp dụng, hình bù, ngoại lệ.
pub fn validate_drawing(d: &Drawing, lib: Option<&Library>) -> Vec<Issue> {
    let mut out = Out::new(d.doc_ref().to_string());
    if out.non_finite(d) {
        return out.issues;
    }
    if d.canvas.width == 0 || d.canvas.height == 0 {
        out.push(Issue::block(codes::BAD_VALUE, "Canvas của tranh phải có kích thước dương"));
    }
    out.positive("referenceHeightPx", "Chiều cao tham chiếu", d.reference_height_px);
    out.ids("Lớp", d.layers.iter().map(|l| l.id.as_str()));
    out.ids("Nét", d.strokes.iter().map(|s| s.id.as_str()));
    out.ids("Mốc", d.landmarks.iter().map(|l| l.id.as_str()));
    out.ids("Mặt nạ", d.masks.iter().map(|m| m.id.as_str()));
    out.ids("Hình bù", d.correctives.iter().map(|c| c.id.as_str()));
    out.ids("Ngoại lệ", d.exceptions.iter().map(|e| e.id.as_str()));
    let has_layer = |id: &str| d.layers.iter().any(|l| l.id == id);
    // Chủ sở hữu là nhân vật hoặc đạo cụ; mốc, trọng số lưới, miền tư thế và hình bù phải chỉ
    // vào rig của đúng chủ đó.
    let owner_char = lib.and_then(|l| l.character(&d.owner));
    let owner_prop = lib.and_then(|l| l.prop(&d.owner));
    if let Some(lib) = lib {
        if owner_char.is_none() && owner_prop.is_none() {
            out.bad_ref("owner", "Chủ sở hữu tranh", &d.owner);
        }
        let owner_views = owner_char
            .map(|c| &c.views)
            .or(owner_prop.map(|p| &p.views));
        if let Some(views) = owner_views {
            match views.iter().find(|v| v.id == d.view) {
                None => out.bad_ref("view", "Góc của tranh", &d.view),
                Some(v) => {
                    let (inner, outer) =
                        ((d.domain.yaw_deg, d.domain.pitch_deg), (v.yaw_deg, v.pitch_deg));
                    if yaw_domain_is_normal(inner.0)
                        && yaw_domain_is_normal(outer.0)
                        && !domain_within(inner, outer)
                    {
                        out.push(
                            Issue::block(
                                codes::VIEW_DOMAIN_MISMATCH,
                                "Miền góc của tranh vượt ra ngoài miền của góc tranh mà nó thuộc về",
                            )
                            .ids(["domain".to_string(), v.id.clone()])
                            .evidence(format!(
                                "tranh: yaw [{}, {}] pitch [{}, {}]; góc: yaw [{}, {}] pitch [{}, {}]",
                                inner.0[0],
                                inner.0[1],
                                inner.1[0],
                                inner.1[1],
                                outer.0[0],
                                outer.0[1],
                                outer.1[0],
                                outer.1[1]
                            )),
                        );
                    }
                }
            }
        }
        if lib.asset(&d.asset).is_none() {
            out.bad_ref("asset", "Tài sản nguồn", &d.asset);
        }
        if lib.style(&d.style).is_none() {
            out.bad_ref("style", "Phong cách", &d.style);
        }
        // Tranh không được nới chính sách lật gương của nhân vật.
        let rank = |p: MirrorPolicy| match p {
            MirrorPolicy::Forbid => 0,
            MirrorPolicy::Review => 1,
            MirrorPolicy::Allow => 2,
        };
        if owner_char.is_some_and(|c| rank(d.mirror_policy) > rank(c.mirror_policy)) {
            out.push(
                Issue::block(
                    codes::MIRROR_FORBIDDEN,
                    "Chính sách lật gương của tranh lỏng hơn chính sách của nhân vật sở hữu",
                )
                .id("mirrorPolicy"),
            );
        }
    }
    // Khớp và socket của rig chủ sở hữu. Nhân vật ở mức hợp đồng (chưa có xương) không kiểm được.
    let bone_ok = |b: &str| match (owner_char, owner_prop) {
        (Some(c), _) => c.bones.is_empty() || c.bone(b).is_some(),
        (None, Some(_)) => false,
        _ => true,
    };
    let socket_ok = |x: &str| match (owner_char, owner_prop) {
        (Some(c), _) => (c.bones.is_empty() && c.sockets.is_empty()) || c.socket(x).is_some(),
        (None, Some(p)) => p.socket(x).is_some() || is_prop_pseudo_socket(x),
        _ => true,
    };
    // Khi tranh có khung xương 2D, trọng số lưới dùng khóa là `frames[].bone`.
    let weight_ok = |b: &str| {
        if d.frames.is_empty() {
            bone_ok(b)
        } else {
            d.frames.iter().any(|f| f.bone == b)
        }
    };
    for l in &d.landmarks {
        if let Some(b) = l.bone.as_ref().filter(|b| !bone_ok(b)) {
            out.bad_ref(&l.id, "Khớp của mốc", b);
        }
        if let Some(x) = l.socket.as_ref().filter(|x| !socket_ok(x)) {
            out.bad_ref(&l.id, "Socket của mốc", x);
        }
    }
    for l in &d.layers {
        if let Some(p) = &l.parent {
            if *p == l.id || !has_layer(p) {
                out.bad_ref(&l.id, "Lớp cha", p);
            }
        }
    }
    let landmark = |id: &str| d.landmarks.iter().any(|l| l.id == id);
    for s in &d.strokes {
        if !has_layer(&s.layer) {
            out.bad_ref(&s.id, "Nét", &s.layer);
        }
        if s.points.len() < 2 {
            out.push(Issue::block(codes::BAD_VALUE, "Nét cần ít nhất hai điểm").id(&s.id));
        }
        if s.points.iter().any(|p| !(p.width > 0.0)) {
            out.push(Issue::block(codes::BAD_VALUE, "Bề rộng nét phải dương").id(&s.id));
        }
        if s.corners.iter().any(|i| *i as usize >= s.points.len()) {
            out.push(
                Issue::block(codes::BAD_REFERENCE, "Chỉ số góc nhọn vượt số điểm của nét")
                    .id(&s.id),
            );
        }
        for a in &s.anchors {
            if !landmark(a) {
                out.bad_ref(&s.id, "Mốc neo của nét", a);
            }
        }
    }
    for m in &d.masks {
        if !has_layer(&m.layer) {
            out.bad_ref(&m.id, "Mặt nạ", &m.layer);
        }
        if m.pixels.is_none() && m.polygon.len() < 3 {
            out.push(
                Issue::block(codes::BAD_VALUE, "Mặt nạ cần đa giác từ ba đỉnh hoặc ảnh").id(&m.id),
            );
        }
    }
    if let Some(mesh) = &d.mesh {
        let n = mesh.vertices.len();
        for (i, v) in mesh.vertices.iter().enumerate() {
            let sum: f64 = v.weights.iter().map(|w| w.weight).sum();
            for w in v.weights.iter().filter(|w| !weight_ok(&w.bone)) {
                out.bad_ref(&format!("mesh.vertices[{i}]"), "Trọng số lưới", &w.bone);
            }
            if v.weights.is_empty()
                || v.weights.iter().any(|w| w.weight < 0.0)
                || (sum - 1.0).abs() > 1e-6
            {
                out.push(
                    Issue::block(
                        codes::MESH_WEIGHTS,
                        "Trọng số của đỉnh phải không âm và có tổng bằng 1",
                    )
                    .id(format!("mesh.vertices[{i}]"))
                    .evidence(format!("sum={sum}")),
                );
            }
        }
        let mut signs = BTreeSet::new();
        for (i, t) in mesh.triangles.iter().enumerate() {
            let tid = format!("mesh.triangles[{i}]");
            if t.iter().any(|v| *v as usize >= n) {
                out.push(
                    Issue::block(codes::MESH_INDEX, "Tam giác trỏ tới đỉnh không tồn tại").id(tid),
                );
                continue;
            }
            let [a, b, c] = t.map(|v| mesh.vertices[v as usize].rest);
            let area = signed_area2(a, b, c);
            if area == 0.0 {
                out.push(
                    Issue::block(codes::MESH_DEGENERATE, "Tam giác có diện tích bằng 0").id(tid),
                );
            } else {
                signs.insert(area > 0.0);
            }
        }
        if signs.len() > 1 {
            out.push(Issue::block(
                codes::MESH_DEGENERATE,
                "Lưới nghỉ có tam giác lật mặt: chiều quay các tam giác không nhất quán",
            ));
        }
    }
    if !yaw_domain_is_normal(d.domain.yaw_deg) {
        out.push(
            Issue::block(
                codes::BAD_RANGE,
                "Miền yaw phải có dạng −180 ≤ lo < hi ≤ lo + 360 (qua ±180° thì viết hi > 180)",
            )
            .id("domain")
            .evidence(format!("[{}, {}]", d.domain.yaw_deg[0], d.domain.yaw_deg[1])),
        );
    }
    out.degrees("domain", d.domain.pitch_deg, -90.0, 90.0, false);
    for p in &d.domain.poses {
        out.degrees(&p.joint, p.angle_deg, -360.0, 360.0, true);
        if !bone_ok(&p.joint) {
            out.bad_ref("domain.poses", "Miền tư thế", &p.joint);
        }
    }
    let vertices = d.mesh.as_ref().map_or(0, |m| m.vertices.len());
    for c in &d.correctives {
        out.degrees(&c.id, c.angle_deg, -360.0, 360.0, false);
        out.positive(&c.id, "Hệ số bề rộng nét của hình bù", c.width_scale);
        if !bone_ok(&c.joint) {
            out.bad_ref(&c.id, "Khớp của hình bù", &c.joint);
        }
        for o in &c.offsets {
            // Đích là một mốc của chính tranh, hoặc `vertex:<chỉ số>` của lưới.
            let ok = match o.target.strip_prefix("vertex:") {
                Some(i) => i.parse::<usize>().is_ok_and(|i| i < vertices),
                None => landmark(&o.target),
            };
            if !ok {
                out.bad_ref(&c.id, "Độ dời của hình bù", &o.target);
            }
        }
        if let (Some(lib), Some(r)) = (lib, &c.replacement) {
            if lib.drawing(r).is_none() {
                out.bad_ref(&c.id, "Tranh thay thế", r);
            }
        }
    }
    validate_drawing_art(d, lib, owner_char, &mut out, &bone_ok, &socket_ok);
    for e in &d.exceptions {
        if let Some(r) = &e.range {
            out.range(&e.id, r, None, None);
        }
        if [&e.check, &e.region, &e.reason, &e.approver]
            .iter()
            .any(|s| s.trim().is_empty())
        {
            out.push(
                Issue::block(
                    codes::EXCEPTION_INCOMPLETE,
                    "Ngoại lệ phải nêu phép kiểm, vùng, lý do và người duyệt",
                )
                .id(&e.id),
            );
        }
    }
    out.issues
}

/// Phần kiểm tranh của M2 (bước I): mốc trong canvas, khung xương 2D, mối nét, đầu hở, miền tư
/// thế, điều kiện nắm, hình bù có phiên bản, nét trong bị bỏ, và gắn nét/mốc vào lưới nghỉ.
fn validate_drawing_art(
    d: &Drawing,
    lib: Option<&Library>,
    owner_char: Option<&Character>,
    out: &mut Out,
    bone_ok: &dyn Fn(&str) -> bool,
    socket_ok: &dyn Fn(&str) -> bool,
) {
    use crate::art::curve;
    let (w, h) = (d.canvas.width as f64, d.canvas.height as f64);
    for l in &d.landmarks {
        let [x, y] = l.position;
        if !(x >= 0.0 && x <= w && y >= 0.0 && y <= h) {
            out.push(
                Issue::block(codes::LANDMARK_OUTSIDE_CANVAS, "Mốc nằm ngoài canvas của tranh")
                    .id(&l.id)
                    .evidence(format!("position=[{x}, {y}] canvas={w}x{h}")),
            );
        }
        if l.socket.as_deref().is_some_and(is_prop_pseudo_socket) && owner_char.is_some() {
            out.push(
                Issue::block(
                    codes::BAD_REFERENCE,
                    "Mốc giả @center/@corner chỉ dùng cho tranh của đạo cụ",
                )
                .id(&l.id),
            );
        }
    }
    // Khung xương 2D: mốc gốc và mốc trục phải là mốc có khớp hoặc socket.
    let rigged = |id: &str| {
        d.landmark(id)
            .is_some_and(|l| l.bone.is_some() || l.socket.is_some())
    };
    for (i, f) in d.frames.iter().enumerate() {
        let id = format!("frames[{i}]");
        if f.bone.trim().is_empty() {
            out.push(Issue::block(codes::EMPTY_ID, "Khung xương 2D có khóa rỗng").id(&id));
        }
        for m in [&f.origin, &f.axis] {
            if !rigged(m) {
                out.bad_ref(&id, "Khung xương 2D (mốc có khớp hoặc socket)", m);
            }
        }
        if f.origin == f.axis {
            out.push(
                Issue::block(codes::BAD_VALUE, "Khung xương 2D cần hai mốc khác nhau").id(&id),
            );
        }
    }
    let style = lib.and_then(|l| l.style(&d.style));
    let tol = style.map(|s| s.tolerances.clone()).unwrap_or_default();
    // Đầu hở có chủ đích phải nằm trong danh sách của phong cách.
    for s in &d.strokes {
        for name in &s.open_ends {
            if style.is_some_and(|st| !st.open_allowed.contains(name)) {
                out.push(
                    Issue::review(
                        codes::OPEN_END_UNDECLARED,
                        "Đầu hở của nét không có trong openAllowed của phong cách",
                    )
                    .ids([s.id.clone(), name.clone()]),
                );
            }
        }
        if s.role == StrokeRole::Inner {
            let class = s.class.as_deref().unwrap_or("");
            if let Some(st) = style.filter(|st| !st.inner_allowed.iter().any(|c| c == class)) {
                let mut issue = Issue::note(
                    codes::INNER_STROKE_SKIPPED,
                    "Nét trong không thuộc innerAllowed của phong cách nên sẽ không được vẽ",
                )
                .ids([s.id.clone(), st.doc_ref().to_string()])
                .evidence(format!("class={class}"));
                issue.check = checks::DRAWING_DATA.to_string();
                out.push(issue);
            }
        }
    }
    // Mối nét trong cùng tranh: tham chiếu, đầu hở khai báo, và đo trên hình nghỉ (đơn vị canvas).
    out.ids("Mối nét", d.joins.iter().map(|j| j.id.as_str()));
    for j in &d.joins {
        let local = |e: &StrokeEnd| e.region.as_ref().is_none_or(|r| *r == d.region);
        let mut tips = Vec::new();
        for e in [&j.a, &j.b] {
            if !local(e) {
                continue;
            }
            match d.stroke(&e.stroke) {
                None => out.bad_ref(&j.id, "Mối nét", &e.stroke),
                Some(s) => match curve::stroke_tip(s, e.end == EndKind::End) {
                    Some(t) => tips.push(t),
                    None => out.push(
                        Issue::block(codes::BAD_VALUE, "Mối nét cần đầu của một nét hở")
                            .ids([j.id.clone(), e.stroke.clone()]),
                    ),
                },
            }
        }
        if let Some(name) = &j.open {
            let on_stroke = d
                .stroke(&j.a.stroke)
                .is_some_and(|s| s.open_ends.contains(name));
            let in_style = style.is_none_or(|st| st.open_allowed.contains(name));
            if !(on_stroke && in_style) {
                out.push(
                    Issue::review(
                        codes::OPEN_END_UNDECLARED,
                        "Mối nét hở có chủ đích nhưng tên đầu hở không có trong openEnds của nét a \
                         hoặc openAllowed của phong cách",
                    )
                    .ids([j.id.clone(), name.clone()])
                    .evidence(format!("strokeOpenEnds={on_stroke} styleOpenAllowed={in_style}")),
                );
            }
            continue;
        }
        let [a, b] = match tips[..] {
            [a, b] => [a, b],
            _ => continue,
        };
        let wref = 0.5 * (a.width + b.width);
        let gap = curve::dist(a.position, b.position);
        let mut push = |code: &str, msg: &str, ev: String| {
            let mut issue = Issue::review(code, msg).id(&j.id).evidence(ev);
            issue.check = checks::DRAWING_DATA.to_string();
            out.push(issue);
        };
        if gap > tol.gap_w * wref {
            push(
                codes::INK_GAP,
                "Mối nét phải liền bị hở trên hình nghỉ",
                format!(
                    "gap={gap:.3} w={wref:.3} ratio={:.3} threshold={} unit=px(canvas)",
                    gap / wref,
                    tol.gap_w
                ),
            );
        }
        // Liền G1: tiếp tuyến ra ngoài của hai đầu phải ngược chiều nhau.
        let dev = curve::angle_deg(a.outward, curve::scale(b.outward, -1.0));
        if j.kind == JoinKind::Smooth && dev > tol.tangent_deg {
            push(
                codes::INK_TANGENT,
                "Mối nét trơn bị gãy tiếp tuyến trên hình nghỉ",
                format!("deg={dev:.2} threshold={}", tol.tangent_deg),
            );
        }
        let jump = (a.width - b.width).abs() / a.width.max(b.width);
        if jump > tol.width_jump {
            push(
                codes::INK_WIDTH_JUMP,
                "Bề rộng nét nhảy tại mối nét trên hình nghỉ",
                format!("jump={jump:.3} threshold={}", tol.width_jump),
            );
        }
    }
    free_end_issues(d, out);
    cross_region_join_refs(d, lib, out);
    grip_layer_issues(d, lib, out);
    if let Some(c) = owner_char {
        landmark_scale_issues(d, c, out);
    }
    // Miền tư thế và điều kiện nắm.
    for p in &d.domain.poses {
        if p.bend_sign.is_some_and(|s| s != 1 && s != -1) {
            out.push(
                Issue::block(codes::BAD_VALUE, "bendSign chỉ nhận −1 hoặc 1")
                    .id(&p.joint)
                    .evidence(format!("{:?}", p.bend_sign)),
            );
        }
        if let Some(c) = owner_char.filter(|c| !c.limbs.is_empty()) {
            // Khớp không có trong rig đã là BAD_REFERENCE; chỉ báo khớp có thật nhưng không đo được.
            if bone_ok(&p.joint) && !c.limbs.iter().any(|l| l.joints[1] == p.joint) {
                out.push(
                    Issue::review(
                        codes::POSE_JOINT_UNSUPPORTED,
                        "Miền tư thế chỉ đo được ở khớp giữa của chi (v1 chỉ có góc gập)",
                    )
                    .id(&p.joint),
                );
            }
        }
    }
    for g in &d.domain.grips {
        if !socket_ok(&g.socket) || (owner_char.is_none() && lib.is_some()) {
            out.bad_ref("domain.grips", "Điều kiện nắm", &g.socket);
        }
    }
    let _ = bone_ok;
    // Hình bù có phiên bản.
    if let (Some(lib), Some(c)) = (lib, &d.corrective_of) {
        match lib.drawing(&c.base) {
            None => out.bad_ref("correctiveOf", "Tranh gốc của hình bù", &c.base),
            Some(base) => {
                if base.owner != d.owner || base.region != d.region || base.view != d.view {
                    out.push(
                        Issue::block(
                            codes::BAD_REFERENCE,
                            "Hình bù phải cùng chủ, cùng vùng và cùng góc với tranh gốc",
                        )
                        .ids(["correctiveOf".to_string(), c.base.to_string()]),
                    );
                }
            }
        }
    }
    if let Some(lib) = lib {
        for c in &d.correctives {
            let Some(r) = &c.replacement else { continue };
            let back = lib
                .drawing(r)
                .and_then(|x| x.corrective_of.as_ref())
                .is_some_and(|x| x.base == d.doc_ref());
            if lib.drawing(r).is_some() && !back {
                out.push(
                    Issue::block(
                        codes::BAD_REFERENCE,
                        "Tranh thay thế phải mang correctiveOf.base trỏ về tranh này",
                    )
                    .ids([c.id.clone(), r.to_string()]),
                );
            }
        }
    }
    // Nét và mốc phải nằm trong lưới nghỉ (chỉ kiểm được khi tranh có khung xương 2D và lưới).
    if d.mesh.is_some() && !d.frames.is_empty() {
        if let Err(errs) = crate::art::mesh::bind(d) {
            // `bind` đã đặt ID tài liệu đầu `ids`.
            out.issues.extend(errs);
        }
    }
}

/// Hai đầu nét hở cách nhau tối đa bao nhiêu lần bề rộng thì coi là "định nối" (cần mối khai báo)
/// khi tiếp tuyến của chúng nối tiếp nhau (lệch ≤ [`FREE_END_TANGENT_DEG`]).
pub const FREE_END_NEAR_W: f64 = 4.0;
/// Hai đầu chạm nhau (≤ bao nhiêu lần bề rộng) thì cần mối bất kể hướng.
pub const FREE_END_TOUCH_W: f64 = 1.0;
/// Lệch tiếp tuyến tối đa để hai đầu gần nhau được coi là một đường bị đứt (độ). Ngã ba chữ T (mép
/// cổ tay áo gặp đường viền) lệch ~90° nên không bị tính.
pub const FREE_END_TANGENT_DEG: f64 = 45.0;
/// Độ dài khung xương 2D trên canvas (đổi ra mét theo `referenceHeightPx`) được vượt độ dài thật
/// của rig tối đa bao nhiêu (hình chiếu không bao giờ dài hơn vật).
pub const LANDMARK_SCALE_TOL: f64 = 0.15;

/// Đầu nét hở không nằm trong mối nào nhưng sát một đầu nét hở khác của cùng tranh — chạm nhau
/// (≤ [`FREE_END_TOUCH_W`]·w), hoặc gần (≤ [`FREE_END_NEAR_W`]·w) với tiếp tuyến nối tiếp (lệch ≤
/// [`FREE_END_TANGENT_DEG`]) — gần như chắc là quên khai mối (nét liền) hoặc quên khai đầu hở có
/// chủ đích → `OPEN_END_UNDECLARED`. Đầu tự do ở xa mọi đầu khác (sợi tóc) và ngã ba chữ T không
/// bị báo.
fn free_end_issues(d: &Drawing, out: &mut Out) {
    use crate::art::curve;
    let local = |e: &StrokeEnd| e.region.as_ref().is_none_or(|r| *r == d.region);
    let joined = |stroke: &str, end: EndKind| {
        d.joins.iter().any(|j| {
            [&j.a, &j.b]
                .iter()
                .any(|e| local(e) && e.stroke == stroke && e.end == end)
        })
    };
    let mut ends: Vec<(String, EndKind, curve::StrokeTip)> = Vec::new();
    for s in d.strokes.iter().filter(|s| !s.closed) {
        for end in [EndKind::Start, EndKind::End] {
            if let Some(t) = curve::stroke_tip(s, end == EndKind::End) {
                ends.push((s.id.clone(), end, t));
            }
        }
    }
    let name = |e: EndKind| if e == EndKind::End { "end" } else { "start" };
    for i in 0..ends.len() {
        for k in (i + 1)..ends.len() {
            let (a, b) = (&ends[i], &ends[k]);
            if joined(&a.0, a.1) || joined(&b.0, b.1) {
                continue;
            }
            let w = a.2.width.max(b.2.width).max(1e-9);
            let gap = curve::dist(a.2.position, b.2.position);
            let dev = curve::angle_deg(a.2.outward, curve::scale(b.2.outward, -1.0));
            let near = gap <= FREE_END_TOUCH_W * w
                || (gap <= FREE_END_NEAR_W * w && dev <= FREE_END_TANGENT_DEG);
            if near {
                let mut issue = Issue::review(
                    codes::OPEN_END_UNDECLARED,
                    "Hai đầu nét hở sát nhau mà không có mối khai báo (liền hay hở có chủ đích)",
                )
                .ids([
                    format!("{}:{}", a.0, name(a.1)),
                    format!("{}:{}", b.0, name(b.1)),
                ])
                .evidence(format!(
                    "gap={gap:.3} w={w:.3} ratio={:.3} tangentDeg={dev:.1} near={FREE_END_NEAR_W}w \
                     unit=px(canvas)",
                    gap / w
                ));
                issue.check = checks::DRAWING_DATA.to_string();
                out.push(issue);
            }
        }
    }
}

/// Đầu mối nằm ở vùng khác (vai, cổ tay): phải có tranh cùng chủ, cùng góc, đúng vùng đó chứa nét
/// được nêu. Thiếu → `BAD_REFERENCE` (trước đây bị bỏ qua lặng lẽ).
fn cross_region_join_refs(d: &Drawing, lib: Option<&Library>, out: &mut Out) {
    let Some(lib) = lib else { return };
    for j in &d.joins {
        for e in [&j.a, &j.b] {
            let Some(r) = e.region.as_ref().filter(|r| **r != d.region) else {
                continue;
            };
            let found = lib
                .drawings_of(&d.owner)
                .any(|o| o.region == *r && o.view == d.view && o.stroke(&e.stroke).is_some());
            if !found {
                out.push(
                    Issue::block(
                        codes::BAD_REFERENCE,
                        "Mối nét chéo vùng trỏ tới nét không có trong tranh nào cùng chủ, cùng góc của \
                         vùng đó",
                    )
                    .ids([j.id.clone(), r.clone(), e.stroke.clone()]),
                );
            }
        }
    }
}

/// Điểm của một lớp trên canvas: điểm điều khiển của nét thuộc lớp và đa giác mặt nạ của lớp.
fn layer_points(d: &Drawing, layer: &str) -> Vec<[f64; 2]> {
    d.strokes
        .iter()
        .filter(|s| s.layer == layer)
        .flat_map(|s| s.points.iter().map(|p| p.position))
        .chain(
            d.masks
                .iter()
                .filter(|m| m.layer == layer)
                .flat_map(|m| m.polygon.iter().copied()),
        )
        .collect()
}

/// Tranh tay đang nắm: lớp có bề mặt thuộc vùng ngón của vật (ví dụ `fingers.front`) phải vươn
/// xa hơn mọi lớp còn lại dọc trục cổ tay → điểm nắm (ngón ở đầu xa của bàn tay) và phải chạm
/// tới điểm nắm. Đổi nhãn bề mặt lòng tay ↔ ngón làm lớp "ngón" thành lòng tay: ngón thật bị
/// xếp sau vật mà thứ tự lớp vẫn "đúng" theo tên (`GRIP_LAYER_MISMATCH`, chặn).
fn grip_layer_issues(d: &Drawing, lib: Option<&Library>, out: &mut Out) {
    use crate::art::curve;
    let Some(lib) = lib else { return };
    let zone_surfaces: Vec<&str> = lib
        .props
        .iter()
        .flat_map(|p| p.finger_zones.iter().flat_map(|z| z.layers.iter().map(String::as_str)))
        .collect();
    if zone_surfaces.is_empty() {
        return;
    }
    for g in d.domain.grips.iter().filter(|g| g.gripping) {
        let Some(grip) = d.landmarks.iter().find(|l| l.socket.as_deref() == Some(g.socket.as_str()))
        else {
            continue;
        };
        let Some(f) = d.frames.iter().find(|f| f.axis == grip.id) else {
            continue;
        };
        let Some(o) = d.landmark(&f.origin) else {
            continue;
        };
        let axis = curve::sub(grip.position, o.position);
        let len = curve::len(axis);
        if len < 1e-9 {
            continue;
        }
        let u = curve::scale(axis, 1.0 / len);
        let reach = |layer: &str| {
            layer_points(d, layer)
                .iter()
                .map(|p| curve::dot(curve::sub(*p, o.position), u) / len)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let (front, rest): (Vec<&DrawingLayer>, Vec<&DrawingLayer>) = d
            .layers
            .iter()
            .filter(|l| l.kind != LayerKind::Mask)
            .partition(|l| zone_surfaces.contains(&l.surface.as_str()));
        if front.is_empty() {
            continue;
        }
        let front_reach = front.iter().map(|l| reach(&l.id)).fold(f64::NEG_INFINITY, f64::max);
        let rest_reach = rest.iter().map(|l| reach(&l.id)).fold(f64::NEG_INFINITY, f64::max);
        let names: Vec<&str> = front.iter().map(|l| l.id.as_str()).collect();
        if !(front_reach >= 1.0) || (rest_reach.is_finite() && !(front_reach > rest_reach)) {
            out.push(
                Issue::block(
                    codes::GRIP_LAYER_MISMATCH,
                    "Lớp vùng ngón của tranh nắm không phủ điểm nắm hoặc không vươn xa hơn lòng tay; \
                     nhãn bề mặt có thể bị đổi",
                )
                .ids([g.socket.clone(), names.join("+")])
                .evidence(format!(
                    "reach(front)={front_reach:.3} reach(other)={rest_reach:.3} đơn vị=|cổ tay→điểm \
                     nắm|"
                )),
            );
        }
    }
}

/// Độ dài canvas (đổi ra mét theo `referenceHeightPx`) của khung xương 2D có hai mốc gắn cứng vào
/// cùng một xương không được vượt khoảng cách thật trên rig quá [`LANDMARK_SCALE_TOL`]: hình chiếu
/// không bao giờ dài hơn vật, nên khung dài hơn là mốc đặt sai (ví dụ mốc nắm dời ra khỏi nắm
/// tay). Chiều ngắn không bị kiểm (co ngắn phối cảnh là hợp lệ, SPEC 463).
fn landmark_scale_issues(d: &Drawing, c: &Character, out: &mut Out) {
    use crate::art::curve;
    use crate::solve::fk::{solve_fk, Pose};
    let Ok(fk) = solve_fk(c, &crate::math::Transform::IDENTITY, &Pose::new()) else {
        return;
    };
    let positions = fk.positions();
    let parent = |b: &str| c.bones.iter().find(|x| x.id == b).and_then(|x| x.parent.clone());
    // (điểm 3D, các xương mà điểm gắn cứng vào).
    let point = |id: &str| -> Option<(crate::math::Vec3, Vec<String>)> {
        let l = d.landmark(id)?;
        if let Some(b) = &l.bone {
            let mut owners = vec![b.clone()];
            owners.extend(parent(b));
            return Some((*positions.get(b)?, owners));
        }
        let sid = l.socket.as_ref()?;
        let sock = c.sockets.iter().find(|s| s.id == *sid)?;
        Some((fk.socket(sid)?.translation, vec![sock.parent.clone()]))
    };
    let ref_h = d.reference_height_px;
    if !(ref_h > 0.0) || !(c.height > 0.0) {
        return;
    }
    for f in &d.frames {
        let (Some((po, bo)), Some((px, bx)), Some(lo), Some(lx)) =
            (point(&f.origin), point(&f.axis), d.landmark(&f.origin), d.landmark(&f.axis))
        else {
            continue;
        };
        if !bo.iter().any(|b| bx.contains(b)) {
            continue;
        }
        let rig = (px - po).length();
        if !(rig > 1e-6) {
            continue;
        }
        let drawn = curve::dist(lo.position, lx.position) * c.height / ref_h;
        let ratio = drawn / rig;
        if !(ratio <= 1.0 + LANDMARK_SCALE_TOL) {
            out.push(
                Issue::review(
                    codes::LANDMARK_SCALE,
                    "Khung xương 2D trên canvas dài hơn xương thật của rig: mốc có thể đặt sai",
                )
                .ids([f.bone.clone(), f.origin.clone(), f.axis.clone()])
                .evidence(format!(
                    "drawnM={drawn:.4} rigM={rig:.4} ratio={ratio:.3} max={}",
                    1.0 + LANDMARK_SCALE_TOL
                )),
            );
        }
    }
}

/// Kiểm ở mức thư viện các tranh cùng chủ, cùng góc, cùng vùng (và cùng điều kiện nắm): dải
/// chồng giữa hai miền tư thế liền kề (`POSE_BAND_NARROW`) và phần `Limb.flexDeg` không tranh nào
/// phủ (`POSE_GAP`).
pub fn validate_drawing_set(lib: &Library) -> Vec<Issue> {
    let mut groups: BTreeMap<(String, String, String, String), Vec<&Drawing>> = BTreeMap::new();
    for d in &lib.drawings {
        let mut grips: Vec<String> = d
            .domain
            .grips
            .iter()
            .map(|g| format!("{}={}", g.socket, g.gripping))
            .collect();
        grips.sort();
        groups
            .entry((d.owner.to_string(), d.view.clone(), d.region.clone(), grips.join(",")))
            .or_default()
            .push(d);
    }
    let mut issues = Vec::new();
    for ((owner, view, region, _), ds) in &groups {
        let Some(c) = DocRef::parse(owner).and_then(|r| lib.character(&r)) else {
            continue;
        };
        let mut joints: Vec<&str> = ds
            .iter()
            .flat_map(|d| d.domain.poses.iter().map(|p| p.joint.as_str()))
            .collect();
        joints.sort();
        joints.dedup();
        for joint in joints {
            // Tranh không ràng buộc khớp này dùng được ở mọi góc: không có hở.
            let mut bands: Vec<(f64, f64, String)> = Vec::new();
            let mut unconstrained = false;
            for d in ds {
                match d.domain.poses.iter().find(|p| p.joint == joint) {
                    Some(p) => bands.push((p.angle_deg[0], p.angle_deg[1], d.doc_ref().to_string())),
                    None => unconstrained = true,
                }
            }
            bands.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
            for pair in bands.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                let overlap = a.1.min(b.1) - a.0.max(b.0);
                if overlap >= 0.0 && overlap < 2.0 * POSE_HYSTERESIS_DEG && b.1 > a.1 {
                    issues.push(
                        Issue::review(
                            codes::POSE_BAND_NARROW,
                            "Hai tranh liền kề chồng miền tư thế quá hẹp: bộ chọn có thể đổi qua lại",
                        )
                        .ids([a.2.clone(), b.2.clone(), joint.to_string()])
                        .evidence(format!(
                            "overlap={overlap} min={}",
                            2.0 * POSE_HYSTERESIS_DEG
                        )),
                    );
                }
            }
            if unconstrained {
                continue;
            }
            let Some(limb) = c.limbs.iter().find(|l| l.joints[1] == joint) else {
                continue;
            };
            let [lo, hi] = limb.flex_deg;
            let mut cursor = lo;
            let mut gaps = Vec::new();
            for (a, b, _) in &bands {
                if *a > cursor {
                    gaps.push(format!("[{cursor}, {}]", a.min(hi)));
                }
                cursor = cursor.max(*b);
                if cursor >= hi {
                    break;
                }
            }
            if cursor < hi {
                gaps.push(format!("[{cursor}, {hi}]"));
            }
            gaps.retain(|g| !g.is_empty());
            if !gaps.is_empty() {
                issues.push(
                    Issue::note(
                        codes::POSE_GAP,
                        "Miền tư thế của các tranh không phủ hết tầm gập của chi; khi diễn vào \
                         khoảng hở sẽ cần tranh",
                    )
                    .ids([owner.clone(), view.clone(), region.clone(), joint.to_string()])
                    .evidence(format!("gaps={} flexDeg=[{lo}, {hi}]", gaps.join(" "))),
                );
            }
        }
    }
    issues
}

/// Kiểm một bản nháp từ ảnh phẳng: chủ, tài sản, kích thước; bản nháp còn chờ họa sĩ được ghi chú
/// `DRAWING_DRAFT` (không bao giờ là tranh dùng được).
pub fn validate_draft(d: &DrawingDraft, lib: Option<&Library>) -> Vec<Issue> {
    let mut out = Out::new(d.doc_ref().to_string());
    if out.non_finite(d) {
        return out.issues;
    }
    if d.id.trim().is_empty() {
        out.push(Issue::block(codes::EMPTY_ID, "Bản nháp có ID rỗng"));
    }
    if d.canvas.width == 0 || d.canvas.height == 0 {
        out.push(Issue::block(codes::BAD_VALUE, "Canvas của bản nháp phải có kích thước dương"));
    }
    if let Some(lib) = lib {
        if lib.character(&d.owner).is_none() {
            out.bad_ref("owner", "Chủ của bản nháp", &d.owner);
        }
        if lib.asset(&d.asset).is_none() {
            out.bad_ref("asset", "Tài sản của bản nháp", &d.asset);
        }
    }
    for p in d.palette.iter().filter(|p| !is_hex_color(&p.color)) {
        out.push(
            Issue::block(codes::BAD_VALUE, "Màu của bảng màu phải có dạng #rrggbb")
                .id("palette")
                .evidence(p.color.clone()),
        );
    }
    if d.status == DraftStatus::AwaitingArtist {
        out.push(
            Issue::note(
                codes::DRAWING_DRAFT,
                "Ảnh phẳng mới là bản nháp chờ họa sĩ: không dùng để dựng, không vào thư viện tranh",
            )
            .evidence(format!(
                "landmarks={} unknownRegions={}",
                d.landmarks.len(),
                d.unknown_regions.len()
            )),
        );
    }
    out.issues
}

/// Kiểm một phong cách nét.
pub fn validate_style(s: &Style) -> Vec<Issue> {
    let mut out = Out::new(s.doc_ref().to_string());
    if out.non_finite(s) {
        return out.issues;
    }
    out.positive("referenceHeightPx", "Chiều cao tham chiếu", s.reference_height_px);
    for (id, w) in [("widthPx.outer", s.width_px.outer), ("widthPx.inner", s.width_px.inner)] {
        if !(w[0] > 0.0 && w[0] <= w[1]) {
            out.push(
                Issue::block(codes::BAD_RANGE, "Miền bề rộng nét cần 0 < nhỏ nhất ≤ lớn nhất")
                    .id(id)
                    .evidence(format!("[{}, {}]", w[0], w[1])),
            );
        }
    }
    let e = &s.exposure_frames;
    if e.is_empty() || e[0] == 0 || e.windows(2).any(|w| w[0] >= w[1]) {
        out.push(
            Issue::block(codes::BAD_VALUE, "Nhịp giữ hình phải là dãy số khung dương tăng dần")
                .id("exposureFrames"),
        );
    }
    let t = &s.tolerances;
    out.positive(
        "tolerances",
        "Ngưỡng kiểm nét",
        t.gap_w.min(t.tangent_deg).min(t.width_jump).min(t.boil_w),
    );
    // Phong cách chỉ được SIẾT ngưỡng v1; nới ngưỡng phải đi qua ngoại lệ có người duyệt, vùng và
    // khoảng hết hạn (SPEC 713), không qua phong cách cho cả dự án.
    let v1 = crate::model::InkTolerances::default();
    for (name, got, max) in [
        ("gapW", t.gap_w, v1.gap_w),
        ("tangentDeg", t.tangent_deg, v1.tangent_deg),
        ("widthJump", t.width_jump, v1.width_jump),
        ("boilW", t.boil_w, v1.boil_w),
    ] {
        if got > max {
            out.push(
                Issue::review(
                    codes::STYLE_TOLERANCE_LOOSENED,
                    "Ngưỡng của phong cách nới quá ngưỡng v1; dùng ngoại lệ có người duyệt thay vì \
                     nới cho cả phong cách",
                )
                .id(format!("tolerances.{name}"))
                .evidence(format!("value={got} v1={max}")),
            );
        }
    }
    if let Some(c) = s.ink_color.as_ref().filter(|c| !is_hex_color(c)) {
        out.push(
            Issue::block(codes::BAD_VALUE, "Màu nét của phong cách phải có dạng #rrggbb")
                .id("inkColor")
                .evidence(c.clone()),
        );
    }
    out.issues
}

/// Kiểm một tài sản nguồn: digest, bằng chứng quyền và quyền còn chưa rõ.
pub fn validate_asset(a: &Asset) -> Vec<Issue> {
    let mut out = Out::new(a.doc_ref().to_string());
    if a.approval == Approval::Approved {
        if a.sha256.is_none() {
            out.push(Issue::block(
                codes::ASSET_DIGEST_PENDING,
                "Tài sản đã duyệt phải có SHA-256 của tệp nguồn",
            ));
        }
        if a.license_evidence.trim().is_empty() {
            out.push(Issue::block(
                codes::RIGHTS_EVIDENCE_MISSING,
                "Tài sản đã duyệt phải có bằng chứng điều khoản sử dụng",
            ));
        }
    }
    let unknown: Vec<&str> = RightPurpose::ALL
        .into_iter()
        .filter(|p| a.rights.state(*p) == RightState::Unknown)
        .map(RightPurpose::as_str)
        .collect();
    if !unknown.is_empty() {
        out.push(
            Issue::review(codes::RIGHTS_UNKNOWN, "Quyền chưa rõ cho một số mục đích")
                .evidence(unknown.join(", ")),
        );
    }
    out.issues
}

/// Cổng quyền cho một mục đích cụ thể (ví dụ trước khi xuất hoặc gửi dịch vụ ngoài):
/// `no` và `unknown` đều chặn, tài sản chưa duyệt cũng chặn.
pub fn check_rights(assets: &[Asset], purpose: RightPurpose) -> Vec<Issue> {
    let mut issues = Vec::new();
    for a in assets {
        let id = a.doc_ref().to_string();
        match a.rights.state(purpose) {
            RightState::Yes => {}
            RightState::No => issues.push(
                Issue::block(codes::RIGHTS_DENIED, "Tài sản không có quyền cho mục đích này")
                    .ids([id.clone(), purpose.as_str().to_string()]),
            ),
            RightState::Unknown => issues.push(
                Issue::block(codes::RIGHTS_UNKNOWN, "Quyền chưa rõ cho mục đích này")
                    .ids([id.clone(), purpose.as_str().to_string()]),
            ),
        }
        if a.approval != Approval::Approved {
            issues.push(Issue::block(codes::NOT_APPROVED, "Tài sản chưa được duyệt").id(id));
        }
    }
    issues
}

// ---------------------------------------------------------------------------------------------
// Manifest, liên kết v5, bản vá, gói
// ---------------------------------------------------------------------------------------------

/// Kiểm riêng manifest: phiên bản schema, ID cảnh, ghim trùng hoặc mâu thuẫn, dấu duyệt.
pub fn validate_manifest(m: &HybridManifest) -> Vec<Issue> {
    let mut out = Out::new("hybrid/project.json");
    if m.schema_version != SCHEMA_VERSION {
        out.push(
            Issue::block(
                codes::SCHEMA_VERSION_UNSUPPORTED,
                format!("Manifest hybrid có schemaVersion {} chưa được hỗ trợ", m.schema_version),
            )
            .evidence(format!("found={} supported={SCHEMA_VERSION}", m.schema_version)),
        );
    }
    if m.link.project_id.trim().is_empty() {
        out.push(Issue::block(codes::EMPTY_ID, "Manifest chưa ghi projectId của dự án v5"));
    }
    out.ids("Cảnh hybrid", m.scenes.iter().map(|s| s.scene_id.as_str()));
    // ID cảnh, take và shot đi vào đường dẫn của thư mục công việc (`cache/hybrid/...`).
    for s in &m.scenes {
        let mut named = vec![("cảnh", s.scene_id.as_str()), ("take", s.take.id.as_str())];
        named.extend(s.shots.iter().map(|sh| ("shot", sh.id.as_str())));
        for (what, id) in named {
            if id.trim().is_empty() {
                continue;
            }
            if let Some(why) = crate::ids::path_segment_problem(id) {
                out.push(
                    Issue::block(
                        codes::BAD_ID,
                        format!("ID {what} '{id}' không dùng được làm tên thư mục: {why}"),
                    )
                    .ids([s.scene_id.as_str(), id]),
                );
            }
        }
    }
    let drafts: (&str, &[Pin]) = ("drafts", &m.drafts);
    for (group, pins) in m.library.groups().into_iter().chain([drafts]) {
        let mut seen: BTreeMap<(String, u32), &Pin> = BTreeMap::new();
        for p in pins {
            match seen.insert((p.id.clone(), p.version), p) {
                Some(old) if old.digest != p.digest => out.push(
                    Issue::block(
                        codes::PIN_CONFLICT,
                        "Một id@version được ghim với hai digest khác nhau",
                    )
                    .ids([group.to_string(), p.to_string()])
                    .evidence(format!("{} != {}", old.digest, p.digest)),
                ),
                Some(_) => out.push(
                    Issue::block(codes::DUPLICATE_ID, format!("Ghim trùng '{p}'"))
                        .ids([group.to_string(), p.to_string()]),
                ),
                None => {}
            }
        }
    }
    // Take và camera cũng là tài liệu có phiên bản: cùng id@version phải cùng nội dung ở mọi cảnh.
    let mut takes: BTreeMap<(String, u32), (&str, &Pin)> = BTreeMap::new();
    let mut cameras: BTreeMap<(String, u32), (String, Digest)> = BTreeMap::new();
    for s in &m.scenes {
        match takes.get(&(s.take.id.clone(), s.take.version)) {
            Some((first, old)) if old.digest != s.take.digest => out.push(
                Issue::block(
                    codes::PIN_CONFLICT,
                    "Hai cảnh ghim cùng take id@version với hai digest khác nhau",
                )
                .ids([s.scene_id.clone(), first.to_string(), s.take.to_string()])
                .evidence(format!("{} != {}", old.digest, s.take.digest)),
            ),
            Some(_) => {}
            None => {
                takes.insert((s.take.id.clone(), s.take.version), (&s.scene_id, &s.take));
            }
        }
        for shot in &s.shots {
            let cam = &shot.camera;
            let Ok(digest) = canon::digest_of(cam) else {
                continue;
            };
            let at = format!("{}/{}", s.scene_id, shot.id);
            match cameras.get(&(cam.id.clone(), cam.version)) {
                Some((first, old)) if *old != digest => out.push(
                    Issue::block(
                        codes::PIN_CONFLICT,
                        "Hai shot dùng cùng camera id@version nhưng nội dung khác nhau",
                    )
                    .ids([at, first.clone(), format!("{}@{}", cam.id, cam.version)]),
                ),
                Some(_) => {}
                None => {
                    cameras.insert((cam.id.clone(), cam.version), (at, digest));
                }
            }
        }
        out.range(&s.scene_id, &s.take_range, Some(m.link.fps), None);
        if s.approval == Approval::Approved {
            let stamped = s
                .approved_by
                .as_ref()
                .is_some_and(|a| !a.by.trim().is_empty() && !a.at.trim().is_empty());
            if !stamped {
                out.push(
                    Issue::block(
                        codes::APPROVAL_INCOMPLETE,
                        "Cảnh đã duyệt phải ghi người duyệt và thời điểm duyệt (approvedBy)",
                    )
                    .id(&s.scene_id),
                );
            }
            if s.v5_scene_digest.is_none() {
                out.push(
                    Issue::block(
                        codes::APPROVAL_INCOMPLETE,
                        "Cảnh đã duyệt phải ghi digest của cảnh v5 lúc duyệt (v5SceneDigest)",
                    )
                    .id(&s.scene_id),
                );
            }
        }
    }
    out.issues
}

/// So manifest với ảnh chụp `project.json` v5: projectId, fps, cảnh, độ dài cảnh, cảnh bị thay.
pub fn validate_link(m: &HybridManifest, v5: &V5Snapshot) -> Vec<Issue> {
    let mut out = Out::new("hybrid/project.json");
    if m.link.project_id != v5.project_id {
        out.push(
            Issue::block(
                codes::LINK_PROJECT_ID_MISMATCH,
                "Manifest hybrid thuộc dự án khác với project.json hiện tại",
            )
            .evidence(format!("hybrid='{}' v5='{}'", m.link.project_id, v5.project_id)),
        );
    }
    if m.link.title != v5.title {
        out.push(
            Issue::note(codes::LINK_TITLE_CHANGED, "Tiêu đề dự án v5 đã đổi từ lúc liên kết")
                .evidence(format!("hybrid='{}' v5='{}'", m.link.title, v5.title)),
        );
    }
    if m.link.fps.as_u32() != v5.fps {
        out.push(
            Issue::block(
                codes::LINK_FPS_MISMATCH,
                "fps của dự án v5 khác fps của manifest hybrid",
            )
            .evidence(format!("hybrid={} v5={}", m.link.fps.as_u32(), v5.fps)),
        );
    }
    for s in &m.scenes {
        let found: Vec<_> = v5.scenes.iter().filter(|x| x.id == s.scene_id).collect();
        let scene = match found[..] {
            [] => {
                out.push(
                    Issue::block(
                        codes::LINK_SCENE_MISSING,
                        "Cảnh hybrid trỏ tới cảnh v5 không còn tồn tại",
                    )
                    .id(&s.scene_id),
                );
                continue;
            }
            [one] => one,
            _ => {
                out.push(
                    Issue::block(
                        codes::LINK_SCENE_AMBIGUOUS,
                        "Nhiều cảnh v5 có cùng sceneId; không xác định được cảnh cần gắn",
                    )
                    .id(&s.scene_id)
                    .evidence(format!("count={}", found.len())),
                );
                continue;
            }
        };
        let exact = scene.duration_seconds * TICKS_PER_SECOND as f64;
        let ticks = seconds_to_tick(scene.duration_seconds).ok();
        let on_tick = ticks.is_some_and(|t| (exact - t.0 as f64).abs() <= 1e-6);
        // `takeRange` hỏng (đảo hoặc vượt miền tick) đã được `validate_manifest` báo; ở đây chỉ
        // cần không tính độ dài trên nó.
        let usable = s.take_range.is_valid() && s.take_range.in_domain();
        if !usable || !on_tick || ticks.map(|t| t.0) != Some(s.take_range.len()) {
            let mut issue = Issue::block(
                codes::LINK_DURATION_MISMATCH,
                "Độ dài cảnh v5 khác độ dài đoạn take của cảnh hybrid",
            )
            .id(&s.scene_id);
            issue = if usable {
                issue.range(s.take_range).evidence(format!(
                    "v5={}s ({} tick) hybrid={} tick",
                    scene.duration_seconds,
                    exact,
                    s.take_range.len()
                ))
            } else {
                issue.evidence(format!(
                    "v5={}s; takeRange không hợp lệ: start={} end={}",
                    scene.duration_seconds, s.take_range.start, s.take_range.end
                ))
            };
            out.push(issue);
        }
        if s.v5_scene_digest.as_ref().is_some_and(|d| *d != scene.digest) {
            out.push(
                Issue::review(
                    codes::LINK_SCENE_CHANGED,
                    "Cảnh v5 đã bị thay đổi sau khi cảnh hybrid được duyệt",
                )
                .id(&s.scene_id)
                .evidence(format!("v5={}", scene.digest)),
            );
        }
    }
    out.issues
}

/// Phép đổi `op` có chạm đích khóa `target` không.
fn lock_hit(op: &PatchOp, patch: &Patch, target: &LockTarget) -> bool {
    match (op, target) {
        (PatchOp::OffsetPropArc { prop, .. }, LockTarget::PropTransform { prop: p }) => prop == p,
        (PatchOp::OffsetRootArc { actor, .. }, LockTarget::ActorRoot { actor: a }) => actor == a,
        (
            PatchOp::SetContactRange { contact, .. } | PatchOp::SetContactOffset { contact, .. },
            LockTarget::Contact { contact: c },
        ) => contact == c,
        (PatchOp::ReplaceDrawing { to, from, .. }, LockTarget::Drawing { drawing }) => {
            *drawing == to.id || *drawing == from.id
        }
        (
            PatchOp::ReplaceDrawing { owner, region, .. },
            LockTarget::Region {
                owner: o,
                region: r,
            },
        ) => owner == o && region == r,
        (PatchOp::ReorderLayers { shot, .. }, LockTarget::Shot { shot: s }) => shot == s,
        (_, LockTarget::Other { name }) => {
            patch.targets.iter().any(|t| t == name) || op.touched_ids().contains(&name.as_str())
        }
        (_, LockTarget::Audio) => patch.targets.iter().any(|t| t == "audio"),
        _ => false,
    }
}

/// Ngữ cảnh của cổng áp bản vá: các tài liệu hiện hành mà phép đổi có thể sửa.
#[derive(Debug, Clone, Copy)]
pub struct PatchContext<'a> {
    pub take: &'a Take,
    /// Cảnh chứa shot bị sửa; bắt buộc cho `reorder_layers`.
    pub scene: Option<&'a HybridScene>,
    /// Thư viện; bắt buộc cho `replace_drawing`.
    pub library: Option<&'a Library>,
}

/// Cổng áp bản vá cho phép đổi trên take, với `current` là digest hiện hành của take.
/// Phép đổi sửa cảnh hoặc tranh cần ngữ cảnh đầy đủ: dùng [`validate_patch_in`].
pub fn validate_patch(patch: &Patch, take: &Take, current: &Digest) -> Vec<Issue> {
    let ctx = PatchContext {
        take,
        scene: None,
        library: None,
    };
    patch_gate(patch, &ctx, Some(current))
}

/// Cổng áp bản vá với ngữ cảnh đầy đủ. `baseHash` được so với digest hiện hành của đúng tài liệu
/// mà phép đổi sửa ([`PatchOp::base`]): take, đối tượng cảnh trong manifest, hoặc tranh `from`.
/// Phạm vi phụ thuộc thực tế (các khung đổi theo sau khi giải lại) do [`crate::patch::preview_patch`]
/// đo; cổng này chỉ kiểm tĩnh.
pub fn validate_patch_in(patch: &Patch, ctx: &PatchContext) -> Vec<Issue> {
    patch_gate(patch, ctx, None)
}

fn patch_gate(patch: &Patch, ctx: &PatchContext, take_digest: Option<&Digest>) -> Vec<Issue> {
    let take = ctx.take;
    let mut out = Out::new(patch.id.clone());
    if out.non_finite(patch) {
        return out.issues;
    }
    let missing = |out: &mut Out, what: &str| {
        out.push(
            Issue::block(
                codes::PATCH_CONTEXT_MISSING,
                format!("Cổng bản vá thiếu {what} nên không so được baseHash; bản vá không áp được"),
            )
            .id("op"),
        );
    };
    let current: Option<Digest> = match (patch.op.base(), &patch.op) {
        (Some(PatchBase::Take), _) => take_digest
            .cloned()
            .or_else(|| canon::digest_of(take).ok()),
        (Some(PatchBase::Scene), _) => match ctx.scene {
            Some(scene) => canon::digest_of(scene).ok(),
            None => {
                missing(&mut out, "cảnh hybrid chứa shot bị sửa");
                None
            }
        },
        (Some(PatchBase::Drawing), PatchOp::ReplaceDrawing { from, .. }) => match ctx.library {
            Some(lib) => match lib.drawing(from) {
                Some(d) => canon::digest_of(d).ok(),
                None => {
                    out.bad_ref("op.from", "Tranh bị thay", from);
                    None
                }
            },
            None => {
                missing(&mut out, "thư viện tranh");
                None
            }
        },
        _ => {
            out.push(
                Issue::block(
                    codes::PATCH_NOT_APPLICABLE,
                    "Phép đổi chưa được engine mô hình hóa; chỉ lưu được đề xuất, không áp được",
                )
                .id("op"),
            );
            None
        }
    };
    match (&patch.base_hash, &current) {
        (None, _) => out.push(Issue::block(
            codes::PATCH_BASE_PENDING,
            "Bản vá chưa ghim baseHash nên không áp được",
        )),
        (Some(base), Some(current)) if base != current => out.push(
            Issue::block(codes::PATCH_STALE, "Bản vá dựa trên revision cũ của tài liệu bị sửa")
                .evidence(format!("base={base} current={current}")),
        ),
        _ => {}
    }
    if patch.take.as_ref().is_some_and(|t| *t != take.doc_ref()) {
        out.bad_ref("take", "Bản vá", patch.take.as_ref().map_or(String::new(), DocRef::to_string));
    }
    if patch.targets.is_empty() {
        out.push(Issue::block(codes::PATCH_NO_TARGET, "Bản vá phải nêu ít nhất một nút đích"));
    }
    if patch.tests.is_empty() {
        out.push(Issue::block(codes::BAD_VALUE, "Bản vá phải nêu ít nhất một phép kiểm"));
    }
    let fps = take.fps;
    let scope_ok = patch.range.in_domain()
        && patch.range.is_valid()
        && take.range.contains_range(&patch.range)
        && fps.is_on_frame(patch.range.start)
        && fps.is_on_frame(patch.range.end);
    if !scope_ok {
        out.push(
            Issue::block(
                codes::PATCH_SCOPE,
                "Phạm vi bản vá phải là khoảng hợp lệ trên biên khung và nằm trong take",
            )
            .evidence(format!("patch={} take={}", patch.range, take.range)),
        );
        return out.issues;
    }
    // Vùng thời gian mà phép đổi thực sự chạm; mặc định là cả phạm vi bản vá.
    let mut touched = vec![patch.range];
    match &patch.op {
        PatchOp::OffsetPropArc { prop, axis, .. } => {
            out.unit("op.axis", *axis);
            if take.prop(prop).is_none() {
                out.bad_ref("op", "Phép đổi", prop);
            }
        }
        PatchOp::OffsetRootArc { actor, axis, .. } => {
            out.unit("op.axis", *axis);
            if take.actor(actor).is_none() {
                out.bad_ref("op", "Phép đổi", actor);
            }
        }
        PatchOp::SetContactRange { contact, range } => {
            let usable = out.range("op.range", range, Some(fps), Some(&take.range));
            match take.contact(contact) {
                None => out.bad_ref("op", "Phép đổi", contact),
                Some(c) if usable && c.range.is_valid() => {
                    // Đổi khoảng tiếp xúc làm đổi các khung nằm giữa biên cũ và biên mới; cả hai
                    // đoạn đó phải nằm trong phạm vi bản vá.
                    let (old, new) = (c.range, *range);
                    touched = [(old.start, new.start), (old.end, new.end)]
                        .into_iter()
                        .map(|(a, b)| TickRange::new(a.min(b), a.max(b)))
                        .filter(TickRange::is_valid)
                        .collect();
                    for r in touched.iter().filter(|r| !patch.range.contains_range(r)) {
                        out.push(
                            Issue::block(
                                codes::PATCH_SCOPE,
                                "Đổi khoảng tiếp xúc làm đổi các khung nằm ngoài phạm vi bản vá",
                            )
                            .ids(["op.range".to_string(), contact.clone()])
                            .range(*r)
                            .frame(frame_of(fps, r.start))
                            .evidence(format!("cũ={old} mới={new} phạm vi={}", patch.range)),
                        );
                    }
                }
                Some(_) => {}
            }
        }
        PatchOp::SetContactOffset { contact, offset } => {
            if take.contact(contact).is_none() {
                out.bad_ref("op", "Phép đổi", contact);
            }
            out.transform("op.offset", offset);
        }
        PatchOp::ReplaceDrawing { owner, to, .. } => {
            if take.entity(owner).is_none() {
                out.bad_ref("op.owner", "Phép đổi", owner);
            }
            if ctx.library.is_some_and(|l| l.drawing(to).is_none()) {
                out.bad_ref("op.to", "Tranh thay thế", to);
            }
        }
        PatchOp::ReorderLayers {
            shot,
            front,
            behind,
        } => {
            for l in [front, behind] {
                if take.entity(&l.owner).is_none() {
                    out.bad_ref("op", "Lớp tranh", format!("{}/{}", l.owner, l.layer));
                }
            }
            match ctx.scene.map(|s| s.shots.iter().find(|x| x.id == *shot)) {
                Some(None) => out.bad_ref("op.shot", "Phép đổi", shot),
                Some(Some(s)) if s.range.intersect(&patch.range).is_none() => out.push(
                    Issue::block(
                        codes::PATCH_SCOPE,
                        "Phạm vi bản vá không chạm shot mà nó đổi thứ tự lớp",
                    )
                    .ids(["op.shot".to_string(), shot.clone()])
                    .evidence(format!("shot={} phạm vi={}", s.range, patch.range)),
                ),
                _ => {}
            }
        }
        PatchOp::Other { .. } => {}
    }
    for l in &take.locks {
        if !lock_hit(&patch.op, patch, &l.target) {
            continue;
        }
        let locked = l.range.unwrap_or(take.range);
        if let Some(r) = touched.iter().find_map(|t| t.intersect(&locked)) {
            out.push(
                Issue::block(codes::PATCH_LOCKED, "Phạm vi bản vá chạm khoảng đã khóa")
                    .id(&l.id)
                    .range(r)
                    .frame(frame_of(fps, r.start)),
            );
        }
    }
    // `protect` là lời cam kết của chính bản vá: phép đổi chạm mục đã cam kết giữ là tự mâu thuẫn.
    for (i, target) in patch.protect.iter().enumerate() {
        if lock_hit(&patch.op, patch, target) {
            out.push(
                Issue::block(
                    codes::PATCH_LOCKED,
                    "Phép đổi chạm vào thứ mà chính bản vá cam kết giữ nguyên (protect)",
                )
                .id(format!("protect[{i}]"))
                .range(patch.range)
                .frame(frame_of(fps, patch.range.start)),
            );
        }
    }
    out.issues
}

fn digest_matches<T: Serialize>(out: &mut Out, pin: &Pin, doc: &T) {
    match canon::digest_of(doc) {
        Ok(d) if d == pin.digest => {}
        Ok(d) => out.push(
            Issue::block(
                codes::DIGEST_MISMATCH,
                "Nội dung tài liệu không khớp digest đã ghim",
            )
            .id(pin.to_string())
            .evidence(format!("pinned={} actual={d}", pin.digest)),
        ),
        // Số không hữu hạn đã được báo bởi phép kiểm của chính tài liệu.
        Err(_) => {}
    }
}

/// Kiểm toàn bộ gói: manifest, mọi tài liệu đã ghim, từng cảnh và liên kết v5 (nếu có ảnh chụp).
/// Báo cáo liệt kê từng phép kiểm; các phép cần bộ giải, camera hoặc renderer được ghi `NOT_RUN`.
/// Cổng quyền theo mục đích không chạy ở đây: dùng [`validate_bundle_for`].
pub fn validate_bundle(bundle: &Bundle, v5: Option<&V5Snapshot>) -> ValidationReport {
    validate_bundle_for(bundle, v5, None)
}

/// Như [`validate_bundle`], thêm cổng quyền `RIGHTS_PURPOSE` cho mục đích `purpose` (ví dụ
/// `commercial_film` trước khi xuất phim): mọi tài sản phải `yes` cho mục đích đó và đã duyệt.
///
/// Lỗi của shot và nhịp kể mang `ids = ["hybrid/project.json", sceneId, ...]`; lỗi của take mang
/// `ids[0]` là `id@version` của take.
pub fn validate_bundle_for(
    bundle: &Bundle,
    v5: Option<&V5Snapshot>,
    purpose: Option<RightPurpose>,
) -> ValidationReport {
    use crate::issue::Severity;
    let m = &bundle.manifest;
    let lib = &bundle.library;
    let mut all = validate_manifest(m);
    let mut out = Out::new("hybrid/project.json");

    macro_rules! pinned {
        ($group:literal, $pins:expr, $docs:expr, $validate:expr) => {
            for pin in $pins {
                match $docs.iter().find(|d| d.id == pin.id && d.version == pin.version) {
                    Some(doc) => digest_matches(&mut out, pin, doc),
                    None => out.bad_ref($group, "Ghim", pin),
                }
            }
            for doc in $docs.iter() {
                all.extend($validate(doc));
            }
        };
    }
    let character = |d: &Character| validate_character(d, Some(lib));
    let prop = |d: &Prop| validate_prop(d, Some(lib));
    let drawing = |d: &Drawing| validate_drawing(d, Some(lib));
    pinned!("characters", &m.library.characters, lib.characters, character);
    pinned!("props", &m.library.props, lib.props, prop);
    pinned!("styles", &m.library.styles, lib.styles, validate_style);
    pinned!("drawings", &m.library.drawings, lib.drawings, drawing);
    pinned!("assets", &m.library.assets, lib.assets, validate_asset);
    let draft = |d: &DrawingDraft| validate_draft(d, Some(lib));
    pinned!("drafts", &m.drafts, bundle.drafts, draft);
    all.extend(validate_drawing_set(lib));

    // Lỗi của dữ liệu nằm trong manifest (shot, nhịp kể) mang đường dẫn tài liệu và ID cảnh.
    let in_scene = |scene: &str, issues: Vec<Issue>| -> Vec<Issue> {
        issues
            .into_iter()
            .map(|mut i| {
                match i.ids.first_mut() {
                    Some(doc) => *doc = "hybrid/project.json".to_string(),
                    None => i.ids.push("hybrid/project.json".to_string()),
                }
                i.ids.insert(1, scene.to_string());
                i
            })
            .collect()
    };
    let is_pinned = |pins: &[Pin], r: &DocRef| pins.iter().any(|p| p.matches(r));
    let mut checked_takes: BTreeSet<String> = BTreeSet::new();
    let mut unresolved: Vec<String> = Vec::new();
    let mut approval: Vec<Issue> = Vec::new();
    for s in &m.scenes {
        let Some(take) = bundle.take_by_pin(&s.take) else {
            out.bad_ref(&s.scene_id, "Cảnh hybrid", &s.take);
            continue;
        };
        // Một take dùng ở nhiều cảnh chỉ được kiểm và báo một lần.
        if checked_takes.insert(format!("{}#{}", s.take, s.take.digest)) {
            let before = out.issues.len();
            digest_matches(&mut out, &s.take, take);
            // Take chỉ được báo một lần; lỗi ghim nêu mọi cảnh đang dùng ghim đó.
            if let Some(issue) = out.issues.get_mut(before) {
                let users: Vec<&str> = m
                    .scenes
                    .iter()
                    .filter(|x| x.take == s.take)
                    .map(|x| x.scene_id.as_str())
                    .collect();
                issue.evidence.push(format!("scenes={}", users.join(", ")));
            }
            all.extend(validate_take(take, Some(lib)));
            for a in unresolved_limb_owners(take, Some(lib)) {
                unresolved.push(format!("{}/{a}", take.doc_ref()));
            }
            for a in &take.actors {
                if !is_pinned(&m.library.characters, &a.character) {
                    out.push(
                        Issue::block(
                            codes::UNPINNED_REFERENCE,
                            "Take dùng nhân vật chưa được ghim trong manifest",
                        )
                        .ids([s.scene_id.clone(), a.character.to_string()]),
                    );
                }
            }
            for p in &take.props {
                if !is_pinned(&m.library.props, &p.prop) {
                    out.push(
                        Issue::block(
                            codes::UNPINNED_REFERENCE,
                            "Take dùng đạo cụ chưa được ghim trong manifest",
                        )
                        .ids([s.scene_id.clone(), p.prop.to_string()]),
                    );
                }
            }
        }
        if take.fps != m.link.fps {
            out.push(
                Issue::block(codes::LINK_FPS_MISMATCH, "fps của take khác fps của manifest hybrid")
                    .ids([s.scene_id.clone(), take.doc_ref().to_string()])
                    .evidence(format!("take={} hybrid={}", take.fps.as_u32(), m.link.fps.as_u32())),
            );
        }
        // `takeRange` hỏng đã được `validate_manifest` báo; shot và nhịp kể không có khoảng chứa
        // hợp lệ để so nên không kiểm tiếp trên nó.
        let usable = s.take_range.is_valid() && s.take_range.in_domain();
        if usable {
            if !take.range.contains_range(&s.take_range) {
                out.push(
                    Issue::block(codes::RANGE_OUT_OF_TAKE, "Đoạn take của cảnh vượt ra ngoài take")
                        .id(&s.scene_id)
                        .range(s.take_range),
                );
            }
            all.extend(in_scene(
                &s.scene_id,
                validate_shots(&s.shots, s.take_range, Some(take)),
            ));
        }
        // Nhịp giữ hình của lớp nhân vật phải thuộc tập nhịp mà phong cách của nhân vật cho phép;
        // lệch là ngoại lệ phong cách, cần người duyệt.
        for shot in &s.shots {
            for (i, e) in shot.exposure.iter().enumerate() {
                let style = take
                    .actor(&e.owner)
                    .and_then(|a| lib.character(&a.character))
                    .and_then(|c| lib.style(&c.style))
                    .filter(|st| !st.exposure_frames.contains(&e.hold_frames));
                if let Some(st) = style {
                    out.push(
                        Issue::review(
                            codes::BAD_VALUE,
                            "Nhịp giữ hình của lớp không thuộc các nhịp mà phong cách cho phép",
                        )
                        .ids([
                            s.scene_id.clone(),
                            format!("{}.exposure[{i}]", shot.id),
                            st.doc_ref().to_string(),
                        ])
                        .evidence(format!(
                            "holdFrames={} exposureFrames={:?}",
                            e.hold_frames, st.exposure_frames
                        )),
                    );
                }
            }
        }
        all.extend(in_scene(
            &s.scene_id,
            validate_beats(&s.beats, Some(take), usable.then_some(s.take_range)),
        ));
        if s.approval == Approval::Approved {
            // Mọi tài liệu cảnh dùng: nhân vật, phong cách của nhân vật, đạo cụ và tranh của chúng.
            let mut draft: Vec<String> = Vec::new();
            let mut owners: Vec<DocRef> = Vec::new();
            for a in &take.actors {
                owners.push(a.character.clone());
                let Some(c) = lib.character(&a.character) else {
                    continue;
                };
                if c.approval != Approval::Approved {
                    draft.push(a.character.to_string());
                }
                if lib.style(&c.style).is_some_and(|s| s.approval != Approval::Approved) {
                    draft.push(c.style.to_string());
                }
            }
            for p in &take.props {
                owners.push(p.prop.clone());
                if lib.prop(&p.prop).is_some_and(|d| d.approval != Approval::Approved) {
                    draft.push(p.prop.to_string());
                }
            }
            for d in &lib.drawings {
                if owners.contains(&d.owner) && d.approval != Approval::Approved {
                    draft.push(d.doc_ref().to_string());
                }
            }
            draft.sort();
            draft.dedup();
            if !draft.is_empty() {
                approval.push(
                    Issue::block(
                        codes::APPROVAL_INCOMPLETE,
                        "Cảnh đã duyệt nhưng còn dùng tài liệu chưa duyệt",
                    )
                    .ids(["hybrid/project.json".to_string(), s.scene_id.clone()])
                    .evidence(draft.join(", ")),
                );
            }
        }
    }
    all.extend(out.issues);
    let link = v5.map(|v| validate_link(m, v));

    // Cảnh đã duyệt không được đi kèm lỗi chặn nào của gói.
    let approved: Vec<&HybridScene> = m
        .scenes
        .iter()
        .filter(|s| s.approval == Approval::Approved)
        .collect();
    let blocking = all
        .iter()
        .chain(link.iter().flatten())
        .filter(|i| i.severity == Severity::Block && i.code != codes::APPROVAL_INCOMPLETE)
        .count();
    if blocking > 0 {
        for s in &approved {
            approval.push(
                Issue::block(
                    codes::APPROVAL_INCOMPLETE,
                    "Cảnh mang trạng thái đã duyệt nhưng gói còn lỗi chặn",
                )
                .ids(["hybrid/project.json".to_string(), s.scene_id.clone()])
                .evidence(format!("blocking={blocking}")),
            );
        }
    }
    all.extend(approval);

    let mut by_check: BTreeMap<&'static str, Vec<Issue>> = BTreeMap::new();
    for i in all {
        by_check.entry(check_for(&i)).or_default().push(i);
    }
    let scope = format!(
        "{} cảnh, {} take, {} nhân vật, {} đạo cụ, {} tranh, {} phong cách, {} tài sản",
        m.scenes.len(),
        checked_takes.len(),
        lib.characters.len(),
        lib.props.len(),
        lib.drawings.len(),
        lib.styles.len(),
        lib.assets.len()
    );
    // Phép kiểm không có đối tượng nào để kiểm không được báo là đã đạt.
    let no_subject = |name: &str| -> Option<String> {
        let none = |what: &str| Some(format!("Không có {what} nào để kiểm"));
        match name {
            checks::CONTACTS | checks::PROP_DRIVERS | checks::LOCKS if checked_takes.is_empty() => {
                none("take")
            }
            checks::LOCKS if !unresolved.is_empty() => Some(format!(
                "Chưa phân giải được chi của diễn viên (thiếu nhân vật hoặc chưa khai báo limbs) \
                 nên xung đột IK–tiếp xúc chưa được kiểm: {}",
                unresolved.join(", ")
            )),
            checks::SHOTS if m.scenes.iter().all(|s| s.shots.is_empty()) => none("shot"),
            checks::SKELETON if lib.characters.is_empty() => none("nhân vật"),
            checks::VIEW_SET if lib.characters.is_empty() && lib.props.is_empty() => {
                none("nhân vật hay đạo cụ")
            }
            checks::DRAWING_DATA if lib.drawings.is_empty() && bundle.drafts.is_empty() => {
                none("tranh hay bản nháp")
            }
            checks::RIGHTS_DATA if lib.assets.is_empty() => none("tài sản nguồn"),
            checks::STORY_STATE if m.scenes.iter().all(|s| s.beats.is_empty()) => none("nhịp kể"),
            _ => None,
        }
    };
    let mut report = ValidationReport::default();
    for name in checks::STATIC {
        let issues = by_check.remove(name).unwrap_or_default();
        let need_drawing = *name == checks::VIEW_SET
            && !issues.iter().any(|i| i.severity == Severity::Block)
            && issues
                .iter()
                .any(|i| i.code == codes::VIEW_MISSING || i.code == codes::VIEW_INCOMPLETE);
        match no_subject(name).filter(|_| issues.is_empty()) {
            Some(reason) => report.not_run(name, reason),
            None if need_drawing => {
                report.record_as(name, CheckStatus::NeedDrawing, scope.clone(), issues)
            }
            None => report.record(name, scope.clone(), issues),
        }
        if *name == checks::VALUES {
            // Liên kết v5 đứng ngay sau các phép kiểm giá trị trong báo cáo.
            match &link {
                Some(issues) => report.record(
                    checks::V5_LINK,
                    format!("So với project.json v5: {} cảnh hybrid", m.scenes.len()),
                    issues.clone(),
                ),
                None => report.not_run(
                    checks::V5_LINK,
                    "Chưa có ảnh chụp project.json v5 để so projectId, fps và độ dài cảnh",
                ),
            }
        }
    }
    let approval = by_check.remove(checks::APPROVAL).unwrap_or_default();
    if approved.is_empty() && approval.is_empty() {
        report.not_run(checks::APPROVAL, "Không có cảnh nào ở trạng thái approved");
    } else {
        report.record(
            checks::APPROVAL,
            format!("{} cảnh ở trạng thái approved", approved.len()),
            approval,
        );
    }
    let mut purpose_issues = by_check.remove(checks::RIGHTS_PURPOSE).unwrap_or_default();
    match purpose {
        Some(p) => {
            purpose_issues.extend(check_rights(&lib.assets, p));
            report.record(
                checks::RIGHTS_PURPOSE,
                format!("Mục đích {}: {} tài sản", p.as_str(), lib.assets.len()),
                purpose_issues,
            );
        }
        None if purpose_issues.is_empty() => report.not_run(
            checks::RIGHTS_PURPOSE,
            "Chưa nêu mục đích sử dụng (xuất phim, gửi dịch vụ ngoài...) nên cổng quyền chưa chạy; \
             RIGHTS_DATA chỉ kiểm dữ liệu quyền, không cấp phép",
        ),
        None => report.record(checks::RIGHTS_PURPOSE, scope.clone(), purpose_issues),
    }
    // Mã thuộc phép kiểm khác (kho đối tượng, cổng bản vá...) giữ đúng tên phép kiểm của nó.
    for (name, issues) in by_check {
        report.record(name, scope.clone(), issues);
    }
    report.mark_deferred(checks::DEFERRED);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::world::{build_world, DiagramMap, LabWorld};
    use crate::model::{
        Contact, ContactMode, ContactTolerance, HybridScene, IkTarget, Interp, LayerOrderRule,
        LayerRef, LibraryPins, Lock, PropDriverSpan, Rights, StateFact, SupportSpan, TargetKey,
        TransformKey, V5Link, V5SceneInfo,
    };

    fn world() -> LabWorld {
        build_world(&crate::fixture::transfer(), &DiagramMap::declared()).unwrap()
    }

    fn codes_of(issues: &[Issue]) -> Vec<&str> {
        let mut v: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
        v.sort();
        v.dedup();
        v
    }

    fn take_codes(w: &LabWorld, edit: impl FnOnce(&mut Take)) -> Vec<Issue> {
        let mut take = w.take.clone();
        edit(&mut take);
        validate_take(&take, Some(&w.library()))
    }

    fn frames(a: i64, b: i64) -> TickRange {
        TickRange::from_frames(Fps::F24, a, b)
    }

    fn pin<T: Serialize>(id: &str, doc: &T) -> Pin {
        Pin {
            id: id.to_string(),
            version: 1,
            digest: canon::digest_of(doc).unwrap(),
        }
    }

    fn bundle(w: &LabWorld) -> Bundle {
        let mut manifest = HybridManifest::new(V5Link {
            project_id: "phim_1".into(),
            title: "Trao hộp".into(),
            fps: Fps::F24,
        });
        manifest.library = LibraryPins {
            characters: w.characters.iter().map(|c| pin(&c.id, c)).collect(),
            props: vec![pin(&w.prop.id, &w.prop)],
            styles: vec![pin(&w.style.id, &w.style)],
            ..LibraryPins::default()
        };
        manifest.scenes.push(HybridScene {
            scene_id: "scene_handoff".into(),
            take: pin(&w.take.id, &w.take),
            take_range: w.take.range,
            shots: w.shots(),
            beats: vec![],
            approval: Approval::Draft,
            v5_scene_digest: None,
            approved_by: None,
        });
        Bundle {
            manifest,
            takes: vec![w.take.clone()],
            library: w.library(),
            drafts: vec![],
        }
    }

    fn snapshot() -> V5Snapshot {
        V5Snapshot {
            project_id: "phim_1".into(),
            title: "Trao hộp".into(),
            fps: 24,
            scenes: vec![V5SceneInfo {
                id: "scene_handoff".into(),
                duration_seconds: 4.0,
                digest: canon::digest_bytes(b"scene"),
            }],
        }
    }

    #[test]
    fn every_code_maps_to_a_check() {
        for code in [
            codes::NON_FINITE_NUMBER,
            codes::DUPLICATE_ID,
            codes::BAD_REFERENCE,
            codes::BAD_RANGE,
            codes::QUAT_NOT_UNIT,
            codes::BAD_VALUE,
            codes::LINK_FPS_MISMATCH,
            codes::CONTACT_OVERLAP,
            codes::PROP_DRIVER_GAP,
            codes::LOCK_CONFLICT,
            codes::SHOT_OVERLAP,
            codes::SIDE_MISMATCH,
            codes::VIEW_MISSING,
            codes::MESH_WEIGHTS,
            codes::RIGHTS_UNKNOWN,
            codes::BEAT_STATE_MISMATCH,
        ] {
            assert_ne!(check_of(code), checks::OTHER, "{code}");
        }
        assert_eq!(check_of("SOMETHING_NEW"), checks::OTHER);
    }

    #[test]
    fn non_finite_numbers_stop_validation_with_path() {
        let w = world();
        let got = take_codes(&w, |t| t.contacts[0].tolerance.position = f64::NAN);
        assert_eq!(codes_of(&got), vec!["NON_FINITE_NUMBER"]);
        assert_eq!(got[0].evidence, vec!["contacts[0].tolerance.position"]);
        assert_eq!(got[0].ids, vec!["transfer@1"]);
        let got = take_codes(&w, |t| t.actors[0].root[0].transform.translation.x = f64::INFINITY);
        assert_eq!(got[0].evidence, vec!["actors[0].root[0].transform.translation[0]"]);
    }

    #[test]
    fn bad_and_inverted_ranges() {
        let w = world();
        let got = take_codes(&w, |t| t.contacts[0].range = frames(48, 36));
        assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
        assert_eq!(got[0].ids, vec!["transfer@1", "grip.A"]);
        let got = take_codes(&w, |t| t.contacts[0].range = frames(10, 10));
        assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
        let got = take_codes(&w, |t| t.contacts[1].range = frames(36, 97));
        assert_eq!(codes_of(&got), vec!["RANGE_OUT_OF_TAKE"]);
        let got = take_codes(&w, |t| t.contacts[0].range.end = Tick(95_999));
        assert_eq!(codes_of(&got), vec!["TICK_OFF_FRAME"]);
        let got = take_codes(&w, |t| t.range = frames(96, 0));
        assert_eq!(codes_of(&got), vec!["BAD_RANGE"]);
        let got = take_codes(&w, |t| t.events[0].tick = Tick(999_999));
        assert_eq!(codes_of(&got), vec!["RANGE_OUT_OF_TAKE", "TICK_OFF_FRAME"]);
    }

    #[test]
    fn duplicate_and_empty_ids() {
        let w = world();
        // Sự kiện của fixture vẫn nhắc `grip.B` nên đổi ID còn để lại một tham chiếu treo.
        let got = take_codes(&w, |t| t.contacts[1].id = "grip.A".into());
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE", "DUPLICATE_ID"]);
        let dup = got.iter().find(|i| i.code == "DUPLICATE_ID").unwrap();
        assert_eq!(dup.ids, vec!["transfer@1", "grip.A"]);
        // Diễn viên và đạo cụ chung một không gian ID.
        let got = take_codes(&w, |t| t.props[0].id = "lan".into());
        assert!(codes_of(&got).contains(&"DUPLICATE_ID"));
        let got = take_codes(&w, |t| t.locks[0].id = " ".into());
        assert_eq!(codes_of(&got), vec!["EMPTY_ID"]);
    }

    #[test]
    fn bad_references() {
        let w = world();
        let got = take_codes(&w, |t| t.contacts[0].source.socket = "grip.L".into());
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        assert_eq!(got[0].evidence, vec!["lan.grip.L"]);
        let got = take_codes(&w, |t| t.contacts[0].target.owner = "crate".into());
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        let got = take_codes(&w, |t| t.actors[0].character.version = 2);
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        assert_eq!(got[0].evidence, vec!["lan@2"]);
        let got = take_codes(&w, |t| {
            t.locks[0].target = LockTarget::Contact {
                contact: "none".into(),
            }
        });
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        let got = take_codes(&w, |t| {
            t.actors[1].ik_targets[0].chain = crate::model::LimbChain::LegLeft
        });
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        // Không có thư viện thì không kiểm được socket, nhưng chủ socket vẫn phải có trong take.
        let mut take = w.take.clone();
        take.contacts[0].source.socket = "grip.L".into();
        assert!(validate_take(&take, None).is_empty());
        take.contacts[0].source.owner = "ai".into();
        assert_eq!(codes_of(&validate_take(&take, None)), vec!["BAD_REFERENCE"]);
    }

    #[test]
    fn keys_quaternions_and_roots() {
        let w = world();
        let got = take_codes(&w, |t| {
            let k = t.actors[0].root[0].clone();
            t.actors[0].root.push(k);
        });
        assert_eq!(codes_of(&got), vec!["KEY_ORDER"]);
        let got = take_codes(&w, |t| t.actors[0].root.clear());
        assert_eq!(codes_of(&got), vec!["MISSING_ROOT"]);
        let got = take_codes(&w, |t| {
            t.actors[0].root[0].transform.rotation = Quat::new(0.0, 0.0, 0.5, 0.5)
        });
        assert_eq!(codes_of(&got), vec!["QUAT_NOT_UNIT"]);
        assert!(got[0].evidence[0].starts_with("norm=0.707"));
        let got = take_codes(&w, |t| t.actors[0].root[0].transform.scale = 0.0);
        assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
        let got = take_codes(&w, |t| t.actors[0].ik_targets[0].keys[0].tick = Tick(1));
        assert_eq!(codes_of(&got), vec!["TICK_OFF_FRAME"]);
        let got = take_codes(&w, |t| {
            t.actors[0].ik_targets[0].pole = Some(Vec3::new(0.0, 0.0, 2.0))
        });
        assert_eq!(codes_of(&got), vec!["BAD_VECTOR"]);
        let got = take_codes(&w, |t| {
            t.actors[0].poses.push(crate::model::PoseKey {
                tick: Tick(0),
                joints: [("elbow.Q".to_string(), Quat::IDENTITY)].into_iter().collect(),
                interp: Interp::Linear,
            })
        });
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    }

    #[test]
    fn overlapping_contacts_and_lock_conflicts() {
        let w = world();
        // Tay phải của Lan bị khóa vào hai socket trong [40,48).
        let got = take_codes(&w, |t| {
            let mut c = t.contacts[0].clone();
            c.id = "extra".into();
            c.target.socket = "right".into();
            c.range = frames(40, 60);
            t.contacts.push(c);
        });
        let overlap: Vec<_> = got.iter().filter(|i| i.code == "CONTACT_OVERLAP").collect();
        assert_eq!(overlap.len(), 1);
        assert_eq!(overlap[0].range.unwrap().to_frames(Fps::F24).unwrap(), (40, 48));
        assert_eq!(overlap[0].worst_frame, Some(40));
        assert_eq!(overlap[0].ids, vec!["transfer@1", "grip.A", "extra"]);
        // Tiếp xúc mới còn chồng với đích IK của cùng tay trong [48,60).
        let conflict: Vec<_> = got.iter().filter(|i| i.code == "LOCK_CONFLICT").collect();
        assert_eq!(conflict[0].range.unwrap().to_frames(Fps::F24).unwrap(), (48, 60));
        // Chạm thoáng được phép chồng.
        let got = take_codes(&w, |t| {
            let mut c = t.contacts[0].clone();
            c.id = "tap".into();
            c.mode = ContactMode::Touch;
            c.range = frames(40, 48);
            t.contacts.push(c);
        });
        assert!(got.is_empty(), "{got:#?}");
        // Hai khoảng nửa mở chạm đầu mút không tính là chồng.
        let got = take_codes(&w, |t| {
            let mut c = t.contacts[0].clone();
            c.id = "next".into();
            c.range = frames(48, 50);
            t.actors[0].ik_targets[0].range = frames(50, 96);
            t.contacts.push(c);
        });
        assert!(got.is_empty(), "{got:#?}");
        let got = take_codes(&w, |t| t.contacts[0].tolerance.position = 0.0);
        assert_eq!(codes_of(&got), vec!["BAD_TOLERANCE"]);
        let got = take_codes(&w, |t| t.contacts[0].mode = ContactMode::Slide);
        assert_eq!(codes_of(&got), vec!["CONTACT_SLIDE_RULE"]);
    }

    #[test]
    fn prop_drivers_must_tile_the_take() {
        let w = world();
        let got = take_codes(&w, |t| t.props[0].drivers[0].range = frames(0, 60));
        assert_eq!(codes_of(&got), vec!["PROP_DRIVER_GAP"]);
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (60, 96));
        assert_eq!(got[0].worst_frame, Some(60));
        let got = take_codes(&w, |t| t.props[0].drivers.clear());
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (0, 96));
        let got = take_codes(&w, |t| {
            let mut d = t.props[0].drivers[0].clone();
            d.range = frames(30, 50);
            t.props[0].drivers.push(d);
        });
        assert_eq!(codes_of(&got), vec!["PROP_DRIVER_OVERLAP"]);
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (30, 50));
        // Tay dẫn cần tiếp xúc khóa phủ cả khoảng.
        let hand = |t: &mut Take, range: TickRange| {
            t.props[0].drivers[0].range = frames(0, range.to_frames(Fps::F24).unwrap().0);
            t.props[0].drivers.push(PropDriverSpan {
                range,
                driver: PropDriver::Hand {
                    socket: SocketRef::new("minh", "grip.L"),
                    grip: "right".into(),
                },
            });
        };
        let got = take_codes(&w, |t| hand(t, frames(48, 96)));
        assert!(got.is_empty(), "{got:#?}");
        let got = take_codes(&w, |t| hand(t, frames(30, 96)));
        assert_eq!(codes_of(&got), vec!["DRIVER_WITHOUT_CONTACT"]);
        let got = take_codes(&w, |t| {
            t.props[0].drivers[0].driver = PropDriver::Curve { keys: vec![] }
        });
        assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
        let got = take_codes(&w, |t| {
            t.props[0].drivers[0].driver = PropDriver::Surface {
                surface: SurfaceRef {
                    owner: None,
                    surface: "table".into(),
                },
                offset: Transform::IDENTITY,
            }
        });
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    }

    #[test]
    fn supports_and_ik_targets() {
        let w = world();
        let support = |id: &str, a: i64, b: i64| SupportSpan {
            id: id.into(),
            side: BodySide::Left,
            part: crate::model::FootPart::Heel,
            range: frames(a, b),
            surface: SurfaceRef {
                owner: None,
                surface: "floor".into(),
            },
            anchor: None,
            tolerance: 0.008,
        };
        // Rig phòng thí nghiệm chỉ có tay: chân trụ cần mốc bàn chân được khai báo.
        let got = take_codes(&w, |t| t.actors[0].supports = vec![support("s1", 0, 20)]);
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        assert_eq!(got[0].ids, vec!["transfer@1", "s1", "lan@1"]);
        assert_eq!(got[0].evidence, vec!["Left.Heel"]);
        let mut lib = w.library();
        lib.characters[0].sockets.push(crate::model::Socket {
            id: "heel.L".into(),
            parent: "root".into(),
            offset: Vec3::ZERO,
            rotation: Quat::IDENTITY,
        });
        lib.characters[0].feet.push(crate::model::FootSpec {
            side: BodySide::Left,
            heel: Some("heel.L".into()),
            sole: None,
            toe: None,
        });
        let take_codes = |_: &LabWorld, edit: &dyn Fn(&mut Take)| {
            let mut take = w.take.clone();
            edit(&mut take);
            validate_take(&take, Some(&lib))
        };
        let got = take_codes(&w, &|t| {
            t.actors[0].supports = vec![support("s1", 0, 20), support("s2", 20, 40)]
        });
        assert!(got.is_empty(), "{got:#?}");
        let got = take_codes(&w, &|t| {
            t.actors[0].supports = vec![support("s1", 0, 21), support("s2", 20, 40)]
        });
        assert_eq!(codes_of(&got), vec!["SUPPORT_OVERLAP"]);
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (20, 21));
        let got = take_codes(&w, &|t| {
            let mut s = support("s1", 0, 20);
            s.tolerance = -1.0;
            s.surface.surface = "ice".into();
            t.actors[0].supports = vec![s];
        });
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE", "BAD_TOLERANCE"]);
        let got = take_codes(&w, &|t| {
            t.actors[0].ik_targets.push(IkTarget {
                id: "bad".into(),
                chain: crate::model::LimbChain::ArmRight,
                range: frames(10, 20),
                space: TargetSpace::World,
                keys: vec![],
                pole: None,
                blend_in: Tick(-1),
                blend_out: Tick(0),
                priority: 0,
            })
        });
        assert_eq!(codes_of(&got), vec!["BAD_VALUE", "LOCK_CONFLICT"]);
    }

    #[test]
    fn character_checks() {
        let w = world();
        let lan = &w.characters[0];
        let edit = |f: &dyn Fn(&mut Character)| {
            let mut c = lan.clone();
            f(&mut c);
            let mut got = validate_character(&c, None);
            got.retain(|i| i.code != "VIEW_MISSING");
            got
        };
        assert!(edit(&|_| {}).is_empty());
        let got = edit(&|c| c.sockets[0].rotation = Quat::new(0.0, 0.0, 0.0, 1.1));
        assert_eq!(codes_of(&got), vec!["QUAT_NOT_UNIT"]);
        let got = edit(&|c| c.limbs[0].lengths[0] *= 1.006);
        assert_eq!(codes_of(&got), vec!["LIMB_LENGTH_MISMATCH"]);
        assert!(edit(&|c| c.limbs[0].lengths[0] *= 1.004).is_empty());
        let got = edit(&|c| c.limbs[0].joints.swap(0, 1));
        assert_eq!(codes_of(&got), vec!["LIMB_CHAIN"]);
        let got = edit(&|c| c.limbs[0].pole = Vec3::new(0.0, -1.0, -1.0));
        assert_eq!(codes_of(&got), vec!["BAD_VECTOR"]);
        let got = edit(&|c| c.limbs[0].flex_deg = [150.0, 5.0]);
        assert!(codes_of(&got).contains(&"BAD_RANGE"));
        let got = edit(&|c| c.bones[0].parent = Some("wrist.R".into()));
        assert!(codes_of(&got).contains(&"BONE_CYCLE"));
        let got = edit(&|c| c.bones[1].parent = None);
        assert!(codes_of(&got).contains(&"BONE_CYCLE"));
        // Sai bên: khớp phải nằm ở −X, hoặc chuỗi tay trái dùng khớp `.R`.
        let got = edit(&|c| c.bones[1].rest.translation.x = -0.18);
        assert_eq!(codes_of(&got), vec!["SIDE_MISMATCH"]);
        assert_eq!(got.len(), 3);
        let got = edit(&|c| c.limbs[0].chain = crate::model::LimbChain::ArmLeft);
        assert_eq!(codes_of(&got), vec!["SIDE_MISMATCH"]);
        let got = edit(&|c| c.height = 0.0);
        assert_eq!(codes_of(&got), vec!["BAD_VALUE"]);
        let got = edit(&|c| c.bones[2].id = "shoulder.R".into());
        assert!(codes_of(&got).contains(&"DUPLICATE_ID"));
        let got = edit(&|c| c.height = f64::NAN);
        assert_eq!(codes_of(&got), vec!["NON_FINITE_NUMBER"]);
    }

    fn view(id: &str) -> ViewSpec {
        ViewSpec {
            id: id.into(),
            space: crate::model::ViewSpace::Body,
            yaw_deg: [-15.0, 15.0],
            pitch_deg: [-10.0, 10.0],
            art: DocRef::new("lan.art", 1),
            approved: true,
            visible: vec!["face".into()],
            missing: vec![],
            mirror_of: None,
            hysteresis_deg: 5.0,
        }
    }

    #[test]
    fn view_set_checks() {
        let w = world();
        let mut c = w.characters[0].clone();
        assert_eq!(codes_of(&validate_character(&c, None)), vec!["VIEW_MISSING"]);
        c.views = vec![view("front")];
        assert!(validate_character(&c, None).is_empty());
        c.views[0].missing = vec!["hair.back".into()];
        c.views[0].approved = false;
        let got = validate_character(&c, None);
        assert_eq!(codes_of(&got), vec!["VIEW_INCOMPLETE", "VIEW_NOT_APPROVED"]);
        assert_eq!(got[0].evidence, vec!["hair.back"]);
        let mut flipped = view("side.L");
        flipped.mirror_of = Some("side.R".into());
        flipped.yaw_deg = [-105.0, -75.0];
        c.views = vec![view("side.R"), flipped];
        assert_eq!(codes_of(&validate_character(&c, None)), vec!["MIRROR_FORBIDDEN"]);
        c.mirror_policy = MirrorPolicy::Allow;
        assert!(validate_character(&c, None).is_empty());
        c.views[1].mirror_of = Some("nowhere".into());
        assert_eq!(codes_of(&validate_character(&c, None)), vec!["BAD_REFERENCE"]);
        c.views = vec![view("front"), view("front")];
        c.views[1].yaw_deg = [20.0, 10.0];
        assert_eq!(codes_of(&validate_character(&c, None)), vec!["BAD_RANGE", "DUPLICATE_ID"]);
        // Có thư viện thì tranh và phong cách phải tồn tại.
        c.views = vec![view("front")];
        let got = validate_character(&c, Some(&w.library()));
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        assert_eq!(got[0].evidence, vec!["lan.art@1"]);
        c.style = DocRef::new("muc-khac", 3);
        let got = validate_character(&c, Some(&w.library()));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].evidence, vec!["muc-khac@3"]);
        // Nhân vật chưa có bộ xương đọc được nhưng phải được nêu rõ, không báo đạt.
        c.bones.clear();
        c.limbs.clear();
        c.joint_limits.clear();
        let got = validate_character(&c, None);
        assert_eq!(codes_of(&got), vec!["SKELETON_MISSING"]);
        assert_eq!(got[0].severity, crate::issue::Severity::Review);
        let c = w.characters[0].clone();
        let mut c = Character { views: vec![view("front")], ..c };
        c.correctives.push(crate::model::Corrective {
            id: "sleeve.R.deep".into(),
            joint: "elbow.R".into(),
            angle_deg: [95.0, 135.0],
            view: "back".into(),
            art: DocRef::new("x", 1),
            approved: false,
        });
        let got = validate_character(&c, None);
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
    }

    #[test]
    fn prop_checks() {
        let w = world();
        let mut p = w.prop.clone();
        p.up = Vec3::Y;
        assert_eq!(codes_of(&validate_prop(&p, None)), vec!["BAD_VECTOR"]);
        let mut p = w.prop.clone();
        p.finger_zones[0].socket = "top".into();
        p.collision.half_extents.z = 0.0;
        p.sockets[1].id = "left".into();
        assert_eq!(
            codes_of(&validate_prop(&p, None)),
            vec!["BAD_REFERENCE", "BAD_VALUE", "DUPLICATE_ID"]
        );
    }

    fn drawing() -> Drawing {
        canon::from_str_strict(
            r#"{
            "id": "lan.sleeve", "version": 1,
            "owner": {"id": "lan", "version": 1}, "view": "front", "region": "arm.R",
            "asset": {"id": "lan.art", "version": 1}, "style": {"id": "ink", "version": 1},
            "canvas": {"width": 512, "height": 512}, "referenceHeightPx": 400,
            "layers": [{"id": "sleeve", "surface": "sleeve.R", "kind": "fill", "order": 1}],
            "strokes": [{"id": "outer", "layer": "sleeve", "role": "outer",
                "points": [{"position": [0, 0], "width": 4}, {"position": [10, 40], "width": 4}],
                "anchors": ["wrist.R"]}],
            "landmarks": [{"id": "wrist.R", "position": [10, 40], "bone": "wrist.R"}],
            "masks": [{"id": "m", "layer": "sleeve", "surface": "sleeve.R",
                "polygon": [[0, 0], [10, 0], [10, 40]]}],
            "mesh": {
                "vertices": [
                    {"rest": [0, 0], "uv": [0, 0], "region": "sleeve", "weights": [{"bone": "shoulder.R", "weight": 1}]},
                    {"rest": [10, 0], "uv": [1, 0], "region": "sleeve", "weights": [{"bone": "shoulder.R", "weight": 0.5}, {"bone": "elbow.R", "weight": 0.5}]},
                    {"rest": [10, 40], "uv": [1, 1], "region": "sleeve", "weights": [{"bone": "elbow.R", "weight": 1}]},
                    {"rest": [0, 40], "uv": [0, 1], "region": "sleeve", "weights": [{"bone": "elbow.R", "weight": 1}]}
                ],
                "triangles": [[0, 1, 2], [0, 2, 3]]
            },
            "domain": {"yawDeg": [-15, 15], "pitchDeg": [-10, 10]},
            "mirrorPolicy": "forbid", "approval": "draft"
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn drawing_checks() {
        assert!(validate_drawing(&drawing(), None).is_empty());
        let mut d = drawing();
        d.mesh.as_mut().unwrap().vertices[1].weights[0].weight = 0.6;
        assert_eq!(codes_of(&validate_drawing(&d, None)), vec!["MESH_WEIGHTS"]);
        let mut d = drawing();
        d.mesh.as_mut().unwrap().triangles[1] = [0, 3, 2];
        assert_eq!(codes_of(&validate_drawing(&d, None)), vec!["MESH_DEGENERATE"]);
        let mut d = drawing();
        d.mesh.as_mut().unwrap().triangles.push([0, 1, 9]);
        d.mesh.as_mut().unwrap().triangles.push([0, 0, 1]);
        assert_eq!(
            codes_of(&validate_drawing(&d, None)),
            vec!["MESH_DEGENERATE", "MESH_INDEX"]
        );
        let mut d = drawing();
        d.strokes[0].layer = "skin".into();
        d.strokes[0].anchors = vec!["elbow.R".into()];
        d.strokes[0].points[0].width = 0.0;
        d.masks[0].polygon.truncate(2);
        assert_eq!(codes_of(&validate_drawing(&d, None)), vec!["BAD_REFERENCE", "BAD_VALUE"]);
        let mut d = drawing();
        d.exceptions.push(crate::model::CheckException {
            id: "ex1".into(),
            check: "INK_CONTINUITY".into(),
            region: "cheek".into(),
            range: None,
            reason: "Nét hở có chủ đích".into(),
            approver: String::new(),
        });
        assert_eq!(codes_of(&validate_drawing(&d, None)), vec!["EXCEPTION_INCOMPLETE"]);
        d.exceptions[0].approver = "Người duyệt".into();
        assert!(validate_drawing(&d, None).is_empty());
        // Có thư viện: chủ sở hữu và phong cách có, nhưng thiếu góc tranh và tài sản nguồn.
        let got = validate_drawing(&d, Some(&world().library()));
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        assert_eq!(got.len(), 2);
        d.owner = DocRef::new("khong-ai", 1);
        d.style = DocRef::new("khong-co", 1);
        assert_eq!(validate_drawing(&d, Some(&world().library())).len(), 3);
    }

    fn asset() -> Asset {
        Asset {
            id: "lan.art".into(),
            version: 1,
            author: "Họa sĩ".into(),
            source: "incoming/lan.png".into(),
            sha256: None,
            license_evidence: String::new(),
            attribution: String::new(),
            acquired: None,
            rights: Rights {
                adapt: RightState::Yes,
                commercial_film: RightState::Unknown,
                redistribute_source: RightState::No,
                external_inference: RightState::Unknown,
                train: RightState::No,
            },
            approval: Approval::Draft,
            tags: vec![],
            rights_holder: None,
            license: None,
        }
    }

    #[test]
    fn asset_rights_and_style_checks() {
        let mut a = asset();
        let got = validate_asset(&a);
        assert_eq!(codes_of(&got), vec!["RIGHTS_UNKNOWN"]);
        assert_eq!(got[0].evidence, vec!["commercial_film, external_inference"]);
        a.approval = Approval::Approved;
        assert_eq!(
            codes_of(&validate_asset(&a)),
            vec!["ASSET_DIGEST_PENDING", "RIGHTS_EVIDENCE_MISSING", "RIGHTS_UNKNOWN"]
        );
        let list = [a.clone()];
        assert!(check_rights(&list, RightPurpose::Adapt).is_empty());
        assert_eq!(codes_of(&check_rights(&list, RightPurpose::Train)), vec!["RIGHTS_DENIED"]);
        assert_eq!(
            codes_of(&check_rights(&list, RightPurpose::CommercialFilm)),
            vec!["RIGHTS_UNKNOWN"]
        );
        let draft = [asset()];
        assert_eq!(codes_of(&check_rights(&draft, RightPurpose::Adapt)), vec!["NOT_APPROVED"]);

        let mut s: Style = canon::from_str_strict(
            r#"{"id":"ink","version":1,"referenceHeightPx":800,"widthPx":{"outer":[3,5],"inner":[1,3]},
                "exposureFrames":[1,2,3,6],"approval":"draft"}"#,
        )
        .unwrap();
        assert!(validate_style(&s).is_empty());
        s.width_px.outer = [5.0, 3.0];
        s.exposure_frames = vec![2, 2];
        s.tolerances.gap_w = 0.0;
        assert_eq!(codes_of(&validate_style(&s)), vec!["BAD_RANGE", "BAD_VALUE"]);
    }

    #[test]
    fn shot_checks() {
        let w = world();
        let scene = w.take.range;
        let check = |edit: &dyn Fn(&mut Vec<HybridShot>)| {
            let mut shots = w.shots();
            edit(&mut shots);
            validate_shots(&shots, scene, Some(&w.take))
        };
        assert!(check(&|_| {}).is_empty());
        let got = check(&|s| s[1].range = frames(39, 96));
        assert_eq!(codes_of(&got), vec!["SHOT_OVERLAP"]);
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (39, 40));
        // Luật thứ tự lớp [40,48) không còn nằm trong shot [44,96); shot vượt cảnh cũng bị chặn.
        let got = check(&|s| s[1].range = frames(44, 97));
        assert_eq!(codes_of(&got), vec!["RANGE_OUT_OF_TAKE", "SHOT_GAP"]);
        assert_eq!(got.iter().filter(|i| i.code == "RANGE_OUT_OF_TAKE").count(), 2);
        let got = check(&|s| {
            s[1].range = frames(44, 90);
            s[1].layer_order.clear();
        });
        assert_eq!(codes_of(&got), vec!["SHOT_GAP"]);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|i| i.severity == crate::issue::Severity::Review));
        let got = check(&|s| s[1].id = "s01".into());
        assert_eq!(codes_of(&got), vec!["DUPLICATE_ID"]);
        let got = check(&|s| {
            s[0].camera.projection = Projection::Perspective {
                fx: 0.0,
                fy: 1200.0,
                cx: 960.0,
                cy: 540.0,
                near: 0.1,
                far: 50.0,
            };
            s[1].camera.keys.clear();
            s[1].camera.image.width = 0;
        });
        assert_eq!(codes_of(&got), vec!["BAD_CAMERA"]);
        assert_eq!(got.len(), 3);
        let got = check(&|s| {
            s[0].camera.keys[0].transform.rotation = Quat::new(1.0, 1.0, 0.0, 0.0)
        });
        assert_eq!(codes_of(&got), vec!["QUAT_NOT_UNIT"]);
        let got = check(&|s| {
            s[0].look_at = Some(StagePoint::Entity { id: "ghost".into() });
            s[0].layer_order[0].front.owner = "ghost".into();
        });
        assert_eq!(codes_of(&got), vec!["BAD_REFERENCE"]);
        // Vòng thứ tự lớp: ngón trước hộp và hộp trước ngón trong cùng vùng, cùng lúc.
        let got = check(&|s| {
            let r = s[1].layer_order[0].clone();
            s[1].layer_order.push(LayerOrderRule {
                front: r.behind.clone(),
                behind: r.front.clone(),
                range: frames(44, 48),
                ..r
            });
        });
        assert_eq!(codes_of(&got), vec!["LAYER_ORDER_CYCLE"]);
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (44, 48));
        assert_eq!(got[0].worst_frame, Some(44));
        // Cùng hai lớp nhưng khác khoảng thì không phải vòng: thứ tự được phép đổi theo thời gian.
        let got = check(&|s| {
            let r = s[1].layer_order[0].clone();
            s[1].layer_order.push(LayerOrderRule {
                front: LayerRef { ..r.behind.clone() },
                behind: r.front.clone(),
                range: frames(48, 60),
                ..r
            });
        });
        assert!(got.is_empty(), "{got:#?}");
        let mut take = w.take.clone();
        take.locks.push(Lock {
            id: "cam".into(),
            target: LockTarget::Shot { shot: "s09".into() },
            range: None,
            reason: String::new(),
            approver: String::new(),
        });
        assert_eq!(
            codes_of(&validate_shots(&w.shots(), scene, Some(&take))),
            vec!["BAD_REFERENCE"]
        );
    }

    #[test]
    fn beat_state_must_chain() {
        let holds = |who: &str| StateFact::structured("giữ hộp", who, StateRelation::Holds, "box");
        let on = |what: &str| StateFact::structured("sách", "book", StateRelation::RestsOn, what);
        let beat = |id: &str, before: Vec<StateFact>, after: Vec<StateFact>| StoryBeat {
            id: id.into(),
            goal: String::new(),
            actors: vec![],
            range: None,
            events: vec![],
            before,
            after,
        };
        let ok = [
            beat("b1", vec![holds("lan")], vec![holds("minh"), on("table")]),
            beat("b2", vec![holds("minh"), StateFact::text("Sách trên bàn")], vec![]),
        ];
        assert!(validate_beats(&ok, None, None).is_empty());
        let bad = [
            beat("b1", vec![holds("lan")], vec![holds("minh"), on("table")]),
            beat("b2", vec![holds("lan"), on("floor")], vec![]),
        ];
        let got = validate_beats(&bad, None, None);
        assert_eq!(codes_of(&got), vec!["BEAT_STATE_MISMATCH"]);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].ids, vec!["beats", "b1", "b2", "box"]);
        let dup = [beat("b1", vec![], vec![]), beat("b1", vec![], vec![])];
        assert_eq!(codes_of(&validate_beats(&dup, None, None)), vec!["DUPLICATE_ID"]);
    }

    #[test]
    fn manifest_and_pins() {
        let w = world();
        let mut b = bundle(&w);
        assert!(validate_manifest(&b.manifest).is_empty());
        b.manifest.schema_version = 2;
        b.manifest.link.project_id.clear();
        let dup = b.manifest.scenes[0].clone();
        b.manifest.scenes.push(dup);
        let mut conflict = b.manifest.library.characters[0].clone();
        conflict.digest = canon::digest_bytes(b"khac");
        b.manifest.library.characters.push(conflict);
        let same = b.manifest.library.props[0].clone();
        b.manifest.library.props.push(same);
        assert_eq!(
            codes_of(&validate_manifest(&b.manifest)),
            vec!["DUPLICATE_ID", "EMPTY_ID", "PIN_CONFLICT", "SCHEMA_VERSION_UNSUPPORTED"]
        );
    }

    #[test]
    fn v5_link_checks() {
        let w = world();
        let b = bundle(&w);
        let ok = snapshot();
        assert!(validate_link(&b.manifest, &ok).is_empty());
        let mut v5 = snapshot();
        v5.project_id = "phim_khac".into();
        v5.title = "Tên mới".into();
        v5.fps = 30;
        let got = validate_link(&b.manifest, &v5);
        assert_eq!(
            codes_of(&got),
            vec!["LINK_FPS_MISMATCH", "LINK_PROJECT_ID_MISMATCH", "LINK_TITLE_CHANGED"]
        );
        assert_eq!(got.iter().filter(|i| i.severity == crate::issue::Severity::Block).count(), 2);
        let mut v5 = snapshot();
        v5.scenes[0].duration_seconds = 4.5;
        let got = validate_link(&b.manifest, &v5);
        assert_eq!(codes_of(&got), vec!["LINK_DURATION_MISMATCH"]);
        assert_eq!(got[0].ids, vec!["hybrid/project.json", "scene_handoff"]);
        // Độ dài không rơi đúng tick cũng bị từ chối, không làm tròn ngầm.
        let mut v5 = snapshot();
        v5.scenes[0].duration_seconds = 4.0 + 1e-7;
        assert_eq!(codes_of(&validate_link(&b.manifest, &v5)), vec!["LINK_DURATION_MISMATCH"]);
        let mut v5 = snapshot();
        v5.scenes[0].id = "khac".into();
        assert_eq!(codes_of(&validate_link(&b.manifest, &v5)), vec!["LINK_SCENE_MISSING"]);
        let mut v5 = snapshot();
        v5.scenes.push(v5.scenes[0].clone());
        assert_eq!(codes_of(&validate_link(&b.manifest, &v5)), vec!["LINK_SCENE_AMBIGUOUS"]);
        // Cảnh v5 bị thay sau khi duyệt.
        let mut b2 = bundle(&w);
        b2.manifest.scenes[0].v5_scene_digest = Some(canon::digest_bytes(b"scene"));
        assert!(validate_link(&b2.manifest, &ok).is_empty());
        b2.manifest.scenes[0].v5_scene_digest = Some(canon::digest_bytes(b"scene cu"));
        let got = validate_link(&b2.manifest, &ok);
        assert_eq!(codes_of(&got), vec!["LINK_SCENE_CHANGED"]);
        assert_eq!(got[0].severity, crate::issue::Severity::Review);
    }

    #[test]
    fn bundle_report_lists_every_check() {
        let w = world();
        let b = bundle(&w);
        let report = validate_bundle(&b, Some(&snapshot()));
        assert!(!report.has_blocking(), "{:#?}", report.issues);
        // Fixture chưa có tranh nên bộ góc cần tranh; mọi phép tĩnh khác đạt.
        assert_eq!(report.check(checks::VIEW_SET).unwrap().status, CheckStatus::NeedDrawing);
        assert_eq!(report.badge(), CheckStatus::NeedDrawing);
        // Phép kiểm không có đối tượng (chưa có tranh, tài sản, nhịp kể, cảnh đã duyệt, mục đích
        // sử dụng) là NOT_RUN kèm lý do, không phải đạt.
        let empty = [
            checks::DRAWING_DATA,
            checks::RIGHTS_DATA,
            checks::STORY_STATE,
            checks::APPROVAL,
            checks::RIGHTS_PURPOSE,
        ];
        for name in checks::STATIC.iter().filter(|n| **n != checks::VIEW_SET) {
            let record = report.check(name).unwrap();
            if empty.contains(name) {
                assert_eq!(record.status, CheckStatus::NotRun, "{name}");
                assert!(record.detail.starts_with("Không có"), "{name}: {}", record.detail);
            } else {
                assert_eq!(record.status, CheckStatus::Validated, "{name}");
            }
        }
        assert_eq!(report.check(checks::V5_LINK).unwrap().status, CheckStatus::Validated);
        let not_run = report.not_run_checks();
        assert_eq!(not_run.len(), checks::DEFERRED.len() + empty.len());
        assert!(not_run.contains(&"IK_REACH") && not_run.contains(&"INK_CONTINUITY"));
        assert!(not_run.contains(&"NON_PENETRATION") && not_run.contains(&"TRAVEL_DIRECTION"));
        assert_eq!(report.checks.len(), checks::STATIC.len() + 3 + checks::DEFERRED.len());
        // Mỗi phép kiểm xuất hiện đúng một lần và mỗi lỗi biết phép kiểm sinh ra nó.
        let mut names: Vec<&str> = report.checks.iter().map(|c| c.name.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), report.checks.len());
        assert!(report.issues.iter().all(|i| !i.check.is_empty()));
        assert_eq!(report.summary().badge, CheckStatus::NeedDrawing);
        // Không có ảnh chụp v5 thì phép kiểm liên kết là NOT_RUN chứ không phải đạt.
        let report = validate_bundle(&b, None);
        assert_eq!(report.check(checks::V5_LINK).unwrap().status, CheckStatus::NotRun);
        assert!(report.check(checks::V5_LINK).unwrap().detail.contains("project.json"));
    }

    #[test]
    fn bundle_catches_broken_pins_and_references() {
        let w = world();
        let mut b = bundle(&w);
        // Sửa take sau khi ghim: digest lệch.
        b.takes[0].note = "đã sửa tay".into();
        let report = validate_bundle(&b, None);
        assert!(report.has_code("DIGEST_MISMATCH"));
        assert_eq!(report.check(checks::REFERENCES).unwrap().status, CheckStatus::Failed);
        assert_eq!(report.badge(), CheckStatus::Failed);
        // Bỏ ghim nhân vật: take dùng tài liệu chưa ghim.
        let mut b = bundle(&w);
        b.manifest.library.characters.pop();
        let report = validate_bundle(&b, None);
        let unpinned: Vec<_> = report
            .issues
            .iter()
            .filter(|i| i.code == "UNPINNED_REFERENCE")
            .collect();
        assert_eq!(unpinned.len(), 1, "{unpinned:#?}");
        assert_eq!(unpinned[0].ids, vec!["hybrid/project.json", "scene_handoff", "minh@1"]);
        // Ghim mà không có tài liệu, cảnh trỏ tới take không có.
        let mut b = bundle(&w);
        b.library.props.clear();
        b.takes.clear();
        let report = validate_bundle(&b, None);
        assert_eq!(report.issues.iter().filter(|i| i.code == "BAD_REFERENCE").count(), 2);
        // fps của take khác manifest; đoạn cảnh vượt take.
        let mut b = bundle(&w);
        b.manifest.link.fps = Fps::F30;
        b.manifest.scenes[0].take_range = TickRange::new(Tick(0), Tick(240_000));
        let report = validate_bundle(&b, None);
        assert!(report.has_code("LINK_FPS_MISMATCH") && report.has_code("RANGE_OUT_OF_TAKE"));
        // Lỗi trong take nổi lên đúng phép kiểm.
        let mut b = bundle(&w);
        b.takes[0].contacts.push(Contact {
            id: "extra".into(),
            source: SocketRef::new("lan", "grip.R"),
            target: SocketRef::new("box", "right"),
            range: frames(40, 44),
            mode: ContactMode::LockPose,
            offset: Transform::IDENTITY,
            tolerance: ContactTolerance {
                position: 0.005,
                angle_deg: 5.0,
            },
            priority: 1,
            slide: None,
        });
        let report = validate_bundle(&b, None);
        // Tay phải của Lan bị khóa vào hai đích, và socket `right` của hộp dành cho tay trái.
        assert_eq!(report.check(checks::CONTACTS).unwrap().status, CheckStatus::Failed);
        assert_eq!(report.check(checks::CONTACTS).unwrap().issue_count, 2);
        assert!(report.has_code("CONTACT_OVERLAP") && report.has_code("GRIP_SIDE_MISMATCH"));
    }

    #[test]
    fn patch_gate() {
        let w = world();
        let base = canon::digest_of(&w.take).unwrap();
        let fix = crate::fixture::fix();
        let mut p = crate::fixture::world::fix_to_patch(&fix, &w, Some(base.clone()));
        assert!(validate_patch(&p, &w.take, &base).is_empty());
        p.range = frames(12, 100);
        assert_eq!(codes_of(&validate_patch(&p, &w.take, &base)), vec!["PATCH_SCOPE"]);
        p.range = TickRange::new(Tick(24_001), Tick(72_000));
        assert_eq!(codes_of(&validate_patch(&p, &w.take, &base)), vec!["PATCH_SCOPE"]);
        p.range = frames(12, 36);
        p.targets.clear();
        p.tests.clear();
        p.op = PatchOp::OffsetPropArc {
            prop: "crate".into(),
            axis: Vec3::new(0.0, 0.0, 3.0),
            delta: 0.01,
        };
        assert_eq!(
            codes_of(&validate_patch(&p, &w.take, &base)),
            vec!["BAD_REFERENCE", "BAD_VALUE", "BAD_VECTOR", "PATCH_NO_TARGET"]
        );
        // Khóa tiếp xúc cả take: mọi bản vá đổi tiếp xúc đó đều bị từ chối.
        let mut take = w.take.clone();
        take.locks.push(Lock {
            id: "keep.grip".into(),
            target: LockTarget::Contact {
                contact: "grip.B".into(),
            },
            range: None,
            reason: "Đã duyệt".into(),
            approver: String::new(),
        });
        let base2 = canon::digest_of(&take).unwrap();
        let mut p = crate::fixture::world::fix_to_patch(&fix, &w, Some(base2.clone()));
        p.op = PatchOp::SetContactRange {
            contact: "grip.B".into(),
            range: frames(40, 96),
        };
        // Đổi [36, 96) thành [40, 96) chạm các khung 36..40: nằm ngoài phạm vi 13..35 của bản vá.
        let got = validate_patch(&p, &take, &base2);
        assert_eq!(codes_of(&got), vec!["PATCH_LOCKED", "PATCH_SCOPE"]);
        let scope = got.iter().find(|i| i.code == "PATCH_SCOPE").unwrap();
        assert_eq!(scope.range.unwrap().to_frames(Fps::F24).unwrap(), (36, 40));
        p.range = frames(36, 48);
        let got = validate_patch(&p, &take, &base2);
        assert_eq!(codes_of(&got), vec!["PATCH_LOCKED"]);
        assert_eq!(got[0].ids, vec!["transfer.fix", "keep.grip"]);
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (36, 40));
        p.take = Some(DocRef::new("khac", 9));
        assert!(codes_of(&validate_patch(&p, &take, &base2)).contains(&"BAD_REFERENCE"));
    }

    #[test]
    fn target_key_type_is_reexported_for_solvers() {
        // Giữ cho các kiểu khóa dùng được từ ngoài module model.
        let k = TargetKey {
            tick: Tick(0),
            position: Vec3::ZERO,
            rotation: None,
            interp: Interp::Linear,
        };
        let t = TransformKey {
            tick: Tick(0),
            transform: Transform::IDENTITY,
            interp: Interp::Hold,
        };
        assert_eq!(k.tick, t.tick);
    }
}
