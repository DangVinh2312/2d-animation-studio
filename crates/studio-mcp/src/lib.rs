//! studio-mcp: "Host" gom Studio + Renderer + Exporter + Vision sau một cổng gọi tool duy nhất, và MCP server (rmcp) bọc ngoài.
//! Ứng dụng Tauri và binary `studio-mcp` (stdio/HTTP) dùng chung Host nên agent CLI, MCP client và UI luôn thao tác trên cùng dữ liệu.
/// Nghiệp vụ headless của chế độ hybrid (`studio-mcp --project <dir> hybrid ...`).
pub mod hybrid;

use base64::Engine;
use rmcp::model::*;
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use studio_core::*;
use studio_renderer::{Opts, Renderer};

pub enum ToolOut { Json(Value), /** PNG + chú thích */ Image(Vec<u8>, String) }

pub struct Host {
    pub studio: Mutex<Studio>,
    pub renderer: Mutex<Renderer>,
    /// Nơi chứa FFmpeg tải về
    pub cache: PathBuf,
    pub cancel_export: AtomicBool,
    /// Gọi sau mỗi thay đổi dự án (UI vẽ lại)
    pub on_change: Box<dyn Fn() + Send + Sync>,
    /// Tiến độ xuất video (frame, tổng)
    pub on_progress: Box<dyn Fn(u32, u32) + Send + Sync>,
}

fn arg<T: serde::de::DeserializeOwned>(args: &Value, key: &str) -> Option<T> { args.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()) }

impl Host {
    pub fn new(studio: Studio, cache: PathBuf) -> Self { Self { studio: Mutex::new(studio), renderer: Mutex::new(Renderer::new()), cache, cancel_export: AtomicBool::new(false), on_change: Box::new(|| {}), on_progress: Box::new(|_, _| {}) } }
    fn lock(&self) -> std::sync::MutexGuard<'_, Studio> { self.studio.lock().unwrap_or_else(|e| e.into_inner()) }
    fn dir(&self) -> Result<PathBuf, String> { self.lock().dir.clone().ok_or_else(|| "Dự án chưa có thư mục lưu".to_string()) }

    pub fn snapshot_png(&self, t: f64, width: u32) -> Result<Vec<u8>, String> {
        let (p, dir) = { let s = self.lock(); (s.project.clone(), s.dir.clone()) };
        let pm = self.renderer.lock().unwrap_or_else(|e| e.into_inner()).render(&p, dir.as_deref(), t.clamp(0.0, p.total_duration()), width.clamp(64, 1920) / 2 * 2, Opts::default());
        pm.encode_png().map_err(|e| e.to_string())
    }

    /// Xuất MP4 (chặn tới khi xong). Bỏ trống `out` → `<dự án>.studio/exports/<tên phim>.mp4`.
    pub fn export(&self, out: Option<PathBuf>) -> Result<PathBuf, String> {
        let (p, dir) = { let s = self.lock(); (s.project.clone(), s.dir.clone()) };
        let out = match out {
            Some(o) => o,
            None => { let d = dir.clone().ok_or("Cần outputPath vì dự án chưa có thư mục lưu")?.join("exports"); std::fs::create_dir_all(&d).map_err(|e| e.to_string())?; d.join(format!("{}.mp4", p.title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect::<String>().trim())) }
        };
        if out.extension().and_then(|e| e.to_str()) != Some("mp4") { return Err("outputPath phải có đuôi .mp4".into()); }
        let ffmpeg = studio_exporter::ensure_ffmpeg(&self.cache)?;
        self.cancel_export.store(false, Ordering::Relaxed);
        studio_exporter::export_mp4(&p, dir.as_deref(), &out, &ffmpeg, &self.cancel_export, |a, b| (self.on_progress)(a, b))?;
        Ok(out)
    }

    /// Thực thi lệnh Scene Graph (có undo), lưu và báo UI.
    pub fn exec(&self, cmd: Command) -> Result<Value, String> {
        let v = { let mut s = self.lock(); let v = s.exec(cmd)?; s.save()?; v };
        (self.on_change)();
        Ok(v)
    }

