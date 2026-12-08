//! JSON Scene Graph — nguồn dữ liệu duy nhất. `#[serde(default)]` trên mọi struct = tự điền mặc định khi nạp JSON thiếu trường.
//! Kiểu TypeScript cho frontend được sinh tự động bằng ts-rs (xem .cargo/config.toml).
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub type V = [f64; 2];

macro_rules! model {
    ($(#[$m:meta])* pub struct $name:ident { $($body:tt)* }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase", default)]
        #[ts(export)]
        pub struct $name { $($body)* }
    };
}
macro_rules! choice {
    ($(#[$m:meta])* $case:literal pub enum $name:ident { $first:ident $(, $rest:ident)* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(rename_all = $case)]
        #[ts(export)]
        pub enum $name { #[default] $first $(, $rest)* }
    };
}

/// 23 phong cách vẽ thuần 2D (4 nhóm: hoạt hình, nét tay, hội họa/thủ công, in ấn/pixel)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ArtStyle {
    FlatCartoon, #[default] ChibiBold, SlapstickInk, #[serde(alias = "cel_action")] AnimeCel, RubberHose, StorytimeMinimal,
    LineArt, AnimaticInk, DoodleCrayon, WhiteboardSketch, ChalkboardSketch, MangaScreentone,
    WatercolorWash, GouacheStorybook, InkWashSumie, PaperCutout, Silhouette, WoodcutFolk,
    VintageComic, HalftonePrint, RisographPrint, EngravingCopper, #[serde(rename = "8bit_sprite")] PixelSprite,
}
choice!(/// 9 loại nét bút 2D
    "snake_case" pub enum Brush { CleanMonoline, TaperedInk, CalligraphyBrush, CrayonPencil, MarkerChalk, WoodcutChisel, EngravingHatch, PixelBresenham, LinelessSoft });
choice!(/// Góc nhìn 2D của nhân vật; trái/phải chọn bằng flipX
    "snake_case" pub enum View { Front, ThreeQuarter, Side, Back });
choice!(/// anatomical = gập khớp đúng giải phẫu; rubber_hose = uốn cong trơn như ống cao su
    "snake_case" pub enum LimbMode { Anatomical, RubberHose });
choice!(/// Cỡ cảnh: els toàn cảnh, ms trung cảnh, mcu cận vừa, cu cận mặt, ots qua vai, dutch nghiêng kịch tính
    "snake_case" pub enum Shot { Els, Ms, Mcu, Cu, Ots, Dutch });
choice!("snake_case" pub enum ExplainerKind { BarChart, LineChart, Counter, Arrow, Circle, Equation });
choice!(/// color = dựng màu đầy đủ; sketch = Animatic nét đen trắng
    "snake_case" pub enum RenderMode { Color, Sketch });
choice!("camelCase" pub enum Easing { EaseInOut, Linear, CubicOut, ElasticOut });
choice!(/// serene = nhắm mắt mỉm cười (ước nguyện, ngại ngùng)
    "snake_case" pub enum Expression { Neutral, Happy, Angry, Shocked, ComicImpact, Sad, Serene });
choice!("snake_case" pub enum HairStyle { Short, Long, Bun, Spiky, Bald });
choice!("snake_case" pub enum Hat { None, Pith, Khan, Cap, Non, Party, Helmet });
choice!("snake_case" pub enum Outfit { Casual, Soldier, Ancient, Striped, Student });
choice!("snake_case" pub enum Transition { Cut, Fade, Wipe, Engrave, FlashWhite, FadeBlack, InkDrip });
choice!(/// day_paper_animatic = giấy trắng nét mực; night_halo_bokeh = nền đêm, nhân vật có hào quang trắng tách nền
    "snake_case" pub enum LightMode { DayPaperAnimatic, NightHaloBokeh });
choice!(/// bokeh_party = đốm đèn tiệc mờ; speed_streaks = vệt đèn đường chạy ngang; stars = sao lấm tấm
    "snake_case" pub enum Bokeh { None, BokehParty, SpeedStreaks, Stars });
choice!(/// super_saiyan_rage = tóc dựng + vòng lửa; buff_meme_form = cơ bắp cường điệu; impact_ko_face = mắt chữ X + vết xước
    "snake_case" pub enum GagForm { SuperSaiyanRage, BuffMemeForm, ImpactKoFace });
choice!("camelCase" pub enum Bone { HL, HR, FL, FR, Hip, Lean, Head });
choice!("UPPERCASE" pub enum Hand { R, L });
choice!("snake_case" pub enum TextKind { Subtitle, Title, Bubble, Chapter });
choice!("snake_case" pub enum Framing { Wide, Medium, Closeup, OverShoulder, HighAngle });
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[ts(export)]
pub enum Timing { #[default] #[serde(rename = "stepped_12fps")] Stepped12fps, #[serde(rename = "stepped_8fps")] Stepped8fps, #[serde(rename = "smooth")] Smooth }
choice!("snake_case" pub enum VfxKind { SpeedLines, Impact, Sweat, Shock, AngerVein, Bump, Question, WallCrack, ImpactStar, Heart });
choice!(/// Dáng người: normal, slim (gầy), chubby (mập, bụng tròn), tall (cao, chân dài), small (nhỏ con, kiểu em bé), broad (vai rộng, người lớn)
    "snake_case" pub enum Build { Normal, Slim, Chubby, Tall, Small, Broad });
choice!("snake_case" pub enum InteractKind { HoldHands, Kiss, Hug, PatHead, HighFive, ArmAround });

model!(pub struct Project {
    pub version: String,
    pub id: String,
    pub title: String,
    pub settings: Settings,
    pub assets: Assets,
    pub scenes: Vec<Scene>,
});
model!(pub struct StyleConfig {
    /// Nét bút ghi đè nét mặc định của phong cách
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub brush: Option<Brush>,
    /// Hệ số độ dày nét (1 = mặc định của phong cách)
    pub line_weight: f64,
    /// Sel-out: viền lấy màu mảng bên trong làm đậm lên thay cho mực đen
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub sel_out: Option<bool>,
    /// Vân giấy 0..1 (bỏ trống = theo phong cách)
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub grain: Option<f64>,
    /// Cường độ rung nét (Boil) 0..2 (bỏ trống = theo phong cách)
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub boil: Option<f64>,
    /// Hướng ánh sáng toàn cảnh (độ; 45 = chiếu từ trên-trái xuống)
    pub light_angle: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub limb_mode: Option<LimbMode>,
    /// Bảng màu trích từ ảnh tham chiếu (hex)
    pub palette: Vec<String>,
});
model!(pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub render_mode: RenderMode,
    pub art_style: ArtStyle,
    pub style_config: StyleConfig,
    pub voice_id: String,
    /// Đường dẫn tương đối trong thư mục .studio
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub bgm_file: Option<String>,
    pub bgm_volume: f64,
    pub font: String,
    pub subtitle_bg: String,
    /// Nhịp vẽ tay của nhân vật (FPS giữ hình: 8 hoặc 12; 0 = mượt). Máy quay, bokeh, vật bay luôn mượt.
    pub stepped_fps: u32,
});
model!(pub struct Assets {
    pub characters: Vec<CharacterAsset>,
    pub props: Vec<ImageAsset>,
    pub backgrounds: Vec<ImageAsset>,
});
model!(pub struct CharacterAsset {
    pub id: String,
    pub name: String,
    pub skin: String,
    pub hair: String,
    pub hair_style: HairStyle,
    pub hat: Hat,
    pub outfit: Outfit,
    pub top: String,
    pub bottom: String,
    pub build: Build,
});
model!(/// Tài nguyên ảnh tùy biến (nạp từ ảnh/AI). Bối cảnh & đạo cụ dựng sẵn tham chiếu thẳng bằng tên.
    pub struct ImageAsset {
    pub id: String,
    pub name: String,
    pub image_file: String,
});
model!(pub struct Shake { pub time: f64, pub duration: f64, pub intensity: f64 });
model!(pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub to_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub to_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub to_zoom: Option<f64>,
    /// Nghiêng máy (độ) — Dutch angle
    pub roll: f64,
    /// Máy bám theo diễn viên này: khung dịch đúng bằng quãng di chuyển của họ kể từ đầu cảnh
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub follow: Option<String>,
    pub easing: Easing,
    pub shakes: Vec<Shake>,
});
model!(pub struct SceneAudio {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub audio_file: Option<String>,
    /// Biên độ 0..1, 30 giá trị mỗi giây
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub lip_sync_frames: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub speaker_id: Option<String>,
    /// Tỉ lệ đổi dấu 0..1 cùng nhịp với lipSyncFrames: cao = âm khép/xát (I, E, S), thấp = nguyên âm mở (A, O)
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub lip_sync_zcr: Option<Vec<f64>>,
});
model!(/// Nguồn sáng 2D ban đêm: bám theo đạo cụ/diễn viên (targetId) hoặc đặt tại x,y. angle trống = quầng tròn (nến, cửa sổ); có angle = chóp sáng (đèn pha).
    pub struct LightCone {
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub target_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    /// Hướng chiếu (độ, 0 = sang phải)
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub angle: Option<f64>,
    pub flicker: bool,
});
model!(pub struct Lighting {
    pub mode: LightMode,
    /// Bán kính hào quang trắng quanh nhân vật + đạo cụ ở chế độ đêm (px)
    pub halo_radius: f64,
    pub bokeh: Bokeh,
    pub cones: Vec<LightCone>,
});
model!(/// Biến hình hài tạm thời (thoát khỏi rig chuẩn) trong [startTime, endTime)
    pub struct Gag { pub form: GagForm, pub start_time: f64, pub end_time: f64 });
model!(pub struct Scene {
    pub id: String,
    pub name: String,
    pub duration: f64,
    pub background_id: String,
    pub transition: Transition,
    /// Thời lượng chuyển cảnh (giây)
    pub transition_duration: f64,
    /// Mật độ nét khắc của chuyển cảnh engrave (0.3..3)
    pub transition_density: f64,
    pub camera: Camera,
    pub actors: Vec<Actor>,
    pub props: Vec<PropInst>,
    pub vfx: Vec<Vfx>,
    pub audio: SceneAudio,
    pub subtitles: Vec<TextClip>,
    pub explainers: Vec<Explainer>,
    pub lighting: Lighting,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub note: Option<String>,
});
model!(pub struct ActionClip {
    pub id: String,
    pub action_name: String,
    pub start_time: f64,
    pub end_time: f64,
    pub easing: Easing,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub expression: Option<Expression>,
    /// Quãng di chuyển của nhân vật trong clip (px)
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub dx: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub dy: Option<f64>,
});
model!(/// Đổi lớp mặt tức thì (cắt 1 frame). expression trống = trả lại biểu cảm theo hành động.
    pub struct FaceSwap {
    pub time: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub expression: Option<Expression>,
});
model!(/// Tương tác với một diễn viên khác trong cảnh: tay/thân/đầu tự bám theo vị trí thật của bạn diễn (kể cả khi bạn diễn di chuyển).
    pub struct Interaction { pub kind: InteractKind, pub target_id: String, pub start_time: f64, pub end_time: f64 });
model!(/// Ghi đè đích IK (đơn vị: chiều dài tay/chân). Giữ nguyên trước key đầu & sau key cuối.
    pub struct BoneKeyframe { pub time: f64, pub bone: Bone, pub x: f64, pub y: f64 });
model!(/// Điểm nhìn: tọa độ sân khấu, hoặc id diễn viên/đạo cụ trong cảnh (bám theo khi mục tiêu di chuyển)
    pub struct LookAt {
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub target_id: Option<String>,
});
model!(/// Đổi hướng giữa cảnh: từ `time` trở đi áp các trường có giá trị (góc mặt chuyển mượt 0.25s)
    pub struct Turn {
    pub time: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub view: Option<View>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub yaw: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub flip_x: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub look_at: Option<LookAt>,
});
model!(/// Đồ họa giải thích nét tay: biểu đồ, số đếm, mũi tên, vòng khoanh, công thức — vẽ lộ nét dần trong `reveal` giây
    pub struct Explainer {
    pub id: String,
    pub kind: ExplainerKind,
    /// Góc trên-trái của khung (arrow: điểm đầu; circle: tâm = giữa khung)
    pub x: f64,
    pub y: f64,
    /// Kích thước khung (arrow: vectơ tới điểm cuối)
    pub w: f64,
    pub h: f64,
    pub values: Vec<f64>,
    pub labels: Vec<String>,
    /// Tiêu đề biểu đồ / công thức / mẫu số đếm (dùng {} làm chỗ điền số)
    pub text: String,
    pub color: String,
    pub start_time: f64,
    pub end_time: f64,
    pub reveal: f64,
});
model!(pub struct Actor {
    pub id: String,
    pub character_id: String,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub flip_x: bool,
    pub view: View,
    /// Góc xoay thân liên tục (độ): 0 = chính diện … 90 = nghiêng hẳn. Trống = theo `view`.
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub yaw: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub look_at: Option<LookAt>,
    pub turns: Vec<Turn>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub limb_mode: Option<LimbMode>,
    /// Hệ số Squash & Stretch (0 = tắt, 1 = mặc định của phong cách)
    pub squash: f64,
    pub z_index: f64,
    pub actions: Vec<ActionClip>,
    pub face_swaps: Vec<FaceSwap>,
    pub custom_keyframes: Vec<BoneKeyframe>,
    pub interactions: Vec<Interaction>,
    /// Tiền cảnh che góc (lưng/vai sát máy): vẽ trên cùng, không tính vào kiểm tra bố cục
    pub foreground: bool,
    pub gags: Vec<Gag>,
});
model!(pub struct Attach { pub actor_id: String, pub hand: Hand });
model!(/// Quỹ đạo parabol
    pub struct Fly { pub to_x: f64, pub to_y: f64, pub height: f64, pub start_time: f64, pub end_time: f64 });
model!(pub struct PropInst {
    pub id: String,
    pub prop_id: String,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub rotation: f64,
    pub z_index: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub attach: Option<Attach>,
    /// Độ uốn cong thủ công (-1..1); đạo cụ cầm tay còn tự uốn theo vận tốc góc
    pub bend: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub fly: Option<Fly>,
});
model!(pub struct TextClip {
    pub id: String,
    pub kind: TextKind,
    pub text: String,
    pub start_time: f64,
    pub end_time: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub actor_id: Option<String>,
});
model!(/// Comic VFX thủ tục: vạch tốc độ bám vật thể bay, vệt va chạm, giọt mồ hôi, tia giật mình
    pub struct Vfx {
    pub id: String,
    pub kind: VfxKind,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub start_time: f64,
    pub end_time: f64,
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub actor_id: Option<String>,
    /// id của PropInst mà vạch tốc độ bám theo
    #[serde(skip_serializing_if = "Option::is_none")] #[ts(optional)] pub prop_id: Option<String>,
});

impl Default for Project {
    fn default() -> Self { Self { version: "5.0".into(), id: String::new(), title: "Phim mới".into(), settings: Settings::default(), assets: Assets::default(), scenes: vec![] } }
}
impl Default for StyleConfig { fn default() -> Self { Self { brush: None, line_weight: 1.0, sel_out: None, grain: None, boil: None, light_angle: 45.0, limb_mode: None, palette: vec![] } } }
impl Default for Settings {
    fn default() -> Self { Self { width: 1920, height: 1080, fps: 30, render_mode: RenderMode::Color, art_style: ArtStyle::ChibiBold, style_config: StyleConfig::default(), voice_id: "Kore".into(), bgm_file: None, bgm_volume: 0.3, font: "Baloo 2".into(), subtitle_bg: "rgba(0,0,0,0.55)".into(), stepped_fps: 0 } }
}
impl Default for Assets { fn default() -> Self { Self { characters: vec![], props: vec![], backgrounds: vec![] } } }
impl Default for CharacterAsset {
    fn default() -> Self { Self { id: String::new(), name: "Nhân vật".into(), skin: "#ffe0bd".into(), hair: "#3b2a20".into(), hair_style: HairStyle::Short, hat: Hat::None, outfit: Outfit::Casual, top: "#4fc3f7".into(), bottom: "#455a64".into(), build: Build::Normal } }
}
impl Default for ImageAsset { fn default() -> Self { Self { id: String::new(), name: String::new(), image_file: String::new() } } }
impl Default for Shake { fn default() -> Self { Self { time: 0.0, duration: 0.6, intensity: 24.0 } } }
impl Default for Camera { fn default() -> Self { Self { x: 960.0, y: 540.0, zoom: 1.0, to_x: None, to_y: None, to_zoom: None, follow: None, roll: 0.0, easing: Easing::EaseInOut, shakes: vec![] } } }
impl Default for SceneAudio { fn default() -> Self { Self { text: String::new(), audio_file: None, lip_sync_frames: None, speaker_id: None, lip_sync_zcr: None } } }
impl Default for Scene {
    fn default() -> Self { Self { id: String::new(), name: "Cảnh".into(), duration: 4.0, background_id: "paper".into(), transition: Transition::Cut, transition_duration: 0.4, transition_density: 1.0, camera: Camera::default(), actors: vec![], props: vec![], vfx: vec![], audio: SceneAudio::default(), subtitles: vec![], explainers: vec![], lighting: Lighting::default(), note: None } }
}
impl Default for LightCone { fn default() -> Self { Self { target_id: None, x: 960.0, y: 540.0, radius: 220.0, angle: None, flicker: false } } }
impl Default for Lighting { fn default() -> Self { Self { mode: LightMode::DayPaperAnimatic, halo_radius: 14.0, bokeh: Bokeh::None, cones: vec![] } } }
impl Default for Gag { fn default() -> Self { Self { form: GagForm::SuperSaiyanRage, start_time: 0.0, end_time: 1.5 } }
}
impl Default for ActionClip { fn default() -> Self { Self { id: String::new(), action_name: "idle".into(), start_time: 0.0, end_time: 1.0, easing: Easing::EaseInOut, expression: None, dx: None, dy: None } } }
impl Default for FaceSwap { fn default() -> Self { Self { time: 0.0, expression: None } } }
impl Default for BoneKeyframe { fn default() -> Self { Self { time: 0.0, bone: Bone::HR, x: 0.0, y: 0.0 } } }
impl Default for Actor { fn default() -> Self { Self { id: String::new(), character_id: String::new(), x: 960.0, y: 864.0, scale: 1.0, flip_x: false, view: View::Front, yaw: None, look_at: None, turns: vec![], limb_mode: None, squash: 1.0, z_index: 1.0, actions: vec![], face_swaps: vec![], custom_keyframes: vec![], interactions: vec![], foreground: false, gags: vec![] } } }
impl Default for Interaction { fn default() -> Self { Self { kind: InteractKind::HoldHands, target_id: String::new(), start_time: 0.0, end_time: 1.0 } } }
impl Default for Attach { fn default() -> Self { Self { actor_id: String::new(), hand: Hand::R } } }
impl Default for LookAt { fn default() -> Self { Self { x: None, y: None, target_id: None } } }
impl Default for Turn { fn default() -> Self { Self { time: 0.0, view: None, yaw: None, flip_x: None, look_at: None } } }
impl Default for Explainer { fn default() -> Self { Self { id: String::new(), kind: ExplainerKind::BarChart, x: 480.0, y: 220.0, w: 960.0, h: 520.0, values: vec![], labels: vec![], text: String::new(), color: "#e63946".into(), start_time: 0.0, end_time: 4.0, reveal: 1.2 } } }
impl Default for Fly { fn default() -> Self { Self { to_x: 0.0, to_y: 0.0, height: 0.0, start_time: 0.0, end_time: 1.0 } } }
impl Default for PropInst { fn default() -> Self { Self { id: String::new(), prop_id: "star".into(), x: 960.0, y: 540.0, scale: 1.0, rotation: 0.0, z_index: 0.0, attach: None, bend: 0.0, fly: None } } }
impl Default for TextClip { fn default() -> Self { Self { id: String::new(), kind: TextKind::Subtitle, text: String::new(), start_time: 0.0, end_time: 2.0, x: None, y: None, actor_id: None } } }
impl Default for Vfx { fn default() -> Self { Self { id: String::new(), kind: VfxKind::Impact, x: 960.0, y: 540.0, scale: 1.0, start_time: 0.0, end_time: 0.6, actor_id: None, prop_id: None } } }

impl Project {
    /// Kẹp các giá trị về miền hợp lệ sau khi nạp từ nguồn ngoài (tệp, AI, MCP).
    pub fn sanitize(&mut self) -> Result<(), String> {
        if self.scenes.is_empty() { return Err("Dự án không có cảnh nào".into()); }
        let s = &mut self.settings;
        s.width = (s.width.clamp(64, 4096) / 2) * 2; // H.264 cần kích thước chẵn
        s.height = (s.height.clamp(64, 4096) / 2) * 2;
        s.fps = s.fps.clamp(1, 60);
        s.bgm_volume = fin(s.bgm_volume, 0.3).clamp(0.0, 1.0);
        let c = &mut s.style_config;
        c.line_weight = fin(c.line_weight, 1.0).clamp(0.3, 3.0);
        c.light_angle = fin(c.light_angle, 45.0);
        c.grain = c.grain.map(|v| fin(v, 0.0).clamp(0.0, 1.0));
        c.boil = c.boil.map(|v| fin(v, 1.0).clamp(0.0, 2.0));
        if self.id.is_empty() { self.id = crate::uid("film"); }
        self.version = "5.0".into();
        if s.stepped_fps > 0 { s.stepped_fps = s.stepped_fps.clamp(4, 30); }
        for sc in &mut self.scenes {
            sc.duration = fin(sc.duration, 4.0).clamp(0.2, 900.0);
            sc.camera.zoom = fin(sc.camera.zoom, 1.0).clamp(0.2, 8.0);
            sc.camera.roll = fin(sc.camera.roll, 0.0).clamp(-45.0, 45.0);
            sc.transition_duration = fin(sc.transition_duration, 0.4).clamp(0.1, 3.0);
            sc.transition_density = fin(sc.transition_density, 1.0).clamp(0.3, 3.0);
            sc.lighting.halo_radius = fin(sc.lighting.halo_radius, 14.0).clamp(0.0, 60.0);
            sc.lighting.cones.truncate(8);
            for c in &mut sc.lighting.cones { c.radius = fin(c.radius, 220.0).clamp(10.0, 4000.0); c.x = fin(c.x, 0.0); c.y = fin(c.y, 0.0); }
            for e in &mut sc.explainers { span(&mut e.start_time, &mut e.end_time); e.reveal = fin(e.reveal, 1.2).clamp(0.0, 30.0); e.values.truncate(24); for v in &mut e.values { *v = fin(*v, 0.0); } if e.id.is_empty() { e.id = crate::uid("e"); } }
            if sc.id.is_empty() { sc.id = crate::uid("s"); }
            for a in &mut sc.actors {
                a.scale = fin(a.scale, 1.0).clamp(0.05, 20.0);
                a.squash = fin(a.squash, 1.0).clamp(0.0, 4.0);
                if a.id.is_empty() { a.id = crate::uid("a"); }
                for c in &mut a.actions { span(&mut c.start_time, &mut c.end_time); if c.id.is_empty() { c.id = crate::uid("ac"); } }
                for g in &mut a.gags { span(&mut g.start_time, &mut g.end_time); }
                for k in &mut a.custom_keyframes { k.x = fin(k.x, 0.0).clamp(-3.0, 3.0); k.y = fin(k.y, 0.0).clamp(-3.0, 3.0); }
            }
            for p in &mut sc.props {
                p.scale = fin(p.scale, 1.0).clamp(0.05, 20.0);
                p.bend = fin(p.bend, 0.0).clamp(-1.0, 1.0);
                if p.id.is_empty() { p.id = crate::uid("p"); }
                if let Some(f) = &mut p.fly { span(&mut f.start_time, &mut f.end_time); }
            }
            for c in &mut sc.subtitles { span(&mut c.start_time, &mut c.end_time); if c.id.is_empty() { c.id = crate::uid("t"); } }
            for v in &mut sc.vfx { span(&mut v.start_time, &mut v.end_time); if v.id.is_empty() { v.id = crate::uid("v"); } }
            if let Some(f) = &mut sc.audio.lip_sync_zcr { for v in f.iter_mut() { *v = fin(*v, 0.0).clamp(0.0, 1.0); } }
            if let Some(f) = &mut sc.audio.lip_sync_frames { for v in f.iter_mut() { *v = fin(*v, 0.0).clamp(0.0, 1.0); } }
        }
        Ok(())
    }
    pub fn total_duration(&self) -> f64 { self.scenes.iter().map(|s| s.duration).sum() }
    /// Thời gian toàn phim T → (chỉ số cảnh, thời gian cục bộ, thời điểm bắt đầu cảnh)
    pub fn locate(&self, t: f64) -> (usize, f64, f64) {
        let mut start = 0.0;
        for (i, sc) in self.scenes.iter().enumerate() {
            if t < start + sc.duration || i + 1 == self.scenes.len() { return (i, (t - start).clamp(0.0, sc.duration), start); }
            start += sc.duration;
        }
        (0, 0.0, 0.0)
    }
    pub fn scene_mut(&mut self, id: &str) -> Result<&mut Scene, String> { self.scenes.iter_mut().find(|s| s.id == id).ok_or_else(|| format!("Không tìm thấy cảnh '{id}'")) }
}
fn fin(v: f64, d: f64) -> f64 { if v.is_finite() { v } else { d } }
fn span(a: &mut f64, b: &mut f64) { *a = fin(*a, 0.0).max(0.0); *b = fin(*b, *a + 1.0).max(*a + 0.05); }
