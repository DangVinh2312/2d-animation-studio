//! Bộ chuyển sơ đồ `diagram_xy_up` → thế giới 3D với tỷ lệ KHAI BÁO.
//!
//! Ánh xạ: X sơ đồ → X thế giới, Y sơ đồ → Z thế giới, mọi điểm nằm trên mặt phẳng `Y = plane_y`.
//! Một đơn vị sơ đồ bằng `meters_per_unit` mét. Không có phép đổi trục hay đơn vị ngầm nào khác.
//!
//! Vai của fixture: tay A là Lan, đứng bên −X, nhìn +X, nắm socket `left` của hộp bằng TAY PHẢI
//! (`grip.R`) trong `[0, 48)`. Tay B là Minh, đứng bên +X, nhìn −X, nắm socket `right` bằng TAY TRÁI
//! (`grip.L`) trong `[36, 96)`. Trái/phải theo cơ thể; `left`/`right` của hộp theo hệ của hộp.
//!
//! Sơ đồ chỉ có một vai mỗi người nằm trong mặt phẳng; gốc nhân vật được đặt lệch khỏi mặt phẳng
//! đúng bằng nửa bề rộng vai khai báo để vai của tay diễn nằm trong mặt phẳng đó.
use super::lab::{self, Fix, LabFrame, Transfer};
use crate::clock::{Fps, Tick, TickRange};
use crate::ids::{Digest, DocRef, SocketRef};
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::math::{Quat, Transform, Vec3};
use crate::model::track::sample_target;
use crate::model::{
    ActorTrack, Approval, BodySide, Bone, BoxShape, Character, Contact, ContactMode,
    ContactTolerance, FingerZone, HybridCamera, HybridShot, IkTarget, ImageSize, InkTolerances,
    Interp, JointLimit, LayerOrderRule, LayerRef, Limb, LimbChain, Lock, LockTarget, MirrorPolicy,
    Patch, PatchOp, PatchStatus, Projection, Prop, PropDriver, PropDriverSpan, PropSocket,
    PropSocketKind, PropTrack, RestFace, Socket, Stage, StrokeWidths, Style, Surface, Take,
    TakeEvent, TargetKey, TargetSpace, TransformKey, TravelIntent, TravelSpan,
};
use std::collections::BTreeMap;

/// Tỷ lệ khai báo của fixture: một đơn vị sơ đồ bằng 5 mm.
pub const LAB_METERS_PER_UNIT: f64 = 0.005;
/// Nửa bề rộng vai khai báo cho nhân vật fixture (mét).
pub const LAB_SHOULDER_HALF_WIDTH_M: f64 = 0.18;
/// Tỷ lệ chiều cao vai trên chiều cao đứng `H`, dùng để khai báo `H` cho nhân vật fixture.
pub const LAB_SHOULDER_HEIGHT_RATIO: f64 = 0.82;
/// Nửa chiều cao hộp theo đơn vị sơ đồ (hộp vẽ `2·half_width × 38` trong bản xem của bộ khởi động).
pub const LAB_BOX_HALF_HEIGHT_UNITS: f64 = 19.0;
/// ID phong cách nét của fixture.
pub const LAB_STYLE: &str = "ink";
/// Sai số so sánh hình học của fixture trong thế giới (mét).
pub const WORLD_EPS: f64 = 1e-9;

/// Ánh xạ sơ đồ → thế giới.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiagramMap {
    pub meters_per_unit: f64,
    /// Mặt phẳng `Y = plane_y` chứa sơ đồ.
    pub plane_y: f64,
}

impl DiagramMap {
    /// Ánh xạ khai báo của fixture trao hộp.
    pub fn declared() -> Self {
        DiagramMap {
            meters_per_unit: LAB_METERS_PER_UNIT,
            plane_y: 0.0,
        }
    }

    /// Điểm sơ đồ `(x, y)` → thế giới `(x·s, plane_y, y·s)`.
    pub fn point(&self, p: [f64; 2]) -> Vec3 {
        Vec3::new(
            p[0] * self.meters_per_unit,
            self.plane_y,
            p[1] * self.meters_per_unit,
        )
    }

    pub fn length(&self, units: f64) -> f64 {
        units * self.meters_per_unit
    }

    /// Thế giới → sơ đồ; lỗi `AXIS_MISMATCH` nếu điểm không nằm trên mặt phẳng sơ đồ.
    pub fn to_diagram(&self, p: Vec3) -> Result<[f64; 2], Issue> {
        if !p.is_finite() || (p.y - self.plane_y).abs() > WORLD_EPS {
            return Err(Issue::block(
                codes::AXIS_MISMATCH,
                "Điểm không nằm trên mặt phẳng sơ đồ; nghi đổi trục Y và Z",
            )
            .evidence(format!("y={} plane_y={}", p.y, self.plane_y)));
        }
        Ok([p.x / self.meters_per_unit, p.z / self.meters_per_unit])
    }
}

/// Vai của một tay trong fixture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabRole {
    /// Tên tay trong sơ đồ: `A` hoặc `B`.
    pub arm: &'static str,
    /// ID diễn viên trong take.
    pub actor: &'static str,
    /// Tay diễn, theo cơ thể.
    pub side: BodySide,
    /// Hướng nhìn theo trục X thế giới: `+1` nhìn +X, `−1` nhìn −X.
    pub facing_x: f64,
    /// Socket của hộp mà tay này nắm, theo hệ của hộp.
    pub prop_socket: &'static str,
}

pub const LAB_ROLES: [LabRole; 2] = [
    LabRole {
        arm: "A",
        actor: "lan",
        side: BodySide::Right,
        facing_x: 1.0,
        prop_socket: "left",
    },
    LabRole {
        arm: "B",
        actor: "minh",
        side: BodySide::Left,
        facing_x: -1.0,
        prop_socket: "right",
    },
];

/// ID đạo cụ hộp trong take của fixture.
pub const LAB_PROP: &str = "box";

impl LabRole {
    pub fn chain(&self) -> LimbChain {
        match self.side {
            BodySide::Left => LimbChain::ArmLeft,
            BodySide::Right => LimbChain::ArmRight,
        }
    }

    fn joint(&self, name: &str) -> String {
        format!("{name}.{}", self.side.suffix())
    }

    pub fn grip_socket(&self) -> String {
        self.joint("grip")
    }

    /// Hướng xoay gốc: nhân vật nghỉ nhìn +Y, xoay quanh Z để nhìn ±X.
    pub fn root_rotation(&self) -> Quat {
        Quat::from_yaw_deg(-90.0 * self.facing_x)
    }
}

