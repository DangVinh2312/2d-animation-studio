//! Góc nhìn của camera so với một hệ quy chiếu của nhân vật hoặc đạo cụ, và chọn góc tranh.
//!
//! Đây là nguồn duy nhất của quy ước yaw/pitch mà `ViewSpec` và `DrawingDomain` dùng. Camera, bộ
//! chọn tranh và công cụ nhập miền góc của họa sĩ đều phải gọi các hàm ở đây.
//!
//! Gọi `d` là vector từ gốc hệ quy chiếu tới camera, viết trong chính hệ đó (+Y là phía trước mặt,
//! +X là bên phải cơ thể, +Z là trên):
//!
//! - `yaw = atan2(d.x, d.y)` theo độ, chuẩn hóa về `(−180, 180]`. 0° là camera ở ngay trước mặt
//!   (thấy mặt), +90° là camera ở bên PHẢI cơ thể (thấy nửa phải), −90° là bên trái, ±180° là sau
//!   lưng. Nhìn từ trên xuống, yaw tăng theo chiều kim đồng hồ.
//! - `pitch = atan2(d.z, √(d.x² + d.y²))` theo độ, trong `[−90, 90]`: dương khi camera cao hơn.
//!
//! Miền yaw là `[lo, hi]` với `−180 ≤ lo < hi ≤ lo + 360`. Miền đi qua ±180° viết bằng `hi > 180`:
//! sau lưng là `[150, 210]`. Bề rộng đúng 360° là cả vòng.
use super::character::{ViewSpace, ViewSpec};
use crate::math::{Transform, Vec3};

/// Chuẩn hóa góc (độ) về `(−180, 180]`.
pub fn wrap_deg(deg: f64) -> f64 {
    let r = deg.rem_euclid(360.0);
    if r > 180.0 {
        r - 360.0
    } else {
        r
    }
}

/// Miền yaw `[lo, hi]` có đúng dạng chuẩn không: `−180 ≤ lo < hi ≤ lo + 360` và `lo ≤ 180`.
pub fn yaw_domain_is_normal(domain: [f64; 2]) -> bool {
    let [lo, hi] = domain;
    (-180.0..=180.0).contains(&lo) && lo < hi && hi <= lo + 360.0
}

/// `yaw` (độ, bất kỳ vòng nào) có nằm trong miền `[lo, hi]` nới thêm `margin` độ mỗi phía không.
pub fn yaw_in_domain(domain: [f64; 2], yaw: f64, margin: f64) -> bool {
    let (lo, hi) = (domain[0] - margin, domain[1] + margin);
    if hi - lo >= 360.0 {
        return true;
    }
    lo + (yaw - lo).rem_euclid(360.0) <= hi
}

/// `pitch` có nằm trong miền `[lo, hi]` nới thêm `margin` độ không.
pub fn pitch_in_domain(domain: [f64; 2], pitch: f64, margin: f64) -> bool {
    domain[0] - margin <= pitch && pitch <= domain[1] + margin
}

/// Tổng bề rộng (độ) phần chung của hai miền yaw trên vòng tròn.
pub fn yaw_overlap(a: [f64; 2], b: [f64; 2]) -> f64 {
    let total: f64 = [-360.0, 0.0, 360.0]
        .iter()
        .map(|k| (a[1].min(b[1] + k) - a[0].max(b[0] + k)).max(0.0))
        .sum();
    total.min(a[1] - a[0]).min(b[1] - b[0]).max(0.0)
}

/// Bề rộng (độ) phần chung của hai miền pitch.
pub fn pitch_overlap(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[1].min(b[1]) - a[0].max(b[0])).max(0.0)
}

/// Miền yaw `inner` có nằm trọn trong `outer` trên vòng tròn không (sai số `eps` độ).
pub fn yaw_domain_within(inner: [f64; 2], outer: [f64; 2], eps: f64) -> bool {
    let width = inner[1] - inner[0];
    if outer[1] - outer[0] >= 360.0 - eps {
        return width <= 360.0 + eps;
    }
    let lo = outer[0] + (inner[0] - outer[0] + eps).rem_euclid(360.0) - eps;
    lo + width <= outer[1] + eps
}

/// Góc nhìn `(yaw, pitch)` theo độ khi camera nằm theo hướng `toward_camera` (thế giới, không cần
/// đơn vị) so với hệ `frame` (biến đổi thế giới của hệ quy chiếu). `None` nếu hướng suy biến hoặc
/// `frame` không nghịch đảo được. Khi camera nằm đúng trên trục dọc, yaw là 0.
pub fn view_angles_toward(toward_camera: Vec3, frame: &Transform) -> Option<(f64, f64)> {
    let d = frame
        .rotation
        .inverse()
        .rotate(toward_camera)
        .normalized()?;
    if !frame.is_valid() {
        return None;
    }
    let flat = d.x.hypot(d.y);
    let yaw = if flat < 1e-12 { 0.0 } else { d.x.atan2(d.y).to_degrees() };
    Some((wrap_deg(yaw), d.z.atan2(flat).to_degrees()))
}

