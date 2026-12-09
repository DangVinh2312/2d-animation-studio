//! Hình cuối của chế độ hybrid (M2 bước III, E07): biến dạng tranh theo khung đã chiếu, ghép lớp
//! theo kế hoạch chọn tranh, vẽ nét vector, xuất `final / ink / alpha / region / depth` và đo các
//! phép kiểm trên điểm ảnh. Tất định: cùng đầu vào cho cùng byte (không phụ thuộc số luồng).
//!
//! # Ghép lớp
//!
//! Kế hoạch ([`PlanFrame::layers`]) cho thứ tự vẽ, dưới trước. Các lớp liền nhau cùng
//! `(thực thể, vùng, bề mặt)` được gom thành một **bề mặt**: lớp tô (`fill`/`line`) được kéo theo
//! lưới (mỗi tam giác một affine, lấy mẫu song tuyến trên màu nhân sẵn alpha, phép "over"), lớp
//! `mask` nhân alpha của bề mặt, nét của lớp vẽ ngay sau phần tô của lớp đó. Bề mặt được ghép
//! "over" lên ảnh khi đổi bề mặt. Biên chung của hai tam giác dùng hàm cạnh tính theo cặp đỉnh có
//! chỉ số tăng dần nên một tâm điểm ảnh trên biên thuộc đúng một tam giác (không nứt, không phủ
//! hai lần).
//!
//! Nét: hợp của các hình thang giữa hai mẫu liền nhau (nửa bề rộng ở mỗi mẫu) và đĩa tròn ở hai
//! đầu và ở mẫu đổi hướng > 10°, tô bằng tiny-skia (`Winding`, khử răng cưa); mọi đa giác cùng
//! chiều nên hợp không bị khoét lỗ. Nét `inner` chỉ vẽ khi nhóm có trong `Style.innerAllowed`.
//! Màu mực lấy từ `Style.inkColor`.
//!
//! Vùng `NEED_DRAWING` (không có tranh) vẽ chỗ giữ màu hồng sẫm dọc các xương của vùng, mã vùng
//! [`PLACEHOLDER_ID`].
//!
//! # Tệp xuất
//!
//! - `final.png`: RGBA 8 bit, alpha thẳng, nền trong suốt.
//! - `ink.png`: RGBA 8 bit, chỉ phần mực còn thấy (bị bề mặt phía trên che thì mất).
//! - `alpha.png`: xám 8 bit = alpha của `final`.
//! - `region.png`: RGBA 8 bit, `R = id & 0xFF`, `G = id >> 8`, `B = 0`, `A = 255`; `id` theo
//!   [`Legend`] (0 = nền) ở điểm ảnh mà bề mặt trên cùng phủ ≥ 50%.
//! - `depth.png`: xám **16 bit** = độ sâu camera tính bằng **milimét** (0 = không có dữ liệu, kẹp
//!   65535): độ sâu hình học nội suy dọc khung xương 2D, KHÔNG cộng `depthBiasM`.
//!
//! # Phép kiểm trên điểm ảnh
//!
//! - `ALPHA_HOLE`: lỗ trong suốt kín (alpha < 0,5) của một bề mặt, diện tích trong
//!   `[max(4, π(0,5w)²), (0,05h)²]`, trọng tâm cách một khớp trong của tranh ≤ `0,04h`.
//! - `LAYER_ORDER_DEPTH_CONFLICT`: bề mặt A vẽ đè bề mặt B trên ≥ `max(16, (0,01h)²)` điểm ảnh
//!   trong khi độ sâu hình học của vùng A xa hơn của B quá `0,02H`, không cùng vùng, không có luật
//!   `layerOrder` của shot hay luật ngón nắm cho phép.
//! - `ALPHA_FRINGE`: trong bộ đệm của TỪNG bề mặt (trước khi ghép), điểm ảnh mép
//!   (0,1 < α < 0,9) sáng hơn điểm phủ (α ≥ 0,5) sáng nhất của bề mặt đó trong ô 5×5 quanh nó
//!   quá 0,2 về độ chói (màu đã chia alpha; ngưỡng v1 tự đặt, không có trong bảng ngưỡng): viền
//!   sáng hiện ra khi ghép lên nền tối (lỗi alpha thẳng/nhân sẵn, tô tràn ra ngoài nét viền). Mép
//!   giữa hai bề mặt khác nhau không tính.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};
use studio_hybrid::art::check::{RenderLedger, RENDER_CHECKS};
use studio_hybrid::art::curve::{self, P2};
use studio_hybrid::art::deform::{prepare, Prepared};
use studio_hybrid::art::ink::inner_joints;
use studio_hybrid::art::plan::PlanFrame;
use studio_hybrid::art::png::{decode_rgba8, enclosed_holes, encode_gray, encode_rgba8, Rgba8};
use studio_hybrid::art::posed::{drawing_of, stroke_drawn, PosedFrame, PosedRegion, JOINT_BAND_RATIO_H};
use studio_hybrid::art::raster::parse_hex;
use studio_hybrid::ids::Digest;
use studio_hybrid::issue::{codes, Issue};
use studio_hybrid::library::Library;
use studio_hybrid::model::{Drawing, HybridShot, LayerKind, Take};
use studio_hybrid::projection::ShotFrame;
use studio_hybrid::validate::checks;
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

/// Phiên bản bộ dựng hình cuối (đi vào khóa cache).
///
/// `@3`: nêm khép ở mọi đỉnh trong của nét (trước chỉ có đĩa khi góc quay > 10°, để hở khe hình nêm
/// ở góc quay 1–10°: vạch sáng cắt ngang nét).
pub const FINAL_RENDER_VERSION: &str = "hybrid-final@3";
/// Mã vùng của chỗ giữ `NEED_DRAWING`.
pub const PLACEHOLDER_ID: u16 = 0xFFFF;
/// Màu chỗ giữ.
pub const PLACEHOLDER_RGB: [u8; 3] = [214, 0, 147];
/// Độ chênh độ chói tối đa của viền mép alpha.
pub const FRINGE_MAX: f64 = 0.2;
/// Độ chênh độ sâu (phần `H`) tối thiểu để coi là đè sai thứ tự.
pub const DEPTH_CONFLICT_RATIO_H: f64 = 0.02;
/// Góc đổi hướng (độ) từ đó thêm đĩa tròn ở mẫu nét (mối tròn). Dưới góc này, mối giữa hai hình
/// thang liền nhau được khép bằng nêm tam giác ở cả hai phía (xem [`push_stroke_path`]).
const TURN_DISC_DEG: f64 = 10.0;

/// Các ảnh xuất được.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outputs {
    pub final_rgba: bool,
    pub ink: bool,
    pub alpha: bool,
    pub region: bool,
    pub depth: bool,
}

impl Outputs {
    pub const ALL: Outputs = Outputs {
        final_rgba: true,
        ink: true,
        alpha: true,
        region: true,
        depth: true,
    };

    /// Đọc danh sách `final,ink,alpha,region,depth` (nhận `regions`).
    pub fn parse(s: &str) -> Result<Outputs, String> {
        let mut o = Outputs {
            final_rgba: false,
            ink: false,
            alpha: false,
            region: false,
            depth: false,
        };
        for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            match part {
                "final" => o.final_rgba = true,
                "ink" => o.ink = true,
                "alpha" => o.alpha = true,
                "region" | "regions" => o.region = true,
                "depth" => o.depth = true,
                other => {
                    return Err(format!(
                        "--layers chỉ nhận final, ink, alpha, region, depth (nhận: {other})"
                    ))
                }
            }
        }
        if o == (Outputs { final_rgba: false, ink: false, alpha: false, region: false, depth: false }) {
            return Err("--layers rỗng".to_string());
        }
        Ok(o)
    }

    pub fn names(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        for (on, n) in [
            (self.final_rgba, "final"),
            (self.ink, "ink"),
            (self.alpha, "alpha"),
            (self.region, "region"),
            (self.depth, "depth"),
        ] {
            if on {
                v.push(n);
            }
        }
        v
    }
}

// =============================================================================================
// Tranh đã nạp

/// Lớp điểm ảnh đã giải mã, RGBA nhân sẵn alpha.
#[derive(Debug, Clone)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub premul: Vec<u8>,
}

