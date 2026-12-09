//! Gói thử Resolve 5 giây (M0 mục 3): kiểm thiết lập nhập DaVinci Resolve TRƯỚC khi viết exporter ở M5.
//!
//! Chạy: `cargo run --release -p studio-exporter --example resolve_testpack`
//!
//! Sinh vào `target/resolve-testpack/` (đường dẫn được in ra):
//! - `png/testpack_0001.png` … `testpack_0120.png`: RGBA 8 bit, alpha THẲNG, 1920×1080, 24 fps, nền trong suốt.
//!   Tệp số N chứa khung N−1 (khung đếm từ 0).
//! - `audio/testpack_48k_stereo.wav`: 48 kHz, stereo, 16 bit, 5 giây, MỘT tiếng chạm bắt đầu đúng mẫu 120000.
//! - `subtitles/testpack_vi.srt`, `shots.csv`, `manifest.json`, `selfcheck.json`, `checksums.sha256`, `README.txt`.
//! - Nếu có FFmpeg: `preview/*.mp4` (H.264/AAC trên nền sáng và nền tối) và `reference/*.mov` (PNG, ProRes 4444).
//!
//! Hình được ghép bằng bộ ghép riêng trong không gian alpha nhân sẵn dạng số thực rồi chia lại, nên điểm ảnh
//! biên của mảng màu phẳng giữ ĐÚNG màu của mảng (không quầng tối) — đó là điều phép tự kiểm khẳng định.
//! Mọi đầu ra tất định: không có dấu thời gian, FFmpeg chạy với `+bitexact` và một luồng.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, PathBuilder, Rect, Stroke, Transform};
use ttf_parser::Face;

const W: usize = 1920;
const H: usize = 1080;
const FPS: u32 = 24;
const FRAMES: u32 = 120;
/// Khung "chạm" (đếm từ 0) = tệp testpack_0061.png = 2,5 giây.
const TOUCH: u32 = 60;
const RATE: u32 = 48_000;
const SAMPLES_PER_FRAME: u32 = RATE / FPS;
/// Độ dài tiếng chạm (mẫu); phần còn lại của tệp là im lặng tuyệt đối.
const CLICK_LEN: u32 = 2_400;
const SENTENCE: &str = "Lan trao hộp bánh cho Minh — đặt sách xuống";
const DIACRITICS: &str = "ă â ê ô ơ ư đ Đ — ấ ầ ẩ ẫ ậ ẳ ỡ ữ ỵ ỷ";

type Rgba = [u8; 4];
const BLACK: Rgba = [0, 0, 0, 255];
const WHITE: Rgba = [255, 255, 255, 255];
const MAGENTA: Rgba = [255, 0, 255, 255];
const BOX: Rgba = [244, 162, 97, 255];
const BALL: Rgba = [230, 57, 70, 255];
const BAR: Rgba = [0, 180, 216, 255];
const STAR: Rgba = [255, 214, 10, 255];
const RED: Rgba = [230, 57, 70, 255];
/// Ô thử alpha — KHÔNG viền, để lộ lỗi nhân sẵn/thẳng ở biên.
const PATCH_A: Rgba = [255, 204, 0, 255];
const PATCH_B: Rgba = [0, 170, 255, 128];
const LIGHT_BG: [u8; 3] = [240, 240, 240];
const DARK_BG: [u8; 3] = [16, 16, 16];

// Tọa độ các mốc mà phép tự kiểm đọc lại.
const BARCODE_X: usize = 60;
const BARCODE_Y: usize = 190;
const BARCODE_CELL: usize = 40;
const BARCODE_STEP: usize = 52;
const PATCH_A_C: (usize, usize) = (160, 870);
const PATCH_A_R: f32 = 60.0;
const PATCH_B_C: (usize, usize) = (340, 870);
const RAMP_X: usize = 460;
const RAMP_Y: (usize, usize) = (810, 930);
/// Điểm luôn trong suốt ở mọi khung.
const EMPTY: (usize, usize) = (700, 480);
/// Điểm nằm trong viền đỏ của khung chạm.
const BORDER_PT: (usize, usize) = (960, 8);
const BORDER_W: f32 = 24.0;

static BVP_BOLD: &[u8] = include_bytes!("../../studio-renderer/fonts/BeVietnamPro-Bold.ttf");
static BVP_REGULAR: &[u8] = include_bytes!("../../studio-renderer/fonts/BeVietnamPro-Regular.ttf");
static BALOO: &[u8] = include_bytes!("../../studio-renderer/fonts/Baloo2.ttf");
static PATRICK: &[u8] = include_bytes!("../../studio-renderer/fonts/PatrickHand-Regular.ttf");

// ---------------------------------------------------------------------------------------------
// Bộ ghép alpha: bộ đệm nhân sẵn dạng f32, độ phủ khử răng cưa lấy từ tiny_skia::Mask
// ---------------------------------------------------------------------------------------------

struct Canvas {
    px: Vec<f32>,
    mask: Mask,
}

impl Canvas {
    fn new() -> Self {
        let mask = Mask::new(W as u32, H as u32).expect("kích thước mặt nạ không hợp lệ");
        Self { px: vec![0.0; W * H * 4], mask }
    }

    fn clear(&mut self) {
        self.px.fill(0.0);
    }

