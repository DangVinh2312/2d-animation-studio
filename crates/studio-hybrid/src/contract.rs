//! Bộ chuyển cho hợp đồng JSON của bộ khởi động (`contracts/*.schema.json`).
//!
//! Hợp đồng dùng snake_case, khoảng theo khung và tham chiếu dạng chuỗi `id@version`. Mỗi kiểu
//! `*Contract` ở đây đọc đúng hình dạng đó với `deny_unknown_fields` và mọi trường bắt buộc, rồi
//! chuyển sang kiểu runtime (camelCase, tick, tham chiếu có cấu trúc). Kiểu runtime là nguồn chân
//! lý; hợp đồng chỉ là mẫu trao đổi. `transfer` và `fix` nằm ở [`crate::fixture::lab`].
//!
//! Hợp đồng `take` là bản lập kế hoạch, chưa có hình học: kết quả chuyển là [`TakePlan`] với take
//! nháp (chưa có root, chưa có đường vật) để bộ kiểm chỉ ra đúng phần còn thiếu.
use crate::clock::{Fps, TickRange};
use crate::ids::{Digest, DocRef, SocketRef};
use crate::issue::{codes, CheckStatus, Issue, Severity};
use crate::math::{Quat, Transform, Vec3};
use crate::model::{
    ActorTrack, AgentCheck, AgentResult, AgentStatus, Approval, Asset, AxisSide, Character,
    Contact, ContactMode, ContactTolerance, Corrective, DrawingRequest, IssueTicket, Lock,
    LockTarget, MirrorPolicy, Patch, PatchOp, PatchStatus, PropTrack, RightState, Rights, Socket,
    Stage, StateFact, StoryBeat, StrokeWidths, Style, Take, ViewSpace, ViewSpec,
};
use serde::{Deserialize, Serialize};

/// Dung sai góc mặc định (độ) khi hợp đồng chỉ cho dung sai vị trí.
pub const DEFAULT_CONTACT_ANGLE_DEG: f64 = 5.0;

/// Gom lỗi khi chuyển một hợp đồng.
struct Conv {
    doc: String,
    issues: Vec<Issue>,
}

impl Conv {
    fn new(doc: &str) -> Self {
        Conv {
            doc: doc.to_string(),
            issues: Vec::new(),
        }
    }

    fn push(&mut self, issue: Issue) {
        let mut issue = issue;
        issue.ids.insert(0, self.doc.clone());
        self.issues.push(issue);
    }

    fn doc_ref(&mut self, field: &str, s: &str) -> DocRef {
        DocRef::parse(s).unwrap_or_else(|| {
            self.push(
                Issue::block(
                    codes::BAD_REFERENCE,
                    format!("'{field}' phải có dạng id@version"),
                )
                .id(field)
                .evidence(s),
            );
            DocRef::new(s, 0)
        })
    }

    fn member(&mut self, field: &str, s: &str) -> (DocRef, String) {
        DocRef::parse_member(s).unwrap_or_else(|| {
            self.push(
                Issue::block(
                    codes::BAD_REFERENCE,
                    format!("'{field}' phải có dạng id@version.thành_phần"),
                )
                .id(field)
                .evidence(s),
            );
            (DocRef::new(s, 0), String::new())
        })
    }

    fn span(&mut self, field: &str, fps: Fps, span: [i64; 2]) -> TickRange {
        if span[0] < 0 || span[0] >= span[1] {
            self.push(
                Issue::block(codes::BAD_RANGE, "Khoảng khung cần 0 ≤ đầu < cuối")
                    .id(field)
                    .evidence(format!("[{}, {})", span[0], span[1])),
            );
        }
        // Số khung lớn tới mức tràn tick (JSON hỏng) được báo, không quấn vòng và không panic.
        TickRange::try_from_frames(fps, span[0], span[1]).unwrap_or_else(|e| {
            self.push(
                Issue::block(codes::BAD_RANGE, "Khoảng khung vượt miền tick hợp lệ ±2^53")
                    .id(field)
                    .evidence(format!("[{}, {}): {e}", span[0], span[1])),
            );
            TickRange::new(crate::clock::Tick(0), crate::clock::Tick(0))
        })
    }

    fn digest(&mut self, field: &str, s: &str) -> Option<Digest> {
        if s == "PENDING" {
            return None;
        }
        let d = Digest::parse(s);
        if d.is_none() {
            self.push(
                Issue::block(
                    codes::BAD_DIGEST,
                    "Digest phải là 64 ký tự hex thường hoặc PENDING",
                )
                .id(field)
                .evidence(s),
            );
        }
        d
    }

    fn non_empty<T>(&mut self, field: &str, list: &[T]) {
        if list.is_empty() {
            self.push(
                Issue::block(codes::BAD_VALUE, format!("'{field}' phải có ít nhất một phần tử"))
                    .id(field),
            );
        }
    }

