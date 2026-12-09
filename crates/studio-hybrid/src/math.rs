//! Toán 3D cho chế độ hybrid.
//!
//! Quy ước: hệ tay phải, mét, Z lên, sàn là mặt XY. Nhân vật ở tư thế nghỉ nhìn về +Y,
//! +X là bên phải cơ thể. Quaternion lưu theo thứ tự `xyzw` và phải có độ dài đơn vị.
//! Camera nhìn theo −Z cục bộ, +Y cục bộ là phía trên ảnh.
//!
//! Mọi hình học dùng `f64`. JSON ghi `Vec3` là `[x, y, z]`, `Quat` là `[x, y, z, w]`.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::ops::{Add, Mul, Neg, Sub};
use ts_rs::TS;

/// Sai số cho phép khi kiểm quaternion đơn vị.
pub const UNIT_EPS: f64 = 1e-6;

/// Vector 3 chiều, đơn vị mét khi là vị trí.
#[derive(Debug, Clone, Copy, PartialEq, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "[f64; 3]"))]
#[ts(export, export_to = "hybrid/", type = "[number, number, number]")]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Serialize for Vec3 {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        [self.x, self.y, self.z].serialize(s)
    }
}

impl<'de> Deserialize<'de> for Vec3 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let [x, y, z] = <[f64; 3]>::deserialize(d)?;
        Ok(Vec3 { x, y, z })
    }
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);
    pub const X: Vec3 = Vec3::new(1.0, 0.0, 0.0);
    pub const Y: Vec3 = Vec3::new(0.0, 1.0, 0.0);
    pub const Z: Vec3 = Vec3::new(0.0, 0.0, 1.0);

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Vec3 { x, y, z }
    }

    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    /// Tích có hướng theo quy tắc bàn tay phải: `X × Y = Z`.
    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn distance(self, o: Vec3) -> f64 {
        (self - o).length()
    }

    /// Trả `None` nếu vector quá ngắn hoặc không hữu hạn. Không tự chọn hướng thay thế.
    pub fn normalized(self) -> Option<Vec3> {
        let l = self.length();
        (l.is_finite() && l > 1e-12).then(|| self * (1.0 / l))
    }

    pub fn lerp(self, o: Vec3, t: f64) -> Vec3 {
        self + (o - self) * t
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn is_unit(self, eps: f64) -> bool {
        self.is_finite() && (self.length() - 1.0).abs() <= eps
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f64) -> Vec3 {
        Vec3::new(self.x * k, self.y * k, self.z * k)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

/// Quaternion xoay, thứ tự `xyzw`. Dữ liệu lưu phải có độ dài đơn vị.
#[derive(Debug, Clone, Copy, PartialEq, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "[f64; 4]"))]
#[ts(
    export,
    export_to = "hybrid/",
    type = "[number, number, number, number]"
)]
pub struct Quat {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Serialize for Quat {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        [self.x, self.y, self.z, self.w].serialize(s)
    }
}

impl<'de> Deserialize<'de> for Quat {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let [x, y, z, w] = <[f64; 4]>::deserialize(d)?;
        Ok(Quat { x, y, z, w })
    }
}

impl Default for Quat {
    fn default() -> Self {
        Quat::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Quat = Quat::new(0.0, 0.0, 0.0, 1.0);

    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Quat { x, y, z, w }
    }

    pub fn norm(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn dot(self, o: Quat) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }

    pub fn is_unit(self, eps: f64) -> bool {
        self.is_finite() && (self.norm() - 1.0).abs() <= eps
    }

    /// Chuẩn hóa về độ dài đơn vị. `None` nếu độ dài gần 0 hoặc không hữu hạn.
    pub fn normalize(self) -> Option<Quat> {
        let n = self.norm();
        (n.is_finite() && n > 1e-12).then(|| {
            let k = 1.0 / n;
            Quat::new(self.x * k, self.y * k, self.z * k, self.w * k)
        })
    }