impl Texture {
    fn from_rgba(img: &Rgba8) -> Texture {
        let mut premul = img.data.clone();
        for px in premul.chunks_exact_mut(4) {
            let a = px[3] as u32;
            for c in &mut px[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
        Texture {
            width: img.width,
            height: img.height,
            premul,
        }
    }

    fn alpha_at(&self, x: i64, y: i64) -> u8 {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return 0;
        }
        self.premul[(y as usize * self.width as usize + x as usize) * 4 + 3]
    }

    /// Lấy mẫu song tuyến tại tọa độ liên tục (tâm texel ở `+0,5`), RGBA nhân sẵn trong `[0, 1]`.
    fn sample(&self, p: P2) -> [f32; 4] {
        let x = p[0] - 0.5;
        let y = p[1] - 0.5;
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = (x - x0) as f32;
        let fy = (y - y0) as f32;
        let (x0, y0) = (x0 as i64, y0 as i64);
        let mut out = [0f32; 4];
        for (dx, dy, w) in [
            (0, 0, (1.0 - fx) * (1.0 - fy)),
            (1, 0, fx * (1.0 - fy)),
            (0, 1, (1.0 - fx) * fy),
            (1, 1, fx * fy),
        ] {
            if w == 0.0 {
                continue;
            }
            let (xx, yy) = (x0 + dx, y0 + dy);
            if xx < 0 || yy < 0 || xx >= self.width as i64 || yy >= self.height as i64 {
                continue;
            }
            let i = (yy as usize * self.width as usize + xx as usize) * 4;
            for c in 0..4 {
                out[c] += w * self.premul[i + c] as f32 / 255.0;
            }
        }
        out
    }
}

/// Tranh đã dựng sẵn cho hình cuối: dữ liệu vector ([`Prepared`]) và lớp điểm ảnh.
#[derive(Debug, Clone, Default)]
pub struct ArtCache {
    pub prepared: BTreeMap<String, Prepared>,
    /// `(id@version tranh, ID lớp)` → lớp điểm ảnh.
    pub textures: BTreeMap<(String, String), Texture>,
    /// Tranh không dựng được (thiếu lưới, PNG hỏng…).
    pub issues: Vec<Issue>,
}

/// Nạp và dựng sẵn các tranh `ids` (`id@version`). `load` trả byte của một đối tượng theo digest.
/// Tam giác thấy được: có ít nhất một trong 7 điểm mẫu (3 đỉnh, 3 trung điểm cạnh, trọng tâm) rơi
/// vào điểm ảnh có alpha ≥ 128 ở một lớp tô.
pub fn prepare_art(
    lib: &Library,
    ids: &BTreeSet<String>,
    load: &dyn Fn(&Digest) -> Result<Vec<u8>, Issue>,
) -> ArtCache {
    let mut cache = ArtCache::default();
    for id in ids {
        let Some(d) = drawing_of(lib, id) else {
            cache.issues.push(
                Issue::block(codes::OBJECT_MISSING, "Tranh đã chọn không có trong thư viện").id(id.clone()),
            );
            continue;
        };
        let mut prep = match prepare(d) {
            Ok(p) => p,
            Err(mut e) => {
                cache.issues.append(&mut e);
                continue;
            }
        };
        let mut fills: Vec<String> = Vec::new();
        for l in &d.layers {
            let Some(dg) = &l.pixels else {
                continue;
            };
            let img = load(dg).and_then(|b| decode_rgba8(&b));
            match img {
                Ok(img) => {
                    if l.kind != LayerKind::Mask {
                        fills.push(l.id.clone());
                    }
                    cache
                        .textures
                        .insert((id.clone(), l.id.clone()), Texture::from_rgba(&img));
                }
                Err(e) => cache.issues.push(e.ids([id.clone(), l.id.clone()])),
            }
        }
        if let Some(mesh) = &d.mesh {
            let texs: Vec<&Texture> = fills
                .iter()
                .filter_map(|l| cache.textures.get(&(id.clone(), l.clone())))
                .collect();
            for (t, tri) in mesh.triangles.iter().enumerate() {
                let p = tri.map(|k| mesh.vertices[k as usize].rest);
                let mut pts = vec![p[0], p[1], p[2]];
                for k in 0..3 {
                    pts.push(curve::scale(curve::add(p[k], p[(k + 1) % 3]), 0.5));
                }
                pts.push(curve::scale(curve::add(curve::add(p[0], p[1]), p[2]), 1.0 / 3.0));
                // Đa số (≥ 4/7 điểm mẫu: 3 đỉnh, 3 trung điểm cạnh, trọng tâm) phải phủ trên một
                // lớp tô: tam giác bắc qua khe trống (giữa hai chân) chỉ chạm tranh ở đỉnh nên không
                // tính là thấy được, dù đỉnh nằm trên nét.
                let seen = texs.iter().any(|tx| {
                    pts.iter()
                        .filter(|q| tx.alpha_at(q[0].floor() as i64, q[1].floor() as i64) >= 128)
                        .count()
                        >= 4
                });
                if let Some(v) = prep.visible.get_mut(t) {
                    *v = seen;
                }
            }
        }
        cache.prepared.insert(id.clone(), prep);
    }
    cache
}

// =============================================================================================
// Chú giải mã vùng

/// Một mục chú giải của `region.png`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendEntry {
    pub id: u16,
    pub entity: String,
    pub region: String,
    pub surface: String,
}

/// Chú giải ổn định: mọi `(thực thể, vùng, bề mặt)` mà thư viện có thể vẽ cho các thực thể của
/// take, sắp tăng dần, đánh số từ 1.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Legend {
    pub entries: Vec<LegendEntry>,
}

impl Legend {
    pub fn of(lib: &Library, take: &Take) -> Legend {
        let mut keys: BTreeSet<(String, String, String)> = BTreeSet::new();
        let mut owners: Vec<(String, String)> = take
            .actors
            .iter()
            .map(|a| (a.id.clone(), a.character.to_string()))
            .collect();
        owners.extend(take.props.iter().map(|p| (p.id.clone(), p.prop.to_string())));
        for (entity, owner) in owners {
            for d in lib.drawings.iter().filter(|d| d.owner.to_string() == owner) {
                for l in &d.layers {
                    keys.insert((entity.clone(), d.region.clone(), l.surface.clone()));
                }
            }
        }
        Legend {
            entries: keys
                .into_iter()
                .enumerate()
                .map(|(i, (entity, region, surface))| LegendEntry {
                    id: (i + 1).min(PLACEHOLDER_ID as usize - 1) as u16,
                    entity,
                    region,
                    surface,
                })
                .collect(),
        }
    }

    pub fn id(&self, entity: &str, region: &str, surface: &str) -> u16 {
        self.entries
            .iter()
            .find(|e| e.entity == entity && e.region == region && e.surface == surface)
            .map_or(0, |e| e.id)
    }

    pub fn entry(&self, id: u16) -> Option<&LegendEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn to_json(&self) -> Value {
        let mut list: Vec<Value> = self
            .entries
            .iter()
            .map(|e| {
                json!({"id": e.id, "entity": e.entity, "region": e.region, "surface": e.surface})
            })
            .collect();
        list.push(json!({"id": PLACEHOLDER_ID, "entity": null, "region": "NEED_DRAWING", "surface": null}));
        json!({
            "encoding": "R = id & 0xFF, G = id >> 8, B = 0, A = 255; id 0 = nền",
            "entries": list,
        })
    }
}

// =============================================================================================
// Sự kiện đo trên điểm ảnh (lưu được vào cache)

/// Một sự kiện đo của phép kiểm trên điểm ảnh tại một khung.
#[derive(Debug, Clone, PartialEq)]
pub enum PixelEvent {
    Examine {
        check: String,
        n: usize,
    },
    Sample {
        check: String,
        metric: String,
        unit: String,
        threshold: Option<f64>,
        value: f64,
    },
    Finding {
        check: String,
        value: f64,
        issue: Issue,
    },
}

fn static_check(name: &str) -> Option<&'static str> {
    RENDER_CHECKS.iter().map(|(n, _)| *n).find(|n| *n == name)
}

fn static_unit(unit: &str) -> &'static str {
    match unit {
        "px" => "px",
        "ratio" => "ratio",
        "H" => "H",
        "luma" => "luma",
        "pairs" => "pairs",
        "w" => "w",
        _ => "",
    }
}

impl PixelEvent {
    pub fn to_json(&self) -> Value {
        match self {
            PixelEvent::Examine { check, n } => json!({"examine": check, "n": n}),
            PixelEvent::Sample {
                check,
                metric,
                unit,
                threshold,
                value,
            } => json!({"sample": check, "metric": metric, "unit": unit, "threshold": threshold, "value": value}),
            PixelEvent::Finding { check, value, issue } => {
                json!({"finding": check, "value": value, "issue": serde_json::to_value(issue).unwrap_or(Value::Null)})
            }
        }
    }

    pub fn from_json(v: &Value) -> Option<PixelEvent> {
        if let Some(c) = v.get("examine").and_then(Value::as_str) {
            return Some(PixelEvent::Examine {
                check: c.to_string(),
                n: v.get("n")?.as_u64()? as usize,
            });
        }
        if let Some(c) = v.get("sample").and_then(Value::as_str) {
            return Some(PixelEvent::Sample {
                check: c.to_string(),
                metric: v.get("metric")?.as_str()?.to_string(),
                unit: v.get("unit")?.as_str()?.to_string(),
                threshold: v.get("threshold").and_then(Value::as_f64),
                value: v.get("value")?.as_f64()?,
            });
        }
        let c = v.get("finding")?.as_str()?;
        Some(PixelEvent::Finding {
            check: c.to_string(),
            value: v.get("value")?.as_f64()?,
            issue: serde_json::from_value(v.get("issue")?.clone()).ok()?,
        })
    }
}