    fn finish<T>(self, value: T) -> Result<T, Vec<Issue>> {
        if self.issues.is_empty() {
            Ok(value)
        } else {
            Err(self.issues)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// take
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactContract {
    pub actor_socket: String,
    pub target_socket: String,
    pub span: [i64; 2],
    pub lock_position: bool,
    pub lock_rotation: bool,
    pub tolerance_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShotContract {
    pub id: String,
    pub camera: String,
    pub span: [i64; 2],
    pub axis_side: i64,
}

/// Hợp đồng `take`: kế hoạch thế giới, khoảng theo khung, fps là `[tử, mẫu]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakeContract {
    pub id: String,
    pub units: String,
    pub fps: [u32; 2],
    pub time_unit: String,
    pub span: [i64; 2],
    pub actors: Vec<String>,
    pub props: Vec<String>,
    pub driver: String,
    pub goal: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub contacts: Vec<ContactContract>,
    pub shots: Vec<ShotContract>,
    pub locks: Vec<String>,
}

/// Đích khóa từ chuỗi của hợp đồng, GIỮ phần thuộc tính:
/// - `audio` → khóa âm thanh;
/// - `<đạo cụ>@v.<đường dẫn động>` (`world_curve`, `transform`, hoặc đúng chuỗi `driver`) → biến
///   đổi của đạo cụ; thuộc tính khác của đạo cụ → vùng `(đạo cụ, thuộc tính)`;
/// - `<diễn viên>@v.root` → root, `.pose` → pose, thuộc tính khác (ví dụ `face`) → vùng;
/// - còn lại → tên tự do.
fn lock_target(s: &str, props: &[DocRef], actors: &[DocRef], driver: &str) -> LockTarget {
    if s == "audio" {
        return LockTarget::Audio;
    }
    match DocRef::parse_member(s) {
        Some((r, member)) if props.contains(&r) => {
            if s == driver || member == "world_curve" || member == "transform" {
                LockTarget::PropTransform { prop: r.id }
            } else {
                LockTarget::Region {
                    owner: r.id,
                    region: member,
                }
            }
        }
        Some((r, member)) if actors.contains(&r) => match member.as_str() {
            "root" => LockTarget::ActorRoot { actor: r.id },
            "pose" => LockTarget::ActorPose { actor: r.id },
            _ => LockTarget::Region {
                owner: r.id,
                region: member,
            },
        },
        _ => LockTarget::Other {
            name: s.to_string(),
        },
    }
}

/// Shot trong kế hoạch: camera mới chỉ là tham chiếu, chưa có nội tham hay vị trí.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotPlan {
    pub id: String,
    pub camera: DocRef,
    pub range: TickRange,
    pub axis_side: AxisSide,
}

/// Kết quả chuyển hợp đồng `take`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakePlan {
    pub beat: StoryBeat,
    /// Take nháp: có diễn viên, đạo cụ, tiếp xúc và khóa; chưa có root và nguồn điều khiển vật.
    pub take: Take,
    pub shots: Vec<ShotPlan>,
    /// Đạo cụ làm nguồn chuyển động và tên đường của nó, ví dụ (`box`, `world_curve`).
    pub driver: (String, String),
}

impl TakeContract {
    pub fn to_plan(&self) -> Result<TakePlan, Vec<Issue>> {
        let mut cv = Conv::new(&self.id);
        if self.units != "m_Zup_xyzw" {
            cv.push(
                Issue::block(codes::UNIT_MISMATCH, "Hợp đồng take phải dùng đơn vị m_Zup_xyzw")
                    .id("units")
                    .evidence(self.units.clone()),
            );
        }
        if self.time_unit != "frame" {
            cv.push(
                Issue::block(codes::UNIT_MISMATCH, "Hợp đồng take phải tính thời gian theo khung")
                    .id("time_unit")
                    .evidence(self.time_unit.clone()),
            );
        }
        let fps = match Fps::from_ratio(self.fps[0], self.fps[1]) {
            Ok(f) => f,
            Err(e) => {
                cv.push(
                    Issue::block(e.code(), e.to_string())
                        .id("fps")
                        .evidence(format!("{}/{}", self.fps[0], self.fps[1])),
                );
                return Err(cv.issues);
            }
        };
        let id = cv.doc_ref("id", &self.id);
        let range = cv.span("span", fps, self.span);
        cv.non_empty("actors", &self.actors);
        let actors: Vec<DocRef> = self.actors.iter().map(|a| cv.doc_ref("actors", a)).collect();
        let props: Vec<DocRef> = self.props.iter().map(|p| cv.doc_ref("props", p)).collect();
        let known = |r: &DocRef| actors.contains(r) || props.contains(r);

        let (driver_ref, driver_member) = cv.member("driver", &self.driver);
        if !props.contains(&driver_ref) {
            cv.push(
                Issue::block(codes::BAD_REFERENCE, "Nguồn chuyển động phải là một đạo cụ của take")
                    .id("driver")
                    .evidence(self.driver.clone()),
            );
        }

        let mut contacts = Vec::new();
        for (i, c) in self.contacts.iter().enumerate() {
            let field = format!("contacts[{i}]");
            let (src, src_socket) = cv.member(&field, &c.actor_socket);
            let (dst, dst_socket) = cv.member(&field, &c.target_socket);
            if !actors.contains(&src) || !known(&dst) {
                cv.push(
                    Issue::block(
                        codes::BAD_REFERENCE,
                        "Tiếp xúc trỏ tới diễn viên hoặc đạo cụ không có trong take",
                    )
                    .id(field.clone())
                    .evidence(format!("{} -> {}", c.actor_socket, c.target_socket)),
                );
            }
            let mode = match (c.lock_position, c.lock_rotation) {
                (true, true) => ContactMode::LockPose,
                (true, false) => ContactMode::LockPosition,
                (false, false) => ContactMode::Touch,
                (false, true) => {
                    cv.push(
                        Issue::block(
                            codes::BAD_VALUE,
                            "Không hỗ trợ khóa hướng mà không khóa vị trí",
                        )
                        .id(field.clone()),
                    );
                    ContactMode::Touch
                }
            };
            contacts.push(Contact {
                id: format!("contact.{i}"),
                source: SocketRef::new(src.id, src_socket),
                target: SocketRef::new(dst.id, dst_socket),
                range: cv.span(&field, fps, c.span),
                mode,
                offset: Transform::IDENTITY,
                tolerance: ContactTolerance {
                    position: c.tolerance_m,
                    angle_deg: DEFAULT_CONTACT_ANGLE_DEG,
                },
                priority: 0,
                slide: None,
            });
        }

        let mut shots = Vec::new();
        for (i, s) in self.shots.iter().enumerate() {
            let field = format!("shots[{i}]");
            let axis_side = AxisSide::from_sign(s.axis_side).unwrap_or_else(|| {
                cv.push(
                    Issue::block(codes::BAD_VALUE, "axis_side phải là -1, 0 hoặc 1")
                        .id(field.clone()),
                );
                AxisSide::OnAxis
            });
            shots.push(ShotPlan {
                id: s.id.clone(),
                camera: cv.doc_ref(&field, &s.camera),
                range: cv.span(&field, fps, s.span),
                axis_side,
            });
        }

        let locks = self
            .locks
            .iter()
            .enumerate()
            .map(|(i, l)| {
                Lock {
                    id: format!("lock.{i}"),
                    target: lock_target(l, &props, &actors, &self.driver),
                    range: None,
                    reason: l.clone(),
                    approver: String::new(),
                }
            })
            .collect();

        let take = Take {
            id: id.id.clone(),
            version: id.version,
            fps,
            range,
            stage: Stage::default(),
            actors: actors
                .iter()
                .map(|a| ActorTrack {
                    id: a.id.clone(),
                    character: a.clone(),
                    root: Vec::new(),
                    poses: Vec::new(),
                    ik_targets: Vec::new(),
                    supports: Vec::new(),
                    gaze: Vec::new(),
                    travel: Vec::new(),
                })
                .collect(),
            props: props
                .iter()
                .map(|p| PropTrack {
                    id: p.id.clone(),
                    prop: p.clone(),
                    drivers: Vec::new(),
                    hinges: Vec::new(),
                })
                .collect(),
            contacts,
            events: Vec::new(),
            locks,
            note: String::new(),
        };
        let beat = StoryBeat {
            id: format!("{}.beat", id.id),
            goal: self.goal.clone(),
            actors: actors.iter().map(|a| a.id.clone()).collect(),
            range: Some(range),
            events: Vec::new(),
            before: self.before.iter().map(StateFact::text).collect(),
            after: self.after.iter().map(StateFact::text).collect(),
        };
        cv.finish(TakePlan {
            beat,
            take,
            shots,
            driver: (driver_ref.id, driver_member),
        })
    }
}

// ---------------------------------------------------------------------------------------------
// character, style, asset
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewContract {
    pub id: String,
    pub yaw_deg: [f64; 2],
    pub pitch_deg: [f64; 2],
    pub art: String,
    pub approved: bool,
    pub visible: Vec<String>,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SocketContract {
    pub id: String,
    pub parent: String,
    pub offset_m: [f64; 3],
    pub rotation_xyzw: [f64; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectiveContract {
    pub id: String,
    pub joint: String,
    pub angle_deg: [f64; 2],
    pub view: String,
    pub art: String,
    pub approved: bool,
}

/// Hợp đồng `character`: chưa có bộ xương, chỉ có chiều cao, góc tranh, socket và hình bù.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterContract {
    pub id: String,
    pub rig: String,
    pub height_m: f64,
    pub style: String,
    pub identity: Vec<String>,
    pub mirror: MirrorPolicy,
    pub views: Vec<ViewContract>,
    pub sockets: Vec<SocketContract>,
    pub correctives: Vec<CorrectiveContract>,
}

impl CharacterContract {
    pub fn to_character(&self) -> Result<Character, Vec<Issue>> {
        let mut cv = Conv::new(&self.id);
        let id = cv.doc_ref("id", &self.id);
        cv.non_empty("views", &self.views);
        let views = self
            .views
            .iter()
            .map(|v| ViewSpec {
                id: v.id.clone(),
                space: ViewSpace::Body,
                yaw_deg: v.yaw_deg,
                pitch_deg: v.pitch_deg,
                art: cv.doc_ref("views.art", &v.art),
                approved: v.approved,
                visible: v.visible.clone(),
                missing: v.missing.clone(),
                mirror_of: None,
                hysteresis_deg: 0.0,
            })
            .collect();
        let correctives = self
            .correctives
            .iter()
            .map(|c| Corrective {
                id: c.id.clone(),
                joint: c.joint.clone(),
                angle_deg: c.angle_deg,
                view: c.view.clone(),
                art: cv.doc_ref("correctives.art", &c.art),
                approved: c.approved,
            })
            .collect();
        let character = Character {
            id: id.id,
            version: id.version,
            skeleton_version: self.rig.clone(),
            height: self.height_m,
            style: cv.doc_ref("style", &self.style),
            identity: self.identity.clone(),
            mirror_policy: self.mirror,
            handedness: None,
            bones: Vec::new(),
            limbs: Vec::new(),
            joint_limits: Vec::new(),
            sockets: self
                .sockets
                .iter()
                .map(|s| Socket {
                    id: s.id.clone(),
                    parent: s.parent.clone(),
                    offset: Vec3::new(s.offset_m[0], s.offset_m[1], s.offset_m[2]),
                    rotation: Quat::new(
                        s.rotation_xyzw[0],
                        s.rotation_xyzw[1],
                        s.rotation_xyzw[2],
                        s.rotation_xyzw[3],
                    ),
                })
                .collect(),
            feet: Vec::new(),
            hip_adjust: None,
            view_frames: Vec::new(),
            eyes: None,
            views,
            correctives,
            approval: Approval::Draft,
        };
        cv.finish(character)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidthContract {
    pub outer: [f64; 2],
    pub inner: [f64; 2],
}

/// Hợp đồng `style`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleContract {
    pub id: String,
    pub reference_height_px: f64,
    pub width_px: WidthContract,
    pub open_allowed: Vec<String>,
    pub forbidden: Vec<String>,
    pub identity_exceptions: Vec<String>,
    pub exposure_frames: Vec<u32>,
    pub approval: Approval,
}

impl StyleContract {
    pub fn to_style(&self) -> Result<Style, Vec<Issue>> {
        let mut cv = Conv::new(&self.id);
        let id = cv.doc_ref("id", &self.id);
        if !matches!(self.approval, Approval::Draft | Approval::Approved) {
            cv.push(
                Issue::block(
                    codes::SCHEMA_MISMATCH,
                    "Hợp đồng style chỉ nhận approval là draft hoặc approved",
                )
                .id("approval"),
            );
        }
        cv.finish(Style {
            id: id.id,
            version: id.version,
            reference_height_px: self.reference_height_px,
            width_px: StrokeWidths {
                outer: self.width_px.outer,
                inner: self.width_px.inner,
            },
            open_allowed: self.open_allowed.clone(),
            forbidden: self.forbidden.clone(),
            identity_exceptions: self.identity_exceptions.clone(),
            exposure_frames: self.exposure_frames.clone(),
            tolerances: Default::default(),
            approval: self.approval,
            ink_color: None,
            inner_allowed: Vec::new(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RightsContract {
    pub adapt: RightState,
    pub commercial_film: RightState,
    pub redistribute_source: RightState,
    pub external_inference: RightState,
    pub train: RightState,
}

/// Hợp đồng `asset`. `sha256` là 64 ký tự hex hoặc `PENDING` khi còn nháp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetContract {
    pub id: String,
    pub version: u32,
    pub author: String,
    pub source: String,
    pub sha256: String,
    pub license_evidence: String,
    pub attribution: String,
    pub rights: RightsContract,
    pub approval: Approval,
    pub tags: Vec<String>,
}

impl AssetContract {
    pub fn to_asset(&self) -> Result<Asset, Vec<Issue>> {
        let mut cv = Conv::new(&self.id);
        if self.id.trim().is_empty() || self.id.contains('@') {
            cv.push(
                Issue::block(codes::EMPTY_ID, "ID tài sản không được rỗng hay chứa '@'").id("id"),
            );
        }
        let sha256 = cv.digest("sha256", &self.sha256);
        cv.finish(Asset {
            id: self.id.clone(),
            version: self.version,
            author: self.author.clone(),
            source: self.source.clone(),
            sha256,
            license_evidence: self.license_evidence.clone(),
            attribution: self.attribution.clone(),
            acquired: None,
            rights: Rights {
                adapt: self.rights.adapt,
                commercial_film: self.rights.commercial_film,
                redistribute_source: self.rights.redistribute_source,
                external_inference: self.rights.external_inference,
                train: self.rights.train,
            },
            approval: self.approval,
            tags: self.tags.clone(),
            rights_holder: None,
            license: None,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// issue, patch, drawing-request, agent-result
// ---------------------------------------------------------------------------------------------

/// Hợp đồng `issue`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueContract {
    pub id: String,
    pub take: String,
    pub span: [i64; 2],
    pub worst_frame: i64,
    pub severity: Severity,
    pub kind: String,
    pub target: String,
    pub observed: String,
    pub expected: String,
    pub evidence: Vec<String>,
    pub hypotheses: Vec<String>,
    pub next_check: String,
}

impl IssueContract {
    /// Khoảng khung của hợp đồng được đổi sang tick theo `fps` của take liên quan.
    pub fn to_ticket(&self, fps: Fps) -> Result<IssueTicket, Vec<Issue>> {
        let mut cv = Conv::new(&self.id);
        let take = cv.doc_ref("take", &self.take);
        let range = cv.span("span", fps, self.span);
        if !(self.span[0] <= self.worst_frame && self.worst_frame < self.span[1]) {
            cv.push(
                Issue::block(codes::BAD_RANGE, "Khung tệ nhất phải nằm trong khoảng của lỗi")
                    .id("worst_frame")
                    .frame(self.worst_frame),
            );
        }
        cv.finish(IssueTicket {
            id: self.id.clone(),
            take,
            range,
            worst_frame: self.worst_frame,
            severity: self.severity,
            kind: self.kind.clone(),
            target: self.target.clone(),
            observed: self.observed.clone(),
            expected: self.expected.clone(),
            evidence: self.evidence.clone(),
            hypotheses: self.hypotheses.clone(),
            next_check: self.next_check.clone(),
        })
    }
}

/// Hợp đồng `patch` ở mức sản xuất. Phép đổi là chuỗi tự do nên thành [`PatchOp::Other`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchContract {
    pub id: String,
    pub base_hash: String,
    pub issue: String,
    pub span: [i64; 2],
    pub targets: Vec<String>,
    pub protect: Vec<String>,
    pub operation: String,
    pub before: String,
    pub after: String,
    pub tests: Vec<String>,
    pub rollback: String,
    pub status: PatchStatus,
}

impl PatchContract {
    pub fn to_patch(&self, fps: Fps) -> Result<Patch, Vec<Issue>> {
        let mut cv = Conv::new(&self.id);
        let base_hash = cv.digest("base_hash", &self.base_hash);
        cv.non_empty("targets", &self.targets);
        cv.non_empty("tests", &self.tests);
        let range = cv.span("span", fps, self.span);
        cv.finish(Patch {
            id: self.id.clone(),
            base_hash,
            take: None,
            issue: Some(self.issue.clone()),
            range,
            targets: self.targets.clone(),
            protect: self
                .protect
                .iter()
                .map(|p| lock_target(p, &[], &[], ""))
                .collect(),
            op: PatchOp::Other {
                operation: self.operation.clone(),
                before: self.before.clone(),
                after: self.after.clone(),
            },
            evidence: Vec::new(),
            tests: self.tests.clone(),
            rollback: self.rollback.clone(),
            status: self.status,
            author: String::new(),
        })
    }
}

/// Hợp đồng `drawing-request`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingRequestContract {
    pub id: String,
    pub character: String,
    pub span: [i64; 2],
    pub view: String,
    pub anchors: Vec<String>,
    pub preserve: Vec<String>,
    pub layers: Vec<String>,
    pub unknowns: Vec<String>,
    pub acceptance: Vec<String>,
}

impl DrawingRequestContract {
    pub fn to_request(&self, fps: Fps) -> Result<DrawingRequest, Vec<Issue>> {
        let mut cv = Conv::new(&self.id);
        cv.non_empty("anchors", &self.anchors);
        cv.non_empty("layers", &self.layers);
        cv.non_empty("acceptance", &self.acceptance);
        let character = cv.doc_ref("character", &self.character);
        let range = cv.span("span", fps, self.span);
        cv.finish(DrawingRequest {
            id: self.id.clone(),
            character,
            range,
            view: self.view.clone(),
            domain: None,
            anchors: self.anchors.clone(),
            preserve: self.preserve.clone(),
            layers: self.layers.clone(),
            unknowns: self.unknowns.clone(),
            acceptance: self.acceptance.clone(),
            frames: Vec::new(),
            evidence: Vec::new(),
        })
    }

    /// Phiếu runtime → hợp đồng snake_case. Khoảng phải nằm trên biên khung (`BAD_RANGE`);
    /// `anchors`, `layers`, `acceptance` không được rỗng (`BAD_VALUE`). Miền góc, khung đại diện
    /// và bằng chứng không có chỗ trong hợp đồng: chúng đi trong `request.runtime.json`.
    pub fn from_request(
        r: &DrawingRequest,
        fps: Fps,
    ) -> Result<DrawingRequestContract, Vec<Issue>> {
        let mut cv = Conv::new(&r.id);
        cv.non_empty("anchors", &r.anchors);
        cv.non_empty("layers", &r.layers);
        cv.non_empty("acceptance", &r.acceptance);
        let span = match r.range.to_frames(fps) {
            Ok((a, b)) if a >= 0 && a < b => [a, b],
            Ok((a, b)) => {
                cv.push(
                    Issue::block(codes::BAD_RANGE, "Khoảng khung cần 0 ≤ đầu < cuối")
                        .id("span")
                        .evidence(format!("[{a}, {b})")),
                );
                [a, b]
            }
            Err(e) => {
                cv.push(
                    Issue::block(codes::BAD_RANGE, format!("Khoảng không nằm trên biên khung: {e}"))
                        .id("span")
                        .evidence(r.range.to_string()),
                );
                [0, 0]
            }
        };
        cv.finish(DrawingRequestContract {
            id: r.id.clone(),
            character: r.character.to_string(),
            span,
            view: r.view.clone(),
            anchors: r.anchors.clone(),
            preserve: r.preserve.clone(),
            layers: r.layers.clone(),
            unknowns: r.unknowns.clone(),
            acceptance: r.acceptance.clone(),
        })
    }
}

/// Trạng thái phép kiểm trong hợp đồng `agent-result`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContractCheckStatus {
    Pass,
    Fail,
    NotRun,
}

impl ContractCheckStatus {
    pub fn to_status(self) -> CheckStatus {
        match self {
            ContractCheckStatus::Pass => CheckStatus::Validated,
            ContractCheckStatus::Fail => CheckStatus::Failed,
            ContractCheckStatus::NotRun => CheckStatus::NotRun,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCheckContract {
    pub name: String,
    pub status: ContractCheckStatus,
    pub detail: String,
}

/// Hợp đồng `agent-result`: vỏ kết quả của 12 quy trình.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentResultContract {
    pub task: String,
    pub status: AgentStatus,
    pub sources: Vec<String>,
    pub evidence: Vec<String>,
    pub assumptions: Vec<String>,
    pub unknowns: Vec<String>,
    pub payload: serde_json::Map<String, serde_json::Value>,
    pub checks: Vec<AgentCheckContract>,
}

impl AgentResultContract {
    /// Chuyển sang kiểu runtime. Từ chối kết quả tự nhận `VALIDATED` khi chưa có phép kiểm nào đạt
    /// hoặc còn phép kiểm chưa chạy/không đạt.
    pub fn to_result(&self) -> Result<AgentResult, Vec<Issue>> {
        let mut cv = Conv::new(&self.task);
        let result = AgentResult {
            task: self.task.clone(),
            status: self.status,
            sources: self.sources.clone(),
            evidence: self.evidence.clone(),
            assumptions: self.assumptions.clone(),
            unknowns: self.unknowns.clone(),
            payload: self.payload.clone(),
            checks: self
                .checks
                .iter()
                .map(|c| AgentCheck {
                    name: c.name.clone(),
                    status: c.status.to_status(),
                    detail: c.detail.clone(),
                })
                .collect(),
        };
        if !result.validated_claim_is_supported() {
            cv.push(
                Issue::block(
                    codes::BAD_VALUE,
                    "Kết quả báo VALIDATED nhưng chưa có đủ phép kiểm đã chạy và đạt",
                )
                .id("status"),
            );
        }
        cv.finish(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::from_str_strict;
    use crate::validate;

    const TAKE: &str = include_str!("../fixtures/contracts/take.json");
    const CHARACTER: &str = include_str!("../fixtures/contracts/character.json");
    const STYLE: &str = include_str!("../fixtures/contracts/style.json");
    const ASSET: &str = include_str!("../fixtures/contracts/asset.json");
    const ISSUE: &str = include_str!("../fixtures/contracts/issue.json");
    const PATCH: &str = include_str!("../fixtures/contracts/patch.json");
    const DRAWING_REQUEST: &str = include_str!("../fixtures/contracts/drawing-request.json");
    const AGENT_RESULT: &str = include_str!("../fixtures/contracts/agent-result.json");

    fn codes_of(issues: &[Issue]) -> Vec<&str> {
        let mut v: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
        v.sort();
        v.dedup();
        v
    }

    fn frames(r: TickRange) -> (i64, i64) {
        r.to_frames(Fps::F24).unwrap()
    }

    #[test]
    fn take_example_becomes_a_plan() {
        let c: TakeContract = from_str_strict(TAKE).unwrap();
        let plan = c.to_plan().unwrap();
        let take = &plan.take;
        assert_eq!(take.doc_ref().to_string(), "handoff@1");
        assert_eq!(take.fps, Fps::F24);
        assert_eq!(frames(take.range), (0, 96));
        assert_eq!(take.actors[0].character, DocRef::new("lan", 1));
        assert_eq!(take.props[0].id, "box");
        assert_eq!(plan.driver, ("box".to_string(), "world_curve".to_string()));
        // Lan: tay phải → socket trái của hộp, [0,48). Minh: tay trái → socket phải, [36,96).
        let (a, b) = (&take.contacts[0], &take.contacts[1]);
        assert_eq!(a.source.to_string(), "lan.grip.R");
        assert_eq!(a.target.to_string(), "box.left");
        assert_eq!(b.source.to_string(), "minh.grip.L");
        assert_eq!(b.target.to_string(), "box.right");
        assert_eq!((frames(a.range), frames(b.range)), ((0, 48), (36, 96)));
        assert_eq!(frames(a.range.intersect(&b.range).unwrap()), (36, 48));
        assert_eq!(a.mode, ContactMode::LockPose);
        assert_eq!(a.tolerance.position, 0.005);
        assert_eq!(plan.shots.len(), 2);
        assert_eq!(plan.shots[1].camera, DocRef::new("close", 1));
        assert_eq!((frames(plan.shots[0].range), frames(plan.shots[1].range)), ((0, 40), (40, 96)));
        assert_eq!(plan.shots[0].axis_side, AxisSide::Positive);
        assert_eq!(take.locks[0].target, LockTarget::PropTransform { prop: "box".into() });
        assert_eq!(take.locks[1].target, LockTarget::Audio);
        assert_eq!(plan.beat.goal, "Minh nhận hộp khi tay đã rảnh");
        assert_eq!(plan.beat.before[0].text, "Lan giữ hộp");
        // Kế hoạch chưa có hình học: bộ kiểm chỉ đúng phần còn thiếu, không báo đạt.
        let issues = validate::validate_take(take, None);
        assert_eq!(codes_of(&issues), vec!["MISSING_ROOT", "PROP_DRIVER_GAP"]);
        let gap = issues.iter().find(|i| i.code == "PROP_DRIVER_GAP").unwrap();
        assert_eq!(frames(gap.range.unwrap()), (0, 96));
    }

    #[test]
    fn take_contract_rejects_wrong_units_and_references() {
        let base: TakeContract = from_str_strict(TAKE).unwrap();
        let mut c = base.clone();
        c.units = "cm_Yup".into();
        c.time_unit = "second".into();
        assert_eq!(codes_of(&c.to_plan().unwrap_err()), vec!["UNIT_MISMATCH"]);
        let mut c = base.clone();
        c.fps = [24000, 1001];
        assert_eq!(codes_of(&c.to_plan().unwrap_err()), vec!["FPS_UNSUPPORTED"]);
        let mut c = base.clone();
        c.contacts[0].actor_socket = "hoa@1.grip.R".into();
        c.contacts[1].span = [96, 36];
        c.shots[0].axis_side = 2;
        c.driver = "box".into();
        c.contacts[1].lock_position = false;
        let err = c.to_plan().unwrap_err();
        assert_eq!(codes_of(&err), vec!["BAD_RANGE", "BAD_REFERENCE", "BAD_VALUE"]);
        assert!(err.iter().all(|i| i.ids[0] == "handoff@1"));
        // Trường lạ và trường thiếu đều bị schema nghiêm từ chối.
        let extra = TAKE.replacen("\"units\"", "\"mood\": \"vui\", \"units\"", 1);
        assert_eq!(from_str_strict::<TakeContract>(&extra).unwrap_err().code, "SCHEMA_MISMATCH");
        let missing = TAKE.replacen("\"goal\"", "\"goal2\"", 1);
        assert!(from_str_strict::<TakeContract>(&missing).is_err());
    }

    #[test]
    fn character_example_loads_and_reports_missing_art() {
        let c: CharacterContract = from_str_strict(CHARACTER).unwrap();
        let ch = c.to_character().unwrap();
        assert_eq!(ch.doc_ref().to_string(), "lan@1");
        assert_eq!((ch.height, ch.skeleton_version.as_str()), (1.55, "biped@1"));
        assert_eq!(ch.mirror_policy, MirrorPolicy::Forbid);
        assert_eq!(ch.style, DocRef::new("ink", 1));
        assert_eq!(ch.views[0].art, DocRef::new("lan.art", 1));
        assert_eq!(ch.sockets[0].offset, Vec3::new(0.0, 0.06, 0.0));
        assert_eq!(ch.sockets[0].rotation, Quat::IDENTITY);
        assert_eq!(ch.correctives[0].angle_deg, [95.0, 135.0]);
        let issues = validate::validate_character(&ch, None);
        // Hợp đồng chưa có bộ xương và tranh còn thiếu vùng: cả hai đều được nêu, không lỗi chặn.
        assert_eq!(
            codes_of(&issues),
            vec!["SKELETON_MISSING", "VIEW_INCOMPLETE", "VIEW_NOT_APPROVED"]
        );
        assert!(issues.iter().all(|i| i.severity != Severity::Block));
        let incomplete = issues.iter().find(|i| i.code == "VIEW_INCOMPLETE").unwrap();
        assert_eq!(incomplete.evidence, vec!["hair.back, hand.right.grip"]);
        let mut bad = c.clone();
        bad.sockets[0].rotation_xyzw = [0.0, 0.0, 0.0, 2.0];
        bad.style = "ink".into();
        assert_eq!(codes_of(&bad.to_character().unwrap_err()), vec!["BAD_REFERENCE"]);
        bad.style = "ink@1".into();
        let ch = bad.to_character().unwrap();
        assert!(codes_of(&validate::validate_character(&ch, None)).contains(&"QUAT_NOT_UNIT"));
    }

    #[test]
    fn style_and_asset_examples_load() {
        let s: StyleContract = from_str_strict(STYLE).unwrap();
        let style = s.to_style().unwrap();
        assert_eq!(style.doc_ref().to_string(), "ink@1");
        assert_eq!(style.width_px.outer, [3.0, 5.0]);
        assert_eq!(style.exposure_frames, vec![1, 2, 3, 6]);
        assert_eq!(style.forbidden, vec!["joint_ring", "double_face"]);
        assert!(validate::validate_style(&style).is_empty());
        let mut bad = s.clone();
        bad.approval = Approval::Rejected;
        assert_eq!(codes_of(&bad.to_style().unwrap_err()), vec!["SCHEMA_MISMATCH"]);

        let a: AssetContract = from_str_strict(ASSET).unwrap();
        let asset = a.to_asset().unwrap();
        assert_eq!(asset.doc_ref().to_string(), "lan.art@1");
        assert!(asset.sha256.is_none());
        assert_eq!(asset.rights.train, RightState::Unknown);
        let issues = validate::validate_asset(&asset);
        assert_eq!(codes_of(&issues), vec!["RIGHTS_UNKNOWN"]);
        assert_eq!(
            issues[0].evidence,
            vec!["adapt, commercial_film, redistribute_source, external_inference, train"]
        );
        let mut bad = a.clone();
        bad.sha256 = "abc".into();
        assert_eq!(codes_of(&bad.to_asset().unwrap_err()), vec!["BAD_DIGEST"]);
        bad.sha256 = "0".repeat(64);
        assert!(bad.to_asset().unwrap().sha256.is_some());
    }

    #[test]
    fn issue_patch_and_drawing_request_examples_load() {
        let i: IssueContract = from_str_strict(ISSUE).unwrap();
        let ticket = i.to_ticket(Fps::F24).unwrap();
        assert_eq!(frames(ticket.range), (36, 48));
        assert_eq!((ticket.worst_frame, ticket.severity), (42, Severity::Review));
        assert_eq!(ticket.take, DocRef::new("handoff", 1));
        assert_eq!(ticket.to_issue().code, "VISIBILITY");
        let mut bad = i.clone();
        bad.worst_frame = 48;
        assert_eq!(codes_of(&bad.to_ticket(Fps::F24).unwrap_err()), vec!["BAD_RANGE"]);

        let p: PatchContract = from_str_strict(PATCH).unwrap();
        let patch = p.to_patch(Fps::F24).unwrap();
        assert!(patch.base_hash.is_none());
        assert_eq!(patch.status, PatchStatus::Proposed);
        assert_eq!(frames(patch.range), (36, 48));
        let other = |name: &str| LockTarget::Other {
            name: name.to_string(),
        };
        assert_eq!(
            patch.protect,
            vec![other("camera"), other("box"), LockTarget::Audio, other("outside_span")]
        );
        assert!(
            matches!(&patch.op, PatchOp::Other { operation, .. } if operation == "reorder_mask")
        );
        let mut bad = p.clone();
        bad.targets.clear();
        bad.base_hash = "TODO".into();
        assert_eq!(codes_of(&bad.to_patch(Fps::F24).unwrap_err()), vec!["BAD_DIGEST", "BAD_VALUE"]);

        let d: DrawingRequestContract = from_str_strict(DRAWING_REQUEST).unwrap();
        let req = d.to_request(Fps::F24).unwrap();
        assert_eq!(req.character, DocRef::new("lan", 1));
        assert_eq!(req.layers, vec!["palm.back", "fingers.front", "sleeve"]);
        assert_eq!(frames(req.range), (36, 48));
        // Ở 30 fps cùng khoảng khung cho tick khác; quy đổi chỉ xảy ra tại biên này.
        assert_eq!(d.to_request(Fps::F30).unwrap().range.start.0, 36 * 1600);
    }

    #[test]
    fn agent_result_example_keeps_not_run_checks() {
        let r: AgentResultContract = from_str_strict(AGENT_RESULT).unwrap();
        let result = r.to_result().unwrap();
        assert_eq!(result.status, AgentStatus::NeedDrawing);
        assert_eq!(result.checks[0].status, CheckStatus::NotRun);
        assert!(result.payload["visibility_graph"].is_null());
        assert_eq!(result.payload.len(), 4);
        // Tự nhận VALIDATED khi phép kiểm chưa chạy thì bị từ chối.
        let mut claim = r.clone();
        claim.status = AgentStatus::Validated;
        assert_eq!(codes_of(&claim.to_result().unwrap_err()), vec!["BAD_VALUE"]);
        claim.checks[0].status = ContractCheckStatus::Pass;
        assert_eq!(claim.to_result().unwrap().checks[0].status, CheckStatus::Validated);
        assert_eq!(ContractCheckStatus::Fail.to_status(), CheckStatus::Failed);
        let bad = AGENT_RESULT.replace("NEED_DRAWING", "DONE");
        assert!(from_str_strict::<AgentResultContract>(&bad).is_err());
    }

    #[test]
    fn runtime_types_round_trip_through_canonical_json() {
        // Kiểu runtime chuyển từ hợp đồng ghi ra JSON chuẩn rồi đọc lại phải giữ nguyên digest.
        let take = from_str_strict::<TakeContract>(TAKE).unwrap().to_plan().unwrap().take;
        let ch = from_str_strict::<CharacterContract>(CHARACTER).unwrap().to_character().unwrap();
        let d1 = crate::canon::digest_of(&take).unwrap();
        let text = String::from_utf8(crate::canon::canonical_bytes(&take).unwrap()).unwrap();
        let back: Take = from_str_strict(&text).unwrap();
        assert_eq!(back, take);
        assert_eq!(crate::canon::digest_of(&back).unwrap(), d1);
        let text = String::from_utf8(crate::canon::canonical_bytes(&ch).unwrap()).unwrap();
        assert!(text.contains("\"mirrorPolicy\":\"forbid\"") && !text.contains("height_m"));
        assert_eq!(from_str_strict::<Character>(&text).unwrap(), ch);
    }
}