/// Fixture trong thế giới: take, hai nhân vật, hộp và ánh xạ đã dùng.
#[derive(Debug, Clone, PartialEq)]
pub struct LabWorld {
    pub map: DiagramMap,
    pub fps: Fps,
    pub take: Take,
    pub characters: Vec<Character>,
    pub prop: Prop,
    /// Phong cách nét mà hai nhân vật của fixture trỏ tới.
    pub style: Style,
}

fn frame_key(fps: Fps, frame: i64, position: Vec3, interp: Interp) -> TargetKey {
    TargetKey {
        tick: fps.frame_to_tick(frame),
        position,
        rotation: None,
        interp,
    }
}

fn lab_issue(e: lab::LabError) -> Issue {
    e.to_issue()
}

fn lab_character(
    role: &LabRole,
    arm: &lab::Arm,
    flex_deg: [f64; 2],
    map: &DiagramMap,
) -> Character {
    let h = map.length(arm.shoulder[1]);
    let bone = |id: String, parent: Option<String>, t: Vec3| Bone {
        id,
        parent,
        rest: Transform::from_translation(t),
    };
    let (shoulder, elbow, wrist) = (
        role.joint("shoulder"),
        role.joint("elbow"),
        role.joint("wrist"),
    );
    let lengths = [map.length(arm.bones[0]), map.length(arm.bones[1])];
    Character {
        id: role.actor.to_string(),
        version: 1,
        skeleton_version: "lab-arm@1".to_string(),
        height: h / LAB_SHOULDER_HEIGHT_RATIO,
        style: DocRef::new(LAB_STYLE, 1),
        identity: Vec::new(),
        mirror_policy: MirrorPolicy::Forbid,
        handedness: Some(role.side),
        bones: vec![
            bone("root".to_string(), None, Vec3::ZERO),
            bone(
                shoulder.clone(),
                Some("root".to_string()),
                Vec3::new(role.side.sign() * LAB_SHOULDER_HALF_WIDTH_M, 0.0, h),
            ),
            bone(
                elbow.clone(),
                Some(shoulder.clone()),
                Vec3::new(0.0, 0.0, -lengths[0]),
            ),
            bone(
                wrist.clone(),
                Some(elbow.clone()),
                Vec3::new(0.0, 0.0, -lengths[1]),
            ),
        ],
        limbs: vec![Limb {
            chain: role.chain(),
            joints: [shoulder, elbow.clone(), wrist.clone()],
            lengths,
            flex_deg,
            // Khuỷu hướng xuống và ra sau lưng: đúng nhánh gập của cả hai tay trong sơ đồ.
            pole: Vec3::new(0.0, -0.6, -0.8),
        }],
        joint_limits: vec![JointLimit::Hinge {
            joint: elbow,
            axis: Vec3::X,
            range_deg: flex_deg,
        }],
        sockets: vec![Socket {
            id: role.grip_socket(),
            parent: wrist,
            offset: Vec3::ZERO,
            rotation: Quat::IDENTITY,
        }],
        // Rig của phòng thí nghiệm chỉ có một tay: chưa có chân, hông, đầu.
        feet: Vec::new(),
        hip_adjust: None,
        view_frames: Vec::new(),
        eyes: None,
        views: Vec::new(),
        correctives: Vec::new(),
        approval: Approval::Draft,
    }
}

/// Phong cách nét nháp của fixture, cùng số liệu với ví dụ `style` của bộ khởi động.
pub(crate) fn lab_style() -> Style {
    Style {
        id: LAB_STYLE.to_string(),
        version: 1,
        reference_height_px: 800.0,
        width_px: StrokeWidths {
            outer: [3.0, 5.0],
            inner: [1.0, 3.0],
        },
        open_allowed: Vec::new(),
        forbidden: vec!["joint_ring".to_string(), "double_face".to_string()],
        identity_exceptions: Vec::new(),
        exposure_frames: vec![1, 2, 3, 6],
        tolerances: InkTolerances::default(),
        approval: Approval::Draft,
        ink_color: None,
        inner_allowed: Vec::new(),
    }
}

fn lab_prop(c: &Transfer, map: &DiagramMap) -> Prop {
    let hw = map.length(c.half_width);
    let hh = map.length(LAB_BOX_HALF_HEIGHT_UNITS);
    let socket = |id: &str, x: f64, hand: BodySide| PropSocket {
        id: id.to_string(),
        kind: PropSocketKind::Grip,
        offset: Vec3::new(x, 0.0, 0.0),
        rotation: Quat::IDENTITY,
        hand: Some(hand),
        hinge: None,
    };
    let zone = |id: &str, x: f64| FingerZone {
        id: format!("{id}.fingers"),
        socket: id.to_string(),
        region: BoxShape {
            center: Vec3::new(x, 0.0, 0.0),
            half_extents: Vec3::new(hw * 0.25, hw, hh),
        },
        layers: vec!["fingers.front".to_string()],
    };
    Prop {
        id: LAB_PROP.to_string(),
        version: 1,
        label: "Hộp của bài thử trao hộp".to_string(),
        front: -Vec3::Y,
        up: Vec3::Z,
        collision: BoxShape {
            center: Vec3::ZERO,
            half_extents: Vec3::new(hw, hw, hh),
        },
        sockets: vec![
            socket("left", -hw, BodySide::Right),
            socket("right", hw, BodySide::Left),
        ],
        finger_zones: vec![zone("left", -hw), zone("right", hw)],
        rest_faces: vec![RestFace {
            id: "bottom".to_string(),
            // Xoay 180° quanh X để +Z của mặt tựa hướng xuống, ra ngoài hộp.
            frame: Transform::new(Vec3::new(0.0, 0.0, -hh), Quat::new(1.0, 0.0, 0.0, 0.0)),
            half_extents: [hw, hw],
        }],
        hinges: Vec::new(),
        views: Vec::new(),
        approval: Approval::Draft,
    }
}

