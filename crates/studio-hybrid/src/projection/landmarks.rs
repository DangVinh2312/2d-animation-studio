//! Tệp mốc trung lập cho công cụ ngoài (đối chiếu Blender ở M0/M1, E05).
//!
//! [`export_landmarks`] dựng một tài liệu JSON từ các khung đã chiếu ([`ShotFrame`]); mỗi khung có
//! thể được chiếu qua nhiều camera (ví dụ hai camera của hai shot tại cùng khung 0/36/47/48/74/95).
//!
//! # Lược đồ `studio-hybrid/landmarks@1`
//!
//! ```text
//! {
//!   "schema": "studio-hybrid/landmarks@1",
//!   "take": "t03-ink_tall@1",            // id@version của take đã giải
//!   "scene": "handoff" | null,           // sceneId v5 nếu xuất theo cảnh
//!   "conventions": {                     // chuỗi mô tả, cố định
//!     "world": "...", "camera": "...", "pixel": "...", "quaternion": "..."
//!   },
//!   "cameras": [{                        // nội tham, một mục cho mỗi (id, version, kích thước ảnh)
//!     "id": "s01.camera", "version": 1, "shot": "s01",
//!     "kind": "orthographic" | "perspective",
//!     "image": {"width": 1920, "height": 1080},
//!     "near": 0.1, "far": 30.0,
//!     "orthographic": {"height": m, "orthoScale": m} | null,
//!     "perspective": {"fx": px, "fy": px, "cx": px, "cy": px, "sensorWidthMm": 36,
//!                     "lensMm": mm, "shiftX": .., "shiftY": .., "squarePixels": bool} | null
//!   }],
//!   "frames": [{
//!     "frame": 36, "tick": 72000,
//!     "world": {"<mốc>": [x, y, z], ...},   // mét, hệ thế giới
//!     "views": [{
//!       "camera": "s01.camera", "version": 1, "shot": "s01",
//!       "position": [x, y, z],              // biến đổi thế giới của camera tại tick
//!       "quaternionXyzw": [x, y, z, w],
//!       "pixels": {"<mốc>": [u, v] | null}, // null: không chiếu được
//!       "depth": {"<mốc>": d | null},       // −z trong hệ camera (mét)
//!       "heightPx": {"<diễn viên>": h | null},
//!       "tolerancePx": {"<diễn viên>": max(1, 0.003h)}
//!     }]
//!   }]
//! }
//! ```
//!
//! Tên mốc: `<diễn viên>/bone/<khớp>`, `<diễn viên>/socket/<socket>`, `<vật>/center`,
//! `<vật>/corner/<i>` (bit 0/1/2 của `i` chọn dấu `+` cho x/y/z của hộp va chạm trong hệ vật) và
//! `<vật>/socket/<socket>`. Các map mốc sắp theo tên mốc, khung theo số khung, camera theo
//! `(id, version, kích thước ảnh)`; cùng đầu vào cho cùng byte.
//!
//! Quy đổi sang Blender (hệ tay phải, Z lên như Rust; camera Blender cũng nhìn −Z cục bộ, +Y cục bộ
//! là trên ảnh nên `quaternionXyzw` dùng thẳng, chỉ đổi thứ tự sang `wxyz` của
//! `rotation_quaternion`):
//!
//! - Trực giao: `type = 'ORTHO'`, `ortho_scale = orthoScale = height · max(W, H) / H`
//!   (`sensor_fit = 'AUTO'`), `clip_start = near`, `clip_end = far`.
//! - Phối cảnh: `sensor_fit = 'HORIZONTAL'`, `sensor_width = 36`, `lens = fx · 36 / W`,
//!   `shift_x = (W/2 − cx) / W`, `shift_y = (cy − H/2) / W` (với `HORIZONTAL`, Blender đo shift theo
//!   bề rộng ảnh, kể cả ảnh dọc); chỉ đúng khi `squarePixels` (`fx = fy`).
//! - Pixel: từ `world_to_camera_view` (gốc dưới-trái, chuẩn hóa) thì `u = x·W`, `v = (1 − y)·H`.
use super::{Landmark, ShotFrame};
use crate::model::Projection;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Tên lược đồ của tệp mốc.
pub const LANDMARKS_SCHEMA: &str = "studio-hybrid/landmarks@1";
/// Khung mặc định cho đối chiếu (M0: pose ở 0/36/47/48/74/95).
pub const DEFAULT_LANDMARK_FRAMES: [i64; 6] = [0, 36, 47, 48, 74, 95];
/// Bề rộng cảm biến quy ước khi đổi `fx` sang tiêu cự (mm).
pub const SENSOR_WIDTH_MM: f64 = 36.0;

