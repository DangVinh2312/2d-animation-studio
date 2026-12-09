//! Cảnh thử dựng bằng hàm tham số (E04): T01 (đi tới, dừng, đi lùi có chủ đích) và T03 (hai người
//! trao hộp) trên hai tỷ lệ cơ thể, cùng các biến thể lỗi.
//!
//! Mọi cảnh dựng từ [`Proportions`]; KHÔNG chép tọa độ giữa hai tỷ lệ. Vị trí đứng, đường hộp và
//! đích tay của T03 suy từ tầm với khai báo của chính nhân vật (bố cục sơ đồ `transfer` đo bằng
//! đơn vị chiều dài cánh tay trên); bước chân của T01 suy từ `H` và chiều dài chân. Biến thể "chép
//! tọa độ người cao sang chibi" ([`HandoffOptions::layout`]) có mặt để chứng minh ca đó bị bắt.
//!
//! Quy ước như mọi nơi: mét, Z lên, nhân vật nghỉ nhìn +Y, +X là bên phải cơ thể; tên khớp và
//! socket mang hậu tố `.L`/`.R`.
use super::lab::{self, Transfer};
use super::world::lab_style;
use crate::clock::{Fps, Tick, TickRange};
use crate::ids::{DocRef, SocketRef};
use crate::issue::{codes, Issue};
use crate::library::Library;
use crate::math::{Quat, Transform, Vec3};
use crate::model::{
    ActorTrack, Approval, BodySide, Bone, BoxShape, Character, Contact, ContactMode,
    ContactTolerance, FingerZone, FootPart, FootSpec, HipAdjust, HybridCamera, HybridShot,
    ImageSize, Interp, JointLimit, Limb, LimbChain, Lock, LockTarget, MirrorPolicy, PoseKey,
    Projection, Prop, PropDriver, PropDriverSpan, PropSocket, PropSocketKind, PropTrack, RestFace,
    Socket, Stage, Style, SupportSpan, Surface, SurfaceRef, Take, TakeEvent, TargetKey,
    TargetSpace, TransformKey, TravelIntent, TravelSpan,
};
use crate::solve::ik::distance_at;
use crate::solve::{solve_limb, BendState, LimbBase, LimbGoal, LimbRig, Pose};

/// ID đạo cụ hộp của T03.
pub const BOX: &str = "box";
/// ID mặt sàn của sân khấu.
pub const FLOOR: &str = "floor";
/// Nửa bề rộng hộp (mét): cùng một hộp vật lý cho mọi tỷ lệ, bằng `32` đơn vị sơ đồ của bố cục
/// người cao (cánh tay trên 0,30 m ứng với 94 đơn vị).
pub const BOX_HALF_WIDTH: f64 = 32.0 * 0.30 / 94.0;
/// Nửa chiều cao hộp (mét), `19` đơn vị sơ đồ của bố cục người cao.
pub const BOX_HALF_HEIGHT: f64 = 19.0 * 0.30 / 94.0;

/// Miền gập/duỗi cổ tay (độ): duỗi 70°, gập 80° (biên độ giải phẫu thường gặp).
pub const WRIST_FLEX_DEG: [f64; 2] = [-70.0, 80.0];
/// Miền lệch cổ tay (độ): lệch trụ 35°, lệch quay 20°.
pub const WRIST_DEV_DEG: [f64; 2] = [-35.0, 20.0];
/// Cổ tay gần như không xoắn được; xoắn thuộc về cẳng tay.
pub const WRIST_TWIST_DEG: [f64; 2] = [-5.0, 5.0];
/// Sấp/ngửa cẳng tay quanh tư thế trung tính (độ).
pub const FOREARM_TWIST_DEG: [f64; 2] = [-85.0, 85.0];

/// Tỷ lệ cơ thể của rig dựng cảnh. Mọi số đo theo mét, trong hệ nhân vật ở tư thế nghỉ.
#[derive(Debug, Clone, PartialEq)]
pub struct Proportions {
    pub name: &'static str,
    /// Chiều cao đứng `H`.
    pub height: f64,
    pub shoulder_z: f64,
    pub shoulder_half: f64,
    pub upper_arm: f64,
    pub forearm: f64,
    /// Khoảng từ tâm cổ tay tới mốc lòng bàn tay (socket `grip`).
    pub hand: f64,
    pub hip_half: f64,
    pub thigh: f64,
    pub shin: f64,
    /// Góc gập gối ở tư thế nghỉ (độ); gối nhô ra trước.
    pub knee_rest_deg: f64,
    /// Chiều cao tâm cổ chân trên sàn.
    pub ankle_z: f64,
    pub heel_back: f64,
    pub toe_fwd: f64,
    /// Miền chỉnh hông `±` (hệ nhân vật).
    pub hip_max_offset: Vec3,
}

impl Proportions {
    /// Người cao nét mực, `H = 1,65 m`. Cẳng tay/cánh tay trên = 85/94 như sơ đồ `transfer`.
    pub fn ink_tall() -> Proportions {
        Proportions {
            name: "ink_tall",
            height: 1.65,
            shoulder_z: 1.36,
            shoulder_half: 0.18,
            upper_arm: 0.30,
            forearm: 0.30 * 85.0 / 94.0,
            hand: 0.07,
            hip_half: 0.09,
            thigh: 0.40,
            shin: 0.385,
            knee_rest_deg: 12.0,
            ankle_z: 0.08,
            heel_back: 0.05,
            toe_fwd: 0.17,
            hip_max_offset: Vec3::new(0.03, 0.03, 0.05),
        }
    }

    /// Chibi, `H = 1,10 m`, đầu lớn, tay chân ngắn.
    pub fn chibi() -> Proportions {
        Proportions {
            name: "chibi",
            height: 1.10,
            shoulder_z: 0.66,
            shoulder_half: 0.13,
            upper_arm: 0.17,
            forearm: 0.17 * 85.0 / 94.0,
            hand: 0.045,
            hip_half: 0.07,
            thigh: 0.20,
            shin: 0.19,
            knee_rest_deg: 12.0,
            ankle_z: 0.05,
            heel_back: 0.035,
            toe_fwd: 0.10,
            hip_max_offset: Vec3::new(0.02, 0.02, 0.03),
        }
    }

    /// Chiều cao khớp hông (gốc chân) trên sàn ở tư thế nghỉ.
    pub fn hip_z(&self) -> f64 {
        self.ankle_z + distance_at(self.thigh, self.shin, self.knee_rest_deg)
    }

    /// Tầm với của tay (cánh tay trên + cẳng tay).
    pub fn reach(&self) -> f64 {
        self.upper_arm + self.forearm
    }
}

fn s(side: BodySide, name: &str) -> String {
    format!("{name}.{}", side.suffix())
}