/// Dựng fixture trong thế giới từ `transfer`. Lỗi nếu fps không thuộc 24/25/30, độ dài chuyển tiếp
/// không nguyên khung, hoặc fixture không qua được phần kiểm đầu vào của bộ chạy lab.
pub fn build_world(c: &Transfer, map: &DiagramMap) -> Result<LabWorld, Issue> {
    lab::run(c, None).map_err(lab_issue)?;
    if c.fps.fract() != 0.0 || c.fps < 1.0 || c.fps > 1000.0 {
        return Err(Issue::block(
            codes::FPS_UNSUPPORTED,
            format!("fps {} của fixture không nguyên", c.fps),
        ));
    }
    let fps = Fps::from_u32(c.fps as u32).map_err(|e| Issue::block(e.code(), e.to_string()))?;
    if !(map.meters_per_unit.is_finite() && map.meters_per_unit > 0.0 && map.plane_y.is_finite()) {
        return Err(Issue::block(
            codes::UNIT_MISMATCH,
            "Tỷ lệ sơ đồ → mét phải hữu hạn và dương",
        ));
    }
    let n = c.frames;
    let full = TickRange::from_frames(fps, 0, n);
    let mut actors = Vec::new();
    let mut characters = Vec::new();
    let mut contacts = Vec::new();
    for role in &LAB_ROLES {
        let arm = c.arms.get(role.arm).ok_or_else(|| {
            Issue::block(codes::BAD_REFERENCE, format!("Fixture thiếu tay {}", role.arm))
        })?;
        if arm.transition.fract() != 0.0 {
            return Err(Issue::block(
                codes::TICK_OFF_FRAME,
                format!("Độ dài chuyển tiếp của tay {} không nguyên khung", role.arm),
            ));
        }
        let character = lab_character(role, arm, c.flex_deg, map);
        let rotation = role.root_rotation();
        let shoulder_char = character
            .rest_in_character(&role.joint("shoulder"))
            .map(|t| t.translation)
            .unwrap_or(Vec3::ZERO);
        let root = Transform::new(
            map.point(arm.shoulder) - rotation.rotate(shoulder_char),
            rotation,
        );
        let [l, r] = arm.grip;
        let t = arm.transition as i64;
        let rest = map.point(arm.rest);
        let at = |edge: i64| -> Result<Vec3, Issue> {
            Ok(map.point(lab::socket(c, None, role.arm, edge).map_err(lab_issue)?))
        };
        let mut ik_targets = Vec::new();
        if l > 0 {
            ik_targets.push(IkTarget {
                id: format!("{}.approach", role.actor),
                chain: role.chain(),
                range: TickRange::from_frames(fps, 0, l),
                space: TargetSpace::World,
                keys: vec![
                    frame_key(fps, l - t, rest, Interp::Smoothstep),
                    frame_key(fps, l, at(l)?, Interp::Hold),
                ],
                pole: None,
                blend_in: Tick(0),
                blend_out: Tick(0),
                priority: 0,
            });
        }
        if r < n {
            ik_targets.push(IkTarget {
                id: format!("{}.release", role.actor),
                chain: role.chain(),
                range: TickRange::from_frames(fps, r, n),
                space: TargetSpace::World,
                keys: vec![
                    frame_key(fps, r - 1, at(r - 1)?, Interp::Smoothstep),
                    frame_key(fps, r - 1 + t, rest, Interp::Hold),
                ],
                pole: None,
                blend_in: Tick(0),
                blend_out: Tick(0),
                priority: 0,
            });
        }
        contacts.push(Contact {
            id: format!("grip.{}", role.arm),
            source: SocketRef::new(role.actor, role.grip_socket()),
            target: SocketRef::new(LAB_PROP, role.prop_socket),
            range: TickRange::from_frames(fps, l, r),
            mode: ContactMode::LockPosition,
            offset: Transform::IDENTITY,
            tolerance: ContactTolerance {
                position: 0.005,
                angle_deg: 5.0,
            },
            priority: 0,
            slide: None,
        });
        actors.push(ActorTrack {
            id: role.actor.to_string(),
            character: character.doc_ref(),
            root: vec![TransformKey {
                tick: full.start,
                transform: root,
                interp: Interp::Hold,
            }],
            poses: Vec::new(),
            ik_targets,
            supports: Vec::new(),
            gaze: Vec::new(),
            travel: vec![TravelSpan {
                range: full,
                intent: TravelIntent::InPlace,
                direction: None,
            }],
        });
        characters.push(character);
    }
    let keys = c
        .box_keys
        .iter()
        .map(|(f, x, y)| TransformKey {
            tick: fps.frame_to_tick(*f),
            transform: Transform::from_translation(map.point([*x, *y])),
            interp: Interp::Smoothstep,
        })
        .collect();
    let locks = c
        .locked
        .iter()
        .enumerate()
        .map(|(i, [l, r])| Lock {
            id: format!("lock.box.{i}"),
            target: LockTarget::PropTransform {
                prop: LAB_PROP.to_string(),
            },
            range: Some(TickRange::from_frames(fps, *l, *r)),
            reason: "Khoảng khóa của fixture".to_string(),
            approver: "fixture".to_string(),
        })
        .collect();
    let event = |id: &str, frame: i64, kind: &str, contact: &str| TakeEvent {
        id: id.to_string(),
        tick: fps.frame_to_tick(frame),
        kind: kind.to_string(),
        label: String::new(),
        refs: vec![contact.to_string(), LAB_PROP.to_string()],
        audio_cue: None,
    };
    let prop = lab_prop(c, map);
    let take = Take {
        id: c.id.clone(),
        version: c.version.clamp(0, u32::MAX as i64) as u32,
        fps,
        range: full,
        stage: Stage {
            surfaces: vec![Surface {
                id: "floor".to_string(),
                frame: Transform::IDENTITY,
                half_extents: None,
            }],
        },
        actors,
        props: vec![PropTrack {
            id: LAB_PROP.to_string(),
            prop: prop.doc_ref(),
            drivers: vec![PropDriverSpan {
                range: full,
                driver: PropDriver::Curve { keys },
            }],
            hinges: Vec::new(),
        }],
        contacts,
        events: vec![
            event("handoff.begin", c.arms.b.grip[0], "contact.begin", "grip.B"),
            event("handoff.end", c.arms.a.grip[1], "contact.end", "grip.A"),
        ],
        locks,
        note: "Dựng từ fixture transfer của bộ khởi động".to_string(),
    };
    Ok(LabWorld {
        map: *map,
        fps,
        take,
        characters,
        prop,
        style: lab_style(),
    })
}

impl LabWorld {
    /// Thư viện gồm hai nhân vật, hộp và phong cách nét của fixture.
    pub fn library(&self) -> Library {
        Library {
            characters: self.characters.clone(),
            props: vec![self.prop.clone()],
            styles: vec![self.style.clone()],
            ..Library::default()
        }
    }

    pub fn character(&self, actor: &str) -> Option<&Character> {
        self.characters.iter().find(|c| c.id == actor)
    }

    /// Biến đổi thế giới của hộp tại khung `frame`, lấy từ nguồn điều khiển của take.
    pub fn prop_transform(&self, frame: i64) -> Option<Transform> {
        let tick = self.fps.try_frame_to_tick(frame).ok()?;
        crate::query::prop_transform(&self.take, None, LAB_PROP, tick)
    }

    /// Đích của đầu mút tay diễn tại khung `frame`: socket của hộp nếu tiếp xúc đang hiệu lực,
    /// ngược lại là khóa đích IK. Đây là phép đọc dữ liệu take, chưa phải bộ giải.
    pub fn hand_target(&self, actor: &str, frame: i64) -> Option<Vec3> {
        let tick = self.fps.frame_to_tick(frame);
        let contact = self
            .take
            .contacts_at(tick)
            .find(|c| c.source.owner == actor && c.mode.is_locking());
        if let Some(c) = contact {
            let socket = self.prop.socket_local(&c.target.socket)?;
            let world = self
                .prop_transform(frame)?
                .compose(&socket)
                .compose(&c.offset);
            return Some(world.translation);
        }
        let track = self.take.actor(actor)?;
        let target = track.ik_targets.iter().find(|t| t.range.contains(tick))?;
        sample_target(&target.keys, tick)
    }

