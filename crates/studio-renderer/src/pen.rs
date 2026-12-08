//! Style Pipeline 3 tầng: Brush Geometry (biên dạng nét bút) → Fill & Shading (tô, bóng, loang, lưới) → Post-Process (vân giấy, lệch bản in, pixel).
//! Mọi hình đi qua `Pen`, nên đổi phong cách = đổi `Look`. Chế độ sketch (Animatic) bỏ qua toàn bộ, chỉ còn nét đen trắng.
use crate::canvas::*;
use std::f64::consts::PI;
use studio_core::{math::Rng, ArtStyle, Brush, LimbMode, StyleConfig, V};
use tiny_skia::{BlendMode, Color, Path, Pixmap};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fill { Flat, /** pastel tô chệch biên */ Pastel, /** chỉ nét trên giấy */ Line, Chalk, Water, Gouache, Cutout, /** rối bóng */ Mono, Riso, Engrave, /** manga: trắng / đen / lưới chấm */ Screen }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shade { None, Cel(u8), Dots, /** mảng bóng mực đặc */ Spot }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone { Full, Bright, Sepia, Muted, Folk, Sumi, Riso, Warm, Soft }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Post { None, Film, Cmyk, Pixel }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Eyes { Oval, Dot, Pie }

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub brush: Brush, pub ink: &'static str, pub ol: f64, pub selout: bool, pub fill: Fill, pub shade: Shade, pub tone: Tone, pub post: Post,
    pub grain: f64, pub vignette: f64, pub boil: f64, pub rim: bool, pub paper: &'static str, pub eyes: Eyes, pub blush: bool, pub hose: bool, pub squash: f64,
    /// Chữ tiêu đề màu tối (phong cách nền giấy sáng)
    pub dark_text: bool,
    /// Mảng tối đổ bằng mực thay vì màu gốc (animatic thuần đen trắng)
    pub mono: bool,
    /// Nét tay kiểu FlipaClip: bề dày gần đều, mép rung nhẹ, tô trước rồi đi nét đè lên
    pub hand: bool,
}
/// Cỡ ô pixel của phong cách 8-bit (đơn vị sân khấu)
pub const PIXEL: f64 = 5.0;
/// Màu nền của chế độ đêm hồi tưởng (night_halo_bokeh)
pub const NIGHT: &str = "#0d0d0f";

/// 22 preset phong cách + tinh chỉnh của người dùng (Global 2D Beautifier).
pub fn look(style: ArtStyle, cfg: &StyleConfig) -> Look {
    use ArtStyle::*;
    use Brush::*;
    let b = Look { brush: CleanMonoline, ink: "#1c1c1c", ol: 4.0, selout: false, fill: Fill::Flat, shade: Shade::Cel(1), tone: Tone::Full, post: Post::None, grain: 0.0, vignette: 0.0, boil: 0.0, rim: false, paper: "#fffdf7", eyes: Eyes::Oval, blush: false, hose: false, squash: 1.0, dark_text: false, mono: false, hand: false };
    let mut l = match style {
        FlatCartoon => Look { ol: 2.5, selout: true, tone: Tone::Bright, ..b },
        ChibiBold => Look { shade: Shade::Cel(2), blush: true, ..b },
        SlapstickInk => Look { brush: TaperedInk, ol: 4.5, squash: 2.2, shade: Shade::None, ..b },
        AnimeCel => Look { brush: TaperedInk, ink: "#22223b", ol: 3.0, shade: Shade::Cel(2), rim: true, ..b },
        RubberHose => Look { ol: 4.5, hose: true, eyes: Eyes::Pie, tone: Tone::Sepia, post: Post::Film, grain: 0.5, vignette: 0.5, shade: Shade::None, paper: "#e9dcc0", ..b },
        StorytimeMinimal => Look { ol: 3.5, eyes: Eyes::Dot, tone: Tone::Soft, shade: Shade::None, blush: true, dark_text: true, ..b },
        LineArt => Look { brush: TaperedInk, ol: 3.5, fill: Fill::Line, shade: Shade::None, paper: "#fbf6ea", dark_text: true, ..b },
        // Animatic Storytime: mực than trên giấy trắng ngà, chỉ đổ kín mảng tối (tóc), nét rung nhẹ ~6 FPS
        AnimaticInk => Look { brush: TaperedInk, ink: "#181818", ol: 5.4, hand: true, fill: Fill::Line, shade: Shade::None, eyes: Eyes::Dot, paper: "#faf9f6", boil: 0.45, grain: 0.12, dark_text: true, mono: true, ..b },
        DoodleCrayon => Look { brush: CrayonPencil, ink: "#333333", ol: 3.2, fill: Fill::Pastel, shade: Shade::None, eyes: Eyes::Dot, blush: true, boil: 1.0, grain: 0.3, dark_text: true, ..b },
        WhiteboardSketch => Look { brush: MarkerChalk, ink: "#1d2a44", fill: Fill::Line, shade: Shade::None, eyes: Eyes::Dot, paper: "#ffffff", dark_text: true, ..b },
        ChalkboardSketch => Look { brush: MarkerChalk, ink: "#f4f1e8", fill: Fill::Chalk, shade: Shade::None, eyes: Eyes::Dot, paper: "#2e4a3e", boil: 0.6, grain: 0.35, ..b },
        MangaScreentone => Look { brush: TaperedInk, ink: "#111111", ol: 3.0, fill: Fill::Screen, shade: Shade::Dots, paper: "#fbfaf5", dark_text: true, ..b },
        WatercolorWash => Look { brush: CrayonPencil, ink: "#5a4a42", ol: 2.4, fill: Fill::Water, shade: Shade::None, tone: Tone::Soft, grain: 0.5, eyes: Eyes::Dot, blush: true, paper: "#fbf5e9", dark_text: true, ..b },
        GouacheStorybook => Look { brush: LinelessSoft, fill: Fill::Gouache, tone: Tone::Warm, grain: 0.4, blush: true, ..b },
        InkWashSumie => Look { brush: CalligraphyBrush, ink: "#1a1a1a", fill: Fill::Water, tone: Tone::Sumi, shade: Shade::None, grain: 0.45, paper: "#efe6d0", dark_text: true, ..b },
        PaperCutout => Look { brush: LinelessSoft, fill: Fill::Cutout, shade: Shade::None, grain: 0.6, ..b },
        Silhouette => Look { brush: LinelessSoft, fill: Fill::Mono, shade: Shade::None, vignette: 0.35, ..b },
        WoodcutFolk => Look { brush: WoodcutChisel, ink: "#2a1f1a", ol: 4.5, tone: Tone::Folk, shade: Shade::None, grain: 0.5, paper: "#f3e7c9", dark_text: true, ..b },
        VintageComic => Look { brush: TaperedInk, ink: "#16130f", tone: Tone::Muted, shade: Shade::Spot, post: Post::Cmyk, grain: 0.45, paper: "#efe4c8", ..b },
        HalftonePrint => Look { brush: TaperedInk, ol: 3.5, shade: Shade::Dots, grain: 0.15, ..b },
        RisographPrint => Look { brush: LinelessSoft, fill: Fill::Riso, tone: Tone::Riso, shade: Shade::None, grain: 0.6, paper: "#f7f1e3", dark_text: true, ..b },
        EngravingCopper => Look { brush: EngravingHatch, ink: "#2b2118", ol: 2.6, fill: Fill::Engrave, shade: Shade::None, grain: 0.3, paper: "#f1e6cc", dark_text: true, ..b },
        PixelSprite => Look { brush: PixelBresenham, ol: PIXEL, post: Post::Pixel, ..b },
    };
    if let Some(v) = cfg.brush { l.brush = v; }
    if let Some(v) = cfg.sel_out { l.selout = v; }
    if let Some(v) = cfg.grain { l.grain = v; }
    if let Some(v) = cfg.boil { l.boil = v; }
    if let Some(v) = cfg.limb_mode { l.hose = v == LimbMode::RubberHose; }
    if l.post != Post::Pixel { l.ol *= cfg.line_weight; }
    l
}