/// Ghi các sự kiện của khung `frame` vào sổ đo.
pub fn apply_events(ledger: &mut RenderLedger, frame: i64, events: &[PixelEvent]) {
    for e in events {
        match e {
            PixelEvent::Examine { check, n } => {
                if let Some(c) = static_check(check) {
                    ledger.examine(c, *n);
                }
            }
            PixelEvent::Sample {
                check,
                metric,
                unit,
                threshold,
                value,
            } => {
                if let Some(c) = static_check(check) {
                    ledger.sample(c, metric, static_unit(unit), *threshold, frame, *value);
                }
            }
            PixelEvent::Finding { check, value, issue } => {
                if let Some(c) = static_check(check) {
                    ledger.finding(c, frame, *value, issue.clone());
                }
            }
        }
    }
}

// =============================================================================================
// Bộ đệm

/// Ảnh của một khung.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameImages {
    pub frame: i64,
    pub shot: String,
    pub width: u32,
    pub height: u32,
    /// RGBA nhân sẵn, `[0, 1]`.
    pub color: Vec<[f32; 4]>,
    pub ink: Vec<[f32; 4]>,
    pub region: Vec<u16>,
    /// Mét; `NaN` là không có.
    pub depth: Vec<f32>,
}

impl FrameImages {
    fn new(frame: i64, shot: &str, width: u32, height: u32) -> FrameImages {
        let n = width as usize * height as usize;
        FrameImages {
            frame,
            shot: shot.to_string(),
            width,
            height,
            color: vec![[0.0; 4]; n],
            ink: vec![[0.0; 4]; n],
            region: vec![0; n],
            depth: vec![f32::NAN; n],
        }
    }

    fn to8(v: f32) -> u8 {
        (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
    }

    fn straight(buf: &[[f32; 4]], width: u32, height: u32) -> Rgba8 {
        let mut data = Vec::with_capacity(buf.len() * 4);
        for px in buf {
            let a = px[3].clamp(0.0, 1.0);
            if a <= 0.0 {
                data.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            for c in 0..3 {
                data.push(Self::to8(px[c] / a));
            }
            data.push(Self::to8(a));
        }
        Rgba8 {
            width,
            height,
            data,
        }
    }

    /// `final` dạng RGBA 8 bit alpha thẳng.
    pub fn final_rgba(&self) -> Rgba8 {
        Self::straight(&self.color, self.width, self.height)
    }

    pub fn ink_rgba(&self) -> Rgba8 {
        Self::straight(&self.ink, self.width, self.height)
    }

    pub fn alpha8(&self) -> Vec<u8> {
        self.color.iter().map(|p| Self::to8(p[3])).collect()
    }

    pub fn region_rgba(&self) -> Rgba8 {
        let mut data = Vec::with_capacity(self.region.len() * 4);
        for id in &self.region {
            data.extend_from_slice(&[(id & 0xFF) as u8, (id >> 8) as u8, 0, 255]);
        }
        Rgba8 {
            width: self.width,
            height: self.height,
            data,
        }
    }

    /// Độ sâu milimét, big-endian 16 bit.
    pub fn depth16(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.depth.len() * 2);
        for d in &self.depth {
            let mm = if d.is_finite() && *d > 0.0 {
                ((*d as f64) * 1000.0).round().clamp(1.0, 65535.0) as u16
            } else {
                0
            };
            out.extend_from_slice(&mm.to_be_bytes());
        }
        out
    }

    /// Mã hóa các ảnh đã chọn: `(tên tệp, byte)`, thứ tự cố định.
    pub fn encode(&self, outputs: Outputs) -> Result<Vec<(String, Vec<u8>)>, Issue> {
        let mut out = Vec::new();
        if outputs.final_rgba {
            out.push(("final.png".to_string(), encode_rgba8(&self.final_rgba(), true)?));
        }
        if outputs.ink {
            out.push(("ink.png".to_string(), encode_rgba8(&self.ink_rgba(), true)?));
        }
        if outputs.alpha {
            out.push((
                "alpha.png".to_string(),
                encode_gray(self.width, self.height, &self.alpha8(), false)?,
            ));
        }
        if outputs.region {
            out.push(("region.png".to_string(), encode_rgba8(&self.region_rgba(), true)?));
        }
        if outputs.depth {
            out.push((
                "depth.png".to_string(),
                encode_gray(self.width, self.height, &self.depth16(), true)?,
            ));
        }
        Ok(out)
    }
}

/// Bề mặt đang dựng (hộp con của ảnh).
struct Surface {
    x0: i64,
    y0: i64,
    w: usize,
    h: usize,
    color: Vec<[f32; 4]>,
    ink: Vec<f32>,
    depth: Vec<f32>,
}

impl Surface {
    fn new(bbox: [i64; 4]) -> Surface {
        let w = (bbox[2] - bbox[0]).max(0) as usize;
        let h = (bbox[3] - bbox[1]).max(0) as usize;
        Surface {
            x0: bbox[0],
            y0: bbox[1],
            w,
            h,
            color: vec![[0.0; 4]; w * h],
            ink: vec![0.0; w * h],
            depth: vec![f32::NAN; w * h],
        }
    }

    fn over(&mut self, i: usize, src: [f32; 4]) {
        let d = &mut self.color[i];
        let k = 1.0 - src[3];
        for c in 0..4 {
            d[c] = src[c] + d[c] * k;
        }
        self.ink[i] *= k;
    }
}

fn over(d: &mut [f32; 4], s: [f32; 4]) {
    let k = 1.0 - s[3];
    for c in 0..4 {
        d[c] = s[c] + d[c] * k;
    }
}

fn bbox_of(points: impl Iterator<Item = P2>, pad: f64, width: u32, height: u32) -> Option<[i64; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in points {
        if !(p[0].is_finite() && p[1].is_finite()) {
            continue;
        }
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    if !x0.is_finite() {
        return None;
    }
    let b = [
        ((x0 - pad).floor() as i64).max(0),
        ((y0 - pad).floor() as i64).max(0),
        ((x1 + pad).ceil() as i64).min(width as i64),
        ((y1 + pad).ceil() as i64).min(height as i64),
    ];
    (b[2] > b[0] && b[3] > b[1]).then_some(b)
}

/// Kéo lớp điểm ảnh `tex` theo lưới đã biến dạng vào bề mặt. `mask_only`: trả hệ số alpha thay vì
/// ghép màu.
fn warp_layer(surf: &mut Surface, d: &Drawing, r: &PosedRegion, tex: &Texture, mask: Option<&mut Vec<f32>>) {
    let Some(mesh) = &d.mesh else {
        return;
    };
    let canvas = [d.canvas.width as f64, d.canvas.height as f64];
    let v = &r.deformed.vertices;
    let z = &r.deformed.depths;
    let mut mask = mask;
    for tri in &mesh.triangles {
        let mut idx = tri.map(|k| k as usize);
        if idx.iter().any(|k| *k >= v.len()) {
            continue;
        }
        let area = curve::cross(curve::sub(v[idx[1]], v[idx[0]]), curve::sub(v[idx[2]], v[idx[0]]));
        if !area.is_finite() || area.abs() < 1e-12 {
            continue;
        }
        if area < 0.0 {
            idx.swap(1, 2);
        }
        let area = area.abs();
        let p = idx.map(|k| v[k]);
        let c = idx.map(|k| {
            let uv = mesh.vertices[k].uv;
            [uv[0] * canvas[0], uv[1] * canvas[1]]
        });
        let zz = idx.map(|k| z.get(k).copied().unwrap_or(f64::NAN));
        // Cạnh k đi từ idx[k] tới idx[(k+1)%3]; đối diện đỉnh (k+2)%3.
        let edges: Vec<(usize, usize, f64)> = (0..3)
            .map(|k| {
                let (a, b) = (idx[k], idx[(k + 1) % 3]);
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                (lo, hi, if a < b { 1.0 } else { -1.0 })
            })
            .collect();
        let bx0 = (p.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min).floor() as i64).max(surf.x0);
        let by0 = (p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min).floor() as i64).max(surf.y0);
        let bx1 = (p.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max).ceil() as i64)
            .min(surf.x0 + surf.w as i64);
        let by1 = (p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max).ceil() as i64)
            .min(surf.y0 + surf.h as i64);
        for y in by0..by1 {
            for x in bx0..bx1 {
                let q = [x as f64 + 0.5, y as f64 + 0.5];
                let mut lam = [0.0; 3];
                let mut inside = true;
                for (k, (lo, hi, s)) in edges.iter().enumerate() {
                    let e = curve::cross(curve::sub(v[*hi], v[*lo]), curve::sub(q, v[*lo]));
                    let val = s * e;
                    if !(val > 0.0 || (val == 0.0 && *s > 0.0)) {
                        inside = false;
                        break;
                    }
                    lam[(k + 2) % 3] = val / area;
                }
                if !inside {
                    continue;
                }
                let cc = [
                    lam[0] * c[0][0] + lam[1] * c[1][0] + lam[2] * c[2][0],
                    lam[0] * c[0][1] + lam[1] * c[1][1] + lam[2] * c[2][1],
                ];
                let s = tex.sample(cc);
                let i = (y - surf.y0) as usize * surf.w + (x - surf.x0) as usize;
                if let Some(m) = mask.as_deref_mut() {
                    m[i] = m[i].max(s[3]);
                    continue;
                }
                if s[3] <= 0.0 {
                    continue;
                }
                surf.over(i, s);
                if s[3] >= 0.5 {
                    let dz = lam[0] * zz[0] + lam[1] * zz[1] + lam[2] * zz[2];
                    surf.depth[i] = dz as f32;
                }
            }
        }
    }
}

