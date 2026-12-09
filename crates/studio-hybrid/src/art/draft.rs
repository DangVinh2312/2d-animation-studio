//! Ảnh phẳng → bản nháp chờ họa sĩ (SPEC 383).
//!
//! Một ảnh phẳng chỉ cho gợi ý: hộp alpha, bảng màu, vị trí mốc đoán bằng cách đặt rig ở tư thế
//! nghỉ rồi chiếu trực giao chính diện vào hộp alpha (máy trước mặt nên bên PHẢI cơ thể nằm bên
//! TRÁI ảnh; `H` khớp chiều cao hộp; đáy chân ở đáy hộp). Mọi gợi ý mang `confidence = heuristic`.
//! Bản nháp KHÔNG phải `Drawing`: không vào `Library.drawings`, bộ chọn tranh không bao giờ thấy nó.
use super::png::{alpha_bbox, decode_rgba8, palette};
use crate::canon;
use crate::ids::DocRef;
use crate::issue::Issue;
use crate::model::{
    Character, DraftStatus, DrawingDraft, GuessConfidence, ImageSize, LandmarkGuess,
};

/// Những gì một ảnh phẳng không bao giờ cho biết (SPEC 383).
pub const FLAT_UNKNOWNS: [&str; 6] = [
    "mặt khuất",
    "tỷ lệ ngoài ảnh",
    "ngón tay",
    "tóc sau đầu",
    "tuổi",
    "bất đối xứng",
];

/// Số màu tối đa của bảng màu gợi ý.
pub const DRAFT_PALETTE_SIZE: usize = 8;

/// Dựng bản nháp từ PNG phẳng của nhân vật `owner`. Lỗi PNG như [`super::png::decode_rgba8`].
pub fn draft_from_flat(
    id: &str,
    owner: &Character,
    asset: DocRef,
    png: &[u8],
    note: &str,
) -> Result<DrawingDraft, Issue> {
    let img = decode_rgba8(png)?;
    let bbox = alpha_bbox(&img, 1);
    let mut landmarks = Vec::new();
    let mut notes = vec![
        "Gợi ý mốc: chiếu rig ở tư thế nghỉ, nhìn chính diện, vào hộp alpha; chưa ai xác nhận"
            .to_string(),
    ];
    match bbox {
        Some([x0, y0, x1, y1]) if owner.height > 0.0 => {
            let k = (y1 - y0) as f64 / owner.height;
            let cx = (x0 + x1) as f64 / 2.0;
            let bottom = y1 as f64;
            let at = |x: f64, z: f64| [cx - x * k, bottom - z * k];
            for b in &owner.bones {
                if let Some(t) = owner.rest_in_character(&b.id) {
                    landmarks.push(LandmarkGuess {
                        id: b.id.clone(),
                        bone: Some(b.id.clone()),
                        socket: None,
                        position: at(t.translation.x, t.translation.z),
                        confidence: GuessConfidence::Heuristic,
                    });
                }
            }
            for s in &owner.sockets {
                if let Some(t) = owner.socket_rest_in_character(&s.id) {
                    landmarks.push(LandmarkGuess {
                        id: s.id.clone(),
                        bone: None,
                        socket: Some(s.id.clone()),
                        position: at(t.translation.x, t.translation.z),
                        confidence: GuessConfidence::Heuristic,
                    });
                }
            }
        }
        Some(_) => notes.push("Nhân vật không có chiều cao dương: không đoán được mốc".into()),
        None => notes.push("Ảnh trong suốt hoàn toàn: không đoán được mốc".into()),
    }
    if !note.trim().is_empty() {
        notes.push(note.to_string());
    }
    let mut unknown_regions: Vec<String> = FLAT_UNKNOWNS.iter().map(|s| s.to_string()).collect();
    let mut regions: Vec<String> = owner
        .views
        .iter()
        .flat_map(|v| v.visible.iter().cloned())
        .collect();
    regions.sort();
    regions.dedup();
    unknown_regions.extend(regions);
    Ok(DrawingDraft {
        id: id.to_string(),
        version: 1,
        owner: owner.doc_ref(),
        asset,
        source: canon::digest_bytes(png),
        canvas: ImageSize {
            width: img.width,
            height: img.height,
        },
        alpha_bbox: bbox,
        palette: palette(&img, DRAFT_PALETTE_SIZE),
        landmarks,
        unknown_regions,
        notes,
        status: DraftStatus::AwaitingArtist,
    })
}