/// Rig sinh học hai chân của cảnh thử: gốc → hông → ngực → đầu, hai tay buông thẳng, hai chân gập
/// nhẹ ở gối, socket gót/đế/mũi trên cổ chân và socket nắm dưới cổ tay. Mọi `rest.rotation` là đơn
/// vị nên vị trí nghỉ trong hệ nhân vật là tổng các `rest.translation`.
pub fn biped(id: &str, p: &Proportions, handedness: BodySide) -> Character {
    let bone = |id: String, parent: Option<String>, t: Vec3| Bone {
        id,
        parent,
        rest: Transform::from_translation(t),
    };
    let hip_z = p.hip_z();
    let d = hip_z - p.ankle_z;
    // Góc giữa đùi và đường hông–cổ chân, để cổ chân nằm thẳng dưới hông.
    let cos_a = (p.thigh * p.thigh + d * d - p.shin * p.shin) / (2.0 * p.thigh * d);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();
    let knee = Vec3::new(0.0, p.thigh * sin_a, -p.thigh * cos_a);
    let mut bones = vec![
        bone("root".into(), None, Vec3::ZERO),
        bone("hips".into(), Some("root".into()), Vec3::new(0.0, 0.0, hip_z)),
        bone(
            "chest".into(),
            Some("hips".into()),
            Vec3::new(0.0, 0.0, p.shoulder_z - hip_z),
        ),
        bone(
            "head".into(),
            Some("chest".into()),
            Vec3::new(0.0, 0.0, 0.3 * (p.height - p.shoulder_z)),
        ),
    ];
    let mut sockets = Vec::new();
    let mut limbs = Vec::new();
    let mut joint_limits = Vec::new();
    let mut feet = Vec::new();
    for side in [BodySide::Left, BodySide::Right] {
        let x = side.sign();
        bones.push(bone(
            s(side, "shoulder"),
            Some("chest".into()),
            Vec3::new(x * p.shoulder_half, 0.0, 0.0),
        ));
        bones.push(bone(
            s(side, "elbow"),
            Some(s(side, "shoulder")),
            Vec3::new(0.0, 0.0, -p.upper_arm),
        ));
        bones.push(bone(
            s(side, "wrist"),
            Some(s(side, "elbow")),
            Vec3::new(0.0, 0.0, -p.forearm),
        ));
        bones.push(bone(
            s(side, "hip"),
            Some("hips".into()),
            Vec3::new(x * p.hip_half, 0.0, 0.0),
        ));
        bones.push(bone(s(side, "knee"), Some(s(side, "hip")), knee));
        bones.push(bone(
            s(side, "ankle"),
            Some(s(side, "knee")),
            Vec3::new(0.0, 0.0, -d) - knee,
        ));
        let socket = |id: String, parent: String, offset: Vec3| Socket {
            id,
            parent,
            offset,
            rotation: Quat::IDENTITY,
        };
        sockets.push(socket(
            s(side, "grip"),
            s(side, "wrist"),
            Vec3::new(0.0, 0.0, -p.hand),
        ));
        sockets.push(socket(
            s(side, "heel"),
            s(side, "ankle"),
            Vec3::new(0.0, -p.heel_back, -p.ankle_z),
        ));
        sockets.push(socket(
            s(side, "sole"),
            s(side, "ankle"),
            Vec3::new(0.0, 0.5 * (p.toe_fwd - p.heel_back), -p.ankle_z),
        ));
        sockets.push(socket(
            s(side, "toe"),
            s(side, "ankle"),
            Vec3::new(0.0, p.toe_fwd, -p.ankle_z),
        ));
        let (arm, leg) = match side {
            BodySide::Left => (LimbChain::ArmLeft, LimbChain::LegLeft),
            BodySide::Right => (LimbChain::ArmRight, LimbChain::LegRight),
        };
        limbs.push(Limb {
            chain: arm,
            joints: [s(side, "shoulder"), s(side, "elbow"), s(side, "wrist")],
            lengths: [p.upper_arm, p.forearm],
            flex_deg: [0.0, 150.0],
            // Khuỷu hướng xuống và ra sau lưng, như rig của bộ khởi động.
            pole: Vec3::new(0.0, -0.6, -0.8),
        });
        limbs.push(Limb {
            chain: leg,
            joints: [s(side, "hip"), s(side, "knee"), s(side, "ankle")],
            lengths: [p.thigh, p.shin],
            flex_deg: [0.0, 150.0],
            // Gối nhô ra trước, hơi lên trên; pole phải là vector đơn vị (`UNIT_VECTORS`).
            pole: Vec3::new(0.0, 1.0, 0.1)
                .normalized()
                .unwrap_or(Vec3::Y),
        });
        joint_limits.push(JointLimit::Hinge {
            joint: s(side, "elbow"),
            axis: Vec3::X,
            range_deg: [0.0, 150.0],
        });
        joint_limits.push(JointLimit::Hinge {
            joint: s(side, "knee"),
            axis: -Vec3::X,
            range_deg: [0.0, 150.0],
        });
        // Sấp/ngửa cẳng tay đo ở khuỷu quanh trục cẳng tay, quanh tư thế trung tính (ngón cái ra
        // trước khi tay buông).
        joint_limits.push(JointLimit::Twist {
            joint: s(side, "elbow"),
            axis: -Vec3::Z,
            range_deg: FOREARM_TWIST_DEG,
        });
        // Cổ tay: trục bàn tay −Z cục bộ, ngón cái +Y, lòng bàn tay hướng vào thân (−X·bên). Gập
        // (về phía lòng) là xoay quanh +Y với tay phải, −Y với tay trái; lệch quay (về ngón cái)
        // là xoay quanh +X ở cả hai bên.
        joint_limits.push(JointLimit::Swing {
            joint: s(side, "wrist"),
            twist_axis: -Vec3::Z,
            flex_axis: Vec3::Y * side.sign(),
            dev_axis: Vec3::X,
            flex_deg: WRIST_FLEX_DEG,
            dev_deg: WRIST_DEV_DEG,
            twist_deg: WRIST_TWIST_DEG,
        });
        feet.push(FootSpec {
            side,
            heel: Some(s(side, "heel")),
            sole: Some(s(side, "sole")),
            toe: Some(s(side, "toe")),
        });
    }
    Character {
        id: id.to_string(),
        version: 1,
        skeleton_version: format!("hybrid-biped-{}@1", p.name),
        height: p.height,
        style: DocRef::new(super::world::LAB_STYLE, 1),
        identity: Vec::new(),
        mirror_policy: MirrorPolicy::Forbid,
        handedness: Some(handedness),
        bones,
        limbs,
        joint_limits,
        sockets,
        feet,
        hip_adjust: Some(HipAdjust {
            bone: "hips".into(),
            max_offset: p.hip_max_offset,
        }),
        view_frames: Vec::new(),
        eyes: None,
        views: Vec::new(),
        correctives: Vec::new(),
        approval: Approval::Draft,
    }
}

/// Hộp trao tay: hai socket nắm ở hai mặt bên `±X`, mặt tựa dưới đáy.
pub fn box_prop(half_width: f64, half_height: f64) -> Prop {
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
            half_extents: Vec3::new(half_width * 0.25, half_width, half_height),
        },
        layers: vec!["fingers.front".to_string()],
    };
    Prop {
        id: BOX.to_string(),
        version: 1,
        label: "Hộp của cảnh trao hộp".to_string(),
        front: -Vec3::Y,
        up: Vec3::Z,
        collision: BoxShape {
            center: Vec3::ZERO,
            half_extents: Vec3::new(half_width, half_width, half_height),
        },
        sockets: vec![
            socket("left", -half_width, BodySide::Right),
            socket("right", half_width, BodySide::Left),
        ],
        finger_zones: vec![zone("left", -half_width), zone("right", half_width)],
        rest_faces: vec![RestFace {
            id: "bottom".to_string(),
            frame: Transform::new(
                Vec3::new(0.0, 0.0, -half_height),
                Quat::new(1.0, 0.0, 0.0, 0.0),
            ),
            half_extents: [half_width, half_width],
        }],
        hinges: Vec::new(),
        views: Vec::new(),
        approval: Approval::Draft,
    }
}

fn floor_stage() -> Stage {
    Stage {
        surfaces: vec![Surface {
            id: FLOOR.to_string(),
            frame: Transform::IDENTITY,
            half_extents: None,
        }],
    }
}

fn floor() -> SurfaceRef {
    SurfaceRef {
        owner: None,
        surface: FLOOR.to_string(),
    }
}

fn camera_shot(
    id: &str,
    range: TickRange,
    eye: Vec3,
    target: Vec3,
    height: f64,
    keys_end: Option<(Tick, Vec3)>,
) -> HybridShot {
    let mut keys = vec![TransformKey {
        tick: range.start,
        transform: Transform::look_at(eye, target, Vec3::Z).unwrap_or(Transform::IDENTITY),
        interp: Interp::Linear,
    }];
    if let Some((tick, end)) = keys_end {
        keys.push(TransformKey {
            tick,
            transform: Transform::look_at(end, end + (target - eye), Vec3::Z)
                .unwrap_or(Transform::IDENTITY),
            interp: Interp::Hold,
        });
    }
    HybridShot {
        id: id.to_string(),
        range,
        camera: HybridCamera {
            id: format!("{id}.camera"),
            version: 1,
            image: ImageSize {
                width: 1920,
                height: 1080,
            },
            projection: Projection::Orthographic {
                height,
                near: 0.1,
                far: 30.0,
            },
            keys,
        },
        axis: None,
        look_at: None,
        layer_order: Vec::new(),
        exposure: Vec::new(),
        note: String::new(),
    }
}

// =============================================================================================
// T03: hai người trao hộp.

/// Tùy chọn của T03; mặc định là cảnh đúng.
#[derive(Debug, Clone, PartialEq)]
pub struct HandoffOptions {
    /// Khung Lan nhả hộp (hết tiếp xúc `grip.A`). Đúng: 48.
    pub a_release: i64,
    /// Khung của sự kiện `contact.end` khai báo cho `grip.A`. Đúng: 48.
    pub end_event: i64,
    /// Dời mọi khóa đích của tay dẫn Minh trong `[48, 96)` (lỗi hộp nhảy tại biên đổi nguồn).
    pub minh_offset: Vec3,
    /// Tay Lan sau khi nhả đi qua đúng đường thẳng vai–pole (ca pole gần suy biến).
    pub pole_pass: bool,
    /// Lấy tọa độ (vị trí đứng, đường hộp, đích tay) từ tỷ lệ này thay vì của chính nhân vật: ca
    /// lỗi "chép tọa độ người cao sang chibi".
    pub layout: Option<Proportions>,
    /// Ca cài lỗi "cổ tay gãy": dữ liệu nắm cũ — cổ tay khóa theo socket ở hai mặt đầu `±X` của
    /// hộp với hướng đơn vị, nên bàn tay luôn chĩa thẳng xuống, gập 95–116° so với cẳng tay.
    pub grip_hand_down: bool,
}

