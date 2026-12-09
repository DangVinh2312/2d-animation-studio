//! `Character`: bộ xương, giới hạn khớp, socket và bộ góc tranh của một nhân vật.
//!
//! Hệ nhân vật: gốc tại điểm trên sàn giữa hai chân, Z lên, nhìn +Y, +X là bên phải cơ thể.
//! Mỗi `Bone` là một khớp; `rest` là biến đổi nghỉ so với khớp cha. Chiều dài một đoạn chi là
//! khoảng cách giữa hai khớp liên tiếp và phải khớp với `Limb.lengths`.
//!
//! Rig là cứng: `rest` của mọi khớp phải có `scale = 1`, nên chiều dài chi và chiều cao `H` không
//! phụ thuộc phép co giãn nào.
//!
//! Vai trò giải phẫu được KHAI BÁO, không suy từ tên: `feet` nói socket nào là gót/đế/mũi của
//! từng bên, `hipAdjust` nói khớp hông và miền chỉnh, `viewFrames` nói khớp nào là hệ quy chiếu
//! của đầu và tay khi tính góc nhìn, `eyes` là gốc tia nhìn.
use super::common::{Approval, BodySide, MirrorPolicy};
use super::take::{FootPart, LimbChain};
use crate::ids::DocRef;
use crate::math::{Quat, Transform, Vec3};

model!(
    /// Một khớp của bộ xương. `parent` trống là khớp gốc (duy nhất). Binding TypeScript tên
    /// `RigBone` để không trùng `Bone` của Scene Graph v5.
    #[ts(rename = "RigBone")]
    pub struct Bone {
        pub id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub parent: Option<String>,
        /// Biến đổi nghỉ so với khớp cha (hoặc so với hệ nhân vật nếu là gốc).
        pub rest: Transform,
    }
);

model!(
    /// Chi hai đoạn cho bộ giải IK.
    pub struct Limb {
        pub chain: LimbChain,
        /// ID ba khớp theo thứ tự gốc chi, khớp giữa, đầu mút (ví dụ vai, khuỷu, cổ tay).
        pub joints: [String; 3],
        /// Chiều dài cứng của hai đoạn (mét).
        pub lengths: [f64; 2],
        /// Miền gập của khớp giữa theo độ; 0 là duỗi thẳng. Đây là miền bộ giải IK dùng. Nếu khớp
        /// giữa còn có `JointLimit::Hinge` thì miền này phải nằm trong `rangeDeg` của bản lề đó.
        pub flex_deg: [f64; 2],
        /// Vector pole đơn vị trong hệ nhân vật: phía khớp giữa hướng tới khi gập.
        /// Khai báo riêng cho từng bên cơ thể, không suy bằng cách lật gương.
        pub pole: Vec3,
    }
);

tagged!(
    /// Giới hạn khớp.
    pub enum JointLimit {
        /// Bản lề quanh `axis` (hệ cục bộ của khớp), miền góc theo độ.
        Hinge {
            joint: String,
            axis: Vec3,
            range_deg: [f64; 2],
        },
        /// Khớp cầu: nón lắc tối đa `swingDeg` và miền xoắn theo độ.
        Ball {
            joint: String,
            swing_deg: f64,
            twist_deg: [f64; 2],
        },
        /// Khớp lắc hai trục có miền riêng từng phía (cổ tay). Phép xoay cục bộ của khớp (so với
        /// tư thế nghỉ) được tách `lắc ∘ xoắn`: xoắn quanh `twistAxis` (trục xương, hệ cục bộ)
        /// trước, rồi lắc quanh trục vuông góc. Vector quay của phần lắc chiếu lên `flexAxis` là
        /// góc gập (dương = gập về phía lòng bàn tay, âm = duỗi), chiếu lên `devAxis` là góc lệch
        /// (dương = lệch về phía ngón cái/quay, âm = lệch trụ). Ba trục đơn vị, đôi một vuông góc.
        /// Miền lắc là elip theo góc phần tư: `(gập/F)² + (lệch/D)² ≤ 1` với `F`, `D` là cận của
        /// phía đang xét.
        Swing {
            joint: String,
            twist_axis: Vec3,
            flex_axis: Vec3,
            dev_axis: Vec3,
            flex_deg: [f64; 2],
            dev_deg: [f64; 2],
            twist_deg: [f64; 2],
        },
        /// Miền xoắn quanh trục `axis` (hệ cục bộ của khớp) của phép xoay cục bộ, ví dụ sấp/ngửa
        /// cẳng tay đo ở khuỷu quanh trục cẳng tay. Phần lắc (bản lề) do giới hạn khác lo.
        Twist {
            joint: String,
            axis: Vec3,
            range_deg: [f64; 2],
        },
    }
);