/// Đường bao (hợp các hình thang + đĩa) của một nét, cùng chiều dương.
fn push_stroke_path(pb: &mut PathBuilder, pts: &[P2], widths: &[f64], closed: bool, off: [f64; 2]) {
    let n = pts.len();
    if n == 0 {
        return;
    }
    let poly = |pb: &mut PathBuilder, ring: &[P2]| {
        // Chiều dương theo tích có hướng (Y xuống).
        let mut a = 0.0;
        for k in 0..ring.len() {
            a += curve::cross(ring[k], ring[(k + 1) % ring.len()]);
        }
        let ordered: Vec<P2> = if a < 0.0 {
            ring.iter().rev().copied().collect()
        } else {
            ring.to_vec()
        };
        pb.move_to((ordered[0][0] - off[0]) as f32, (ordered[0][1] - off[1]) as f32);
        for q in &ordered[1..] {
            pb.line_to((q[0] - off[0]) as f32, (q[1] - off[1]) as f32);
        }
        pb.close();
    };
    let disc = |pb: &mut PathBuilder, c: P2, r: f64| {
        if r <= 0.0 {
            return;
        }
        let m = ((r * 2.0).ceil() as usize).clamp(8, 32);
        let ring: Vec<P2> = (0..m)
            .map(|k| {
                let t = std::f64::consts::TAU * k as f64 / m as f64;
                [c[0] + r * t.cos(), c[1] + r * t.sin()]
            })
            .collect();
        poly(pb, &ring);
    };
    let segs = if closed { n } else { n.saturating_sub(1) };
    // Pháp tuyến của đoạn khác rỗng gần nhất đi vào/ra mỗi đỉnh (để khép nêm ở mối).
    let mut normals: Vec<Option<P2>> = vec![None; segs];
    for k in 0..segs {
        let (a, b) = (pts[k], pts[(k + 1) % n]);
        let d = curve::sub(b, a);
        let l = curve::len(d);
        if l >= 1e-9 {
            normals[k] = Some([-d[1] / l, d[0] / l]);
        }
    }
    for k in 0..segs {
        let (a, b) = (pts[k], pts[(k + 1) % n]);
        let (wa, wb) = (0.5 * widths[k], 0.5 * widths[(k + 1) % n]);
        let Some(nn) = normals[k] else {
            continue;
        };
        // Kéo dài hình thang 0,25 px mỗi đầu (nằm trong đĩa đầu nét / nêm mối): cạnh của các hình
        // con không trùng khít nhau, nên bộ khử răng cưa 4×4 không đếm hụt mẫu con ở đường nối.
        let u = [nn[1], -nn[0]];
        let vertex = b;
        let (a, b) = (curve::sub(a, curve::scale(u, 0.25)), curve::add(b, curve::scale(u, 0.25)));
        // Nêm ở đỉnh `b` giữa đoạn này và đoạn khác rỗng kế tiếp: phía lồi của hai hình thang để
        // hở khe hình nêm rộng ≈ (w/2)·θ; nêm hai phía (phía lõm nằm sẵn trong thân nét).
        let next = if closed { Some((k + 1) % segs) } else { (k + 1 < segs).then_some(k + 1) };
        if let Some(nj) = next.and_then(|j| normals[j]) {
            if curve::cross(nn, nj).abs() > 1e-12 {
                for sg in [1.0, -1.0] {
                    poly(
                        pb,
                        &[
                            vertex,
                            curve::add(vertex, curve::scale(nn, sg * wb)),
                            curve::add(vertex, curve::scale(nj, sg * wb)),
                        ],
                    );
                }
            }
        }
        poly(
            pb,
            &[
                curve::add(a, curve::scale(nn, wa)),
                curve::add(b, curve::scale(nn, wb)),
                curve::sub(b, curve::scale(nn, wb)),
                curve::sub(a, curve::scale(nn, wa)),
            ],
        );
    }
    for k in 0..n {
        let end = !closed && (k == 0 || k + 1 == n);
        let turn = if n >= 3 && (closed || (k > 0 && k + 1 < n)) {
            let prev = pts[(k + n - 1) % n];
            let next = pts[(k + 1) % n];
            curve::angle_deg(curve::sub(pts[k], prev), curve::sub(next, pts[k]))
        } else {
            0.0
        };
        if end || turn > TURN_DISC_DEG || n == 1 {
            disc(pb, pts[k], 0.5 * widths[k]);
        }
    }
}

/// Vẽ các nét `strokes` vào bề mặt với màu mực `ink` (nhân sẵn).
fn draw_strokes(surf: &mut Surface, strokes: &[(&[P2], &[f64], bool)], ink: [f32; 3]) {
    if surf.w == 0 || surf.h == 0 || strokes.is_empty() {
        return;
    }
    let mut pb = PathBuilder::new();
    let off = [surf.x0 as f64, surf.y0 as f64];
    for (pts, widths, closed) in strokes {
        push_stroke_path(&mut pb, pts, widths, *closed, off);
    }
    let Some(path) = pb.finish() else {
        return;
    };
    let Some(mut mask) = Mask::new(surf.w as u32, surf.h as u32) else {
        return;
    };
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    for (i, a) in mask.data().iter().enumerate() {
        if *a == 0 {
            continue;
        }
        let cov = *a as f32 / 255.0;
        surf.over(i, [ink[0] * cov, ink[1] * cov, ink[2] * cov, cov]);
        surf.ink[i] = cov + surf.ink[i];
    }
}

/// Khóa bề mặt: `(thực thể, vùng, bề mặt)`.
type SurfaceKey = (String, String, String);

struct FrameCtx<'a> {
    lib: &'a Library,
    take: &'a Take,
    shots: &'a [HybridShot],
    frame: &'a ShotFrame,
    plan: &'a PlanFrame,
    posed: &'a PosedFrame,
    art: &'a ArtCache,
    legend: &'a Legend,
}

fn take_ref(take: &Take) -> String {
    take.doc_ref().to_string()
}

/// Dựng hình cuối của một khung và đo các phép kiểm trên điểm ảnh.
pub fn render_frame(
    lib: &Library,
    take: &Take,
    shots: &[HybridShot],
    frame: &ShotFrame,
    plan: &PlanFrame,
    posed: &PosedFrame,
    art: &ArtCache,
    legend: &Legend,
) -> (FrameImages, Vec<PixelEvent>) {
    let x = FrameCtx {
        lib,
        take,
        shots,
        frame,
        plan,
        posed,
        art,
        legend,
    };
    render_with(&x)
}