    /// Vai của tay diễn trong thế giới ở tư thế nghỉ.
    pub fn shoulder(&self, role: &LabRole) -> Option<Vec3> {
        let root = self.take.actor(role.actor)?.root.first()?.transform;
        let local = self
            .character(role.actor)?
            .rest_in_character(&role.joint("shoulder"))?;
        Some(root.compose(&local).translation)
    }

    /// Hai shot mẫu trên cùng take (cắt sau khung 39), camera trực giao nhìn theo +Y thế giới:
    /// phải ảnh là +X thế giới, trên ảnh là +Z thế giới.
    pub fn shots(&self) -> Vec<HybridShot> {
        let (_, n) = self.take.range.to_frames(self.fps).unwrap_or((0, 0));
        let cut = 40.min(n);
        let look_along_y = Quat::from_axis_angle(Vec3::X, std::f64::consts::FRAC_PI_2)
            .unwrap_or(Quat::IDENTITY);
        let camera = |id: &str, height: f64, z: f64| HybridCamera {
            id: id.to_string(),
            version: 1,
            image: ImageSize {
                width: 1920,
                height: 1080,
            },
            projection: Projection::Orthographic {
                height,
                near: 0.1,
                far: 20.0,
            },
            keys: vec![TransformKey {
                tick: self.take.range.start,
                transform: Transform::new(Vec3::new(0.0, self.map.plane_y - 5.0, z), look_along_y),
                interp: Interp::Hold,
            }],
        };
        let handoff = TickRange::from_frames(self.fps, 36.min(n), 48.min(n));
        let fingers = |range: TickRange| LayerOrderRule {
            range,
            front: LayerRef {
                owner: "minh".to_string(),
                layer: "fingers.front".to_string(),
            },
            behind: LayerRef {
                owner: LAB_PROP.to_string(),
                layer: "body".to_string(),
            },
            region: Some("right.fingers".to_string()),
            reason: "Ngón trước hộp khi cùng giữ".to_string(),
        };
        let shot = |id: &str, range: TickRange, cam: HybridCamera| HybridShot {
            id: id.to_string(),
            range,
            camera: cam,
            axis: None,
            look_at: None,
            layer_order: range.intersect(&handoff).map(fingers).into_iter().collect(),
            exposure: Vec::new(),
            note: String::new(),
        };
        let mut shots = Vec::new();
        if cut > 0 {
            shots.push(shot(
                "s01",
                TickRange::from_frames(self.fps, 0, cut),
                camera("medium", 1.6, 0.4),
            ));
        }
        if cut < n {
            shots.push(shot(
                "s02",
                TickRange::from_frames(self.fps, cut, n),
                camera("close", 0.9, 0.35),
            ));
        }
        shots
    }
}

/// Một tay trong một khung, trong thế giới.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldArm {
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub grip: Vec3,
    pub flex_deg: f64,
}

/// Một khung của fixture trong thế giới.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldFrame {
    pub frame: i64,
    pub box_center: Vec3,
    /// Tên các tay đang giữ hộp (`A`, `B`).
    pub grips: Vec<String>,
    pub arms: BTreeMap<String, WorldArm>,
}

/// Chuyển các khung sơ đồ sang thế giới bằng `map`.
pub fn frames_to_world(map: &DiagramMap, frames: &[LabFrame]) -> Vec<WorldFrame> {
    frames_to_world_with(frames, |p| map.point(p))
}

/// Như [`frames_to_world`] nhưng với hàm ánh xạ tùy ý; dùng để dựng ca sai trục trong kiểm thử.
pub fn frames_to_world_with(frames: &[LabFrame], f: impl Fn([f64; 2]) -> Vec3) -> Vec<WorldFrame> {
    frames
        .iter()
        .map(|fr| WorldFrame {
            frame: fr.t,
            box_center: f(fr.box_center),
            grips: fr.grips.clone(),
            arms: fr
                .arms
                .iter()
                .map(|(k, a)| {
                    (
                        k.clone(),
                        WorldArm {
                            shoulder: f(a.s),
                            elbow: f(a.e),
                            grip: f(a.g),
                            flex_deg: a.flex,
                        },
                    )
                })
                .collect(),
        })
        .collect()
}

const AXIS_MESSAGE: &str =
    "Điểm nằm ngoài mặt phẳng sơ đồ, dưới sàn, hoặc vai lệch khỏi tư thế nghỉ của rig; nghi sai trục";

/// Gom lỗi theo (mã, tay): giữ khung tệ nhất, khoảng khung và số khung vi phạm.
#[derive(Default)]
struct Findings {
    map: BTreeMap<(&'static str, String), (f64, i64, i64, i64, u32, &'static str)>,
}

impl Findings {
    fn add(&mut self, code: &'static str, arm: &str, frame: i64, amount: f64, msg: &'static str) {
        let e = self
            .map
            .entry((code, arm.to_string()))
            .or_insert((amount, frame, frame, frame, 0, msg));
        if amount > e.0 || amount.is_nan() {
            e.0 = amount;
            e.1 = frame;
        }
        e.2 = e.2.min(frame);
        e.3 = e.3.max(frame);
        e.4 += 1;
    }

    fn into_issues(self, fps: Fps) -> Vec<Issue> {
        self.map
            .into_iter()
            .map(|((code, arm), (worst, at, first, last, count, msg))| {
                Issue::block(code, msg)
                    .id(arm)
                    .range(TickRange::from_frames(fps, first, last + 1))
                    .frame(at)
                    .evidence(format!("max={worst:e} frames={count}"))
            })
            .collect()
    }
}

