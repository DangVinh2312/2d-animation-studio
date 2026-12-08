//! Trạng thái phiên làm việc: Project + lịch sử Undo/Redo + bộ lệnh dùng chung cho UI, agent và MCP.
use crate::schema::*;
use crate::{actions::ACTIONS, uid, BGS, PROPS};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use ts_rs::TS;

macro_rules! args {
    ($(#[$m:meta])* pub struct $name:ident { $($body:tt)* }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Serialize, Deserialize, TS)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        #[ts(export, optional_fields)]
        pub struct $name { $($body)* }
    };
}

args!(/// Tạo cảnh mới ở cuối phim. Trả về sceneId.
    pub struct CreateScene {
    pub name: Option<String>,
    /// Giây. Bỏ trống = ước lượng theo lời kể
    pub duration: Option<f64>,
    /// Xem catalog.backgrounds (paper, classroom, alley, balcony, blank, room, street…), hoặc id ảnh nền tùy biến
    pub background_id: Option<String>,
    /// Lời kể/thoại của cảnh (tự chia phụ đề)
    pub narration: Option<String>,
    pub transition: Option<Transition>,
    /// Tiêu đề lớn hiện đầu cảnh
    pub title: Option<String>,
});
args!(/// Đổi phong cách vẽ thuần 2D toàn phim (22 preset, xem catalog.artStyles), nét bút (9 loại, xem catalog.brushes) và bộ làm đẹp nét: độ dày, sel-out, vân giấy, rung nét, hướng sáng, kiểu chi.
    pub struct SetArtStyle {
    #[serde(alias = "preset")] pub art_style: Option<ArtStyle>,
    /// color = bản màu; sketch = Animatic nét đen trắng
    pub render_mode: Option<RenderMode>,
    /// Ghi đè nét bút mặc định của phong cách
    #[serde(alias = "brushProfile")] pub brush: Option<Brush>,
    /// Hệ số độ dày nét 0.3..3
    pub line_weight: Option<f64>,
    /// Viền lấy màu mảng làm đậm thay cho mực đen
    pub sel_out: Option<bool>,
    /// Vân giấy 0..1
    pub grain: Option<f64>,
    /// Cường độ rung nét 0..2 (0 = tắt)
    pub boil: Option<f64>,
    /// Hướng ánh sáng toàn cảnh (độ; 45 = từ trên-trái)
    pub light_angle: Option<f64>,
    /// Kiểu tay chân cho mọi nhân vật
    pub limb_mode: Option<LimbMode>,
    /// Bảng màu hex trích từ ảnh tham chiếu
    pub palette: Option<Vec<String>>,
});
args!(/// Điều khiển hướng nhân vật, tách bạch 3 thứ: hướng đi (dx/dy của play_action), hướng thân (view + flipX) và điểm nhìn (lookAt). Ví dụ chạy sang trái mà vẫn ngoái nhìn quả cầu: flipX=true, lookAtTargetId=propInstId. Truyền time để đổi hướng giữa cảnh.
    pub struct SetCharacterOrientation {
    pub scene_id: String,
    pub actor_id: String,
    /// Giây trong cảnh; bỏ trống = hướng ban đầu của cả cảnh
    pub time: Option<f64>,
    /// front chính diện | three_quarter 3/4 | side nghiêng | back lưng
    #[serde(alias = "viewAngle")] pub view: Option<View>,
    /// Góc xoay thân liên tục theo độ, thay cho view khi cần góc lẻ: 0 = chính diện, 45 = 3/4, 90 = nghiêng hẳn (thân được dựng khối 3D rồi ép về nét 2D nên góc nào cũng liền nét). Quay lưng thì dùng view back.
    pub yaw: Option<f64>,
    /// true = thân quay sang trái, false = sang phải
    pub flip_x: Option<bool>,
    /// Điểm nhìn theo tọa độ khung hình (px)
    pub look_at_x: Option<f64>,
    pub look_at_y: Option<f64>,
    /// Hoặc nhìn theo một diễn viên / đạo cụ trong cảnh (actorId / propInstId)
    pub look_at_target_id: Option<String>,
    /// true = thôi nhìn theo, mặt hướng theo thân
    pub clear_look_at: Option<bool>,
});
args!(/// Thêm đồ họa giải thích nét tay, vẽ lộ nét dần: bar_chart / line_chart (values + labels), counter (số chạy tới values[0], text là mẫu như "{} triệu"), arrow (từ x,y kéo dài w,h), circle (vòng khoanh trong khung x,y,w,h), equation (text là công thức). Trả về explainerId.
    pub struct AddExplainerElement {
    pub scene_id: String,
    #[serde(alias = "type")] pub kind: ExplainerKind,
    pub values: Option<Vec<f64>>,
    pub labels: Option<Vec<String>>,
    pub text: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    /// Màu nhấn hex
    pub color: Option<String>,
    pub start_time: Option<f64>,
    pub end_time: Option<f64>,
    /// Số giây vẽ lộ nét
    pub reveal_duration: Option<f64>,
});
args!(/// Chuyển cảnh / intro kiểu khắc bản đồng: cảnh hiện dần qua các đường khắc song song rồi đan chéo.
    pub struct AddEngravingTransition {
    pub scene_id: String,
    /// Mật độ nét 0.3..3 (mặc định 1)
    pub density: Option<f64>,
    /// Giây (mặc định 1.2)
    pub duration: Option<f64>,
});
args!(/// Đặt nhân vật vào cảnh. Truyền characterId để dùng lại nhân vật đã có, nếu không sẽ tạo nhân vật mới từ các trường ngoại hình. Trả về actorId + characterId.
    pub struct SpawnCharacter {
    pub scene_id: String,
    pub character_id: Option<String>,
    pub name: Option<String>,
    /// Màu hex #rrggbb
    pub skin: Option<String>,
    pub hair: Option<String>,
    pub hair_style: Option<HairStyle>,
    pub hat: Option<Hat>,
    pub outfit: Option<Outfit>,
    /// Dáng người: mỗi nhân vật nên một dáng khác nhau để dễ phân biệt (người lớn: broad/tall, em bé: small…)
    pub build: Option<Build>,
    pub top: Option<String>,
    pub bottom: Option<String>,
    /// Vị trí bàn chân (px, hệ tọa độ khung hình). Mặc định giữa khung, sát mặt đất
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub scale: Option<f64>,
    /// true = quay mặt sang trái
    pub flip_x: Option<bool>,
    /// Hành động diễn suốt cảnh (xem catalog). Dùng play_action để xếp nhiều hành động
    pub action: Option<String>,
});
args!(/// Thêm một clip hành động cho diễn viên trên timeline của cảnh.
    pub struct PlayAction {
    pub scene_id: String,
    pub actor_id: String,
    pub action_name: String,
    pub start_time: f64,
    pub end_time: f64,
    pub expression: Option<Expression>,
    /// Quãng di chuyển ngang/dọc trong clip (px)
    pub dx: Option<f64>,
    pub dy: Option<f64>,
    pub easing: Option<Easing>,
});
args!(/// Đặt keyframe tư thế tự do (ghi đè hành động, nội suy giữa các mốc). hL/hR/fL/fR: đích IK tay/chân tính từ vai (tay) hoặc vị trí đứng (chân), đơn vị = chiều dài tay/chân, +x là phía trước mặt, +y hướng xuống. hip: dời hông (x, y theo chiều dài chân; y 0.5 = ngồi xổm). lean: x = độ ngả thân (radian, + là chúi về trước). head: x = độ nghiêng đầu (radian). Kết hợp các bone để tự dựng mọi dáng: ôm, cúi, tựa bàn, với tay…
    pub struct SetRigPose {
    pub scene_id: String, pub actor_id: String, pub time: f64, pub bone: Bone, pub x: f64, pub y: f64,
    /// Kiểu chi của riêng diễn viên này: anatomical (gập khớp có khóa góc) hoặc rubber_hose (uốn cong trơn)
    pub limb_mode: Option<LimbMode>,
    /// Hệ số Squash & Stretch của diễn viên (0 = tắt, 1 = mặc định)
    pub squash_stretch: Option<f64>,
});
args!(/// Cho diễn viên tương tác với diễn viên khác: hold_hands (nắm tay — tay hai người tự gặp nhau ở giữa), kiss (thơm má: chồm người, nghiêng đầu chạm má bạn diễn, mắt nhắm), hug (ôm), pat_head (xoa đầu), high_five (đập tay), arm_around (khoác vai). Tay/thân bám theo vị trí thật của bạn diễn theo thời gian. Đặt hai người đứng gần nhau (cách ~1 thân người; nắm tay có thể xa hơn); kiss/hug đẹp nhất khi người chủ động quay nghiêng (set_character_orientation view side). Gọi lại cùng kind + target để thay khoảng thời gian.
    pub struct SetInteraction { pub scene_id: String, pub actor_id: String, pub target_actor_id: String, pub kind: InteractKind, pub start_time: Option<f64>, pub end_time: Option<f64> });
args!(/// Đổi biểu cảm khuôn mặt tức thì (cắt 1 frame) tại thời điểm time. Bỏ trống expression = trả lại biểu cảm theo hành động.
    pub struct SwapFaceExpression { pub scene_id: String, pub actor_id: String, pub time: f64, pub expression: Option<Expression> });
args!(/// Đặt đạo cụ vào cảnh; có thể gắn vào tay diễn viên hoặc cho bay theo quỹ đạo parabol. Trả về propInstId.
    pub struct SpawnProp {
    pub scene_id: String,
    pub prop_id: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub scale: Option<f64>,
    /// Độ
    pub rotation: Option<f64>,
    pub attach_to_actor_id: Option<String>,
    pub hand: Option<Hand>,
    pub fly_to_x: Option<f64>,
    pub fly_to_y: Option<f64>,
    pub fly_height: Option<f64>,
    pub fly_start: Option<f64>,
    pub fly_end: Option<f64>,
});
args!(/// Uốn cong đạo cụ (-1..1), ví dụ vợt cong khi vung.
    pub struct SetPropBend { pub scene_id: String, pub prop_inst_id: String, pub bend: f64 });
args!(/// Thêm hiệu ứng truyện tranh. speed_lines bám theo đạo cụ đang bay (propId = propInstId); sweat/shock bám theo diễn viên (actorId); impact đặt tại x,y.
    pub struct AddComicVfx {
    pub scene_id: String,
    pub kind: VfxKind,
    pub start_time: f64,
    pub end_time: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub scale: Option<f64>,
    pub actor_id: Option<String>,
    pub prop_id: Option<String>,
});
args!(/// Thêm chữ: subtitle (phụ đề), title (tiêu đề lớn), bubble (bong bóng thoại bám theo actorId).
    pub struct AddText { pub scene_id: String, pub kind: TextKind, pub text: String, pub start_time: Option<f64>, pub end_time: Option<f64>, pub actor_id: Option<String> });
args!(/// Đặt camera của cảnh: vị trí/zoom đầu cảnh, đích pan/zoom cuối cảnh, và rung máy.
    pub struct SetCamera {
    pub scene_id: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub zoom: Option<f64>,
    pub to_x: Option<f64>,
    pub to_y: Option<f64>,
    pub to_zoom: Option<f64>,
    /// Cỡ cảnh điện ảnh: tự tính vị trí + zoom quanh targetActorId (kèm khoảng trống trước hướng nhìn). els | ms | mcu | cu | ots | dutch
    pub shot: Option<Shot>,
    pub target_actor_id: Option<String>,
    /// Nghiêng máy (độ)
    pub roll: Option<f64>,
    /// Thêm một lần rung máy tại thời điểm này (giây)
    pub shake_at: Option<f64>,
    pub shake_intensity: Option<f64>,
});
args!(/// Gán lời kể/thoại cho cảnh (tự chia phụ đề, ước lượng thời lượng). audioPath = đường dẫn tệp âm thanh (wav/mp3/m4a/ogg) để nhập và phân tích lip-sync.
    pub struct AddVoiceover {
    pub scene_id: String,
    pub text: String,
    /// actorId của người nói (nhép miệng theo âm thanh)
    pub speaker_id: Option<String>,
    pub audio_path: Option<String>,
    /// Do host điền sau khi nhập âm thanh — không cần truyền
    pub audio_file: Option<String>,
    pub lip_sync_frames: Option<Vec<f64>>,
    pub lip_sync_zcr: Option<Vec<f64>>,
    pub duration: Option<f64>,
});
args!(/// Ánh sáng của cảnh. day_paper_animatic: giấy trắng nét mực. night_halo_bokeh (hồi tưởng/đêm): nền đen, nhân vật + đạo cụ giữ nền trắng và được viền hào quang trắng mờ, kèm bokeh và nguồn sáng 2D.
    pub struct SetSceneLighting {
    pub scene_id: String,
    pub mode: LightMode,
    /// Bán kính hào quang (px, mặc định 14)
    pub halo_radius: Option<f64>,
    pub bokeh_preset: Option<Bokeh>,
    /// Thay toàn bộ danh sách nguồn sáng. Mỗi nguồn: targetId (propInstId/actorId) hoặc x,y; radius; angle (độ) cho chóp đèn pha, bỏ trống = quầng tròn; flicker cho nến
    pub light_cones: Option<Vec<LightCone>>,
});
args!(/// Biến hình hài 1–2 giây (có chớp trắng 2 frame lúc đổi): super_saiyan_rage (tóc dựng + vòng lửa), buff_meme_form (cơ bắp cường điệu), impact_ko_face (mắt X + vết xước).
    pub struct TriggerActorGagForm { pub scene_id: String, pub actor_id: String, pub form_id: GagForm, pub start_time: f64, pub duration: f64 });
args!(/// Decal va chạm tại x,y: wall_crack (vết nứt tỏa nhánh, nằm dưới nhân vật, giữ tới hết cảnh) hoặc impact_star (sao va chạm lóe 0.4s).
    pub struct AddImpactDecal { pub scene_id: String, pub decal_type: VfxKind, pub x: f64, pub y: f64, pub scale: Option<f64>, pub start_time: Option<f64> });
args!(/// Khung máy theo ngữ pháp điện ảnh quanh targetActorId. over_shoulder + foregroundActorId: diễn viên đó thành tiền cảnh che góc (quay lưng, phóng to, đặt ở góc dưới khung). Shot/reverse-shot: hai cảnh closeup liên tiếp, đổi targetActorId.
    pub struct SetCameraFraming { pub scene_id: String, pub shot_type: Framing, pub target_actor_id: Option<String>, pub foreground_actor_id: Option<String> });
args!(/// Nhịp vẽ tay của nhân vật toàn phim: stepped_12fps / stepped_8fps (giữ hình, đanh và có lực như FlipaClip) hoặc smooth. Máy quay, bokeh, vật bay luôn chạy mượt.
    pub struct SetLayerTiming { pub mode: Timing });
args!(/// Chuyển cảnh VÀO cảnh sceneId: cut (nhịp hài), flash_white (0.1–0.15s tại cú va chạm), fade_black (0.5–1.5s đổi chương ngày→đêm, kết phim), ink_drip (mực chảy phủ khung), fade, wipe, engrave.
    pub struct AddSceneTransition { pub scene_id: String, #[serde(rename = "type")] pub kind: Transition, pub duration: Option<f64> });
args!(/// Xóa một phần tử (diễn viên/đạo cụ/vfx/chữ) theo id trong cảnh; bỏ trống id = xóa cả cảnh.
    pub struct Remove { pub scene_id: String, pub id: Option<String> });
args!(/// (UI) Thay toàn bộ dự án sau thao tác trực tiếp. checkpoint=false khi đang kéo thả để không tạo bước undo mới.
    pub struct SetProject { pub project: Project, pub checkpoint: bool });

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "tool", content = "args", rename_all = "snake_case")]
#[ts(export)]
pub enum Command {
    CreateScene(CreateScene), SetArtStyle(SetArtStyle), SpawnCharacter(SpawnCharacter), PlayAction(PlayAction), SetRigPose(SetRigPose), SetInteraction(SetInteraction),
    SwapFaceExpression(SwapFaceExpression), SpawnProp(SpawnProp), SetPropBend(SetPropBend), AddComicVfx(AddComicVfx), AddText(AddText),
    SetCamera(SetCamera), AddVoiceover(AddVoiceover), Remove(Remove), SetCharacterOrientation(SetCharacterOrientation), AddExplainerElement(AddExplainerElement), AddEngravingTransition(AddEngravingTransition),
    SetSceneLighting(SetSceneLighting), TriggerActorGagForm(TriggerActorGagForm), AddImpactDecal(AddImpactDecal), SetCameraFraming(SetCameraFraming), SetLayerTiming(SetLayerTiming), AddSceneTransition(AddSceneTransition), SetProject(Box<SetProject>),
}

/// (tên tool, mô tả, JSON Schema tham số) cho MCP và agent.
#[cfg(feature = "schema")]
pub fn tool_specs() -> Vec<(&'static str, String, Value)> {
    fn spec<T: schemars::JsonSchema>(name: &'static str) -> (&'static str, String, Value) {
        let mut s = serde_json::to_value(schemars::schema_for!(T)).unwrap();
        let desc = s.get("description").and_then(|d| d.as_str()).unwrap_or(name).to_string();
        if let Some(o) = s.as_object_mut() { o.remove("$schema"); o.remove("title"); }
        (name, desc, s)
    }
    vec![spec::<CreateScene>("create_scene"), spec::<SetArtStyle>("set_art_style"), spec::<SpawnCharacter>("spawn_character"), spec::<PlayAction>("play_action"), spec::<SetRigPose>("set_rig_pose"), spec::<SetInteraction>("set_interaction"),
        spec::<SwapFaceExpression>("swap_face_expression"), spec::<SpawnProp>("spawn_prop"), spec::<SetPropBend>("set_prop_bend"), spec::<AddComicVfx>("add_comic_vfx"), spec::<AddText>("add_text"),
        spec::<SetCamera>("set_camera"), spec::<AddVoiceover>("add_voiceover"), spec::<Remove>("remove"),
        spec::<SetCharacterOrientation>("set_character_orientation"), spec::<AddExplainerElement>("add_explainer_element"), spec::<AddEngravingTransition>("add_engraving_transition"),
        spec::<SetSceneLighting>("set_scene_lighting"), spec::<TriggerActorGagForm>("trigger_actor_gag_form"), spec::<AddImpactDecal>("add_impact_decal"), spec::<SetCameraFraming>("set_camera_framing"), spec::<SetLayerTiming>("set_layer_timing"), spec::<AddSceneTransition>("add_scene_transition")]
}

pub fn ground_y(h: u32) -> f64 { (h as f64 * 0.8).round() }
pub fn default_scale(w: u32, h: u32) -> f64 { (if h > w { 1.7 } else { 1.35 }) * (w.min(h) as f64 / 1080.0) }
/// Ước lượng thời lượng đọc (giây) khi chưa có tệp giọng thật.
pub fn estimate_duration(t: &str) -> f64 { (((t.chars().count() as f64 / 14.0 + 0.8) * 10.0).round() / 10.0).max(3.0) }

/// Chia lời kể thành các khối phụ đề ≤ 56 ký tự, mốc thời gian tỉ lệ theo độ dài.
pub fn split_subtitles(t: &str, duration: f64) -> Vec<TextClip> {
    let (mut parts, mut cur, mut in_punct) = (Vec::<String>::new(), String::new(), false);
    for ch in t.chars() {
        let p = ".!?…,;:".contains(ch);
        if in_punct && !p { parts.push(std::mem::take(&mut cur)); }
        in_punct = p;
        cur.push(ch);
    }
    parts.push(cur);
    let mut chunks: Vec<String> = vec![];
    for p in parts.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        match chunks.last_mut() { Some(l) if l.chars().count() + 1 + p.chars().count() <= 56 => { l.push(' '); l.push_str(p); } _ => chunks.push(p.to_string()) }
    }
    let total = chunks.iter().map(|c| c.chars().count()).sum::<usize>().max(1) as f64;
    let mut at = 0.0;
    chunks.into_iter().map(|c| { let d = c.chars().count() as f64 / total * duration; let cl = TextClip { id: uid("t"), text: c, start_time: at, end_time: at + d, ..Default::default() }; at += d; cl }).collect()
}

