//! `Take`: chuyển động và tương tác trong thế giới 3D, độc lập với camera.
//!
//! Một take giữ rig tham gia, đường root, pose key cục bộ, đích IK, pha chân, tiếp xúc, nguồn
//! điều khiển đạo cụ theo khoảng, góc bản lề của đạo cụ, sự kiện và khóa. Shot chỉ chiếu lại take,
//! không đổi dữ liệu này.
use super::common::{AngleKey, BodySide, TargetKey, TransformKey};
use crate::clock::{Fps, Tick, TickRange};
use crate::ids::{DocRef, SocketRef};
use crate::math::{Quat, Transform, Vec3};
use std::collections::BTreeMap;

model!(
    /// Tài liệu take có phiên bản.
    pub struct Take {
        pub id: String,
        pub version: u32,
        pub fps: Fps,
        /// Khoảng thời gian của take, nửa mở, nằm trên biên khung.
        pub range: TickRange,
        #[serde(default)]
        pub stage: Stage,
        pub actors: Vec<ActorTrack>,
        #[serde(default)]
        pub props: Vec<PropTrack>,
        #[serde(default)]
        pub contacts: Vec<Contact>,
        #[serde(default)]
        pub events: Vec<TakeEvent>,
        #[serde(default)]
        pub locks: Vec<Lock>,
        #[serde(default)]
        pub note: String,
    }
);

impl Take {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }

    pub fn actor(&self, id: &str) -> Option<&ActorTrack> {
        self.actors.iter().find(|a| a.id == id)
    }

    pub fn prop(&self, id: &str) -> Option<&PropTrack> {
        self.props.iter().find(|p| p.id == id)
    }

    pub fn contact(&self, id: &str) -> Option<&Contact> {
        self.contacts.iter().find(|c| c.id == id)
    }

    /// Các tiếp xúc đang hiệu lực tại `tick` (khoảng nửa mở).
    pub fn contacts_at(&self, tick: Tick) -> impl Iterator<Item = &Contact> {
        self.contacts.iter().filter(move |c| c.range.contains(tick))
    }

    pub fn event(&self, id: &str) -> Option<&TakeEvent> {
        self.events.iter().find(|e| e.id == id)
    }

    /// Thực thể mang ID `id` trong take: diễn viên hoặc đạo cụ (hai loại chung một không gian ID).
    pub fn entity(&self, id: &str) -> Option<Entity<'_>> {
        self.actor(id)
            .map(Entity::Actor)
            .or_else(|| self.prop(id).map(Entity::Prop))
    }

    /// Tiếp xúc dẫn của một nguồn tay dẫn: tiếp xúc khóa từ `socket` của tay tới socket `grip` của
    /// đạo cụ `prop`, phủ cả `range`. Bộ giải lấy `offset` của tiếp xúc này để tính vật từ tay.
    pub fn lead_contact(
        &self,
        prop: &str,
        socket: &SocketRef,
        grip: &str,
        range: &TickRange,
    ) -> Option<&Contact> {
        self.contacts.iter().find(|c| {
            c.mode.is_locking()
                && c.source == *socket
                && c.target.owner == prop
                && c.target.socket == grip
                && c.range.contains_range(range)
        })
    }
}