fn points(frame: &ShotFrame) -> BTreeMap<String, Landmark> {
    let mut out = BTreeMap::new();
    for a in &frame.actors {
        for (id, b) in &a.bones {
            out.insert(format!("{}/bone/{id}", a.id), b.at);
        }
        for (id, s) in &a.sockets {
            out.insert(format!("{}/socket/{id}", a.id), s.at);
        }
    }
    for p in &frame.props {
        out.insert(format!("{}/center", p.id), p.center);
        for (i, c) in p.corners.iter().enumerate() {
            out.insert(format!("{}/corner/{i}", p.id), *c);
        }
        for (id, s) in &p.sockets {
            out.insert(format!("{}/socket/{id}", p.id), *s);
        }
    }
    out
}

fn camera_intrinsics(frame: &ShotFrame) -> Value {
    let (w, h) = (frame.image.width as f64, frame.image.height as f64);
    let big = w.max(h);
    let (kind, near, far, ortho, persp) = match frame.camera.projection {
        Projection::Orthographic { height, near, far } => (
            "orthographic",
            near,
            far,
            json!({"height": height, "orthoScale": height * big / h}),
            Value::Null,
        ),
        Projection::Perspective {
            fx,
            fy,
            cx,
            cy,
            near,
            far,
        } => (
            "perspective",
            near,
            far,
            Value::Null,
            json!({
                "fx": fx, "fy": fy, "cx": cx, "cy": cy,
                "sensorWidthMm": SENSOR_WIDTH_MM,
                "lensMm": fx * SENSOR_WIDTH_MM / w,
                // `sensor_fit = HORIZONTAL`: Blender đo shift theo bề rộng W (`viewfac = winx`).
                "shiftX": (0.5 * w - cx) / w,
                "shiftY": (cy - 0.5 * h) / w,
                "squarePixels": fx == fy,
            }),
        ),
    };
    json!({
        "id": frame.camera.id,
        "version": frame.camera.version,
        "shot": frame.shot,
        "kind": kind,
        "image": {"width": frame.image.width, "height": frame.image.height},
        "near": near,
        "far": far,
        "orthographic": ortho,
        "perspective": persp,
    })
}

/// Dựng tài liệu `studio-hybrid/landmarks@1` (xem lược đồ ở đầu module). Các khung được nhóm theo
/// số khung; mốc thế giới lấy từ lần chiếu đầu tiên của khung đó (mọi camera chiếu cùng một lời
/// giải nên mốc thế giới như nhau).
pub fn export_landmarks(frames: &[ShotFrame], scene: Option<&str>) -> Value {
    let mut cameras: BTreeMap<(String, u32, u32, u32), Value> = BTreeMap::new();
    let mut by_frame: BTreeMap<i64, Vec<&ShotFrame>> = BTreeMap::new();
    for f in frames {
        cameras
            .entry((
                f.camera.id.clone(),
                f.camera.version,
                f.image.width,
                f.image.height,
            ))
            .or_insert_with(|| camera_intrinsics(f));
        by_frame.entry(f.frame).or_default().push(f);
    }
    let mut out_frames = Vec::new();
    for (frame, views) in &by_frame {
        let world: Map<String, Value> = points(views[0])
            .into_iter()
            .map(|(k, l)| (k, json!(l.world)))
            .collect();
        let mut out_views = Vec::new();
        for v in views {
            let mut pixels = Map::new();
            let mut depth = Map::new();
            for (k, l) in points(v) {
                pixels.insert(k.clone(), json!(l.px));
                depth.insert(k, json!(l.depth));
            }
            let height: Map<String, Value> = v
                .actors
                .iter()
                .map(|a| (a.id.clone(), json!(a.height_px)))
                .collect();
            let tolerance: Map<String, Value> = v
                .actors
                .iter()
                .map(|a| (a.id.clone(), json!(a.tolerance_px)))
                .collect();
            out_views.push(json!({
                "camera": v.camera.id,
                "version": v.camera.version,
                "shot": v.shot,
                "position": v.camera.transform.translation,
                "quaternionXyzw": v.camera.transform.rotation,
                "pixels": pixels,
                "depth": depth,
                "heightPx": height,
                "tolerancePx": tolerance,
            }));
        }
        out_frames.push(json!({
            "frame": frame,
            "tick": views[0].tick,
            "world": world,
            "views": out_views,
        }));
    }
    json!({
        "schema": LANDMARKS_SCHEMA,
        "take": frames.first().map(|f| f.take.clone()),
        "scene": scene,
        "conventions": {
            "world": "Hệ tay phải, mét, Z lên, nhân vật nghỉ nhìn +Y, +X là bên phải cơ thể",
            "camera": "Camera nhìn −Z cục bộ, +Y cục bộ là phía trên ảnh (giống camera Blender)",
            "pixel": "Tọa độ liên tục, gốc trên-trái, Y xuống; tâm pixel (i, j) là (i + 0.5, j + 0.5); độ sâu là −z camera",
            "quaternion": "Thứ tự [x, y, z, w]; Blender rotation_quaternion dùng (w, x, y, z)",
        },
        "cameras": cameras.into_values().collect::<Vec<_>>(),
        "frames": out_frames,
    })
}

