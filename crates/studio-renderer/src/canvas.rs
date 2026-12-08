//! Lớp mỏng trên tiny-skia: canvas có ngăn xếp biến đổi/clip kiểu Canvas 2D, dựng path, màu, chữ (ttf-parser).
use std::sync::OnceLock;
use studio_core::V;
use tiny_skia::*;
use ttf_parser::{Face, Tag};

pub fn color(s: &str) -> Color {
    let s = s.trim();
    if let Some(v) = s.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) { return Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, 255); }
    if let Some(body) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")) {
        let n: Vec<f32> = body.trim_end_matches(')').split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if n.len() >= 3 { let c = |v: f32| (v / 255.0).clamp(0.0, 1.0); return Color::from_rgba(c(n[0]), c(n[1]), c(n[2]), n.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0)).unwrap(); }
    }
    Color::from_rgba8(136, 136, 136, 255)
}
/// Pha với trắng → pastel
pub fn pastel(c: Color, k: f32) -> Color { let m = |v: f32| v * (1.0 - k) + k; Color::from_rgba(m(c.red()), m(c.green()), m(c.blue()), c.alpha()).unwrap() }
pub fn darker(c: Color, k: f32) -> Color { Color::from_rgba(c.red() * (1.0 - k), c.green() * (1.0 - k), c.blue() * (1.0 - k), c.alpha()).unwrap() }
pub fn mix(a: Color, b: Color, k: f32) -> Color { let m = |x: f32, y: f32| x + (y - x) * k; Color::from_rgba(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()), m(a.alpha(), b.alpha())).unwrap() }
pub fn with_alpha(c: Color, a: f32) -> Color { Color::from_rgba(c.red(), c.green(), c.blue(), c.alpha() * a).unwrap() }
pub fn luma(c: Color) -> f32 { 0.3 * c.red() + 0.59 * c.green() + 0.11 * c.blue() }