fn render_with(x: &FrameCtx) -> (FrameImages, Vec<PixelEvent>) {
    let (w, h) = (x.frame.image.width, x.frame.image.height);
    let mut img = FrameImages::new(x.frame.frame, &x.frame.shot, w, h);
    let mut events = Vec::new();
    // Gom lớp liền nhau cùng bề mặt.
    let mut groups: Vec<(SurfaceKey, Vec<usize>)> = Vec::new();
    for (i, s) in x.plan.layers.iter().enumerate() {
        let key = (s.entity.clone(), s.region.clone(), s.surface.clone());
        match groups.last_mut() {
            Some((k, v)) if *k == key => v.push(i),
            _ => groups.push((key, vec![i])),
        }
    }
    // Cặp bề mặt chồng nhau: (trên, dưới) → số điểm ảnh.
    let mut overlaps: BTreeMap<(u16, u16), usize> = BTreeMap::new();
    let mut hole_examined = 0usize;
    let mut hole_max = 0.0f64;
    let mut fringe_worst: Option<(f64, [i64; 2], SurfaceKey)> = None;
    let mut fringe_edges = 0usize;
    // Mã vùng → (bề mặt, tranh, bề rộng nét ngoài lớn nhất px) cho FILL_EDGE_UNINKED.
    let mut fill_meta: BTreeMap<u16, (SurfaceKey, String, f64)> = BTreeMap::new();
    for (key, slots) in &groups {
        let Some(r) = x.posed.region(&key.0, &key.1) else {
            continue;
        };
        let Some(d) = drawing_of(x.lib, &r.drawing) else {
            continue;
        };
        let style = x.lib.style(&d.style);
        let ink_rgb = style
            .and_then(|s| s.ink_color.as_deref())
            .and_then(parse_hex)
            .unwrap_or([28, 28, 28]);
        let ink = ink_rgb.map(|c| c as f32 / 255.0);
        let max_w = r
            .deformed
            .strokes
            .iter()
            .flat_map(|s| s.widths.iter().copied())
            .fold(0.0f64, f64::max);
        let Some(bbox) = bbox_of(
            r.deformed
                .vertices
                .iter()
                .copied()
                .chain(r.deformed.strokes.iter().flat_map(|s| s.points.iter().copied())),
            max_w + 2.0,
            w,
            h,
        ) else {
            continue;
        };
        let mut surf = Surface::new(bbox);
        let mut mask: Option<Vec<f32>> = None;
        for si in slots {
            let slot = &x.plan.layers[*si];
            let Some(layer) = d.layer(&slot.layer) else {
                continue;
            };
            if let Some(tex) = x.art.textures.get(&(r.drawing.clone(), slot.layer.clone())) {
                if layer.kind == LayerKind::Mask {
                    let m = mask.get_or_insert_with(|| vec![0.0; surf.w * surf.h]);
                    let mut tmp = vec![0.0; surf.w * surf.h];
                    warp_layer(&mut surf, d, r, tex, Some(&mut tmp));
                    for (a, b) in m.iter_mut().zip(tmp) {
                        *a = a.max(b);
                    }
                } else {
                    warp_layer(&mut surf, d, r, tex, None);
                }
            }
            let strokes: Vec<(&[P2], &[f64], bool)> = r
                .deformed
                .strokes
                .iter()
                .filter(|s| s.layer == slot.layer && stroke_drawn(style, s.role, s.class.as_deref()))
                .map(|s| (s.points.as_slice(), s.widths.as_slice(), s.closed))
                .collect();
            draw_strokes(&mut surf, &strokes, ink);
        }
        if let Some(m) = &mask {
            for (i, a) in m.iter().enumerate() {
                for c in 0..4 {
                    surf.color[i][c] *= a;
                }
                surf.ink[i] *= a;
            }
        }
        let (fw, fat, fe) = surface_fringe(&surf);
        fringe_edges += fe;
        if fe > 0 && fringe_worst.as_ref().is_none_or(|(v, ..)| fw > *v) {
            fringe_worst = Some((fw, fat, key.clone()));
        }
        // Lỗ alpha trong dải khớp.
        let joints: Vec<P2> = inner_joints(d)
            .iter()
            .filter_map(|(j, _, _)| r.deformed.landmarks.get(j).copied())
            .collect();
        if let (Some(hpx), false) = (r.height_px, joints.is_empty()) {
            hole_examined += 1;
            let band = JOINT_BAND_RATIO_H * hpx;
            let wref = r
                .deformed
                .strokes
                .iter()
                .filter(|s| s.role != studio_hybrid::model::StrokeRole::Inner)
                .flat_map(|s| s.widths.iter().copied())
                .fold(0.0f64, f64::max);
            let min_area = (std::f64::consts::PI * (0.5 * wref).powi(2)).max(4.0);
            let max_area = (0.05 * hpx).powi(2);
            let mut alpha = Rgba8::transparent(surf.w as u32 + 2, surf.h as u32 + 2);
            for yy in 0..surf.h {
                for xx in 0..surf.w {
                    let a = FrameImages::to8(surf.color[yy * surf.w + xx][3]);
                    alpha.set_pixel(xx as u32 + 1, yy as u32 + 1, [0, 0, 0, a]);
                }
            }
            for hole in enclosed_holes(&alpha, min_area.ceil() as u32, max_area.floor() as u32) {
                let c = [
                    hole.centroid[0] - 1.0 + surf.x0 as f64,
                    hole.centroid[1] - 1.0 + surf.y0 as f64,
                ];
                let near = joints.iter().any(|j| curve::dist(*j, c) <= band);
                if !near {
                    continue;
                }
                hole_max = hole_max.max(hole.area as f64);
                let issue = Issue::review(codes::ALPHA_HOLE, "Lỗ alpha kín trong dải khớp trên hình cuối")
                    .ids([
                        take_ref(x.take),
                        x.frame.shot.clone(),
                        key.0.clone(),
                        key.1.clone(),
                        r.drawing.clone(),
                        key.2.clone(),
                    ])
                    .evidence(format!(
                        "area={}px min={:.1} max={:.1} at={:.1},{:.1}",
                        hole.area, min_area, max_area, c[0], c[1]
                    ));
                let issue = studio_hybrid::art::check::exempt(d, checks::JOINT_EXPOSURE, x.frame.tick, issue);
                events.push(PixelEvent::Finding {
                    check: checks::JOINT_EXPOSURE.to_string(),
                    value: hole.area as f64,
                    issue,
                });
            }
        }
        // Ghép bề mặt lên ảnh.
        let id = x.legend.id(&key.0, &key.1, &key.2);
        let w_outer = r
            .deformed
            .strokes
            .iter()
            .filter(|s| {
                s.role != studio_hybrid::model::StrokeRole::Inner
                    && slots.iter().any(|si| x.plan.layers[*si].layer == s.layer)
            })
            .flat_map(|s| s.widths.iter().copied())
            .fold(0.0f64, f64::max);
        let prev_w = fill_meta.get(&id).map_or(0.0, |m| m.2);
        fill_meta.insert(id, (key.clone(), r.drawing.clone(), w_outer.max(prev_w)));
        for yy in 0..surf.h {
            for xx in 0..surf.w {
                let si = yy * surf.w + xx;
                let s = surf.color[si];
                if s[3] <= 0.0 {
                    continue;
                }
                let gi = (surf.y0 as usize + yy) * w as usize + surf.x0 as usize + xx;
                over(&mut img.color[gi], s);
                let k = 1.0 - s[3];
                let cov = surf.ink[si].min(1.0);
                let dst = &mut img.ink[gi];
                for c in 0..3 {
                    dst[c] = ink[c] * cov + dst[c] * k;
                }
                dst[3] = cov + dst[3] * k;
                if s[3] >= 0.5 {
                    let below = img.region[gi];
                    if below != 0 && below != id {
                        *overlaps.entry((id, below)).or_insert(0) += 1;
                    }
                    img.region[gi] = id;
                    // Nét tràn ra ngoài lưới tô không có độ sâu nội suy: lấy độ sâu trung bình
                    // của vùng để `depth.png` không thủng dưới mã vùng.
                    img.depth[gi] = if surf.depth[si].is_finite() {
                        surf.depth[si]
                    } else {
                        r.depth_m.map_or(f32::NAN, |d| d as f32)
                    };
                }
            }
        }
    }
    // Chỗ giữ cho vùng thiếu tranh.
    draw_placeholders(x, &mut img);
    if hole_examined > 0 {
        events.push(PixelEvent::Examine {
            check: checks::JOINT_EXPOSURE.to_string(),
            n: hole_examined,
        });
        events.push(PixelEvent::Sample {
            check: checks::JOINT_EXPOSURE.to_string(),
            metric: "alpha.holePx".to_string(),
            unit: "px".to_string(),
            threshold: Some(0.0),
            value: hole_max,
        });
    }
    layer_order_events(x, &overlaps, &mut events);
    uninked_fill_events(x, &img, &fill_meta, &mut events);
    fringe_events(&x.frame.shot, fringe_worst, fringe_edges, &take_ref(x.take), &mut events);
    (img, events)
}

fn draw_placeholders(x: &FrameCtx, img: &mut FrameImages) {
    let (w, h) = (img.width, img.height);
    for r in x.plan.regions.iter().filter(|r| r.drawing.is_none() && r.need.is_some()) {
        let Some(actor) = x.frame.actor(&r.entity) else {
            continue;
        };
        let owner = actor.character.clone();
        let Some(d) = x
            .lib
            .drawings
            .iter()
            .find(|d| d.owner.to_string() == owner && d.region == r.region)
        else {
            continue;
        };
        let hpx = actor.height_px.unwrap_or(h as f64);
        let width = (0.03 * hpx).max(2.0);
        let mut strokes: Vec<(Vec<P2>, Vec<f64>)> = Vec::new();
        for f in &d.frames {
            let (Some(lo), Some(lx)) = (d.landmark(&f.origin), d.landmark(&f.axis)) else {
                continue;
            };
            let (Some(a), Some(b)) = (
                studio_hybrid::art::deform::image_point(x.frame, &r.entity, lo),
                studio_hybrid::art::deform::image_point(x.frame, &r.entity, lx),
            ) else {
                continue;
            };
            strokes.push((vec![a.0, b.0], vec![width, width]));
        }
        let Some(bbox) = bbox_of(strokes.iter().flat_map(|s| s.0.iter().copied()), width + 2.0, w, h)
        else {
            continue;
        };
        let mut surf = Surface::new(bbox);
        let refs: Vec<(&[P2], &[f64], bool)> = strokes
            .iter()
            .map(|(p, wd)| (p.as_slice(), wd.as_slice(), false))
            .collect();
        let rgb = PLACEHOLDER_RGB.map(|c| c as f32 / 255.0);
        draw_strokes(&mut surf, &refs, rgb);
        for yy in 0..surf.h {
            for xx in 0..surf.w {
                let si = yy * surf.w + xx;
                let s = surf.color[si];
                if s[3] <= 0.0 {
                    continue;
                }
                let gi = (surf.y0 as usize + yy) * w as usize + surf.x0 as usize + xx;
                over(&mut img.color[gi], s);
                if s[3] >= 0.5 {
                    img.region[gi] = PLACEHOLDER_ID;
                    img.depth[gi] = f32::NAN;
                }
            }
        }
    }
}

