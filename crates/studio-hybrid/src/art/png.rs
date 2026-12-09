//! PNG của bộ tranh: dò header, giải mã RGBA 8 bit, mã hóa tất định, hộp alpha, lỗ trong suốt kín
//! và bảng màu.
//!
//! Chỉ nhận `RGBA` 8 bit (alpha thẳng, interlace được phép). Ảnh khác (RGB, bảng màu, xám, 16 bit)
//! bị từ chối bằng `PNG_NO_ALPHA` thay vì đổi ngầm: tranh của họa sĩ phải giữ đúng kênh alpha.
//! Chunk màu (`iCCP`, `gAMA`, `cHRM`, `sRGB`) bị bỏ qua và được ghi chú; ảnh luôn coi là sRGB.
use crate::issue::{codes, Issue};
use crate::model::PaletteEntry;
use std::collections::VecDeque;
use std::io::Cursor;

/// Cạnh tối đa của một PNG nhận vào.
pub const PNG_MAX_SIDE: u32 = 8192;
/// Số điểm ảnh tối đa của một PNG nhận vào.
pub const PNG_MAX_PIXELS: u64 = 33_554_432;

/// Thông tin header của một PNG đã dò.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterInfo {
    pub width: u32,
    pub height: u32,
    /// Chunk màu có mặt (bị bỏ qua), theo thứ tự cố định `iCCP, gAMA, cHRM, sRGB`.
    pub color_chunks: Vec<String>,
}

/// Ảnh RGBA 8 bit, alpha thẳng, hàng trên cùng trước.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba8 {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Rgba8 {
    /// Ảnh trong suốt hoàn toàn.
    pub fn transparent(width: u32, height: u32) -> Rgba8 {
        Rgba8 {
            width,
            height,
            data: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Alpha của điểm ảnh `(x, y)`; 0 ngoài ảnh.
    pub fn alpha(&self, x: i64, y: i64) -> u8 {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return 0;
        }
        self.data[(y as usize * self.width as usize + x as usize) * 4 + 3]
    }

    /// Bốn kênh của điểm ảnh `(x, y)` (phải nằm trong ảnh).
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, px: [u8; 4]) {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.data[i..i + 4].copy_from_slice(&px);
    }
}

/// Một vùng trong suốt kín (lỗ).
#[derive(Debug, Clone, PartialEq)]
pub struct AlphaBlob {
    /// `[x0, y0, x1, y1)`.
    pub bbox: [u32; 4],
    pub area: u32,
    /// Trọng tâm theo tọa độ liên tục (tâm điểm ảnh là `+0,5`).
    pub centroid: [f64; 2],
}

fn decode_issue(err: impl std::fmt::Display) -> Issue {
    Issue::block(codes::PNG_DECODE, format!("PNG hỏng hoặc cụt: {err}"))
}

fn limits() -> png::Limits {
    png::Limits {
        bytes: (PNG_MAX_PIXELS as usize) * 4 + 64 * 1024 * 1024,
    }
}

/// Dò header và chunk trước dữ liệu ảnh, KHÔNG giải nén điểm ảnh. Lỗi: `PNG_DECODE`,
/// `PNG_TOO_LARGE`, `PNG_NO_ALPHA`.
pub fn probe_png(bytes: &[u8]) -> Result<RasterInfo, Issue> {
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits());
    let header = decoder.read_header_info().map_err(decode_issue)?;
    let (width, height) = (header.width, header.height);
    if width > PNG_MAX_SIDE
        || height > PNG_MAX_SIDE
        || width as u64 * height as u64 > PNG_MAX_PIXELS
    {
        return Err(Issue::block(
            codes::PNG_TOO_LARGE,
            format!(
                "PNG quá lớn: cạnh tối đa {PNG_MAX_SIDE}, tối đa {PNG_MAX_PIXELS} điểm ảnh"
            ),
        )
        .evidence(format!("png={width}x{height}")));
    }
    let (color, depth) = (header.color_type, header.bit_depth);
    if color != png::ColorType::Rgba || depth != png::BitDepth::Eight {
        return Err(Issue::block(
            codes::PNG_NO_ALPHA,
            "Lớp tranh phải là PNG RGBA 8 bit có kênh alpha",
        )
        .evidence(format!("colorType={color:?} bitDepth={}", depth as u8)));
    }
    let reader = decoder.read_info().map_err(decode_issue)?;
    let info = reader.info();
    let mut color_chunks = Vec::new();
    if info.icc_profile.is_some() {
        color_chunks.push("iCCP".to_string());
    }
    if info.gama_chunk.is_some() {
        color_chunks.push("gAMA".to_string());
    }
    if info.chrm_chunk.is_some() {
        color_chunks.push("cHRM".to_string());
    }
    if info.srgb.is_some() {
        color_chunks.push("sRGB".to_string());
    }
    Ok(RasterInfo {
        width,
        height,
        color_chunks,
    })
}