const FOLK: &[&str] = &["#c8102e", "#e3a72f", "#2f4b7c", "#7b4a2b", "#5b8c5a", "#2a1f1a", "#f3e7c9", "#e79aa5", "#faf3df", "#8fb8c9", "#d8b47a", "#a9c79a"];
const RISO: &[&str] = &["#ff5c8a", "#2a6fdb", "#ffd23f", "#3a2f8f", "#ff8a3d", "#3fae6a", "#f7f1e3", "#ffc2d4", "#a9c7f5"];
fn nearest(c: Color, pal: &[&str]) -> Color {
    let d = |p: &Color| (p.red() - c.red()).powi(2) * 0.3 + (p.green() - c.green()).powi(2) * 0.59 + (p.blue() - c.blue()).powi(2) * 0.11;
    let mut best = color(pal[0]);
    for p in pal.iter().map(|p| color(p)) { if d(&p) < d(&best) { best = p; } }
    Color::from_rgba(best.red(), best.green(), best.blue(), c.alpha()).unwrap()
}
/// Chuyển màu gốc sang bảng màu của phong cách.
pub fn tone(c: Color, t: Tone) -> Color {
    let g = luma(c);
    let rgb = |r: f32, gr: f32, b: f32| Color::from_rgba(r.clamp(0.0, 1.0), gr.clamp(0.0, 1.0), b.clamp(0.0, 1.0), c.alpha()).unwrap();
    let sat = |k: f32| rgb(g + (c.red() - g) * k, g + (c.green() - g) * k, g + (c.blue() - g) * k);
    match t {
        Tone::Full => c,
        Tone::Bright => { let s = sat(1.18); mix(s, Color::WHITE, 0.06) }
        Tone::Sepia => rgb(g * 0.95 + 0.07, g * 0.86 + 0.05, g * 0.68 + 0.03),
        Tone::Muted => { let s = sat(0.72); rgb(s.red() * 0.98 + 0.02, s.green() * 0.94 + 0.02, s.blue() * 0.82 + 0.02) }
        Tone::Warm => { let s = sat(0.88); rgb(s.red() * 0.97 + 0.03, s.green() * 0.94 + 0.02, s.blue() * 0.86) }
        Tone::Soft => mix(sat(0.9), Color::WHITE, 0.22),
        Tone::Folk => nearest(c, FOLK),
        Tone::Riso => nearest(c, RISO),
        // Thủy mặc: sắc độ mực loang trên giấy dó, màu đỏ giữ làm điểm nhấn son
        Tone::Sumi => if c.red() > 0.55 && c.red() > c.green() * 1.7 && c.red() > c.blue() * 1.7 { rgb(0.70, 0.15, 0.12) } else { let k = g.powf(0.8); rgb(0.1 + 0.84 * k, 0.1 + 0.80 * k, 0.1 + 0.72 * k) },
    }
}