/// Dựng path bằng tọa độ f64, nối chuỗi được.
#[derive(Default)]
pub struct Pb(PathBuilder);
impl Pb {
    pub fn new() -> Self { Self::default() }
    pub fn m(mut self, x: f64, y: f64) -> Self { self.0.move_to(x as f32, y as f32); self }
    pub fn l(mut self, x: f64, y: f64) -> Self { self.0.line_to(x as f32, y as f32); self }
    pub fn q(mut self, x1: f64, y1: f64, x: f64, y: f64) -> Self { self.0.quad_to(x1 as f32, y1 as f32, x as f32, y as f32); self }
    pub fn c(mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) -> Self { self.0.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32); self }
    pub fn z(mut self) -> Self { self.0.close(); self }
    pub fn poly(mut self, pts: &[V], close: bool) -> Self {
        for (i, p) in pts.iter().enumerate() { if i == 0 { self.0.move_to(p[0] as f32, p[1] as f32) } else { self.0.line_to(p[0] as f32, p[1] as f32) } }
        if close { self.0.close(); }
        self
    }
    pub fn ell(self, cx: f64, cy: f64, rx: f64, ry: f64) -> Self {
        let (ox, oy) = (rx * 0.5523, ry * 0.5523);
        self.m(cx - rx, cy).c(cx - rx, cy - oy, cx - ox, cy - ry, cx, cy - ry).c(cx + ox, cy - ry, cx + rx, cy - oy, cx + rx, cy).c(cx + rx, cy + oy, cx + ox, cy + ry, cx, cy + ry).c(cx - ox, cy + ry, cx - rx, cy + oy, cx - rx, cy).z()
    }
    pub fn end(self) -> Option<Path> { self.0.finish() }
}
pub fn poly(pts: &[V], close: bool) -> Option<Path> { Pb::new().poly(pts, close).end() }
pub fn line(a: V, b: V) -> Option<Path> { poly(&[a, b], false) }
pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Option<Path> { poly(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true) }
pub fn rrect(x: f64, y: f64, w: f64, h: f64, r: f64) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    Pb::new().m(x + r, y).l(x + w - r, y).q(x + w, y, x + w, y + r).l(x + w, y + h - r).q(x + w, y + h, x + w - r, y + h).l(x + r, y + h).q(x, y + h, x, y + h - r).l(x, y + r).q(x, y, x + r, y).z().end()
}
pub fn ell(cx: f64, cy: f64, rx: f64, ry: f64) -> Option<Path> { Pb::new().ell(cx, cy, rx, ry).end() }
pub fn circle(cx: f64, cy: f64, r: f64) -> Option<Path> { ell(cx, cy, r, r) }
pub fn star_pts(cx: f64, cy: f64, r: f64, spikes: usize, inner: f64, rot: f64) -> Vec<V> {
    (0..spikes * 2).map(|i| { let a = rot - std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::PI / spikes as f64; let q = if i % 2 == 1 { r * inner } else { r }; [cx + a.cos() * q, cy + a.sin() * q] }).collect()
}
/// Đường cong kín trơn đi qua trung điểm các cạnh (mỗi đỉnh làm điểm điều khiển).
pub fn smooth(pts: &[V]) -> Option<Path> {
    let n = pts.len();
    if n < 3 { return None; }
    let mid = |i: usize| [(pts[i % n][0] + pts[(i + 1) % n][0]) / 2.0, (pts[i % n][1] + pts[(i + 1) % n][1]) / 2.0];
    let m0 = mid(n - 1);
    (0..n).fold(Pb::new().m(m0[0], m0[1]), |pb, i| { let m = mid(i); pb.q(pts[i][0], pts[i][1], m[0], m[1]) }).z().end()
}
/// Đổi một nét (rộng `w`) thành hình kín để tô.
pub fn outline(path: &Path, w: f64) -> Option<Path> { path.stroke(&Stroke { width: w as f32, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }, 1.0) }
pub fn shift(path: &Path, d: V) -> Option<Path> { path.clone().transform(Transform::from_translate(d[0] as f32, d[1] as f32)) }
/// Stroke-trim: giữ lại phần đầu `k` (0..1) của đường nét — dùng cho hiệu ứng vẽ lộ nét dần.
pub fn trim(path: &Path, k: f64) -> Option<Path> {
    if k >= 1.0 { return Some(path.clone()); }
    let lines = flatten(path, 8.0);
    let d = |a: V, b: V| (a[0] - b[0]).hypot(a[1] - b[1]);
    let total: f64 = lines.iter().map(|(p, _)| p.windows(2).map(|w| d(w[0], w[1])).sum::<f64>()).sum();
    let (mut left, mut pb) = (total * k.max(0.0), Pb::new());
    for (pts, _) in &lines {
        if left <= 0.0 { break; }
        pb = pb.m(pts[0][0], pts[0][1]);
        for w in pts.windows(2) {
            let l = d(w[0], w[1]);
            if l >= left { let u = left / l.max(1e-9); pb = pb.l(w[0][0] + (w[1][0] - w[0][0]) * u, w[0][1] + (w[1][1] - w[0][1]) * u); left = 0.0; break; }
            pb = pb.l(w[1][0], w[1][1]); left -= l;
        }
    }
    pb.end()
}
pub fn star(cx: f64, cy: f64, r: f64) -> Option<Path> { poly(&star_pts(cx, cy, r, 5, 0.42, 0.0), true) }