impl Default for HandoffOptions {
    fn default() -> Self {
        HandoffOptions {
            a_release: 48,
            end_event: 48,
            minh_offset: Vec3::ZERO,
            pole_pass: false,
            layout: None,
            grip_hand_down: false,
        }
    }
}

/// Khe giữa lòng bàn tay và mặt hộp khi nắm (mét).
pub const PALM_GAP: f64 = 0.01;
/// Chiều dài từ cổ tay tới đầu ngón, theo đơn vị `Proportions::hand` (cùng hình bàn tay của bộ
/// tranh thử).
pub const FINGER_REACH: f64 = 1.65;
/// Nửa bề rộng bàn tay theo đơn vị `hand`.
pub const HAND_HALF_WIDTH: f64 = 0.5;
/// ID socket nắm ở mặt trước (`−Y`) của hộp cho tay phải (nửa trái hộp) và tay trái (nửa phải).
pub const FRONT_LEFT: &str = "front.left";
pub const FRONT_RIGHT: &str = "front.right";

/// Ánh xạ sơ đồ `transfer` → thế giới của T03: `(x, y) → (x·scale, 0, y·scale + z0)`. `scale` là
/// chiều dài cánh tay trên chia 94 đơn vị; `z0` đặt vai (y = 115) đúng độ cao vai của rig.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub scale: f64,
    pub z0: f64,
}

impl Placement {
    pub fn of(p: &Proportions) -> Placement {
        let scale = p.upper_arm / 94.0;
        Placement {
            scale,
            z0: p.shoulder_z - 115.0 * scale,
        }
    }

    pub fn point(&self, q: [f64; 2]) -> Vec3 {
        Vec3::new(q[0] * self.scale, 0.0, q[1] * self.scale + self.z0)
    }
}

/// Cảnh T03 đã dựng.
#[derive(Debug, Clone, PartialEq)]
pub struct HandoffScene {
    pub proportions: Proportions,
    pub placement: Placement,
    pub take: Take,
    pub characters: Vec<Character>,
    pub prop: Prop,
    pub style: Style,
    /// Hai shot trên CÙNG take: trung cảnh `[0, 40)` và cận tay `[40, 96)` (cắt sau khung 39).
    pub shots: Vec<HybridShot>,
    /// Cách hai tay nắm hộp (đã suy từ IK của chính rig khi dựng cảnh).
    pub grips: Vec<HandGrip>,
    /// Độ dời của tâm hộp so với điểm hộp của sơ đồ đã đổi đơn vị.
    pub box_offset: Vec3,
}

impl HandoffScene {
    pub fn library(&self) -> Library {
        Library {
            characters: self.characters.clone(),
            props: vec![self.prop.clone()],
            styles: vec![self.style.clone()],
            ..Library::default()
        }
    }
}

/// Cách một tay nắm hộp trong T03.
#[derive(Debug, Clone, PartialEq)]
pub struct HandGrip {
    pub actor: String,
    /// Socket của hộp mà socket nắm của tay khóa vào.
    pub prop_socket: String,
    /// Hướng thế giới của hệ cổ tay khi nắm (hộp không xoay nên cũng là hướng trong hệ hộp).
    pub grip_rotation: Quat,
    /// Hướng thế giới của hệ cổ tay ở tư thế nghỉ của đích IK (cổ tay trung tính so với cẳng tay).
    pub rest_rotation: Quat,
    /// Hướng trục bàn tay (cổ tay → mốc nắm) khi nắm, thế giới.
    pub hand_axis: Vec3,
    /// Độ lệch độ cao (mét) của cổ tay so với điểm nắm của sơ đồ để hai bàn tay không chồng nhau.
    pub stagger: f64,
}

/// T03 đúng trên tỷ lệ `p`.
pub fn t03_handoff(p: &Proportions) -> Result<HandoffScene, Issue> {
    t03_with(p, &HandoffOptions::default())
}

struct HandRole {
    actor: &'static str,
    arm: &'static str,
    side: BodySide,
    chain: LimbChain,
    /// Hướng nhìn theo X thế giới.
    facing_x: f64,
    /// Socket hai mặt đầu của hộp (dữ liệu nắm cũ, ca lỗi `grip_hand_down`).
    end_socket: &'static str,
    /// Socket mặt trước của hộp.
    front_socket: &'static str,
    /// Dấu X của nửa hộp mà tay này nắm.
    sign: f64,
}

const HANDOFF_ROLES: [HandRole; 2] = [
    HandRole {
        actor: "lan",
        arm: "A",
        side: BodySide::Right,
        chain: LimbChain::ArmRight,
        facing_x: 1.0,
        end_socket: "left",
        front_socket: FRONT_LEFT,
        sign: -1.0,
    },
    HandRole {
        actor: "minh",
        arm: "B",
        side: BodySide::Left,
        chain: LimbChain::ArmLeft,
        facing_x: -1.0,
        end_socket: "right",
        front_socket: FRONT_RIGHT,
        sign: 1.0,
    },
];

fn key(fps: Fps, frame: i64, position: Vec3, rotation: Option<Quat>, interp: Interp) -> TargetKey {
    TargetKey {
        tick: fps.frame_to_tick(frame),
        position,
        rotation,
        interp,
    }
}

fn fixture_issue(message: impl Into<String>) -> Issue {
    Issue::block(codes::BAD_VALUE, message).id("fixture")
}

/// Hướng cổ tay trung tính dọc trục `axis`: trục bàn tay (−Z cục bộ) theo `axis`, ngón cái (+Y
/// cục bộ) hướng lên gần +Z thế giới nhất.
fn neutral_along(axis: Vec3) -> Option<Quat> {
    let a = axis.normalized()?;
    let z = -a;
    let y = (Vec3::Z - a * Vec3::Z.dot(a)).normalized()?;
    Quat::from_axes(y.cross(z), y, z)
}

/// Giải IK tay `chain` của `character` (root `root`, mọi khớp khác ở tư thế nghỉ) để cổ tay tới
/// `target`; trả (vị trí khuỷu, hướng thế giới của cổ tay khi cổ tay trung tính so với cẳng tay).
fn arm_at(
    character: &Character,
    chain: LimbChain,
    root: &Transform,
    target: Vec3,
) -> Result<(Vec3, Quat), Issue> {
    let rig = LimbRig::from_character(character, chain)?;
    let mut pose = Pose::new();
    let base = LimbBase::of(character, &rig, root, &pose)?;
    let sol = solve_limb(&rig, &base, &LimbGoal::position("fixture.arm", target), None)
        .map_err(|e| e.to_issue())?;
    sol.apply_to(&rig, &mut pose);
    let elbow = crate::solve::bone_world(character, root, &pose, &rig.joints[1])?;
    let wrist = crate::solve::bone_world(character, root, &pose, &rig.joints[2])?;
    Ok((elbow.translation, wrist.rotation))
}