    /// Cổng gọi tool chung cho MCP và agent.
    pub fn call(&self, name: &str, mut args: Value) -> Result<ToolOut, String> {
        if !args.is_object() { args = json!({}); }
        match name {
            "get_project" => { let s = self.lock(); Ok(ToolOut::Json(json!({ "project": s.project, "totalDuration": s.project.total_duration() }))) }
            "seek_and_capture" => {
                let t = arg::<f64>(&args, "t").unwrap_or(0.0);
                let l = studio_renderer::layout(&self.lock().project, t);
                // Kèm khung bao nhân vật + cảnh báo bố cục để LLM tự sửa mà không phải đoán từ ảnh
                let boxes: Vec<Value> = l["actors"].as_array().into_iter().flatten().map(|a| json!({ "id": a["id"], "feet": [a["x"], a["y"]], "height": a["height"], "halfWidth": a["halfW"], "view": a["view"], "head": a["head"] })).collect();
                Ok(ToolOut::Image(self.snapshot_png(t, arg(&args, "width").unwrap_or(960))?, format!("Khung hình tại t={t}s\n{}", json!({ "sceneId": l["sceneId"], "camera": l["camera"], "actors": boxes, "compositionIssues": l["lint"] }))))
            }
            // Giọng đọc offline: `say` của macOS → WAV → add_voiceover (nhập + lip-sync + chỉnh thời lượng cảnh).
            // ponytail: chỉ macOS; Windows/Linux truyền tệp có sẵn qua add_voiceover.audioPath, thêm piper/espeak khi cần
            "generate_voiceover" => {
                let (scene, text) = (arg::<String>(&args, "sceneId").ok_or("Thiếu sceneId")?, arg::<String>(&args, "text").filter(|t| !t.trim().is_empty()).ok_or("Thiếu text")?);
                if !cfg!(target_os = "macos") { return Err("generate_voiceover hiện chỉ chạy trên macOS — hãy dùng add_voiceover với audioPath".into()); }
                let tmp = std::env::temp_dir().join(format!("{}.wav", uid("say")));
                let out = std::process::Command::new("/usr/bin/say").args(["-v", &arg::<String>(&args, "voice").unwrap_or_else(|| "Linh".into()), "-r", &arg::<f64>(&args, "rate").unwrap_or(185.0).clamp(80.0, 400.0).to_string(), "--data-format=LEI16@22050", "-o"]).arg(&tmp).arg("--").arg(&text).output().map_err(|e| format!("Không chạy được say: {e}"))?;
                if !out.status.success() { return Err(format!("say lỗi (giọng chưa cài? xem `say -v ?`): {}", String::from_utf8_lossy(&out.stderr).trim())); }
                let r = self.call("add_voiceover", json!({ "sceneId": scene, "text": text, "speakerId": args.get("speakerId"), "audioPath": tmp }));
                let _ = std::fs::remove_file(&tmp);
                r
            }
            // Nhạc nền tổng hợp tại chỗ (không cần tệp ngoài): hộp nhạc gảy hợp âm rải + giai điệu ngũ cung, lặp liền mạch
            "generate_music" => {
                let dir = self.lock().dir.clone().ok_or("Dự án chưa có thư mục lưu")?;
                let (mood, vol) = (arg::<String>(&args, "mood").unwrap_or_else(|| "nostalgic".into()), arg::<f64>(&args, "volume").unwrap_or(0.22).clamp(0.0, 1.0));
                // (bpm, hợp âm theo nửa cung từ La3, thang giai điệu)
                let (bpm, chords, scale): (f64, [[i32; 3]; 4], [i32; 5]) = match mood.as_str() {
                    "nostalgic" => (70.0, [[0, 3, 7], [-4, 0, 3], [3, 7, 10], [-2, 2, 5]], [12, 15, 17, 19, 22]),
                    "playful" => (112.0, [[3, 7, 10], [8, 12, 15], [10, 14, 17], [3, 7, 10]], [15, 17, 19, 22, 24]),
                    "tense" => (92.0, [[0, 3, 7], [0, 3, 6], [-2, 1, 5], [-1, 2, 7]], [12, 13, 15, 18, 19]),
                    m => return Err(format!("mood '{m}' không có. Có: nostalgic, playful, tense")),
                };
                const RATE: u32 = 48_000;
                let beat = 60.0 / bpm;
                let total = (beat * 32.0 * RATE as f64) as usize; // 8 ô nhịp 4/4
                let mut out = vec![0f32; total];
                let mut pluck = |at: f64, semi: i32, gain: f64, decay: f64| {
                    let (f0, s0) = (220.0 * 2f64.powf(semi as f64 / 12.0), (at * RATE as f64) as usize);
                    for i in 0..(decay * 5.0 * RATE as f64) as usize { let t = i as f64 / RATE as f64; let v = gain * (-t / decay).exp() * ((t * 400.0).min(1.0)) * ((6.283 * f0 * t).sin() + 0.35 * (12.566 * f0 * t).sin() + 0.12 * (18.85 * f0 * t).sin()); out[(s0 + i) % total] += v as f32; } // đuôi âm quấn vòng → điểm lặp không bị cụt
                };
                let mut r = studio_core::math::Rng::new(studio_core::math::hash(&mood) | 1);
                for bar in 0..8 {
                    let c = chords[bar % 4];
                    pluck(bar as f64 * 4.0 * beat, c[0] - 12, 0.3, 1.4);
                    for k in 0..8 { pluck((bar as f64 * 4.0 + k as f64 * 0.5) * beat, c[[0, 1, 2, 1, 0, 2, 1, 2][k]], 0.12, 0.5); }
                    for k in 0..4 { if r.next() < 0.7 { pluck((bar as f64 * 4.0 + k as f64 + if r.next() < 0.3 { 0.5 } else { 0.0 }) * beat, scale[(r.next() * 5.0) as usize % 5], 0.2, 0.9); } }
                }
                let peak = out.iter().fold(0f32, |m, s| m.max(s.abs())).max(1e-6);
                for s in &mut out { *s *= 0.9 / peak; }
                let rel = format!("assets/music_{mood}.wav");
                studio_exporter::audio::write_wav(&dir.join(&rel), &out, RATE)?;
                let mut project = self.lock().project.clone();
                project.settings.bgm_file = Some(rel.clone()); project.settings.bgm_volume = vol;
                self.exec(serde_json::from_value(json!({ "tool": "set_project", "args": { "project": project, "checkpoint": true } })).map_err(|e| e.to_string())?)?;
                Ok(ToolOut::Json(json!({ "bgmFile": rel, "volume": vol, "loopSeconds": beat * 32.0 })))
            }
            "get_catalog" => Ok(ToolOut::Json({ let mut c = catalog(); c["project"] = json!(self.lock().project.assets); c })),
            // Phim trắng cho agent bắt đầu từ đầu (có undo). Cảnh đầu tiên trống — dùng luôn sceneId trả về hoặc xóa sau khi tạo cảnh khác.
            "new_project" => {
                let style = arg::<ArtStyle>(&args, "artStyle").unwrap_or(ArtStyle::AnimaticInk);
                let mut p = new_project(style, arg(&args, "width").unwrap_or(1920), arg(&args, "height").unwrap_or(1080), &arg::<String>(&args, "title").unwrap_or_else(|| "Phim mới".into()));
                p.scenes[0].actors.clear(); p.assets.characters.clear();
                let id = p.scenes[0].id.clone();
                self.exec(Command::SetProject(Box::new(SetProject { project: p, checkpoint: true })))?;
                Ok(ToolOut::Json(json!({ "sceneId": id, "artStyle": style })))
            }
            "capture_model_sheet" => {
                let (p, dir) = { let s = self.lock(); (s.project.clone(), s.dir.clone()) };
                let id = arg::<String>(&args, "characterId").ok_or("Thiếu characterId")?;
                let sheet = studio_renderer::model_sheet(&p, &id).ok_or_else(|| format!("Không có nhân vật '{id}'. Có: {:?}", p.assets.characters.iter().map(|c| &c.id).collect::<Vec<_>>()))?;
                let png = self.renderer.lock().unwrap_or_else(|e| e.into_inner()).render(&sheet, dir.as_deref(), 0.5, arg(&args, "width").unwrap_or(1280), studio_renderer::Opts::default()).encode_png().map_err(|e| e.to_string())?;
                Ok(ToolOut::Image(png, "Model sheet (trái→phải): chính diện 0°, yaw 30°, yaw 60°, nghiêng 90°, lưng, dáng bước 3/4. Cùng một khối 3D ép về nét 2D ở từng góc.".into()))
            }
            "capture_contact_sheet" => {
                let (p, dir) = { let s = self.lock(); (s.project.clone(), s.dir.clone()) };
                let (from, n) = (arg::<f64>(&args, "from").unwrap_or(0.0).max(0.0), arg::<usize>(&args, "count").unwrap_or(9).clamp(2, 16));
                let to = arg::<f64>(&args, "to").unwrap_or(p.total_duration()).clamp(from, p.total_duration());
                let times: Vec<f64> = (0..n).map(|i| from + (to - from) * i as f64 / (n - 1) as f64).map(|t| t.min(p.total_duration() - 1e-3)).collect();
                let png = self.renderer.lock().unwrap_or_else(|e| e.into_inner()).contact_sheet(&p, dir.as_deref(), &times, 480).encode_png().map_err(|e| e.to_string())?;
                Ok(ToolOut::Image(png, format!("{n} khung từ {from:.2}s đến {to:.2}s (đọc trái→phải, trên→dưới)")))
            }
            "validate_scene_composition" => {
                let p = self.lock().project.clone();
                let only = arg::<String>(&args, "sceneId");
                let (mut issues, mut seen, mut start) = (vec![], std::collections::HashSet::new(), 0.0);
                for sc in &p.scenes {
                    if only.as_ref().is_none_or(|id| id == &sc.id) {
                        // Soát 5 thời điểm trong cảnh; mỗi (luật, diễn viên) chỉ báo lần đầu
                        for k in [0.02, 0.25, 0.5, 0.75, 0.98] { for mut w in studio_renderer::lint(&p, start + sc.duration * k) {
                            if seen.insert((sc.id.clone(), w["rule"].to_string(), w["actorId"].to_string())) { w["sceneId"] = json!(sc.id); w["t"] = json!(((sc.duration * k) * 100.0).round() / 100.0); issues.push(w); }
                        } }
                    }
                    start += sc.duration;
                }
                Ok(ToolOut::Json(json!({ "ok": issues.is_empty(), "issues": issues })))
            }
            "export_storyboard" => {
                let (p, dir) = { let s = self.lock(); (s.project.clone(), s.dir.clone()) };
                let out = match arg::<String>(&args, "outputPath") { Some(o) => PathBuf::from(o), None => { let d = dir.clone().ok_or("Cần outputPath vì dự án chưa có thư mục lưu")?.join("exports"); std::fs::create_dir_all(&d).map_err(|e| e.to_string())?; d.join("storyboard.png") } };
                if out.extension().and_then(|e| e.to_str()) != Some("png") { return Err("outputPath phải có đuôi .png".into()); }
                let png = self.renderer.lock().unwrap_or_else(|e| e.into_inner()).storyboard(&p, dir.as_deref()).encode_png().map_err(|e| e.to_string())?;
                std::fs::write(&out, &png).map_err(|e| format!("Không lưu được storyboard: {e}"))?;
                Ok(ToolOut::Image(png, format!("Đã lưu storyboard: {}", out.display())))
            }
            "export_video" => Ok(ToolOut::Json(json!({ "outputPath": self.export(arg::<String>(&args, "outputPath").map(PathBuf::from))? }))),
            "analyze_reference_image" => {
                let path = PathBuf::from(arg::<String>(&args, "imagePath").ok_or("Thiếu imagePath")?);
                match arg::<String>(&args, "mode").as_deref().unwrap_or("style") {
                    "style" => {
                        let r = studio_vision::analyze_style(&path)?;
                        if arg(&args, "apply").unwrap_or(false) { self.call("set_art_style", json!({ "artStyle": r.suggested, "palette": r.palette }))?; }
                        Ok(ToolOut::Json(json!({ "palette": r.palette, "saturation": r.saturation, "brightness": r.brightness, "suggestedArtStyle": r.suggested })))
                    }
                    "asset" => {
                        let prop = arg::<String>(&args, "assetKind").as_deref() != Some("background");
                        let asset = studio_vision::import_image(&self.dir()?, &path, prop, arg(&args, "name"), arg(&args, "tolerance"), arg(&args, "feather"))?;
                        let id = asset.id.clone();
                        { let mut s = self.lock(); let mut p = s.project.clone(); if prop { p.assets.props.push(asset) } else { p.assets.backgrounds.push(asset) }; s.exec(Command::SetProject(Box::new(SetProject { project: p, checkpoint: true })))?; s.save()?; }
                        (self.on_change)();
                        Ok(ToolOut::Json(json!({ "assetId": id, "use": if prop { "spawn_prop(propId = assetId)" } else { "create_scene(backgroundId = assetId)" } })))
                    }
                    mode @ ("pose" | "scene") => {
                        let png = { let mut b = std::io::Cursor::new(Vec::new()); image::open(&path).map_err(|e| format!("Không đọc được ảnh: {e}"))?.thumbnail(1024, 1024).write_to(&mut b, image::ImageFormat::Png).map_err(|e| e.to_string())?; b.into_inner() };
                        Ok(ToolOut::Image(png, if mode == "pose" { "Hãy nhìn tư thế trong ảnh rồi gọi set_rig_pose cho từng bone hL/hR/fL/fR (và hip/lean/head nếu thân, đầu không thẳng): tay tính từ vai, chân tính từ vị trí đứng, đơn vị = chiều dài tay/chân (tay duỗi thẳng ngang = x 1, y 0; giơ thẳng lên = x 0, y -1), +x là phía trước mặt nhân vật.".into() } else { "Hãy nhìn bố cục phác thảo rồi dựng lại bằng create_scene / spawn_character / spawn_prop: tọa độ theo px của khung hình (xem studio://project/meta), y của nhân vật là vị trí bàn chân.".into() }))
                    }
                    m => Err(format!("mode '{m}' không hợp lệ (style | pose | scene | asset)")),
                }
            }
            _ => {
                // add_voiceover kèm tệp âm thanh: nhập vào dự án + phân tích lip-sync trước khi ghi Scene Graph
                if name == "add_voiceover" { if let Some(src) = arg::<String>(&args, "audioPath") { let v = studio_exporter::audio::import_voice(&self.dir()?, Path::new(&src))?; args["audioFile"] = json!(v.file); args["lipSyncFrames"] = json!(v.lip_sync); args["lipSyncZcr"] = json!(v.zcr); args["duration"] = json!(v.duration); } }
                if name == "set_project" { return Err("Tool không tồn tại: set_project".into()); }
                let cmd: Command = serde_json::from_value(json!({ "tool": name, "args": args })).map_err(|e| format!("Tham số tool '{name}' không hợp lệ: {e}"))?;
                self.exec(cmd).map(ToolOut::Json)
            }
        }
    }
}