fn layer_order_events(x: &FrameCtx, overlaps: &BTreeMap<(u16, u16), usize>, events: &mut Vec<PixelEvent>) {
    let hpx = x
        .frame
        .actors
        .iter()
        .filter_map(|a| a.height_px)
        .fold(0.0f64, f64::max)
        .max(x.frame.image.height as f64 * 0.5);
    let min_px = (0.01 * hpx).powi(2).max(16.0) as usize;
    let shot = x.shots.iter().find(|s| s.id == x.frame.shot);
    let mut examined = 0usize;
    let mut worst = f64::NEG_INFINITY;
    for ((top, below), n) in overlaps {
        if *n < min_px {
            continue;
        }
        let (Some(a), Some(b)) = (x.legend.entry(*top), x.legend.entry(*below)) else {
            continue;
        };
        if a.entity == b.entity && a.region == b.region {
            continue;
        }
        let (Some(ra), Some(rb)) = (x.posed.region(&a.entity, &a.region), x.posed.region(&b.entity, &b.region))
        else {
            continue;
        };
        let (Some(da), Some(db)) = (ra.depth_m, rb.depth_m) else {
            continue;
        };
        examined += 1;
        let h_m = [&a.entity, &b.entity]
            .iter()
            .filter_map(|e| x.frame.actor(e))
            .map(|v| v.height_m)
            .fold(f64::INFINITY, f64::min);
        let h_m = if h_m.is_finite() { h_m } else { 1.65 };
        let excess = (da - db) / h_m;
        worst = worst.max(excess);
        if excess <= DEPTH_CONFLICT_RATIO_H {
            continue;
        }
        // Luật được phép: luật thứ tự lớp của shot khớp ĐÚNG cặp lớp/vùng/bề mặt đang chồng (không
        // chỉ cùng chủ), luật ngón nắm.
        let slot_matches = |e: &LegendEntry, owner: &str, name: &str| {
            x.plan.layers.iter().any(|sl| {
                sl.entity == e.entity
                    && sl.region == e.region
                    && sl.surface == e.surface
                    && studio_hybrid::art::order::matches(sl, owner, name)
            })
        };
        let sanctioned = shot.is_some_and(|s| {
            s.layer_order.iter().any(|rule| {
                rule.range.contains(x.frame.tick)
                    && slot_matches(a, &rule.front.owner, &rule.front.layer)
                    && slot_matches(b, &rule.behind.owner, &rule.behind.layer)
            })
        }) || x.plan.fingers.iter().any(|fr| {
            (fr.hand == a.entity && fr.region == a.region && fr.prop == b.entity)
                || (fr.hand == b.entity && fr.region == b.region && fr.prop == a.entity)
        });
        if sanctioned {
            continue;
        }
        let issue = Issue::review(
            codes::LAYER_ORDER_DEPTH_CONFLICT,
            "Bề mặt xa hơn vẽ đè bề mặt gần hơn trên hình cuối mà không có luật cho phép",
        )
        .ids([
            take_ref(x.take),
            x.frame.shot.clone(),
            a.entity.clone(),
            a.region.clone(),
            a.surface.clone(),
            b.entity.clone(),
            b.region.clone(),
            b.surface.clone(),
        ])
        .evidence(format!(
            "overlapPx={n} topDepthM={da:.3} belowDepthM={db:.3} excessH={excess:.3} threshold={DEPTH_CONFLICT_RATIO_H}"
        ));
        events.push(PixelEvent::Finding {
            check: checks::LAYER_ORDER.to_string(),
            value: excess,
            issue,
        });
    }
    if examined > 0 {
        events.push(PixelEvent::Examine {
            check: checks::LAYER_ORDER.to_string(),
            n: examined,
        });
        events.push(PixelEvent::Sample {
            check: checks::LAYER_ORDER.to_string(),
            metric: "layer.depthExcessH".to_string(),
            unit: "H".to_string(),
            threshold: Some(DEPTH_CONFLICT_RATIO_H),
            value: worst,
        });
    }
}

/// Bán kính (px) quanh mép tô trong đó phải có mực: `max(1,5 px; 0,25w)`.
pub const FILL_EDGE_INK_RADIUS_W: f64 = 0.25;
/// Ngưỡng đoạn mép tô liền không mực (phần `w`).
pub const FILL_EDGE_RUN_W: f64 = 0.5;

/// `FILL_EDGE_UNINKED` (thuộc INK_CONTINUITY, mức review): trên ảnh đã ghép, điểm biên của mã vùng
/// (lân cận 4 hướng thuộc nền hoặc bề mặt khác; các mã cùng thực thể và cùng `surface` là một
/// vùng; bỏ mép khung ảnh và chỗ giữ `NEED_DRAWING`) cách mực còn thấy (alpha ≥ 0,5) quá
/// `max(1,5 px; 0,25w)` (biến đổi khoảng cách hai lượt) là mép không nét. Đoạn liền 8 hướng dài
/// nhất (cạnh lớn của hộp bao) chia cho `w` (bề rộng nét ngoài lớn nhất của bề mặt) là
/// `fill.uninkedRunW`; vượt `0,5w` là phát hiện. Bề mặt không có nét ngoài nào không được đo
/// (ghi chú), vì không có `w` để quy chiếu.
fn uninked_fill_events(
    x: &FrameCtx,
    img: &FrameImages,
    meta: &BTreeMap<u16, (SurfaceKey, String, f64)>,
    events: &mut Vec<PixelEvent>,
) {
    let (w, h) = (img.width as usize, img.height as usize);
    if w < 3 || h < 3 || meta.is_empty() {
        return;
    }
    let group = |id: u16| -> Option<(&str, &str)> {
        meta.get(&id).map(|(k, _, _)| (k.0.as_str(), k.2.as_str()))
    };
    // Khoảng cách (px) tới điểm mực gần nhất, chamfer 1/√2 hai lượt.
    let inf = f32::INFINITY;
    let mut dist: Vec<f32> = img.ink.iter().map(|c| if c[3] >= 0.5 { 0.0 } else { inf }).collect();
    let d2 = std::f32::consts::SQRT_2;
    for y in 0..h {
        for xx in 0..w {
            let i = y * w + xx;
            let mut v = dist[i];
            if xx > 0 {
                v = v.min(dist[i - 1] + 1.0);
            }
            if y > 0 {
                v = v.min(dist[i - w] + 1.0);
                if xx > 0 {
                    v = v.min(dist[i - w - 1] + d2);
                }
                if xx + 1 < w {
                    v = v.min(dist[i - w + 1] + d2);
                }
            }
            dist[i] = v;
        }
    }
    for y in (0..h).rev() {
        for xx in (0..w).rev() {
            let i = y * w + xx;
            let mut v = dist[i];
            if xx + 1 < w {
                v = v.min(dist[i + 1] + 1.0);
            }
            if y + 1 < h {
                v = v.min(dist[i + w] + 1.0);
                if xx + 1 < w {
                    v = v.min(dist[i + w + 1] + d2);
                }
                if xx > 0 {
                    v = v.min(dist[i + w - 1] + d2);
                }
            }
            dist[i] = v;
        }
    }
    let mut bad = vec![false; w * h];
    let mut any_bad = false;
    for y in 1..h - 1 {
        for xx in 1..w - 1 {
            let i = y * w + xx;
            let id = img.region[i];
            if id == 0 || id == PLACEHOLDER_ID {
                continue;
            }
            let Some(g) = group(id) else { continue };
            let wref = meta[&id].2;
            if wref <= 0.0 {
                continue;
            }
            let edge = [i - 1, i + 1, i - w, i + w].into_iter().any(|j| {
                let o = img.region[j];
                o != PLACEHOLDER_ID && (o == 0 || group(o).is_some_and(|go| go != g))
            });
            let r = (FILL_EDGE_INK_RADIUS_W * wref).max(1.5);
            if edge && f64::from(dist[i]) > r {
                bad[i] = true;
                any_bad = true;
            }
        }
    }
    let measured: BTreeSet<u16> = meta.iter().filter(|(_, m)| m.2 > 0.0).map(|(id, _)| *id).collect();
    if measured.is_empty() {
        return;
    }
    events.push(PixelEvent::Examine {
        check: checks::INK_CONTINUITY.to_string(),
        n: measured.len(),
    });
    // Đoạn liền 8 hướng: (mã vùng, dài nhất theo cạnh hộp bao, điểm đầu).
    let mut worst: BTreeMap<u16, (f64, [usize; 2], usize)> = BTreeMap::new();
    if any_bad {
        let mut seen = vec![false; w * h];
        let mut stack = Vec::new();
        for start in 0..w * h {
            if !bad[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            stack.push(start);
            let id = img.region[start];
            let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
            let mut count = 0usize;
            while let Some(i) = stack.pop() {
                let (px, py) = (i % w, i / w);
                count += 1;
                x0 = x0.min(px);
                y0 = y0.min(py);
                x1 = x1.max(px);
                y1 = y1.max(py);
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (qx, qy) = (px as i64 + dx, py as i64 + dy);
                        if qx < 0 || qy < 0 || qx >= w as i64 || qy >= h as i64 {
                            continue;
                        }
                        let j = qy as usize * w + qx as usize;
                        if bad[j] && !seen[j] && img.region[j] == id {
                            seen[j] = true;
                            stack.push(j);
                        }
                    }
                }
            }
            let run = ((x1 - x0).max(y1 - y0) + 1) as f64;
            let e = worst.entry(id).or_insert((0.0, [start % w, start / w], 0));
            if run > e.0 {
                *e = (run, [start % w, start / w], count);
            }
        }
    }
    let mut frame_worst = 0.0f64;
    for (id, (run, at, count)) in &worst {
        let (key, drawing, wref) = &meta[id];
        let ratio = run / wref;
        frame_worst = frame_worst.max(ratio);
        if ratio <= FILL_EDGE_RUN_W {
            continue;
        }
        let Some(d) = drawing_of(x.lib, drawing) else { continue };
        let issue = Issue::review(
            codes::FILL_EDGE_UNINKED,
            "Mép mảng tô trên hình cuối không có nét (màu tràn ra ngoài nét hoặc biên hở)",
        )
        .ids([
            take_ref(x.take),
            x.frame.shot.clone(),
            key.0.clone(),
            key.1.clone(),
            drawing.clone(),
            key.2.clone(),
        ])
        .evidence(format!(
            "runPx={run:.0} w={wref:.2} runW={ratio:.2} limitW={FILL_EDGE_RUN_W} at={},{} edgePx={count}",
            at[0], at[1]
        ));
        let issue = studio_hybrid::art::check::exempt(d, checks::INK_CONTINUITY, x.frame.tick, issue);
        events.push(PixelEvent::Finding {
            check: checks::INK_CONTINUITY.to_string(),
            value: ratio,
            issue,
        });
    }
    events.push(PixelEvent::Sample {
        check: checks::INK_CONTINUITY.to_string(),
        metric: "fill.uninkedRunW".to_string(),
        unit: "w".to_string(),
        threshold: Some(FILL_EDGE_RUN_W),
        value: frame_worst,
    });
}