#[derive(Clone, Copy)]
pub enum S { Ink, None, C(&'static str) }
#[derive(Clone, Copy)]
pub struct O { pub stroke: S, pub w: Option<f64>, pub shade: bool, pub flat: bool }
/// Mặc định: viền mực, độ dày theo phong cách (nét bao). Truyền `.w()` cho nét bên trong / nếp gấp (mảnh hơn → phân cấp độ dày).
pub const D: O = O { stroke: S::Ink, w: None, shade: false, flat: false };
/// Mảng nền lớn không viền
pub const F: O = D.ns().flat();
impl O {
    pub const fn w(self, w: f64) -> O { O { w: Some(w), ..self } }
    pub const fn shade(self) -> O { O { shade: true, ..self } }
    pub const fn flat(self) -> O { O { flat: true, ..self } }
    pub const fn ns(self) -> O { O { stroke: S::None, ..self } }
    pub const fn st(self, c: &'static str) -> O { O { stroke: S::C(c), ..self } }
}

pub struct Pen<'a> {
    pub cv: &'a mut Canvas,
    pub look: Look,
    pub sketch: bool,
    pub ink: &'static str,
    pub ol: f64,
    /// Độ uốn đang áp cho mọi hình (Bendable Props)
    pub bend: f64,
    /// Nét tay không run (dùng cho viền của mảng tô đen: nét phải ôm khít mảng, không hở khe trắng khi cận cảnh)
    steady: bool,
    /// Hướng ánh sáng toàn cảnh trên màn hình (vectơ đơn vị, chỉ theo chiều tia sáng)
    pub light: V,
    /// Màu nét tạm thời thay cho mực (đồ họa explainer)
    pub tint: Option<Color>,
    /// Lớp nền ban đêm: mọi mảng chìm vào màu đêm, nét thành chì xám (nhân vật vẽ ở lớp riêng, không dim)
    pub dim: bool,
    /// Tỉ lệ khung xuất / khung dự án — để nét tay giữ bề dày gần đều trên màn hình dù nhân vật phóng to (cận cảnh)
    pub base: f64,
    lw: f64,
    boil: u32,
}
impl<'a> Pen<'a> {
    /// time: giây — nét rung (Boil) đổi seed mỗi ~5 frame; phong cách không rung giữ seed cố định.
    pub fn new(cv: &'a mut Canvas, style: ArtStyle, cfg: &StyleConfig, sketch: bool, time: f64) -> Self {
        let look = look(style, cfg);
        let (ink, ol) = if sketch { ("#2a2a2a", 2.5) } else { (look.ink, look.ol) };
        cv.aa = sketch || look.post != Post::Pixel;
        let a = cfg.light_angle.to_radians();
        let base = cv.ts.sx as f64;
        Self { cv, look, sketch, ink, ol, bend: 0.0, steady: false, light: [a.cos(), a.sin()], tint: None, dim: false, base, lw: cfg.line_weight, boil: if look.boil > 0.0 && !sketch { (time * 6.0).floor() as u32 + 1 } else { 0 } }
    }
    /// Màu chữ đặt trên nền của phong cách: giữ màu yêu cầu, trừ khi chìm vào nền thì đổi sang màu mực.
    pub fn text_color(&self, c: &str) -> Color {
        if self.sketch { return color(self.ink); }
        let t = tone(color(c), self.look.tone);
        if (luma(t) - luma(color(self.look.paper))).abs() < 0.25 && matches!(self.look.fill, Fill::Chalk | Fill::Line | Fill::Screen | Fill::Engrave) { color(self.ink) } else { t }
    }
    pub fn dots(&self) -> bool { self.look.eyes == Eyes::Dot && !self.sketch }
    /// Seed theo kích thước hình (không theo thứ tự vẽ) nên nét không nhấp nháy khi hình khác xuất hiện/biến mất.
    fn rng(&self, path: &Path) -> Rng { let b = path.bounds(); Rng::new((b.width() as u32).wrapping_mul(31).wrapping_add((b.height() as u32).wrapping_mul(17)).wrapping_add(path.len() as u32) ^ self.boil.wrapping_mul(7919)) }
    fn jitter(&self) -> f64 { if self.boil > 0 { self.look.boil } else { 1.0 } }

    /// Mảng tự phát sáng (ô cửa sổ, bóng đèn): giữ nguyên màu ở lớp nền đêm.
    pub fn lit(&mut self, path: Option<Path>, c: &str) {
        let c = if self.look.mono { "#ffffff" } else { c };
        if self.dim && !self.sketch { if let Some(p) = &path { self.cv.fill(p, color(c)); } } else { self.shape(path, Some(c), D.flat().w(4.0)); }
    }
    /// fill=None: chỉ nét. shade: nhận bóng theo phong cách. flat: mảng nền lớn.
    pub fn shape(&mut self, path: Option<Path>, fill: Option<&str>, o: O) {
        let Some(mut path) = path else { return };
        if self.bend != 0.0 { match warp(&path, self.bend) { Some(p) => path = p, None => return } }
        let raw = fill.map(color);
        let w = o.w.map(|w| w * self.lw).unwrap_or(self.ol);
        if self.sketch {
            if o.flat {
                if let Some(c) = raw { let g = luma(c); self.cv.fill(&path, pastel(Color::from_rgba(g, g, g, c.alpha()).unwrap(), 0.82)); }
                if !matches!(o.stroke, S::None) { self.cv.stroke(&path, color("#9a9a9a"), 1.5); }
                return;
            }
            let opaque = raw.is_some_and(|c| c.alpha() > 0.95);
            if opaque && !matches!(o.stroke, S::None) { self.cv.stroke(&path, color(self.ink), w.min(2.5) * 2.0); }
            if let Some(c) = raw { self.cv.fill(&path, if luma(c) < 0.35 && c.alpha() > 0.9 { color(self.ink) } else { Color::from_rgba(1.0, 1.0, 1.0, c.alpha()).unwrap() }); }
            if !opaque && !matches!(o.stroke, S::None) { self.cv.stroke(&path, color(self.ink), w.min(2.5)); }
            return;
        }
        let l = self.look;
        let (mut ink, mut paper) = (color(self.ink), color(l.paper));
        let mut fc = raw.map(|c| tone(c, l.tone));
        let night = color(NIGHT);
        if self.dim { paper = night; ink = color("#85858f"); fc = fc.map(|c| with_alpha(mix(night, Color::from_rgba(c.red(), c.green(), c.blue(), 1.0).unwrap(), 0.12), c.alpha())); }
        let opaque = fc.is_some_and(|c| c.alpha() > 0.95);
        let mut stroke = match o.stroke {
            S::None => None,
            S::Ink if self.tint.is_some() => self.tint.map(|c| tone(c, l.tone)),
            S::Ink => if l.brush == Brush::LinelessSoft && opaque { None } else { Some(match fc { Some(c) if l.selout && opaque => darker(c, 0.5), _ => ink }) },
            S::C(c) => Some(if self.dim { mix(night, tone(color(c), l.tone), 0.45) } else { tone(color(c), l.tone) }),
        };
        match l.fill {
            Fill::Mono => stroke = stroke.filter(|_| fc.is_none()).map(|_| color("#101014")),
            // Phấn: nét mang màu của mảng (pha trắng), không tô mảng
            Fill::Chalk => stroke = stroke.map(|s| match (o.stroke, fc) { (S::Ink, Some(c)) if luma(c) > 0.25 => pastel(c, 0.45), (S::Ink, _) => ink, _ => pastel(s, 0.3) }),
            _ => {}
        }
        let mut r = self.rng(&path);
        // Lượt 1 (Silhouette Pass): viền rộng gấp đôi, lượt tô sau đè mất nửa trong → mọi nét cắt bên trong hình biến mất
        if let (Some(c), true) = (stroke, opaque && !l.hand) { self.ink_stroke(&path, c, w * 2.0, &mut r); }
        // Lượt 2 (Fill & Shading Pass)
        if let Some(c) = fc {
            let g = luma(c);
            match l.fill {
                _ if !opaque => self.cv.fill(&path, c),
                Fill::Flat => self.cv.fill(&path, c),
                Fill::Pastel => if o.flat { self.cv.fill(&path, pastel(c, 0.5)) } else {
                    self.cv.fill(&path, paper);
                    let j = self.jitter();
                    if let Some(p) = shift(&path, [r.sym() * 2.5 * j, 2.0 + r.sym() * 1.5 * j]) { self.cv.fill_blend(&p, pastel(c, 0.3), BlendMode::Multiply); }
                },
                Fill::Line => self.cv.fill(&path, if o.flat { mix(paper, c, 0.14) } else if g < 0.3 { if l.mono { color(self.ink) } else { c } } else { paper }),
                Fill::Chalk => self.cv.fill(&path, if o.flat { mix(paper, c, 0.1) } else { paper }),
                Fill::Water => if o.flat { self.cv.fill(&path, mix(paper, c, 0.55)) } else {
                    self.cv.fill(&path, paper);
                    if let Some(p) = rough(&path, 2.2 * self.jitter(), &mut r) { self.cv.fill_blend(&p, with_alpha(mix(paper, c, 0.85), 0.9), BlendMode::Multiply); }
                    // Watercolor bloom: sắc tố đọng đậm ở mép
                    if let Some(edge) = outline(&path, 10.0) { self.cv.fill_in(&path, None, Some(&edge), with_alpha(darker(c, 0.3), 0.4)); }
                },
                Fill::Gouache => match rough(&path, if o.flat { 3.0 } else { 1.4 }, &mut r) { Some(p) => self.cv.fill(&p, c), None => self.cv.fill(&path, c) },
                Fill::Cutout => {
                    if path.bounds().width() < 1900.0 { for (d, a) in [(11.0, 0.10), (6.0, 0.2)] { let off = self.cv.local_dir(self.light, d); if let Some(p) = shift(&path, off) { self.cv.fill(&p, Color::from_rgba(0.0, 0.0, 0.0, a).unwrap()); } } }
                    self.cv.fill(&path, c);
                    if !o.flat { let off = self.cv.local_dir(self.light, 2.2); self.cv.shade(&path, Color::from_rgba(1.0, 1.0, 1.0, 0.4).unwrap(), off); }
                }
                Fill::Mono => self.cv.fill(&path, if o.flat { let k = g.powf(1.4); mix(mix(color("#2b1b4d"), color("#ff7e5f"), k), color("#ffd27a"), (k * 1.4 - 0.5).clamp(0.0, 1.0)) } else { color("#101014") }),
                Fill::Riso => {
                    self.cv.fill(&path, paper);
                    let k = (c.red() * 7.0 + c.blue() * 3.0) as f64; // mỗi màu mực lệch bản một hướng riêng
                    if let Some(p) = shift(&path, [k.sin() * 3.0, k.cos() * 3.0]) { self.cv.fill_blend(&p, with_alpha(c, 0.92), BlendMode::Multiply); }
                }
                Fill::Engrave => { self.cv.fill(&path, paper); self.hatch(&path, ink, g as f64, o.flat); }
                Fill::Screen => {
                    let dark = if o.flat { 0.18 } else { 0.3 };
                    self.cv.fill(&path, if g < dark { ink } else { paper });
                    if g >= dark && g < 0.74 { if let Some(dots) = dot_grid(&path, if o.flat { 13.0 } else { 9.0 }, (0.74 - g as f64) / 0.44) { self.cv.fill_in(&path, None, Some(&dots), ink); } }
                }
            }
            if o.shade && opaque {
                let back = |pen: &Self, d: f64| { let v = pen.cv.local_dir(pen.light, d); [-v[0], -v[1]] };
                match l.shade {
                    Shade::None => {}
                    Shade::Cel(n) => {
                        let sh = color(if l.rim { "rgba(25,25,70,0.26)" } else { "rgba(0,0,30,0.13)" });
                        if n > 1 { let off = back(self, 15.0); self.cv.shade(&path, with_alpha(sh, 0.55), off); }
                        let off = back(self, 7.0); self.cv.shade(&path, sh, off);
                        // Rim Light: viền sáng ngược phía bóng
                        if l.rim { let off = self.cv.local_dir(self.light, 4.0); self.cv.shade(&path, Color::from_rgba(1.0, 1.0, 1.0, 0.5).unwrap(), off); }
                    }
                    Shade::Spot => { let off = back(self, 9.0); self.cv.shade(&path, ink, off); }
                    Shade::Dots => { let off = back(self, 12.0); if let Some(dots) = dot_grid(&path, 8.0, 0.75) { self.cv.fill_in(&path, Some(off), Some(&dots), if l.fill == Fill::Screen { ink } else { darker(c, 0.45) }); } }
                }
            }
        }
        if let (Some(c), true) = (stroke, !opaque || l.hand) { self.steady = l.hand && opaque && fc.is_some_and(|c| luma(c) < 0.3); self.ink_stroke(&path, c, w, &mut r); self.steady = false; }
    }

    /// Nét khắc bản đồng: đường song song 45°, càng tối càng dày nét, đủ tối thì đan chéo (cross-hatching).
    fn hatch(&mut self, path: &Path, ink: Color, luma: f64, flat: bool) {
        if luma > 0.93 { return; }
        let b = path.bounds();
        let (x0, y0, bw, bh) = (b.left() as f64, b.top() as f64, b.width() as f64, b.height() as f64);
        let gap = (4.5 + 15.0 * luma) * if flat { 2.2 } else { 1.0 };
        let mut pb = Pb::new();
        let mut k = 0.0;
        while k < bw + bh { pb = pb.m(x0 + k, y0).l(x0 + k - bh, y0 + bh); if luma < 0.42 { pb = pb.m(x0 + k - bh, y0).l(x0 + k, y0 + bh); } k += gap; }
        if let Some(lines) = pb.end().and_then(|l| outline(&l, if flat { 1.0 } else { 1.3 })) { self.cv.fill_in(path, None, Some(&lines), with_alpha(ink, if flat { 0.45 } else { 0.9 })); }
    }

    /// Tầng Brush Geometry: vẽ một đường nét bằng nét bút đang chọn.
    fn ink_stroke(&mut self, path: &Path, c: Color, w: f64, r: &mut Rng) {
        let hw = w / 2.0;
        let j = self.jitter();
        if self.look.hand {
            // Nét tay: mỗi đường lệch khỏi quỹ đạo theo sóng tần số thấp (đổi pha theo nhịp boil), bề dày thở ±18%, đầu nét bo tròn
            // Bút cỡ cố định như FlipaClip: vẽ cận cảnh (hình phóng to) thì nét chỉ dày lên chút ít chứ không phình theo tỉ lệ
            let ts = self.cv.ts;
            let local = ((ts.sx * ts.sy - ts.kx * ts.ky).abs() as f64).sqrt() / self.base.max(1e-6);
            let hw = hw * (local / 1.5).max(1e-3).powf(-0.8).clamp(0.3, 2.4);
            let mut caps = Pb::new();
            for (pts, closed) in flatten(path, 5.0) {
                if pts.len() < 2 { continue; }
                let (p1, p2, p3, amp) = (r.next() * 6.28, r.next() * 6.28, r.next() * 6.28, if self.steady { 0.0 } else { (0.5 + 0.5 * j) * (1.1 + w * 0.3) });
                let mut s = 0.0;
                let n = pts.len();
                let moved: Vec<V> = (0..n).map(|i| {
                    let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
                    if i > 0 { s += (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]); }
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let d = dx.hypot(dy).max(1e-6);
                    let fade = if closed { 1.0 } else { ((i.min(n - 1 - i)) as f64 / 3.0).min(1.0) }; // giữ nguyên hai đầu mút để nét vẫn chạm nhau
                    let k = amp * fade * ((s / 46.0 + p1).sin() + 0.5 * (s / 17.0 + p2).sin());
                    [pts[i][0] - dy / d * k, pts[i][1] + dx / d * k]
                }).collect();
                if !closed { for e in [moved[0], moved[n - 1]] { caps = caps.ell(e[0], e[1], hw * 0.8, hw * 0.8); } }
                let total = s.max(1.0);
                self.ribbon(vec![(moved, closed)], c, |u, _, closed| hw * (0.9 + 0.24 * (u * total / 60.0 + p3).sin()) * if closed { 1.0 } else { 0.8 + 0.2 * (PI * u).sin().powf(0.5) });
            }
            if let Some(p) = caps.end() { self.cv.fill(&p, c); }
            return;
        }
        match self.look.brush {
            Brush::CleanMonoline | Brush::LinelessSoft | Brush::PixelBresenham => self.cv.stroke(path, c, w),
            Brush::EngravingHatch => self.cv.stroke(path, c, w * 0.75),
            // Áp lực bút: nét mở vuốt nhọn hai đầu; nét kín dày dần ở phía khuất sáng
            Brush::TaperedInk => { let la = self.cv.local_dir(self.light, 1.0); let la = la[1].atan2(la[0]); let hand = self.look.hand; self.ribbon(flatten(path, 6.0), c, |u, th, closed| hw * if hand { // cọ vẽ tay: đầu nét tù, lực tay lên xuống chậm dọc nét (không vuốt nhọn kiểu bút sắt)
                (if closed { 0.8 + 0.3 * (th - la).sin().powi(2) } else { 0.5 + 0.62 * (PI * u).sin().powf(0.45) }) * (1.0 + 0.17 * (u * 23.0 + th * 2.3).sin() + 0.08 * (u * 61.0).sin())
            } else if closed { 0.62 + 0.55 * (th - la).sin().powi(2) } else { 0.14 + 1.05 * (PI * u).sin().powf(0.7) }) }
            // Bút lông: đậm lúc hạ bút, thanh dần; đuôi nét kéo nhanh để lộ khe trắng (dry-brush)
            Brush::CalligraphyBrush => {
                let lines = flatten(path, 6.0);
                for (pts, closed) in &lines {
                    if *closed || pts.len() < 12 { continue; }
                    let tail = pts[pts.len() * 2 / 3..].to_vec();
                    for k in [-0.55, 0.0, 0.55] { self.ribbon_off(vec![(tail.clone(), false)], c, |u, _, _| hw * 0.2 * (1.0 - u).powf(0.5), k * hw * 0.9); }
                }
                self.ribbon(lines.into_iter().map(|(pts, closed)| if closed || pts.len() < 12 { (pts, closed) } else { let n = pts.len() * 2 / 3 + 1; (pts[..n].to_vec(), false) }).collect(), c, |u, th, closed| hw * if closed { 0.3 + 1.15 * (th - 0.6).sin().abs() } else { 0.25 + 1.3 * (1.0 - u).powf(0.6) * (0.4 + (PI * u.min(0.25) * 2.0).sin()) });
            }
            Brush::CrayonPencil => for pass in 0..3 { if let Some(p) = rough(path, (0.9 + pass as f64 * 0.5) * j, r) { self.cv.stroke(&p, with_alpha(c, 0.62), w * 0.5); } },
            Brush::MarkerChalk => if self.look.fill == Fill::Chalk {
                for pass in 0..2 { if let Some(p) = rough(path, (0.8 + pass as f64 * 0.7) * j, r) { self.cv.stroke(&p, with_alpha(c, 0.72), w * 0.62); } }
                // Bụi phấn rải dọc biên nét
                let mut pb = Pb::new();
                for (pts, _) in flatten(path, 9.0) { for p in pts { if r.next() < 0.55 { let s = 0.6 + r.next() * 0.9; pb = pb.ell(p[0] + r.sym() * w * 0.9, p[1] + r.sym() * w * 0.9, s, s); } } }
                if let Some(p) = pb.end() { self.cv.fill(&p, with_alpha(c, 0.55)); }
            } else { self.ribbon(flatten(path, 6.0), c, |_, th, _| hw * (0.5 + 0.62 * (th - 0.9).sin().abs())) }, // đầu bút vát góc cố định (chisel tip)
            // Dao trổ: cạnh gãy góc, độ dày thay đổi từng nhát, hai đầu vát nhọn
            Brush::WoodcutChisel => {
                let mut lines = flatten(path, 22.0);
                let mut jr = Rng::new(path.len() as u32 * 131 + 7);
                for (pts, _) in &mut lines { for p in pts.iter_mut() { p[0] += jr.sym() * 1.2; p[1] += jr.sym() * 1.2; } }
                let cuts: Vec<f64> = (0..97).map(|_| 0.6 + jr.next() * 0.8).collect();
                self.ribbon(lines, c, |u, _, closed| hw * cuts[((u * 53.0) as usize) % 97] * if closed { 1.0 } else { (PI * u).sin().powf(0.4).max(0.12) });
            }
        }
    }
    fn ribbon(&mut self, lines: Vec<(Vec<V>, bool)>, c: Color, hw: impl Fn(f64, f64, bool) -> f64) { self.ribbon_off(lines, c, hw, 0.0) }
    /// Dải nét có độ dày biến thiên: hw(u tiến độ 0..1, góc hướng nét, kín?) → nửa bề rộng. `off` dịch cả dải theo pháp tuyến.
    fn ribbon_off(&mut self, lines: Vec<(Vec<V>, bool)>, c: Color, hw: impl Fn(f64, f64, bool) -> f64, off: f64) {
        let mut pb = Pb::new();
        for (mut pts, closed) in lines {
            if closed && pts.len() > 2 && pts[0] == pts[pts.len() - 1] { pts.pop(); }
            let n = pts.len();
            if n < 2 { continue; }
            let at = |i: usize, sign: f64| {
                let (a, b) = if closed { (pts[(i + n - 1) % n], pts[(i + 1) % n]) } else { (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]) };
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len = dx.hypot(dy).max(1e-6);
                let k = off + sign * hw(i as f64 / (n - 1).max(1) as f64, dy.atan2(dx), closed);
                [pts[i][0] - dy / len * k, pts[i][1] + dx / len * k]
            };
            let (left, right): (Vec<V>, Vec<V>) = ((0..n).map(|i| at(i, 1.0)).collect(), (0..n).rev().map(|i| at(i, -1.0)).collect());
            if closed { pb = pb.poly(&left, true).poly(&right, true); } else { pb = pb.poly(&[left, right].concat(), true); }
        }
        if let Some(p) = pb.end() { self.cv.fill(&p, c); }
    }