    /// Xoay `angle` radian quanh `axis` theo quy tắc bàn tay phải. `None` nếu trục suy biến.
    pub fn from_axis_angle(axis: Vec3, angle: f64) -> Option<Quat> {
        let a = axis.normalized()?;
        if !angle.is_finite() {
            return None;
        }
        let (s, c) = (angle * 0.5).sin_cos();
        Some(Quat::new(a.x * s, a.y * s, a.z * s, c))
    }

    /// Xoay quanh trục Z (yaw) theo độ, dương là ngược chiều kim đồng hồ khi nhìn từ trên xuống.
    pub fn from_yaw_deg(deg: f64) -> Quat {
        let (s, c) = (deg.to_radians() * 0.5).sin_cos();
        Quat::new(0.0, 0.0, s, c)
    }

    pub fn conjugate(self) -> Quat {
        Quat::new(-self.x, -self.y, -self.z, self.w)
    }

    /// Nghịch đảo của quaternion đơn vị.
    pub fn inverse(self) -> Quat {
        self.conjugate()
    }

    /// Tích Hamilton: `a.mul(b)` áp `b` trước rồi tới `a`.
    pub fn mul(self, b: Quat) -> Quat {
        let a = self;
        Quat::new(
            a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
            a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        )
    }

    /// Xoay vector bằng quaternion đơn vị.
    pub fn rotate(self, v: Vec3) -> Vec3 {
        let u = Vec3::new(self.x, self.y, self.z);
        let t = u.cross(v) * 2.0;
        v + t * self.w + u.cross(t)
    }

    /// Nội suy cầu theo cung ngắn: đổi dấu `b` khi tích vô hướng âm.
    /// Khi hai quaternion gần trùng nhau thì nội suy tuyến tính rồi chuẩn hóa.
    pub fn slerp(self, b: Quat, t: f64) -> Quat {
        let mut d = self.dot(b);
        let mut b = b;
        if d < 0.0 {
            b = Quat::new(-b.x, -b.y, -b.z, -b.w);
            d = -d;
        }
        let (ka, kb) = if d > 1.0 - 1e-9 {
            (1.0 - t, t)
        } else {
            let th = d.clamp(-1.0, 1.0).acos();
            let s = th.sin();
            (((1.0 - t) * th).sin() / s, (t * th).sin() / s)
        };
        Quat::new(
            self.x * ka + b.x * kb,
            self.y * ka + b.y * kb,
            self.z * ka + b.z * kb,
            self.w * ka + b.w * kb,
        )
        .normalize()
        .unwrap_or(self)
    }

    /// Góc (radian, trong `[0, π]`) của phép xoay đưa `self` về `o`.
    ///
    /// Tính từ quaternion tương đối bằng `2·atan2(|phần vector|, |phần vô hướng|)`; công thức
    /// `2·acos(|dot|)` mất nửa số chữ số có nghĩa khi góc nhỏ.
    pub fn angle_to(self, o: Quat) -> f64 {
        let d = self.conjugate().mul(o);
        2.0 * Vec3::new(d.x, d.y, d.z).length().atan2(d.w.abs())
    }

    /// Phép xoay ngắn nhất đưa hướng `from` về hướng `to` (không cần đơn vị). `None` nếu một
    /// vector suy biến. Khi hai hướng đối nhau, xoay 180° quanh một trục vuông góc chọn tất định.
    pub fn from_to(from: Vec3, to: Vec3) -> Option<Quat> {
        let (a, b) = (from.normalized()?, to.normalized()?);
        let d = a.dot(b);
        if d < -1.0 + 1e-12 {
            let helper = if a.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
            let axis = a.cross(helper).normalized()?;
            return Some(Quat::new(axis.x, axis.y, axis.z, 0.0));
        }
        let c = a.cross(b);
        Quat::new(c.x, c.y, c.z, 1.0 + d).normalize()
    }