/// Kiểm các khung thế giới với take và nhân vật của fixture, không dựa vào cách các khung được tạo:
///
/// - `AXIS_MISMATCH`: điểm ngoài mặt phẳng sơ đồ, nằm dưới sàn, hoặc vai lệch khỏi tư thế nghỉ của rig.
/// - `BONE_LENGTH`: chiều dài đoạn chi khác chiều dài cứng của rig.
/// - `BEND_SIDE`: khuỷu nằm sai phía so với phía gập của fixture hoặc pole của rig.
/// - `PHASE_MISMATCH`: danh sách tay giữ khác lịch tiếp xúc nửa mở của take.
/// - `SIDE_MISMATCH`: điểm nắm trùng socket BÊN KIA của hộp.
/// - `CONTACT_RESIDUAL`: điểm nắm lệch khỏi socket của hộp.
pub fn check_world_frames(c: &Transfer, world: &LabWorld, frames: &[WorldFrame]) -> Vec<Issue> {
    let mut out = Findings::default();
    let plane_y = world.map.plane_y;
    let s = world.map.meters_per_unit;
    for f in frames {
        let tick = world.fps.frame_to_tick(f.frame);
        let off_plane = |p: Vec3| {
            if p.is_finite() {
                (p.y - plane_y).abs()
            } else {
                f64::INFINITY
            }
        };
        let bad = |v: f64| !(v <= WORLD_EPS);
        if bad(off_plane(f.box_center)) {
            out.add(
                codes::AXIS_MISMATCH,
                LAB_PROP,
                f.frame,
                off_plane(f.box_center),
                AXIS_MESSAGE,
            );
        }
        for role in &LAB_ROLES {
            let (Some(arm), Some(a)) = (c.arms.get(role.arm), f.arms.get(role.arm)) else {
                continue;
            };
            let mut axis = [a.shoulder, a.elbow, a.grip]
                .into_iter()
                .map(off_plane)
                .fold(0.0, f64::max);
            // Z lên: mọi điểm của fixture nằm trên sàn.
            let below = [a.shoulder, a.elbow, a.grip, f.box_center]
                .into_iter()
                .map(|p| -p.z)
                .fold(0.0, f64::max);
            axis = axis.max(below);
            if let Some(expected) = world.shoulder(role) {
                axis = axis.max(a.shoulder.distance(expected));
            }
            if bad(axis) {
                out.add(
                    codes::AXIS_MISMATCH,
                    role.arm,
                    f.frame,
                    axis,
                    AXIS_MESSAGE,
                );
            }
            let len_err = (a.shoulder.distance(a.elbow) - arm.bones[0] * s)
                .abs()
                .max((a.elbow.distance(a.grip) - arm.bones[1] * s).abs());
            if bad(len_err) {
                out.add(
                    codes::BONE_LENGTH,
                    role.arm,
                    f.frame,
                    len_err,
                    "Chiều dài đoạn chi khác chiều dài cứng của rig; nghi sai tỷ lệ đơn vị",
                );
            }
            // Dấu tích có hướng của sơ đồ bằng thành phần −Y của tích có hướng trong thế giới.
            let reach = a.grip - a.shoulder;
            let side = arm.bend as f64 * reach.cross(a.elbow - a.shoulder).dot(-Vec3::Y);
            let pole_ok = world
                .character(role.actor)
                .and_then(|ch| ch.limb(role.chain()))
                .zip(reach.normalized())
                .map(|(limb, dir)| {
                    let pole = role.root_rotation().rotate(limb.pole);
                    let rel = a.elbow - a.shoulder;
                    (rel - dir * rel.dot(dir)).dot(pole) > 0.0
                })
                .unwrap_or(false);
            if !(side > 0.0) || !pole_ok {
                out.add(
                    codes::BEND_SIDE,
                    role.arm,
                    f.frame,
                    -side,
                    "Khuỷu nằm sai phía gập; nghi lật trục hoặc nhầm bên cơ thể",
                );
            }
            let holding = f.grips.iter().any(|g| g == role.arm);
            let contact = world
                .take
                .contacts
                .iter()
                .find(|k| k.source.owner == role.actor);
            let active = contact.is_some_and(|k| k.range.contains(tick));
            if holding != active {
                out.add(
                    codes::PHASE_MISMATCH,
                    role.arm,
                    f.frame,
                    1.0,
                    "Tay giữ hộp không khớp khoảng tiếp xúc nửa mở của take; nghi lệch một khung",
                );
            }
            if let (true, Some(k)) = (holding, contact) {
                let at = |socket: &str| {
                    world
                        .prop
                        .socket_local(socket)
                        .map(|t| f.box_center + t.translation)
                };
                let residual = at(&k.target.socket).map(|p| p.distance(a.grip));
                let other = world
                    .prop
                    .sockets
                    .iter()
                    .filter(|sk| sk.id != k.target.socket)
                    .filter_map(|sk| at(&sk.id))
                    .any(|p| p.distance(a.grip) <= WORLD_EPS);
                match residual {
                    Some(r) if !bad(r) => {}
                    Some(r) if other => out.add(
                        codes::SIDE_MISMATCH,
                        role.arm,
                        f.frame,
                        r,
                        "Điểm nắm trùng socket bên kia của hộp; nghi nhầm trái/phải",
                    ),
                    r => out.add(
                        codes::CONTACT_RESIDUAL,
                        role.arm,
                        f.frame,
                        r.unwrap_or(f64::NAN),
                        "Điểm nắm lệch khỏi socket của hộp",
                    ),
                }
            }
        }
    }
    out.into_issues(world.fps)
}