    /// Chi liền khối (Continuous Bézier Tube): một path kín duy nhất chạy dọc biên ngoài và biên trong của gốc → khớp → đầu mút,
    /// bề rộng w[0] → w[1] → w[2]. hose = uốn cả chi thành một đường cong trơn (Rubber Hose). Nét gập mảnh ở mặt trong khi gập quá 75°.
    pub fn tube(&mut self, a: V, m: V, b: V, w: [f64; 3], c: &str, hose: bool) -> Option<Path> {
        let l = |p: V, q: V, t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
        let quad = |p: V, q: V, s: V, t: f64| l(l(p, q, t), l(q, s, t), t);
        let center: Vec<V> = if hose {
            let ctl = [2.0 * m[0] - (a[0] + b[0]) / 2.0, 2.0 * m[1] - (a[1] + b[1]) / 2.0]; // đường cong đi qua khớp tại t = 0.5
            (0..=14).map(|i| quad(a, ctl, b, i as f64 / 14.0)).collect()
        } else {
            let (q0, q1) = (l(m, a, 0.42), l(m, b, 0.42)); // bo tròn quanh khớp, tiếp tuyến liên tục
            [a, l(a, m, 0.3)].into_iter().chain((0..=6).map(|i| quad(q0, m, q1, i as f64 / 6.0))).chain([l(b, m, 0.3), b]).collect()
        };
        let n = center.len();
        let mut len = vec![0.0; n];
        for i in 1..n { len[i] = len[i - 1] + (center[i][0] - center[i - 1][0]).hypot(center[i][1] - center[i - 1][1]); }
        let total = len[n - 1].max(1e-6);
        let half = |u: f64| 0.5 * if u < 0.5 { w[0] + (w[1] - w[0]) * u * 2.0 + if hose { 0.0 } else { w[0] * 0.1 * (PI * u * 2.0).sin() } } else { w[1] + (w[2] - w[1]) * (u - 0.5) * 2.0 }; // bắp dày hơn cổ tay/cổ chân
        let side = |i: usize, sign: f64| { let (p, q) = (center[i.saturating_sub(1)], center[(i + 1).min(n - 1)]); let (dx, dy) = (q[0] - p[0], q[1] - p[1]); let d = dx.hypot(dy).max(1e-6); let h = half(len[i] / total) * sign; [center[i][0] - dy / d * h, center[i][1] + dx / d * h] };
        let cap = |i: usize, sign: f64| { let (p, q) = (center[i], center[if i == 0 { 1 } else { n - 2 }]); let d = (p[0] - q[0]).hypot(p[1] - q[1]).max(1e-6); let h = half(len[i] / total) * 0.9 * sign.abs(); [p[0] + (p[0] - q[0]) / d * h, p[1] + (p[1] - q[1]) / d * h] };
        let mut pts: Vec<V> = (0..n).map(|i| side(i, 1.0)).collect();
        pts.push(cap(n - 1, 1.0));
        pts.extend((0..n).rev().map(|i| side(i, -1.0)));
        pts.push(cap(0, 1.0));
        let path = smooth(&pts)?;
        self.shape(Some(path.clone()), Some(c), D);
        if !hose {
            let (u, v) = ([a[0] - m[0], a[1] - m[1]], [b[0] - m[0], b[1] - m[1]]);
            let (lu, lv) = (u[0].hypot(u[1]).max(1e-6), v[0].hypot(v[1]).max(1e-6));
            let bend = PI - ((u[0] * v[0] + u[1] * v[1]) / (lu * lv)).clamp(-1.0, 1.0).acos();
            if bend > 75f64.to_radians() {
                let i = [u[0] / lu + v[0] / lv, u[1] / lu + v[1] / lv]; // phân giác chĩa vào mặt trong khớp
                let d = i[0].hypot(i[1]).max(1e-6);
                let p = |k: f64| [m[0] + i[0] / d * w[1] * k, m[1] + i[1] / d * w[1] * k];
                self.shape(line(p(0.12), p(0.5)), None, D.w(2.0));
            }
        }
        Some(path)
    }
    /// Đoạn thẳng dày có viền (cán vợt, cột, dây…).
    pub fn limb(&mut self, pts: &[V], w: f64, c: &str) {
        let Some(mut path) = poly(pts, false) else { return };
        if self.bend != 0.0 { match warp(&path, self.bend) { Some(p) => path = p, None => return } }
        if self.sketch { self.cv.stroke(&path, color(self.ink), w + self.ol * 2.0); self.cv.stroke(&path, Color::WHITE, w); return; }
        let l = self.look;
        let c = tone(color(c), l.tone);
        let (line, body) = match l.fill {
            Fill::Mono => (None, color("#101014")),
            Fill::Chalk => (None, pastel(c, 0.45)),
            Fill::Line | Fill::Screen | Fill::Engrave => (Some(color(self.ink)), if luma(c) < 0.3 { color(self.ink) } else { color(l.paper) }),
            _ => ((l.brush != Brush::LinelessSoft).then(|| if l.selout { darker(c, 0.5) } else { color(self.ink) }), c),
        };
        if let Some(k) = line { self.cv.stroke(&path, k, w + self.ol * 2.0); }
        self.cv.stroke(&path, body, if l.fill == Fill::Chalk { (w * 0.5).max(3.0) } else { w });
    }
}