/// Khóa đích mỗi khung dọc đường `path` (khóa chỉ có vị trí): hướng cổ tay đi từ `grip` về hướng
/// trung tính theo cẳng tay (cổ tay cục bộ = đơn vị) của lời giải IK nối tiếp tại khung đó, trộn
/// smoothstep trong `blend` khung đầu.
fn neutral_path(
    character: &Character,
    chain: LimbChain,
    root: &Transform,
    fps: Fps,
    path: &[TargetKey],
    grip: Quat,
    blend: i64,
) -> Result<Vec<TargetKey>, Issue> {
    let rig = LimbRig::from_character(character, chain)?;
    let (Some(first), Some(last)) = (path.first(), path.last()) else {
        return Ok(Vec::new());
    };
    let (f0, f1) = (
        fps.tick_to_frame(first.tick).unwrap_or(0),
        fps.tick_to_frame(last.tick).unwrap_or(0),
    );
    let mut prev: Option<BendState> = None;
    let mut keys = Vec::new();
    for f in f0..=f1 {
        let (position, _) = crate::model::track::sample_target_pose(path, fps.frame_to_tick(f))
            .ok_or_else(|| fixture_issue("Đường đích rỗng"))?;
        let mut pose = Pose::new();
        let base = LimbBase::of(character, &rig, root, &pose)?;
        let sol = solve_limb(&rig, &base, &LimbGoal::position("fixture.path", position), prev.as_ref())
            .map_err(|e| e.to_issue())?;
        prev = Some(sol.ik.state);
        sol.apply_to(&rig, &mut pose);
        let neutral = crate::solve::bone_world(character, root, &pose, &rig.joints[2])?.rotation;
        let u = if blend > 0 {
            ((f - f0) as f64 / blend as f64).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let e = Interp::Smoothstep.ease(u);
        let interp = if f == f1 { Interp::Hold } else { Interp::Linear };
        keys.push(key(fps, f, position, Some(grip.slerp(neutral, e)), interp));
    }
    Ok(keys)
}

/// T03 trên tỷ lệ `p` với tùy chọn lỗi.
///
/// Dựng từ `fixtures/lab/transfer.json` nhưng là take 3D đầy đủ: hai nhân vật toàn thân, hai bàn
/// chân khóa đế suốt take, hộp theo đường vật `[0, 48)` rồi do tay trái Minh dẫn `[48, 96)`, cùng
/// nắm `[36, 48)`, Lan nhả ở 48. Tiếp xúc khóa CẢ HƯỚNG (`lock_pose`).
///
/// Cách nắm: mỗi người áp lòng bàn tay lên mặt hộp ở phía tay mình — với cả tay phải Lan (nhìn
/// +X) lẫn tay trái Minh (nhìn −X) đó là mặt `−Y` của hộp — ngón tay chạy tiếp theo cẳng tay về
/// phía giữa hộp, ngón cái lên, cổ tay trung tính. Hướng cẳng tay lấy từ IK của chính rig tại
/// điểm nắm của sơ đồ (khung giữa khoảng cùng nắm), không dùng hằng số; hộp lùi ra sau `nửa bề
/// rộng + khe` để cổ tay vẫn đúng điểm nắm của sơ đồ. Khi đầu ngón hai tay chạm nhau ở giữa hộp
/// (tỷ lệ dài), hai bàn tay lệch độ cao `±nửa bề rộng bàn tay` (Lan trên, Minh dưới).
pub fn t03_with(p: &Proportions, opt: &HandoffOptions) -> Result<HandoffScene, Issue> {
    let c: Transfer = crate::fixture::transfer();
    lab::run(&c, None).map_err(|e| e.to_issue())?;
    let fps = Fps::F24;
    let n = c.frames;
    let full = TickRange::from_frames(fps, 0, n);
    let layout = opt.layout.as_ref().unwrap_or(p);
    let place = Placement::of(layout);
    let hand = p.hand;
    let hw = BOX_HALF_WIDTH;
    // Điểm hộp của sơ đồ đã đổi đơn vị.
    let lab_box = |f: i64| -> Result<Vec3, Issue> {
        Ok(place.point(lab::box_at(&c, None, f).map_err(|e| e.to_issue())?))
    };
    let shared = c.arms.b.grip[0];
    let switch = c.arms.a.grip[1];
    if !(0 < opt.a_release && opt.a_release <= switch) {
        return Err(fixture_issue("Khung nhả của Lan phải nằm trong (0, 48]"));
    }
    // Nhân vật và root của hai người.
    let mut setups = Vec::new();
    for role in &HANDOFF_ROLES {
        let arm = c
            .arms
            .get(role.arm)
            .ok_or_else(|| fixture_issue("Fixture thiếu tay"))?;
        let character = biped(role.actor, p, role.side);
        let rotation = Quat::from_yaw_deg(-90.0 * role.facing_x);
        let shoulder = place.point(arm.shoulder);
        // Vai của tay diễn nằm trong mặt phẳng y = 0, gốc nhân vật trên sàn.
        let local = Vec3::new(role.side.sign() * p.shoulder_half, 0.0, 0.0);
        let root_xy = shoulder - rotation.rotate(local);
        let root = Transform::new(Vec3::new(root_xy.x, root_xy.y, 0.0), rotation);
        setups.push((arm, character, rotation, shoulder, root));
    }
    // Cách nắm. Ca lỗi giữ nguyên dữ liệu cũ: socket mặt đầu, hướng đơn vị, hộp hạ `hand`.
    let probe = (shared + switch) / 2;
    let mut grips = Vec::new();
    let delta;
    if opt.grip_hand_down {
        for (role, (_, _, rotation, ..)) in HANDOFF_ROLES.iter().zip(&setups) {
            grips.push(HandGrip {
                actor: role.actor.to_string(),
                prop_socket: role.end_socket.to_string(),
                grip_rotation: Quat::IDENTITY,
                rest_rotation: *rotation,
                hand_axis: -Vec3::Z,
                stagger: 0.0,
            });
        }
        delta = Vec3::new(0.0, 0.0, -hand);
    } else {
        // Hướng cẳng tay tại điểm nắm của sơ đồ (khung giữa khoảng cùng nắm), chiếu lên mặt
        // phẳng XZ (mặt phẳng hai vai và hộp).
        let mut axes = Vec::new();
        for (role, (_, character, _, shoulder, root)) in HANDOFF_ROLES.iter().zip(&setups) {
            let target = lab_box(probe)? + Vec3::X * (role.sign * hw);
            let along = match arm_at(character, role.chain, root, target) {
                Ok((elbow, _)) => target - elbow,
                // Đích ngoài tầm (ca chép tọa độ sai tỷ lệ): lấy hướng vai → đích; bộ giải sẽ
                // báo vô nghiệm ở bước giải take.
                Err(_) => target - *shoulder,
            };
            let a = Vec3::new(along.x, 0.0, along.z)
                .normalized()
                .ok_or_else(|| fixture_issue("Cẳng tay nằm dọc trục nhìn tại điểm nắm"))?;
            axes.push(a);
        }
        // Đầu ngón hai tay vượt qua nhau ở giữa hộp thì lệch độ cao hai bàn tay.
        let tip = |i: usize| HANDOFF_ROLES[i].sign * hw + hand * FINGER_REACH * axes[i].x;
        let stagger = if tip(0) >= tip(1) {
            hand * HAND_HALF_WIDTH
        } else {
            0.0
        };
        delta = Vec3::new(0.0, hw + PALM_GAP, 0.5 * hand * (axes[0].z + axes[1].z));
        for (i, (role, (_, character, _, _, root))) in HANDOFF_ROLES.iter().zip(&setups).enumerate()
        {
            let grip_rotation = neutral_along(axes[i])
                .ok_or_else(|| fixture_issue("Không dựng được hướng nắm"))?;
            let arm = c
                .arms
                .get(role.arm)
                .ok_or_else(|| fixture_issue("Fixture thiếu tay"))?;
            let rest_rotation = arm_at(character, role.chain, root, place.point(arm.rest))
                .map(|(_, q)| q)
                .unwrap_or(grip_rotation);
            grips.push(HandGrip {
                actor: role.actor.to_string(),
                prop_socket: role.front_socket.to_string(),
                grip_rotation,
                rest_rotation,
                hand_axis: axes[i],
                stagger: if i == 0 { stagger } else { -stagger },
            });
        }
    }
    let box_center = |f: i64| -> Result<Vec3, Issue> { Ok(lab_box(f)? + delta) };
    // Cổ tay khi nắm: điểm nắm của sơ đồ (mặt đầu hộp) cộng độ lệch độ cao.
    let wrist = |i: usize, f: i64| -> Result<Vec3, Issue> {
        Ok(lab_box(f)? + Vec3::X * (HANDOFF_ROLES[i].sign * hw) + Vec3::Z * grips[i].stagger)
    };
    let mut characters = Vec::new();
    let mut actors = Vec::new();
    let mut contacts = Vec::new();
    for (i, (role, (arm, character, rotation, shoulder, root))) in
        HANDOFF_ROLES.iter().zip(setups).enumerate()
    {
        let grip = &grips[i];
        let (grip_rot, rest_rot) = (grip.grip_rotation, grip.rest_rotation);
        let rest = place.point(arm.rest);
        let t = arm.transition as i64;
        let mut ik_targets = Vec::new();
        let (grip_start, grip_end) = if role.arm == "A" {
            (0, opt.a_release)
        } else {
            (shared, n)
        };
        if grip_start > 0 {
            ik_targets.push(crate::model::IkTarget {
                id: format!("{}.approach", role.actor),
                chain: role.chain,
                range: TickRange::from_frames(fps, 0, grip_start),
                space: TargetSpace::World,
                // Hướng bàn tay đi từ hướng nghỉ (trung tính theo cẳng tay) tới hướng nắm để tay
                // không xoay giật ở khung bắt đầu nắm.
                keys: vec![
                    key(fps, grip_start - t, rest, Some(rest_rot), Interp::Smoothstep),
                    key(fps, grip_start, wrist(i, grip_start)?, Some(grip_rot), Interp::Hold),
                ],
                pole: None,
                blend_in: Tick(0),
                blend_out: Tick(0),
                priority: 0,
            });
        }
        if role.arm == "A" {
            let r = opt.a_release;
            let start = wrist(i, r - 1)?;
            let keys = if opt.pole_pass {
                // Đi qua đúng đường thẳng vai + pole (hệ thế giới) ở giữa chuyển động.
                let pole = rotation.rotate(Vec3::new(0.0, -0.6, -0.8));
                let through = shoulder + pole * (0.6 * p.reach());
                let path = vec![
                    key(fps, r - 1, start, None, Interp::Smoothstep),
                    key(fps, r - 1 + t, through, None, Interp::Smoothstep),
                    key(fps, r - 1 + t + t / 2, rest, None, Interp::Hold),
                ];
                if opt.grip_hand_down {
                    let half = grip_rot.slerp(rest_rot, 0.5);
                    let mut keys = path;
                    for (k, q) in keys.iter_mut().zip([grip_rot, half, rest_rot]) {
                        k.rotation = Some(q);
                    }
                    keys
                } else {
                    // Khóa từng khung trên đúng đường đó; hướng cổ tay đi từ hướng nắm về hướng
                    // trung tính theo cẳng tay của chính lời giải IK tại mỗi khung (giải nối tiếp
                    // như bộ giải take), nên cổ tay không bị bẻ khi cẳng tay quét qua pole.
                    neutral_path(&character, role.chain, &root, fps, &path, grip_rot, t)?
                }
            } else {
                // Tay rời hộp giữ hướng nắm rồi xoay dần về hướng nghỉ: không giật ở khung nhả.
                vec![
                    key(fps, r - 1, start, Some(grip_rot), Interp::Smoothstep),
                    key(fps, r - 1 + t, rest, Some(rest_rot), Interp::Hold),
                ]
            };
            ik_targets.push(crate::model::IkTarget {
                id: format!("{}.release", role.actor),
                chain: role.chain,
                range: TickRange::from_frames(fps, r, n),
                space: TargetSpace::World,
                keys,
                pole: None,
                blend_in: Tick(0),
                blend_out: Tick(0),
                priority: 0,
            });
        } else {
            // Tay dẫn của Minh: đường cổ tay trùng điểm nắm của sơ đồ (khóa ở các mốc hộp).
            let mut keys = Vec::new();
            let marks: Vec<i64> = c
                .box_keys
                .iter()
                .map(|k| k.0)
                .filter(|f| *f >= switch - 1)
                .collect();
            for (k, f) in marks.iter().enumerate() {
                let interp = if k + 1 == marks.len() {
                    Interp::Hold
                } else {
                    Interp::Smoothstep
                };
                keys.push(key(
                    fps,
                    *f,
                    wrist(i, *f)? + opt.minh_offset,
                    Some(grip_rot),
                    interp,
                ));
            }
            ik_targets.push(crate::model::IkTarget {
                id: format!("{}.carry", role.actor),
                chain: role.chain,
                range: TickRange::from_frames(fps, switch, n),
                space: TargetSpace::World,
                keys,
                pole: None,
                blend_in: Tick(0),
                blend_out: Tick(0),
                priority: 0,
            });
        }
        contacts.push(Contact {
            id: format!("grip.{}", role.arm),
            source: SocketRef::new(role.actor, s(role.side, "grip")),
            target: SocketRef::new(BOX, grip.prop_socket.as_str()),
            range: TickRange::from_frames(fps, grip_start, grip_end),
            mode: ContactMode::LockPose,
            offset: Transform::IDENTITY,
            tolerance: ContactTolerance {
                position: 0.005,
                angle_deg: 5.0,
            },
            priority: 0,
            slide: None,
        });
        let supports = [BodySide::Left, BodySide::Right]
            .into_iter()
            .map(|side| SupportSpan {
                id: format!("{}.stand.{}", role.actor, side.suffix()),
                side,
                part: FootPart::Sole,
                range: full,
                surface: floor(),
                anchor: None,
                tolerance: 0.005,
            })
            .collect();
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
            supports,
            gaze: Vec::new(),
            travel: vec![TravelSpan {
                range: full,
                intent: TravelIntent::InPlace,
                direction: None,
            }],
        });
        characters.push(character);
    }
    let mut box_keys = Vec::new();
    for (f, _, _) in &c.box_keys {
        box_keys.push(TransformKey {
            tick: fps.frame_to_tick(*f),
            transform: Transform::from_translation(box_center(*f)?),
            interp: Interp::Smoothstep,
        });
    }
    let mut prop = box_prop(hw, BOX_HALF_HEIGHT);
    if !opt.grip_hand_down {
        // Socket mặt trước: cổ tay = tâm hộp + offset + R·(0, 0, hand) phải trùng điểm nắm.
        for (role, g) in HANDOFF_ROLES.iter().zip(&grips) {
            let offset = Vec3::X * (role.sign * hw) + Vec3::Z * g.stagger + g.hand_axis * hand
                - delta;
            prop.sockets.push(PropSocket {
                id: g.prop_socket.clone(),
                kind: PropSocketKind::Grip,
                offset,
                rotation: g.grip_rotation,
                hand: Some(role.side),
                hinge: None,
            });
        }
    }
    let event = |id: &str, frame: i64, kind: &str, contact: &str| TakeEvent {
        id: id.to_string(),
        tick: fps.frame_to_tick(frame),
        kind: kind.to_string(),
        label: String::new(),
        refs: vec![contact.to_string(), BOX.to_string()],
        audio_cue: None,
    };
    let locks = c
        .locked
        .iter()
        .enumerate()
        .map(|(i, [l, r])| Lock {
            id: format!("lock.box.{i}"),
            target: LockTarget::PropTransform {
                prop: BOX.to_string(),
            },
            range: Some(TickRange::from_frames(fps, *l, *r)),
            reason: "Khoảng khóa của fixture".to_string(),
            approver: "fixture".to_string(),
        })
        .collect();
    let take = Take {
        id: format!("t03-{}", p.name),
        version: 1,
        fps,
        range: full,
        stage: floor_stage(),
        actors,
        props: vec![PropTrack {
            id: BOX.to_string(),
            prop: prop.doc_ref(),
            drivers: vec![
                PropDriverSpan {
                    range: TickRange::from_frames(fps, 0, switch),
                    driver: PropDriver::Curve { keys: box_keys },
                },
                PropDriverSpan {
                    range: TickRange::from_frames(fps, switch, n),
                    driver: PropDriver::Hand {
                        socket: SocketRef::new("minh", "grip.L"),
                        grip: grips[1].prop_socket.clone(),
                    },
                },
            ],
            hinges: Vec::new(),
        }],
        contacts,
        events: vec![
            event("handoff.begin", shared, "contact.begin", "grip.B"),
            event("handoff.end", opt.end_event, "contact.end", "grip.A"),
        ],
        locks,
        note: format!("T03 trao hộp, tỷ lệ {}", p.name),
    };
    let cut = 40.min(n);
    let mid = place.point([0.0, 70.0]);
    let shots = vec![
        camera_shot(
            "s01",
            TickRange::from_frames(fps, 0, cut),
            Vec3::new(0.0, -5.0, 0.6 * p.height),
            Vec3::new(0.0, 0.0, 0.6 * p.height),
            1.1 * p.height,
            None,
        ),
        camera_shot(
            "s02",
            TickRange::from_frames(fps, cut, n),
            Vec3::new(mid.x, -5.0, mid.z),
            Vec3::new(mid.x, 0.0, mid.z),
            0.5 * p.height,
            None,
        ),
    ];
    Ok(HandoffScene {
        proportions: p.clone(),
        placement: place,
        take,
        characters,
        prop,
        style: lab_style(),
        shots,
        grips,
        box_offset: delta,
    })
}