/// Path → các đường gấp khúc (điểm, đóng?). Đoạn dài được chia nhỏ ≤ `seg` để còn rung/uốn được.
pub fn flatten(path: &Path, seg: f64) -> Vec<(Vec<V>, bool)> {
    let mut out: Vec<(Vec<V>, bool)> = vec![];
    let v = |p: Point| [p.x as f64, p.y as f64];
    fn to(out: &mut Vec<(Vec<V>, bool)>, f: impl Fn(f64) -> V, len: f64, seg: f64) {
        let n = ((len / seg).ceil() as usize).clamp(1, 64);
        if let Some(cur) = out.last_mut() { for i in 1..=n { cur.0.push(f(i as f64 / n as f64)); } }
    }
    let d = |a: V, b: V| (a[0] - b[0]).hypot(a[1] - b[1]);
    for s in path.segments() {
        let last = out.last().and_then(|c| c.0.last().copied()).unwrap_or([0.0, 0.0]);
        match s {
            PathSegment::MoveTo(p) => out.push((vec![v(p)], false)),
            PathSegment::LineTo(p) => { let b = v(p); to(&mut out, |u| [last[0] + (b[0] - last[0]) * u, last[1] + (b[1] - last[1]) * u], d(last, b), seg) }
            PathSegment::QuadTo(p1, p2) => { let (a, b) = (v(p1), v(p2)); to(&mut out, |u| { let w = 1.0 - u; [w * w * last[0] + 2.0 * w * u * a[0] + u * u * b[0], w * w * last[1] + 2.0 * w * u * a[1] + u * u * b[1]] }, (d(last, a) + d(a, b)).max(seg * 6.0), seg) }
            PathSegment::CubicTo(p1, p2, p3) => { let (a, b, c) = (v(p1), v(p2), v(p3)); to(&mut out, |u| { let w = 1.0 - u; let k = [w * w * w, 3.0 * w * w * u, 3.0 * w * u * u, u * u * u]; [k[0] * last[0] + k[1] * a[0] + k[2] * b[0] + k[3] * c[0], k[0] * last[1] + k[1] * a[1] + k[2] * b[1] + k[3] * c[1]] }, (d(last, a) + d(a, b) + d(b, c)).max(seg * 6.0), seg) }
            PathSegment::Close => if let Some(c) = out.last_mut() { c.1 = true; },
        }
    }
    out
}