/// So mốc ảnh của hai lần chiếu cùng khung, cùng camera (ví dụ mốc của Rust với mốc Blender đã
/// đọc về, hoặc dữ liệu bị cài lỗi trong test).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PixelDiff {
    /// Số cặp mốc đã so (chiếu được ở cả hai bên).
    pub compared: usize,
    /// Mốc chiếu được ở `expected` nhưng thiếu hoặc không chiếu được ở `actual`.
    pub missing: usize,
    pub max_px: f64,
    /// Phân vị 95 theo thứ hạng gần nhất `ceil(0,95·n)`.
    pub p95_px: f64,
    /// `(khung, camera, mốc)` có sai lệch lớn nhất (lần đầu đạt).
    pub worst: Option<(i64, String, String)>,
    /// Số mốc vượt ngưỡng `max(1 px, 0,003h)` của diễn viên mang mốc (đạo cụ: ngưỡng nhỏ nhất
    /// của các diễn viên trong khung), cộng số mốc thiếu.
    pub failures: usize,
}

impl PixelDiff {
    /// Không mốc nào vượt ngưỡng hay bị thiếu.
    pub fn passes(&self) -> bool {
        self.failures == 0 && self.compared > 0
    }
}

/// So mốc ảnh của `actual` với `expected`, ghép theo `(khung, camera.id, kích thước ảnh)` và tên
/// mốc như trong lược đồ `landmarks@1`.
pub fn diff_pixels(expected: &[ShotFrame], actual: &[ShotFrame]) -> PixelDiff {
    let key = |f: &ShotFrame| (f.frame, f.camera.id.clone(), f.image.width, f.image.height);
    let index: BTreeMap<_, &ShotFrame> = actual.iter().map(|f| (key(f), f)).collect();
    let mut errors: Vec<f64> = Vec::new();
    let mut worst: Option<(f64, (i64, String, String))> = None;
    let (mut missing, mut failures) = (0usize, 0usize);
    for e in expected {
        let theirs = index.get(&key(e)).map(|f| points(f)).unwrap_or_default();
        let floor = e
            .actors
            .iter()
            .map(|a| a.tolerance_px)
            .reduce(f64::min)
            .unwrap_or(super::LANDMARK_PX_MIN);
        for (name, mine) in points(e) {
            let Some(p) = mine.px else {
                continue;
            };
            let Some(q) = theirs.get(&name).and_then(|l| l.px) else {
                missing += 1;
                failures += 1;
                continue;
            };
            let err = (p[0] - q[0]).hypot(p[1] - q[1]);
            let owner = name.split('/').next().unwrap_or("");
            let tol = e.actor(owner).map_or(floor, |a| a.tolerance_px);
            if err.is_nan() || err > tol {
                failures += 1;
            }
            if worst.as_ref().is_none_or(|(w, _)| err > *w) {
                worst = Some((err, (e.frame, e.camera.id.clone(), name.clone())));
            }
            errors.push(err);
        }
    }
    let mut sorted = errors.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p95 = if sorted.is_empty() {
        0.0
    } else {
        sorted[((0.95 * sorted.len() as f64).ceil() as usize).max(1) - 1]
    };
    PixelDiff {
        compared: errors.len(),
        missing,
        max_px: worst.as_ref().map_or(0.0, |w| w.0),
        p95_px: p95,
        worst: worst.map(|w| w.1),
        failures,
    }
}