const PRESETS: &[(&str, &str, &str, HairStyle, Hat, Outfit, &str, &str)] = &[
    ("Bé Na", "#ffe0bd", "#3b2a20", HairStyle::Long, Hat::None, Outfit::Casual, "#ff8fab", "#5c6bc0"),
    ("Tí", "#ffd9b3", "#222222", HairStyle::Short, Hat::None, Outfit::Casual, "#4fc3f7", "#455a64"),
    ("Chú bộ đội", "#f5cfa0", "#222222", HairStyle::Short, Hat::Pith, Outfit::Soldier, "#5b7a3a", "#4d6a31"),
    ("Tướng quân", "#f5cfa0", "#222222", HairStyle::Bun, Hat::Khan, Outfit::Ancient, "#b23a48", "#3d405b"),
    ("Cô Tấm", "#ffe0bd", "#2b1d16", HairStyle::Long, Hat::Non, Outfit::Ancient, "#f4a261", "#6d4c41"),
    ("Vận động viên", "#f1c27d", "#3b2a20", HairStyle::Spiky, Hat::None, Outfit::Casual, "#ffd166", "#26547c"),
];
pub fn preset_count() -> usize { PRESETS.len() }
pub fn preset_character(i: usize) -> CharacterAsset {
    let p = PRESETS[i % PRESETS.len()];
    CharacterAsset { id: uid("ch"), name: p.0.into(), skin: p.1.into(), hair: p.2.into(), hair_style: p.3, hat: p.4, outfit: p.5, top: p.6.into(), bottom: p.7.into(), build: Build::Normal }
}
pub fn new_scene(s: &Settings, name: &str, duration: f64, bg: &str) -> Scene {
    Scene { id: uid("s"), name: name.into(), duration, background_id: bg.into(), transition: Transition::Fade, camera: Camera { x: s.width as f64 / 2.0, y: s.height as f64 / 2.0, ..Default::default() }, ..Default::default() }
}
pub fn new_project(art_style: ArtStyle, width: u32, height: u32, title: &str) -> Project {
    let doodle = style_font(art_style) == "Patrick Hand";
    let settings = Settings { width, height, art_style, font: style_font(art_style).into(), stepped_fps: if art_style == ArtStyle::AnimaticInk { 12 } else { 0 }, ..Default::default() };
    let ch = preset_character(0);
    let mut sc = new_scene(&settings, "Cảnh 1", 4.0, if doodle { "paper" } else { "field" });
    sc.actors.push(Actor { id: uid("a"), character_id: ch.id.clone(), x: width as f64 / 2.0, y: ground_y(height), scale: default_scale(width, height), actions: vec![ActionClip { id: uid("ac"), action_name: "wave".into(), start_time: 0.5, end_time: 3.0, ..Default::default() }], ..Default::default() });
    Project { id: uid("film"), title: title.into(), settings, assets: Assets { characters: vec![ch], ..Default::default() }, scenes: vec![sc], ..Default::default() }
}

