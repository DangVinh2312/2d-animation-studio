//! `Prop`: đạo cụ có hệ trục riêng, hộp va chạm, socket nắm, vùng ngón che và mặt tựa.
//!
//! Hệ đạo cụ là hệ tay phải theo mét. `front` và `up` khai báo hướng "mặt trước" và "phía trên"
//! của vật trong hệ đó. Socket tên `left` / `right` chỉ phía −X / +X của CHÍNH vật, không phải của
//! người cầm.
//!
//! Đạo cụ có bộ phận quay (cánh cửa, tay nắm, nắp hộp) khai báo [`PropHinge`]. Mọi hình học của
//! đạo cụ (điểm và hướng trục bản lề, socket, hộp) được viết trong hệ đạo cụ Ở TƯ THẾ NGHỈ, tức
//! khi mọi góc bản lề bằng 0. Ở góc `θ`, bộ phận quay `θ` độ quanh trục theo quy tắc bàn tay phải,
//! sau khi đã đi theo bộ phận cha: `M(bộ phận) = M(cha) ∘ R(origin, axis, θ)`.
use super::character::ViewSpec;
use super::common::{Approval, BodySide, BoxShape};
use crate::ids::DocRef;
use crate::math::{Quat, Transform, Vec3};
use std::collections::BTreeMap;

choice!(
    /// Vai trò của socket trên đạo cụ.
    "snake_case" pub enum PropSocketKind { Grip, Attach }
);

model!(
    /// Socket trên đạo cụ: vị trí và hướng trong hệ đạo cụ.
    pub struct PropSocket {
        pub id: String,
        pub kind: PropSocketKind,
        pub offset: Vec3,
        pub rotation: Quat,
        /// Bàn tay được thiết kế để nắm socket này, nếu có ràng buộc.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub hand: Option<BodySide>,
        /// ID bản lề mà socket này gắn trên bộ phận quay của nó (ví dụ tay nắm trên cánh cửa).
        /// `offset` và `rotation` vẫn viết ở tư thế nghỉ; bỏ trống là socket trên thân cố định.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub hinge: Option<String>,
    }
);

model!(
    /// Bộ phận quay quanh một bản lề của đạo cụ.
    ///
    /// Trong take, góc của bản lề là dữ liệu nguồn ([`crate::model::HingeTrack`]): tay bám socket
    /// trên bộ phận quay qua tiếp xúc, nên quỹ đạo tay là cung tròn quanh trục chứ không phải
    /// đường thẳng.
    pub struct PropHinge {
        pub id: String,
        /// Bản lề cha khi bộ phận này gắn trên một bộ phận quay khác (tay nắm trên cánh cửa).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub parent: Option<String>,
        /// Một điểm trên trục quay, hệ đạo cụ ở tư thế nghỉ (mét).
        pub origin: Vec3,
        /// Hướng trục quay (vector đơn vị), hệ đạo cụ ở tư thế nghỉ. Góc dương theo quy tắc bàn
        /// tay phải quanh hướng này.
        pub axis: Vec3,
        /// Giới hạn góc (độ). 0 là tư thế nghỉ và phải nằm trong miền.
        pub range_deg: [f64; 2],
        /// Hộp của bộ phận quay ở tư thế nghỉ (hệ đạo cụ); dùng để kiểm vùng quét với thân và chân
        /// diễn viên. Bỏ trống thì bộ phận không tham gia kiểm vùng quét.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub collision: Option<BoxShape>,
    }
);

model!(
    /// Vùng trên đạo cụ nơi ngón tay được phép che vật khi nắm.
    pub struct FingerZone {
        pub id: String,
        /// ID socket nắm mà vùng này thuộc về.
        pub socket: String,
        pub region: BoxShape,
        /// Các lớp tranh của tay được vẽ trước vật trong vùng này, ví dụ `fingers.front`.
        pub layers: Vec<String>,
    }
);

model!(
    /// Mặt tựa của đạo cụ. Trong hệ `frame`, mặt nằm trên XY và pháp tuyến +Z hướng ra ngoài vật.
    pub struct RestFace {
        pub id: String,
        pub frame: Transform,
        pub half_extents: [f64; 2],
    }
);