/// Lưới chấm Ben-Day / Screentone xoay 45° phủ khung bao của hình. `tone` 0..1 → cỡ chấm.
fn dot_grid(path: &Path, pitch: f64, tone: f64) -> Option<Path> {
    let b = path.bounds();
    let (cx, cy, half) = ((b.left() + b.right()) as f64 / 2.0, (b.top() + b.bottom()) as f64 / 2.0, (b.width().hypot(b.height())) as f64 / 2.0);
    let pitch = pitch.max(half / 70.0); // mảng nền rất lớn: thưa chấm lại thay vì bỏ trống
    let (n, rad) = ((half / pitch).ceil() as i32, pitch * (0.16 + 0.34 * tone.clamp(0.0, 1.0)));
    let mut pb = Pb::new();
    for i in -n..=n { for j in -n..=n { let (u, v) = (i as f64 * pitch, j as f64 * pitch); pb = pb.ell(cx + (u - v) * 0.7071, cy + (u + v) * 0.7071, rad, rad); } }
    pb.end()
}
fn rebuild(lines: Vec<(Vec<V>, bool)>) -> Option<Path> { lines.iter().fold(Pb::new(), |pb, (pts, closed)| pb.poly(pts, *closed)).end() }
/// Nét run tay: xê dịch ngẫu nhiên các điểm trên đường đã chia nhỏ.
fn rough(path: &Path, amount: f64, r: &mut Rng) -> Option<Path> {
    let mut lines = flatten(path, 26.0);
    for (pts, closed) in &mut lines {
        for p in pts.iter_mut() { p[0] += r.sym() * amount; p[1] += r.sym() * amount; }
        if *closed && pts.len() > 2 { let n = pts.len(); pts[n - 1] = pts[0]; }
    }
    rebuild(lines)
}
/// Uốn cong hình quanh gốc tọa độ (điểm cầm): càng xa gốc theo trục -y càng lệch nhiều.
fn warp(path: &Path, bend: f64) -> Option<Path> {
    let mut lines = flatten(path, 10.0);
    for (pts, _) in &mut lines { for p in pts.iter_mut() {
        let s = (-p[1] / 160.0).clamp(0.0, 1.6);
        let (sn, cs) = (bend * 0.55 * s * s).sin_cos();
        *p = [p[0] * cs - p[1] * sn, p[0] * sn + p[1] * cs];
    } }
    rebuild(lines)
}

