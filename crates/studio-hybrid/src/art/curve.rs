//! Hình học nét 2D: đoạn Bézier bậc ba của một `Stroke`, lấy mẫu theo độ dài cung và đo tại đầu nét.
//!
//! Đoạn `i` đi từ điểm `i` tới điểm `i + 1` với tay nắm `c1 = handleOut(i)` (thiếu thì là chính điểm)
//! và `c2 = handleIn(i + 1)`. Nét kín có thêm đoạn từ điểm cuối về điểm đầu (thẳng: tay nắm của đoạn
//! đóng không biểu diễn được trong SVG tập con).
use crate::model::Stroke;

pub type P2 = [f64; 2];

pub fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

pub fn scale(a: P2, k: f64) -> P2 {
    [a[0] * k, a[1] * k]
}

pub fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn len(a: P2) -> f64 {
    a[0].hypot(a[1])
}

pub fn dist(a: P2, b: P2) -> f64 {
    len(sub(a, b))
}

/// Góc (độ, `[0, 180]`) giữa hai vector; 0 nếu một vector suy biến.
pub fn angle_deg(a: P2, b: P2) -> f64 {
    let (la, lb) = (len(a), len(b));
    if la < 1e-12 || lb < 1e-12 {
        return 0.0;
    }
    cross(a, b).atan2(dot(a, b)).abs().to_degrees()
}

/// Một đoạn Bézier bậc ba và bề rộng ở hai đầu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub p0: P2,
    pub c1: P2,
    pub c2: P2,
    pub p1: P2,
    pub w0: f64,
    pub w1: f64,
}

impl Segment {
    pub fn at(&self, t: f64) -> P2 {
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        [
            a * self.p0[0] + b * self.c1[0] + c * self.c2[0] + d * self.p1[0],
            a * self.p0[1] + b * self.c1[1] + c * self.c2[1] + d * self.p1[1],
        ]
    }

    /// Độ dài xấp xỉ bằng đa giác điều khiển (cận trên, đủ để chọn số mẫu).
    pub fn hull_length(&self) -> f64 {
        dist(self.p0, self.c1) + dist(self.c1, self.c2) + dist(self.c2, self.p1)
    }
}

/// Các đoạn của nét theo thứ tự.
pub fn segments(s: &Stroke) -> Vec<Segment> {
    let n = s.points.len();
    let mut out = Vec::new();
    let count = if s.closed && n > 2 { n } else { n.saturating_sub(1) };
    for i in 0..count {
        let a = &s.points[i];
        let b = &s.points[(i + 1) % n];
        let closing = i + 1 == n;
        let (c1, c2) = if closing {
            (a.position, b.position)
        } else {
            (
                a.handle_out.unwrap_or(a.position),
                b.handle_in.unwrap_or(b.position),
            )
        };
        out.push(Segment {
            p0: a.position,
            c1,
            c2,
            p1: b.position,
            w0: a.width,
            w1: b.width,
        });
    }
    out
}

/// Mẫu của nét: vị trí và bề rộng nội suy tuyến tính theo tham số đoạn.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeSamples {
    pub points: Vec<P2>,
    pub widths: Vec<f64>,
}

/// Lấy mẫu nét với bước không quá `step` (pixel canvas), kẹp 4…256 mẫu mỗi đoạn. Điểm đầu của mỗi
/// đoạn có mặt đúng một lần; nét kín không lặp điểm đầu ở cuối.
pub fn sample_stroke(s: &Stroke, step: f64) -> StrokeSamples {
    let step = if step > 1e-6 { step } else { 1.0 };
    let segs = segments(s);
    let mut points = Vec::new();
    let mut widths = Vec::new();
    if segs.is_empty() {
        if let Some(p) = s.points.first() {
            points.push(p.position);
            widths.push(p.width);
        }
        return StrokeSamples { points, widths };
    }
    for (i, seg) in segs.iter().enumerate() {
        let n = ((seg.hull_length() / step).ceil() as usize).clamp(4, 256);
        let last = i + 1 == segs.len() && !s.closed;
        let end = if last { n } else { n - 1 };
        for k in 0..=end {
            let t = k as f64 / n as f64;
            points.push(seg.at(t));
            widths.push(seg.w0 + (seg.w1 - seg.w0) * t);
        }
    }
    StrokeSamples { points, widths }
}

/// Đầu nét: vị trí, bề rộng và tiếp tuyến hướng RA NGOÀI nét (rời khỏi nét tại đầu đó).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokeTip {
    pub position: P2,
    pub width: f64,
    pub outward: P2,
}

/// Đầu `start` hoặc `end` của một nét hở (nét kín không có đầu: `None`). Tiếp tuyến lấy từ tay nắm
/// nếu khác điểm, nếu không thì từ điểm kề.
pub fn stroke_tip(s: &Stroke, at_end: bool) -> Option<StrokeTip> {
    let n = s.points.len();
    if n < 2 || s.closed {
        return None;
    }
    let segs = segments(s);
    let (pos, width, toward) = if at_end {
        let seg = segs.last()?;
        let toward = [seg.c2, seg.c1, seg.p0]
            .into_iter()
            .find(|c| dist(*c, seg.p1) > 1e-9)?;
        (seg.p1, seg.w1, sub(seg.p1, toward))
    } else {
        let seg = segs.first()?;
        let toward = [seg.c1, seg.c2, seg.p1]
            .into_iter()
            .find(|c| dist(*c, seg.p0) > 1e-9)?;
        (seg.p0, seg.w0, sub(seg.p0, toward))
    };
    let l = len(toward);
    Some(StrokeTip {
        position: pos,
        width,
        outward: scale(toward, 1.0 / l),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{StrokePoint, StrokeRole};

    fn pt(x: f64, y: f64) -> StrokePoint {
        StrokePoint {
            position: [x, y],
            width: 2.0,
            handle_in: None,
            handle_out: None,
        }
    }

    fn stroke(points: Vec<StrokePoint>, closed: bool) -> Stroke {
        Stroke {
            id: "s".into(),
            layer: "l".into(),
            role: StrokeRole::Outer,
            points,
            closed,
            open_ends: vec![],
            corners: vec![],
            anchors: vec![],
            class: None,
        }
    }

    #[test]
    fn samples_cover_both_ends_and_tips_point_outward() {
        let s = stroke(vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)], false);
        let m = sample_stroke(&s, 1.0);
        assert_eq!(m.points.first(), Some(&[0.0, 0.0]));
        assert_eq!(m.points.last(), Some(&[10.0, 10.0]));
        assert_eq!(m.points.len(), 21);
        let a = stroke_tip(&s, false).unwrap();
        assert_eq!(a.outward, [-1.0, 0.0]);
        let b = stroke_tip(&s, true).unwrap();
        assert_eq!(b.outward, [0.0, 1.0]);
        let closed = stroke(vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)], true);
        assert!(stroke_tip(&closed, true).is_none());
        assert_eq!(segments(&closed).len(), 3);
        assert_eq!(angle_deg([1.0, 0.0], [0.0, 1.0]), 90.0);
    }
}
