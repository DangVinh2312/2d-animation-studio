//! studio-core: Scene Graph, toán/IK, thư viện hành động, bộ lệnh (Command) + Undo/Redo, lưu trữ thư mục `.studio`.
pub mod actions;
pub mod math;
pub mod schema;
pub mod studio;
pub use schema::*;
pub use studio::*;

use std::sync::atomic::{AtomicU32, Ordering};
static SEQ: AtomicU32 = AtomicU32::new(0);
pub fn uid(prefix: &str) -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("{prefix}_{ms:x}{:x}", SEQ.fetch_add(1, Ordering::Relaxed))
}

/// Số giá trị biên độ lip-sync mỗi giây
pub const LIPSYNC_RATE: f64 = 30.0;
/// (id, nhãn, fixed = không xoay theo cẳng tay khi cầm)
pub const PROPS: &[(&str, &str, bool)] = &[("racket", "Vợt cầu lông", false), ("shuttle", "Quả cầu lông", false), ("rope", "Dây thừng", true), ("firecracker", "Pháo", true), ("phone", "Điện thoại", true), ("wallet", "Ví tiền", false), ("money", "Tiền", false), ("coffee", "Ly cà phê", true), ("ball", "Quả bóng", false), ("sword", "Kiếm", false), ("flag", "Cờ đỏ sao vàng", true), ("stake", "Cọc gỗ", false), ("boat", "Thuyền chiến", false), ("heart", "Trái tim", false), ("star", "Ngôi sao", false), ("arrow", "Mũi tên tiến quân", false), ("banner", "Cờ hiệu", true), ("desk", "Bàn học", false), ("cake", "Bánh sinh nhật (nến cháy)", true), ("motorbike", "Xe máy", false), ("flower", "Bông hoa", false), ("broom", "Cái chổi", false), ("balloon", "Bóng bay", true)];
pub const BGS: &[(&str, &str)] = &[("paper", "Giấy trắng Doodle"), ("split", "Chia khung so sánh"), ("field", "Đồng cỏ"), ("village", "Làng quê xưa (Lịch sử)"), ("river", "Sông nước (Lịch sử)"), ("room", "Nội thất phòng"), ("court", "Sân cầu lông"), ("street", "Đường phố"), ("night", "Đêm trăng"), ("map", "Bản đồ giấy da"), ("classroom", "Lớp học (phối cảnh nét phác)"), ("alley", "Con ngõ (phối cảnh 1 điểm tụ)"), ("balcony", "Nhà có ban công tầng 2"), ("blank", "Trống (giấy ban ngày / đen ban đêm)")];
/// (id, nhãn, nhóm, nét bút mặc định)
pub const STYLES: &[(&str, &str, &str, &str)] = &[
    ("flat_cartoon", "Flat Cartoon", "Hoạt hình", "clean_monoline"), ("chibi_bold", "Chibi viền đậm", "Hoạt hình", "clean_monoline"), ("slapstick_ink", "Slapstick / Meme", "Hoạt hình", "tapered_ink"),
    ("anime_cel", "Anime Cel-shading", "Hoạt hình", "tapered_ink"), ("rubber_hose", "Rubber Hose 1930s", "Hoạt hình", "clean_monoline"), ("storytime_minimal", "Storytime tối giản", "Hoạt hình", "clean_monoline"),
    ("line_art", "Line Art mực sạch", "Nét tay", "tapered_ink"), ("animatic_ink", "Animatic Storytime (mực trên giấy)", "Nét tay", "tapered_ink"), ("doodle_crayon", "Doodle chì sáp", "Nét tay", "crayon_pencil"), ("whiteboard_sketch", "Bảng trắng", "Nét tay", "marker_chalk"),
    ("chalkboard_sketch", "Phấn bảng", "Nét tay", "marker_chalk"), ("manga_screentone", "Manga Screentone", "Nét tay", "tapered_ink"),
    ("watercolor_wash", "Màu nước", "Hội họa", "crayon_pencil"), ("gouache_storybook", "Sách tranh Gouache", "Hội họa", "lineless_soft"), ("ink_wash_sumie", "Thủy mặc", "Hội họa", "calligraphy_brush"),
    ("paper_cutout", "Cắt giấy", "Hội họa", "lineless_soft"), ("silhouette", "Rối bóng", "Hội họa", "lineless_soft"), ("woodcut_folk", "Khắc gỗ dân gian", "Hội họa", "woodcut_chisel"),
    ("vintage_comic", "Vintage Comic", "In ấn & Pixel", "tapered_ink"), ("halftone_print", "Halftone", "In ấn & Pixel", "tapered_ink"), ("risograph_print", "Risograph", "In ấn & Pixel", "lineless_soft"),
    ("engraving_copper", "Khắc bản đồng", "In ấn & Pixel", "engraving_hatch"), ("8bit_sprite", "Pixel 8-bit", "In ấn & Pixel", "pixel_bresenham"),
];
pub const BRUSHES: &[(&str, &str)] = &[("clean_monoline", "Nét kỹ thuật đều"), ("tapered_ink", "Mực vuốt nhọn"), ("calligraphy_brush", "Bút lông khô–ướt"), ("crayon_pencil", "Chì / sáp nhám"), ("marker_chalk", "Bút dạ / phấn"), ("woodcut_chisel", "Khắc gỗ"), ("engraving_hatch", "Dao khắc bản đồng"), ("pixel_bresenham", "Pixel 1px"), ("lineless_soft", "Không viền")];
pub fn prop_fixed(id: &str) -> bool { PROPS.iter().any(|p| p.0 == id && p.2) }