    /// Tô path bằng một màu phẳng (màu thẳng + alpha), phép "over".
    fn fill(&mut self, path: &tiny_skia::Path, c: Rgba) {
        let b = path.bounds();
        let x0 = (b.left().floor() as i64 - 1).clamp(0, W as i64) as usize;
        let y0 = (b.top().floor() as i64 - 1).clamp(0, H as i64) as usize;
        let x1 = (b.right().ceil() as i64 + 1).clamp(0, W as i64) as usize;
        let y1 = (b.bottom().ceil() as i64 + 1).clamp(0, H as i64) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mask.fill_path(path, FillRule::Winding, true, Transform::identity());
        let (col, a) = ([c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0], c[3] as f32 / 255.0);
        let m = self.mask.data_mut();
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * W + x;
                let cov = m[i];
                if cov == 0 {
                    continue;
                }
                m[i] = 0; // trả mặt nạ về rỗng cho hình sau
                let s = cov as f32 / 255.0 * a;
                let p = &mut self.px[i * 4..i * 4 + 4];
                for k in 0..3 {
                    p[k] = col[k] * s + p[k] * (1.0 - s);
                }
                p[3] = s + p[3] * (1.0 - s);
            }
        }
    }

    fn stroke(&mut self, path: &tiny_skia::Path, width: f32, c: Rgba) {
        let st = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        if let Some(outline) = path.stroke(&st, 1.0) {
            self.fill(&outline, c);
        }
    }

    /// Hình "nét đen + màu phẳng".
    fn inked(&mut self, path: &tiny_skia::Path, fill: Rgba, line: f32) {
        self.fill(path, fill);
        self.stroke(path, line, BLACK);
    }

    /// Ghi thẳng một điểm ảnh (không khử răng cưa) — dùng cho dốc alpha.
    fn put(&mut self, x: usize, y: usize, c: Rgba) {
        let a = c[3] as f32 / 255.0;
        let p = &mut self.px[(y * W + x) * 4..(y * W + x) * 4 + 4];
        for k in 0..3 {
            p[k] = c[k] as f32 / 255.0 * a;
        }
        p[3] = a;
    }

    /// Chia lại alpha → RGBA 8 bit alpha THẲNG. Điểm trong suốt hoàn toàn ghi (0,0,0,0).
    fn to_straight_rgba8(&self) -> Vec<u8> {
        let mut out = vec![0u8; W * H * 4];
        for (p, o) in self.px.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
            let a8 = (p[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            if a8 == 0 {
                continue;
            }
            for k in 0..3 {
                o[k] = (p[k] / p[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            o[3] = a8;
        }
        out
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> tiny_skia::Path {
    PathBuilder::from_rect(Rect::from_xywh(x, y, w, h).expect("hình chữ nhật không hợp lệ"))
}

fn circle(cx: f32, cy: f32, r: f32) -> tiny_skia::Path {
    PathBuilder::from_circle(cx, cy, r).expect("hình tròn không hợp lệ")
}

fn segment(a: (f32, f32), b: (f32, f32)) -> tiny_skia::Path {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.line_to(b.0, b.1);
    pb.finish().expect("đoạn thẳng không hợp lệ")
}

fn star(cx: f32, cy: f32, outer: f32, inner: f32, points: u32) -> tiny_skia::Path {
    let mut pb = PathBuilder::new();
    for i in 0..points * 2 {
        let r = if i % 2 == 0 { outer } else { inner };
        let ang = std::f32::consts::PI * i as f32 / points as f32 - std::f32::consts::FRAC_PI_2;
        let (x, y) = (cx + ang.cos() * r, cy + ang.sin() * r);
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    pb.finish().expect("hình sao không hợp lệ")
}

// ---------------------------------------------------------------------------------------------
// Chữ: glyph của font trong repo (ttf-parser), xếp theo advance như renderer (văn bản NFC)
// ---------------------------------------------------------------------------------------------

struct Fonts {
    bvp_bold: Face<'static>,
    bvp: Face<'static>,
    baloo_bold: Face<'static>,
    patrick: Face<'static>,
}

impl Fonts {
    fn load() -> Self {
        let face = |b: &'static [u8]| Face::parse(b, 0).expect("font trong repo bị hỏng");
        let mut baloo_bold = face(BALOO);
        baloo_bold.set_variation(ttf_parser::Tag::from_bytes(b"wght"), 700.0);
        Self { bvp_bold: face(BVP_BOLD), bvp: face(BVP_REGULAR), baloo_bold, patrick: face(PATRICK) }
    }
}

struct Outline {
    b: PathBuilder,
    k: f32,
    x: f32,
    y: f32,
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.b.move_to(self.x + x * self.k, self.y - y * self.k)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.b.line_to(self.x + x * self.k, self.y - y * self.k)
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.b.quad_to(self.x + x1 * self.k, self.y - y1 * self.k, self.x + x * self.k, self.y - y * self.k)
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.b.cubic_to(
            self.x + x1 * self.k,
            self.y - y1 * self.k,
            self.x + x2 * self.k,
            self.y - y2 * self.k,
            self.x + x * self.k,
            self.y - y * self.k,
        )
    }
    fn close(&mut self) {
        self.b.close()
    }
}

/// Một dòng chữ: font chính + font dự phòng cho glyph thiếu. Trả (path, bề rộng, số ký tự thiếu glyph).
struct Line<'a> {
    faces: [&'a Face<'static>; 2],
    size: f32,
}

impl Line<'_> {
    fn glyphs<'t>(&'t self, text: &'t str) -> impl Iterator<Item = Option<(&'t Face<'static>, ttf_parser::GlyphId, f32)>> + 't {
        text.chars().map(move |ch| {
            let (face, g) = self.faces.iter().find_map(|f| f.glyph_index(ch).map(|g| (*f, g)))?;
            let adv = face.glyph_hor_advance(g).unwrap_or(0) as f32 * self.size / face.units_per_em() as f32;
            Some((face, g, adv))
        })
    }

    fn width(&self, text: &str) -> f32 {
        self.glyphs(text).flatten().map(|g| g.2).sum()
    }

    fn missing(&self, text: &str) -> usize {
        self.glyphs(text).filter(|g| g.is_none()).count()
    }

    /// `x` = mép trái, `y` = đường chân chữ.
    fn path(&self, text: &str, x: f32, y: f32) -> Option<tiny_skia::Path> {
        let mut o = Outline { b: PathBuilder::new(), k: 1.0, x, y };
        for (face, g, adv) in self.glyphs(text).flatten() {
            o.k = self.size / face.units_per_em() as f32;
            face.outline_glyph(g, &mut o);
            o.x += adv;
        }
        o.b.finish()
    }
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
}

/// Chữ có viền: viền trước, ruột sau — đọc được trên cả nền sáng lẫn nền tối.
#[allow(clippy::too_many_arguments)]
fn text(cv: &mut Canvas, line: &Line, s: &str, x: f32, y: f32, align: Align, fill: Rgba, outline: Rgba, ow: f32) {
    let x = match align {
        Align::Left => x,
        Align::Center => x - line.width(s) / 2.0,
    };
    let Some(path) = line.path(s, x, y) else { return };
    cv.stroke(&path, ow, outline);
    cv.fill(&path, fill);
}

// ---------------------------------------------------------------------------------------------
// Nội dung từng khung
// ---------------------------------------------------------------------------------------------

fn timecode(frame: u32) -> String {
    format!("00:00:{:02}:{:02}", frame / FPS, frame % FPS)
}

fn ball_x(frame: u32) -> f32 {
    if frame < 48 {
        300.0
    } else if frame <= TOUCH {
        300.0 + (frame - 48) as f32 * 77.5
    } else {
        (1230.0 - (frame - TOUCH) as f32 * 31.0).max(300.0)
    }
}

fn sweep_x(frame: u32) -> f32 {
    (frame % FPS) as f32 * 80.0
}

fn draw_frame(cv: &mut Canvas, fonts: &Fonts, frame: u32) {
    cv.clear();
    let bold = |size: f32| Line { faces: [&fonts.bvp_bold, &fonts.bvp_bold], size };
    let regular = |size: f32| Line { faces: [&fonts.bvp, &fonts.bvp], size };

    // Viền đỏ CHỈ ở khung chạm; ô vuông 16 px ở bốn góc để soát cắt xén/co giãn.
    if frame == TOUCH {
        let (w, h, b) = (W as f32, H as f32, BORDER_W);
        for r in [rect(0.0, 0.0, w, b), rect(0.0, h - b, w, b), rect(0.0, 0.0, b, h), rect(w - b, 0.0, b, h)] {
            cv.fill(&r, RED);
        }
    }
    for (x, y) in [(0.0, 0.0), (W as f32 - 16.0, 0.0), (0.0, H as f32 - 16.0), (W as f32 - 16.0, H as f32 - 16.0)] {
        cv.fill(&rect(x, y, 16.0, 16.0), MAGENTA);
    }

    // Bộ đếm khung + mã nhị phân 8 bit (máy đọc lại được sau khi mã hóa video).
    let counter = format!("KHUNG {frame:03} / {:03}", FRAMES - 1);
    text(cv, &bold(72.0), &counter, 60.0, 110.0, Align::Left, WHITE, BLACK, 10.0);
    let detail = format!(
        "tệp testpack_{:04}.png · TC {} · mẫu âm {}",
        frame + 1,
        timecode(frame),
        frame * SAMPLES_PER_FRAME
    );
    text(cv, &bold(34.0), &detail, 60.0, 160.0, Align::Left, WHITE, BLACK, 7.0);
    for bit in 0..8usize {
        let (x, y) = ((BARCODE_X + bit * BARCODE_STEP) as f32, BARCODE_Y as f32);
        cv.fill(&rect(x, y, BARCODE_CELL as f32, BARCODE_CELL as f32), BLACK);
        let on = frame >> (7 - bit) & 1 == 1;
        cv.fill(&rect(x + 4.0, y + 4.0, 32.0, 32.0), if on { WHITE } else { BLACK });
        cv.stroke(&rect(x - 2.0, y - 2.0, 44.0, 44.0), 2.0, WHITE);
    }
    let note = "mã nhị phân của số khung (8 bit, trái = bit cao)";
    text(cv, &regular(26.0), note, 490.0, 220.0, Align::Left, WHITE, BLACK, 6.0);

    // Vật chuyển động nhanh: thanh quét 80 px/khung (hết bề ngang mỗi giây).
    cv.inked(&rect(sweep_x(frame), 290.0, 40.0, 130.0), BAR, 6.0);
    text(cv, &regular(26.0), "thanh quét: 80 px mỗi khung", 60.0, 455.0, Align::Left, WHITE, BLACK, 6.0);

    // Hộp + quả bóng: bóng lao tới (77,5 px/khung từ khung 48) và CHẠM mép hộp đúng khung 60.
    let hop = rect(1300.0, 520.0, 260.0, 240.0);
    cv.inked(&hop, BOX, 10.0);
    cv.stroke(&segment((1300.0, 585.0), (1560.0, 585.0)), 8.0, BLACK);
    cv.stroke(&segment((1430.0, 520.0), (1430.0, 760.0)), 8.0, BLACK);
    cv.inked(&circle(ball_x(frame), 640.0, 60.0), BALL, 10.0);
    if frame == TOUCH {
        cv.inked(&star(1295.0, 640.0, 110.0, 50.0, 10), STAR, 8.0);
        text(cv, &bold(150.0), "CHẠM", 1400.0, 262.0, Align::Center, RED, BLACK, 14.0);
    } else if frame.abs_diff(TOUCH) <= 3 {
        let label = format!("chạm {:+}", frame as i64 - TOUCH as i64);
        text(cv, &bold(60.0), &label, 1400.0, 240.0, Align::Center, WHITE, BLACK, 9.0);
    }

    // Ô thử alpha, KHÔNG viền: A đặc, B phẳng 50%, C dốc alpha (mỗi 2 px một mức).
    let label = "Ô thử alpha (không viền): A đặc · B 50% · C dốc 0–100%";
    text(cv, &regular(28.0), label, 60.0, 776.0, Align::Left, WHITE, BLACK, 6.0);
    cv.fill(&circle(PATCH_A_C.0 as f32, PATCH_A_C.1 as f32, PATCH_A_R), PATCH_A);
    cv.fill(&rect(PATCH_B_C.0 as f32 - 60.0, PATCH_B_C.1 as f32 - 60.0, 120.0, 120.0), PATCH_B);
    for y in RAMP_Y.0..RAMP_Y.1 {
        for level in 1..=255usize {
            for dx in 0..2 {
                cv.put(RAMP_X + level * 2 + dx, y, [255, 255, 255, level as u8]);
            }
        }
    }

    // Tiếng Việt có dấu bằng cả ba họ font của repo (chữ đen viền trắng) + dòng phụ đề chính (trắng viền đen).
    let fit = |line: Line<'_>, s: &str, max: f32| -> f32 { line.size * (max / line.width(s)).min(1.0) };
    let baloo = |size: f32| Line { faces: [&fonts.baloo_bold, &fonts.bvp_bold], size };
    let hand = |size: f32| Line { faces: [&fonts.patrick, &fonts.bvp], size };
    let (bx, max) = (1010.0, 870.0);
    let s1 = fit(baloo(46.0), SENTENCE, max);
    text(cv, &baloo(s1), SENTENCE, bx, 835.0, Align::Left, BLACK, WHITE, 6.0);
    let s2 = fit(hand(50.0), SENTENCE, max);
    text(cv, &hand(s2), SENTENCE, bx, 895.0, Align::Left, BLACK, WHITE, 6.0);
    let s3 = fit(regular(38.0), DIACRITICS, max);
    text(cv, &regular(s3), DIACRITICS, bx, 950.0, Align::Left, BLACK, WHITE, 6.0);
    text(cv, &bold(56.0), SENTENCE, W as f32 / 2.0, 1030.0, Align::Center, WHITE, BLACK, 10.0);
}

// ---------------------------------------------------------------------------------------------
// Ghi tệp
// ---------------------------------------------------------------------------------------------

fn png_name(frame: u32) -> String {
    format!("testpack_{:04}.png", frame + 1)
}

fn write_pngs(dir: &Path) {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(8);
    std::thread::scope(|s| {
        for worker in 0..n {
            s.spawn(move || {
                let (mut cv, fonts) = (Canvas::new(), Fonts::load());
                for frame in (0..FRAMES).filter(|f| *f as usize % n == worker) {
                    draw_frame(&mut cv, &fonts, frame);
                    let path = dir.join(png_name(frame));
                    image::save_buffer(&path, &cv.to_straight_rgba8(), W as u32, H as u32, image::ExtendedColorType::Rgba8)
                        .unwrap_or_else(|e| panic!("không ghi được {}: {e}", path.display()));
                }
            });
        }
    });
}

/// Mẫu thứ `i` của tiếng chạm (0 = mẫu đầu, biên độ lớn nhất ngay từ mẫu đầu để dễ định vị).
fn click_sample(i: u32) -> i16 {
    let t = i as f64 / RATE as f64;
    let v = 0.8 * (-(i as f64) / 240.0).exp() * (std::f64::consts::TAU * 1500.0 * t).cos();
    (v * i16::MAX as f64).round() as i16
}

fn write_wav(path: &Path) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).expect("không tạo được tệp WAV");
    let start = TOUCH * SAMPLES_PER_FRAME;
    for i in 0..FRAMES * SAMPLES_PER_FRAME {
        let v = if i >= start && i < start + CLICK_LEN { click_sample(i - start) } else { 0 };
        w.write_sample(v).expect("không ghi được mẫu âm");
        w.write_sample(v).expect("không ghi được mẫu âm");
    }
    w.finalize().expect("không đóng được tệp WAV");
}

fn srt_time(ms: u32) -> String {
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

fn srt_cues() -> Vec<(u32, u32, String)> {
    let touch_ms = TOUCH * 1000 / FPS;
    vec![
        (0, touch_ms, SENTENCE.to_string()),
        (touch_ms, 3500, format!("CHẠM — khung {TOUCH}, mẫu {}", TOUCH * SAMPLES_PER_FRAME)),
        (3500, FRAMES * 1000 / FPS, format!("Tiếng Việt: {DIACRITICS}")),
    ]
}

fn write_srt(path: &Path) {
    let mut s = String::new();
    for (i, (a, b, text)) in srt_cues().iter().enumerate() {
        s.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, srt_time(*a), srt_time(*b), text));
    }
    std::fs::write(path, s).expect("không ghi được SRT");
}