/// Một thực thể trong take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entity<'a> {
    Actor(&'a ActorTrack),
    Prop(&'a PropTrack),
}

model!(
    /// Sân khấu của take: các mặt đỡ cố định trong thế giới.
    #[derive(Default)]
    pub struct Stage {
        #[serde(default)]
        pub surfaces: Vec<Surface>,
    }
);

model!(
    /// Mặt đỡ phẳng. Trong hệ cục bộ của `frame`, mặt nằm trên XY và pháp tuyến là +Z.
    pub struct Surface {
        pub id: String,
        pub frame: Transform,
        /// Nửa kích thước theo X, Y cục bộ (mét). Bỏ trống là mặt vô hạn (sàn).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub half_extents: Option<[f64; 2]>,
    }
);

model!(
    /// Mặt đỡ của sân khấu (`owner` trống) hoặc mặt tựa của một đạo cụ trong take.
    pub struct SurfaceRef {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub owner: Option<String>,
        pub surface: String,
    }
);

model!(
    /// Một nhân vật trong take cùng chuyển động của nó.
    pub struct ActorTrack {
        /// ID của diễn viên trong take; socket và tiếp xúc tham chiếu ID này.
        pub id: String,
        pub character: DocRef,
        /// Biến đổi thế giới của gốc nhân vật (điểm trên sàn giữa hai chân, nhìn +Y khi xoay đơn vị).
        /// Hướng thân (facing) = `rotation · +Y`. Phải có ít nhất một khóa.
        pub root: Vec<TransformKey>,
        /// Pose key cục bộ: phép xoay của từng khớp so với tư thế nghỉ.
        #[serde(default)]
        pub poses: Vec<PoseKey>,
        /// Đích IK tự do cho tay/chân ngoài các khoảng tiếp xúc.
        #[serde(default)]
        pub ik_targets: Vec<IkTarget>,
        /// Pha chân trụ: khóa gót, đế hoặc mũi vào mặt đỡ.
        #[serde(default)]
        pub supports: Vec<SupportSpan>,
        /// Hướng nhìn, tách khỏi hướng thân.
        #[serde(default)]
        pub gaze: Vec<GazeSpan>,
        /// Ý định di chuyển, tách khỏi hướng thân; dùng để phân biệt đi lùi có chủ ý với lỗi.
        #[serde(default)]
        pub travel: Vec<TravelSpan>,
    }
);

impl ActorTrack {
    /// Các đích IK đang hiệu lực tại `tick` (khoảng nửa mở), theo thứ tự khai báo.
    pub fn ik_targets_at(&self, tick: Tick) -> impl Iterator<Item = &IkTarget> {
        self.ik_targets.iter().filter(move |t| t.range.contains(tick))
    }

    /// Đích IK điều khiển chuỗi `chain` tại `tick`: đích có `priority` lớn nhất; bằng nhau thì
    /// lấy đích khai báo trước (bộ kiểm đã cấm hai đích cùng chuỗi, cùng ưu tiên chồng nhau).
    pub fn ik_target_at(&self, chain: LimbChain, tick: Tick) -> Option<&IkTarget> {
        self.ik_targets_at(tick)
            .filter(|t| t.chain == chain)
            .fold(None, |best: Option<&IkTarget>, t| match best {
                Some(b) if b.priority >= t.priority => Some(b),
                _ => Some(t),
            })
    }

    /// Các khoảng chân trụ đang hiệu lực tại `tick`.
    pub fn supports_at(&self, tick: Tick) -> impl Iterator<Item = &SupportSpan> {
        self.supports.iter().filter(move |s| s.range.contains(tick))
    }

    /// Hướng nhìn tại `tick`; bộ kiểm cấm hai khoảng hướng nhìn chồng nhau.
    pub fn gaze_at(&self, tick: Tick) -> Option<&GazeSpan> {
        self.gaze.iter().find(|g| g.range.contains(tick))
    }

    /// Ý định di chuyển tại `tick`; bộ kiểm cấm hai khoảng chồng nhau.
    pub fn travel_at(&self, tick: Tick) -> Option<&TravelSpan> {
        self.travel.iter().find(|t| t.range.contains(tick))
    }
}

model!(
    /// Pose tại một thời điểm: phép xoay cục bộ theo ID khớp. Khớp vắng mặt giữ tư thế nghỉ.
    pub struct PoseKey {
        pub tick: Tick,
        pub joints: BTreeMap<String, Quat>,
        pub interp: super::common::Interp,
    }
);

choice!(
    /// Chuỗi chi hai đoạn. Trái/phải theo cơ thể.
    "snake_case" pub enum LimbChain { ArmLeft, ArmRight, LegLeft, LegRight }
);

impl LimbChain {
    pub fn side(self) -> BodySide {
        match self {
            LimbChain::ArmLeft | LimbChain::LegLeft => BodySide::Left,
            LimbChain::ArmRight | LimbChain::LegRight => BodySide::Right,
        }
    }

    pub fn is_arm(self) -> bool {
        matches!(self, LimbChain::ArmLeft | LimbChain::ArmRight)
    }
}

tagged!(
    /// Hệ tọa độ của khóa đích IK.
    pub enum TargetSpace {
        /// Hệ thế giới.
        World,
        /// Hệ gốc của chính nhân vật.
        Root,
        /// Hệ của một socket khác trong take.
        Socket { socket: SocketRef },
    }
);

model!(
    /// Đích IK cho đầu mút một chi trong một khoảng.
    ///
    /// Luật xung đột (`LOCK_CONFLICT`, mức chặn):
    /// - Không chồng thời gian với tiếp xúc khóa của cùng chi, TRỪ tiếp xúc dẫn của một nguồn
    ///   [`PropDriver::Hand`]: khi đó tay là nguồn, vật đi theo tay và đích IK điều khiển tay dẫn.
    /// - Hai đích cùng chuỗi chồng thời gian phải khác `priority`; đích có số lớn hơn thắng.
    /// - Đích IK của chân không chồng với khoảng chân trụ (`SupportSpan`) cùng bên.
    pub struct IkTarget {
        pub id: String,
        pub chain: LimbChain,
        pub range: TickRange,
        pub space: TargetSpace,
        /// Khóa đích; được phép nằm ngoài `range` để giữ liên tục ở biên.
        pub keys: Vec<TargetKey>,
        /// Vector pole (hệ nhân vật) ghi đè pole của rig trong khoảng này.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub pole: Option<Vec3>,
        /// Số tick trộn vào so với pose FK. Cửa sổ trộn nằm TRONG `range`: trọng số IK đi từ 0
        /// tại `range.start` lên 1 tại `range.start + blendIn`. Vì không lấn ra ngoài `range`, đích
        /// kề một tiếp xúc khóa không xung đột với nó. `blendIn + blendOut` không vượt độ dài khoảng.
        #[serde(default)]
        pub blend_in: Tick,
        /// Số tick trộn ra: trọng số IK đi từ 1 tại `range.end − blendOut` về 0 tại `range.end`.
        #[serde(default)]
        pub blend_out: Tick,
        /// Ưu tiên giữa các đích cùng chuỗi chồng thời gian; số lớn hơn thắng.
        #[serde(default)]
        pub priority: i32,
    }
);

choice!(
    /// Phần bàn chân được khóa.
    "snake_case" pub enum FootPart { Heel, Sole, Toe }
);

model!(
    /// Khoảng chân trụ: một phần bàn chân bám mặt đỡ.
    ///
    /// Mốc của rig phải bám mặt đỡ là socket mà `Character.feet` khai báo cho (`side`, `part`);
    /// nhân vật thiếu mốc đó thì bộ kiểm báo `BAD_REFERENCE`. `anchor` là tư thế của CHÍNH socket
    /// đó trong hệ của mặt đỡ.
    pub struct SupportSpan {
        pub id: String,
        pub side: BodySide,
        pub part: FootPart,
        pub range: TickRange,
        pub surface: SurfaceRef,
        /// Tư thế khóa trong hệ của mặt đỡ. Bỏ trống thì bộ giải lấy tư thế tại đầu khoảng.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub anchor: Option<Transform>,
        /// Độ trôi cho phép (mét).
        pub tolerance: f64,
    }
);

tagged!(
    /// Đích của hướng nhìn.
    pub enum GazeTarget {
        Point { point: Vec3 },
        Socket { socket: SocketRef },
        /// Hướng trong hệ thế giới.
        Direction { direction: Vec3 },
        /// Nhìn vào ống kính của shot đang chiếu. Biến thể này KHÔNG tham gia bước giải take
        /// (take độc lập camera, lời giải và cache của bước giải không phụ thuộc shot): nó được
        /// phân giải ở bước chiếu của từng shot, chỉ tác động lớp mắt/đầu khi chọn tranh.
        Camera,
    }
);

model!(
    /// Hướng nhìn trong một khoảng. Các khoảng của cùng diễn viên không được chồng nhau
    /// (`SPAN_OVERLAP`). Gốc tia nhìn là socket `Character.eyes`, hệ đầu là khung `head` trong
    /// `Character.viewFrames`.
    pub struct GazeSpan {
        pub range: TickRange,
        pub target: GazeTarget,
    }
);

choice!(
    /// Ý định di chuyển so với hướng thân.
    "snake_case" pub enum TravelIntent { Forward, Backward, Sideways, InPlace, Free }
);

model!(
    /// Ý định di chuyển trong một khoảng. Các khoảng của cùng diễn viên không được chồng nhau
    /// (`SPAN_OVERLAP`), nên mỗi tick có nhiều nhất một ý định.
    pub struct TravelSpan {
        pub range: TickRange,
        pub intent: TravelIntent,
        /// Vector di chuyển dự định (đơn vị, hệ thế giới), tách khỏi hướng thân và hướng nhìn.
        /// Với `sideways` nó cho biết sang bên nào; bỏ trống thì bộ kiểm hướng đi chỉ so `intent`
        /// với vận tốc root trong hệ thân.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub direction: Option<Vec3>,
    }
);

model!(
    /// Một đạo cụ trong take. Mỗi thời điểm có đúng một nguồn điều khiển biến đổi thế giới.
    pub struct PropTrack {
        pub id: String,
        pub prop: DocRef,
        /// Các khoảng nguồn điều khiển; phải phủ kín `Take.range`, không hở, không chồng.
        pub drivers: Vec<PropDriverSpan>,
        /// Góc của các bản lề theo thời gian; bản lề không có rãnh giữ góc 0 (tư thế nghỉ).
        #[serde(default)]
        pub hinges: Vec<HingeTrack>,
    }
);

impl PropTrack {
    /// Nguồn điều khiển tại `tick` (khoảng nửa mở). Bộ kiểm bảo đảm mỗi tick có đúng một nguồn.
    pub fn driver_at(&self, tick: Tick) -> Option<&PropDriverSpan> {
        self.drivers.iter().find(|d| d.range.contains(tick))
    }

    /// Góc (độ) của từng bản lề có rãnh tại `tick`; đưa thẳng vào
    /// [`crate::model::Prop::socket_local_at`]. Bản lề không có rãnh vắng mặt (góc 0).
    pub fn hinge_angles_at(&self, tick: Tick) -> BTreeMap<String, f64> {
        self.hinges
            .iter()
            .filter_map(|h| Some((h.hinge.clone(), super::track::sample_angle(&h.keys, tick)?)))
            .collect()
    }
}

model!(
    /// Góc của một bản lề ([`crate::model::PropHinge`]) theo thời gian. Góc là dữ liệu nguồn: tay
    /// bám socket trên bộ phận quay qua tiếp xúc và đi theo cung do góc này vạch ra.
    pub struct HingeTrack {
        /// ID bản lề trên đạo cụ.
        pub hinge: String,
        /// Khóa góc, trên biên khung, tăng nghiêm ngặt theo tick, trong `rangeDeg` của bản lề.
        pub keys: Vec<AngleKey>,
    }
);

model!(
    pub struct PropDriverSpan {
        pub range: TickRange,
        pub driver: PropDriver,
    }
);

tagged!(
    /// Nguồn điều khiển biến đổi thế giới của đạo cụ.
    pub enum PropDriver {
        /// Đường vật: khóa biến đổi thế giới do người dựng đặt.
        Curve { keys: Vec<TransformKey> },
        /// Nằm trên mặt đỡ; `offset` là biến đổi của vật trong hệ mặt đỡ.
        Surface { surface: SurfaceRef, offset: Transform },
        /// Tay dẫn: vật đi theo socket `socket` của diễn viên, nắm tại socket `grip` của vật.
        ///
        /// Phải có một tiếp xúc khóa `socket → (vật, grip)` phủ cả khoảng (tiếp xúc dẫn, xem
        /// [`Take::lead_contact`]); `offset` của tiếp xúc đó là nguồn duy nhất cho quan hệ tay–vật:
        ///
        /// ```text
        /// world_grip = world_hand_socket ∘ inverse(contact.offset)
        /// world_prop = world_grip ∘ inverse(grip_local)
        /// ```
        ///
        /// `grip_local` là [`crate::model::Prop::socket_local_at`] với góc bản lề tại tick đó
        /// (trùng `socket_local` khi socket nằm trên thân cố định).
        ///
        /// Trong khoảng này tay là nguồn: tay được điều khiển bằng pose FK hoặc đích IK, và tiếp
        /// xúc dẫn không ràng buộc ngược lại tay.
        Hand { socket: SocketRef, grip: String },
        /// Quỹ đạo tự do (hệ thế giới, mét, giây). Gốc thời gian `t = 0` là `range.start` của
        /// khoảng nguồn chứa nó. `start` là biến đổi của vật tại `t = 0`;
        /// `p(t) = start.translation + velocity·t + ½·gravity·t²`. `angularVelocity` là vector
        /// trục×tốc độ góc (rad/giây) trong hệ thế giới, không đổi:
        /// `R(t) = exp(angularVelocity·t) · start.rotation`.
        Free {
            start: Transform,
            velocity: Vec3,
            angular_velocity: Vec3,
            gravity: Vec3,
        },
    }
);

choice!(
    /// Chế độ tiếp xúc.
    "snake_case" pub enum ContactMode {
        /// Khóa vị trí socket nguồn vào socket đích.
        LockPosition,
        /// Khóa cả vị trí và hướng.
        LockPose,
        /// Trượt có điều kiện dọc một trục của socket đích, xem `Contact.slide`.
        Slide,
        /// Chạm thoáng: chỉ kiểm khoảng cách, không ràng buộc bộ giải.
        Touch,
    }
);

impl ContactMode {
    /// Chế độ có ràng buộc đầu mút chi (mọi chế độ trừ chạm thoáng).
    pub fn is_locking(self) -> bool {
        !matches!(self, ContactMode::Touch)
    }

    pub fn locks_rotation(self) -> bool {
        matches!(self, ContactMode::LockPose)
    }
}

model!(
    /// Dung sai của tiếp xúc.
    pub struct ContactTolerance {
        /// Sai vị trí tối đa (mét).
        pub position: f64,
        /// Sai góc tối đa (độ) khi khóa hướng.
        pub angle_deg: f64,
    }
);

model!(
    /// Miền trượt dọc `axis` (vector đơn vị trong hệ socket đích), tính bằng mét.
    pub struct SlideRule {
        pub axis: Vec3,
        pub min: f64,
        pub max: f64,
    }
);

model!(
    /// Tiếp xúc giữa socket nguồn và socket đích trong một khoảng nửa mở.
    pub struct Contact {
        pub id: String,
        /// Socket bị ràng buộc, thường là mốc nắm của tay.
        pub source: SocketRef,
        /// Socket làm chuẩn, thường thuộc đạo cụ.
        pub target: SocketRef,
        pub range: TickRange,
        pub mode: ContactMode,
        /// Biến đổi của socket nguồn trong hệ socket đích khi tiếp xúc đạt.
        #[serde(default)]
        pub offset: Transform,
        pub tolerance: ContactTolerance,
        /// Số lớn hơn được giữ khi bộ giải phải nhượng bộ.
        #[serde(default)]
        pub priority: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub slide: Option<SlideRule>,
    }
);

model!(
    /// Sự kiện tại một thời điểm, dùng cho pha, âm thanh và kiểm kịch bản.
    ///
    /// Sự kiện nằm trên biên khung trong đoạn ĐÓNG `[take.start, take.end]`: biên cuối được nhận
    /// vì sự kiện kết thúc (ví dụ `contact.end`) đứng tại đầu mút loại trừ của khoảng nửa mở mà nó
    /// đóng. Sự kiện đặt đúng tại `take.end` không thuộc khung nào của take nên không được mang
    /// `audioCue`.
    pub struct TakeEvent {
        pub id: String,
        pub tick: Tick,
        /// Loại sự kiện, ví dụ `contact.begin`, `contact.end`, `footstep`.
        pub kind: String,
        #[serde(default)]
        pub label: String,
        /// ID liên quan trong take: diễn viên, đạo cụ, tiếp xúc, đích IK, chân trụ hoặc mặt đỡ.
        #[serde(default)]
        pub refs: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub audio_cue: Option<String>,
    }
);

tagged!(
    /// Thứ bị khóa. Bản vá chạm vào đích khóa trong khoảng khóa sẽ bị từ chối.
    pub enum LockTarget {
        PropTransform { prop: String },
        ActorRoot { actor: String },
        ActorPose { actor: String },
        Contact { contact: String },
        Shot { shot: String },
        /// Một tài liệu tranh, theo `Drawing.id`.
        Drawing { drawing: String },
        /// Một vùng hoặc thuộc tính của một thực thể trong take, ví dụ (`lan`, `face`).
        Region { owner: String, region: String },
        Audio,
        /// Tên tự do; chặn bản vá có `targets` hoặc ID bị đổi trùng tên này.
        Other { name: String },
    }
);

model!(
    /// Khóa do người duyệt đặt. `range` bỏ trống nghĩa là cả take.
    pub struct Lock {
        pub id: String,
        pub target: LockTarget,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub range: Option<TickRange>,
        #[serde(default)]
        pub reason: String,
        /// Người đặt khóa (người duyệt).
        #[serde(default)]
        pub approver: String,
    }
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Interp;

    #[test]
    fn tagged_enums_use_kind_and_camel_case() {
        let d = PropDriver::Free {
            start: Transform::IDENTITY,
            velocity: Vec3::X,
            angular_velocity: Vec3::ZERO,
            gravity: Vec3::new(0.0, 0.0, -9.81),
        };
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["kind"], "free");
        assert!(v.get("angularVelocity").is_some());
        assert_eq!(serde_json::from_value::<PropDriver>(v).unwrap(), d);
        let audio = serde_json::to_value(LockTarget::Audio).unwrap();
        assert_eq!(audio, serde_json::json!({"kind": "audio"}));
        let lock: LockTarget =
            serde_json::from_str(r#"{"kind":"prop_transform","prop":"box"}"#).unwrap();
        assert_eq!(
            lock,
            LockTarget::PropTransform {
                prop: "box".to_string()
            }
        );
        assert!(
            serde_json::from_str::<LockTarget>(r#"{"kind":"prop_transform","prop":"b","x":1}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<LockTarget>(r#"{"kind":"nope"}"#).is_err());
        assert_eq!(
            serde_json::to_value(TargetSpace::World).unwrap(),
            serde_json::json!({"kind": "world"})
        );
    }

    #[test]
    fn take_json_is_strict_camel_case() {
        let json = r#"{
            "id": "t", "version": 1, "fps": 24,
            "range": {"start": 0, "end": 96000},
            "actors": [{
                "id": "lan", "character": {"id": "lan", "version": 1},
                "root": [{"tick": 0, "transform": {"translation": [0, 0, 0]}, "interp": "hold"}],
                "ikTargets": [{
                    "id": "ik", "chain": "arm_right",
                    "range": {"start": 0, "end": 2000},
                    "space": {"kind": "world"},
                    "keys": [{"tick": 0, "position": [0, 0, 1], "interp": "linear"}]
                }]
            }]
        }"#;
        let take: Take = crate::canon::from_str_strict(json).unwrap();
        assert_eq!(take.actors[0].ik_targets[0].chain, LimbChain::ArmRight);
        assert_eq!(take.actors[0].root[0].interp, Interp::Hold);
        assert!(take.props.is_empty() && take.stage.surfaces.is_empty());
        assert_eq!(take.doc_ref().to_string(), "t@1");
        assert!(take.actor("lan").is_some() && take.prop("box").is_none());
        // snake_case của hợp đồng ZIP không được nhận nhầm là kiểu runtime.
        let wrong = json.replace("ikTargets", "ik_targets");
        assert_eq!(
            crate::canon::from_str_strict::<Take>(&wrong)
                .unwrap_err()
                .code,
            "SCHEMA_MISMATCH"
        );
        let bytes = crate::canon::canonical_bytes(&take).unwrap();
        let back: Take = crate::canon::from_str_strict(&String::from_utf8(bytes).unwrap()).unwrap();
        assert_eq!(back, take);
    }

    #[test]
    fn unit_variants_reject_unknown_fields() {
        // Biến thể không dữ liệu của enum gắn thẻ cũng phải từ chối trường lạ.
        assert_eq!(
            serde_json::from_str::<GazeTarget>(r#"{"kind":"camera"}"#).unwrap(),
            GazeTarget::Camera
        );
        assert!(serde_json::from_str::<GazeTarget>(r#"{"kind":"camera","x":1}"#).is_err());
        assert!(serde_json::from_str::<LockTarget>(r#"{"kind":"audio","prop":"box"}"#).is_err());
        assert!(serde_json::from_str::<TargetSpace>(r#"{"kind":"world","x":1}"#).is_err());
        // Dữ liệu của biến thể khác không bị nuốt im lặng.
        let swallowed = r#"{"kind":"root","socket":{"owner":"box","socket":"left"}}"#;
        assert!(serde_json::from_str::<TargetSpace>(swallowed).is_err());
        let v = serde_json::json!({"kind": "root", "x": 1});
        assert!(serde_json::from_value::<TargetSpace>(v).is_err());
        assert_eq!(
            serde_json::from_str::<TargetSpace>(r#"{"kind":"root"}"#).unwrap(),
            TargetSpace::Root
        );
    }

    #[test]
    fn queries_by_tick_use_half_open_ranges() {
        let json = r#"{
            "id": "t", "version": 1, "fps": 24,
            "range": {"start": 0, "end": 96000},
            "actors": [{
                "id": "lan", "character": {"id": "lan", "version": 1},
                "root": [{"tick": 0, "transform": {"translation": [0, 0, 0]}, "interp": "hold"}],
                "ikTargets": [
                    {"id": "low", "chain": "arm_right", "range": {"start": 0, "end": 8000},
                     "space": {"kind": "world"},
                     "keys": [{"tick": 0, "position": [0, 0, 1], "interp": "linear"}]},
                    {"id": "high", "chain": "arm_right", "range": {"start": 4000, "end": 8000},
                     "space": {"kind": "world"}, "priority": 2,
                     "keys": [{"tick": 0, "position": [0, 0, 2], "interp": "linear"}]}
                ],
                "gaze": [{"range": {"start": 0, "end": 4000}, "target": {"kind": "camera"}}],
                "travel": [{"range": {"start": 0, "end": 4000}, "intent": "sideways",
                            "direction": [1, 0, 0]}]
            }],
            "props": [{"id": "box", "prop": {"id": "box", "version": 1}, "drivers": [
                {"range": {"start": 0, "end": 4000}, "driver": {"kind": "curve", "keys": []}},
                {"range": {"start": 4000, "end": 96000},
                 "driver": {"kind": "hand", "socket": {"owner": "lan", "socket": "grip.R"},
                            "grip": "left"}}
            ]}],
            "contacts": [{
                "id": "lead", "source": {"owner": "lan", "socket": "grip.R"},
                "target": {"owner": "box", "socket": "left"},
                "range": {"start": 4000, "end": 96000}, "mode": "lock_pose",
                "tolerance": {"position": 0.005, "angleDeg": 5}
            }]
        }"#;
        let take: Take = crate::canon::from_str_strict(json).unwrap();
        let lan = take.actor("lan").unwrap();
        let arm = LimbChain::ArmRight;
        assert_eq!(lan.ik_target_at(arm, Tick(0)).unwrap().id, "low");
        assert_eq!(lan.ik_target_at(arm, Tick(4000)).unwrap().id, "high");
        assert!(lan.ik_target_at(arm, Tick(8000)).is_none());
        assert!(lan.ik_target_at(LimbChain::ArmLeft, Tick(0)).is_none());
        assert_eq!(lan.ik_targets_at(Tick(4000)).count(), 2);
        assert!(lan.gaze_at(Tick(3999)).is_some() && lan.gaze_at(Tick(4000)).is_none());
        let travel = lan.travel_at(Tick(0)).unwrap();
        assert_eq!(travel.direction, Some(Vec3::X));
        assert_eq!(lan.supports_at(Tick(0)).count(), 0);
        let boxp = take.prop("box").unwrap();
        assert!(matches!(boxp.driver_at(Tick(3999)).unwrap().driver, PropDriver::Curve { .. }));
        let hand = boxp.driver_at(Tick(4000)).unwrap();
        let PropDriver::Hand { socket, grip } = &hand.driver else {
            panic!("phải là tay dẫn")
        };
        assert!(boxp.driver_at(Tick(96_000)).is_none());
        // Tiếp xúc dẫn là nguồn duy nhất của quan hệ tay–vật.
        assert_eq!(take.lead_contact("box", socket, grip, &hand.range).unwrap().id, "lead");
        assert!(take.lead_contact("box", socket, "right", &hand.range).is_none());
        let wide = TickRange::new(Tick(0), Tick(96_000));
        assert!(take.lead_contact("box", socket, grip, &wide).is_none());
        assert!(matches!(take.entity("lan"), Some(Entity::Actor(_))));
        assert!(matches!(take.entity("box"), Some(Entity::Prop(_))));
        assert!(take.entity("ai").is_none() && take.event("e").is_none());
        // Trường `offset` cũ của tay dẫn không còn: quan hệ tay–vật chỉ nằm ở tiếp xúc.
        let old = json.replace(r#""grip": "left"}"#, r#""grip": "left", "offset": {"translation": [0,0,0]}}"#);
        assert!(crate::canon::from_str_strict::<Take>(&old).is_err());
    }

    #[test]
    fn limb_chain_sides() {
        assert_eq!(LimbChain::ArmRight.side(), BodySide::Right);
        assert_eq!(LimbChain::LegLeft.side(), BodySide::Left);
        assert!(LimbChain::ArmLeft.is_arm() && !LimbChain::LegRight.is_arm());
        assert!(ContactMode::LockPose.locks_rotation() && !ContactMode::Touch.is_locking());
    }
}