pub struct Canvas {
    pub pm: Pixmap,
    pub ts: Transform,
    pub alpha: f32,
    /// false = tắt khử răng cưa (nét pixel)
    pub aa: bool,
    clip: Option<Mask>,
    stack: Vec<(Transform, f32, Option<Mask>)>,
}
impl Canvas {
    pub fn new(w: u32, h: u32, base: Transform) -> Self { Self { pm: Pixmap::new(w.max(1), h.max(1)).unwrap(), ts: base, alpha: 1.0, aa: true, clip: None, stack: vec![] } }
    pub fn save(&mut self) { self.stack.push((self.ts, self.alpha, self.clip.clone())); }
    pub fn restore(&mut self) { if let Some((t, a, c)) = self.stack.pop() { self.ts = t; self.alpha = a; self.clip = c; } }
    pub fn translate(&mut self, x: f64, y: f64) { self.ts = self.ts.pre_translate(x as f32, y as f32); }
    pub fn rotate(&mut self, rad: f64) { self.ts = self.ts.pre_concat(Transform::from_rotate(rad.to_degrees() as f32)); }
    pub fn scale(&mut self, x: f64, y: f64) { self.ts = self.ts.pre_scale(x as f32, y as f32); }
    fn paint(&self, mut c: Color) -> Paint<'static> { c.apply_opacity(self.alpha); let mut p = Paint::default(); p.set_color(c); p.anti_alias = self.aa; p }
    pub fn fill(&mut self, path: &Path, c: Color) { self.fill_rule(path, c, FillRule::Winding) }
    pub fn fill_rule(&mut self, path: &Path, c: Color, rule: FillRule) { let p = self.paint(c); self.pm.fill_path(path, &p, rule, self.ts, self.clip.as_ref()); }
    pub fn stroke(&mut self, path: &Path, c: Color, w: f64) {
        let p = self.paint(c);
        self.pm.stroke_path(path, &p, &Stroke { width: w as f32, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }, self.ts, self.clip.as_ref());
    }
    /// Tô với chế độ hòa trộn (Multiply cho màu nước / riso / màu tô chệch biên).
    pub fn fill_blend(&mut self, path: &Path, c: Color, mode: BlendMode) { let mut p = self.paint(c); p.blend_mode = mode; self.pm.fill_path(path, &p, FillRule::Winding, self.ts, self.clip.as_ref()); }
    /// Giao vùng clip hiện tại với path (trả lại bằng restore).
    pub fn clip(&mut self, path: &Path) { self.clip_rule(path, FillRule::Winding) }
    pub fn clip_rule(&mut self, path: &Path, rule: FillRule) {
        match &mut self.clip {
            Some(m) => m.intersect_path(path, rule, true, self.ts),
            None => { let mut m = Mask::new(self.pm.width(), self.pm.height()).unwrap(); m.fill_path(path, rule, true, self.ts); self.clip = Some(m); }
        }
    }
    /// Vectơ cục bộ (dài `len`) ứng với hướng `dir` trên màn hình — để bóng đổ giữ một hướng sáng dù nhân vật bị lật/xoay.
    pub fn local_dir(&self, dir: V, len: f64) -> V {
        let Some(i) = self.ts.invert() else { return [dir[0] * len, dir[1] * len] };
        let v = [i.sx as f64 * dir[0] + i.kx as f64 * dir[1], i.ky as f64 * dir[0] + i.sy as f64 * dir[1]];
        let l = v[0].hypot(v[1]).max(1e-9);
        [v[0] / l * len, v[1] / l * len]
    }
    /// Tô `content` (None = phủ kín) chỉ bên trong `region`, trừ phần bị bản sao của region dịch theo `cut` che (→ lưỡi liềm bóng đổ).
    /// Dựng trên lớp tạm cỡ khung bao của hình nên không tốn mặt nạ toàn khung cho từng mảng bóng.
    pub fn fill_in(&mut self, region: &Path, cut: Option<V>, content: Option<&Path>, c: Color) {
        let Some(b) = region.clone().transform(self.ts).map(|p| p.bounds()) else { return };
        let (x0, y0) = ((b.left().floor() as i32 - 1).max(0), (b.top().floor() as i32 - 1).max(0));
        let (x1, y1) = ((b.right().ceil() as i32 + 1).min(self.pm.width() as i32), (b.bottom().ceil() as i32 + 1).min(self.pm.height() as i32));
        if x1 <= x0 || y1 <= y0 { return; }
        let (Some(mut tmp), Some(mut mask)) = (Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32), Mask::new((x1 - x0) as u32, (y1 - y0) as u32)) else { return };
        let ts = self.ts.post_translate(-x0 as f32, -y0 as f32);
        mask.fill_path(region, FillRule::Winding, self.aa, ts);
        let mut all = PathBuilder::new();
        if let Some(r) = Rect::from_ltrb(-9000.0, -9000.0, 9000.0, 9000.0) { all.push_rect(r); }
        if let Some(moved) = cut.and_then(|d| shift(region, d)) { let mut q = all.clone(); q.push_path(&moved); if let Some(q) = q.finish() { mask.intersect_path(&q, FillRule::EvenOdd, self.aa, ts); } }
        let Some(all) = all.finish() else { return };
        tmp.fill_path(content.unwrap_or(&all), &self.paint(c), FillRule::Winding, ts, Some(&mask));
        self.pm.draw_pixmap(x0, y0, tmp.as_ref(), &PixmapPaint::default(), Transform::identity(), self.clip.as_ref());
    }
    /// Bóng / viền sáng dạng lưỡi liềm ở phía ngược với `off`.
    pub fn shade(&mut self, path: &Path, c: Color, off: V) { self.fill_in(path, Some(off), None, c); }
    pub fn image(&mut self, img: &Pixmap, x: f64, y: f64, w: f64, h: f64) {
        let ts = self.ts.pre_translate(x as f32, y as f32).pre_scale(w as f32 / img.width() as f32, h as f32 / img.height() as f32);
        self.pm.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint { opacity: self.alpha, quality: FilterQuality::Bilinear, ..Default::default() }, ts, self.clip.as_ref());
    }
}