/// (shotID, in, out loại trừ, ghi chú). Điểm cắt giữa hai shot trùng khung chạm.
fn shots() -> Vec<(&'static str, u32, u32, &'static str)> {
    vec![
        ("SH010", 0, TOUCH, "Lan trao hộp bánh cho Minh — trước khi chạm"),
        ("SH020", TOUCH, FRAMES, "đặt sách xuống — từ khung chạm tới hết"),
    ]
}

fn write_csv(path: &Path) {
    let mut s = String::from(
        "shot_id,in_frame,out_frame_exclusive,frames,fps,path_pattern,start_number,first_file,last_file,handle_head,handle_tail,ghi_chu\n",
    );
    for (id, a, b, note) in shots() {
        s.push_str(&format!(
            "{id},{a},{b},{},{FPS},png/testpack_%04d.png,1,png/{},png/{},0,0,\"{note}\"\n",
            b - a,
            png_name(a),
            png_name(b - 1)
        ));
    }
    std::fs::write(path, s).expect("không ghi được CSV");
}

const README: &str = "GÓI THỬ NHẬP DAVINCI RESOLVE — 5 giây, 1920×1080, 24 fps (2D Animation Studio, mốc M0)

Mục đích: kiểm thiết lập nhập trên máy Windows đích trước khi viết exporter. Quy trình và bảng ghi kết quả:
docs/nghiem-thu/M0-resolve-testpack.md trong repo.