impl JointLimit {
    pub fn joint(&self) -> &str {
        match self {
            JointLimit::Hinge { joint, .. }
            | JointLimit::Ball { joint, .. }
            | JointLimit::Swing { joint, .. }
            | JointLimit::Twist { joint, .. } => joint,
        }
    }
}

model!(
    /// Mốc gắn trên bộ xương, ví dụ mốc nắm `grip.R` trên `wrist.R`.
    pub struct Socket {
        pub id: String,
        /// ID khớp cha.
        pub parent: String,
        /// Độ dời trong hệ khớp cha (mét).
        pub offset: Vec3,
        /// Hướng của socket trong hệ khớp cha, quaternion `xyzw` đơn vị.
        pub rotation: Quat,
    }
);

choice!(
    /// Hệ quy chiếu dùng để tính góc nhìn khi chọn tranh. Với nhân vật, `body` là hệ nhân vật
    /// (gốc root) trừ khi `Character.viewFrames` khai báo khớp khác; `head`, `arm_left`,
    /// `arm_right` phải được khai báo trong `viewFrames`. `prop` là hệ của đạo cụ.
    "snake_case" pub enum ViewSpace { Body, Head, ArmLeft, ArmRight, Prop }
);

model!(
    /// Khớp làm hệ quy chiếu cho một `ViewSpace`. Hệ của khớp ở tư thế nghỉ cùng hướng với hệ nhân
    /// vật (+Y là phía trước, +X là bên phải cơ thể, +Z là trên).
    pub struct ViewFrame {
        pub space: ViewSpace,
        pub bone: String,
    }
);

model!(
    /// Mốc bàn chân của một bên: ID socket cho gót, đế và mũi. Mỗi socket phải gắn vào đầu mút
    /// (hoặc hậu duệ đầu mút) của chuỗi chân cùng bên. `SupportSpan {side, part}` khóa socket này.
    pub struct FootSpec {
        pub side: BodySide,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub heel: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub sole: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub toe: Option<String>,
    }
);

impl FootSpec {
    /// ID socket của phần bàn chân `part`, nếu rig có khai báo.
    pub fn socket(&self, part: FootPart) -> Option<&str> {
        match part {
            FootPart::Heel => self.heel.as_deref(),
            FootPart::Sole => self.sole.as_deref(),
            FootPart::Toe => self.toe.as_deref(),
        }
    }
}

model!(
    /// Miền chỉnh hông hữu hạn mà bộ giải được dùng khi tay hoặc chân thiếu tầm.
    pub struct HipAdjust {
        /// ID khớp hông.
        pub bone: String,
        /// Độ dời tối đa theo từng trục của hệ nhân vật (mét, đối xứng ±, không âm).
        pub max_offset: Vec3,
    }
);

model!(
    /// Một góc tranh và miền góc camera mà nó phủ.
    ///
    /// Quy ước góc (xem [`crate::model::view`]): gọi `d` là vector từ gốc hệ `space` tới camera,
    /// viết trong hệ `space` (+Y trước mặt, +X bên phải cơ thể, +Z trên).
    /// - `yaw = atan2(d.x, d.y)` theo độ, chuẩn hóa về `(−180, 180]`: 0° khi camera ở ngay trước
    ///   mặt, +90° khi camera ở bên PHẢI cơ thể, ±180° khi camera ở sau lưng.
    /// - `pitch = atan2(d.z, √(d.x² + d.y²))`: dương khi camera cao hơn gốc hệ.
    ///
    /// Miền viết `[lo, hi]` với `−180 ≤ lo < hi ≤ lo + 360`; miền đi qua ±180° viết bằng
    /// `hi > 180` (ví dụ sau lưng là `[150, 210]`). Khi nhiều góc cùng `space` chứa một hướng
    /// nhìn, góc đang dùng được giữ trong dải `hysteresisDeg`, sau đó lấy góc khai báo trước.
    pub struct ViewSpec {
        pub id: String,
        pub space: ViewSpace,
        /// Miền góc ngang (độ) của camera quanh trục dọc của `space`, theo quy ước ở trên.
        pub yaw_deg: [f64; 2],
        /// Miền góc cao (độ), trong `[−90, 90]`.
        pub pitch_deg: [f64; 2],
        /// Tranh hoặc tài sản nguồn của góc này.
        pub art: DocRef,
        pub approved: bool,
        /// Các vùng đã thấy trong tranh.
        #[serde(default)]
        pub visible: Vec<String>,
        /// Các vùng còn thiếu; khác rỗng thì góc này cần tranh bổ sung.
        #[serde(default)]
        pub missing: Vec<String>,
        /// ID góc gốc nếu góc này tạo bằng cách lật gương. Bị cấm khi `mirrorPolicy` là `forbid`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub mirror_of: Option<String>,
        /// Độ trễ (độ) khi rời góc này, tránh đổi hình qua lại ở biên miền.
        #[serde(default)]
        pub hysteresis_deg: f64,
    }
);