/// Font hợp với phong cách: nét tay cho nhóm doodle/bảng, tròn đậm cho phần còn lại.
pub fn style_font(s: ArtStyle) -> &'static str { use ArtStyle::*; if matches!(s, DoodleCrayon | WhiteboardSketch | ChalkboardSketch | StorytimeMinimal | WatercolorWash | LineArt | AnimaticInk) { "Patrick Hand" } else { "Baloo 2" } }
/// Khung máy cho một cỡ cảnh quanh diễn viên: (x, y, zoom, roll). Chừa Lead Room phía trước hướng thân.
/// Vị trí diễn viên lấy tại giây `t` của cảnh (đã cộng quãng di chuyển của các hành động).
pub fn shot_frame(s: &Settings, sc: &Scene, shot: Shot, actor: Option<&Actor>, t: f64) -> (f64, f64, f64, f64) {
    let (w, h) = (s.width as f64, s.height as f64);
    let Some(a) = actor.filter(|_| shot != Shot::Els) else { return (w / 2.0, h / 2.0, 1.0, 0.0) };
    let r = crate::actions::rig(s.art_style);
    let (body, head) = (r.height() * a.scale, r.head * a.scale);
    // (chiều cao khung nhìn thấy, tâm khung tính từ bàn chân lên)
    let (vis, up) = match shot { Shot::Cu => (head * 3.4, body - head * 1.0), Shot::Mcu | Shot::Ots => (head * 5.2, body - head * 1.7), _ => (body * 1.25, body * 0.52) };
    let zoom = (h / vis).clamp(0.2, 8.0);
    let facing = if a.view == View::Front || a.view == View::Back { 0.0 } else if a.flip_x { -1.0 } else { 1.0 };
    let at = crate::actions::actor_pose(a, t);
    let mut x = at.x + facing * (w / zoom) * 0.12;
    // Qua vai: lệch khung về phía người đối diện để vai họ lọt vào tiền cảnh
    if shot == Shot::Ots { if let Some(o) = sc.actors.iter().find(|o| o.id != a.id) { x = at.x + (o.x - at.x).signum() * (w / zoom) * 0.2; } }
    (x, at.y - up, zoom, if shot == Shot::Dutch { 12.0 } else { 0.0 })
}

pub const SAMPLES: &[(&str, &str)] = &[
    ("Chiến thắng Bạch Đằng (Chibi)", include_str!("../samples/bach_dang.json")),
    ("Cú đập cầu hụt (Cel-shading + VFX)", include_str!("../samples/dap_cau_hut.json")),
    ("Ví của tui vs cô ấy (Doodle 9:16)", include_str!("../samples/vi_cua_tui.json")),
    ("Sinh nhật năm ấy (Animatic Storytime ngày/đêm)", include_str!("../samples/animatic_storytime.json")),
];
pub fn sample(i: usize) -> Result<Project, String> { parse_project(SAMPLES.get(i).ok_or("Không có phim mẫu này")?.1) }
/// Nạp JSON từ nguồn ngoài (tệp, AI): trường thiếu lấy mặc định, giá trị ngoài miền bị kẹp lại.
pub fn parse_project(json: &str) -> Result<Project, String> {
    let mut p: Project = serde_json::from_str(json).map_err(|e| format!("JSON không đúng định dạng dự án: {e}"))?;
    p.sanitize()?;
    Ok(p)
}

const SUBDIRS: &[&str] = &["assets/characters", "assets/expressions", "assets/props", "assets/backgrounds", "cache/tts", "cache/thumbnails"];

pub struct Studio {
    pub project: Project,
    /// Thư mục dự án `.studio` (None = chỉ trong bộ nhớ)
    pub dir: Option<PathBuf>,
    /// Tăng sau mỗi thay đổi — host dùng để biết khi nào cần lưu/vẽ lại
    pub rev: u64,
    undo: Vec<Project>,
    redo: Vec<Project>,
}
impl Studio {
    pub fn new(project: Project) -> Self { Self { project, dir: None, rev: 0, undo: vec![], redo: vec![] } }
    /// Mở thư mục `.studio`; chưa có project.json thì tạo dự án mới tại đó.
    pub fn open(dir: &Path) -> Result<Self, String> {
        for d in SUBDIRS { std::fs::create_dir_all(dir.join(d)).map_err(|e| format!("Không tạo được thư mục dự án: {e}"))?; }
        let file = dir.join("project.json");
        let project = if file.exists() { parse_project(&std::fs::read_to_string(&file).map_err(|e| e.to_string())?)? } else { new_project(ArtStyle::ChibiBold, 1920, 1080, "Phim mới") };
        let s = Self { dir: Some(dir.to_path_buf()), ..Self::new(project) };
        s.save()?;
        Ok(s)
    }
    /// Ghi project.json (ghi tệp tạm rồi đổi tên để không hỏng dữ liệu nếu bị ngắt giữa chừng).
    pub fn save(&self) -> Result<(), String> {
        let Some(dir) = &self.dir else { return Ok(()) };
        let tmp = dir.join("project.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.project).map_err(|e| e.to_string())?).and_then(|_| std::fs::rename(&tmp, dir.join("project.json"))).map_err(|e| format!("Không lưu được dự án: {e}"))
    }
    /// Đường dẫn tuyệt đối của tệp tài nguyên trong thư mục dự án.
    pub fn asset_path(&self, rel: &str) -> Option<PathBuf> { crate::safe_join(self.dir.as_ref()?, rel) }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    pub fn undo(&mut self) -> bool { self.step(true) }
    pub fn redo(&mut self) -> bool { self.step(false) }
    fn step(&mut self, back: bool) -> bool {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(p) = from.pop() else { return false };
        to.push(std::mem::replace(&mut self.project, p));
        self.rev += 1;
        true
    }
    /// Thay hẳn dự án (mở tệp, phim mẫu) — xóa lịch sử.
    pub fn load(&mut self, mut project: Project) -> Result<(), String> {
        project.sanitize()?;
        self.project = project;
        self.undo.clear(); self.redo.clear(); self.rev += 1;
        Ok(())
    }

    /// Thực thi một lệnh. Lỗi → dự án giữ nguyên. Thành công → thêm bước undo.
    // ponytail: undo bằng snapshot cả Project (vài chục KB, giữ 100 bước). Chuyển sang lệnh đảo ngược/patch khi dự án lớn tới mức clone thành vấn đề.
    pub fn exec(&mut self, cmd: Command) -> Result<Value, String> {
        let checkpoint = !matches!(&cmd, Command::SetProject(a) if !a.checkpoint);
        let before = self.project.clone();
        match apply(&mut self.project, cmd).and_then(|v| self.project.sanitize().map(|_| v)) {
            Err(e) => { self.project = before; Err(e) }
            Ok(v) => {
                if checkpoint { self.undo.push(before); if self.undo.len() > 100 { self.undo.remove(0); } self.redo.clear(); }
                self.rev += 1;
                Ok(v)
            }
        }
    }
}

fn hex(v: Option<String>, d: String) -> String { v.filter(|s| s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())).unwrap_or(d) }
fn has_actor(sc: &Scene, id: &str) -> Result<(), String> { if sc.actors.iter().any(|a| a.id == id) { Ok(()) } else { Err(format!("Cảnh '{}' không có diễn viên '{id}'. Có: {:?}", sc.id, sc.actors.iter().map(|a| &a.id).collect::<Vec<_>>())) } }
fn check_action(name: &str) -> Result<(), String> { if ACTIONS.iter().any(|a| a.0 == name) { Ok(()) } else { Err(format!("Không có hành động '{name}'. Có: {}", ACTIONS.iter().map(|a| a.0).collect::<Vec<_>>().join(", "))) } }

