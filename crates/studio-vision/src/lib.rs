//! studio-vision: xử lý ảnh tham chiếu cục bộ — trích bảng màu (K-Means), gợi ý phong cách, tách nền, nhập ảnh thành tài nguyên.
// ponytail: chưa có ort/ONNX (Pose MediaPipe, RMBG) và vtracer — cần tải model hàng chục MB. Pose/scene do Vision LLM đảm nhận (agent qua MCP nhìn ảnh);
// tách nền dùng loang màu từ viền (đủ cho ảnh nền trơn). Thêm ort khi cần tách nền ảnh chụp phức tạp hoặc bắt pose offline.
use image::{Rgba, RgbaImage};
use std::path::Path;
use studio_core::{uid, ArtStyle, ImageAsset};

fn open(path: &Path, max: u32) -> Result<RgbaImage, String> {
    Ok(image::open(path).map_err(|e| format!("Không đọc được ảnh '{}': {e}", path.display()))?.thumbnail(max, max).to_rgba8())
}

/// K-Means trên ảnh thu nhỏ 64×64 → `k` màu chủ đạo (hex), xếp theo độ phủ giảm dần. Tất định (khởi tạo theo phân vị độ sáng).
pub fn palette(img: &RgbaImage, k: usize) -> Vec<String> {
    let small = image::imageops::thumbnail(img, 64, 64);
    let mut px: Vec<[f32; 3]> = small.pixels().filter(|p| p[3] > 128).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    if px.is_empty() { return vec![]; }
    px.sort_by(|a, b| (a[0] * 0.3 + a[1] * 0.59 + a[2] * 0.11).total_cmp(&(b[0] * 0.3 + b[1] * 0.59 + b[2] * 0.11)));
    let k = k.clamp(1, 8).min(px.len());
    let mut cs: Vec<[f32; 3]> = (0..k).map(|i| px[(i * 2 + 1) * px.len() / (k * 2)]).collect();
    let mut count = vec![0usize; k];
    for _ in 0..12 {
        let mut sum = vec![[0f32; 3]; k];
        count.iter_mut().for_each(|c| *c = 0);
        for p in &px {
            let j = (0..k).min_by(|&a, &b| dist(p, &cs[a]).total_cmp(&dist(p, &cs[b]))).unwrap();
            for c in 0..3 { sum[j][c] += p[c]; }
            count[j] += 1;
        }
        for j in 0..k { if count[j] > 0 { cs[j] = sum[j].map(|v| v / count[j] as f32); } }
    }
    let mut order: Vec<usize> = (0..k).filter(|&j| count[j] > 0).collect();
    order.sort_by(|a, b| count[*b].cmp(&count[*a]));
    order.into_iter().map(|j| format!("#{:02x}{:02x}{:02x}", cs[j][0] as u8, cs[j][1] as u8, cs[j][2] as u8)).collect()
}
fn dist(a: &[f32; 3], b: &[f32; 3]) -> f32 { (0..3).map(|i| (a[i] - b[i]).powi(2)).sum() }

pub struct StyleReport { pub palette: Vec<String>, pub saturation: f32, pub brightness: f32, pub suggested: ArtStyle }
/// Mode `style`: bảng màu + gợi ý phong cách theo độ bão hòa/độ sáng.
// ponytail: gợi ý phong cách bằng ngưỡng thô; Vision LLM (agent) mới là bên mô tả nét vẽ thật sự.
pub fn analyze_style(path: &Path) -> Result<StyleReport, String> {
    let img = open(path, 512)?;
    let (mut sat, mut val, n) = (0f32, 0f32, (img.width() * img.height()).max(1) as f32);
    for p in img.pixels() { let (mx, mn) = (p[0].max(p[1]).max(p[2]) as f32, p[0].min(p[1]).min(p[2]) as f32); sat += if mx > 0.0 { (mx - mn) / mx } else { 0.0 }; val += mx / 255.0; }
    let (saturation, brightness) = (sat / n, val / n);
    let suggested = if saturation < 0.06 { if brightness > 0.6 { ArtStyle::LineArt } else if brightness < 0.4 { ArtStyle::ChalkboardSketch } else { ArtStyle::MangaScreentone } }
        else if saturation < 0.18 && brightness > 0.75 { ArtStyle::DoodleCrayon } else if saturation < 0.3 && brightness < 0.7 { ArtStyle::VintageComic } else if saturation > 0.45 { ArtStyle::ChibiBold } else { ArtStyle::AnimeCel };
    Ok(StyleReport { palette: palette(&img, 5), saturation, brightness, suggested })
}