/// Danh sách tool (tên, mô tả, JSON Schema) — MCP và agent dùng chung.
pub fn tool_specs() -> Vec<(&'static str, String, Value)> {
    let obj = |props: Value, req: &[&str]| json!({ "type": "object", "properties": props, "required": req });
    let mut v = studio_core::tool_specs();
    v.push(("get_catalog", "Danh mục dựng sẵn: hành động, đạo cụ, bối cảnh, biểu cảm, phong cách, vfx, biến hình hài, chế độ ánh sáng, bokeh, chuyển cảnh, mũ. GỌI ĐẦU TIÊN để biết id hợp lệ.".into(), obj(json!({}), &[])));
    v.push(("new_project", "Bắt đầu một phim trắng (thay phim hiện tại, hoàn tác được). Trả về sceneId của cảnh trống đầu tiên. artStyle mặc định animatic_ink (mực trên giấy, nhân vật 12 FPS).".into(), obj(json!({ "title": { "type": "string" }, "artStyle": { "type": "string" }, "width": { "type": "integer", "description": "Mặc định 1920 (dọc 9:16: 1080)" }, "height": { "type": "integer", "description": "Mặc định 1080 (dọc 9:16: 1920)" } }), &["title"])));
    v.push(("capture_model_sheet", "Chụp tờ model sheet của một nhân vật: cùng một thân dựng khối 3D được xoay 0°/30°/60°/90°/lưng và một dáng bước, ép về nét 2D. Dùng ngay sau spawn_character để biết nhân vật trông ra sao ở từng góc (dáng người, tóc, trang phục) trước khi dàn cảnh.".into(), obj(json!({ "characterId": { "type": "string" }, "width": { "type": "integer", "description": "Bề ngang ảnh, mặc định 1280" } }), &["characterId"])));
    v.push(("capture_contact_sheet", "Chụp một bảng nhiều khung hình cách đều trong khoảng [from, to] giây (tính trên cả phim) để tự duyệt CHUYỂN ĐỘNG, biến hình và chuyển cảnh. Dùng sau khi dựng xong mỗi cảnh.".into(), obj(json!({ "from": { "type": "number" }, "to": { "type": "number" }, "count": { "type": "integer", "description": "Số khung 2..16, mặc định 9" } }), &[])));
    v.push(("generate_voiceover", "Tạo giọng đọc offline (macOS `say`) cho lời kể/thoại của cảnh rồi gắn vào cảnh: tự chia phụ đề, nhép miệng speakerId, kéo dài cảnh cho vừa lời. Giọng tiếng Việt mặc định: Linh.".into(), obj(json!({ "sceneId": { "type": "string" }, "text": { "type": "string" }, "speakerId": { "type": "string", "description": "actorId của người nói" }, "voice": { "type": "string" }, "rate": { "type": "number", "description": "Từ/phút, mặc định 185" } }), &["sceneId", "text"])));
    v.push(("generate_music", "Tạo nhạc nền tổng hợp tại chỗ (hộp nhạc, lặp liền mạch) và gắn làm nhạc nền cả phim; tự mờ dần ở giây cuối khi xuất.".into(), obj(json!({ "mood": { "type": "string", "enum": ["nostalgic", "playful", "tense"], "description": "nostalgic: chậm, hoài niệm (mặc định) | playful: vui nhộn | tense: căng thẳng" }, "volume": { "type": "number", "description": "0..1, mặc định 0.22 (đủ nhỏ để không lấn giọng đọc)" } }), &[])));
    v.push(("get_project", "Đọc toàn bộ Scene Graph hiện tại (settings, nhân vật, các cảnh kèm id).".into(), obj(json!({}), &[])));
    v.push(("validate_scene_composition", "Soát lỗi bố cục điện ảnh: cắt khung đúng khớp (cổ/gối/mắt cá), cắt đầu, thiếu lead room, vượt trục 180°, phụ đề đè mặt, nhân vật ra ngoài khung. Bỏ trống sceneId = soát cả phim. Gọi sau khi dựng xong mỗi cảnh và sửa cho tới khi ok = true.".into(), obj(json!({ "sceneId": { "type": "string" } }), &[])));
    v.push(("export_storyboard", "Xuất Storyboard Sheet (PNG): lưới khung giữa mỗi cảnh kèm tên, thời lượng, lời thoại — để duyệt nhanh cả phim.".into(), obj(json!({ "outputPath": { "type": "string", "description": "Đường dẫn .png; bỏ trống = exports/storyboard.png của dự án" } }), &[])));
    v.push(("seek_and_capture", "Tua tới thời điểm t (giây, tính trên cả phim) và chụp khung hình PNG để tự kiểm tra kết quả; kèm khung bao từng nhân vật và cảnh báo bố cục (compositionIssues).".into(), obj(json!({ "t": { "type": "number" }, "width": { "type": "integer", "description": "Chiều rộng ảnh, mặc định 960" } }), &["t"])));
    v.push(("export_video", "Xuất phim ra MP4 (H.264 + AAC) qua FFmpeg. Có thể mất vài phút.".into(), obj(json!({ "outputPath": { "type": "string", "description": "Đường dẫn .mp4; bỏ trống = thư mục exports của dự án" } }), &[])));
    v.push(("analyze_reference_image", "Phân tích ảnh tham chiếu. style: trích bảng màu + gợi ý phong cách (apply=true để áp dụng). asset: nhập ảnh làm đạo cụ (tự tách nền) hoặc bối cảnh. pose / scene: trả lại ảnh kèm hướng dẫn để bạn tự dựng tư thế / bố cục bằng các tool khác.".into(), obj(json!({ "imagePath": { "type": "string" }, "mode": { "type": "string", "enum": ["style", "pose", "scene", "asset"] }, "apply": { "type": "boolean" }, "assetKind": { "type": "string", "enum": ["prop", "background"] }, "name": { "type": "string" }, "tolerance": { "type": "number", "description": "Ngưỡng tách nền 1..255 (mặc định 48; tăng nếu nền còn sót)" }, "feather": { "type": "integer", "description": "Số px làm mềm mép sau khi tách nền (mặc định 1)" } }), &["imagePath", "mode"])));
    v
}