    /// Tách `self = swing · twist`: `twist` xoay quanh `axis` (đơn vị), `swing` xoay quanh trục
    /// vuông góc với `axis`. Dùng cho giới hạn khớp cầu (nón lắc + miền xoắn). `None` nếu trục
    /// suy biến. Khi phép xoay là đúng 180° quanh trục vuông góc `axis`, xoắn là đơn vị.
    pub fn swing_twist(self, axis: Vec3) -> Option<(Quat, Quat)> {
        let a = axis.normalized()?;
        let p = a * Vec3::new(self.x, self.y, self.z).dot(a);
        let twist = Quat::new(p.x, p.y, p.z, self.w)
            .normalize()
            .unwrap_or(Quat::IDENTITY);
        Some((self.mul(twist.conjugate()), twist))
    }

    /// Góc xoay có dấu (radian, trong `(−π, π]`) của quaternion quanh trục chính của nó chiếu lên
    /// `axis`; với kết quả `twist` của [`Quat::swing_twist`] đây là góc xoắn.
    pub fn signed_angle_about(self, axis: Vec3) -> f64 {
        let s = Vec3::new(self.x, self.y, self.z).dot(axis);
        let angle = 2.0 * s.atan2(self.w);
        if angle > std::f64::consts::PI {
            angle - 2.0 * std::f64::consts::PI
        } else if angle <= -std::f64::consts::PI {
            angle + 2.0 * std::f64::consts::PI
        } else {
            angle
        }
    }

    /// Ma trận xoay 3×3 theo hàng; cột là ảnh của các trục X, Y, Z.
    pub fn to_matrix(self) -> [[f64; 3]; 3] {
        let (x, y, z) = (
            self.rotate(Vec3::X),
            self.rotate(Vec3::Y),
            self.rotate(Vec3::Z),
        );
        [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]]
    }

    /// Dựng quaternion từ ba trục trực chuẩn tay phải (ảnh của X, Y, Z).
    /// `None` nếu bộ trục không trực chuẩn hoặc lệch tay.
    pub fn from_axes(x: Vec3, y: Vec3, z: Vec3) -> Option<Quat> {
        let ok = x.is_unit(1e-6)
            && y.is_unit(1e-6)
            && z.is_unit(1e-6)
            && x.dot(y).abs() < 1e-6
            && x.cross(y).distance(z) < 1e-6;
        if !ok {
            return None;
        }
        let (m00, m11, m22) = (x.x, y.y, z.z);
        let tr = m00 + m11 + m22;
        let q = if tr > 0.0 {
            let s = (tr + 1.0).sqrt() * 2.0;
            Quat::new((y.z - z.y) / s, (z.x - x.z) / s, (x.y - y.x) / s, 0.25 * s)
        } else if m00 > m11 && m00 > m22 {
            let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
            Quat::new(0.25 * s, (y.x + x.y) / s, (z.x + x.z) / s, (y.z - z.y) / s)
        } else if m11 > m22 {
            let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
            Quat::new((y.x + x.y) / s, 0.25 * s, (z.y + y.z) / s, (z.x - x.z) / s)
        } else {
            let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
            Quat::new((z.x + x.z) / s, (z.y + y.z) / s, 0.25 * s, (x.y - y.x) / s)
        };
        q.normalize()
    }
}

fn one() -> f64 {
    1.0
}