// =============================================================================================
// T01: đi tới, dừng, đi lùi có chủ đích.

/// Số khung một bước (từ lúc nhấc chân này tới lúc nhấc chân kia).
pub const WALK_STEP_FRAMES: i64 = 12;
/// Số khung bay của một bước.
pub const WALK_SWING_FRAMES: i64 = 8;
/// Độ dài pha chạm đầu (gót khi đi tới, mũi khi đi lùi).
pub const WALK_FIRST_PHASE: i64 = 2;
/// Độ dài pha rời cuối (mũi khi đi tới, gót khi đi lùi).
pub const WALK_LAST_PHASE: i64 = 4;
/// Số khung từ đầu một đoạn đi tới lúc nhấc chân đầu tiên.
pub const WALK_LEAD: i64 = 4;
/// Khung bắt đầu dừng (chân cuối của đoạn đi tới vừa chạm), bắt đầu đi lùi và hết take.
pub const WALK_STOP: i64 = 48;
/// Khung bắt đầu trôi của biến thể `creep` (sau khi bước cuối đã đứng hẳn).
pub const WALK_CREEP: i64 = 52;
pub const WALK_BACK: i64 = 72;
pub const WALK_END: i64 = 124;
/// Khóa pose dựng cách nhau bao nhiêu khung (nội suy tuyến tính giữa hai khóa). Mỗi khung một khóa,
/// như dữ liệu chụp chuyển động: chuyển động dựng tự nó đã gần đúng, nên khi tắt ép khóa thì lỗi
/// trượt chậm của biến thể `creep` là thứ duy nhất vượt ngưỡng.
pub const WALK_POSE_STRIDE: i64 = 1;