fn apply(p: &mut Project, cmd: Command) -> Result<Value, String> {
    let (w, h) = (p.settings.width, p.settings.height);
    match cmd {
        Command::SetProject(a) => { *p = a.project; Ok(Value::Null) }
        Command::CreateScene(a) => {
            let bg = a.background_id.unwrap_or_else(|| "paper".into());
            if !BGS.iter().any(|b| b.0 == bg) && !p.assets.backgrounds.iter().any(|b| b.id == bg) { return Err(format!("Không có bối cảnh '{bg}'. Có: {}", BGS.iter().map(|b| b.0).collect::<Vec<_>>().join(", "))); }
            let text = a.narration.unwrap_or_default();
            let duration = a.duration.unwrap_or_else(|| if text.is_empty() { 4.0 } else { estimate_duration(&text) });
            let mut sc = new_scene(&p.settings, &a.name.unwrap_or_else(|| format!("Cảnh {}", p.scenes.len() + 1)), duration, &bg);
            if let Some(t) = a.transition { sc.transition = t; }
            if let Some(t) = a.title { sc.subtitles.push(TextClip { id: uid("t"), kind: TextKind::Title, text: t, start_time: 0.2, end_time: duration.min(3.5), ..Default::default() }); }
            sc.subtitles.extend(split_subtitles(&text, duration));
            sc.audio.text = text;
            let id = sc.id.clone();
            p.scenes.push(sc);
            Ok(json!({ "sceneId": id, "duration": duration }))
        }
        Command::SetArtStyle(a) => {
            let s = &mut p.settings;
            if let Some(v) = a.art_style { s.art_style = v; s.font = style_font(v).into(); s.stepped_fps = if v == ArtStyle::AnimaticInk { 12 } else { 0 }; s.style_config = StyleConfig { palette: std::mem::take(&mut s.style_config.palette), light_angle: s.style_config.light_angle, ..Default::default() }; } // đổi preset → trả các tinh chỉnh về mặc định của preset
            if let Some(v) = a.render_mode { s.render_mode = v; }
            let c = &mut s.style_config;
            if a.brush.is_some() { c.brush = a.brush; }
            if let Some(v) = a.line_weight { c.line_weight = v; }
            if a.sel_out.is_some() { c.sel_out = a.sel_out; }
            if a.grain.is_some() { c.grain = a.grain; }
            if a.boil.is_some() { c.boil = a.boil; }
            if let Some(v) = a.light_angle { c.light_angle = v; }
            if a.limb_mode.is_some() { c.limb_mode = a.limb_mode; }
            if let Some(v) = a.palette { s.style_config.palette = v.into_iter().map(|c| hex(Some(c), "#888888".into())).take(8).collect(); }
            Ok(json!({ "artStyle": s.art_style, "renderMode": s.render_mode, "styleConfig": s.style_config }))
        }
        Command::SpawnCharacter(a) => {
            if let Some(n) = &a.action { check_action(n)?; }
            let character_id = match a.character_id.filter(|id| p.assets.characters.iter().any(|c| &c.id == id)) {
                Some(id) => id,
                None => {
                    let d = preset_character(p.assets.characters.len());
                    let custom = a.name.is_some(); // nhân vật tự đặt tên: không thừa hưởng mũ/trang phục của preset xoay vòng
                    let ch = CharacterAsset { id: d.id, name: a.name.unwrap_or(d.name), skin: hex(a.skin, d.skin), hair: hex(a.hair, d.hair), hair_style: a.hair_style.unwrap_or(d.hair_style), hat: a.hat.unwrap_or(if custom { Hat::None } else { d.hat }), outfit: a.outfit.unwrap_or(if custom { Outfit::Casual } else { d.outfit }), top: hex(a.top, d.top), bottom: hex(a.bottom, d.bottom), build: a.build.unwrap_or(d.build) };
                    p.assets.characters.push(ch);
                    p.assets.characters.last().unwrap().id.clone()
                }
            };
            let sc = p.scene_mut(&a.scene_id)?;
            let actions = a.action.map(|n| vec![ActionClip { id: uid("ac"), action_name: n, start_time: 0.0, end_time: sc.duration, ..Default::default() }]).unwrap_or_default();
            let actor = Actor { id: uid("a"), character_id: character_id.clone(), x: a.x.unwrap_or(w as f64 / 2.0), y: a.y.unwrap_or(ground_y(h)), scale: a.scale.unwrap_or(default_scale(w, h)), flip_x: a.flip_x.unwrap_or(false), z_index: sc.actors.len() as f64 + 1.0, actions, ..Default::default() };
            let id = actor.id.clone();
            sc.actors.push(actor);
            Ok(json!({ "actorId": id, "characterId": character_id }))
        }
        Command::PlayAction(a) => {
            check_action(&a.action_name)?;
            let sc = p.scene_mut(&a.scene_id)?;
            has_actor(sc, &a.actor_id)?;
            sc.duration = sc.duration.max(a.end_time);
            let clip = ActionClip { id: uid("ac"), action_name: a.action_name, start_time: a.start_time, end_time: a.end_time, easing: a.easing.unwrap_or_default(), expression: a.expression, dx: a.dx, dy: a.dy };
            let id = clip.id.clone();
            sc.actors.iter_mut().find(|x| x.id == a.actor_id).unwrap().actions.push(clip);
            Ok(json!({ "clipId": id }))
        }
        Command::SetRigPose(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            has_actor(sc, &a.actor_id)?;
            let actor = sc.actors.iter_mut().find(|x| x.id == a.actor_id).unwrap();
            if a.limb_mode.is_some() { actor.limb_mode = a.limb_mode; }
            if let Some(v) = a.squash_stretch { actor.squash = v; }
            let ks = &mut actor.custom_keyframes;
            ks.retain(|k| !(k.bone == a.bone && (k.time - a.time).abs() < 1e-3));
            ks.push(BoneKeyframe { time: a.time, bone: a.bone, x: a.x, y: a.y });
            Ok(json!({ "keyframes": ks.len() }))
        }
        Command::SetInteraction(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            has_actor(sc, &a.actor_id)?; has_actor(sc, &a.target_actor_id)?;
            if a.actor_id == a.target_actor_id { return Err("Diễn viên không thể tự tương tác với chính mình".into()); }
            let (start, dur) = (a.start_time.unwrap_or(0.0).max(0.0), sc.duration);
            let end = a.end_time.unwrap_or(dur).min(dur);
            if end <= start { return Err("endTime phải lớn hơn startTime".into()); }
            let gap = { let f = |id: &str| sc.actors.iter().find(|x| x.id == id).map(|x| (x.x, x.scale)).unwrap(); let ((x0, s0), (x1, s1)) = (f(&a.actor_id), f(&a.target_actor_id)); (x1 - x0).abs() / ((s0 + s1) / 2.0).max(1e-3) };
            let reach = match a.kind { InteractKind::HoldHands | InteractKind::HighFive => 150.0, InteractKind::Hug => 190.0, _ => 110.0 };
            let actor = sc.actors.iter_mut().find(|x| x.id == a.actor_id).unwrap();
            actor.interactions.retain(|i| !(i.kind == a.kind && i.target_id == a.target_actor_id));
            actor.interactions.push(Interaction { kind: a.kind, target_id: a.target_actor_id.clone(), start_time: start, end_time: end });
            Ok(json!({ "interactions": actor.interactions.len(), "gap": gap, "note": if gap > reach { format!("Hai diễn viên đang cách nhau {gap:.0} (đã quy về scale 1) — xa hơn tầm với ~{reach:.0}; hãy đặt gần lại để tay/đầu chạm được nhau.") } else { "ok".into() } }))
        }
        Command::SwapFaceExpression(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            has_actor(sc, &a.actor_id)?;
            let fs = &mut sc.actors.iter_mut().find(|x| x.id == a.actor_id).unwrap().face_swaps;
            fs.retain(|k| (k.time - a.time).abs() >= 1e-3);
            fs.push(FaceSwap { time: a.time, expression: a.expression });
            Ok(json!({ "faceSwaps": fs.len() }))
        }
        Command::SpawnProp(a) => {
            if !PROPS.iter().any(|x| x.0 == a.prop_id) && !p.assets.props.iter().any(|x| x.id == a.prop_id) { return Err(format!("Không có đạo cụ '{}'. Có: {}", a.prop_id, PROPS.iter().map(|x| x.0).collect::<Vec<_>>().join(", "))); }
            let sc = p.scene_mut(&a.scene_id)?;
            if let Some(id) = &a.attach_to_actor_id { has_actor(sc, id)?; }
            let (x, y) = (a.x.unwrap_or(w as f64 / 2.0), a.y.unwrap_or(h as f64 / 2.0));
            let fly = (a.fly_to_x.is_some() || a.fly_to_y.is_some()).then(|| Fly { to_x: a.fly_to_x.unwrap_or(x), to_y: a.fly_to_y.unwrap_or(y), height: a.fly_height.unwrap_or(0.0), start_time: a.fly_start.unwrap_or(0.0), end_time: a.fly_end.unwrap_or(sc.duration) });
            let z_index = if a.prop_id == "motorbike" { 0.0 } else { 5.0 }; // xe nằm dưới người ngồi
            let pr = PropInst { id: uid("p"), prop_id: a.prop_id, x, y, scale: a.scale.unwrap_or(1.0), rotation: a.rotation.unwrap_or(0.0), z_index, attach: a.attach_to_actor_id.map(|actor_id| Attach { actor_id, hand: a.hand.unwrap_or_default() }), bend: 0.0, fly };
            let id = pr.id.clone();
            sc.props.push(pr);
            Ok(json!({ "propInstId": id }))
        }
        Command::SetPropBend(a) => {
            let pr = p.scene_mut(&a.scene_id)?.props.iter_mut().find(|x| x.id == a.prop_inst_id).ok_or_else(|| format!("Không tìm thấy đạo cụ '{}'", a.prop_inst_id))?;
            pr.bend = a.bend;
            Ok(Value::Null)
        }
        Command::AddComicVfx(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            if let Some(id) = &a.actor_id { has_actor(sc, id)?; }
            if let Some(id) = &a.prop_id { if !sc.props.iter().any(|x| &x.id == id) { return Err(format!("Cảnh không có đạo cụ '{id}' (cần propInstId do spawn_prop trả về)")); } }
            let v = Vfx { id: uid("v"), kind: a.kind, x: a.x.unwrap_or(w as f64 / 2.0), y: a.y.unwrap_or(h as f64 / 2.0), scale: a.scale.unwrap_or(1.0), start_time: a.start_time, end_time: a.end_time, actor_id: a.actor_id, prop_id: a.prop_id };
            let id = v.id.clone();
            sc.vfx.push(v);
            Ok(json!({ "vfxId": id }))
        }
        Command::AddText(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            if let Some(id) = &a.actor_id { has_actor(sc, id)?; }
            let start = a.start_time.unwrap_or(0.0);
            let t = TextClip { id: uid("t"), kind: a.kind, text: a.text, start_time: start, end_time: a.end_time.unwrap_or((start + 3.0).min(sc.duration)), x: None, y: None, actor_id: a.actor_id };
            let id = t.id.clone();
            sc.subtitles.push(t);
            Ok(json!({ "textId": id }))
        }
        Command::SetCamera(a) => {
            let settings = p.settings.clone();
            let sc = p.scene_mut(&a.scene_id)?;
            if let Some(id) = &a.target_actor_id { has_actor(sc, id)?; }
            if let Some(shot) = a.shot {
                let actor = a.target_actor_id.as_ref().and_then(|id| sc.actors.iter().find(|x| &x.id == id)).or(sc.actors.first());
                let (x, y, zoom, roll) = shot_frame(&settings, sc, shot, actor, 0.0);
                // Diễn viên di chuyển trong cảnh → máy bám theo (không thì khung cận sẽ trống khi họ đi khỏi vị trí gốc)
                let follow = actor.filter(|a| shot != Shot::Els && a.actions.iter().any(|c| c.dx.is_some() || c.dy.is_some())).map(|a| a.id.clone());
                sc.camera = Camera { x, y, zoom, roll, follow, easing: sc.camera.easing, shakes: std::mem::take(&mut sc.camera.shakes), ..Default::default() };
            }
            let c = &mut sc.camera;
            if let Some(v) = a.roll { c.roll = v; }
            if let Some(v) = a.x { c.x = v; }
            if let Some(v) = a.y { c.y = v; }
            if let Some(v) = a.zoom { c.zoom = v; }
            c.to_x = a.to_x.or(c.to_x); c.to_y = a.to_y.or(c.to_y); c.to_zoom = a.to_zoom.or(c.to_zoom);
            if let Some(time) = a.shake_at { c.shakes.push(Shake { time, intensity: a.shake_intensity.unwrap_or(24.0), ..Default::default() }); }
            Ok(Value::Null)
        }
        Command::AddVoiceover(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            if let Some(id) = &a.speaker_id { has_actor(sc, id)?; }
            // Có tệp giọng thật → cảnh dài ít nhất bằng giọng (+0.4s đệm), không cắt ngắn diễn xuất đã dựng; không thì ước lượng theo số chữ
            let duration = a.duration.map(|d| (((d + 0.4) * 10.0).ceil() / 10.0).max(sc.duration)).unwrap_or_else(|| sc.duration.max(estimate_duration(&a.text)));
            sc.duration = duration;
            sc.subtitles.retain(|c| c.kind != TextKind::Subtitle);
            sc.subtitles.extend(split_subtitles(&a.text, a.duration.unwrap_or(duration)));
            sc.audio = SceneAudio { text: a.text, audio_file: a.audio_file, lip_sync_frames: a.lip_sync_frames, lip_sync_zcr: a.lip_sync_zcr, speaker_id: a.speaker_id.or(sc.audio.speaker_id.take()) };
            Ok(json!({ "duration": duration, "hasAudio": sc.audio.audio_file.is_some() }))
        }
        Command::SetCharacterOrientation(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            has_actor(sc, &a.actor_id)?;
            if let Some(id) = &a.look_at_target_id { if !sc.actors.iter().any(|x| &x.id == id) && !sc.props.iter().any(|x| &x.id == id) { return Err(format!("Cảnh không có diễn viên/đạo cụ '{id}' để nhìn theo")); } }
            let look = if a.clear_look_at == Some(true) { Some(LookAt::default()) } else if a.look_at_target_id.is_some() || a.look_at_x.is_some() || a.look_at_y.is_some() { Some(LookAt { x: a.look_at_x, y: a.look_at_y, target_id: a.look_at_target_id }) } else { None };
            let actor = sc.actors.iter_mut().find(|x| x.id == a.actor_id).unwrap();
            // view=back kèm yaw = lưng 3/4 (tối đa 60°: quá nữa thì thành nhìn nghiêng); còn lại yaw tự suy ra view
            let back = a.view == Some(View::Back);
            let yaw = a.yaw.map(|d| d.clamp(0.0, if back { 60.0 } else { 90.0 }));
            let view = if back { a.view } else { yaw.map(|d| if d < 22.0 { View::Front } else if d < 68.0 { View::ThreeQuarter } else { View::Side }).or(a.view) };
            match a.time.filter(|t| *t > 1e-3) {
                Some(time) => { actor.turns.retain(|k| (k.time - time).abs() >= 1e-3); actor.turns.push(Turn { time, view, yaw, flip_x: a.flip_x, look_at: look }); }
                None => {
                    if let Some(v) = view { actor.view = v; actor.yaw = yaw; }
                    if let Some(v) = a.flip_x { actor.flip_x = v; }
                    if let Some(l) = look { actor.look_at = Some(l).filter(|l| *l != LookAt::default()); }
                }
            }
            Ok(json!({ "view": actor.view, "flipX": actor.flip_x, "turns": actor.turns.len() }))
        }
        Command::AddExplainerElement(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            let d = Explainer::default();
            let chart = matches!(a.kind, ExplainerKind::BarChart | ExplainerKind::LineChart);
            if (chart || a.kind == ExplainerKind::Counter) && a.values.as_ref().is_none_or(|v| v.is_empty()) { return Err("Cần values (ít nhất một số) cho biểu đồ / số đếm".into()); }
            if a.kind == ExplainerKind::Equation && a.text.as_ref().is_none_or(|t| t.trim().is_empty()) { return Err("Cần text cho công thức".into()); }
            let (fw, fh) = (w as f64, h as f64);
            let (dw, dh) = match a.kind { ExplainerKind::Arrow => (fw * 0.2, 0.0), ExplainerKind::Circle => (fw * 0.18, fh * 0.2), ExplainerKind::Counter | ExplainerKind::Equation => (fw * 0.5, fh * 0.16), _ => (fw * 0.5, fh * 0.48) };
            let (ew, eh) = (a.w.unwrap_or(dw), a.h.unwrap_or(dh));
            let start = a.start_time.unwrap_or(0.0);
            let e = Explainer { id: uid("e"), kind: a.kind, x: a.x.unwrap_or((fw - ew) / 2.0), y: a.y.unwrap_or(fh * 0.2), w: ew, h: eh, values: a.values.unwrap_or_default(), labels: a.labels.unwrap_or_default(), text: a.text.unwrap_or_default(), color: hex(a.color, d.color), start_time: start, end_time: a.end_time.unwrap_or(sc.duration), reveal: a.reveal_duration.unwrap_or(d.reveal) };
            let id = e.id.clone();
            sc.explainers.push(e);
            Ok(json!({ "explainerId": id }))
        }
        Command::AddEngravingTransition(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            sc.transition = Transition::Engrave;
            sc.transition_duration = a.duration.unwrap_or(1.2);
            sc.transition_density = a.density.unwrap_or(1.0);
            Ok(json!({ "transition": "engrave", "duration": sc.transition_duration }))
        }
        Command::SetSceneLighting(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            sc.lighting.mode = a.mode;
            if let Some(v) = a.halo_radius { sc.lighting.halo_radius = v; }
            if let Some(v) = a.bokeh_preset { sc.lighting.bokeh = v; }
            if let Some(v) = a.light_cones {
                for c in &v { if let Some(id) = &c.target_id { if !sc.actors.iter().any(|x| &x.id == id) && !sc.props.iter().any(|x| &x.id == id) { return Err(format!("Nguồn sáng: cảnh không có diễn viên/đạo cụ '{id}'")); } } }
                sc.lighting.cones = v;
            }
            Ok(json!({ "lighting": sc.lighting }))
        }
        Command::TriggerActorGagForm(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            let actor = sc.actors.iter_mut().find(|x| x.id == a.actor_id).ok_or_else(|| format!("Cảnh không có diễn viên '{}'", a.actor_id))?;
            actor.gags.push(Gag { form: a.form_id, start_time: a.start_time, end_time: a.start_time + a.duration.max(0.1) });
            Ok(json!({ "formId": a.form_id, "endTime": a.start_time + a.duration.max(0.1) }))
        }
        Command::AddImpactDecal(a) => {
            if !matches!(a.decal_type, VfxKind::WallCrack | VfxKind::ImpactStar) { return Err("decalType phải là wall_crack hoặc impact_star".into()); }
            let sc = p.scene_mut(&a.scene_id)?;
            let start = a.start_time.unwrap_or(0.0);
            let v = Vfx { id: uid("v"), kind: a.decal_type, x: a.x, y: a.y, scale: a.scale.unwrap_or(1.0), start_time: start, end_time: if a.decal_type == VfxKind::WallCrack { sc.duration.max(start + 0.1) } else { start + 0.4 }, actor_id: None, prop_id: None };
            let id = v.id.clone();
            sc.vfx.push(v);
            Ok(json!({ "vfxId": id }))
        }
        Command::SetCameraFraming(a) => {
            let settings = p.settings.clone();
            let sc = p.scene_mut(&a.scene_id)?;
            for id in a.target_actor_id.iter().chain(&a.foreground_actor_id) { has_actor(sc, id)?; }
            let target = a.target_actor_id.as_ref().and_then(|id| sc.actors.iter().find(|x| &x.id == id)).or(sc.actors.iter().find(|x| !x.foreground && Some(&x.id) != a.foreground_actor_id.as_ref()));
            let shot = match a.shot_type { Framing::Wide | Framing::HighAngle => Shot::Els, Framing::Medium => Shot::Ms, Framing::Closeup => Shot::Cu, Framing::OverShoulder => Shot::Ms };
            let (x, mut y, mut zoom, _) = shot_frame(&settings, sc, shot, target, 0.0);
            // ponytail: high_angle chỉ giả lập bằng khung rộng hơi cao + nghiêng nhẹ; phối cảnh từ trên xuống thật cần rig 2.5D
            let roll = if a.shot_type == Framing::HighAngle { y -= settings.height as f64 * 0.06; zoom = 1.12; -3.0 } else { 0.0 };
            let follow = target.filter(|t| shot != Shot::Els && t.actions.iter().any(|c| c.dx.is_some() || c.dy.is_some())).map(|t| t.id.clone());
            let tx = target.map(|t| t.x);
            sc.camera = Camera { x, y, zoom, roll, follow, easing: sc.camera.easing, shakes: std::mem::take(&mut sc.camera.shakes), ..Default::default() };
            if let Some(id) = &a.foreground_actor_id {
                let (vw, vh) = (settings.width as f64 / zoom, settings.height as f64 / zoom);
                let f = sc.actors.iter_mut().find(|x| &x.id == id).unwrap();
                // Đặt lưng người tiền cảnh ở góc dưới, phía đối diện nhân vật chính, cao hơn khung để chỉ lộ vai + đầu
                let side = if tx.unwrap_or(x) >= x { -1.0 } else { 1.0 };
                // Cao 0.9 khung, chân chìm dưới mép: chỉ lộ đầu + vai ở ~40% dưới của khung
                let fh = vh * 0.9;
                f.foreground = true; f.view = View::Back; f.x = x + side * vw * 0.3; f.y = y + vh * 0.5 + fh * 0.44;
                f.scale = fh / crate::actions::rig(settings.art_style).height();
            }
            Ok(json!({ "camera": sc.camera }))
        }
        Command::SetLayerTiming(a) => {
            p.settings.stepped_fps = match a.mode { Timing::Stepped12fps => 12, Timing::Stepped8fps => 8, Timing::Smooth => 0 };
            Ok(json!({ "steppedFps": p.settings.stepped_fps }))
        }
        Command::AddSceneTransition(a) => {
            let sc = p.scene_mut(&a.scene_id)?;
            sc.transition = a.kind;
            sc.transition_duration = a.duration.unwrap_or(match a.kind { Transition::FlashWhite => 0.13, Transition::FadeBlack | Transition::InkDrip => 1.0, Transition::Engrave => 1.2, _ => 0.4 });
            Ok(json!({ "transition": sc.transition, "duration": sc.transition_duration }))
        }
        Command::Remove(a) => {
            let Some(id) = a.id else {
                if p.scenes.len() < 2 { return Err("Phim phải còn ít nhất một cảnh".into()); }
                p.scene_mut(&a.scene_id)?;
                p.scenes.retain(|s| s.id != a.scene_id);
                return Ok(Value::Null);
            };
            let sc = p.scene_mut(&a.scene_id)?;
            let n = sc.actors.len() + sc.props.len() + sc.vfx.len() + sc.subtitles.len() + sc.explainers.len();
            sc.explainers.retain(|x| x.id != id);
            sc.actors.retain(|x| x.id != id);
            sc.props.retain(|x| x.id != id && x.attach.as_ref().map(|t| t.actor_id != id).unwrap_or(true));
            sc.vfx.retain(|x| x.id != id && x.actor_id.as_deref() != Some(&id) && x.prop_id.as_deref() != Some(&id));
            sc.subtitles.retain(|x| x.id != id && x.actor_id.as_deref() != Some(&id));
            if n == sc.actors.len() + sc.props.len() + sc.vfx.len() + sc.subtitles.len() + sc.explainers.len() { return Err(format!("Cảnh không có phần tử '{id}'")); }
            Ok(Value::Null)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(v: Value) -> Command { serde_json::from_value(v).unwrap() }
    /// Dựng phim mẫu Animatic hoàn toàn bằng tool (đúng cách một AI agent làm) — kiểm cả 6 tool điện ảnh.
    /// `UPDATE_SAMPLES=1 cargo test -p studio-core animatic` ghi lại samples/animatic_storytime.json.
    #[test]
    fn animatic_film_builds_with_tools_only() {
        let mut s = Studio::new(new_project(ArtStyle::AnimaticInk, 1920, 1080, "Sinh nhật năm ấy"));
        let mut run = |tool: &str, args: Value| s.exec(cmd(json!({ "tool": tool, "args": args }))).unwrap_or_else(|e| panic!("{tool}: {e}"));
        let id = |v: &Value, k: &str| v[k].as_str().unwrap().to_string();
        run("set_art_style", json!({ "artStyle": "animatic_ink" }));
        let scene = |run: &mut dyn FnMut(&str, Value) -> Value, name: &str, bg: &str, d: f64| id(&run("create_scene", json!({ "name": name, "backgroundId": bg, "duration": d, "transition": "cut" })), "sceneId");
        let g = 864.0;

        // Dàn dựng bám nhịp phim mẫu: phần lớn là cận/trung cảnh trên giấy trắng, đạo cụ tối thiểu, đêm = nền đen + hào quang + bokeh
        let spawn = |run: &mut dyn FnMut(&str, Value) -> Value, sc: &str, v: Value| { let mut v = v; v["sceneId"] = json!(sc); id(&run("spawn_character", v), "actorId") };
        let act = |run: &mut dyn FnMut(&str, Value) -> Value, sc: &str, a: &str, name: &str, t0: f64, t1: f64, expr: &str| { run("play_action", json!({ "sceneId": sc, "actorId": a, "actionName": name, "startTime": t0, "endTime": t1, "expression": expr })); };
        let (white, black, pale) = ("#ffffff", "#111111", "#f4efe4");
        // Dáng tự do: đặt thẳng đích tay/chân, hông, độ ngả thân, độ nghiêng đầu (không qua hành động dựng sẵn)
        let pose = |run: &mut dyn FnMut(&str, Value) -> Value, sc: &str, a: &str, ks: &[(&str, f64, f64)]| { for (bone, x, y) in ks { run("set_rig_pose", json!({ "sceneId": sc, "actorId": a, "time": 0.0, "bone": bone, "x": x, "y": y })); } };

        // 1. Đứng ở cửa lớp — qua vai hai bạn ngồi bàn đầu
        let s1 = scene(&mut run, "Cửa lớp", "blank", 4.0);
        let boy = run("spawn_character", json!({ "sceneId": s1, "name": "Tí", "hair": black, "hairStyle": "short", "outfit": "student", "top": white, "bottom": white, "x": 1060, "y": g }));
        let girl = run("spawn_character", json!({ "sceneId": s1, "name": "Na", "hair": pale, "hairStyle": "long", "build": "slim", "top": white, "bottom": white, "x": 3000, "y": g }));
        let mate = run("spawn_character", json!({ "sceneId": s1, "name": "Bạn học", "hair": pale, "hairStyle": "spiky", "top": white, "bottom": white, "x": 300, "y": g }));
        let (girl_ch, boy_ch, b1) = (id(&girl, "characterId"), id(&boy, "characterId"), id(&boy, "actorId"));
        run("remove", json!({ "sceneId": s1, "id": id(&girl, "actorId") }));
        act(&mut run, &s1, &b1, "idle", 0.0, 4.0, "shocked");
        pose(&mut run, &s1, &b1, &[("hL", 0.2, 0.1), ("hR", -0.2, 0.1), ("head", -0.08, 0.0)]); // hai tay nắm quai ba lô
        run("set_camera_framing", json!({ "sceneId": s1, "shotType": "over_shoulder", "targetActorId": b1, "foregroundActorId": id(&mate, "actorId") }));

        // 2. Cận mặt ngơ ngác
        let s2 = scene(&mut run, "Ngơ ngác", "blank", 2.6);
        let b2 = spawn(&mut run, &s2, json!({ "characterId": boy_ch, "x": 960, "y": g }));
        act(&mut run, &s2, &b2, "idle", 0.0, 2.6, "shocked");
        run("set_camera", json!({ "sceneId": s2, "shot": "cu", "targetActorId": b2 }));
        run("add_comic_vfx", json!({ "sceneId": s2, "kind": "sweat", "startTime": 0.8, "endTime": 2.6, "actorId": b2 }));

        // 3. Đi tới bàn — bạn nữ ngồi chỉ tay
        let s3 = scene(&mut run, "Mượn vở", "blank", 4.6);
        let g3 = spawn(&mut run, &s3, json!({ "characterId": girl_ch, "x": 1230, "y": g - 6.0, "flipX": true, "action": "sit" }));
        run("spawn_prop", json!({ "sceneId": s3, "propId": "desk", "x": 1130, "y": g + 40.0, "scale": 1.5 }));
        let b3 = spawn(&mut run, &s3, json!({ "characterId": boy_ch, "x": 420, "y": g }));
        run("set_character_orientation", json!({ "sceneId": s3, "actorId": b3, "view": "side" }));
        run("play_action", json!({ "sceneId": s3, "actorId": b3, "actionName": "walk", "startTime": 0.0, "endTime": 2.2, "dx": 380 }));
        act(&mut run, &s3, &b3, "bow", 2.2, 4.6, "neutral");
        act(&mut run, &s3, &g3, "sit", 0.0, 2.0, "neutral");
        act(&mut run, &s3, &g3, "point", 2.0, 4.6, "angry");
        run("set_camera", json!({ "sceneId": s3, "x": 980, "y": 690, "zoom": 2.2 }));

        // 4. Ngồi cạnh nhau — một người hí hoáy chép, một người khoái chí
        let s4 = scene(&mut run, "Chép bài", "blank", 4.0);
        let b4 = spawn(&mut run, &s4, json!({ "characterId": boy_ch, "x": 800, "y": g - 6.0, "action": "sit" }));
        let g4 = spawn(&mut run, &s4, json!({ "characterId": girl_ch, "x": 1100, "y": g - 6.0, "flipX": true, "action": "sit" }));
        run("spawn_prop", json!({ "sceneId": s4, "propId": "desk", "x": 950, "y": g + 50.0, "scale": 1.9 }));
        act(&mut run, &s4, &b4, "sit", 0.0, 4.0, "neutral");
        act(&mut run, &s4, &g4, "sit", 0.0, 4.0, "serene");
        pose(&mut run, &s4, &b4, &[("hR", 0.2, 0.42), ("hL", 0.34, 0.5), ("lean", 0.14, 0.0), ("head", 0.16, 0.0)]); // cúi chép bài
        pose(&mut run, &s4, &g4, &[("hR", 0.42, 0.46), ("hL", 0.12, 0.5), ("lean", 0.1, 0.0), ("head", -0.12, 0.0)]); // tựa tay lên bàn, hất mặt
        run("set_camera", json!({ "sceneId": s4, "x": 950, "y": 620, "zoom": 2.7 }));

        // 5. Nổi giận — tóc dựng chỉ nét, vòng lửa răng cưa
        let s5 = scene(&mut run, "Nổi giận", "blank", 4.0);
        let g5 = spawn(&mut run, &s5, json!({ "characterId": girl_ch, "x": 960, "y": g, "action": "stomp" }));
        run("trigger_actor_gag_form", json!({ "sceneId": s5, "actorId": g5, "formId": "super_saiyan_rage", "startTime": 0.5, "duration": 3.5 }));
        run("add_comic_vfx", json!({ "sceneId": s5, "kind": "anger_vein", "startTime": 0.2, "endTime": 4.0, "actorId": g5 }));
        run("set_camera", json!({ "sceneId": s5, "x": 960, "y": 560, "zoom": 2.3, "toZoom": 2.6 }));

        // 6. Cú đấm — chớp trắng, văng dán vào tường, nứt tường, chổi rơi
        let s6 = scene(&mut run, "Cú đấm", "blank", 3.4);
        run("add_scene_transition", json!({ "sceneId": s6, "type": "flash_white" }));
        let g6 = spawn(&mut run, &s6, json!({ "characterId": girl_ch, "x": 500, "y": g + 90.0, "scale": 2.3 }));
        let b6 = spawn(&mut run, &s6, json!({ "characterId": boy_ch, "x": 900, "y": g + 90.0, "flipX": true, "scale": 2.3 }));
        run("play_action", json!({ "sceneId": s6, "actorId": g6, "actionName": "punch", "startTime": 0.0, "endTime": 3.4 }));
        run("play_action", json!({ "sceneId": s6, "actorId": b6, "actionName": "startled", "startTime": 0.0, "endTime": 0.4 }));
        run("play_action", json!({ "sceneId": s6, "actorId": b6, "actionName": "knocked_back", "startTime": 0.4, "endTime": 3.4, "dx": 660, "dy": -230, "easing": "cubicOut" }));
        run("add_impact_decal", json!({ "sceneId": s6, "decalType": "wall_crack", "x": 1640, "y": 520, "scale": 2.6, "startTime": 0.75 }));
        run("add_impact_decal", json!({ "sceneId": s6, "decalType": "impact_star", "x": 1620, "y": 520, "scale": 2.6, "startTime": 0.75, "endTime": 1.3 }));
        run("trigger_actor_gag_form", json!({ "sceneId": s6, "actorId": b6, "formId": "impact_ko_face", "startTime": 0.75, "duration": 2.65 }));
        run("set_camera", json!({ "sceneId": s6, "shakeAt": 0.75, "shakeIntensity": 30 }));
        run("spawn_prop", json!({ "sceneId": s6, "propId": "broom", "x": 1380, "y": 200, "rotation": 25, "flyToX": 1400, "flyToY": 800, "flyHeight": 40, "flyStart": 1.3, "flyEnd": 2.0 }));

        // 7. Cận mặt mắt chữ X, vết nứt tỏa sau lưng
        let s7 = scene(&mut run, "Dán tường", "blank", 3.4);
        run("add_impact_decal", json!({ "sceneId": s7, "decalType": "wall_crack", "x": 960, "y": 520, "scale": 3.2, "startTime": 0.0 }));
        let b7 = spawn(&mut run, &s7, json!({ "characterId": boy_ch, "x": 960, "y": g }));
        act(&mut run, &s7, &b7, "idle", 0.0, 3.4, "sad");
        run("trigger_actor_gag_form", json!({ "sceneId": s7, "actorId": b7, "formId": "impact_ko_face", "startTime": 0.0, "duration": 3.4 }));
        run("add_comic_vfx", json!({ "sceneId": s7, "kind": "bump", "startTime": 0.6, "endTime": 3.4, "actorId": b7 }));
        run("set_camera", json!({ "sceneId": s7, "shot": "cu", "targetActorId": b7, "roll": -8 }));

        // 8. Hai đứa bé xíu giữa trang giấy trắng
        let s8 = scene(&mut run, "Giận dỗi", "blank", 3.0);
        let g8 = spawn(&mut run, &s8, json!({ "characterId": girl_ch, "x": 820, "y": 760, "scale": 1.6 }));
        let b8 = spawn(&mut run, &s8, json!({ "characterId": boy_ch, "x": 1120, "y": 780, "scale": 1.6, "flipX": true }));
        act(&mut run, &s8, &g8, "shake_head", 0.0, 3.0, "angry");
        act(&mut run, &s8, &b8, "bow", 0.0, 3.0, "sad");
        run("set_camera", json!({ "sceneId": s8, "x": 970, "y": 520, "zoom": 2.0 }));
        run("trigger_actor_gag_form", json!({ "sceneId": s8, "actorId": b8, "formId": "impact_ko_face", "startTime": 0.0, "duration": 3.0 }));

        // 9. Hồi tưởng: mực chảy phủ khung → chở nhau trên xe, đèn phố trôi
        let s9 = scene(&mut run, "Chở nhau", "blank", 5.0);
        run("add_scene_transition", json!({ "sceneId": s9, "type": "ink_drip", "duration": 1.2 }));
        run("spawn_prop", json!({ "sceneId": s9, "propId": "motorbike", "x": 960, "y": g, "scale": 1.7 }));
        for (name, hair, st, x, expr) in [("Na (xe)", pale, "long", 850, "serene"), ("Tí (xe)", black, "short", 985, "happy")] {
            let a = spawn(&mut run, &s9, json!({ "name": name, "hair": hair, "hairStyle": st, "hat": "helmet", "top": white, "bottom": white, "x": x, "y": g - 70.0 }));
            run("set_character_orientation", json!({ "sceneId": s9, "actorId": a, "view": "side" }));
            act(&mut run, &s9, &a, "ride", 0.0, 5.0, expr);
        }
        run("set_scene_lighting", json!({ "sceneId": s9, "mode": "night_halo_bokeh", "haloRadius": 18, "bokehPreset": "speed_streaks" }));
        run("set_camera", json!({ "sceneId": s9, "x": 960, "y": 600, "zoom": 2.2, "toX": 990 }));

        // 10. Bưng bánh ra — dây đèn, bokeh tiệc, quầng nến
        let s10 = scene(&mut run, "Bánh sinh nhật", "blank", 5.0);
        let b10 = run("spawn_character", json!({ "sceneId": s10, "characterId": boy_ch, "x": 760, "y": g, "action": "carry" }));
        let g10 = run("spawn_character", json!({ "sceneId": s10, "name": "Na (tiệc)", "hair": pale, "hairStyle": "long", "build": "slim", "hat": "party", "top": white, "bottom": white, "x": 1130, "y": g, "flipX": true }));
        let (b10a, g10a, girl_party) = (id(&b10, "actorId"), id(&g10, "actorId"), id(&g10, "characterId"));
        run("set_character_orientation", json!({ "sceneId": s10, "actorId": b10a, "view": "three_quarter" }));
        let cake = id(&run("spawn_prop", json!({ "sceneId": s10, "propId": "cake", "attachToActorId": b10a, "hand": "R" })), "propInstId");
        act(&mut run, &s10, &b10a, "carry", 0.0, 5.0, "happy");
        act(&mut run, &s10, &g10a, "startled", 0.0, 1.6, "shocked");
        act(&mut run, &s10, &g10a, "pray", 1.6, 5.0, "serene");
        run("set_scene_lighting", json!({ "sceneId": s10, "mode": "night_halo_bokeh", "haloRadius": 18, "bokehPreset": "bokeh_party", "lightCones": [{ "targetId": cake, "radius": 260, "flicker": true }] }));
        pose(&mut run, &s10, &b10a, &[("lean", 0.2, 0.0), ("head", -0.1, 0.0)]); // chồm người đưa bánh
        run("set_camera", json!({ "sceneId": s10, "x": 950, "y": 610, "zoom": 2.5, "toZoom": 2.7 }));

        // 11. Cận: chắp tay ước, mắt nhắm, má ửng
        let s11 = scene(&mut run, "Điều ước", "blank", 4.6);
        let g11 = spawn(&mut run, &s11, json!({ "characterId": girl_party, "x": 960, "y": g }));
        act(&mut run, &s11, &g11, "pray", 0.0, 4.6, "serene");
        run("set_scene_lighting", json!({ "sceneId": s11, "mode": "night_halo_bokeh", "haloRadius": 22, "bokehPreset": "bokeh_party" }));
        run("set_camera", json!({ "sceneId": s11, "shot": "mcu", "targetActorId": g11 }));
        let cam11 = s11.clone();

        // 12. Qua vai: bạn nam ngơ ngác trước cái bánh
        let s12 = scene(&mut run, "Ước gì thế?", "blank", 4.0);
        let g12 = spawn(&mut run, &s12, json!({ "characterId": girl_party, "x": 1180, "y": g, "flipX": true }));
        let b12 = spawn(&mut run, &s12, json!({ "characterId": boy_ch, "x": 700, "y": g }));
        run("spawn_prop", json!({ "sceneId": s12, "propId": "cake", "x": 960, "y": g - 40.0, "scale": 1.2 }));
        act(&mut run, &s12, &g12, "point", 0.0, 4.0, "happy");
        run("set_scene_lighting", json!({ "sceneId": s12, "mode": "night_halo_bokeh", "haloRadius": 18, "bokehPreset": "stars" }));
        run("set_camera_framing", json!({ "sceneId": s12, "shotType": "over_shoulder", "targetActorId": g12, "foregroundActorId": b12 }));
        run("add_comic_vfx", json!({ "sceneId": s12, "kind": "question", "startTime": 0.8, "endTime": 4.0, "actorId": b12 }));

        // 13. Gag: tưởng tượng mình cơ bắp cuồn cuộn
        let s13 = scene(&mut run, "Tưởng tượng", "blank", 4.6);
        let b13 = spawn(&mut run, &s13, json!({ "characterId": boy_ch, "x": 900, "y": g }));
        let g13 = spawn(&mut run, &s13, json!({ "characterId": girl_party, "x": 1200, "y": g, "flipX": true }));
        act(&mut run, &s13, &b13, "cheer", 0.0, 4.6, "angry");
        act(&mut run, &s13, &g13, "clap", 0.0, 4.6, "happy");
        run("trigger_actor_gag_form", json!({ "sceneId": s13, "actorId": b13, "formId": "buff_meme_form", "startTime": 0.0, "duration": 4.6 }));
        run("set_scene_lighting", json!({ "sceneId": s13, "mode": "night_halo_bokeh", "haloRadius": 14, "bokehPreset": "none" }));
        run("set_camera", json!({ "sceneId": s13, "x": 1050, "y": 640, "zoom": 2.4 }));

        // 13b. Na bất ngờ thơm má — tương tác: người chủ động tự chồm tới chạm má bạn diễn
        let sk = scene(&mut run, "Thơm má", "blank", 4.4);
        let bk = spawn(&mut run, &sk, json!({ "characterId": boy_ch, "x": 900, "y": g }));
        let gk = spawn(&mut run, &sk, json!({ "characterId": girl_party, "x": 985, "y": g, "flipX": true }));
        run("set_character_orientation", json!({ "sceneId": sk, "actorId": gk, "view": "side" }));
        act(&mut run, &sk, &gk, "idle", 0.0, 4.4, "happy");
        act(&mut run, &sk, &bk, "idle", 0.0, 1.5, "neutral");
        act(&mut run, &sk, &bk, "startled", 1.5, 2.3, "shocked");
        act(&mut run, &sk, &bk, "idle", 2.3, 4.4, "happy");
        let kiss = run("set_interaction", json!({ "sceneId": sk, "actorId": gk, "targetActorId": bk, "kind": "kiss", "startTime": 1.2, "endTime": 3.6 }));
        assert_eq!(kiss["note"], "ok", "hai bạn phải đứng trong tầm thơm má");
        run("add_comic_vfx", json!({ "sceneId": sk, "kind": "heart", "startTime": 1.6, "endTime": 4.4, "x": 770, "y": 640, "scale": 1.3 }));
        run("set_scene_lighting", json!({ "sceneId": sk, "mode": "night_halo_bokeh", "haloRadius": 18, "bokehPreset": "stars" }));
        run("set_camera", json!({ "sceneId": sk, "x": 945, "y": 640, "zoom": 2.5, "toZoom": 2.7 }));

        // 13c. Nắm tay nhau đi về — nhìn từ sau lưng, hai bàn tay tự gặp nhau ở giữa
        let sh = scene(&mut run, "Nắm tay", "alley", 4.2);
        let bh = spawn(&mut run, &sh, json!({ "characterId": boy_ch, "x": 870, "y": g }));
        let gh = spawn(&mut run, &sh, json!({ "characterId": girl_party, "x": 1030, "y": g }));
        for a in [&bh, &gh] { run("set_character_orientation", json!({ "sceneId": sh, "actorId": a, "view": "back" })); act(&mut run, &sh, a, "walk", 0.0, 4.2, "happy"); }
        run("set_interaction", json!({ "sceneId": sh, "actorId": bh, "targetActorId": gh, "kind": "hold_hands" }));
        run("set_scene_lighting", json!({ "sceneId": sh, "mode": "night_halo_bokeh", "haloRadius": 16, "bokehPreset": "none" }));
        run("set_camera", json!({ "sceneId": sh, "x": 950, "y": 660, "zoom": 2.3, "toZoom": 1.9 }));

        // 14. Toàn cảnh: xe dừng dưới quầng đèn
        let s14 = scene(&mut run, "Về tới ngõ", "alley", 4.0);
        run("spawn_prop", json!({ "sceneId": s14, "propId": "motorbike", "x": 900, "y": g, "scale": 1.0 }));
        let b14v = run("spawn_character", json!({ "sceneId": s14, "name": "Tí (mũ)", "hair": black, "hairStyle": "short", "hat": "helmet", "top": white, "bottom": white, "x": 800, "y": g, "scale": 1.0 }));
        let (b14, boy_helmet) = (id(&b14v, "actorId"), id(&b14v, "characterId"));
        let g14 = spawn(&mut run, &s14, json!({ "name": "Na (mũ)", "hair": pale, "hairStyle": "long", "build": "slim", "hat": "helmet", "top": white, "bottom": white, "x": 1040, "y": g, "scale": 1.0, "flipX": true }));
        act(&mut run, &s14, &b14, "talk", 0.0, 4.0, "happy");
        act(&mut run, &s14, &g14, "nod", 0.0, 4.0, "happy");
        run("set_scene_lighting", json!({ "sceneId": s14, "mode": "night_halo_bokeh", "haloRadius": 26, "bokehPreset": "none", "lightCones": [{ "x": 920, "y": 660, "radius": 380 }] }));
        run("set_camera", json!({ "sceneId": s14, "x": 930, "y": 640, "zoom": 1.5, "toZoom": 1.65 }));

        // 15. Ban công: người đứng dưới ngước lên vẫy
        let s15 = scene(&mut run, "Dưới ban công", "balcony", 4.4);
        run("add_scene_transition", json!({ "sceneId": s15, "type": "fade", "duration": 0.5 }));
        let g15 = spawn(&mut run, &s15, json!({ "characterId": girl_ch, "x": 960, "y": 508, "scale": 0.8, "action": "peek" }));
        let b15 = spawn(&mut run, &s15, json!({ "characterId": boy_helmet, "x": 520, "y": 940, "scale": 2.0, "action": "wave" }));
        run("set_character_orientation", json!({ "sceneId": s15, "actorId": b15, "view": "back", "lookAtTargetId": g15 }));
        run("set_scene_lighting", json!({ "sceneId": s15, "mode": "night_halo_bokeh", "haloRadius": 16, "bokehPreset": "stars", "lightCones": [{ "x": 960, "y": 320, "radius": 300 }] }));

        // 16. Trở về hiện tại: cận mặt rưng rưng trên giấy trắng
        let s16 = scene(&mut run, "Nhớ", "blank", 4.6);
        run("add_scene_transition", json!({ "sceneId": s16, "type": "fade_black", "duration": 1.4 }));
        let b16 = spawn(&mut run, &s16, json!({ "characterId": boy_ch, "x": 960, "y": g }));
        run("set_character_orientation", json!({ "sceneId": s16, "actorId": b16, "view": "three_quarter" }));
        act(&mut run, &s16, &b16, "idle", 0.0, 4.6, "sad");
        pose(&mut run, &s16, &b16, &[("head", -0.2, 0.0), ("lean", -0.06, 0.0)]); // ngước lên
        run("swap_face_expression", json!({ "sceneId": s16, "actorId": b16, "time": 0.0, "expression": "sad" }));
        run("set_camera", json!({ "sceneId": s16, "shot": "cu", "targetActorId": b16 }));

        // 17. Một bông hoa
        let s17 = scene(&mut run, "Bông hoa", "blank", 4.0);
        run("spawn_prop", json!({ "sceneId": s17, "propId": "flower", "x": 960, "y": 760, "scale": 3.2 }));
        run("set_camera", json!({ "sceneId": s17, "zoom": 1.0, "toZoom": 1.12 }));

        // 18. Thẻ kết viết tay trên nền đen
        let s18 = scene(&mut run, "Hết", "blank", 3.4);
        run("add_scene_transition", json!({ "sceneId": s18, "type": "fade_black", "duration": 1.2 }));
        run("set_scene_lighting", json!({ "sceneId": s18, "mode": "night_halo_bokeh", "bokehPreset": "none" }));
        run("add_text", json!({ "sceneId": s18, "kind": "chapter", "text": "hết…", "startTime": 1.0, "endTime": 3.4 }));
        let _ = cam11;

        drop(run);
        let first = s.project.scenes[0].id.clone();
        s.exec(cmd(json!({ "tool": "remove", "args": { "sceneId": first } }))).unwrap();
        let p = &s.project;
        assert_eq!((p.scenes.len(), p.settings.stepped_fps), (20, 12));
        assert_eq!((p.scenes[13].actors[1].interactions.len(), p.scenes[14].actors[0].interactions[0].kind), (1, InteractKind::HoldHands));
        assert!(p.scenes[0].actors.iter().any(|a| a.foreground && a.view == View::Back), "over_shoulder phải tạo tiền cảnh quay lưng");
        assert_eq!(p.scenes[9].lighting.mode, LightMode::NightHaloBokeh);
        assert_eq!(p.scenes[5].transition, Transition::FlashWhite);
        assert!(s.exec(cmd(json!({ "tool": "add_impact_decal", "args": { "sceneId": p.scenes[0].id, "decalType": "sweat", "x": 0, "y": 0 } }))).is_err(), "decal sai loại phải bị từ chối");
        if std::env::var("UPDATE_SAMPLES").is_ok() { std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/samples/animatic_storytime.json"), serde_json::to_string(&s.project).unwrap()).unwrap(); }
    }
    #[test]
    fn shot_tracks_a_moving_actor() {
        let mut s = Studio::new(new_project(ArtStyle::AnimeCel, 1920, 1080, "T"));
        let (scene, actor) = { let sc = &mut s.project.scenes[0]; sc.actors[0].actions = vec![ActionClip { id: "w".into(), action_name: "walk".into(), start_time: 0.0, end_time: 4.0, dx: Some(600.0), ..Default::default() }]; (sc.id.clone(), sc.actors[0].id.clone()) };
        s.exec(cmd(json!({"tool": "set_camera", "args": {"sceneId": scene, "shot": "cu", "targetActorId": actor}}))).unwrap();
        let (c, a) = (&s.project.scenes[0].camera, &s.project.scenes[0].actors[0]);
        assert!((c.x - a.x).abs() < 200.0 && c.zoom > 1.5, "khung đầu phải ôm diễn viên");
        assert_eq!(c.follow.as_deref(), Some(a.id.as_str()), "máy phải bám theo diễn viên đang đi");
        // Đứng yên → không lia
        s.project.scenes[0].actors[0].actions.clear();
        s.exec(cmd(json!({"tool": "set_camera", "args": {"sceneId": scene, "shot": "mcu", "targetActorId": actor}}))).unwrap();
        assert!(s.project.scenes[0].camera.follow.is_none());
    }
    #[test]
    fn commands_build_a_film_and_undo_redo() {
        let mut s = Studio::new(new_project(ArtStyle::AnimeCel, 1920, 1080, "T"));
        let scene = s.exec(cmd(json!({"tool": "create_scene", "args": {"backgroundId": "court", "narration": "Minh bật nhảy, vung vợt hết sức… và hụt mất rồi!"}}))).unwrap()["sceneId"].as_str().unwrap().to_string();
        let actor = s.exec(cmd(json!({"tool": "spawn_character", "args": {"sceneId": scene, "name": "Minh", "action": "badminton_smash_miss"}}))).unwrap()["actorId"].as_str().unwrap().to_string();
        let prop = s.exec(cmd(json!({"tool": "spawn_prop", "args": {"sceneId": scene, "propId": "racket", "attachToActorId": actor}}))).unwrap()["propInstId"].as_str().unwrap().to_string();
        s.exec(cmd(json!({"tool": "set_prop_bend", "args": {"sceneId": scene, "propInstId": prop, "bend": 9}}))).unwrap();
        s.exec(cmd(json!({"tool": "swap_face_expression", "args": {"sceneId": scene, "actorId": actor, "time": 1.5, "expression": "comic_impact"}}))).unwrap();
        s.exec(cmd(json!({"tool": "add_comic_vfx", "args": {"sceneId": scene, "kind": "impact", "startTime": 1.5, "endTime": 2.0}}))).unwrap();
        let sc = &s.project.scenes[1];
        assert_eq!((sc.actors.len(), sc.props[0].bend, sc.vfx.len(), sc.actors[0].face_swaps.len()), (1, 1.0, 1, 1)); // bend bị kẹp về 1
        assert!(!sc.subtitles.is_empty() && sc.subtitles.iter().all(|c| c.text.chars().count() <= 56));
        // Lệnh lỗi không đổi dự án, không thêm bước undo
        let before = s.project.clone();
        assert!(s.exec(cmd(json!({"tool": "play_action", "args": {"sceneId": scene, "actorId": actor, "actionName": "fly_to_moon", "startTime": 0, "endTime": 1}}))).is_err());
        assert!(s.exec(cmd(json!({"tool": "remove", "args": {"sceneId": "nope"}}))).is_err());
        assert_eq!(s.project, before);
        assert!(s.undo() && s.project.scenes[1].vfx.is_empty());
        assert!(s.redo() && s.project.scenes[1].vfx.len() == 1);
        // v4.3: hướng nhân vật, cỡ cảnh, đồ họa giải thích, chuyển cảnh khắc, preset + nét bút
        let n0 = s.project.scenes.len();
        s.exec(cmd(json!({"tool": "set_character_orientation", "args": {"sceneId": scene, "actorId": actor, "viewAngle": "side", "flipX": true, "lookAtTargetId": prop}}))).unwrap();
        s.exec(cmd(json!({"tool": "set_character_orientation", "args": {"sceneId": scene, "actorId": actor, "time": 1.0, "view": "three_quarter"}}))).unwrap();
        assert!(s.exec(cmd(json!({"tool": "set_character_orientation", "args": {"sceneId": scene, "actorId": actor, "lookAtTargetId": "ma"}}))).is_err());
        s.exec(cmd(json!({"tool": "set_camera", "args": {"sceneId": scene, "shot": "cu", "targetActorId": actor}}))).unwrap();
        s.exec(cmd(json!({"tool": "add_explainer_element", "args": {"sceneId": scene, "type": "bar_chart", "values": [3, 5, 9], "labels": ["A", "B", "C"]}}))).unwrap();
        assert!(s.exec(cmd(json!({"tool": "add_explainer_element", "args": {"sceneId": scene, "type": "counter"}}))).is_err());
        s.exec(cmd(json!({"tool": "add_engraving_transition", "args": {"sceneId": scene, "density": 99}}))).unwrap();
        s.exec(cmd(json!({"tool": "set_art_style", "args": {"preset": "8bit_sprite", "brushProfile": "tapered_ink", "lineWeight": 1.5}}))).unwrap();
        let sc = &s.project.scenes[1];
        let a = &sc.actors[0];
        assert_eq!((a.view, a.flip_x, a.turns.len(), sc.explainers.len(), sc.transition, sc.transition_density), (View::Side, true, 1, 1, Transition::Engrave, 3.0));
        assert!(sc.camera.zoom > 2.0 && sc.camera.x < a.x, "CU phải zoom vào và chừa khoảng trống phía trước mặt (đang quay trái)"); 
        assert_eq!((s.project.settings.art_style, s.project.settings.style_config.brush), (ArtStyle::PixelSprite, Some(Brush::TaperedInk)));
        assert_eq!(serde_json::to_value(ArtStyle::PixelSprite).unwrap(), json!("8bit_sprite"));
        assert_eq!(serde_json::from_value::<ArtStyle>(json!("cel_action")).unwrap(), ArtStyle::AnimeCel);
        for _ in 0..6 { assert!(s.undo()); }
        assert_eq!(s.project.scenes.len(), n0);
        for _ in 0..6 { assert!(s.undo()); }
        assert!(!s.undo() && s.project.scenes.len() == 1);
    }
    #[test]
    fn samples_parse_and_roundtrip_and_bad_json_is_rejected() {
        for i in 0..SAMPLES.len() {
            let p = sample(i).unwrap();
            assert!(p.total_duration() > 5.0 && p.version == "5.0");
            assert_eq!(parse_project(&serde_json::to_string(&p).unwrap()).unwrap(), p);
        }
        assert_eq!(sample(1).unwrap().scenes[1].vfx.len(), 3);
        assert!(parse_project("{\"scenes\":[]}").is_err() && parse_project("[1]").is_err());
        let p = parse_project(r#"{"settings":{"width":99999,"fps":0},"scenes":[{"duration":-5,"actors":[{"scale":1e9}]}]}"#).unwrap();
        assert_eq!((p.settings.width, p.settings.fps, p.scenes[0].duration, p.scenes[0].actors[0].scale), (4096, 1, 0.2, 20.0));
    }
    #[test]
    fn asset_path_cannot_escape_project_dir() {
        let s = Studio { dir: Some("/tmp/x.studio".into()), ..Studio::new(Project::default()) };
        assert!(s.asset_path("cache/tts/a.wav").is_some());
        assert!(s.asset_path("../secret").is_none() && s.asset_path("/etc/passwd").is_none());
    }
}
