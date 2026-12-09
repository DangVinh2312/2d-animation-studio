//! Sơ đồ xem trước của chế độ hybrid: vẽ PNG từ một khung ĐÃ CHIẾU
//! ([`studio_hybrid::projection::ShotFrame`]).
//!
//! Module này không giải hay chiếu gì: mọi tọa độ lấy từ `ShotFrame` (pixel liên tục, gốc
//! trên-trái, Y xuống, ở kích thước `ShotFrame.image`) rồi co giãn về kích thước đầu ra. Không đổi
//! hành vi render v5. Kết quả tất định theo byte: cùng khung, cùng tùy chọn cho cùng PNG.
//!
//! Nội dung sơ đồ (vẽ từ xa tới gần theo độ sâu trung bình của từng thực thể):
//!
//! - lưới mặt sàn và viền mặt đỡ có giới hạn của sân khấu, đường trục hành động nếu shot khai báo;
//! - hộp va chạm của đạo cụ (bao lồi tô `#ffe1ac`, 12 cạnh mực) và socket của vật;
//! - xương của diễn viên (mực `#152937` lót màu riêng từng người, như bản demo `Thu-chuyen-dong`),
//!   khớp, socket, đầu;
//! - pha chân trụ: ô vuông ở socket gót/đế/mũi (đặc khi đang ép khóa, rỗng khi chỉ đo);
//! - tiếp xúc khóa: chấm vàng `#ffb438` viền mực; lệch ảnh quá ngưỡng `max(1 px, 0,003h)` vẽ thêm
//!   đường đỏ từ socket nguồn tới đích;
//! - nhãn khung/shot/camera/take, pha chân và chi vô nghiệm.
use crate::canvas::{circle, color, font, line, poly, text, Canvas};
use std::collections::BTreeMap;
use studio_hybrid::model::FootPart;
use studio_hybrid::projection::{ActorView, Landmark, PropView, ShotFrame};
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

/// Kích thước mặc định của sơ đồ.
pub const DEFAULT_SIZE: (u32, u32) = (960, 540);
/// Kích thước lớn nhất được nhận.
pub const MAX_SIZE: (u32, u32) = (1920, 1080);
/// Kích thước nhỏ nhất được nhận (mỗi chiều).
pub const MIN_SIDE: u32 = 16;

const INK: &str = "#152937";
const PAPER: &str = "#ffffff";
const GRID: &str = "#d5dde2";
const BOX_FILL: &str = "#ffe1ac";
const GRIP: &str = "#ffb438";
const ERROR: &str = "#d1495b";
const ACTOR_COLORS: [&str; 4] = ["#89d1bc", "#a2c3eb", "#f2b5d4", "#c9b6e4"];

/// Tùy chọn vẽ sơ đồ.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramOptions {
    pub width: u32,
    pub height: u32,
    /// Vẽ nhãn chữ (khung, shot, pha chân…).
    pub labels: bool,
}

impl Default for DiagramOptions {
    fn default() -> Self {
        DiagramOptions {
            width: DEFAULT_SIZE.0,
            height: DEFAULT_SIZE.1,
            labels: true,
        }
    }
}

/// Kiểm kích thước đầu ra: mỗi chiều trong `[16, 1920] × [16, 1080]`.
pub fn check_size(width: u32, height: u32) -> Result<(), String> {
    if width < MIN_SIDE || height < MIN_SIDE || width > MAX_SIZE.0 || height > MAX_SIZE.1 {
        return Err(format!(
            "Kích thước sơ đồ {width}x{height} ngoài miền cho phép [{MIN_SIDE}..{}]x[{MIN_SIDE}..{}]",
            MAX_SIZE.0, MAX_SIZE.1
        ));
    }
    Ok(())
}

struct Map {
    kx: f64,
    ky: f64,
    /// Hệ số nét và chữ theo chiều cao 540.
    u: f64,
}

impl Map {
    fn of(frame: &ShotFrame, width: u32, height: u32) -> Map {
        let kx = width as f64 / frame.image.width.max(1) as f64;
        let ky = height as f64 / frame.image.height.max(1) as f64;
        Map {
            kx,
            ky,
            u: (height as f64 / 540.0).max(0.25),
        }
    }

    fn p(&self, p: [f64; 2]) -> [f64; 2] {
        [p[0] * self.kx, p[1] * self.ky]
    }

    fn at(&self, l: &Landmark) -> Option<[f64; 2]> {
        l.px.map(|p| self.p(p))
    }
}