/// Tùy chọn của T01; mặc định là cảnh đúng.
#[derive(Debug, Clone, PartialEq)]
pub struct WalkOptions {
    /// Ý định khai báo cho đoạn đi lùi `[72, 124)`; `None` là không khai báo (mặc định forward).
    pub backward_intent: Option<TravelIntent>,
    /// Khai báo một khoảng chân trụ của chân trái thành chân phải (sai chân).
    pub wrong_foot: bool,
    /// Hạ mốc của một khoảng đế xuống dưới sàn chừng này (mét; lỗi xuyên mặt đỡ).
    pub sink: f64,
    /// Root trôi thêm chừng này (mét, theo +Y) trong `[52, 72)` lúc dừng mà pose chân không bù
    /// (trượt chậm: khoảng 1 mm mỗi khung, dưới ngưỡng nếu chỉ so từng bước).
    pub creep: f64,
}

impl Default for WalkOptions {
    fn default() -> Self {
        WalkOptions {
            backward_intent: Some(TravelIntent::Backward),
            wrong_foot: false,
            sink: 0.0,
            creep: 0.0,
        }
    }
}

/// Cảnh T01 đã dựng.
#[derive(Debug, Clone, PartialEq)]
pub struct WalkScene {
    pub proportions: Proportions,
    pub take: Take,
    pub characters: Vec<Character>,
    pub style: Style,
    /// Một shot `[0, 124)` với camera nhìn ngang và lia NGƯỢC chiều đi (cho M3).
    pub shots: Vec<HybridShot>,
    /// Hạ root (mét) để chân đủ tầm khi bước.
    pub crouch: f64,
    /// Bước chân (khoảng cách hai cổ chân lúc hai chân cùng chạm) khi đi tới.
    pub step: f64,
}

impl WalkScene {
    pub fn library(&self) -> Library {
        Library {
            characters: self.characters.clone(),
            styles: vec![self.style.clone()],
            ..Library::default()
        }
    }
}

/// Một pha đứng của một bàn chân: `[from, to)`, cổ chân phẳng ở `y`.
#[derive(Debug, Clone, Copy)]
struct Stance {
    from: i64,
    to: i64,
    y: f64,
    /// Pha chạm đầu: phần bàn chân làm trụ và góc ngóc ban đầu (độ, + là mũi lên).
    first: Option<(FootPart, f64)>,
    /// Pha rời cuối: phần làm trụ và góc lúc nhấc.
    last: Option<(FootPart, f64)>,
}

struct FootPlan {
    side: BodySide,
    stances: Vec<Stance>,
}

/// Góc ngóc của các pha (độ).
const HEEL_STRIKE_DEG: f64 = 15.0;
const TOE_OFF_DEG: f64 = -20.0;
const BACK_TOE_LAND_DEG: f64 = -15.0;
const BACK_HEEL_LIFT_DEG: f64 = 15.0;

impl FootPlan {
    fn x(&self, p: &Proportions) -> f64 {
        self.side.sign() * p.hip_half
    }

    /// Biến đổi thế giới của cổ chân khi bàn chân phẳng ở `y` rồi ngóc `deg` quanh `pivot`.
    fn pose(&self, p: &Proportions, y: f64, pivot: Option<FootPart>, deg: f64) -> Transform {
        let flat = Vec3::new(self.x(p), y, p.ankle_z);
        let Some(part) = pivot else {
            return Transform::from_translation(flat);
        };
        let local = match part {
            FootPart::Heel => Vec3::new(0.0, -p.heel_back, -p.ankle_z),
            FootPart::Toe => Vec3::new(0.0, p.toe_fwd, -p.ankle_z),
            FootPart::Sole => Vec3::new(0.0, 0.5 * (p.toe_fwd - p.heel_back), -p.ankle_z),
        };
        let pivot = flat + local;
        let r = Quat::from_axis_angle(Vec3::X, deg.to_radians()).unwrap_or(Quat::IDENTITY);
        Transform::new(pivot + r.rotate(-local), r)
    }

    fn stance_pose(&self, p: &Proportions, st: &Stance, frame: i64) -> Transform {
        if let Some((part, deg)) = st.first {
            if frame < st.from + WALK_FIRST_PHASE {
                let u = (frame - st.from) as f64 / WALK_FIRST_PHASE as f64;
                return self.pose(p, st.y, Some(part), deg * (1.0 - u));
            }
        }
        if let Some((part, deg)) = st.last {
            if frame >= st.to - WALK_LAST_PHASE {
                let u = (frame - (st.to - WALK_LAST_PHASE)) as f64 / WALK_LAST_PHASE as f64;
                return self.pose(p, st.y, Some(part), deg * u);
            }
        }
        self.pose(p, st.y, None, 0.0)
    }

    /// Biến đổi thế giới của cổ chân tại `frame`.
    fn ankle(&self, p: &Proportions, frame: i64) -> Transform {
        for (i, st) in self.stances.iter().enumerate() {
            if frame >= st.from && frame < st.to {
                return self.stance_pose(p, st, frame);
            }
            if let Some(next) = self.stances.get(i + 1) {
                if frame >= st.to && frame < next.from {
                    let a = self.stance_pose(p, st, st.to);
                    let b = self.stance_pose(p, next, next.from);
                    let u = (frame - st.to) as f64 / (next.from - st.to) as f64;
                    let e = Interp::Smoothstep.ease(u);
                    let lift = 0.05 * p.height * (std::f64::consts::PI * u).sin();
                    let t = a.translation.lerp(b.translation, e) + Vec3::new(0.0, 0.0, lift);
                    return Transform::new(t, a.rotation.slerp(b.rotation, e));
                }
            }
        }
        let last = self.stances.last().copied();
        last.map_or(Transform::IDENTITY, |st| self.stance_pose(p, &st, frame))
    }
}

/// Lịch bàn chân: 4 bước tới `[0, 48)`, dừng `[48, 72)`, 4 bước lùi `[72, 120)`, đứng `[120, 124)`.
fn walk_plan(step: f64) -> [FootPlan; 2] {
    let back = 0.7 * step;
    // (chân, y đích, khung nhấc, hướng)
    let mut swings: Vec<(BodySide, f64, i64, f64)> = Vec::new();
    let forward = [
        (BodySide::Left, step),
        (BodySide::Right, 2.0 * step),
        (BodySide::Left, 3.0 * step),
        (BodySide::Right, 3.0 * step),
    ];
    for (i, (side, y)) in forward.into_iter().enumerate() {
        swings.push((side, y, WALK_LEAD + WALK_STEP_FRAMES * i as i64, 1.0));
    }
    let top = 3.0 * step;
    let backward = [
        (BodySide::Left, top - back),
        (BodySide::Right, top - 2.0 * back),
        (BodySide::Left, top - 3.0 * back),
        (BodySide::Right, top - 3.0 * back),
    ];
    for (i, (side, y)) in backward.into_iter().enumerate() {
        swings.push((side, y, WALK_BACK + WALK_LEAD + WALK_STEP_FRAMES * i as i64, -1.0));
    }
    [BodySide::Left, BodySide::Right].map(|side| {
        let mut stances = vec![Stance {
            from: 0,
            to: WALK_END,
            y: 0.0,
            first: None,
            last: None,
        }];
        for (s_side, y, lift, dir) in &swings {
            if *s_side != side {
                continue;
            }
            let (last, first) = if *dir > 0.0 {
                ((FootPart::Toe, TOE_OFF_DEG), (FootPart::Heel, HEEL_STRIKE_DEG))
            } else {
                (
                    (FootPart::Heel, BACK_HEEL_LIFT_DEG),
                    (FootPart::Toe, BACK_TOE_LAND_DEG),
                )
            };
            let cur = stances.last_mut().expect("có ít nhất một pha đứng");
            cur.to = *lift;
            cur.last = Some(last);
            stances.push(Stance {
                from: lift + WALK_SWING_FRAMES,
                to: WALK_END,
                y: *y,
                first: Some(first),
                last: None,
            });
        }
        FootPlan { side, stances }
    })
}

/// T01 đúng trên tỷ lệ `p`.
pub fn t01_walk(p: &Proportions) -> Result<WalkScene, Issue> {
    t01_with(p, &WalkOptions::default())
}