png/testpack_0001.png … testpack_0120.png
    PNG RGBA 8 bit, alpha THẲNG (straight), nền trong suốt. Tệp số N chứa khung N−1.
    Khung chạm = khung 60 = testpack_0061.png = 00:00:02:12 = 2,5 giây: viền đỏ + chữ CHẠM chỉ có ở khung này.
audio/testpack_48k_stereo.wav
    48 kHz, stereo, 16 bit, 240000 mẫu. Một tiếng chạm bắt đầu đúng mẫu 120000; còn lại im lặng tuyệt đối.
subtitles/testpack_vi.srt
    UTF-8 không BOM, ba câu; câu 2 bắt đầu đúng 00:00:02,500.
shots.csv
    shot_id, in_frame, out_frame_exclusive (loại trừ), frames, fps, đường dẫn, phần dư đầu/cuối.
preview/testpack_preview_light.mp4, testpack_preview_dark.mp4
    H.264/AAC để xem nhanh: chuỗi PNG ghép alpha trên nền sáng #F0F0F0 và nền tối #101010.
reference/testpack_reference_png.mov, testpack_reference_prores4444.mov
    Bản tham chiếu có alpha trong một tệp (PNG không mất dữ liệu; ProRes 4444) kèm PCM.
manifest.json, selfcheck.json, checksums.sha256
    Mô tả gói, kết quả tự kiểm khi sinh, SHA-256 từng tệp.
";

// ---------------------------------------------------------------------------------------------
// FFmpeg
// ---------------------------------------------------------------------------------------------