fn luma(c: [f32; 3]) -> f64 {
    0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64
}

/// Viền sáng lớn nhất trong một bề mặt: `(độ chênh, x, y, số điểm mép đã xét)`.
fn surface_fringe(surf: &Surface) -> (f64, [i64; 2], usize) {
    let (w, h) = (surf.w as i64, surf.h as i64);
    let mut worst = 0.0f64;
    let mut at = [0i64; 2];
    let mut edges = 0usize;
    let lum = |q: [f32; 4]| luma([q[0] / q[3], q[1] / q[3], q[2] / q[3]]);
    for y in 0..h {
        for x in 0..w {
            let p = surf.color[(y * w + x) as usize];
            if !(p[3] > 0.1 && p[3] < 0.9) {
                continue;
            }
            let mut best: Option<f64> = None;
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < 0 || yy < 0 || xx >= w || yy >= h {
                        continue;
                    }
                    let q = surf.color[(yy * w + xx) as usize];
                    if q[3] >= 0.5 && (dx, dy) != (0, 0) {
                        let l = lum(q);
                        best = Some(best.map_or(l, |b: f64| b.max(l)));
                    }
                }
            }
            let Some(nb) = best else {
                continue;
            };
            edges += 1;
            let d = lum(p) - nb;
            if d > worst {
                worst = d;
                at = [x + surf.x0, y + surf.y0];
            }
        }
    }
    (worst, at, edges)
}

fn fringe_events(
    shot: &str,
    worst: Option<(f64, [i64; 2], SurfaceKey)>,
    edges: usize,
    take: &str,
    events: &mut Vec<PixelEvent>,
) {
    if edges == 0 {
        return;
    }
    let (value, at, key) = worst.unwrap_or((0.0, [0, 0], Default::default()));
    events.push(PixelEvent::Examine {
        check: checks::PRESENTATION.to_string(),
        n: 1,
    });
    events.push(PixelEvent::Sample {
        check: checks::PRESENTATION.to_string(),
        metric: "alpha.fringeLuma".to_string(),
        unit: "luma".to_string(),
        threshold: Some(FRINGE_MAX),
        value,
    });
    if value > FRINGE_MAX {
        events.push(PixelEvent::Finding {
            check: checks::PRESENTATION.to_string(),
            value,
            issue: Issue::review(codes::ALPHA_FRINGE, "Viền sáng ở mép alpha khi ghép lên nền tối")
                .ids([take.to_string(), shot.to_string(), key.0, key.1, key.2])
                .evidence(format!("luma={value:.3} threshold={FRINGE_MAX} at={},{}", at[0], at[1])),
        });
    }
}

// =============================================================================================
// Điều phối

/// Đặt tranh cho các khung (tuần tự, theo thứ tự) và đo phép kiểm vector. `items[i]` là khung đã
/// chiếu và kế hoạch của nó; khung trước chỉ được dùng khi liền kề cùng shot.
pub fn pose_frames(
    lib: &Library,
    take: &Take,
    items: &[(&ShotFrame, &PlanFrame)],
    art: &ArtCache,
) -> (Vec<PosedFrame>, RenderLedger) {
    pose_frames_from(lib, take, &[], items, art)
}

/// Như [`pose_frames`], nhưng đặt trước các khung `warmup` (từ đầu shot tới trước khung yêu cầu
/// đầu, không đo, không trả về) để tư thế của khung xương suy biến — vốn phụ thuộc cả chuỗi khung
/// trước trong shot — và rung nét của khung yêu cầu đầu trùng kết quả của lần dựng cả take (review
/// M2, đúng đắn 5). `warmup` phải đứng ngay trước `items` theo thứ tự khung.
pub fn pose_frames_from(
    lib: &Library,
    take: &Take,
    warmup: &[(&ShotFrame, &PlanFrame)],
    items: &[(&ShotFrame, &PlanFrame)],
    art: &ArtCache,
) -> (Vec<PosedFrame>, RenderLedger) {
    let mut ledger = RenderLedger::default();
    let mut last: Option<PosedFrame> = None;
    for (frame, plan) in warmup {
        let posed = studio_hybrid::art::posed::pose_frame(lib, take, frame, plan, &art.prepared, last.as_ref());
        last = Some(posed);
    }
    let mut out: Vec<PosedFrame> = Vec::with_capacity(items.len());
    for (frame, plan) in items {
        let prev = out.last().or(last.as_ref());
        let posed = studio_hybrid::art::posed::pose_frame(lib, take, frame, plan, &art.prepared, prev);
        studio_hybrid::art::posed::vector_checks(lib, take, frame, &posed, &art.prepared, prev, &mut ledger);
        out.push(posed);
    }
    (out, ledger)
}

/// Dựng nhiều khung song song (`threads` luồng, ≥ 1). Kết quả theo đúng thứ tự `items` và không
/// phụ thuộc số luồng.
#[allow(clippy::too_many_arguments)]
pub fn render_many(
    lib: &Library,
    take: &Take,
    shots: &[HybridShot],
    items: &[(&ShotFrame, &PlanFrame, &PosedFrame)],
    art: &ArtCache,
    legend: &Legend,
    threads: usize,
) -> Vec<(FrameImages, Vec<PixelEvent>)> {
    let n = threads.max(1).min(items.len().max(1));
    let mut slots: Vec<Option<(FrameImages, Vec<PixelEvent>)>> = (0..items.len()).map(|_| None).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..n)
            .map(|t| {
                scope.spawn(move || {
                    let mut done = Vec::new();
                    let mut i = t;
                    while i < items.len() {
                        let (f, p, q) = items[i];
                        done.push((i, render_frame(lib, take, shots, f, p, q, art, legend)));
                        i += n;
                    }
                    done
                })
            })
            .collect();
        for h in handles {
            if let Ok(done) = h.join() {
                for (i, r) in done {
                    slots[i] = Some(r);
                }
            }
        }
    });
    // Luồng panic: khung của nó không có ảnh. KHÔNG lặng lẽ thay bằng ảnh rỗng: ảnh trống cỡ khung
    // + lỗi chặn `RENDER_FAILED` có khung (review M2, đúng đắn 9).
    slots
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            s.unwrap_or_else(|| {
                let (f, _, _) = items[i];
                let img = FrameImages::new(f.frame, &f.shot, f.image.width, f.image.height);
                let issue = Issue::block(codes::RENDER_FAILED, "Luồng dựng khung bị lỗi (panic)")
                    .ids([take_ref(take), f.shot.clone()])
                    .evidence(format!("frame={}", f.frame));
                let events = vec![
                    PixelEvent::Examine {
                        check: checks::PRESENTATION.to_string(),
                        n: 1,
                    },
                    PixelEvent::Finding {
                        check: checks::PRESENTATION.to_string(),
                        value: 1.0,
                        issue,
                    },
                ];
                (img, events)
            })
        })
        .collect()
}