/// T01 trên tỷ lệ `p` với tùy chọn lỗi.
///
/// Bàn chân theo lịch gót → đế → mũi (đi tới) và mũi → đế → gót (đi lùi); root nằm giữa hai cổ
/// chân và được hạ đủ để chân với tới. Pose dựng của chân được giải trước bằng IK ở mỗi
/// [`WALK_POSE_STRIDE`] khung; khoảng chân trụ (mốc khai báo tường minh) là thứ giữ chân đứng yên
/// khi giải take, kể cả khi root bị dời (biến thể `creep`).
pub fn t01_with(p: &Proportions, opt: &WalkOptions) -> Result<WalkScene, Issue> {
    let fps = Fps::F24;
    let full = TickRange::from_frames(fps, 0, WALK_END);
    let character = biped("lan", p, BodySide::Right);
    let step = 0.24 * p.height;
    let plan = walk_plan(step);
    let frames: Vec<i64> = (0..WALK_END).collect();
    let ankles: Vec<[Transform; 2]> = frames
        .iter()
        .map(|f| [plan[0].ankle(p, *f), plan[1].ankle(p, *f)])
        .collect();
    // Root giữa hai cổ chân; hạ root đủ để mọi khung chân với tới (97 % tầm duỗi).
    let reach = 0.97 * (p.thigh + p.shin);
    let hip_z = p.hip_z();
    let mut crouch: f64 = 0.0;
    let mid_y = |a: &[Transform; 2]| 0.5 * (a[0].translation.y + a[1].translation.y);
    for a in &ankles {
        let ry = mid_y(a);
        for (i, side) in [BodySide::Left, BodySide::Right].into_iter().enumerate() {
            let hip = Vec3::new(side.sign() * p.hip_half, ry, hip_z);
            let v = hip - a[i].translation;
            let horizontal = (v.x * v.x + v.y * v.y).sqrt();
            if horizontal < reach {
                let need = v.z - (reach * reach - horizontal * horizontal).sqrt();
                crouch = crouch.max(need);
            }
        }
    }
    let creep_at = |f: i64| -> f64 {
        if opt.creep == 0.0 || f < WALK_CREEP {
            0.0
        } else {
            opt.creep * ((f - WALK_CREEP) as f64 / (WALK_BACK - WALK_CREEP) as f64).min(1.0)
        }
    };
    let root_at =
        |f: usize| Transform::from_translation(Vec3::new(0.0, mid_y(&ankles[f]), -crouch));
    // Pose dựng: IK chân tại các khung khóa, theo root CHƯA trôi (lỗi trượt chậm).
    let rigs = [LimbChain::LegLeft, LimbChain::LegRight]
        .map(|chain| LimbRig::from_character(&character, chain));
    let rigs = [rigs[0].clone()?, rigs[1].clone()?];
    let mut states: [Option<BendState>; 2] = [None, None];
    let mut poses = Vec::new();
    let mut key_frames: Vec<i64> = (0..WALK_END).step_by(WALK_POSE_STRIDE as usize).collect();
    if key_frames.last() != Some(&(WALK_END - 1)) {
        key_frames.push(WALK_END - 1);
    }
    for f in &key_frames {
        let root = root_at(*f as usize);
        let mut pose = Pose::new();
        for (i, rig) in rigs.iter().enumerate() {
            let base = LimbBase::of(&character, rig, &root, &pose)?;
            let goal = LimbGoal::pose(format!("walk.{}", rig.joints[2]), &ankles[*f as usize][i]);
            let sol = solve_limb(rig, &base, &goal, states[i].as_ref()).map_err(|e| {
                fixture_issue(format!("Không dựng được pose chân khung {f}: {e}"))
            })?;
            states[i] = Some(sol.ik.state);
            sol.apply_to(rig, &mut pose);
        }
        poses.push(PoseKey {
            tick: fps.frame_to_tick(*f),
            joints: pose,
            interp: Interp::Linear,
        });
    }
    let root_keys = frames
        .iter()
        .map(|f| {
            let mut t = root_at(*f as usize);
            t.translation.y += creep_at(*f);
            TransformKey {
                tick: fps.frame_to_tick(*f),
                transform: t,
                interp: Interp::Linear,
            }
        })
        .collect();
    // Khoảng chân trụ với mốc tường minh trên sàn.
    let mut supports = Vec::new();
    let mut sank = false;
    let mut relabeled = false;
    for foot in &plan {
        for (k, st) in foot.stances.iter().enumerate() {
            let end = st.to.min(WALK_END);
            let a = st
                .first
                .map_or(st.from, |_| (st.from + WALK_FIRST_PHASE).min(end));
            let b = st.last.map_or(end, |_| (end - WALK_LAST_PHASE).max(a));
            let mut phases: Vec<(FootPart, i64, i64)> = Vec::new();
            if let Some((part, _)) = st.first {
                phases.push((part, st.from, a));
            }
            phases.push((FootPart::Sole, a, b));
            if let Some((part, _)) = st.last {
                phases.push((part, b, end));
            }
            for (part, from, to) in phases.into_iter().filter(|(_, f, t)| f < t) {
                let socket = character
                    .foot_socket(foot.side, part)
                    .ok_or_else(|| fixture_issue("Rig thiếu socket bàn chân"))?;
                let ankle = foot.stance_pose(p, st, from);
                let mut anchor = ankle.compose(&Transform::new(socket.offset, socket.rotation));
                anchor.translation.z = 0.0;
                let mut side = foot.side;
                // Lỗi xuyên: hạ mốc đế của pha đứng phủ lúc dừng (chân phải).
                let during_stop = from <= WALK_CREEP && to >= WALK_BACK;
                if part == FootPart::Sole
                    && opt.sink != 0.0
                    && !sank
                    && foot.side == BodySide::Right
                    && during_stop
                {
                    anchor.translation.z -= opt.sink;
                    sank = true;
                }
                // Lỗi sai chân: pha đế thứ hai của chân trái khai báo thành chân phải.
                if part == FootPart::Sole
                    && opt.wrong_foot
                    && !relabeled
                    && foot.side == BodySide::Left
                    && k == 1
                {
                    side = BodySide::Right;
                    relabeled = true;
                }
                supports.push(SupportSpan {
                    id: format!(
                        "{}.{}.{from}.{k}",
                        s(foot.side, "foot"),
                        crate::solve::check::part_name(part)
                    ),
                    side,
                    part,
                    range: TickRange::from_frames(fps, from, to),
                    surface: floor(),
                    anchor: Some(anchor),
                    tolerance: 0.005,
                });
            }
        }
    }
    let mut travel = vec![
        TravelSpan {
            range: TickRange::from_frames(fps, 0, WALK_STOP),
            intent: TravelIntent::Forward,
            direction: None,
        },
        TravelSpan {
            range: TickRange::from_frames(fps, WALK_STOP, WALK_BACK),
            intent: TravelIntent::InPlace,
            direction: None,
        },
    ];
    if let Some(intent) = opt.backward_intent {
        travel.push(TravelSpan {
            range: TickRange::from_frames(fps, WALK_BACK, WALK_END),
            intent,
            direction: None,
        });
    }
    let take = Take {
        id: format!("t01-{}", p.name),
        version: 1,
        fps,
        range: full,
        stage: floor_stage(),
        actors: vec![ActorTrack {
            id: "lan".to_string(),
            character: character.doc_ref(),
            root: root_keys,
            poses,
            ik_targets: Vec::new(),
            supports,
            gaze: Vec::new(),
            travel,
        }],
        props: Vec::new(),
        contacts: Vec::new(),
        events: Vec::new(),
        locks: Vec::new(),
        note: format!("T01 đi tới, dừng, đi lùi có chủ đích, tỷ lệ {}", p.name),
    };
    // Camera nhìn ngang từ +X, lia theo −Y trong khi nhân vật đi +Y (lia ngược chiều).
    let z = 0.55 * p.height;
    let shots = vec![camera_shot(
        "s01",
        full,
        Vec3::new(6.0, 0.5 * step, z),
        Vec3::new(0.0, 0.5 * step, z),
        1.4 * p.height,
        Some((fps.frame_to_tick(WALK_END - 1), Vec3::new(6.0, -0.5 * step, z))),
    )];
    Ok(WalkScene {
        proportions: p.clone(),
        take,
        characters: vec![character],
        style: lab_style(),
        shots,
        crouch,
        step,
    })
}

// =============================================================================================
// T02: khuỷu từ duỗi tới gập sâu, bàn tay đi qua mặt.

/// Số khung của T02.
pub const T02_FRAMES: i64 = 48;

/// Yaw (độ, quanh trục đứng, từ hướng mặt +Y của Lan) của máy thứ hai `elbow-side`.
pub const SIDE_YAW_DEG: f64 = 50.0;

/// Độ cao (độ) của máy `elbow-side`.
pub const SIDE_PITCH_DEG: f64 = 10.0;

/// Khung khóa của tay phải Lan và góc gập khuỷu đích (độ) tại đó.
pub const T02_KEYS: [(i64, f64); 5] = [(0, 8.0), (16, 60.0), (28, 110.0), (40, 140.0), (47, 140.0)];