/// Tách nền: loang từ viền ảnh qua các điểm gần màu nền (trung bình 4 góc) → trong suốt. Ảnh đã có nền trong suốt thì giữ nguyên.
/// `tolerance` = ngưỡng lệch màu (0..255, mặc định 48); `feather` = số px làm mềm mép (0 = mép cứng).
pub fn cutout(mut img: RgbaImage, tolerance: f32, feather: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 { return img; }
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].map(|(x, y)| *img.get_pixel(x, y));
    if corners.iter().any(|c| c[3] < 250) { return img; }
    let bg: [f32; 3] = [0, 1, 2].map(|i| corners.iter().map(|c| c[i] as f32).sum::<f32>() / 4.0);
    let near = |p: &Rgba<u8>| p[3] > 0 && dist(&[p[0] as f32, p[1] as f32, p[2] as f32], &bg) < tolerance * tolerance;
    let mut stack: Vec<(u32, u32)> = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)])).collect();
    while let Some((x, y)) = stack.pop() {
        if !near(img.get_pixel(x, y)) { continue; }
        img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        if x > 0 { stack.push((x - 1, y)); } if y > 0 { stack.push((x, y - 1)); } if x + 1 < w { stack.push((x + 1, y)); } if y + 1 < h { stack.push((x, y + 1)); }
    }
    // Feather: mỗi lượt hạ alpha của điểm giáp vùng trong hơn nó → mép mờ dần qua `feather` px
    let step = 255 / (feather.min(16) + 1) as u16;
    for _ in 0..feather.min(16) {
        let src = img.clone();
        for (x, y, p) in img.enumerate_pixels_mut() {
            let low = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].iter().filter(|(nx, ny)| *nx < w && *ny < h).map(|(nx, ny)| src.get_pixel(*nx, *ny)[3]).min().unwrap_or(255);
            p[3] = p[3].min((low as u16 + step).min(255) as u8);
        }
    }
    img
}

/// Nhập ảnh vào `assets/` của dự án. Đạo cụ (`prop = true`) được tách nền; trả về tài nguyên để thêm vào project.assets.
pub fn import_image(dir: &Path, src: &Path, prop: bool, name: Option<String>, tolerance: Option<f32>, feather: Option<u32>) -> Result<ImageAsset, String> {
    let img = open(src, if prop { 1024 } else { 1920 })?;
    let img = if prop { cutout(img, tolerance.unwrap_or(48.0).clamp(1.0, 255.0), feather.unwrap_or(1)) } else { img };
    let id = uid(if prop { "prop" } else { "bg" });
    let image_file = format!("assets/{}/{id}.png", if prop { "props" } else { "backgrounds" });
    let out = dir.join(&image_file);
    std::fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
    img.save(&out).map_err(|e| format!("Không lưu được ảnh: {e}"))?;
    let name = name.or_else(|| src.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "Ảnh".into());
    Ok(ImageAsset { id, name, image_file })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_finds_dominant_colors_and_cutout_clears_flat_background() {
        // Nền trắng, hình vuông đỏ ở giữa
        let mut img = RgbaImage::from_pixel(40, 40, Rgba([255, 255, 255, 255]));
        for y in 10..30 { for x in 10..30 { img.put_pixel(x, y, Rgba([220, 20, 20, 255])); } }
        let pal = palette(&img, 2);
        assert_eq!(pal.len(), 2);
        assert!(pal[0].starts_with("#f"), "{pal:?}"); // trắng phủ nhiều hơn
        assert!(pal[1].starts_with("#d") || pal[1].starts_with("#c"), "{pal:?}");
        let cut = cutout(img.clone(), 48.0, 0);
        assert_eq!((cut.get_pixel(0, 0)[3], cut.get_pixel(39, 20)[3], cut.get_pixel(20, 20)[3], cut.get_pixel(10, 20)[3]), (0, 0, 255, 255));
        let soft = cutout(img, 48.0, 2);
        assert!(soft.get_pixel(10, 20)[3] < soft.get_pixel(11, 20)[3] && soft.get_pixel(20, 20)[3] == 255, "mép phải mờ dần vào trong");
    }
}