/// Giải mã đầy đủ thành RGBA 8 bit (cùng các lỗi như [`probe_png`]).
pub fn decode_rgba8(bytes: &[u8]) -> Result<Rgba8, Issue> {
    probe_png(bytes)?;
    let decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits());
    let mut reader = decoder.read_info().map_err(decode_issue)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| decode_issue("kích thước bộ đệm tràn"))?;
    let mut data = vec![0; size];
    let frame = reader.next_frame(&mut data).map_err(decode_issue)?;
    reader.finish().map_err(decode_issue)?;
    if frame.color_type != png::ColorType::Rgba || frame.bit_depth != png::BitDepth::Eight {
        return Err(Issue::block(
            codes::PNG_NO_ALPHA,
            "Lớp tranh phải là PNG RGBA 8 bit có kênh alpha",
        ));
    }
    data.truncate(frame.buffer_size());
    Ok(Rgba8 {
        width: frame.width,
        height: frame.height,
        data,
    })
}

/// Mã hóa RGBA 8 bit với tham số cố định (cùng ảnh → cùng byte). `fast`: `Compression::Fast`,
/// ngược lại `Compression::Balanced`.
pub fn encode_rgba8(img: &Rgba8, fast: bool) -> Result<Vec<u8>, Issue> {
    let expected = img.width as usize * img.height as usize * 4;
    if img.data.len() != expected || img.width == 0 || img.height == 0 {
        return Err(Issue::block(
            codes::BAD_VALUE,
            "Bộ đệm RGBA không khớp kích thước ảnh",
        )
        .evidence(format!("{}x{} bytes={}", img.width, img.height, img.data.len())));
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(if fast {
            png::Compression::Fast
        } else {
            png::Compression::Balanced
        });
        let mut w = enc
            .write_header()
            .map_err(|e| Issue::block(codes::IO_ERROR, format!("Không mã hóa được PNG: {e}")))?;
        w.write_image_data(&img.data)
            .map_err(|e| Issue::block(codes::IO_ERROR, format!("Không mã hóa được PNG: {e}")))?;
        w.finish()
            .map_err(|e| Issue::block(codes::IO_ERROR, format!("Không mã hóa được PNG: {e}")))?;
    }
    Ok(out)
}

/// Mã hóa ảnh xám tất định (`Compression::Fast`): 8 bit (một byte mỗi điểm) hoặc 16 bit
/// (`sixteen`, hai byte big-endian mỗi điểm, như chuẩn PNG).
pub fn encode_gray(width: u32, height: u32, data: &[u8], sixteen: bool) -> Result<Vec<u8>, Issue> {
    let bpp = if sixteen { 2 } else { 1 };
    if width == 0 || height == 0 || data.len() != width as usize * height as usize * bpp {
        return Err(Issue::block(codes::BAD_VALUE, "Bộ đệm xám không khớp kích thước ảnh")
            .evidence(format!("{width}x{height} bytes={} bpp={bpp}", data.len())));
    }
    let err = |e: png::EncodingError| Issue::block(codes::IO_ERROR, format!("Không mã hóa được PNG: {e}"));
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(if sixteen {
            png::BitDepth::Sixteen
        } else {
            png::BitDepth::Eight
        });
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().map_err(err)?;
        w.write_image_data(data).map_err(err)?;
        w.finish().map_err(err)?;
    }
    Ok(out)
}