model!(
    /// Hình bù theo góc khớp cho một góc tranh.
    pub struct Corrective {
        pub id: String,
        pub joint: String,
        /// Miền góc của khớp (độ) mà hình bù áp dụng. "Góc của khớp" là góc của phép xoay cục bộ
        /// so với tư thế nghỉ: với khớp giữa của chi là góc gập (0 = duỗi thẳng, cùng thang với
        /// `Limb.flexDeg`); với khớp cầu là góc lắc (swing) quanh trục vuông góc trục xương.
        pub angle_deg: [f64; 2],
        /// ID của `ViewSpec` áp dụng.
        pub view: String,
        pub art: DocRef,
        pub approved: bool,
    }
);

model!(
    /// Tài liệu nhân vật có phiên bản.
    pub struct Character {
        pub id: String,
        pub version: u32,
        /// Phiên bản bộ xương, ví dụ `biped@1`.
        pub skeleton_version: String,
        /// Chiều cao đứng `H` (mét); các dung sai hình học tính theo `H`.
        pub height: f64,
        pub style: DocRef,
        /// Dấu nhận dạng phải giữ, mô tả theo bên cơ thể.
        #[serde(default)]
        pub identity: Vec<String>,
        pub mirror_policy: MirrorPolicy,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub handedness: Option<BodySide>,
        #[serde(default)]
        pub bones: Vec<Bone>,
        #[serde(default)]
        pub limbs: Vec<Limb>,
        #[serde(default)]
        pub joint_limits: Vec<JointLimit>,
        #[serde(default)]
        pub sockets: Vec<Socket>,
        /// Mốc gót/đế/mũi của từng bàn chân; cần cho `SupportSpan`.
        #[serde(default)]
        pub feet: Vec<FootSpec>,
        /// Khớp hông và miền chỉnh root/hông hữu hạn cho bộ giải.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub hip_adjust: Option<HipAdjust>,
        /// Khớp làm hệ quy chiếu cho từng `ViewSpace` (đầu, tay); cần cho chọn tranh và hướng nhìn.
        #[serde(default)]
        pub view_frames: Vec<ViewFrame>,
        /// ID socket là gốc tia nhìn (giữa hai mắt); cần cho `GazeSpan`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub eyes: Option<String>,
        /// Bộ góc tranh (viewSet).
        #[serde(default)]
        pub views: Vec<ViewSpec>,
        #[serde(default)]
        pub correctives: Vec<Corrective>,
        pub approval: Approval,
    }
);