fn ffmpeg(bin: &Path, args: &[&str]) -> Result<(), String> {
    let out = Command::new(bin)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(args)
        .output()
        .map_err(|e| format!("không chạy được FFmpeg: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("FFmpeg báo lỗi: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

const BITEXACT: [&str; 8] =
    ["-fflags", "+bitexact", "-flags:v", "+bitexact", "-flags:a", "+bitexact", "-map_metadata", "-1"];
const BT709: [&str; 8] =
    ["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"];

fn make_preview(bin: &Path, pack: &Path, bg: [u8; 3], out: &str) -> Result<(), String> {
    let color = format!("color=c=0x{:02X}{:02X}{:02X}:s={W}x{H}:r={FPS}", bg[0], bg[1], bg[2]);
    // setparams gắn nhãn Rec.709 vào chính khung hình: FFmpeg 7+ lấy nhãn màu từ khung, nên chỉ đặt
    // -color_primaries/-color_trc ở đầu ra là chưa đủ (lần chạy đầu ra "bt709/unknown/unknown").
    let filter = "[0:v]format=rgba[bg];[bg][1:v]overlay=format=rgb:shortest=1,\
                  scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,\
                  setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709[v]";
    let (png, wav, out) = (pack.join("png/testpack_%04d.png"), pack.join("audio/testpack_48k_stereo.wav"), pack.join(out));
    let (png, wav, out, fps) = (png.to_string_lossy(), wav.to_string_lossy(), out.to_string_lossy(), FPS.to_string());
    let mut args = vec!["-f", "lavfi", "-i", &color, "-framerate", &fps, "-start_number", "1", "-i", &png, "-i", &wav];
    args.extend(["-filter_complex", filter, "-map", "[v]", "-map", "2:a", "-frames:v", "120"]);
    args.extend(["-c:v", "libx264", "-preset", "medium", "-crf", "16", "-threads", "1", "-pix_fmt", "yuv420p"]);
    args.extend(BT709);
    args.extend(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"]);
    args.extend(BITEXACT);
    args.push(&out);
    ffmpeg(bin, &args)
}

fn make_reference(bin: &Path, pack: &Path, prores: bool, out: &str) -> Result<(), String> {
    let (png, wav, out) = (pack.join("png/testpack_%04d.png"), pack.join("audio/testpack_48k_stereo.wav"), pack.join(out));
    let (png, wav, out, fps) = (png.to_string_lossy(), wav.to_string_lossy(), out.to_string_lossy(), FPS.to_string());
    let mut args = vec!["-framerate", &fps, "-start_number", "1", "-i", &png, "-i", &wav, "-map", "0:v", "-map", "1:a"];
    if prores {
        args.extend([
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuva444p10le,\
             setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709",
        ]);
        args.extend(["-c:v", "prores_ks", "-profile:v", "4444", "-alpha_bits", "16", "-vendor", "apl0", "-threads", "1"]);
        args.extend(BT709);
    } else {
        args.extend(["-c:v", "png", "-pix_fmt", "rgba", "-threads", "1"]);
    }
    args.extend(["-c:a", "pcm_s16le", "-frames:v", "120"]);
    args.extend(BITEXACT);
    args.push(&out);
    ffmpeg(bin, &args)
}

/// Giải mã video ra khung thô qua ống dẫn, gọi `each(chỉ số, dữ liệu)` cho từng khung. Trả số khung.
fn decode_video(bin: &Path, file: &Path, pix_fmt: &str, bpp: usize, mut each: impl FnMut(u32, &[u8])) -> Result<u32, String> {
    let mut child = Command::new(bin)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(file)
        .args(["-map", "0:v:0", "-f", "rawvideo", "-pix_fmt", pix_fmt, "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("không chạy được FFmpeg: {e}"))?;
    let mut stdout = child.stdout.take().expect("thiếu stdout của FFmpeg");
    let (mut buf, mut n) = (vec![0u8; W * H * bpp], 0u32);
    while stdout.read_exact(&mut buf).is_ok() {
        each(n, &buf);
        n += 1;
    }
    child.wait().map_err(|e| e.to_string())?;
    Ok(n)
}

fn decode_audio(bin: &Path, file: &Path) -> Result<Vec<i16>, String> {
    let out = Command::new(bin)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(file)
        .args(["-map", "0:a:0", "-f", "s16le", "-ac", "2", "-ar", "48000", "-"])
        .output()
        .map_err(|e| format!("không chạy được FFmpeg: {e}"))?;
    if !out.status.success() {
        return Err(format!("FFmpeg báo lỗi: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
}

/// Dòng mô tả luồng mà `ffmpeg -i` in ra (codec, fps, màu, âm thanh).
fn probe(bin: &Path, file: &Path) -> Vec<String> {
    let out = Command::new(bin).args(["-hide_banner", "-i"]).arg(file).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stderr).to_string()).unwrap_or_default();
    text.lines().map(str::trim).filter(|l| l.starts_with("Stream #") || l.starts_with("Duration:")).map(String::from).collect()
}

// ---------------------------------------------------------------------------------------------
// Tự kiểm
// ---------------------------------------------------------------------------------------------

struct Checks {
    items: Vec<Value>,
    failed: bool,
}

impl Checks {
    fn add(&mut self, name: &str, ok: bool, detail: Value) {
        self.failed |= !ok;
        self.items.push(json!({ "check": name, "status": if ok { "PASS" } else { "FAIL" }, "detail": detail }));
    }

    fn not_run(&mut self, name: &str, reason: &str) {
        self.items.push(json!({ "check": name, "status": "NOT_RUN", "detail": reason }));
    }
}

fn barcode(get: impl Fn(usize, usize) -> u8) -> u32 {
    (0..8usize).fold(0, |v, bit| {
        let on = get(BARCODE_X + bit * BARCODE_STEP + BARCODE_CELL / 2, BARCODE_Y + BARCODE_CELL / 2) > 127;
        v << 1 | on as u32
    })
}

fn over(fg: u8, a: u8, bg: u8) -> f64 {
    (fg as f64 * a as f64 + bg as f64 * (255 - a) as f64) / 255.0
}

fn luma(r: f64, g: f64, b: f64) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn check_pngs(dir: &Path, c: &mut Checks) -> Vec<Vec<u8>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("không đọc được thư mục png")
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
        .collect();
    names.sort();
    let expected: Vec<String> = (0..FRAMES).map(png_name).collect();
    c.add(
        "PNG: 120 tệp đánh số liên tục 0001–0120, không thừa không thiếu",
        names == expected,
        json!({ "found": names.len(), "first": names.first(), "last": names.last() }),
    );
    let (mut bad_format, mut bad_code, mut bad_edge, mut bad_b, mut bad_ramp, mut bad_empty, mut bad_border) =
        (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    let (mut edge_px, mut transparent_share, mut rows) = (0usize, 0.0f64, vec![]);
    for frame in 0..FRAMES {
        let img = image::ImageReader::open(dir.join(png_name(frame))).and_then(|r| r.with_guessed_format());
        let img = img.ok().and_then(|r| r.decode().ok());
        let Some(img) = img.filter(|i| i.color() == image::ColorType::Rgba8 && i.width() as usize == W && i.height() as usize == H)
        else {
            bad_format.push(frame);
            continue;
        };
        let data = img.into_rgba8().into_raw();
        let px = |x: usize, y: usize| -> [u8; 4] { data[(y * W + x) * 4..(y * W + x) * 4 + 4].try_into().unwrap() };
        if barcode(|x, y| px(x, y)[0]) != frame || px(BARCODE_X + 20, BARCODE_Y + 20)[3] != 255 {
            bad_code.push(frame);
        }
        // Ô A: mọi điểm có alpha > 0 trong khung bao của đĩa phải mang ĐÚNG màu của đĩa (alpha thẳng).
        let r = PATCH_A_R as usize + 5;
        for y in PATCH_A_C.1 - r..PATCH_A_C.1 + r {
            for x in PATCH_A_C.0 - r..PATCH_A_C.0 + r {
                let p = px(x, y);
                if p[3] > 0 && p[3] < 255 {
                    edge_px += 1;
                }
                if p[3] > 0 && p[..3] != PATCH_A[..3] {
                    bad_edge.push(frame);
                }
            }
        }
        if px(PATCH_A_C.0, PATCH_A_C.1) != PATCH_A || px(PATCH_B_C.0, PATCH_B_C.1) != PATCH_B {
            bad_b.push(frame);
        }
        if (1..=255usize).any(|l| px(RAMP_X + l * 2, PATCH_A_C.1) != [255, 255, 255, l as u8]) {
            bad_ramp.push(frame);
        }
        if px(EMPTY.0, EMPTY.1) != [0, 0, 0, 0] {
            bad_empty.push(frame);
        }
        if (px(BORDER_PT.0, BORDER_PT.1) == RED) != (frame == TOUCH) {
            bad_border.push(frame);
        }
        transparent_share += data.chunks_exact(4).filter(|p| p[3] == 0).count() as f64 / (W * H) as f64;
        // Giữ hàng đi qua tâm các ô thử để đối chiếu với video đã ghép nền.
        rows.push(data[PATCH_A_C.1 * W * 4..(PATCH_A_C.1 + 1) * W * 4].to_vec());
    }
    bad_edge.dedup();
    c.add("PNG: mọi tệp giải mã được, RGBA 8 bit, 1920×1080", bad_format.is_empty(), json!({ "badFrames": bad_format }));
    c.add("PNG: mã nhị phân trên ảnh = số khung (tệp N chứa khung N−1)", bad_code.is_empty(), json!({ "badFrames": bad_code }));
    c.add(
        "PNG: alpha THẲNG — điểm biên bán trong suốt của ô A giữ đúng màu (255,204,0), không quầng",
        bad_edge.is_empty() && edge_px > 0,
        json!({ "badFrames": bad_edge, "semiTransparentEdgePixelsChecked": edge_px }),
    );
    c.add("PNG: ô A = (255,204,0,255), ô B = (0,170,255,128) tại tâm", bad_b.is_empty(), json!({ "badFrames": bad_b }));
    c.add("PNG: dốc alpha C có đủ 255 mức, RGB luôn 255", bad_ramp.is_empty(), json!({ "badFrames": bad_ramp }));
    c.add("PNG: nền trong suốt (alpha 0) tại điểm trống", bad_empty.is_empty(), json!({ "badFrames": bad_empty }));
    c.add(
        "PNG: viền đỏ đánh dấu CHẠM chỉ có ở khung 60 (tệp 0061)",
        bad_border.is_empty(),
        json!({ "badFrames": bad_border, "meanTransparentShare": (transparent_share / FRAMES as f64 * 1000.0).round() / 1000.0 }),
    );
    rows
}

fn check_wav(path: &Path, c: &mut Checks) {
    let Ok(mut r) = hound::WavReader::open(path) else {
        c.add("WAV: đọc lại được", false, json!(null));
        return;
    };
    let spec = r.spec();
    let s: Vec<i16> = r.samples::<i16>().filter_map(Result::ok).collect();
    let frames = s.len() / 2;
    let first = s.chunks_exact(2).position(|p| p[0] != 0 || p[1] != 0);
    let last = s.chunks_exact(2).rposition(|p| p[0] != 0 || p[1] != 0);
    let peak = s.chunks_exact(2).enumerate().max_by_key(|(_, p)| p[0].unsigned_abs()).map(|(i, _)| i);
    let touch = (TOUCH * SAMPLES_PER_FRAME) as usize;
    let ok_spec = spec.sample_rate == RATE && spec.channels == 2 && spec.bits_per_sample == 16;
    c.add(
        "WAV: 48 kHz, stereo, 16 bit, đúng 240000 mẫu (5 giây)",
        ok_spec && frames == (FRAMES * SAMPLES_PER_FRAME) as usize,
        json!({ "sampleRate": spec.sample_rate, "channels": spec.channels, "bits": spec.bits_per_sample, "samples": frames }),
    );
    c.add(
        "WAV: im lặng tuyệt đối trước mẫu 120000; tiếng chạm bắt đầu ĐÚNG mẫu 120000 = khung 60 × 2000",
        first == Some(touch) && peak == Some(touch),
        json!({ "firstNonZeroSample": first, "peakSample": peak, "expected": touch }),
    );
    c.add(
        "WAV: chỉ MỘT tiếng chạm, im lặng tuyệt đối sau khi tắt",
        last.is_some_and(|l| l < touch + CLICK_LEN as usize),
        json!({ "lastNonZeroSample": last, "clickSamples": CLICK_LEN }),
    );
    c.add(
        "WAV: hai kênh giống hệt nhau",
        s.chunks_exact(2).all(|p| p[0] == p[1]),
        json!({ "peakValue": peak.map(|i| s[i * 2]) }),
    );
}

fn check_text(pack: &Path, fonts: &Fonts, c: &mut Checks) {
    for (file, must) in [
        ("subtitles/testpack_vi.srt", SENTENCE),
        ("shots.csv", "Lan trao hộp bánh cho Minh"),
        ("README.txt", "alpha THẲNG"),
    ] {
        let bytes = std::fs::read(pack.join(file)).unwrap_or_default();
        let text = String::from_utf8(bytes.clone());
        let combining = text.as_ref().map(|t| t.chars().filter(|ch| ('\u{300}'..='\u{36f}').contains(ch)).count()).unwrap_or(0);
        let ok = text.as_ref().is_ok_and(|t| t.contains(must)) && !bytes.starts_with(&[0xEF, 0xBB, 0xBF]) && combining == 0;
        c.add(
            &format!("{file}: UTF-8 hợp lệ, không BOM, dấu tiếng Việt dạng dựng sẵn (NFC), có câu mẫu"),
            ok,
            json!({ "bytes": bytes.len(), "combiningMarks": combining, "hasBom": bytes.starts_with(&[0xEF, 0xBB, 0xBF]) }),
        );
    }
    let srt = std::fs::read_to_string(pack.join("subtitles/testpack_vi.srt")).unwrap_or_default();
    let cues: Vec<&str> = srt.lines().filter(|l| l.contains(" --> ")).collect();
    c.add(
        "SRT: 3 câu; câu 2 bắt đầu đúng 00:00:02,500 (khung chạm); câu cuối kết thúc 00:00:05,000",
        cues.len() == 3 && cues[1].starts_with("00:00:02,500") && cues[2].ends_with("00:00:05,000"),
        json!({ "cues": cues }),
    );
    // Font của repo có đủ glyph cho mọi ký tự được vẽ (không rơi về ô vuông).
    let lines = [
        ("Be Vietnam Pro Bold", Line { faces: [&fonts.bvp_bold, &fonts.bvp_bold], size: 10.0 }),
        ("Be Vietnam Pro Regular", Line { faces: [&fonts.bvp, &fonts.bvp], size: 10.0 }),
        ("Baloo 2 (+dự phòng)", Line { faces: [&fonts.baloo_bold, &fonts.bvp_bold], size: 10.0 }),
        ("Patrick Hand (+dự phòng)", Line { faces: [&fonts.patrick, &fonts.bvp], size: 10.0 }),
    ];
    let missing: Vec<Value> = lines
        .iter()
        .map(|(name, l)| json!({ "font": name, "missingGlyphs": l.missing(SENTENCE) + l.missing(DIACRITICS) + l.missing("CHẠM") }))
        .collect();
    let primary = |f: &Face| SENTENCE.chars().chain(DIACRITICS.chars()).filter(|ch| f.glyph_index(*ch).is_none()).collect::<String>();
    c.add(
        "Font của repo: không ký tự nào thiếu glyph trong câu mẫu và dãy dấu",
        missing.iter().all(|m| m["missingGlyphs"] == 0),
        json!({ "fonts": missing, "fallbackUsedForBaloo": primary(&fonts.baloo_bold), "fallbackUsedForPatrickHand": primary(&fonts.patrick) }),
    );
}

/// Video xem nhanh: số khung, thứ tự khung (mã nhị phân), alpha ghép đúng trên nền, vị trí tiếng chạm.
fn check_preview(bin: &Path, file: &Path, bg: [u8; 3], rows: &[Vec<u8>], c: &mut Checks) {
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    let (mut bad_code, mut bad_border) = (vec![], vec![]);
    let (mut max_patch, mut max_edge, mut sum_edge, mut n_edge, mut out_of_range) = (0.0f64, 0.0f64, 0.0f64, 0usize, 0usize);
    let res = decode_video(bin, file, "rgb24", 3, |frame, data| {
        let px = |x: usize, y: usize| -> [u8; 3] { data[(y * W + x) * 3..(y * W + x) * 3 + 3].try_into().unwrap() };
        if barcode(|x, y| px(x, y)[0]) != frame {
            bad_code.push(frame);
        }
        let b = px(BORDER_PT.0, BORDER_PT.1);
        let is_red = b[0] > 180 && b[1] < 110 && b[2] < 120;
        if is_red != (frame == TOUCH) {
            bad_border.push(frame);
        }
        // Tâm ô A, ô B và nền trống so với giá trị ghép alpha thẳng tính tay.
        let expect = |fg: Rgba| -> [f64; 3] { [over(fg[0], fg[3], bg[0]), over(fg[1], fg[3], bg[1]), over(fg[2], fg[3], bg[2])] };
        for (pt, fg) in [(PATCH_A_C, PATCH_A), (PATCH_B_C, PATCH_B), (EMPTY, [0, 0, 0, 0])] {
            let (got, want) = (px(pt.0, pt.1), expect(fg));
            for k in 0..3 {
                max_patch = max_patch.max((got[k] as f64 - want[k]).abs());
            }
        }
        // Hàng qua tâm các ô thử: độ chói so với ghép alpha thẳng từ chính PNG nguồn; không vọt khỏi [nền, màu].
        if let Some(row) = rows.get(frame as usize) {
            for x in 60..1000usize {
                let (s, got) = (&row[x * 4..x * 4 + 4], px(x, PATCH_A_C.1));
                let want = luma(over(s[0], s[3], bg[0]), over(s[1], s[3], bg[1]), over(s[2], s[3], bg[2]));
                let e = (luma(got[0] as f64, got[1] as f64, got[2] as f64) - want).abs();
                max_edge = max_edge.max(e);
                sum_edge += e;
                n_edge += 1;
                for k in 0..3 {
                    let (lo, hi) = (bg[k].min(s[k]) as f64 - 12.0, bg[k].max(s[k]) as f64 + 12.0);
                    if s[3] > 0 && ((got[k] as f64) < lo || got[k] as f64 > hi) {
                        out_of_range += 1;
                    }
                }
            }
        }
    });
    let frames = res.unwrap_or(0);
    c.add(&format!("{name}: giải mã lại đủ 120 khung"), frames == FRAMES, json!({ "frames": frames }));
    c.add(
        &format!("{name}: mã nhị phân từng khung khớp thứ tự (không rơi/lặp khung); viền đỏ chỉ ở khung 60"),
        bad_code.is_empty() && bad_border.is_empty() && frames == FRAMES,
        json!({ "badBarcodeFrames": bad_code, "badBorderFrames": bad_border }),
    );
    let mean_edge = if n_edge == 0 { f64::NAN } else { sum_edge / n_edge as f64 };
    c.add(
        &format!("{name}: alpha ghép đúng trên nền ({},{},{}) — tâm ô A/B/nền lệch ≤ 6 mức; hàng ô thử không quầng", bg[0], bg[1], bg[2]),
        max_patch <= 6.0 && mean_edge <= 2.0 && out_of_range == 0,
        json!({ "maxPatchErrorLevels": (max_patch * 100.0).round() / 100.0,
            "rowLumaErrorMean": (mean_edge * 1000.0).round() / 1000.0,
            "rowLumaErrorMax": (max_edge * 100.0).round() / 100.0,
            "pixelsOutsideBgToColorRange": out_of_range, "rowPixelsCompared": n_edge }),
    );
    match decode_audio(bin, file) {
        Ok(s) => {
            let touch = (TOUCH * SAMPLES_PER_FRAME) as i64;
            let onset = s.chunks_exact(2).position(|p| p[0].unsigned_abs() > 3277).map(|i| i as i64);
            let peak = s.chunks_exact(2).enumerate().max_by_key(|(_, p)| p[0].unsigned_abs()).map(|(i, _)| i as i64);
            let pre = s.chunks_exact(2).take((touch - 2048).max(0) as usize).map(|p| p[0].unsigned_abs()).max().unwrap_or(0);
            c.add(
                &format!("{name}: tiếng chạm sau AAC nằm trong ±1 khung AAC (1024 mẫu) quanh mẫu 120000; phần đầu im lặng"),
                onset.is_some_and(|o| (o - touch).abs() <= 1024) && pre < 64,
                json!({ "onsetSample_gt10pctFS": onset, "peakSample": peak, "expected": touch,
                    "onsetOffsetSamples": onset.map(|o| o - touch), "decodedSamples": s.len() / 2,
                    "maxAbsBeforeTouchMinus2048": pre }),
            );
        }
        Err(e) => c.add(&format!("{name}: giải mã âm thanh"), false, json!(e)),
    }
    let info = probe(bin, file);
    let joined = info.join(" | ");
    c.add(
        &format!("{name}: H.264 yuv420p gắn nhãn Rec.709 đủ ba trường (ma trận/primaries/trc), 24 fps + AAC 48 kHz stereo"),
        ["h264", "yuv420p(tv, bt709, progressive)", "24 fps", "aac", "48000 Hz", "stereo"]
            .iter()
            .all(|k| joined.contains(k)),
        json!(info),
    );
}

fn check_reference(bin: &Path, pack: &Path, file: &Path, lossless: bool, c: &mut Checks) {
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    let (mut diff_frames, mut max_diff, mut max_alpha_diff) = (vec![], 0u8, 0u8);
    let res = decode_video(bin, file, "rgba", 4, |frame, data| {
        let src = image::open(pack.join("png").join(png_name(frame))).map(|i| i.into_rgba8().into_raw()).unwrap_or_default();
        if src.len() != data.len() {
            diff_frames.push(frame);
            return;
        }
        if lossless {
            if src != data {
                diff_frames.push(frame);
            }
            return;
        }
        // ProRes: so alpha ở mọi điểm, so màu ở điểm đặc (alpha 255) theo lưới thưa.
        for (i, (a, b)) in src.chunks_exact(4).zip(data.chunks_exact(4)).enumerate() {
            max_alpha_diff = max_alpha_diff.max(a[3].abs_diff(b[3]));
            if a[3] == 255 && i % 97 == 0 {
                for k in 0..3 {
                    max_diff = max_diff.max(a[k].abs_diff(b[k]));
                }
            }
        }
    });
    let frames = res.unwrap_or(0);
    let info = probe(bin, file);
    if lossless {
        c.add(
            &format!("{name}: 120 khung, RGBA giải mã lại GIỐNG HỆT chuỗi PNG (không mất dữ liệu, alpha thẳng)"),
            frames == FRAMES && diff_frames.is_empty(),
            json!({ "frames": frames, "differingFrames": diff_frames, "streams": info }),
        );
    } else {
        let tagged = info.iter().any(|l| l.contains("(tv, bt709, progressive)"));
        c.add(
            &format!(
                "{name}: 120 khung, alpha lệch ≤ 2 mức, màu vùng đặc lệch ≤ 24 mức so với PNG, gắn nhãn Rec.709"
            ),
            frames == FRAMES && diff_frames.is_empty() && max_alpha_diff <= 2 && max_diff <= 24 && tagged,
            json!({ "frames": frames, "maxAlphaDiff": max_alpha_diff, "maxOpaqueColorDiff": max_diff, "streams": info }),
        );
    }
    match decode_audio(bin, file) {
        Ok(s) => {
            let touch = (TOUCH * SAMPLES_PER_FRAME) as usize;
            let first = s.chunks_exact(2).position(|p| p[0] != 0 || p[1] != 0);
            c.add(
                &format!("{name}: PCM giữ đúng tiếng chạm tại mẫu 120000, đủ 240000 mẫu"),
                first == Some(touch) && s.len() / 2 == (FRAMES * SAMPLES_PER_FRAME) as usize,
                json!({ "firstNonZeroSample": first, "samples": s.len() / 2 }),
            );
        }
        Err(e) => c.add(&format!("{name}: giải mã âm thanh"), false, json!(e)),
    }
}

// ---------------------------------------------------------------------------------------------
// Manifest + checksum
// ---------------------------------------------------------------------------------------------

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn list_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).expect("không đọc được thư mục gói").filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            list_files(root, &p, out);
        } else {
            out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

fn file_entries(pack: &Path, skip: &[&str]) -> Vec<(String, u64, String)> {
    let mut names = vec![];
    list_files(pack, pack, &mut names);
    names.sort();
    names
        .into_iter()
        .filter(|n| !skip.contains(&n.as_str()))
        .map(|n| {
            let bytes = std::fs::read(pack.join(&n)).unwrap_or_else(|e| panic!("không đọc được {n}: {e}"));
            (n, bytes.len() as u64, sha256_hex(&bytes))
        })
        .collect()
}

fn write_json(path: &Path, v: &Value) {
    let mut s = serde_json::to_string_pretty(v).expect("JSON không tuần tự hóa được");
    s.push('\n');
    std::fs::write(path, s).unwrap_or_else(|e| panic!("không ghi được {}: {e}", path.display()));
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pack = root.join("target/resolve-testpack");
    // Dựng lại từ thư mục sạch để gói không lẫn tệp của lần chạy trước.
    if pack.exists() {
        std::fs::remove_dir_all(&pack).expect("không xóa được gói cũ");
    }
    for d in ["png", "audio", "subtitles"] {
        std::fs::create_dir_all(pack.join(d)).expect("không tạo được thư mục gói");
    }
    let pack = pack.canonicalize().expect("đường dẫn gói không hợp lệ");

    eprintln!("Vẽ {FRAMES} khung PNG RGBA alpha thẳng…");
    write_pngs(&pack.join("png"));
    write_wav(&pack.join("audio/testpack_48k_stereo.wav"));
    write_srt(&pack.join("subtitles/testpack_vi.srt"));
    write_csv(&pack.join("shots.csv"));
    std::fs::write(pack.join("README.txt"), README).expect("không ghi được README");

    let mut c = Checks { items: vec![], failed: false };
    let fonts = Fonts::load();
    let rows = check_pngs(&pack.join("png"), &mut c);
    check_wav(&pack.join("audio/testpack_48k_stereo.wav"), &mut c);
    check_text(&pack, &fonts, &mut c);

    let bin = studio_exporter::find_ffmpeg(&root.join("target/ffmpeg"));
    let mut ffmpeg_version = Value::Null;
    match &bin {
        Some(bin) => {
            let v = Command::new(bin).arg("-version").output().map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string());
            ffmpeg_version = json!(v.unwrap_or_default());
            for d in ["preview", "reference"] {
                std::fs::create_dir_all(pack.join(d)).expect("không tạo được thư mục gói");
            }
            eprintln!("FFmpeg: MP4 xem nhanh (nền sáng, nền tối) + MOV tham chiếu…");
            let jobs: [(&str, Box<dyn Fn() -> Result<(), String> + '_>); 4] = [
                ("preview/testpack_preview_light.mp4", Box::new(|| make_preview(bin, &pack, LIGHT_BG, "preview/testpack_preview_light.mp4"))),
                ("preview/testpack_preview_dark.mp4", Box::new(|| make_preview(bin, &pack, DARK_BG, "preview/testpack_preview_dark.mp4"))),
                ("reference/testpack_reference_png.mov", Box::new(|| make_reference(bin, &pack, false, "reference/testpack_reference_png.mov"))),
                ("reference/testpack_reference_prores4444.mov", Box::new(|| make_reference(bin, &pack, true, "reference/testpack_reference_prores4444.mov"))),
            ];
            for (file, job) in jobs {
                if let Err(e) = job() {
                    c.add(&format!("{file}: FFmpeg tạo tệp"), false, json!(e));
                }
            }
            eprintln!("Tự kiểm bằng cách giải mã lại…");
            for (file, bg) in [("preview/testpack_preview_light.mp4", LIGHT_BG), ("preview/testpack_preview_dark.mp4", DARK_BG)] {
                if pack.join(file).exists() {
                    check_preview(bin, &pack.join(file), bg, &rows, &mut c);
                }
            }
            for (file, lossless) in [("reference/testpack_reference_png.mov", true), ("reference/testpack_reference_prores4444.mov", false)] {
                if pack.join(file).exists() {
                    check_reference(bin, &pack, &pack.join(file), lossless, &mut c);
                }
            }
        }
        None => {
            c.not_run("MP4 xem nhanh nền sáng/nền tối", "không tìm thấy FFmpeg (PATH hoặc target/ffmpeg)");
            c.not_run("MOV tham chiếu", "không tìm thấy FFmpeg (PATH hoặc target/ffmpeg)");
        }
    }
    c.not_run(
        "Nhập DaVinci Resolve Free trên Windows",
        "phải làm tay trên máy đích — xem docs/nghiem-thu/M0-resolve-testpack.md",
    );

    let count = |s: &str| c.items.iter().filter(|i| i["status"] == s).count();
    let selfcheck = json!({
        "pack": "resolve-testpack", "ffmpeg": ffmpeg_version,
        "summary": { "PASS": count("PASS"), "FAIL": count("FAIL"), "NOT_RUN": count("NOT_RUN") },
        "checks": c.items,
    });
    write_json(&pack.join("selfcheck.json"), &selfcheck);

    let expect = |fg: Rgba, bg: [u8; 3]| -> Vec<f64> { (0..3).map(|k| (over(fg[k], fg[3], bg[k]) * 10.0).round() / 10.0).collect() };
    let files = file_entries(&pack, &["manifest.json", "checksums.sha256"]);
    let manifest = json!({
        "pack": "resolve-testpack",
        "packVersion": 1,
        "generator": format!("studio-exporter {} — examples/resolve_testpack.rs", env!("CARGO_PKG_VERSION")),
        "video": {
            "width": W, "height": H, "fps": FPS, "frames": FRAMES, "durationSeconds": FRAMES / FPS,
            "pixelFormat": "PNG RGBA 8 bit",
            "alpha": "straight (thẳng, chưa nhân sẵn)",
            "color": "giá trị sRGB/Rec.709, dải đầy đủ 0–255; PNG không gắn chunk màu",
            "pathPattern": "png/testpack_%04d.png", "startNumber": 1,
            "numbering": "tệp số N chứa khung N−1 (khung đếm từ 0)",
        },
        "touch": {
            "frame": TOUCH, "file": format!("png/{}", png_name(TOUCH)), "timecode": timecode(TOUCH),
            "seconds": TOUCH as f64 / FPS as f64, "audioSample": TOUCH * SAMPLES_PER_FRAME,
            "marker": "viền đỏ 24 px + chữ CHẠM + sao va chạm, chỉ ở khung này; nhãn 'chạm ±1..3' ở 3 khung trước/sau",
        },
        "audio": {
            "file": "audio/testpack_48k_stereo.wav", "sampleRate": RATE, "channels": 2, "bitsPerSample": 16,
            "samples": FRAMES * SAMPLES_PER_FRAME, "samplesPerFrame": SAMPLES_PER_FRAME,
            "click": { "startSample": TOUCH * SAMPLES_PER_FRAME, "lengthSamples": CLICK_LEN,
                "shape": "0,8·e^(−n/240)·cos(2π·1500·n/48000), đỉnh ở mẫu đầu" },
        },
        "subtitles": { "file": "subtitles/testpack_vi.srt", "encoding": "UTF-8 không BOM, xuống dòng LF",
            "cues": srt_cues().iter().map(|(a, b, t)| json!({ "startMs": a, "endMs": b, "text": t })).collect::<Vec<_>>() },
        "shots": { "file": "shots.csv",
            "rows": shots().iter().map(|(id, a, b, note)| json!({ "shotId": id, "inFrame": a, "outFrameExclusive": b,
                "fps": FPS, "handleHead": 0, "handleTail": 0, "note": note })).collect::<Vec<_>>() },
        "text": { "sentence": SENTENCE, "diacritics": DIACRITICS,
            "fonts": ["BeVietnamPro-Bold.ttf", "BeVietnamPro-Regular.ttf", "Baloo2.ttf (wght 700)", "PatrickHand-Regular.ttf"] },
        "probes": {
            "frameBarcode": { "x": BARCODE_X, "y": BARCODE_Y, "cell": BARCODE_CELL, "step": BARCODE_STEP, "bits": 8, "order": "trái = bit cao; trắng = 1" },
            "cornerSquares": "ô 16×16 màu (255,0,255) ở đúng bốn góc ảnh",
            "sweepBar": "x = 80 × (khung mod 24), rộng 40 px",
            "ball": "đứng ở x=300 tới khung 47; 77,5 px/khung từ khung 48; mép bóng chạm mép hộp ở khung 60",
            "patchA": { "center": [PATCH_A_C.0, PATCH_A_C.1], "rgba": PATCH_A,
                "onLight": expect(PATCH_A, LIGHT_BG), "onDark": expect(PATCH_A, DARK_BG) },
            "patchB": { "center": [PATCH_B_C.0, PATCH_B_C.1], "rgba": PATCH_B,
                "onLight": expect(PATCH_B, LIGHT_BG), "onDark": expect(PATCH_B, DARK_BG) },
            "rampC": { "x0": RAMP_X, "y": [RAMP_Y.0, RAMP_Y.1], "rule": "alpha = (x − 460) / 2, RGB = 255" },
            "alwaysTransparent": [EMPTY.0, EMPTY.1],
            "previewBackgrounds": { "light": LIGHT_BG, "dark": DARK_BG },
        },
        "ffmpeg": selfcheck["ffmpeg"],
        "selfCheckSummary": selfcheck["summary"],
        "files": files.iter().map(|(n, b, h)| json!({ "path": n, "bytes": b, "sha256": h })).collect::<Vec<_>>(),
    });
    write_json(&pack.join("manifest.json"), &manifest);
    let sums: String = file_entries(&pack, &["checksums.sha256"]).iter().map(|(n, _, h)| format!("{h}  {n}\n")).collect();
    std::fs::write(pack.join("checksums.sha256"), sums).expect("không ghi được checksums");

    for i in &c.items {
        println!("[{}] {}", i["status"].as_str().unwrap_or("?"), i["check"].as_str().unwrap_or("?"));
    }
    println!("Tự kiểm: {}", selfcheck["summary"]);
    println!("Gói thử Resolve: {}", pack.display());
    if c.failed {
        std::process::exit(1);
    }
}