/// Chuyển bản vá `fix` của sơ đồ thành [`Patch`] trong thế giới: nâng cung đường hộp theo +Z.
pub fn fix_to_patch(fix: &Fix, world: &LabWorld, base: Option<Digest>) -> Patch {
    let [i, j] = fix.scope;
    Patch {
        id: format!("{}.fix", world.take.id),
        base_hash: base,
        take: Some(world.take.doc_ref()),
        issue: None,
        range: TickRange::from_frames(world.fps, i, j),
        targets: vec![format!("{LAB_PROP}.curve")],
        // Phần ngoài phạm vi và các khóa của take luôn được bảo vệ; bản vá cam kết thêm là không
        // đụng tới root của hai diễn viên và âm thanh.
        protect: world
            .take
            .actors
            .iter()
            .map(|a| LockTarget::ActorRoot {
                actor: a.id.clone(),
            })
            .chain([LockTarget::Audio])
            .collect(),
        op: PatchOp::OffsetPropArc {
            prop: LAB_PROP.to_string(),
            axis: Vec3::Z,
            delta: world.map.length(fix.delta),
        },
        evidence: vec![fix.reason.clone()],
        tests: vec![
            "So khung ngoài phạm vi với bản gốc".to_string(),
            "Kiểm điểm nắm tại 35, 36, 47, 48".to_string(),
        ],
        rollback: "Quay về revision gốc của take".to_string(),
        status: PatchStatus::Proposed,
        author: "fixture".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{fix, transfer};
    use crate::validate;

    fn setup() -> (Transfer, LabWorld, Vec<LabFrame>) {
        let c = transfer();
        let world = build_world(&c, &DiagramMap::declared()).unwrap();
        let frames = lab::run(&c, None).unwrap();
        (c, world, frames)
    }

    fn codes_of(issues: &[Issue]) -> Vec<&str> {
        let mut v: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
        v.sort();
        v.dedup();
        v
    }

    #[test]
    fn declared_mapping_is_x_to_x_and_y_to_z() {
        let map = DiagramMap::declared();
        let p = map.point([-180.0, 115.0]);
        assert!(p.distance(Vec3::new(-0.9, 0.0, 0.575)) < 1e-15, "{p:?}");
        assert_eq!((p.x < 0.0, p.y, p.z > 0.0), (true, 0.0, true));
        let back = map.to_diagram(p).unwrap();
        assert!((back[0] + 180.0).abs() < 1e-12 && (back[1] - 115.0).abs() < 1e-12);
        assert!((map.length(94.0) - 0.47).abs() < 1e-15);
        let off = map.to_diagram(Vec3::new(0.0, 0.01, 0.0)).unwrap_err();
        assert_eq!(off.code, "AXIS_MISMATCH");
        let moved = DiagramMap {
            meters_per_unit: 0.01,
            plane_y: 2.0,
        };
        assert_eq!(moved.point([1.0, 2.0]), Vec3::new(0.01, 2.0, 0.02));
    }

    #[test]
    fn world_take_passes_semantic_validation() {
        let (_, world, _) = setup();
        let issues = validate::validate_take(&world.take, Some(&world.library()));
        assert!(issues.is_empty(), "{issues:#?}");
        for ch in &world.characters {
            let issues = validate::validate_character(ch, None);
            // Fixture chưa có tranh: chỉ còn cảnh báo thiếu góc.
            assert_eq!(codes_of(&issues), vec!["VIEW_MISSING"], "{issues:#?}");
        }
        assert!(validate::validate_prop(&world.prop, None).is_empty());
        assert_eq!(world.take.fps, Fps::F24);
        assert_eq!(world.take.range.to_frames(Fps::F24).unwrap(), (0, 96));
        assert_eq!(world.take.contacts.len(), 2);
        assert_eq!(world.take.locks.len(), 2);
    }

    #[test]
    fn body_sides_and_facing_are_explicit() {
        let (_, world, _) = setup();
        let lan = world.take.actor("lan").unwrap().root[0].transform;
        let minh = world.take.actor("minh").unwrap().root[0].transform;
        // Hướng thân = xoay(+Y): Lan nhìn +X, Minh nhìn −X.
        assert!(lan.rotation.rotate(Vec3::Y).distance(Vec3::X) < 1e-12);
        assert!(minh.rotation.rotate(Vec3::Y).distance(-Vec3::X) < 1e-12);
        // Bên phải cơ thể = xoay(+X): của Lan là −Y, của Minh là +Y thế giới.
        assert!(lan.rotation.rotate(Vec3::X).distance(-Vec3::Y) < 1e-12);
        assert!(minh.rotation.rotate(Vec3::X).distance(Vec3::Y) < 1e-12);
        // Vai tay diễn nằm đúng trong mặt phẳng sơ đồ, gốc nhân vật lệch nửa bề rộng vai.
        for role in &LAB_ROLES {
            let sh = world.shoulder(role).unwrap();
            assert!(sh.y.abs() < 1e-12 && sh.z > 0.5);
        }
        assert!((lan.translation.y - LAB_SHOULDER_HALF_WIDTH_M).abs() < 1e-12);
        assert!((minh.translation.y - LAB_SHOULDER_HALF_WIDTH_M).abs() < 1e-12);
        assert_eq!(world.take.contacts[0].source.socket, "grip.R");
        assert_eq!(world.take.contacts[0].target.socket, "left");
        assert_eq!(world.take.contacts[1].source.socket, "grip.L");
        assert_eq!(world.take.contacts[1].target.socket, "right");
        assert_eq!(world.character("lan").unwrap().handedness, Some(BodySide::Right));
    }

    #[test]
    fn take_data_reproduces_lab_targets_in_world() {
        let (c, world, frames) = setup();
        assert_eq!(c.frames, 96);
        let wf = frames_to_world(&world.map, &frames);
        for f in &wf {
            let b = world.prop_transform(f.frame).unwrap().translation;
            assert!(b.distance(f.box_center) < WORLD_EPS, "hộp khung {}", f.frame);
            for role in &LAB_ROLES {
                let got = world.hand_target(role.actor, f.frame).unwrap();
                let want = f.arms[role.arm].grip;
                assert!(
                    got.distance(want) < WORLD_EPS,
                    "đích {} khung {}: {got:?} != {want:?}",
                    role.actor,
                    f.frame
                );
            }
        }
        assert!(world.hand_target("lan", 96).is_none());
        assert!(world.hand_target("ai-do", 0).is_none());
    }

    #[test]
    fn correct_world_frames_pass_every_check() {
        let (c, world, frames) = setup();
        let wf = frames_to_world(&world.map, &frames);
        assert_eq!(check_world_frames(&c, &world, &wf), vec![]);
        let fixed = lab::run(&c, Some(&fix())).unwrap();
        let wf = frames_to_world(&world.map, &fixed);
        assert_eq!(check_world_frames(&c, &world, &wf), vec![]);
        // Tỷ lệ và mặt phẳng khác vẫn nhất quán khi dùng cùng một ánh xạ khai báo.
        let map = DiagramMap {
            meters_per_unit: 0.01,
            plane_y: -1.5,
        };
        let world2 = build_world(&c, &map).unwrap();
        let wf2 = frames_to_world(&map, &frames);
        assert_eq!(check_world_frames(&c, &world2, &wf2), vec![]);
    }

    #[test]
    fn wrong_axis_swapping_y_and_z_is_caught() {
        let (c, world, frames) = setup();
        let s = world.map.meters_per_unit;
        let wf = frames_to_world_with(&frames, |p| Vec3::new(p[0] * s, p[1] * s, 0.0));
        let issues = check_world_frames(&c, &world, &wf);
        assert!(codes_of(&issues).contains(&"AXIS_MISMATCH"), "{issues:#?}");
        let axis = issues.iter().find(|i| i.code == "AXIS_MISMATCH").unwrap();
        assert_eq!(axis.range.unwrap().to_frames(Fps::F24).unwrap(), (0, 96));
        assert!(axis.worst_frame.is_some() && !axis.evidence.is_empty());
    }

    #[test]
    fn wrong_axis_sign_flip_is_caught() {
        let (c, world, frames) = setup();
        let s = world.map.meters_per_unit;
        // Lật dấu trục lên: Y sơ đồ → −Z.
        let wf = frames_to_world_with(&frames, |p| Vec3::new(p[0] * s, 0.0, -p[1] * s));
        let got = check_world_frames(&c, &world, &wf);
        let got = codes_of(&got);
        assert!(got.contains(&"AXIS_MISMATCH") && got.contains(&"BEND_SIDE"), "{got:?}");
        // Sai tỷ lệ đơn vị (cm thay vì 5 mm) bị bắt qua chiều dài xương.
        let wf = frames_to_world_with(&frames, |p| Vec3::new(p[0] * 0.01, 0.0, p[1] * 0.01));
        let got = check_world_frames(&c, &world, &wf);
        assert!(codes_of(&got).contains(&"BONE_LENGTH"));
    }

    #[test]
    fn wrong_side_mirror_is_caught() {
        let (c, world, frames) = setup();
        let s = world.map.meters_per_unit;
        // Lật trái/phải: X sơ đồ → −X thế giới.
        let wf = frames_to_world_with(&frames, |p| Vec3::new(-p[0] * s, 0.0, p[1] * s));
        let got = check_world_frames(&c, &world, &wf);
        let got = codes_of(&got);
        assert!(got.contains(&"SIDE_MISMATCH"), "{got:?}");
        assert!(got.contains(&"BEND_SIDE") && got.contains(&"AXIS_MISMATCH"), "{got:?}");

        // Take khai báo Lan nắm socket `right` của hộp thay vì `left`.
        let mut swapped = world.clone();
        swapped.take.contacts[0].target.socket = "right".to_string();
        let wf = frames_to_world(&world.map, &frames);
        let got = check_world_frames(&c, &swapped, &wf);
        assert_eq!(codes_of(&got), vec!["SIDE_MISMATCH"], "{got:#?}");
        assert_eq!(got[0].ids, vec!["A"]);
        assert_eq!(got[0].range.unwrap().to_frames(Fps::F24).unwrap(), (0, 48));

        // Rig khai báo mốc nắm phải nhưng gắn vào cổ tay trái.
        let mut ch = world.characters[0].clone();
        ch.sockets[0].parent = "wrist.L".to_string();
        ch.bones.push(Bone {
            id: "wrist.L".to_string(),
            parent: Some("root".to_string()),
            rest: Transform::from_translation(Vec3::new(-0.18, 0.0, 0.3)),
        });
        let got = validate::validate_character(&ch, None);
        assert!(codes_of(&got).contains(&"SIDE_MISMATCH"), "{got:#?}");

        // Dựng Minh bằng vai phải thay vì vai trái: vai rời khỏi mặt phẳng sơ đồ.
        let mut wrong = world.clone();
        let minh = &mut wrong.characters[1];
        minh.bones[1].rest.translation.x = LAB_SHOULDER_HALF_WIDTH_M;
        let got = check_world_frames(&c, &wrong, &frames_to_world(&world.map, &frames));
        assert_eq!(codes_of(&got), vec!["AXIS_MISMATCH"], "{got:#?}");
        assert_eq!(got[0].ids, vec!["B"]);
    }

    #[test]
    fn off_by_one_frame_is_caught() {
        let (c, world, frames) = setup();
        let fps = world.fps;
        let hold_a = world.take.contact("grip.A").unwrap().range;
        // [0,48) và [36,96): cùng giữ đúng [36,48); khung 48 không thuộc khoảng của A.
        assert!(hold_a.contains(fps.frame_to_tick(47)) && !hold_a.contains(fps.frame_to_tick(48)));
        let hold_b = world.take.contact("grip.B").unwrap().range;
        assert_eq!(
            hold_a.intersect(&hold_b).unwrap().to_frames(fps).unwrap(),
            (36, 48)
        );
        let wf = frames_to_world(&world.map, &frames);
        let mut late = world.clone();
        late.take.contacts[0].range = TickRange::from_frames(fps, 0, 49);
        let got = check_world_frames(&c, &late, &wf);
        assert_eq!(codes_of(&got), vec!["PHASE_MISMATCH"], "{got:#?}");
        assert_eq!(got[0].worst_frame, Some(48));
        assert_eq!(got[0].range.unwrap().to_frames(fps).unwrap(), (48, 49));
        let mut early = world.clone();
        early.take.contacts[1].range = TickRange::from_frames(fps, 35, 96);
        let got = check_world_frames(&c, &early, &wf);
        assert_eq!(codes_of(&got), vec!["PHASE_MISMATCH"]);
        assert_eq!(got[0].worst_frame, Some(35));
        // Lệch cả dãy khung đi một khung: điểm nắm không còn trùng socket.
        let mut shifted = wf.clone();
        for f in shifted.iter_mut() {
            f.frame += 1;
        }
        let got = check_world_frames(&c, &world, &shifted[..95]);
        assert!(codes_of(&got).contains(&"PHASE_MISMATCH"));
    }

    #[test]
    fn fix_becomes_a_scoped_world_patch() {
        let (_, world, _) = setup();
        let base = crate::canon::digest_of(&world.take).unwrap();
        let patch = fix_to_patch(&fix(), &world, Some(base.clone()));
        assert_eq!(patch.range.to_frames(world.fps).unwrap(), (12, 36));
        assert!(matches!(
            &patch.op,
            PatchOp::OffsetPropArc { prop, axis, delta }
                if prop == "box" && *axis == Vec3::Z && (*delta - 0.045).abs() < 1e-15
        ));
        assert!(validate::validate_patch(&patch, &world.take, &base).is_empty());
        // Chạm khoảng khóa [0,12) của đường hộp.
        let mut locked = fix();
        locked.scope = [10, 17];
        let p = fix_to_patch(&locked, &world, Some(base.clone()));
        let got = validate::validate_patch(&p, &world.take, &base);
        assert_eq!(codes_of(&got), vec!["PATCH_LOCKED"], "{got:#?}");
        assert_eq!(got[0].range.unwrap().to_frames(world.fps).unwrap(), (10, 12));
        // Base cũ.
        let stale = crate::canon::digest_bytes(b"revision khac");
        let got = validate::validate_patch(&patch, &world.take, &stale);
        assert_eq!(codes_of(&got), vec!["PATCH_STALE"]);
        let pending = fix_to_patch(&fix(), &world, None);
        let got = validate::validate_patch(&pending, &world.take, &base);
        assert_eq!(codes_of(&got), vec!["PATCH_BASE_PENDING"]);
    }

    /// Dịch tâm hộp ở đúng một khung: điểm nắm của cả hai tay lệch khỏi socket đúng bằng độ dịch.
    #[test]
    fn contact_residual_is_measured_per_frame_against_the_threshold() {
        let (c, world, frames) = setup();
        let shifted = |delta: f64| {
            let mut wf = frames_to_world(&world.map, &frames);
            let f = wf.iter_mut().find(|f| f.frame == 40).unwrap();
            assert_eq!(f.grips, vec!["A", "B"]);
            f.box_center = f.box_center + Vec3::X * delta;
            check_world_frames(&c, &world, &wf)
        };
        // Dưới ngưỡng: không báo. Ngưỡng là WORLD_EPS (so sánh `≤`).
        assert_eq!(shifted(0.5 * WORLD_EPS), vec![]);
        assert_eq!(shifted(-0.5 * WORLD_EPS), vec![]);
        // Trên ngưỡng: mỗi tay một lỗi, đúng khung, đúng khoảng một khung, kèm số đo.
        for delta in [2.0 * WORLD_EPS, -2.0 * WORLD_EPS, 0.003] {
            let got = shifted(delta);
            assert_eq!(got.len(), 2, "{got:#?}");
            for (issue, arm) in got.iter().zip(["A", "B"]) {
                assert_eq!(issue.code, codes::CONTACT_RESIDUAL);
                assert_eq!(issue.ids, vec![arm]);
                assert_eq!(issue.worst_frame, Some(40));
                assert_eq!(issue.range.unwrap().to_frames(world.fps).unwrap(), (40, 41));
                let measured: f64 = issue.evidence[0]
                    .strip_prefix("max=")
                    .and_then(|e| e.split(' ').next())
                    .and_then(|e| e.parse().ok())
                    .unwrap();
                assert!((measured - delta.abs()).abs() < 1e-12, "{}", issue.evidence[0]);
                assert!(issue.evidence[0].ends_with("frames=1"));
            }
        }
        // Lệch kéo dài nhiều khung: một lỗi cho mỗi tay, khung tệ nhất là khung lệch nhiều nhất.
        let mut wf = frames_to_world(&world.map, &frames);
        for f in wf.iter_mut().filter(|f| (40..44).contains(&f.frame)) {
            f.box_center = f.box_center + Vec3::X * (0.001 * (f.frame - 39) as f64);
        }
        let got = check_world_frames(&c, &world, &wf);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].worst_frame, Some(43));
        assert_eq!(got[0].range.unwrap().to_frames(world.fps).unwrap(), (40, 44));
    }

    /// Chốt tọa độ ảnh của hộp qua camera mẫu: phép chiếu dùng chung phải cho đúng pixel liên tục
    /// (gốc trên-trái, Y xuống) và độ sâu dọc trục quang.
    #[test]
    fn box_projects_to_pinned_pixels_through_the_sample_cameras() {
        let (_, world, _) = setup();
        let shots = world.shots();
        for frame in [0, 36, 47, 48, 95] {
            let tick = world.fps.frame_to_tick(frame);
            let shot = shots.iter().find(|s| s.range.contains(tick)).unwrap();
            let pose = shot.camera.at(tick).unwrap();
            let center = world.prop_transform(frame).unwrap().translation;
            let got = pose.project(center).unwrap();
            // s01: 1080 px / 1,6 m = 675 px/m, tâm ảnh ở z = 0,4; s02: 1200 px/m, z = 0,35.
            let (scale, z0) = if frame < 40 { (675.0, 0.4) } else { (1200.0, 0.35) };
            let want = [960.0 + center.x * scale, 540.0 - (center.z - z0) * scale];
            assert!((got.px[0] - want[0]).abs() < 1e-9, "khung {frame}: {got:?}");
            assert!((got.px[1] - want[1]).abs() < 1e-9, "khung {frame}: {got:?}");
            assert!((got.depth - 5.0).abs() < 1e-9 && pose.in_frame(&got), "khung {frame}");
        }
        // Khung 36 trong s01: hộp ở giữa hai người, x = 0, z = 0,35.
        let tick = world.fps.frame_to_tick(36);
        let pose = shots[0].camera.at(tick).unwrap();
        let got = pose.project(world.prop_transform(36).unwrap().translation).unwrap();
        assert!((got.px[0] - 960.0).abs() < 1e-9 && (got.px[1] - 573.75).abs() < 1e-9, "{got:?}");
        // Với camera mẫu, +X thế giới sang phải ảnh và +Z thế giới lên trên ảnh (v giảm).
        let a = pose.project(Vec3::new(0.1, world.map.plane_y, 0.5)).unwrap();
        let b = pose.project(Vec3::new(0.2, world.map.plane_y, 0.6)).unwrap();
        assert!(b.px[0] > a.px[0] && b.px[1] < a.px[1]);
        // Xem 540p: cùng điểm, tọa độ co đúng một nửa.
        let half = shots[0]
            .camera
            .scaled_to(ImageSize {
                width: 960,
                height: 540,
            })
            .unwrap();
        let small = half.at(tick).unwrap().project(Vec3::new(0.1, world.map.plane_y, 0.5)).unwrap();
        assert!((small.px[0] - a.px[0] / 2.0).abs() < 1e-9 && (small.px[1] - a.px[1] / 2.0).abs() < 1e-9);
    }

    #[test]
    fn sample_shots_cut_after_frame_39() {
        let (_, world, _) = setup();
        let shots = world.shots();
        assert_eq!(shots.len(), 2);
        assert_eq!(shots[0].range.to_frames(world.fps).unwrap(), (0, 40));
        assert_eq!(shots[1].range.to_frames(world.fps).unwrap(), (40, 96));
        let cam = shots[0].camera.keys[0].transform;
        // Camera nhìn −Z cục bộ = +Y thế giới; phải ảnh +X; trên ảnh +Z.
        assert!(cam.rotation.rotate(-Vec3::Z).distance(Vec3::Y) < 1e-12);
        assert!(cam.rotation.rotate(Vec3::X).distance(Vec3::X) < 1e-12);
        assert!(cam.rotation.rotate(Vec3::Y).distance(Vec3::Z) < 1e-12);
        assert_eq!(shots[0].layer_order[0].range.to_frames(world.fps).unwrap(), (36, 40));
        assert_eq!(shots[1].layer_order[0].range.to_frames(world.fps).unwrap(), (40, 48));
        let issues = validate::validate_shots(&shots, world.take.range, Some(&world.take));
        assert!(issues.is_empty(), "{issues:#?}");
    }

    #[test]
    fn bad_fixture_inputs_are_rejected() {
        let mut c = transfer();
        c.fps = 23.976;
        assert_eq!(
            build_world(&c, &DiagramMap::declared()).unwrap_err().code,
            "FPS_UNSUPPORTED"
        );
        let mut c = transfer();
        c.fps = 60.0;
        assert_eq!(
            build_world(&c, &DiagramMap::declared()).unwrap_err().code,
            "FPS_UNSUPPORTED"
        );
        let mut c = transfer();
        c.arms.a.transition = 20.5;
        assert_eq!(
            build_world(&c, &DiagramMap::declared()).unwrap_err().code,
            "TICK_OFF_FRAME"
        );
        let bad = DiagramMap {
            meters_per_unit: 0.0,
            plane_y: 0.0,
        };
        assert_eq!(build_world(&transfer(), &bad).unwrap_err().code, "UNIT_MISMATCH");
        let mut c = transfer();
        c.arms.b.grip[0] = 48;
        assert_eq!(
            build_world(&c, &DiagramMap::declared()).unwrap_err().code,
            "NO_SHARED_GRIP"
        );
    }
}