/// Hộp `[x0, y0, x1, y1)` của các điểm ảnh có alpha ≥ `min_alpha`; `None` nếu không có.
pub fn alpha_bbox(img: &Rgba8, min_alpha: u8) -> Option<[u32; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..img.height {
        for x in 0..img.width {
            if img.pixel(x, y)[3] >= min_alpha.max(1) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x0 != u32::MAX).then_some([x0, y0, x1, y1])
}

/// Thành phần 4-liên thông của các điểm ảnh alpha < 128 KHÔNG nối ra biên ảnh và có diện tích
/// trong `[min_area, max_area]`, theo thứ tự quét (hàng rồi cột của điểm đầu tiên).
pub fn enclosed_holes(img: &Rgba8, min_area: u32, max_area: u32) -> Vec<AlphaBlob> {
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let clear = |i: usize| img.data[i * 4 + 3] < 128;
    // 0 = chưa xét, 1 = nền nối ra biên, 2 = đã thuộc một lỗ.
    let mut mark = vec![0u8; w * h];
    let mut queue = VecDeque::new();
    let push = |i: usize, mark: &mut Vec<u8>, q: &mut VecDeque<usize>, tag: u8| {
        if mark[i] == 0 && clear(i) {
            mark[i] = tag;
            q.push_back(i);
        }
    };
    for x in 0..w {
        push(x, &mut mark, &mut queue, 1);
        push((h - 1) * w + x, &mut mark, &mut queue, 1);
    }
    for y in 0..h {
        push(y * w, &mut mark, &mut queue, 1);
        push(y * w + w - 1, &mut mark, &mut queue, 1);
    }
    let flood = |queue: &mut VecDeque<usize>, mark: &mut Vec<u8>, tag: u8, out: &mut Vec<usize>| {
        while let Some(i) = queue.pop_front() {
            out.push(i);
            let (x, y) = (i % w, i / w);
            if x > 0 {
                push(i - 1, mark, queue, tag);
            }
            if x + 1 < w {
                push(i + 1, mark, queue, tag);
            }
            if y > 0 {
                push(i - w, mark, queue, tag);
            }
            if y + 1 < h {
                push(i + w, mark, queue, tag);
            }
        }
    };
    let mut scratch = Vec::new();
    flood(&mut queue, &mut mark, 1, &mut scratch);
    let mut holes = Vec::new();
    for start in 0..w * h {
        if mark[start] != 0 || !clear(start) {
            continue;
        }
        mark[start] = 2;
        queue.push_back(start);
        let mut cells = Vec::new();
        flood(&mut queue, &mut mark, 2, &mut cells);
        let area = cells.len() as u32;
        if area < min_area || area > max_area {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        let (mut sx, mut sy) = (0.0, 0.0);
        for i in &cells {
            let (x, y) = ((i % w) as u32, (i / w) as u32);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
            sx += x as f64 + 0.5;
            sy += y as f64 + 0.5;
        }
        holes.push(AlphaBlob {
            bbox: [x0, y0, x1, y1],
            area,
            centroid: [sx / area as f64, sy / area as f64],
        });
    }
    holes
}

/// Bảng màu: lượng tử 4 bit/kênh trên các điểm ảnh alpha ≥ 128, lấy `k` ô nhiều điểm nhất (hòa
/// thì theo chỉ số ô tăng dần); màu là tâm ô `#rrggbb`, `share` là tỷ lệ số điểm.
pub fn palette(img: &Rgba8, k: usize) -> Vec<PaletteEntry> {
    let mut bins = vec![0u64; 4096];
    let mut total = 0u64;
    for px in img.data.chunks_exact(4) {
        if px[3] >= 128 {
            let bin = ((px[0] as usize >> 4) << 8) | ((px[1] as usize >> 4) << 4) | (px[2] as usize >> 4);
            bins[bin] += 1;
            total += 1;
        }
    }
    if total == 0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..4096).filter(|b| bins[*b] > 0).collect();
    order.sort_by(|a, b| bins[*b].cmp(&bins[*a]).then(a.cmp(b)));
    order
        .into_iter()
        .take(k)
        .map(|b| {
            let c = |q: usize| ((q & 0xF) << 4) | 0x8;
            PaletteEntry {
                color: format!("#{:02x}{:02x}{:02x}", c(b >> 8), c(b >> 4), c(b)),
                share: bins[b] as f64 / total as f64,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(size: u32, hole: Option<[u32; 4]>) -> Rgba8 {
        let mut img = Rgba8::transparent(size, size);
        for y in 2..size - 2 {
            for x in 2..size - 2 {
                img.set_pixel(x, y, [200, 40, 40, 255]);
            }
        }
        if let Some([x0, y0, x1, y1]) = hole {
            for y in y0..y1 {
                for x in x0..x1 {
                    img.set_pixel(x, y, [255, 255, 255, 0]);
                }
            }
        }
        img
    }

    fn encode_with(color: png::ColorType, depth: png::BitDepth, w: u32, h: u32) -> Vec<u8> {
        let samples = color.samples() * if depth == png::BitDepth::Sixteen { 2 } else { 1 };
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(color);
            enc.set_depth(depth);
            if color == png::ColorType::Indexed {
                enc.set_palette(vec![0u8, 0, 0]);
            }
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(&vec![0u8; w as usize * h as usize * samples]).unwrap();
        }
        out
    }

    #[test]
    fn png_rgba8_only() {
        let ok = encode_rgba8(&square(8, None), false).unwrap();
        let info = probe_png(&ok).unwrap();
        assert_eq!((info.width, info.height), (8, 8));
        assert!(info.color_chunks.is_empty());
        let back = decode_rgba8(&ok).unwrap();
        assert_eq!(back, square(8, None));
        for (color, depth) in [
            (png::ColorType::Rgb, png::BitDepth::Eight),
            (png::ColorType::Grayscale, png::BitDepth::Eight),
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight),
            (png::ColorType::Indexed, png::BitDepth::Eight),
            (png::ColorType::Rgba, png::BitDepth::Sixteen),
        ] {
            let bytes = encode_with(color, depth, 4, 4);
            let err = probe_png(&bytes).unwrap_err();
            assert_eq!(err.code, codes::PNG_NO_ALPHA, "{color:?} {depth:?}");
            assert!(err.evidence[0].starts_with("colorType="));
            assert_eq!(decode_rgba8(&bytes).unwrap_err().code, codes::PNG_NO_ALPHA);
        }
    }

    #[test]
    fn png_truncated_is_decode_error() {
        let ok = encode_rgba8(&square(16, None), false).unwrap();
        for cut in [8, 20, ok.len() / 2, ok.len() - 13] {
            let err = decode_rgba8(&ok[..cut]).unwrap_err();
            assert_eq!(err.code, codes::PNG_DECODE, "cắt ở {cut}");
        }
        assert_eq!(decode_rgba8(b"not a png").unwrap_err().code, codes::PNG_DECODE);
        // Header khai báo ảnh khổng lồ: bị từ chối trước khi cấp bộ nhớ.
        let big = encode_with(png::ColorType::Rgba, png::BitDepth::Eight, 1, 1);
        let mut huge = big.clone();
        huge[16..20].copy_from_slice(&9000u32.to_be_bytes());
        let crc = crc_of(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(probe_png(&huge).unwrap_err().code, codes::PNG_TOO_LARGE);
    }

    fn crc_of(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for b in bytes {
            crc ^= *b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    #[test]
    fn png_color_chunks_are_noted() {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_source_gamma(png::ScaledFloat::new(0.45455));
            enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(&[0u8; 16]).unwrap();
        }
        let info = probe_png(&out).unwrap();
        assert!(info.color_chunks.contains(&"sRGB".to_string()), "{:?}", info.color_chunks);
        assert!(info.color_chunks.contains(&"gAMA".to_string()), "{:?}", info.color_chunks);
    }

    #[test]
    fn encoding_is_deterministic_and_one_pixel_changes_the_bytes() {
        let a = encode_rgba8(&square(32, None), false).unwrap();
        assert_eq!(a, encode_rgba8(&square(32, None), false).unwrap());
        let mut img = square(32, None);
        img.set_pixel(10, 10, [200, 40, 41, 255]);
        let b = encode_rgba8(&img, false).unwrap();
        assert_ne!(crate::canon::digest_bytes(&a), crate::canon::digest_bytes(&b));
        assert_eq!(decode_rgba8(&b).unwrap(), img);
    }

    #[test]
    fn enclosed_holes_ignore_background_open_to_border() {
        let img = square(20, Some([8, 8, 11, 10]));
        let holes = enclosed_holes(&img, 1, 1000);
        assert_eq!(holes.len(), 1);
        assert_eq!(holes[0].bbox, [8, 8, 11, 10]);
        assert_eq!(holes[0].area, 6);
        assert_eq!(holes[0].centroid, [9.5, 9.0]);
        // Lỗ chạm tới viền trong suốt bên ngoài không phải lỗ kín.
        let open = square(20, Some([0, 8, 11, 10]));
        assert!(enclosed_holes(&open, 1, 1000).is_empty());
        // Giới hạn diện tích.
        assert!(enclosed_holes(&img, 7, 1000).is_empty());
        assert!(enclosed_holes(&square(20, None), 1, 1000).is_empty());
        assert_eq!(alpha_bbox(&img, 1), Some([2, 2, 18, 18]));
        assert_eq!(alpha_bbox(&Rgba8::transparent(4, 4), 1), None);
    }

    #[test]
    fn palette_is_deterministic() {
        let mut img = square(10, None);
        for x in 2..8 {
            img.set_pixel(x, 2, [16, 32, 48, 255]);
        }
        let p = palette(&img, 8);
        assert_eq!(p, palette(&img, 8));
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].color, "#c82828");
        assert_eq!(p[1].color, "#182838");
        assert!((p[0].share + p[1].share - 1.0).abs() < 1e-12);
        assert_eq!(palette(&img, 1).len(), 1);
        assert!(palette(&Rgba8::transparent(3, 3), 4).is_empty());
    }
}