/// Số luồng mặc định: số nhân sẵn có, tối đa 8.
pub fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8)
}

// =============================================================================================
// Bảng xem

/// Nền của bảng xem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetBackground {
    Light,
    Dark,
    /// Ô bàn cờ 8 px.
    Checker,
}

/// Thu nhỏ `final` theo hệ số nguyên `k` (trung bình hộp trên màu nhân sẵn).
fn downscale(img: &FrameImages, k: u32) -> (u32, u32, Vec<[f32; 4]>) {
    let (w, h) = ((img.width / k).max(1), (img.height / k).max(1));
    let mut out = vec![[0f32; 4]; (w * h) as usize];
    let inv = 1.0 / (k * k) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0f32; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let (sx, sy) = ((x * k + dx).min(img.width - 1), (y * k + dy).min(img.height - 1));
                    let p = img.color[(sy * img.width + sx) as usize];
                    for c in 0..4 {
                        acc[c] += p[c];
                    }
                }
            }
            out[(y * w + x) as usize] = acc.map(|v| v * inv);
        }
    }
    (w, h, out)
}

/// Bảng xem các khung (thu nhỏ `1/k`), `columns` cột, ô cách 4 px.
pub fn sheet(frames: &[&FrameImages], k: u32, columns: usize, bg: SheetBackground) -> Result<Rgba8, Issue> {
    if frames.is_empty() {
        return Err(Issue::block(codes::BAD_VALUE, "Bảng xem cần ít nhất một khung"));
    }
    let cells: Vec<(u32, u32, Vec<[f32; 4]>)> = frames.iter().map(|f| downscale(f, k)).collect();
    let (cw, ch) = (cells[0].0, cells[0].1);
    let cols = columns.clamp(1, frames.len());
    let rows = frames.len().div_ceil(cols);
    let gap = 4u32;
    let width = cols as u32 * (cw + gap) + gap;
    let height = rows as u32 * (ch + gap) + gap;
    let mut out = Rgba8::transparent(width, height);
    let frame_rgb = |x: u32, y: u32| -> [f32; 3] {
        match bg {
            SheetBackground::Light => [0.93, 0.93, 0.93],
            SheetBackground::Dark => [0.11, 0.11, 0.12],
            SheetBackground::Checker => {
                if ((x / 8) + (y / 8)) % 2 == 0 {
                    [1.0, 1.0, 1.0]
                } else {
                    [0.8, 0.8, 0.8]
                }
            }
        }
    };
    for y in 0..height {
        for x in 0..width {
            let b = match bg {
                SheetBackground::Dark => [0.25, 0.25, 0.27],
                _ => [0.55, 0.58, 0.6],
            };
            out.set_pixel(x, y, [FrameImages::to8(b[0]), FrameImages::to8(b[1]), FrameImages::to8(b[2]), 255]);
        }
    }
    for (i, (w, h, px)) in cells.iter().enumerate() {
        let ox = gap + (i % cols) as u32 * (cw + gap);
        let oy = gap + (i / cols) as u32 * (ch + gap);
        for y in 0..(*h).min(ch) {
            for x in 0..(*w).min(cw) {
                let s = px[(y * w + x) as usize];
                let b = frame_rgb(x, y);
                let k = 1.0 - s[3];
                let rgb = [s[0] + b[0] * k, s[1] + b[1] * k, s[2] + b[2] * k];
                out.set_pixel(
                    ox + x,
                    oy + y,
                    [FrameImages::to8(rgb[0]), FrameImages::to8(rgb[1]), FrameImages::to8(rgb[2]), 255],
                );
            }
        }
    }
    Ok(out)
}

/// Số cột mặc định của bảng xem.
pub fn sheet_columns(n: usize) -> usize {
    ((n as f64).sqrt().ceil() as usize).clamp(1, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_parse_strictly() {
        assert_eq!(Outputs::parse("final,ink,alpha,region,depth").unwrap(), Outputs::ALL);
        assert!(Outputs::parse("final,regions").unwrap().region);
        assert!(Outputs::parse("final,normal").is_err());
        assert!(Outputs::parse("").is_err());
        assert_eq!(Outputs::parse("depth,final").unwrap().names(), vec!["final", "depth"]);
    }

    #[test]
    fn stroke_union_has_no_holes_where_segments_overlap() {
        // Nét gấp khúc chữ V: hai hình thang chồng nhau ở đỉnh không được khoét lỗ.
        let mut surf = Surface::new([0, 0, 40, 40]);
        let pts = [[5.0, 5.0], [20.0, 30.0], [35.0, 5.0]];
        let widths = [6.0, 6.0, 6.0];
        draw_strokes(&mut surf, &[(&pts, &widths, false)], [0.0, 0.0, 0.0]);
        let a = surf.color[30 * 40 + 20][3];
        assert!(a > 0.99, "đỉnh chữ V phải đặc, alpha={a}");
        assert!(surf.color[20 * 40 + 20][3] < 0.01, "giữa chữ V phải trống");
    }

    /// Cung tròn chia đỉnh với góc quay nhỏ (≤ 10°, không có đĩa): thân nét phải đặc. Trước khi có
    /// nêm khép mối, phía lồi để hở khe hình nêm (độ phủ nhỏ nhất ~127/255 ở góc quay 3,8°).
    #[test]
    fn gently_curved_stroke_body_has_no_wedge_gaps() {
        for step_deg in [1.53f64, 3.82, 4.58, 7.64] {
            let (r, w) = (60.0, 16.88);
            let mut surf = Surface::new([0, 0, 160, 160]);
            let c = [80.0, 80.0];
            let n = (90.0 / step_deg).floor() as usize + 1;
            let pts: Vec<P2> = (0..n)
                .map(|k| {
                    let t = (k as f64 * step_deg).to_radians();
                    [c[0] + r * t.cos(), c[1] + r * t.sin()]
                })
                .collect();
            let widths = vec![w; n];
            draw_strokes(&mut surf, &[(&pts, &widths, false)], [0.0, 0.0, 0.0]);
            let mut worst: f32 = 1.0;
            let end = (n - 1) as f64 * step_deg;
            for y in 0..160 {
                for x in 0..160 {
                    let (px, py) = (x as f64 + 0.5 - c[0], y as f64 + 0.5 - c[1]);
                    let d = (px * px + py * py).sqrt();
                    let t = py.atan2(px).to_degrees();
                    if (d - r).abs() <= 0.4 * w && t > 2.0 && t < end - 2.0 {
                        worst = worst.min(surf.color[y * 160 + x][3]);
                    }
                }
            }
            assert!(worst >= 0.99, "bước {step_deg}°: độ phủ nhỏ nhất {worst}");
        }
    }

    #[test]
    fn premultiplied_sampling_has_no_dark_fringe() {
        // Texel trắng đục cạnh texel trong suốt RGB = 0: lấy mẫu giữa hai texel cho màu trắng
        // (sau khi chia alpha), không xám.
        let img = Rgba8 {
            width: 2,
            height: 1,
            data: vec![255, 255, 255, 255, 0, 0, 0, 0],
        };
        let t = Texture::from_rgba(&img);
        let s = t.sample([1.0, 0.5]);
        assert!((s[3] - 0.5).abs() < 1e-6);
        assert!((s[0] / s[3] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn pixel_events_round_trip_through_json() {
        let ev = vec![
            PixelEvent::Examine {
                check: checks::LAYER_ORDER.into(),
                n: 2,
            },
            PixelEvent::Sample {
                check: checks::LAYER_ORDER.into(),
                metric: "layer.depthExcessH".into(),
                unit: "H".into(),
                threshold: Some(0.02),
                value: -0.1,
            },
            PixelEvent::Finding {
                check: checks::JOINT_EXPOSURE.into(),
                value: 12.0,
                issue: Issue::review(codes::ALPHA_HOLE, "lỗ").ids(["a", "b"]),
            },
        ];
        for e in &ev {
            assert_eq!(PixelEvent::from_json(&e.to_json()).as_ref(), Some(e));
        }
    }
}