/// Phép biến đổi cứng có co giãn đều: `p' = translation + rotation · (scale · p)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct Transform {
    pub translation: Vec3,
    #[serde(default)]
    pub rotation: Quat,
    #[serde(default = "one")]
    pub scale: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Transform::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: 1.0,
    };

    pub fn new(translation: Vec3, rotation: Quat) -> Self {
        Transform {
            translation,
            rotation,
            scale: 1.0,
        }
    }

    pub fn from_translation(translation: Vec3) -> Self {
        Transform::new(translation, Quat::IDENTITY)
    }

    pub fn apply_point(&self, p: Vec3) -> Vec3 {
        self.translation + self.rotation.rotate(p * self.scale)
    }

    /// Biến đổi hướng hoặc độ dời: xoay và co giãn, không dịch.
    pub fn apply_vector(&self, v: Vec3) -> Vec3 {
        self.rotation.rotate(v * self.scale)
    }

    /// `parent.compose(&child)`: đưa điểm từ hệ con ra hệ của `parent`.
    pub fn compose(&self, child: &Transform) -> Transform {
        Transform {
            translation: self.apply_point(child.translation),
            rotation: self.rotation.mul(child.rotation),
            scale: self.scale * child.scale,
        }
    }

    /// Nghịch đảo. `None` nếu scale không dương hoặc dữ liệu không hữu hạn.
    pub fn inverse(&self) -> Option<Transform> {
        if !self.is_valid() {
            return None;
        }
        let r = self.rotation.inverse();
        let s = 1.0 / self.scale;
        Some(Transform {
            translation: r.rotate(-self.translation) * s,
            rotation: r,
            scale: s,
        })
    }

    pub fn is_finite(&self) -> bool {
        self.translation.is_finite() && self.rotation.is_finite() && self.scale.is_finite()
    }

    /// Hữu hạn, quaternion đơn vị và scale dương.
    pub fn is_valid(&self) -> bool {
        self.is_finite() && self.rotation.is_unit(UNIT_EPS) && self.scale > 0.0
    }

    /// Biến đổi cứng: hợp lệ và `scale` bằng 1 (trong `eps`).
    pub fn is_rigid(&self, eps: f64) -> bool {
        self.is_valid() && (self.scale - 1.0).abs() <= eps
    }

    /// Biến đổi đặt tại `eye`, trục −Z cục bộ hướng về `target`, +Y cục bộ gần `up` nhất (quy ước
    /// camera của crate). `None` nếu `eye` trùng `target` hoặc hướng nhìn song song với `up`.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Option<Transform> {
        let back = (eye - target).normalized()?;
        let right = up.cross(back).normalized()?;
        let cam_up = back.cross(right);
        Some(Transform::new(eye, Quat::from_axes(right, cam_up, back)?))
    }

    /// Nội suy: vị trí và scale tuyến tính, hướng theo slerp cung ngắn.
    pub fn interpolate(&self, o: &Transform, t: f64) -> Transform {
        Transform {
            translation: self.translation.lerp(o.translation, t),
            rotation: self.rotation.slerp(o.rotation, t),
            scale: self.scale + (o.scale - self.scale) * t,
        }
    }
}

