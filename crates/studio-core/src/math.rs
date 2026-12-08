//! Toán thuần: easing, PRNG tất định, 2-Bone IK giải tích, chớp mắt, parabol.
use crate::schema::{Easing, V};

pub fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
pub fn lerp_v(a: V, b: V, t: f64) -> V { [lerp(a[0], b[0], t), lerp(a[1], b[1], t)] }
/// Nội suy theo cung tròn quanh gốc (vai): đầu mút đi đường cong thay vì đường thẳng xuyên qua thân.
pub fn arc_v(a: V, b: V, t: f64) -> V {
    let (ra, rb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
    if ra < 0.15 || rb < 0.15 { return lerp_v(a, b, t); }
    let (aa, ab) = (a[1].atan2(a[0]), b[1].atan2(b[0]));
    let d = (ab - aa + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let (ang, r) = (aa + d * t, lerp(ra, rb, t));
    [ang.cos() * r, ang.sin() * r]
}

/// PRNG mulberry32 — cùng seed luôn cho cùng dãy số nên render lại giống hệt.
pub struct Rng(u32);
impl Rng {
    pub fn new(seed: u32) -> Self { Self(seed) }
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
    /// Số trong [-1, 1]
    pub fn sym(&mut self) -> f64 { self.next() * 2.0 - 1.0 }
}
pub fn hash(s: &str) -> u32 { s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619)) }

pub fn ease(e: Easing, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    match e {
        Easing::Linear => t,
        Easing::EaseInOut => if t < 0.5 { 2.0 * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(2) / 2.0 },
        Easing::CubicOut => 1.0 - (1.0 - t).powi(3),
        Easing::ElasticOut => if t <= 0.0 { 0.0 } else if t >= 1.0 { 1.0 } else { 2f64.powf(-10.0 * t) * ((t * 10.0 - 0.75) * std::f64::consts::TAU / 3.0).sin() + 1.0 },
    }
}

/// 2-Bone IK giải tích (định lý cos). `bend` = ±1 chọn phía gập nên khớp không bao giờ lật ngược. Trả về (khớp giữa, đầu mút).
/// `max_flex` = góc gập tối đa của khớp (độ, 0 = duỗi thẳng): đích quá gần gốc bị đẩy ra để khớp không gập quá giới hạn sinh học.
// ponytail: kẹp cứng tại giới hạn, chưa có vùng giảm chấn mềm trước giới hạn. Thêm khi thấy khựng ở tư thế co hết cỡ.
pub fn ik2(a: V, target: V, l1: f64, l2: f64, bend: f64, max_flex: f64) -> (V, V) {
    let (dx, dy) = (target[0] - a[0], target[1] - a[1]);
    let inner = (180.0 - max_flex).to_radians(); // góc trong của khớp khi gập hết cỡ
    let near = (l1 * l1 + l2 * l2 - 2.0 * l1 * l2 * inner.cos()).sqrt();
    let d = dx.hypot(dy).clamp(near.max((l1 - l2).abs() + 1e-3), l1 + l2 - 1e-3);
    let base = dy.atan2(dx);
    let ang = base + bend * ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0).acos();
    ([a[0] + ang.cos() * l1, a[1] + ang.sin() * l1], [a[0] + base.cos() * d, a[1] + base.sin() * d])
}

/// Chớp mắt 120ms sau mỗi quãng ngẫu nhiên 2.5–5s.
pub fn is_blinking(seed: u32, t: f64) -> bool {
    let mut r = Rng::new(seed);
    let mut next = 0.0;
    loop {
        next += 2.5 + r.next() * 2.5;
        if t < next { return false; }
        if t < next + 0.12 { return true; }
    }
}

/// Biên độ 0..1 → 4 khẩu hình: 0 closed, 1 small, 2 medium, 3 wide.
pub fn mouth_shape(amp: f64) -> u8 { if amp < 0.08 { 0 } else if amp < 0.3 { 1 } else if amp < 0.6 { 2 } else { 3 } }

pub fn parabola(from: V, to: V, height: f64, u: f64) -> V { [lerp(from[0], to[0], u), lerp(from[1], to[1], u) - height * 4.0 * u * (1.0 - u)] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ik_reaches_target_keeps_bone_lengths_and_clamps() {
        let (mid, end) = ik2([0.0, 0.0], [30.0, 40.0], 30.0, 30.0, 1.0, 179.0);
        assert!((end[0] - 30.0).hypot(end[1] - 40.0) < 1e-6);
        assert!((mid[0].hypot(mid[1]) - 30.0).abs() < 1e-6 && ((end[0] - mid[0]).hypot(end[1] - mid[1]) - 30.0).abs() < 1e-6);
        let (m, e) = ik2([0.0, 0.0], [500.0, 0.0], 30.0, 30.0, 1.0, 179.0);
        assert!((e[0] - 60.0).abs() < 0.01 && m[0].is_finite());
        assert!(ik2([0.0, 0.0], [40.0, 0.0], 30.0, 30.0, 1.0, 179.0).0[1] > 0.0 && ik2([0.0, 0.0], [40.0, 0.0], 30.0, 30.0, -1.0, 179.0).0[1] < 0.0);
        // Khóa khớp: đích sát vai vẫn không gập quá 148° (góc trong ≥ 32°)
        let (m, e) = ik2([0.0, 0.0], [1.0, 0.0], 30.0, 30.0, 1.0, 148.0);
        let inner = ((m[0] * (m[0] - e[0]) + m[1] * (m[1] - e[1])) / 900.0).acos().to_degrees();
        assert!((inner - 32.0).abs() < 0.01, "{inner}");
        let mid = arc_v([1.0, 0.0], [0.0, 1.0], 0.5);
        assert!((mid[0].hypot(mid[1]) - 1.0).abs() < 1e-9);
    }
    #[test]
    fn blink_is_deterministic() {
        let a: Vec<bool> = (0..600).map(|i| is_blinking(42, i as f64 / 30.0)).collect();
        assert_eq!(a, (0..600).map(|i| is_blinking(42, i as f64 / 30.0)).collect::<Vec<_>>());
        assert!(a.iter().any(|b| *b) && !a.iter().all(|b| *b));
    }
    #[test]
    fn misc() {
        assert_eq!([0.0, 0.2, 0.5, 0.9].map(mouth_shape), [0, 1, 2, 3]);
        assert_eq!(parabola([0.0, 0.0], [10.0, 0.0], 5.0, 0.5), [5.0, -5.0]);
        for e in [Easing::Linear, Easing::EaseInOut, Easing::CubicOut, Easing::ElasticOut] { assert_eq!((ease(e, 0.0), ease(e, 1.0)), (0.0, 1.0)); }
    }
}