// ---------------- MCP server ----------------
#[derive(Clone)]
pub struct Mcp(pub Arc<Host>);

pub const INSTRUCTIONS: &str = "2D Animation Studio — xưởng phim hoạt hình 2D do AI điều khiển. Bạn là đạo diễn kiêm họa sĩ diễn hoạt: tự dựng TOÀN BỘ phim bằng tool, tự xem lại khung hình và tự sửa, không hỏi lại con người trừ khi thiếu thông tin cốt truyện.\n\
QUY TRÌNH: get_catalog (id hợp lệ) → new_project hoặc get_project → với mỗi cảnh: create_scene → set_scene_lighting → spawn_character (dùng lại characterId cho cùng một nhân vật ở các cảnh sau; mỗi nhân vật một build khác nhau) → capture_model_sheet để XEM nhân vật ở mọi góc → set_character_orientation → play_action / set_rig_pose / set_interaction / swap_face_expression → spawn_prop / add_comic_vfx / add_impact_decal / trigger_actor_gag_form / add_text → set_camera_framing hoặc set_camera → add_scene_transition → seek_and_capture + capture_contact_sheet để XEM kết quả → validate_scene_composition và sửa tới khi ok → cuối cùng export_storyboard, export_video.\n\
NGỮ PHÁP ANIMATIC STORYTIME: (1) Thực tại = day_paper_animatic (giấy trắng, nét mực); hồi ức/đêm/cảm xúc = night_halo_bokeh (nền đen, nhân vật có hào quang trắng, bokeh_party cho tiệc, speed_streaks khi đi xe, stars cho đêm tĩnh, lightCones cho nến/đèn pha/ô cửa). (2) Nhịp hài: cảnh ngắn 2–4s nối bằng cut; cú va chạm = flash_white + rung máy (set_camera shakeAt) + impact_star + wall_crack + impact_ko_face; cơn giận = anger_vein rồi super_saiyan_rage; khoe sức = buff_meme_form. (3) Nhịp cảm xúc: cảnh dài 4–7s, closeup, biểu cảm serene/sad, hành động pray/cry, chuyển chương bằng fade_black hoặc ink_drip, kết phim bằng thẻ chữ add_text kind=chapter trên cảnh đêm (chữ viết tay trắng nền đen). (4) Chiều sâu: over_shoulder + foregroundActorId để có lưng người ở tiền cảnh; shot/reverse-shot = hai cảnh closeup liên tiếp đổi targetActorId; giữ nguyên bên trái/phải của hai nhân vật giữa các cảnh (trục 180°). (5) Nhân vật lao nhanh (dx lớn trong clip ngắn) tự có bóng mờ tốc độ. (6) Đạo cụ có vòng lặp riêng: cake (nến rung), flower (đung đưa), balloon. (7) Hai nhân vật CHẠM nhau thì dùng set_interaction (hold_hands, kiss, hug, pat_head, high_five, arm_around) — tay/thân tự bám theo bạn diễn, đừng tự dò keyframe tay; thơm/ôm nên thêm add_comic_vfx kind=heart và quay cận (zoom ≥ 2.2). (8) Thân nhân vật được dựng khối 3D rồi ép về nét 2D: mọi góc xoay (view hoặc yaw 0–90°) và mọi tư thế đều ra nét liền, không có nét khớp — cứ mạnh dạn đổi góc và dùng set_rig_pose với hip/lean/head để phá thế đứng đối xứng. view=back kèm yaw 20–60° = lưng 3/4 (lộ má, tai). Khi máy quay zoom ≥ ~3 (ecu), nhân vật tự được vẽ lại theo tỷ lệ cận cảnh: vai rộng, cổ to, lược quai ba lô — hãy dùng cận cảnh cho khoảnh khắc cảm xúc.\n\
QUY ƯỚC: thời gian trong tool = giây trong cảnh (seek_and_capture/capture_contact_sheet dùng giây trên cả phim); tọa độ = px khung hình, gốc trên-trái; y của nhân vật là bàn chân (mặt đất ≈ 0.8 × chiều cao khung). Lỗi tool trả về kèm cách sửa — đọc và gọi lại.";