model!(
    /// Tài liệu đạo cụ có phiên bản.
    pub struct Prop {
        pub id: String,
        pub version: u32,
        #[serde(default)]
        pub label: String,
        /// Hướng mặt trước của vật trong hệ đạo cụ (vector đơn vị).
        pub front: Vec3,
        /// Hướng phía trên của vật trong hệ đạo cụ (vector đơn vị, vuông góc `front`).
        pub up: Vec3,
        pub collision: BoxShape,
        #[serde(default)]
        pub sockets: Vec<PropSocket>,
        #[serde(default)]
        pub finger_zones: Vec<FingerZone>,
        #[serde(default)]
        pub rest_faces: Vec<RestFace>,
        /// Các bộ phận quay quanh bản lề; rỗng là vật cứng một khối.
        #[serde(default)]
        pub hinges: Vec<PropHinge>,
        #[serde(default)]
        pub views: Vec<ViewSpec>,
        pub approval: Approval,
    }
);

impl Prop {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }

    pub fn socket(&self, id: &str) -> Option<&PropSocket> {
        self.sockets.iter().find(|s| s.id == id)
    }

    /// Biến đổi của socket trong hệ đạo cụ ở tư thế nghỉ (mọi góc bản lề bằng 0).
    pub fn socket_local(&self, id: &str) -> Option<Transform> {
        self.socket(id).map(|s| Transform::new(s.offset, s.rotation))
    }

    pub fn hinge(&self, id: &str) -> Option<&PropHinge> {
        self.hinges.iter().find(|h| h.id == id)
    }

    /// Chuyển động của bộ phận quay `hinge_id` so với tư thế nghỉ, trong hệ đạo cụ, khi các bản lề
    /// có góc `angles_deg` (độ; bản lề vắng mặt có góc 0). Điểm `p` của bộ phận ở tư thế nghỉ nằm
    /// tại `motion.apply_point(p)`. `None` nếu bản lề không tồn tại, trục suy biến hoặc chuỗi cha
    /// có vòng.
    pub fn hinge_motion(
        &self,
        hinge_id: &str,
        angles_deg: &BTreeMap<String, f64>,
    ) -> Option<Transform> {
        let mut chain = Vec::new();
        let mut cur = Some(hinge_id);
        while let Some(id) = cur {
            if chain.len() > self.hinges.len() {
                return None;
            }
            let h = self.hinge(id)?;
            let angle = angles_deg.get(id).copied().unwrap_or(0.0);
            let rotation = Quat::from_axis_angle(h.axis, angle.to_radians())?;
            // Quay quanh trục đi qua `origin`: p ↦ origin + R·(p − origin).
            chain.push(Transform::new(h.origin - rotation.rotate(h.origin), rotation));
            cur = h.parent.as_deref();
        }
        Some(
            chain
                .iter()
                .rev()
                .fold(Transform::IDENTITY, |acc, t| acc.compose(t)),
        )
    }

    /// Biến đổi của socket trong hệ đạo cụ khi các bản lề có góc `angles_deg`. Với socket trên
    /// thân cố định, kết quả trùng [`Prop::socket_local`].
    pub fn socket_local_at(
        &self,
        id: &str,
        angles_deg: &BTreeMap<String, f64>,
    ) -> Option<Transform> {
        let s = self.socket(id)?;
        let rest = Transform::new(s.offset, s.rotation);
        match &s.hinge {
            None => Some(rest),
            Some(h) => Some(self.hinge_motion(h, angles_deg)?.compose(&rest)),
        }
    }

    pub fn rest_face(&self, id: &str) -> Option<&RestFace> {
        self.rest_faces.iter().find(|f| f.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_sockets_are_prop_relative() {
        let json = r#"{
            "id": "box", "version": 1, "front": [0, 1, 0], "up": [0, 0, 1],
            "collision": {"center": [0, 0, 0], "halfExtents": [0.16, 0.16, 0.095]},
            "sockets": [
                {"id": "left", "kind": "grip", "offset": [-0.16, 0, 0], "rotation": [0, 0, 0, 1]},
                {"id": "right", "kind": "grip", "offset": [0.16, 0, 0], "rotation": [0, 0, 0, 1], "hand": "left"}
            ],
            "fingerZones": [{
                "id": "left.fingers", "socket": "left",
                "region": {"center": [-0.15, 0, 0], "halfExtents": [0.02, 0.16, 0.05]},
                "layers": ["fingers.front"]
            }],
            "approval": "draft"
        }"#;
        let p: Prop = crate::canon::from_str_strict(json).unwrap();
        assert!(p.socket_local("left").unwrap().translation.x < 0.0);
        assert_eq!(p.socket("right").unwrap().hand, Some(BodySide::Left));
        assert!(p.socket("top").is_none() && p.rest_face("bottom").is_none());
        assert_eq!(p.doc_ref().to_string(), "box@1");
        assert_eq!(p.finger_zones[0].layers, vec!["fingers.front"]);
        assert!(p.hinges.is_empty());
    }

    #[test]
    fn hinged_parts_swing_their_sockets_on_arcs() {
        // Cửa: khung cố định, cánh quay quanh trục Z tại gốc, tay nắm quay trên cánh quanh trục X.
        let json = r#"{
            "id": "door", "version": 1, "front": [0, 1, 0], "up": [0, 0, 1],
            "collision": {"center": [0.45, 0, 1], "halfExtents": [0.5, 0.05, 1]},
            "sockets": [
                {"id": "frame", "kind": "attach", "offset": [0, 0, 1], "rotation": [0, 0, 0, 1]},
                {"id": "handle", "kind": "grip", "offset": [0.8, 0.1, 1], "rotation": [0, 0, 0, 1],
                 "hinge": "lever"}
            ],
            "hinges": [
                {"id": "leaf", "origin": [0, 0, 0], "axis": [0, 0, 1], "rangeDeg": [0, 110],
                 "collision": {"center": [0.45, 0, 1], "halfExtents": [0.45, 0.02, 1]}},
                {"id": "lever", "parent": "leaf", "origin": [0.8, 0, 1], "axis": [0, 1, 0],
                 "rangeDeg": [-45, 0]}
            ],
            "approval": "draft"
        }"#;
        let p: Prop = crate::canon::from_str_strict(json).unwrap();
        let angles = |leaf: f64, lever: f64| {
            BTreeMap::from([("leaf".to_string(), leaf), ("lever".to_string(), lever)])
        };
        let near = |a: Vec3, b: Vec3| a.distance(b) < 1e-12;
        // Tư thế nghỉ: trùng socket_local; socket trên khung không bao giờ đổi.
        let rest = p.socket_local_at("handle", &BTreeMap::new()).unwrap();
        assert_eq!(rest, p.socket_local("handle").unwrap());
        let frame = p.socket_local_at("frame", &angles(90.0, -30.0)).unwrap();
        assert_eq!(frame, p.socket_local("frame").unwrap());
        // Mở cánh 90° quanh +Z: điểm (0.8, 0.1, 1) đi tới (−0.1, 0.8, 1), bán kính giữ nguyên.
        let open = p.socket_local_at("handle", &angles(90.0, 0.0)).unwrap();
        assert!(near(open.translation, Vec3::new(-0.1, 0.8, 1.0)), "{open:?}");
        assert!(near(open.rotation.rotate(Vec3::X), Vec3::Y));
        // Gạt tay nắm −90° quanh trục Y qua (0.8, 0, 1) khi cánh đóng: (0, 0.1, 0) lệch trục giữ
        // nguyên vì nằm dọc trục; thêm một điểm lệch trục để thấy cung.
        let lever = p.hinge_motion("lever", &angles(0.0, -90.0)).unwrap();
        assert!(near(lever.apply_point(Vec3::new(0.8, 0.1, 1.0)), Vec3::new(0.8, 0.1, 1.0)));
        assert!(near(lever.apply_point(Vec3::new(0.9, 0.0, 1.0)), Vec3::new(0.8, 0.0, 1.1)));
        // Bộ phận con đi theo cha: gạt tay nắm rồi mở cánh.
        let both = p.hinge_motion("lever", &angles(90.0, -90.0)).unwrap();
        assert!(near(both.apply_point(Vec3::new(0.9, 0.0, 1.0)), Vec3::new(0.0, 0.8, 1.1)));
        // Bản lề lạ và chuỗi cha có vòng không cho kết quả.
        assert!(p.hinge_motion("ghost", &BTreeMap::new()).is_none());
        let mut looped = p.clone();
        looped.hinges[0].parent = Some("lever".into());
        assert!(looped.hinge_motion("lever", &BTreeMap::new()).is_none());
        assert!(looped.socket_local_at("handle", &BTreeMap::new()).is_none());
    }
}