/// Ma trận 4×4 theo hàng, nhân với vector cột: `p' = M · p`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4(pub [[f64; 4]; 4]);

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    pub fn from_transform(t: &Transform) -> Mat4 {
        let r = t.rotation.to_matrix();
        let (s, p) = (t.scale, t.translation);
        Mat4([
            [r[0][0] * s, r[0][1] * s, r[0][2] * s, p.x],
            [r[1][0] * s, r[1][1] * s, r[1][2] * s, p.y],
            [r[2][0] * s, r[2][1] * s, r[2][2] * s, p.z],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// `a.mul(&b)` áp `b` trước rồi tới `a`.
    pub fn mul(&self, b: &Mat4) -> Mat4 {
        let mut m = [[0.0; 4]; 4];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..4).map(|k| self.0[i][k] * b.0[k][j]).sum();
            }
        }
        Mat4(m)
    }

    /// Nhân với điểm đồng nhất `(p, 1)`, trả `(xyz, w)` chưa chia phối cảnh.
    pub fn mul_point(&self, p: Vec3) -> (Vec3, f64) {
        let m = &self.0;
        let row = |i: usize| m[i][0] * p.x + m[i][1] * p.y + m[i][2] * p.z + m[i][3];
        (Vec3::new(row(0), row(1), row(2)), row(3))
    }

    /// Biến đổi điểm rồi chia cho `w`. `None` khi `w` gần 0 hoặc kết quả không hữu hạn.
    pub fn project_point(&self, p: Vec3) -> Option<Vec3> {
        let (v, w) = self.mul_point(p);
        let out = v * (1.0 / w);
        (w.abs() > 1e-12 && out.is_finite()).then_some(out)
    }

    /// Nghịch đảo tổng quát bằng khử Gauss–Jordan có chọn trụ. `None` nếu ma trận suy biến hoặc
    /// không hữu hạn.
    pub fn inverse(&self) -> Option<Mat4> {
        if !self.is_finite() {
            return None;
        }
        let mut a = self.0;
        let mut inv = Mat4::IDENTITY.0;
        for col in 0..4 {
            let pivot = (col..4).max_by(|i, j| a[*i][col].abs().total_cmp(&a[*j][col].abs()))?;
            if a[pivot][col].abs() < 1e-300 {
                return None;
            }
            a.swap(col, pivot);
            inv.swap(col, pivot);
            let k = 1.0 / a[col][col];
            for j in 0..4 {
                a[col][j] *= k;
                inv[col][j] *= k;
            }
            for i in (0..4).filter(|i| *i != col) {
                let f = a[i][col];
                if f != 0.0 {
                    for j in 0..4 {
                        a[i][j] -= f * a[col][j];
                        inv[i][j] -= f * inv[col][j];
                    }
                }
            }
        }
        let out = Mat4(inv);
        out.is_finite().then_some(out)
    }

    pub fn transpose(&self) -> Mat4 {
        let mut m = [[0.0; 4]; 4];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = self.0[j][i];
            }
        }
        Mat4(m)
    }

    pub fn is_finite(&self) -> bool {
        self.0.iter().flatten().all(|v| v.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-12
    }

    #[test]
    fn right_handed_axes() {
        assert_eq!(Vec3::X.cross(Vec3::Y), Vec3::Z);
        assert_eq!(Vec3::Y.cross(Vec3::Z), Vec3::X);
        assert_eq!(Vec3::Z.cross(Vec3::X), Vec3::Y);
        // Nhân vật nhìn +Y, Z lên: bên phải cơ thể = hướng nhìn × hướng lên = +X.
        assert_eq!(Vec3::Y.cross(Vec3::Z), Vec3::X);
        assert!(Vec3::ZERO.normalized().is_none());
        assert!(Vec3::new(f64::NAN, 0.0, 0.0).normalized().is_none());
    }

    #[test]
    fn quat_rotation_follows_right_hand_rule() {
        let q = Quat::from_axis_angle(Vec3::Z, FRAC_PI_2).unwrap();
        assert!(close(q.rotate(Vec3::X), Vec3::Y));
        assert!(close(q.rotate(Vec3::Y), -Vec3::X));
        assert!(close(Quat::from_yaw_deg(90.0).rotate(Vec3::X), Vec3::Y));
        assert!(Quat::from_axis_angle(Vec3::ZERO, 1.0).is_none());
        assert!(Quat::from_axis_angle(Vec3::Z, f64::INFINITY).is_none());
        // xyzw: thành phần thứ tư là w.
        let json = serde_json::to_string(&Quat::IDENTITY).unwrap();
        assert_eq!(json, "[0.0,0.0,0.0,1.0]");
        assert!(serde_json::from_str::<Quat>("[0,0,0]").is_err());
    }

    #[test]
    fn quat_mul_order_and_inverse() {
        let a = Quat::from_axis_angle(Vec3::Z, FRAC_PI_2).unwrap();
        let b = Quat::from_axis_angle(Vec3::X, FRAC_PI_2).unwrap();
        // a.mul(b): áp b trước. X→(b)X→(a)Y; Y→(b)Z→(a)Z.
        assert!(close(a.mul(b).rotate(Vec3::X), Vec3::Y));
        assert!(close(a.mul(b).rotate(Vec3::Y), Vec3::Z));
        let v = Vec3::new(0.3, -1.2, 2.0);
        assert!(close(a.inverse().rotate(a.rotate(v)), v));
        assert!(Quat::new(0.0, 0.0, 0.0, 2.0).normalize().unwrap().is_unit(1e-12));
        assert!(Quat::new(0.0, 0.0, 0.0, 0.0).normalize().is_none());
        assert!(!Quat::new(0.0, 0.0, 0.0, 1.01).is_unit(UNIT_EPS));
    }

    #[test]
    fn slerp_takes_short_arc() {
        let a = Quat::IDENTITY;
        let b = Quat::from_axis_angle(Vec3::Z, FRAC_PI_2).unwrap();
        let neg = Quat::new(-b.x, -b.y, -b.z, -b.w);
        let m1 = a.slerp(b, 0.5);
        let m2 = a.slerp(neg, 0.5);
        assert!(close(m1.rotate(Vec3::X), m2.rotate(Vec3::X)));
        let want = Quat::from_axis_angle(Vec3::Z, FRAC_PI_2 / 2.0).unwrap();
        assert!(m1.angle_to(want) < 1e-12);
        assert!(a.slerp(b, 0.0).angle_to(a) < 1e-12);
        assert!(a.slerp(b, 1.0).angle_to(b) < 1e-12);
        assert!(a.slerp(a, 0.3).is_unit(1e-12));
        assert!((a.angle_to(b) - FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn axes_round_trip() {
        for q in [
            Quat::IDENTITY,
            Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0), 2.5).unwrap(),
            Quat::from_axis_angle(Vec3::X, PI).unwrap(),
            Quat::from_axis_angle(Vec3::Y, PI).unwrap(),
            Quat::from_axis_angle(Vec3::Z, PI).unwrap(),
        ] {
            let back =
                Quat::from_axes(q.rotate(Vec3::X), q.rotate(Vec3::Y), q.rotate(Vec3::Z)).unwrap();
            assert!(q.angle_to(back) < 1e-9);
        }
        // Bộ trục tay trái bị từ chối.
        assert!(Quat::from_axes(Vec3::X, Vec3::Y, -Vec3::Z).is_none());
    }

    #[test]
    fn transform_compose_inverse_apply() {
        let parent = Transform {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::from_yaw_deg(90.0),
            scale: 2.0,
        };
        let child = Transform::new(Vec3::new(0.5, 0.0, 0.0), Quat::from_yaw_deg(-30.0));
        let p = Vec3::new(0.1, 0.2, 0.3);
        let world = parent.compose(&child);
        assert!(close(
            world.apply_point(p),
            parent.apply_point(child.apply_point(p))
        ));
        let inv = world.inverse().unwrap();
        assert!(close(inv.apply_point(world.apply_point(p)), p));
        assert!(close(parent.apply_vector(Vec3::X), Vec3::Y * 2.0));
        let bad = Transform {
            scale: 0.0,
            ..Transform::IDENTITY
        };
        assert!(bad.inverse().is_none() && !bad.is_valid());
        let m = Mat4::from_transform(&world);
        assert!(close(m.project_point(p).unwrap(), world.apply_point(p)));
        let mm = Mat4::from_transform(&parent).mul(&Mat4::from_transform(&child));
        assert!(close(mm.mul_point(p).0, world.apply_point(p)));
        assert_eq!(Mat4::IDENTITY.transpose(), Mat4::IDENTITY);
        assert!(m.is_finite());
    }

    #[test]
    fn transform_json_defaults_and_strictness() {
        let t: Transform = serde_json::from_str(r#"{"translation":[1,2,3]}"#).unwrap();
        assert_eq!(t, Transform::from_translation(Vec3::new(1.0, 2.0, 3.0)));
        assert!(serde_json::from_str::<Transform>(r#"{"translation":[1,2,3],"skew":1}"#).is_err());
        let half = Transform::IDENTITY.interpolate(&t, 0.5);
        assert!(close(half.translation, Vec3::new(0.5, 1.0, 1.5)));
    }

    #[test]
    fn angle_to_is_accurate_at_small_and_large_angles() {
        for angle in [1e-9, 1e-8, 1e-7, 1e-6, 1e-3, 1.0, 3.0, PI] {
            let q = Quat::from_axis_angle(Vec3::new(1.0, 2.0, -0.5), angle).unwrap();
            let got = Quat::IDENTITY.angle_to(q);
            assert!((got - angle).abs() <= 1e-9 * angle + 1e-15, "{angle:e} -> {got:e}");
            // q và −q là cùng một phép xoay.
            let neg = Quat::new(-q.x, -q.y, -q.z, -q.w);
            assert!(q.angle_to(neg) < 1e-15);
        }
    }

    #[test]
    fn from_to_and_swing_twist() {
        let q = Quat::from_to(Vec3::Y * 3.0, Vec3::X).unwrap();
        assert!(close(q.rotate(Vec3::Y), Vec3::X));
        assert!((q.angle_to(Quat::IDENTITY) - FRAC_PI_2).abs() < 1e-12);
        assert_eq!(Quat::from_to(Vec3::Z, Vec3::Z).unwrap(), Quat::IDENTITY);
        let flip = Quat::from_to(Vec3::Z, -Vec3::Z).unwrap();
        assert!(close(flip.rotate(Vec3::Z), -Vec3::Z) && flip.is_unit(1e-12));
        assert!(Quat::from_to(Vec3::ZERO, Vec3::X).is_none());

        let twist_in = Quat::from_axis_angle(Vec3::Z, 0.7).unwrap();
        let swing_in = Quat::from_axis_angle(Vec3::X, 0.4).unwrap();
        let q = swing_in.mul(twist_in);
        let (swing, twist) = q.swing_twist(Vec3::Z).unwrap();
        assert!(swing.angle_to(swing_in) < 1e-12 && twist.angle_to(twist_in) < 1e-12);
        assert!(swing.mul(twist).angle_to(q) < 1e-12);
        assert!((twist.signed_angle_about(Vec3::Z) - 0.7).abs() < 1e-12);
        let back = Quat::from_axis_angle(Vec3::Z, -0.7).unwrap();
        assert!((back.signed_angle_about(Vec3::Z) + 0.7).abs() < 1e-12);
        assert!((Quat::new(-twist.x, -twist.y, -twist.z, -twist.w).signed_angle_about(Vec3::Z)
            - 0.7)
            .abs()
            < 1e-12);
        // Xoay đúng 180° quanh trục vuông góc: không có thành phần xoắn.
        let (swing, twist) = Quat::new(1.0, 0.0, 0.0, 0.0).swing_twist(Vec3::Z).unwrap();
        assert_eq!(twist, Quat::IDENTITY);
        assert!(close(swing.rotate(Vec3::Z), -Vec3::Z));
        assert!(q.swing_twist(Vec3::ZERO).is_none());
    }

    #[test]
    fn matrix_inverse_and_look_at() {
        let t = Transform {
            translation: Vec3::new(1.0, -2.0, 0.5),
            rotation: Quat::from_axis_angle(Vec3::new(0.3, 1.0, -0.2), 1.1).unwrap(),
            scale: 2.5,
        };
        let m = Mat4::from_transform(&t);
        let inv = m.inverse().unwrap();
        let p = Vec3::new(0.2, 0.4, -0.7);
        assert!(close(inv.mul_point(m.mul_point(p).0).0, p));
        assert!(close(inv.mul_point(p).0, t.inverse().unwrap().apply_point(p)));
        assert!(Mat4([[0.0; 4]; 4]).inverse().is_none());
        assert!(t.is_valid() && !t.is_rigid(1e-9));
        assert!(Transform::IDENTITY.is_rigid(0.0));

        // Camera nhìn −Z cục bộ về đích, +Y cục bộ là phía trên (gần +Z thế giới nhất).
        let cam = Transform::look_at(Vec3::new(0.0, -5.0, 1.0), Vec3::new(0.0, 0.0, 1.0), Vec3::Z)
            .unwrap();
        assert!(close(cam.rotation.rotate(-Vec3::Z), Vec3::Y));
        assert!(close(cam.rotation.rotate(Vec3::Y), Vec3::Z));
        assert!(close(cam.rotation.rotate(Vec3::X), Vec3::X));
        assert!(Transform::look_at(Vec3::ZERO, Vec3::ZERO, Vec3::Z).is_none());
        assert!(Transform::look_at(Vec3::ZERO, Vec3::Z, Vec3::Z).is_none());
    }
}
