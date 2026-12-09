//! Kiểu dùng chung giữa các tài liệu.
use crate::clock::Tick;
use crate::math::{Quat, Transform, Vec3};

choice!(
    /// Trạng thái duyệt của tài liệu. Chỉ con người chuyển sang `approved`.
    "snake_case" pub enum Approval { Draft, Review, Approved, Rejected }
);

choice!(
    /// Bên cơ thể. Luôn theo cơ thể nhân vật, không theo màn hình.
    "snake_case" pub enum BodySide { Left, Right }
);

impl BodySide {
    pub fn opposite(self) -> BodySide {
        match self {
            BodySide::Left => BodySide::Right,
            BodySide::Right => BodySide::Left,
        }
    }

    /// Dấu của trục X trong hệ nhân vật: phải là `+1`, trái là `−1`.
    pub fn sign(self) -> f64 {
        match self {
            BodySide::Left => -1.0,
            BodySide::Right => 1.0,
        }
    }

    /// Hậu tố ID theo quy ước: `L` hoặc `R`.
    pub fn suffix(self) -> &'static str {
        match self {
            BodySide::Left => "L",
            BodySide::Right => "R",
        }
    }
}

choice!(
    /// Cách nội suy từ khóa này tới khóa kế tiếp.
    "snake_case" pub enum Interp {
        /// Giữ giá trị của khóa này tới khóa kế tiếp.
        Hold,
        Linear,
        /// `u²(3 − 2u)`, cùng công thức `ease` của bài thử trao hộp.
        Smoothstep,
    }
);

impl Interp {
    /// Hệ số trộn cho tham số `u` trong `[0, 1]` (được kẹp).
    pub fn ease(self, u: f64) -> f64 {
        let u = u.clamp(0.0, 1.0);
        match self {
            Interp::Hold => 0.0,
            Interp::Linear => u,
            Interp::Smoothstep => u * u * (3.0 - 2.0 * u),
        }
    }
}

choice!(
    /// Chính sách lật gương tranh. `forbid` khi nhân vật có dấu bất đối xứng.
    "snake_case" pub enum MirrorPolicy { Forbid, Review, Allow }
);

model!(
    /// Kích thước ảnh theo pixel. Gốc trên-trái, Y xuống.
    pub struct ImageSize {
        pub width: u32,
        pub height: u32,
    }
);

model!(
    /// Khóa biến đổi theo thời gian. Khóa phải nằm trên biên khung và tăng nghiêm ngặt theo `tick`.
    pub struct TransformKey {
        pub tick: Tick,
        pub transform: Transform,
        pub interp: Interp,
    }
);

model!(
    /// Khóa đích điểm (và hướng nếu có) theo thời gian.
    pub struct TargetKey {
        pub tick: Tick,
        pub position: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub rotation: Option<Quat>,
        pub interp: Interp,
    }
);

model!(
    /// Khóa góc (độ) theo thời gian, dùng cho bản lề của đạo cụ.
    pub struct AngleKey {
        pub tick: Tick,
        pub angle_deg: f64,
        pub interp: Interp,
    }
);

model!(
    /// Hộp theo trục trong hệ cục bộ của vật.
    pub struct BoxShape {
        pub center: Vec3,
        pub half_extents: Vec3,
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_use_snake_case() {
        assert_eq!(
            serde_json::to_string(&Approval::Approved).unwrap(),
            "\"approved\""
        );
        assert_eq!(
            serde_json::to_string(&Interp::Smoothstep).unwrap(),
            "\"smoothstep\""
        );
        assert_eq!(
            serde_json::from_str::<MirrorPolicy>("\"forbid\"").unwrap(),
            MirrorPolicy::Forbid
        );
        assert!(serde_json::from_str::<BodySide>("\"Right\"").is_err());
    }

    #[test]
    fn body_side_is_body_relative() {
        assert_eq!(BodySide::Right.sign(), 1.0);
        assert_eq!(BodySide::Left.opposite(), BodySide::Right);
        assert_eq!(BodySide::Left.suffix(), "L");
    }

    #[test]
    fn interp_matches_lab_ease() {
        assert_eq!(Interp::Smoothstep.ease(0.5), 0.5);
        assert_eq!(Interp::Smoothstep.ease(-1.0), 0.0);
        assert_eq!(Interp::Smoothstep.ease(2.0), 1.0);
        assert_eq!(Interp::Hold.ease(0.99), 0.0);
        assert_eq!(Interp::Linear.ease(0.25), 0.25);
    }
}