// ---- Chữ ----
pub fn text(cv: &mut Canvas, f: &Font, s: &str, cx: f64, cy: f64, fill: Color, outline: Option<(&str, f64)>) {
    let Some(path) = f.path(s, cx, cy) else { return };
    if let Some((c, w)) = outline { cv.stroke(&path, color(c), w); }
    cv.fill(&path, fill);
}
struct Fonts { baloo: Face<'static>, baloo_b: Face<'static>, patrick: Face<'static>, bvp: Face<'static>, bvp_b: Face<'static> }
fn fonts() -> &'static Fonts {
    static F: OnceLock<Fonts> = OnceLock::new();
    F.get_or_init(|| {
        let face = |b: &'static [u8]| Face::parse(b, 0).expect("font nhúng hỏng");
        let baloo = include_bytes!("../fonts/Baloo2.ttf");
        let mut baloo_b = face(baloo);
        baloo_b.set_variation(Tag::from_bytes(b"wght"), 700.0);
        Fonts { baloo: face(baloo), baloo_b, patrick: face(include_bytes!("../fonts/PatrickHand-Regular.ttf")), bvp: face(include_bytes!("../fonts/BeVietnamPro-Regular.ttf")), bvp_b: face(include_bytes!("../fonts/BeVietnamPro-Bold.ttf")) }
    })
}
#[derive(Clone, Copy)]
pub struct Font { faces: [&'static Face<'static>; 2], pub size: f64 }
/// Font chính + Be Vietnam Pro dự phòng cho glyph thiếu.
pub fn font(name: &str, bold: bool, size: f64) -> Font {
    let f = fonts();
    let fb = if bold { &f.bvp_b } else { &f.bvp };
    Font { faces: [match name { "Patrick Hand" => &f.patrick, "Be Vietnam Pro" => fb, _ => if bold { &f.baloo_b } else { &f.baloo } }, fb], size }
}
struct Out { b: PathBuilder, k: f32, x: f32, y: f32 }
impl ttf_parser::OutlineBuilder for Out {
    fn move_to(&mut self, x: f32, y: f32) { self.b.move_to(self.x + x * self.k, self.y - y * self.k) }
    fn line_to(&mut self, x: f32, y: f32) { self.b.line_to(self.x + x * self.k, self.y - y * self.k) }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) { self.b.quad_to(self.x + x1 * self.k, self.y - y1 * self.k, self.x + x * self.k, self.y - y * self.k) }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) { self.b.cubic_to(self.x + x1 * self.k, self.y - y1 * self.k, self.x + x2 * self.k, self.y - y2 * self.k, self.x + x * self.k, self.y - y * self.k) }
    fn close(&mut self) { self.b.close() }
}
impl Font {
    // ponytail: xếp chữ theo từng ký tự + advance, chưa kerning/ligature/dấu tổ hợp (văn bản NFC tiếng Việt hiển thị đúng). Cần shaping đầy đủ thì thêm rustybuzz.
    fn glyphs<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (&'static Face<'static>, ttf_parser::GlyphId, f64)> + 'a {
        text.chars().filter_map(move |ch| {
            let (face, g) = self.faces.iter().find_map(|f| f.glyph_index(ch).map(|g| (*f, g)))?;
            Some((face, g, face.glyph_hor_advance(g).unwrap_or(0) as f64 * self.size / face.units_per_em() as f64))
        })
    }
    pub fn measure(&self, text: &str) -> f64 { self.glyphs(text).map(|g| g.2).sum() }
    /// Path của một dòng chữ, căn giữa quanh (cx, cy).
    pub fn path(&self, text: &str, cx: f64, cy: f64) -> Option<Path> {
        let mut o = Out { b: PathBuilder::new(), k: 1.0, x: (cx - self.measure(text) / 2.0) as f32, y: (cy + self.size * 0.34) as f32 };
        for (face, g, adv) in self.glyphs(text) { o.k = (self.size / face.units_per_em() as f64) as f32; face.outline_glyph(g, &mut o); o.x += adv as f32; }
        o.b.finish()
    }
    pub fn wrap(&self, text: &str, max_w: f64) -> Vec<String> {
        let mut lines = vec![];
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split_whitespace() {
                let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if !line.is_empty() && self.measure(&next) > max_w { lines.push(std::mem::replace(&mut line, word.to_string())); } else { line = next; }
            }
            lines.push(line);
        }
        lines
    }
}
