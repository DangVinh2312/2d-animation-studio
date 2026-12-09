//! Tô đa giác có khử răng cưa vào ảnh RGBA 8 bit, thuần Rust và tất định.
//!
//! Chỉ dùng để raster hóa tranh thử sinh bằng mã (`fixture::art`) thành PNG nguồn — đường nhập
//! sau đó đọc PNG như mọi bộ tranh khác. Độ phủ của mỗi điểm ảnh tính trên 4 dòng quét con, phần
//! ngang tính chính xác theo khoảng (luật khác-không). Renderer v5 không bị đụng tới.
use super::png::Rgba8;

/// Số dòng quét con mỗi hàng điểm ảnh.
pub const SUBSCANLINES: usize = 4;

fn coverage(width: u32, height: u32, polygon: &[[f64; 2]]) -> (usize, usize, Vec<f64>) {
    let n = polygon.len();
    if n < 3 || width == 0 || height == 0 {
        return (0, 0, Vec::new());
    }
    let ymin = polygon.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let ymax = polygon.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    if !(ymin.is_finite() && ymax.is_finite()) {
        return (0, 0, Vec::new());
    }
    let y0 = (ymin.floor().max(0.0)) as usize;
    let y1 = (ymax.ceil().min(height as f64)).max(0.0) as usize;
    if y0 >= y1 {
        return (0, 0, Vec::new());
    }
    let w = width as usize;
    let mut cov = vec![0.0f64; (y1 - y0) * w];
    let mut xs: Vec<(f64, i32)> = Vec::new();
    for row in y0..y1 {
        let acc = &mut cov[(row - y0) * w..(row - y0 + 1) * w];
        for k in 0..SUBSCANLINES {
            let sy = row as f64 + (k as f64 + 0.5) / SUBSCANLINES as f64;
            xs.clear();
            for i in 0..n {
                let a = polygon[i];
                let b = polygon[(i + 1) % n];
                if (a[1] <= sy && b[1] > sy) || (b[1] <= sy && a[1] > sy) {
                    let t = (sy - a[1]) / (b[1] - a[1]);
                    let x = a[0] + t * (b[0] - a[0]);
                    xs.push((x, if b[1] > a[1] { 1 } else { -1 }));
                }
            }
            xs.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.cmp(&q.1)));
            // Các khoảng có winding khác 0 nằm trong đa giác.
            let mut wind = 0;
            let mut open: Option<f64> = None;
            for (x, d) in &xs {
                let before = wind;
                wind += d;
                if before == 0 && wind != 0 {
                    open = Some(*x);
                } else if before != 0 && wind == 0 {
                    if let Some(xa) = open.take() {
                        add_span(acc, xa, *x, 1.0 / SUBSCANLINES as f64);
                    }
                }
            }
        }
    }
    (y0, y1, cov)
}

fn add_span(acc: &mut [f64], xa: f64, xb: f64, weight: f64) {
    let w = acc.len() as f64;
    let (xa, xb) = (xa.max(0.0), xb.min(w));
    if xb <= xa {
        return;
    }
    let ia = xa.floor() as usize;
    let ib = xb.floor() as usize;
    if ia == ib {
        acc[ia] += (xb - xa) * weight;
        return;
    }
    acc[ia] += ((ia + 1) as f64 - xa) * weight;
    for px in acc.iter_mut().take(ib).skip(ia + 1) {
        *px += weight;
    }
    if ib < acc.len() {
        acc[ib] += (xb - ib as f64) * weight;
    }
}

/// Tô đa giác màu `rgb` (alpha thẳng) theo phép "over" lên `img`.
pub fn fill_polygon(img: &mut Rgba8, polygon: &[[f64; 2]], rgb: [u8; 3]) {
    let (y0, y1, cov) = coverage(img.width, img.height, polygon);
    let w = img.width as usize;
    for row in y0..y1 {
        for x in 0..w {
            let c = cov[(row - y0) * w + x].clamp(0.0, 1.0);
            let a = (c * 255.0).round() / 255.0;
            if a <= 0.0 {
                continue;
            }
            let d = img.pixel(x as u32, row as u32);
            let da = d[3] as f64 / 255.0;
            let oa = a + da * (1.0 - a);
            let mut out = [0u8; 4];
            for k in 0..3 {
                let v = (rgb[k] as f64 * a + d[k] as f64 * da * (1.0 - a)) / oa;
                out[k] = v.round().clamp(0.0, 255.0) as u8;
            }
            out[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
            img.set_pixel(x as u32, row as u32, out);
        }
    }
}

/// Xóa (làm trong suốt) phần ảnh nằm trong đa giác theo độ phủ. Điểm ảnh trong suốt hoàn toàn
/// được đặt RGB = 0 để tranh không mang màu rác dưới alpha 0.
pub fn clear_polygon(img: &mut Rgba8, polygon: &[[f64; 2]]) {
    let (y0, y1, cov) = coverage(img.width, img.height, polygon);
    let w = img.width as usize;
    for row in y0..y1 {
        for x in 0..w {
            let c = cov[(row - y0) * w + x].clamp(0.0, 1.0);
            if c <= 0.0 {
                continue;
            }
            let mut d = img.pixel(x as u32, row as u32);
            let a = (d[3] as f64 * (1.0 - c)).round().clamp(0.0, 255.0) as u8;
            d[3] = a;
            if a == 0 {
                d = [0, 0, 0, 0];
            }
            img.set_pixel(x as u32, row as u32, d);
        }
    }
}

/// Đọc màu `#rrggbb`.
pub fn parse_hex(color: &str) -> Option<[u8; 3]> {
    if !crate::model::is_hex_color(color) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&color[i..i + 2], 16).ok();
    Some([v(1)?, v(3)?, v(5)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filled_square_has_exact_coverage_and_soft_edges() {
        let mut img = Rgba8::transparent(10, 10);
        fill_polygon(&mut img, &[[2.0, 2.0], [8.0, 2.0], [8.0, 8.0], [2.0, 8.0]], [10, 20, 30]);
        assert_eq!(img.pixel(5, 5), [10, 20, 30, 255]);
        assert_eq!(img.pixel(1, 5)[3], 0);
        assert_eq!(img.pixel(8, 5)[3], 0);
        let mut half = Rgba8::transparent(10, 10);
        fill_polygon(&mut half, &[[2.5, 2.0], [8.0, 2.0], [8.0, 8.0], [2.5, 8.0]], [10, 20, 30]);
        assert_eq!(half.pixel(2, 5)[3], 128);
        // Hai hướng vòng cho cùng kết quả (luật khác-không).
        let mut rev = Rgba8::transparent(10, 10);
        fill_polygon(&mut rev, &[[2.5, 8.0], [8.0, 8.0], [8.0, 2.0], [2.5, 2.0]], [10, 20, 30]);
        assert_eq!(rev, half);
        clear_polygon(&mut half, &[[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]]);
        assert_eq!(half.pixel(4, 4), [0, 0, 0, 0]);
        assert_eq!(half.pixel(6, 6)[3], 255);
        assert_eq!(parse_hex("#1c1c1c"), Some([28, 28, 28]));
        assert_eq!(parse_hex("1c1c1c"), None);
    }
}