/// Góc nhìn `(yaw, pitch)` theo độ của camera đặt tại `camera` (thế giới) so với hệ `frame`.
/// Với camera trực giao, dùng [`view_angles_toward`] cùng `CameraPose::toward_camera`.
pub fn view_angles(camera: Vec3, frame: &Transform) -> Option<(f64, f64)> {
    view_angles_toward(camera - frame.translation, frame)
}

/// Góc tranh có chứa hướng nhìn không, nới miền thêm `margin` độ.
pub fn view_contains(view: &ViewSpec, yaw: f64, pitch: f64, margin: f64) -> bool {
    yaw_in_domain(view.yaw_deg, yaw, margin) && pitch_in_domain(view.pitch_deg, pitch, margin)
}

/// Chọn góc tranh của hệ `space` cho hướng nhìn `(yaw, pitch)`.
///
/// 1. Nếu `previous` (ID góc đang dùng) vẫn chứa hướng nhìn trong miền nới thêm `hysteresisDeg`
///    của chính nó thì giữ, để không đổi hình qua lại ở biên miền.
/// 2. Ngược lại lấy góc ĐẦU TIÊN theo thứ tự khai báo có miền chứa hướng nhìn.
/// 3. Không góc nào chứa: `None`, người gọi trả `NEED_DRAWING`.
///
/// Trạng thái duyệt và vùng còn thiếu không ảnh hưởng phép chọn; chúng được kiểm riêng.
pub fn select_view<'a>(
    views: &'a [ViewSpec],
    space: ViewSpace,
    yaw: f64,
    pitch: f64,
    previous: Option<&str>,
) -> Option<&'a ViewSpec> {
    let of_space = || views.iter().filter(|v| v.space == space);
    let kept = previous
        .and_then(|id| of_space().find(|v| v.id == id))
        .filter(|v| view_contains(v, yaw, pitch, v.hysteresis_deg.max(0.0)));
    kept.or_else(|| of_space().find(|v| view_contains(v, yaw, pitch, 0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::DocRef;
    use crate::math::Quat;

    fn view(id: &str, space: ViewSpace, yaw: [f64; 2], pitch: [f64; 2], h: f64) -> ViewSpec {
        ViewSpec {
            id: id.into(),
            space,
            yaw_deg: yaw,
            pitch_deg: pitch,
            art: DocRef::new("art", 1),
            approved: true,
            visible: vec![],
            missing: vec![],
            mirror_of: None,
            hysteresis_deg: h,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn yaw_zero_is_in_front_and_positive_is_the_bodys_right() {
        // Nhân vật đứng tại gốc, nghỉ: nhìn +Y, bên phải là +X.
        let frame = Transform::from_translation(Vec3::new(0.0, 0.0, 1.0));
        let at = |x: f64, y: f64, z: f64| view_angles(Vec3::new(x, y, z), &frame).unwrap();
        let (yaw, pitch) = at(0.0, 5.0, 1.0);
        assert!(close(yaw, 0.0) && close(pitch, 0.0), "trước mặt");
        assert!(close(at(5.0, 0.0, 1.0).0, 90.0), "bên phải cơ thể");
        assert!(close(at(-5.0, 0.0, 1.0).0, -90.0), "bên trái cơ thể");
        assert!(close(at(0.0, -5.0, 1.0).0, 180.0), "sau lưng là +180, không phải −180");
        assert!(close(at(5.0, 5.0, 1.0).0, 45.0), "3/4 phải");
        assert!(close(at(-5.0, 5.0, 1.0).0, -45.0), "3/4 trái");
        assert!(close(at(0.0, 5.0, 6.0).1, 45.0), "camera cao hơn thì pitch dương");
        assert!(close(at(0.0, 5.0, -4.0).1, -45.0));
        let (yaw, pitch) = at(0.0, 0.0, 9.0);
        assert!(yaw == 0.0 && close(pitch, 90.0), "ngay trên đỉnh đầu: yaw quy ước là 0");
        assert!(view_angles(frame.translation, &frame).is_none());
    }

    #[test]
    fn angles_follow_the_frame_not_the_world() {
        // Lan của fixture nhìn +X thế giới (xoay −90° quanh Z): camera ở +X là trước mặt cô ấy.
        let frame = Transform::new(Vec3::ZERO, Quat::from_yaw_deg(-90.0));
        assert!(close(view_angles(Vec3::new(5.0, 0.0, 0.0), &frame).unwrap().0, 0.0));
        // Bên phải cơ thể của Lan là −Y thế giới.
        assert!(close(view_angles(Vec3::new(0.0, -5.0, 0.0), &frame).unwrap().0, 90.0));
        assert!(close(view_angles(Vec3::new(0.0, 5.0, 0.0), &frame).unwrap().0, -90.0));
        // Camera trực giao nhìn dọc +Y thế giới: hướng về camera là −Y, tức bên phải của Lan.
        let (yaw, pitch) = view_angles_toward(-Vec3::Y, &frame).unwrap();
        assert!(close(yaw, 90.0) && close(pitch, 0.0));
        assert!(view_angles_toward(Vec3::ZERO, &frame).is_none());
    }

    #[test]
    fn domains_wrap_through_the_back() {
        assert!(close(wrap_deg(190.0), -170.0) && close(wrap_deg(-180.0), 180.0));
        assert_eq!(wrap_deg(180.0), 180.0);
        let back = [150.0, 210.0];
        assert!(yaw_domain_is_normal(back) && yaw_domain_is_normal([-180.0, 180.0]));
        assert!(!yaw_domain_is_normal([-210.0, -150.0]), "lo phải ≥ −180");
        assert!(!yaw_domain_is_normal([-360.0, 360.0]), "rộng hơn một vòng");
        assert!(!yaw_domain_is_normal([20.0, 10.0]));
        for yaw in [150.0, 180.0, -180.0, -170.0, -150.0, 210.0] {
            assert!(yaw_in_domain(back, yaw, 0.0), "{yaw}");
        }
        assert!(!yaw_in_domain(back, 149.0, 0.0) && !yaw_in_domain(back, -149.0, 0.0));
        assert!(yaw_in_domain(back, 146.0, 5.0) && yaw_in_domain(back, -146.0, 5.0));
        assert!(yaw_in_domain([-180.0, 180.0], 77.0, 0.0));
        assert!(pitch_in_domain([-10.0, 10.0], 12.0, 2.0) && !pitch_in_domain([-10.0, 10.0], 12.1, 2.0));
        // Hai miền trùng theo mod 360 chồng nhau hoàn toàn.
        assert!(close(yaw_overlap(back, [-180.0, -150.0]), 30.0));
        assert!(close(yaw_overlap([-30.0, 30.0], [20.0, 80.0]), 10.0));
        assert!(close(yaw_overlap([-30.0, 30.0], [30.0, 80.0]), 0.0));
        assert!(close(yaw_overlap([-180.0, 180.0], [-30.0, 30.0]), 60.0));
        assert!(close(pitch_overlap([-10.0, 10.0], [5.0, 40.0]), 5.0));
        assert!(yaw_domain_within([-10.0, 10.0], [-30.0, 30.0], 1e-9));
        assert!(yaw_domain_within([-180.0, -150.0], back, 1e-9));
        assert!(!yaw_domain_within([100.0, 200.0], [-15.0, 15.0], 1e-9));
        assert!(!yaw_domain_within([-40.0, 10.0], [-30.0, 30.0], 1e-9));
        assert!(yaw_domain_within([-30.0, 30.0], [-30.0, 30.0], 1e-9));
        assert!(yaw_domain_within([0.0, 90.0], [-180.0, 180.0], 1e-9));
    }

    #[test]
    fn selection_is_deterministic_with_hysteresis() {
        let body = ViewSpace::Body;
        let views = [
            view("front", body, [-30.0, 30.0], [-20.0, 20.0], 5.0),
            view("q.R", body, [30.0, 60.0], [-20.0, 20.0], 5.0),
            view("q.L", body, [-60.0, -30.0], [-20.0, 20.0], 5.0),
            view("back", body, [150.0, 210.0], [-20.0, 20.0], 0.0),
            view("head.front", ViewSpace::Head, [-30.0, 30.0], [-20.0, 20.0], 0.0),
        ];
        let pick = |yaw: f64, prev: Option<&str>| {
            select_view(&views, body, yaw, 0.0, prev).map(|v| v.id.as_str())
        };
        assert_eq!(pick(0.0, None), Some("front"));
        assert_eq!(pick(45.0, None), Some("q.R"), "3/4 phải là yaw dương");
        assert_eq!(pick(-45.0, None), Some("q.L"), "3/4 trái là yaw âm");
        assert_eq!(pick(-170.0, None), Some("back"));
        assert_eq!(pick(100.0, None), None, "ngoài miền thì cần tranh");
        // Ở biên 30°: thứ tự khai báo quyết định; góc đang dùng được giữ trong dải trễ.
        assert_eq!(pick(30.0, None), Some("front"));
        assert_eq!(pick(33.0, Some("front")), Some("front"));
        assert_eq!(pick(36.0, Some("front")), Some("q.R"));
        assert_eq!(pick(27.0, Some("q.R")), Some("q.R"));
        assert_eq!(pick(24.0, Some("q.R")), Some("front"));
        // Góc cũ thuộc hệ khác hoặc không tồn tại thì bỏ qua.
        assert_eq!(pick(33.0, Some("head.front")), Some("q.R"));
        assert_eq!(pick(0.0, Some("khong.co")), Some("front"));
        assert!(select_view(&views, body, 0.0, 45.0, None).is_none());
        assert_eq!(
            select_view(&views, ViewSpace::Head, 0.0, 0.0, None).unwrap().id,
            "head.front"
        );
    }
}