/// Tầng Post-Process trên khung hình đã dựng: lệch bản in CMYK, nhiễu phim cổ, vân giấy, tối góc. `k` = px thiết bị / đơn vị sân khấu.
pub fn post(pm: &mut Pixmap, l: &Look, time: f64, k: f64) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let frame = (time * 12.0).floor() as u32;
    if l.post == Post::Cmyk {
        // Lệch bản in: kênh đỏ trượt ngang, kênh lam trượt dọc ~1.5px
        let (src, d) = (pm.data().to_vec(), ((1.6 * k).round() as usize).max(1));
        let data = pm.data_mut();
        for y in 0..h { for x in 0..w { let i = (y * w + x) * 4; data[i] = src[(y * w + (x + d).min(w - 1)) * 4]; data[i + 2] = src[((y + d).min(h - 1) * w + x) * 4 + 2]; } }
    }
    let (grain, vig) = ((l.grain * 26.0) as i32, l.vignette);
    let film = l.post == Post::Film;
    if grain == 0 && vig == 0.0 && !film { return; }
    let cell = (1.6 * k).max(1.0); // hạt giấy to bằng nhau ở mọi độ phân giải
    let seed = if l.boil > 0.0 || film { frame / 2 } else { 0 };
    let flicker = if film { 244 + ((frame.wrapping_mul(2654435761) >> 28) as i32) } else { 256 };
    let scratch = if film && frame % 5 == 0 { (frame.wrapping_mul(40503) as usize) % w } else { usize::MAX };
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let data = pm.data_mut();
    for y in 0..h {
        let gy = (y as f64 / cell) as u32;
        let dy = ((y as f64 - cy) / cy).powi(2);
        for x in 0..w {
            let n = ((x as f64 / cell) as u32).wrapping_mul(374761393) ^ gy.wrapping_mul(668265263) ^ seed.wrapping_mul(974634777);
            let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
            let mut add = ((n >> 24) as i32 - 128) * grain / 128;
            let mut mul = flicker;
            if vig > 0.0 { let d = ((x as f64 - cx) / cx).powi(2) + dy; mul = (mul as f64 * (1.0 - vig * 0.55 * (d - 0.35).max(0.0))) as i32; }
            if x == scratch { add += 60; }
            let i = (y * w + x) * 4;
            for c in &mut data[i..i + 3] { *c = ((*c as i32 * mul >> 8) + add).clamp(0, 255) as u8; }
        }
    }
}
/// Giới hạn bảng màu kiểu 8-bit: mỗi kênh còn 5 mức, vùng chuyển sắc dùng Bayer dithering 4×4.
pub fn quantize(pm: &mut Pixmap) {
    const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    let w = pm.width() as usize;
    for (i, px) in pm.data_mut().chunks_exact_mut(4).enumerate() {
        let t = BAYER[(i / w % 4) * 4 + i % w % 4] * 4 - 30;
        for c in &mut px[..3] { *c = ((((*c as i32 + t / 2).clamp(0, 255) + 32) / 64) * 64).min(255) as u8; }
    }
}