fn stroke_line(cv: &mut Canvas, a: [f64; 2], b: [f64; 2], c: Color, w: f64) {
    if let Some(path) = line(a, b) {
        cv.stroke(&path, c, w);
    }
}

fn dot(cv: &mut Canvas, p: [f64; 2], r: f64, c: Color) {
    if let Some(path) = circle(p[0], p[1], r) {
        cv.fill(&path, c);
    }
}

fn ring(cv: &mut Canvas, p: [f64; 2], r: f64, c: Color, w: f64) {
    if let Some(path) = circle(p[0], p[1], r) {
        cv.stroke(&path, c, w);
    }
}

fn square(cv: &mut Canvas, p: [f64; 2], half: f64, c: Color, filled: bool, w: f64) {
    let pts = [
        [p[0] - half, p[1] - half],
        [p[0] + half, p[1] - half],
        [p[0] + half, p[1] + half],
        [p[0] - half, p[1] + half],
    ];
    if let Some(path) = poly(&pts, true) {
        if filled {
            cv.fill(&path, c);
        } else {
            cv.stroke(&path, c, w);
        }
    }
}

/// Bao lồi (chuỗi đơn điệu), theo chiều kim đồng hồ trên ảnh; tất định.
fn hull(mut pts: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut lower: Vec<[f64; 2]> = Vec::new();
    for &p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<[f64; 2]> = Vec::new();
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn mean_depth<'a>(points: impl Iterator<Item = &'a Landmark>) -> f64 {
    let (mut sum, mut n) = (0.0, 0usize);
    for d in points.filter_map(|l| l.depth) {
        sum += d;
        n += 1;
    }
    if n == 0 {
        f64::INFINITY
    } else {
        sum / n as f64
    }
}

fn draw_prop(cv: &mut Canvas, m: &Map, p: &PropView) {
    let corners: Vec<Option<[f64; 2]>> = p.corners.iter().map(|c| m.at(c)).collect();
    let visible: Vec<[f64; 2]> = corners.iter().flatten().copied().collect();
    if visible.len() == corners.len() && visible.len() >= 3 {
        if let Some(path) = poly(&hull(visible), true) {
            cv.fill(&path, color(BOX_FILL));
        }
    }
    let ink = color(INK);
    for i in 0..corners.len() {
        for bit in [1usize, 2, 4] {
            let j = i | bit;
            if j == i || j >= corners.len() {
                continue;
            }
            if let (Some(a), Some(b)) = (corners[i], corners[j]) {
                stroke_line(cv, a, b, ink, 1.6 * m.u);
            }
        }
    }
    for s in p.sockets.values() {
        if let Some(q) = m.at(s) {
            dot(cv, q, 2.2 * m.u, ink);
        }
    }
}

fn draw_actor(cv: &mut Canvas, m: &Map, a: &ActorView, fill: Color) {
    let ink = color(INK);
    for b in a.bones.values() {
        let Some(parent) = b.parent.as_ref().and_then(|p| a.bones.get(p)) else {
            continue;
        };
        // Đoạn nối từ khớp gốc (không có cha, thường nằm trên sàn) không phải xương giải phẫu: vẽ
        // nó trông như một chân thứ ba chạm (hoặc xuyên) sàn.
        if parent.parent.is_none() {
            continue;
        }
        if let (Some(p), Some(q)) = (m.at(&parent.at), m.at(&b.at)) {
            stroke_line(cv, p, q, ink, 7.0 * m.u);
            stroke_line(cv, p, q, fill, 4.6 * m.u);
        }
    }
    if let (Some(head), Some(h)) = (a.bones.get("head"), a.height_px) {
        if let Some(c) = m.at(&head.at) {
            let r = (0.05 * h * m.ky).max(3.0 * m.u);
            dot(cv, c, r + 1.2 * m.u, ink);
            dot(cv, c, r, fill);
        }
    }
    for b in a.bones.values() {
        if let Some(p) = m.at(&b.at) {
            dot(cv, p, 2.4 * m.u, ink);
        }
    }
    let white = color(PAPER);
    for s in a.sockets.values() {
        if let Some(p) = m.at(&s.at) {
            dot(cv, p, 2.0 * m.u, ink);
            dot(cv, p, 1.0 * m.u, white);
        }
    }
}