impl Character {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }

    pub fn bone(&self, id: &str) -> Option<&Bone> {
        self.bones.iter().find(|b| b.id == id)
    }

    pub fn socket(&self, id: &str) -> Option<&Socket> {
        self.sockets.iter().find(|s| s.id == id)
    }

    pub fn limb(&self, chain: LimbChain) -> Option<&Limb> {
        self.limbs.iter().find(|l| l.chain == chain)
    }

    pub fn view(&self, id: &str) -> Option<&ViewSpec> {
        self.views.iter().find(|v| v.id == id)
    }

    /// Chuỗi chi chứa khớp `bone_id` (một trong ba khớp của chi), nếu có.
    pub fn chain_of_bone(&self, bone_id: &str) -> Option<LimbChain> {
        self.limbs
            .iter()
            .find(|l| l.joints.iter().any(|j| j == bone_id))
            .map(|l| l.chain)
    }

    /// Chuỗi chi mà đầu mút của nó mang khớp `bone_id`: khớp đó là đầu mút (`joints[2]`) hoặc
    /// hậu duệ của đầu mút (ví dụ xương bàn tay dưới cổ tay). Khớp gốc chi và khớp giữa không
    /// tính. An toàn với cây cha có vòng.
    pub fn chain_ending_above(&self, bone_id: &str) -> Option<LimbChain> {
        let mut cur = Some(bone_id);
        for _ in 0..=self.bones.len() {
            let id = cur?;
            if let Some(l) = self.limbs.iter().find(|l| l.joints[2] == id) {
                return Some(l.chain);
            }
            cur = self.bone(id).and_then(|b| b.parent.as_deref());
        }
        None
    }

    /// Chuỗi chi điều khiển socket `socket_id`: socket gắn vào đầu mút chi hoặc hậu duệ của nó.
    /// Bộ kiểm và bộ giải dùng chung phép tra này để biết tiếp xúc nào ràng buộc chi nào.
    pub fn chain_of_socket(&self, socket_id: &str) -> Option<LimbChain> {
        self.chain_ending_above(&self.socket(socket_id)?.parent)
    }

    /// Mốc bàn chân của bên `side`.
    pub fn foot(&self, side: BodySide) -> Option<&FootSpec> {
        self.feet.iter().find(|f| f.side == side)
    }

    /// Socket mà `SupportSpan {side, part}` khóa vào mặt đỡ.
    pub fn foot_socket(&self, side: BodySide, part: FootPart) -> Option<&Socket> {
        self.socket(self.foot(side)?.socket(part)?)
    }

    /// ID khớp gốc (khớp duy nhất không có cha).
    pub fn root_bone(&self) -> Option<&Bone> {
        self.bones.iter().find(|b| b.parent.is_none())
    }

    /// Khớp làm hệ quy chiếu của `space`. `body` mặc định là khớp gốc khi không khai báo;
    /// các hệ khác phải có trong `viewFrames`.
    pub fn view_frame_bone(&self, space: ViewSpace) -> Option<&str> {
        self.view_frames
            .iter()
            .find(|f| f.space == space)
            .map(|f| f.bone.as_str())
            .or_else(|| match space {
                ViewSpace::Body => self.root_bone().map(|b| b.id.as_str()),
                _ => None,
            })
    }

    /// Biến đổi nghỉ của khớp trong hệ nhân vật. `None` nếu khớp không tồn tại hoặc cây cha có vòng.
    pub fn rest_in_character(&self, bone_id: &str) -> Option<Transform> {
        let mut chain = Vec::new();
        let mut cur = Some(bone_id);
        while let Some(id) = cur {
            if chain.len() > self.bones.len() {
                return None;
            }
            let b = self.bone(id)?;
            chain.push(b.rest);
            cur = b.parent.as_deref();
        }
        Some(
            chain
                .iter()
                .rev()
                .fold(Transform::IDENTITY, |acc, t| acc.compose(t)),
        )
    }

    /// Biến đổi nghỉ của socket trong hệ nhân vật.
    pub fn socket_rest_in_character(&self, socket_id: &str) -> Option<Transform> {
        let s = self.socket(socket_id)?;
        let parent = self.rest_in_character(&s.parent)?;
        Some(parent.compose(&Transform::new(s.offset, s.rotation)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm_character() -> Character {
        let bone = |id: &str, parent: Option<&str>, t: Vec3| Bone {
            id: id.to_string(),
            parent: parent.map(str::to_string),
            rest: Transform::from_translation(t),
        };
        Character {
            id: "lan".into(),
            version: 1,
            skeleton_version: "biped@1".into(),
            height: 1.55,
            style: DocRef::new("ink", 1),
            identity: vec![],
            mirror_policy: MirrorPolicy::Forbid,
            handedness: Some(BodySide::Right),
            bones: vec![
                bone("root", None, Vec3::ZERO),
                bone("shoulder.R", Some("root"), Vec3::new(0.18, 0.0, 1.25)),
                bone("elbow.R", Some("shoulder.R"), Vec3::new(0.0, 0.0, -0.28)),
                bone("wrist.R", Some("elbow.R"), Vec3::new(0.0, 0.0, -0.25)),
            ],
            limbs: vec![Limb {
                chain: LimbChain::ArmRight,
                joints: ["shoulder.R".into(), "elbow.R".into(), "wrist.R".into()],
                lengths: [0.28, 0.25],
                flex_deg: [5.0, 150.0],
                pole: Vec3::new(0.0, -0.6, -0.8),
            }],
            joint_limits: vec![],
            sockets: vec![Socket {
                id: "grip.R".into(),
                parent: "wrist.R".into(),
                offset: Vec3::new(0.0, 0.06, 0.0),
                rotation: Quat::IDENTITY,
            }],
            feet: vec![],
            hip_adjust: None,
            view_frames: vec![],
            eyes: None,
            views: vec![],
            correctives: vec![],
            approval: Approval::Draft,
        }
    }

    #[test]
    fn rest_pose_composes_parent_chain() {
        let c = arm_character();
        let wrist = c.rest_in_character("wrist.R").unwrap();
        assert!(wrist.translation.distance(Vec3::new(0.18, 0.0, 0.72)) < 1e-12);
        let grip = c.socket_rest_in_character("grip.R").unwrap();
        assert!(grip.translation.distance(Vec3::new(0.18, 0.06, 0.72)) < 1e-12);
        assert_eq!(c.chain_of_bone("elbow.R"), Some(LimbChain::ArmRight));
        assert_eq!(c.chain_of_bone("root"), None);
        assert!(c.rest_in_character("nope").is_none());
        assert!(c.limb(LimbChain::ArmLeft).is_none());
    }

    #[test]
    fn parent_cycles_do_not_loop_forever() {
        let mut c = arm_character();
        c.bones[0].parent = Some("wrist.R".into());
        assert!(c.rest_in_character("wrist.R").is_none());
        assert_eq!(c.chain_ending_above("wrist.R"), Some(LimbChain::ArmRight));
        c.limbs.clear();
        assert_eq!(c.chain_ending_above("wrist.R"), None);
    }

    #[test]
    fn sockets_resolve_to_the_limb_whose_end_carries_them() {
        let mut c = arm_character();
        assert_eq!(c.chain_of_socket("grip.R"), Some(LimbChain::ArmRight));
        // Socket gắn vào xương bàn tay dưới cổ tay vẫn thuộc tay phải.
        c.bones.push(Bone {
            id: "hand.R".into(),
            parent: Some("wrist.R".into()),
            rest: Transform::from_translation(Vec3::new(0.0, 0.0, -0.05)),
        });
        c.sockets[0].parent = "hand.R".into();
        assert_eq!(c.chain_of_socket("grip.R"), Some(LimbChain::ArmRight));
        // Socket gắn vào vai hoặc khuỷu không phải đầu mút chi.
        c.sockets[0].parent = "shoulder.R".into();
        assert_eq!(c.chain_of_socket("grip.R"), None);
        assert_eq!(c.chain_of_bone("shoulder.R"), Some(LimbChain::ArmRight));
        c.sockets[0].parent = "elbow.R".into();
        assert_eq!(c.chain_of_socket("grip.R"), None);
        assert_eq!(c.chain_of_socket("khong.co"), None);
    }

    #[test]
    fn anatomical_roles_are_declared_not_guessed() {
        let mut c = arm_character();
        assert!(c.foot(BodySide::Left).is_none());
        assert!(c.foot_socket(BodySide::Left, FootPart::Heel).is_none());
        assert_eq!(c.view_frame_bone(ViewSpace::Body), Some("root"));
        assert_eq!(c.view_frame_bone(ViewSpace::Head), None);
        c.sockets.push(Socket {
            id: "heel.L".into(),
            parent: "root".into(),
            offset: Vec3::ZERO,
            rotation: Quat::IDENTITY,
        });
        c.feet.push(FootSpec {
            side: BodySide::Left,
            heel: Some("heel.L".into()),
            sole: None,
            toe: None,
        });
        c.view_frames.push(ViewFrame {
            space: ViewSpace::Head,
            bone: "shoulder.R".into(),
        });
        c.hip_adjust = Some(HipAdjust {
            bone: "root".into(),
            max_offset: Vec3::new(0.05, 0.05, 0.1),
        });
        c.eyes = Some("grip.R".into());
        assert_eq!(c.foot_socket(BodySide::Left, FootPart::Heel).unwrap().id, "heel.L");
        assert!(c.foot_socket(BodySide::Left, FootPart::Toe).is_none());
        assert!(c.foot_socket(BodySide::Right, FootPart::Heel).is_none());
        assert_eq!(c.view_frame_bone(ViewSpace::Head), Some("shoulder.R"));
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["feet"][0]["heel"], "heel.L");
        assert!(v["feet"][0].get("toe").is_none());
        assert_eq!(v["hipAdjust"]["maxOffset"][2], 0.1);
        assert_eq!(v["viewFrames"][0]["space"], "head");
        assert_eq!(serde_json::from_value::<Character>(v).unwrap(), c);
    }

    #[test]
    fn character_json_round_trip() {
        let c = arm_character();
        let text = String::from_utf8(crate::canon::canonical_bytes(&c).unwrap()).unwrap();
        assert!(text.contains("\"skeletonVersion\":\"biped@1\""));
        assert!(text.contains("\"mirrorPolicy\":\"forbid\""));
        assert!(text.contains("\"chain\":\"arm_right\""));
        let back: Character = crate::canon::from_str_strict(&text).unwrap();
        assert_eq!(back, c);
        let limit: JointLimit = serde_json::from_str(
            r#"{"kind":"hinge","joint":"elbow.R","axis":[1,0,0],"rangeDeg":[5,150]}"#,
        )
        .unwrap();
        assert_eq!(limit.joint(), "elbow.R");
    }
}