/// Tùy chọn của T02; mặc định là cảnh đúng.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ElbowOptions {
    /// Pole của tay phải trỏ ra TRƯỚC–LÊN (ngược rig) suốt take: khuỷu gập ngược phía tranh.
    pub pole_flip: bool,
    /// Thêm cảnh `elbow-back` nhìn từ sau lưng (ngoài miền góc của bộ tranh thử).
    pub back_camera: bool,
}

/// Cảnh T02 đã dựng.
#[derive(Debug, Clone, PartialEq)]
pub struct ElbowScene {
    pub proportions: Proportions,
    pub take: Take,
    pub characters: Vec<Character>,
    pub style: Style,
    /// `(ID cảnh, shot)`: mỗi góc máy là một cảnh riêng phủ cả take — `elbow-3q` (shot `c3q`,
    /// phối cảnh), `elbow-side` (shot `cside`, trực giao) và `elbow-back` (shot `cback`) khi bật
    /// [`ElbowOptions::back_camera`]. ID shot (và camera) khác nhau để không `PIN_CONFLICT`.
    pub scenes: Vec<(String, HybridShot)>,
}

impl ElbowScene {
    pub fn library(&self) -> Library {
        Library {
            characters: self.characters.clone(),
            styles: vec![self.style.clone()],
            ..Library::default()
        }
    }
}

/// Shot một camera phối cảnh nhìn `target` từ `eye`, ảnh 1920×1080, `fy` pixel.
fn perspective_shot(id: &str, range: TickRange, eye: Vec3, target: Vec3, fy: f64) -> HybridShot {
    let mut shot = camera_shot(id, range, eye, target, 1.0, None);
    shot.camera.projection = Projection::Perspective {
        fx: fy,
        fy,
        cx: 960.0,
        cy: 540.0,
        near: 0.05,
        far: 30.0,
    };
    shot
}

/// T02 đúng trên tỷ lệ `p`.
pub fn t02_elbow(p: &Proportions) -> Result<ElbowScene, Issue> {
    t02_with(p, &ElbowOptions::default())
}

/// T02 trên tỷ lệ `p`: Lan đứng yên nhìn +Y, hai bàn chân khóa đế; cổ tay phải theo đích IK thế
/// giới đi từ buông thẳng (gập 8°) qua ngực (60°), ngang chân mày trước nửa phải của mặt (110°)
/// tới trước cằm (140°, giữ tới hết take). Mỗi đích là `S + d(θ)·hướng(aim − S)` với `d(θ)` là khoảng
/// vai–cổ tay khi khuỷu gập `θ`, nên góc gập do IK giải đúng bằng `θ` ở các khung khóa. Mọi điểm
/// ngắm tính theo tỷ lệ của chính nhân vật.
pub fn t02_with(p: &Proportions, opt: &ElbowOptions) -> Result<ElbowScene, Issue> {
    let fps = Fps::F24;
    let n = T02_FRAMES;
    let full = TickRange::from_frames(fps, 0, n);
    let character = biped("lan", p, BodySide::Right);
    let shoulder = Vec3::new(p.shoulder_half, 0.0, p.shoulder_z);
    let head = p.height - p.shoulder_z;
    let k = p.height / 1.65;
    // Điểm ngắm (thế giới, Lan đứng tại gốc nhìn +Y).
    // Bàn tay đi trước nửa phải của mặt (không băng qua đường giữa) để cánh tay trên giữ gần mặt
    // phẳng dọc: máy ngang vẫn thấy cánh tay nghiêng, không nhìn dọc theo xương.
    let aims = [
        shoulder + Vec3::new(0.02 * k, 0.06 * k, -1.0),
        Vec3::new(0.10 * k, 0.24 * k, p.shoulder_z - 0.12 * head),
        Vec3::new(0.06 * k, 0.18 * k, p.shoulder_z + 0.72 * head),
        Vec3::new(0.03 * k, 0.14 * k, p.shoulder_z + 0.30 * head),
        Vec3::new(0.03 * k, 0.14 * k, p.shoulder_z + 0.30 * head),
    ];
    let mut keys = Vec::new();
    for (i, ((frame, flex), aim)) in T02_KEYS.iter().zip(aims).enumerate() {
        let dir = (aim - shoulder)
            .normalized()
            .ok_or_else(|| fixture_issue("Điểm ngắm T02 trùng vai"))?;
        let target = shoulder + dir * distance_at(p.upper_arm, p.forearm, *flex);
        let interp = if i + 1 == T02_KEYS.len() {
            Interp::Hold
        } else {
            Interp::Smoothstep
        };
        keys.push(key(fps, *frame, target, None, interp));
    }
    let ik = crate::model::IkTarget {
        id: "lan.reach".to_string(),
        chain: LimbChain::ArmRight,
        range: full,
        space: TargetSpace::World,
        keys,
        pole: opt.pole_flip.then(|| Vec3::new(0.0, 0.6, 0.8)),
        blend_in: Tick(0),
        blend_out: Tick(0),
        priority: 0,
    };
    let supports = [BodySide::Left, BodySide::Right]
        .into_iter()
        .map(|side| SupportSpan {
            id: format!("lan.stand.{}", side.suffix()),
            side,
            part: FootPart::Sole,
            range: full,
            surface: floor(),
            anchor: None,
            tolerance: 0.005,
        })
        .collect();
    let actor = ActorTrack {
        id: "lan".to_string(),
        character: character.doc_ref(),
        root: vec![TransformKey {
            tick: full.start,
            transform: Transform::IDENTITY,
            interp: Interp::Hold,
        }],
        poses: Vec::new(),
        ik_targets: vec![ik],
        supports,
        gaze: Vec::new(),
        travel: vec![TravelSpan {
            range: full,
            intent: TravelIntent::InPlace,
            direction: None,
        }],
    };
    let take = Take {
        id: format!("t02-{}", p.name),
        version: 1,
        fps,
        range: full,
        stage: floor_stage(),
        actors: vec![actor],
        props: Vec::new(),
        contacts: Vec::new(),
        events: Vec::new(),
        locks: Vec::new(),
        note: format!("T02 khuỷu duỗi → gập sâu, bàn tay qua mặt, tỷ lệ {}", p.name),
    };
    // Máy 3/4: phối cảnh, yaw 35° về phía phải Lan, cao 8°, `h ≈ 1,1` chiều cao ảnh.
    let target = Vec3::new(0.0, 0.0, 0.72 * p.height);
    let dist = 2.6 * p.height;
    let (yaw, pitch) = (35f64.to_radians(), 8f64.to_radians());
    let eye = target
        + Vec3::new(yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()) * dist;
    let fy = 1.1 * 1080.0 * dist / p.height;
    // Máy thứ hai: trực giao, yaw 50°, cao 10° (máy 3/4 là phối cảnh, yaw 35°, cao 8°). Đã quét
    // yaw 50–100°, cao 0–35° (đo bằng `hybrid render`):
    // - ngang hẳn (90°/0°) nhìn dọc trục bản lề khuỷu: hệ tay pitch ≈ 75–87°, ngoài miền tranh tay
    //   [−75, 75] → NEED_DRAWING (dáng dài 1 khung, chibi 22 khung) — đó là ca phiếu yêu cầu tranh;
    // - yaw ≥ 55° chọn tranh chân `side`, vẽ chồng hai chân; trọng số lưới theo khoảng cách canvas
    //   không tách được chân gần/xa nên IMAGE_ANCHOR_ERROR ở hông/cổ chân khi máy lệch khỏi ngang;
    // - chibi luôn còn BEND_SIDE_MISMATCH ở khung ~27–33 (tranh `q.bent` gập sai phía khi nhìn từ
    //   máy này) — giới hạn của bộ tranh thử, báo trung thực.
    let (side_yaw, side_pitch) = (SIDE_YAW_DEG.to_radians(), SIDE_PITCH_DEG.to_radians());
    let mut scenes = vec![
        ("elbow-3q".to_string(), perspective_shot("c3q", full, eye, target, fy)),
        (
            "elbow-side".to_string(),
            camera_shot(
                "cside",
                full,
                Vec3::new(
                    5.0 * side_yaw.sin() * side_pitch.cos(),
                    5.0 * side_yaw.cos() * side_pitch.cos(),
                    0.7 * p.height + 5.0 * side_pitch.sin(),
                ),
                Vec3::new(0.0, 0.0, 0.7 * p.height),
                0.9 * p.height,
                None,
            ),
        ),
    ];
    if opt.back_camera {
        scenes.push((
            "elbow-back".to_string(),
            camera_shot(
                "cback",
                full,
                Vec3::new(0.0, -5.0, 0.6 * p.height),
                Vec3::new(0.0, 0.0, 0.6 * p.height),
                1.1 * p.height,
                None,
            ),
        ));
    }
    Ok(ElbowScene {
        proportions: p.clone(),
        take,
        characters: vec![character],
        style: lab_style(),
        scenes,
    })
}