fn part_color(part: FootPart) -> &'static str {
    match part {
        FootPart::Heel => "#e07a5f",
        FootPart::Sole => "#3d7ea6",
        FootPart::Toe => "#5f9e7f",
    }
}

fn part_label(part: FootPart) -> &'static str {
    match part {
        FootPart::Heel => "gót",
        FootPart::Sole => "đế",
        FootPart::Toe => "mũi",
    }
}

fn label(cv: &mut Canvas, size: f64, s: &str, x: f64, y: f64, fill: &str) {
    let f = font("Be Vietnam Pro", true, size);
    text(
        cv,
        &f,
        s,
        x + f.measure(s) / 2.0,
        y,
        color(fill),
        Some(("#ffffff", (size * 0.25).max(1.0))),
    );
}

/// Vẽ sơ đồ của một khung đã chiếu ở kích thước `opts`.
pub fn diagram(frame: &ShotFrame, opts: &DiagramOptions) -> Result<Pixmap, String> {
    check_size(opts.width, opts.height)?;
    let m = Map::of(frame, opts.width, opts.height);
    let mut cv = Canvas::new(opts.width, opts.height, Transform::identity());
    cv.pm.fill(color(PAPER));
    let grid = color(GRID);
    for s in &frame.surfaces {
        for seg in &s.segments {
            stroke_line(&mut cv, m.p(seg[0]), m.p(seg[1]), grid, 1.0 * m.u);
        }
    }
    if let Some(axis) = &frame.axis {
        if let (Some(a), Some(b)) = (m.at(&axis.from), m.at(&axis.to)) {
            stroke_line(&mut cv, a, b, color("#9aa7ae"), 1.4 * m.u);
        }
    }
    // Vẽ từ xa tới gần; cùng độ sâu thì đạo cụ trước, rồi theo ID.
    enum Item<'a> {
        Prop(&'a PropView),
        Actor(usize, &'a ActorView),
    }
    let mut items: Vec<(f64, u8, String, Item)> = Vec::new();
    for p in &frame.props {
        let d = mean_depth(p.corners.iter().chain([&p.center]));
        items.push((d, 0, p.id.clone(), Item::Prop(p)));
    }
    for (i, a) in frame.actors.iter().enumerate() {
        let d = mean_depth(a.bones.values().map(|b| &b.at));
        items.push((d, 1, a.id.clone(), Item::Actor(i, a)));
    }
    items.sort_by(|x, y| {
        y.0.total_cmp(&x.0)
            .then(x.1.cmp(&y.1))
            .then(x.2.cmp(&y.2))
    });
    for (_, _, _, item) in &items {
        match item {
            Item::Prop(p) => draw_prop(&mut cv, &m, p),
            Item::Actor(i, a) => {
                let fill = color(ACTOR_COLORS[i % ACTOR_COLORS.len()]);
                draw_actor(&mut cv, &m, a, fill);
            }
        }
    }
    let ink = color(INK);
    for s in &frame.supports {
        if let Some(p) = m.at(&s.at) {
            let c = color(part_color(s.part));
            square(&mut cv, p, 3.6 * m.u, ink, true, 1.0);
            square(&mut cv, p, 2.6 * m.u, c, s.enforced, 1.4 * m.u);
        }
    }
    let err = color(ERROR);
    for c in &frame.contacts {
        let (Some(src), goal) = (m.at(&c.source_at), m.at(&c.goal_at)) else {
            continue;
        };
        let off = c.pixel_error.is_some_and(|e| e > c.tolerance_px);
        if off {
            if let Some(g) = goal {
                stroke_line(&mut cv, src, g, err, 2.0 * m.u);
                ring(&mut cv, g, 5.0 * m.u, err, 1.6 * m.u);
            }
        }
        let inner = if !c.mode.is_locking() {
            color(PAPER)
        } else if off {
            err
        } else {
            color(GRIP)
        };
        dot(&mut cv, src, 5.0 * m.u, ink);
        dot(&mut cv, src, 3.2 * m.u, inner);
    }
    if opts.labels {
        let size = (14.0 * m.u).max(7.0);
        let line_h = size * 1.35;
        let mut y = 6.0 * m.u + size * 0.6;
        let head = format!(
            "khung {} · shot {} · {}@{}",
            frame.frame, frame.shot, frame.camera.id, frame.camera.version
        );
        label(&mut cv, size, &head, 8.0 * m.u, y, INK);
        y += line_h;
        label(&mut cv, size * 0.85, &frame.take, 8.0 * m.u, y, "#4a5a63");
        // Pha chân theo diễn viên: chỉ các pha đang ép khóa.
        let mut phases: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for s in frame.supports.iter().filter(|s| s.enforced) {
            phases
                .entry(s.actor.as_str())
                .or_default()
                .push(format!("{}:{}", s.side.suffix(), part_label(s.part)));
        }
        for (actor, list) in &phases {
            y += line_h;
            let s = format!("chân trụ {actor}: {}", list.join(" "));
            label(&mut cv, size * 0.85, &s, 8.0 * m.u, y, "#2c5f7c");
        }
        for a in &frame.actors {
            for (chain, l) in &a.limbs {
                if let Some(kind) = &l.infeasible {
                    y += line_h;
                    let s = format!(
                        "vô nghiệm {} {chain}: {kind} thiếu {:.3} m",
                        a.id,
                        l.shortfall.unwrap_or(0.0)
                    );
                    label(&mut cv, size * 0.85, &s, 8.0 * m.u, y, ERROR);
                }
            }
        }
    }
    Ok(cv.pm)
}

/// [`diagram`] rồi mã hóa PNG.
pub fn diagram_png(frame: &ShotFrame, opts: &DiagramOptions) -> Result<Vec<u8>, String> {
    diagram(frame, opts)?
        .encode_png()
        .map_err(|e| format!("Không mã hóa được PNG sơ đồ: {e}"))
}

/// Bảng sơ đồ: mỗi ô là [`diagram`] của một khung ở kích thước `cell`, xếp theo hàng với
/// `columns` cột (mặc định `ceil(√n)`). Ô cách nhau 2 px nền xám.
pub fn contact_sheet(
    frames: &[ShotFrame],
    cell: (u32, u32),
    columns: Option<usize>,
) -> Result<Pixmap, String> {
    if frames.is_empty() {
        return Err("Bảng sơ đồ cần ít nhất một khung".to_string());
    }
    check_size(cell.0, cell.1)?;
    let cols = columns
        .unwrap_or_else(|| (frames.len() as f64).sqrt().ceil() as usize)
        .clamp(1, frames.len());
    let rows = frames.len().div_ceil(cols);
    let gap = 2u32;
    let width = cols as u32 * (cell.0 + gap) + gap;
    let height = rows as u32 * (cell.1 + gap) + gap;
    let mut sheet = Pixmap::new(width, height).ok_or("Bảng sơ đồ quá lớn")?;
    sheet.fill(color("#8a969c"));
    let opts = DiagramOptions {
        width: cell.0,
        height: cell.1,
        labels: true,
    };
    for (i, f) in frames.iter().enumerate() {
        let img = diagram(f, &opts)?;
        let x = gap + (i % cols) as u32 * (cell.0 + gap);
        let y = gap + (i / cols) as u32 * (cell.1 + gap);
        sheet.draw_pixmap(
            x as i32,
            y as i32,
            img.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    Ok(sheet)
}

/// [`contact_sheet`] rồi mã hóa PNG.
pub fn contact_sheet_png(
    frames: &[ShotFrame],
    cell: (u32, u32),
    columns: Option<usize>,
) -> Result<Vec<u8>, String> {
    contact_sheet(frames, cell, columns)?
        .encode_png()
        .map_err(|e| format!("Không mã hóa được PNG bảng sơ đồ: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_hybrid::fixture::scenes::{t03_handoff, Proportions};
    use studio_hybrid::model::ImageSize;
    use studio_hybrid::projection::{project_shots, ProjectOptions};
    use studio_hybrid::solve::solve_take;

    fn frames(size: (u32, u32)) -> Vec<ShotFrame> {
        let s = t03_handoff(&Proportions::ink_tall()).unwrap();
        let lib = s.library();
        let sol = solve_take(&lib, &s.take, s.take.range, s.take.fps).unwrap();
        let opts = ProjectOptions {
            image: Some(ImageSize {
                width: size.0,
                height: size.1,
            }),
        };
        project_shots(&lib, &s.take, &sol, &s.shots, &opts).unwrap()
    }

    fn rgba_at(pm: &Pixmap, p: [f64; 2]) -> [u8; 4] {
        let c = pm
            .pixel(p[0].floor() as u32, p[1].floor() as u32)
            .unwrap()
            .demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    #[test]
    fn diagram_is_byte_deterministic_and_marks_the_locked_grips() {
        let fr = frames(DEFAULT_SIZE);
        let f = &fr[40];
        let a = diagram_png(f, &DiagramOptions::default()).unwrap();
        let b = diagram_png(f, &DiagramOptions::default()).unwrap();
        assert_eq!(a, b, "cùng khung, cùng tùy chọn phải cùng byte");
        let pm = diagram(f, &DiagramOptions::default()).unwrap();
        assert_eq!((pm.width(), pm.height()), DEFAULT_SIZE);
        // Tâm chấm của tiếp xúc khóa là màu vàng của bản demo.
        let grip = f.contact("grip.B").unwrap().source_at.px.unwrap();
        assert_eq!(rgba_at(&pm, grip), [0xff, 0xb4, 0x38, 0xff]);
        // Tâm hộp nằm trong vùng tô của hộp (không bị xương hay chấm che ở khung này).
        let other = diagram(&fr[10], &DiagramOptions::default()).unwrap();
        let center = fr[10].prop("box").unwrap().center.px.unwrap();
        assert_eq!(rgba_at(&other, center), [0xff, 0xe1, 0xac, 0xff]);
        assert_ne!(a, diagram_png(&fr[41], &DiagramOptions::default()).unwrap());
    }

    #[test]
    fn sizes_are_checked_and_scaled_from_the_projected_image() {
        assert!(check_size(1920, 1080).is_ok());
        assert!(check_size(1921, 1080).is_err());
        assert!(check_size(960, 1081).is_err());
        assert!(check_size(8, 8).is_err());
        let fr = frames((1920, 1080));
        // Chiếu ở 1080p, vẽ ở 960×540: tọa độ co một nửa.
        let pm = diagram(&fr[40], &DiagramOptions::default()).unwrap();
        let grip = fr[40].contact("grip.B").unwrap().source_at.px.unwrap();
        assert_eq!(rgba_at(&pm, [grip[0] / 2.0, grip[1] / 2.0]), [0xff, 0xb4, 0x38, 0xff]);
        let big = DiagramOptions {
            width: 1920,
            height: 1080,
            labels: false,
        };
        let pm = diagram(&fr[40], &big).unwrap();
        assert_eq!((pm.width(), pm.height()), (1920, 1080));
    }

    #[test]
    fn root_to_hips_link_is_not_drawn_as_a_third_leg() {
        let fr = frames(DEFAULT_SIZE);
        for f in [&fr[10], &fr[60], &fr[90]] {
            let pm = diagram(f, &DiagramOptions::default()).unwrap();
            for a in &f.actors {
                let (Some(root), Some(hips)) = (a.bones.get("root"), a.bones.get("hips")) else {
                    panic!("rig thử phải có root và hips");
                };
                assert_eq!(hips.parent.as_deref(), Some("root"));
                let (Some(p), Some(q)) = (root.at.px, hips.at.px) else {
                    continue;
                };
                // Điểm 1/3 từ root lên hips: nằm giữa hai chân, không thuộc xương nào.
                let mid = [p[0] + (q[0] - p[0]) / 3.0, p[1] + (q[1] - p[1]) / 3.0];
                if mid[0] < 0.0 || mid[1] < 0.0 || mid[0] >= 960.0 || mid[1] >= 540.0 {
                    continue;
                }
                let c = rgba_at(&pm, mid);
                assert_ne!(c, [0x89, 0xd1, 0xbc, 0xff], "khung {} {}", f.frame, a.id);
                assert_ne!(c, [0xa2, 0xc3, 0xeb, 0xff], "khung {} {}", f.frame, a.id);
            }
        }
    }

    #[test]
    fn contact_sheet_tiles_frames_deterministically() {
        let fr = frames((480, 270));
        let pick: Vec<ShotFrame> = [0usize, 36, 47, 48, 74, 95]
            .iter()
            .map(|&i| fr[i].clone())
            .collect();
        let a = contact_sheet_png(&pick, (240, 135), None).unwrap();
        assert_eq!(a, contact_sheet_png(&pick, (240, 135), None).unwrap());
        let pm = contact_sheet(&pick, (240, 135), None).unwrap();
        // 6 khung → 3 cột × 2 hàng, khe 2 px.
        assert_eq!((pm.width(), pm.height()), (3 * 242 + 2, 2 * 137 + 2));
        assert!(contact_sheet(&[], (240, 135), None).is_err());
        assert!(contact_sheet(&pick, (4000, 135), None).is_err());
    }
}