impl Mcp {
    fn read(&self, uri: &str) -> Result<ResourceContents, String> {
        let text = |v: Value| Ok(ResourceContents::text(serde_json::to_string_pretty(&v).unwrap_or_default(), uri).with_mime_type("application/json"));
        if let Some(q) = uri.strip_prefix("studio://viewport/snapshot") {
            let t = q.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("t=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            return Ok(ResourceContents::blob(base64::engine::general_purpose::STANDARD.encode(self.0.snapshot_png(t, 960)?), uri).with_mime_type("image/png"));
        }
        let s = self.0.lock();
        let p = &s.project;
        match uri {
            "studio://project/meta" => text(json!({ "title": p.title, "settings": p.settings, "totalDuration": p.total_duration(), "scenes": p.scenes.iter().map(|sc| json!({ "id": sc.id, "name": sc.name, "duration": sc.duration })).collect::<Vec<_>>(), "dir": s.dir })),
            "studio://project/scene-graph" => text(json!(p)),
            "studio://assets/catalog" => { let mut c = catalog(); c["project"] = json!(p.assets); text(c) }
            _ => match uri.strip_prefix("studio://scenes/").and_then(|id| p.scenes.iter().find(|sc| sc.id == id)) { Some(sc) => text(json!(sc)), None => Err(format!("Không có resource '{uri}'")) },
        }
    }
}

impl ServerHandler for Mcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_resources().build()).with_server_info(Implementation::new("2d-animation-studio", env!("CARGO_PKG_VERSION"))).with_instructions(INSTRUCTIONS)
    }
    async fn list_tools(&self, _: Option<PaginatedRequestParams>, _: RequestContext<RoleServer>) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(tool_specs().into_iter().map(|(name, desc, schema)| Tool::new(name, desc, schema.as_object().cloned().unwrap_or_default())).collect()))
    }
    async fn call_tool(&self, req: CallToolRequestParams, _: RequestContext<RoleServer>) -> Result<CallToolResponse, McpError> {
        let (host, name, args) = (self.0.clone(), req.name.to_string(), req.arguments.map(Value::Object).unwrap_or(Value::Null));
        // Tool có thể chạy lâu (xuất video) → đẩy sang luồng chặn
        let out = tokio::task::spawn_blocking(move || host.call(&name, args)).await.map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok(match out {
            Ok(ToolOut::Json(v)) => CallToolResult::success(vec![ContentBlock::text(if v.is_null() { "OK".to_string() } else { v.to_string() })]),
            Ok(ToolOut::Image(png, note)) => CallToolResult::success(vec![ContentBlock::text(note), ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(png), "image/png")]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]), // lỗi nghiệp vụ trả về cho LLM tự sửa
        }.into())
    }
    async fn list_resources(&self, _: Option<PaginatedRequestParams>, _: RequestContext<RoleServer>) -> Result<ListResourcesResult, McpError> {
        let mut items = vec![Resource::new("studio://project/meta", "Thông tin dự án"), Resource::new("studio://project/scene-graph", "Scene Graph đầy đủ"), Resource::new("studio://assets/catalog", "Danh mục hành động, đạo cụ, bối cảnh, nhân vật")];
        items.extend(self.0.lock().project.scenes.iter().map(|sc| Resource::new(format!("studio://scenes/{}", sc.id), format!("Cảnh: {}", sc.name))));
        Ok(ListResourcesResult::with_all_items(items))
    }
    async fn list_resource_templates(&self, _: Option<PaginatedRequestParams>, _: RequestContext<RoleServer>) -> Result<ListResourceTemplatesResult, McpError> {
        Ok(ListResourceTemplatesResult::with_all_items(vec![ResourceTemplate::new("studio://scenes/{sceneId}", "Một cảnh"), ResourceTemplate::new("studio://viewport/snapshot?t={sec}", "Ảnh chụp khung hình (PNG) tại giây t")]))
    }
    async fn read_resource(&self, req: ReadResourceRequestParams, _: RequestContext<RoleServer>) -> Result<ReadResourceResponse, McpError> {
        let (me, uri) = (self.clone(), req.uri);
        let r = tokio::task::spawn_blocking(move || me.read(&uri)).await.map_err(|e| McpError::internal_error(e.to_string(), None))?;
        r.map(|c| ReadResourceResult::new(vec![c]).into()).map_err(|e| McpError::resource_not_found(e, None))
    }
}

/// Chạy MCP qua Streamable HTTP tại `http://127.0.0.1:<port>/mcp` (chỉ nghe loopback). Trả về cổng thực tế.
pub async fn serve_http(host: Arc<Host>, port: u16) -> Result<(u16, impl std::future::Future<Output = ()>), String> {
    use rmcp::transport::streamable_http_server::{session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService};
    let service = StreamableHttpService::new(move || Ok(Mcp(host.clone())), Arc::new(LocalSessionManager::default()), StreamableHttpServerConfig::default());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| format!("Không mở được cổng MCP {port}: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    Ok((port, async move { let _ = axum::serve(listener, axum::Router::new().nest_service("/mcp", service)).await; }))
}