/// Danh mục dựng sẵn cho UI, agent và resource `studio://assets/catalog`.
pub fn catalog() -> serde_json::Value {
    let pair = |(id, label): (&str, &str)| serde_json::json!({ "id": id, "label": label });
    serde_json::json!({
        "actions": actions::ACTIONS.iter().map(|a| pair(*a)).collect::<Vec<_>>(),
        "props": PROPS.iter().map(|p| pair((p.0, p.1))).collect::<Vec<_>>(),
        "backgrounds": BGS.iter().map(|b| pair(*b)).collect::<Vec<_>>(),
        "expressions": ["neutral", "happy", "angry", "shocked", "comic_impact", "sad", "serene"],
        "artStyles": STYLES.iter().map(|(id, label, group, brush)| serde_json::json!({ "id": id, "label": label, "group": group, "brush": brush })).collect::<Vec<_>>(),
        "brushes": BRUSHES.iter().map(|b| pair(*b)).collect::<Vec<_>>(),
        "views": [pair(("front", "Chính diện")), pair(("three_quarter", "Góc 3/4")), pair(("side", "Nghiêng")), pair(("back", "Lưng"))],
        "shots": [pair(("els", "Toàn cảnh (ELS)")), pair(("ms", "Trung cảnh (MS)")), pair(("mcu", "Cận vừa (MCU)")), pair(("cu", "Cận mặt (CU)")), pair(("ots", "Qua vai (OTS)")), pair(("dutch", "Nghiêng kịch tính"))],
        "explainers": [pair(("bar_chart", "Biểu đồ cột")), pair(("line_chart", "Đường tăng trưởng")), pair(("counter", "Số đếm chạy")), pair(("arrow", "Mũi tên")), pair(("circle", "Vòng khoanh")), pair(("equation", "Công thức"))],
        "vfx": [pair(("speed_lines", "Vạch tốc độ")), pair(("impact", "Vệt va chạm")), pair(("sweat", "Giọt mồ hôi")), pair(("shock", "Tia giật mình")), pair(("anger_vein", "Gân tức giận")), pair(("bump", "Cục u trên đầu")), pair(("question", "Bóng dấu hỏi")), pair(("wall_crack", "Vết nứt tường")), pair(("impact_star", "Sao va chạm"))],
        "gagForms": [pair(("super_saiyan_rage", "Tóc dựng + vòng lửa")), pair(("buff_meme_form", "Cơ bắp cường điệu")), pair(("impact_ko_face", "Mắt chữ X"))],
        "lightModes": [pair(("day_paper_animatic", "Ngày — giấy trắng")), pair(("night_halo_bokeh", "Đêm — hào quang + bokeh"))],
        "bokeh": [pair(("none", "Không")), pair(("bokeh_party", "Đèn tiệc mờ")), pair(("speed_streaks", "Vệt đèn đường")), pair(("stars", "Sao đêm"))],
        "transitions": [pair(("cut", "Cắt")), pair(("fade", "Mờ dần")), pair(("wipe", "Quét ngang")), pair(("engrave", "Nét khắc")), pair(("flash_white", "Chớp trắng")), pair(("fade_black", "Tối dần sang đen")), pair(("ink_drip", "Mực chảy"))],
        "hats": [pair(("none", "Không")), pair(("pith", "Mũ cối")), pair(("khan", "Khăn xếp")), pair(("cap", "Mũ lưỡi trai")), pair(("non", "Nón lá")), pair(("party", "Mũ sinh nhật")), pair(("helmet", "Mũ bảo hiểm"))],
        "fonts": ["Baloo 2", "Patrick Hand", "Be Vietnam Pro"],
        "characterPresets": (0..studio::preset_count()).map(studio::preset_character).collect::<Vec<_>>(),
        "voices": ["Kore", "Puck", "Charon", "Aoede", "Zephyr", "Leda", "Fenrir", "Orus"],
        "samples": studio::SAMPLES.iter().map(|s| s.0).collect::<Vec<_>>(),
    })
}

/// Nối đường dẫn tương đối vào thư mục dự án; từ chối đường dẫn tuyệt đối hoặc có `..` (không cho thoát khỏi thư mục).
pub fn safe_join(dir: &std::path::Path, rel: &str) -> Option<std::path::PathBuf> {
    let rel = std::path::Path::new(rel);
    (!rel.as_os_str().is_empty() && rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))).then(|| dir.join(rel))
}
