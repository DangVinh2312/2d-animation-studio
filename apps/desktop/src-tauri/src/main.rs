//! Ứng dụng desktop: giữ Host (Studio + Renderer + Exporter + Vision) làm nguồn sự thật, phục vụ UI qua lệnh Tauri và phục vụ LLM ngoài qua MCP HTTP.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, MutexGuard};
use studio_core::*;
use studio_mcp::{Host, ToolOut};
use studio_renderer::Opts;
use tauri::{ipc::Response, Emitter, Manager, State};

struct Ctx { host: Arc<Host>, /** Thư mục chứa các dự án `.studio` */ root: PathBuf, mcp_port: AtomicU16, /** Tiến trình agent CLI đang chạy */ agent: Arc<std::sync::Mutex<Option<std::process::Child>>> }
type R<T> = Result<T, String>;
impl Ctx {
    fn studio(&self) -> MutexGuard<'_, Studio> { self.host.studio.lock().unwrap_or_else(|e| e.into_inner()) }
    fn state(&self) -> Value {
        let (s, port) = (self.studio(), self.mcp_port.load(Ordering::Relaxed));
        json!({ "project": s.project, "dir": s.dir, "canUndo": s.can_undo(), "canRedo": s.can_redo(), "mcpUrl": (port > 0).then(|| format!("http://127.0.0.1:{port}/mcp")) })
    }
    /// Chuyển sang dự án khác (lưu dự án hiện tại trước).
    fn switch(&self, studio: Studio) -> R<Value> {
        { let mut s = self.studio(); s.save()?; *s = studio; s.save()?; if let Some(d) = &s.dir { let _ = std::fs::write(self.root.join(".last"), d.to_string_lossy().as_bytes()); } }
        self.host.renderer.lock().unwrap_or_else(|e| e.into_inner()).clear();
        Ok(self.state())
    }
}

#[tauri::command]
fn init(c: State<Ctx>) -> Value {
    json!({ "selftest": std::env::var("STUDIO_SELFTEST").is_ok(), "catalog": catalog(), "state": c.state(), "tools": studio_mcp::tool_specs().into_iter().map(|(name, description, schema)| json!({ "name": name, "description": description, "schema": schema })).collect::<Vec<_>>() })
}
/// Webview báo lỗi/nhật ký về terminal (webview của Tauri không có console nhìn thấy được khi chạy thường).
#[tauri::command]
fn debug_log(msg: String) { eprintln!("[ui] {msg}"); }
/// Chỉ dùng cho tự kiểm (STUDIO_SELFTEST): ghi ảnh canvas (data URL) ra tệp trong thư mục tạm.
#[tauri::command]
fn debug_dump(name: String, data_url: String) -> R<PathBuf> {
    if std::env::var("STUDIO_SELFTEST").is_err() { return Err("chỉ dùng khi tự kiểm".into()); }
    let path = std::env::temp_dir().join(Path::new(&name).file_name().ok_or("tên tệp không hợp lệ")?);
    std::fs::write(&path, B64.decode(data_url.split(',').nth(1).unwrap_or("")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(path)
}
#[tauri::command]
fn get_state(c: State<Ctx>) -> Value { c.state() }
/// UI đẩy bản Scene Graph đã sửa. Không ghi đĩa ngay — luồng autosave lo.
#[tauri::command]
fn set_project(c: State<Ctx>, project: Project, checkpoint: bool) -> R<()> { c.studio().exec(Command::SetProject(Box::new(SetProject { project, checkpoint }))).map(|_| ()) }
#[tauri::command]
fn undo(c: State<Ctx>) -> Value { c.studio().undo(); c.state() }
#[tauri::command]
fn redo(c: State<Ctx>) -> Value { c.studio().redo(); c.state() }

/// Khung hình xem trước: [u32 rộng][u32 cao][u32 độ dài JSON][JSON bố cục cho gizmo][RGBA thô].
#[tauri::command(async)]
fn frame(c: State<Ctx>, t: f64, width: u32, subtitles: bool, onion: bool) -> Response {
    let (p, dir) = { let s = c.studio(); (s.project.clone(), s.dir.clone()) };
    let pm = c.host.renderer.lock().unwrap_or_else(|e| e.into_inner()).render(&p, dir.as_deref(), t, width, Opts { subtitles, onion });
    let layout = studio_renderer::layout(&p, t).to_string().into_bytes();
    let mut out = Vec::with_capacity(12 + layout.len() + pm.data().len());
    for v in [pm.width(), pm.height(), layout.len() as u32] { out.extend_from_slice(&v.to_le_bytes()); }
    out.extend_from_slice(&layout);
    out.extend_from_slice(pm.data());
    Response::new(out)
}

/// Ảnh thu nhỏ (data URL PNG) vẽ bằng chính renderer: kind = scene | bg | char | prop. `char` nhận id nhân vật hoặc `preset:<n>`.
#[tauri::command(async)]
fn preview(c: State<Ctx>, kind: String, id: String) -> R<String> {
    let (src, dir) = { let s = c.studio(); (s.project.clone(), s.dir.clone()) };
    let mut p = Project { settings: src.settings.clone(), assets: src.assets.clone(), ..Default::default() };
    let (mut t, mut width) = (0.0, 208);
    match kind.as_str() {
        "scene" => { let sc = src.scenes.iter().find(|s| s.id == id).ok_or("Không có cảnh")?.clone(); t = sc.duration * 0.45; p.scenes.push(sc); width = 160; }
        "bg" => p.scenes.push(new_scene(&p.settings, "", 1.0, &id)),
        "char" | "prop" => {
            (p.settings.width, p.settings.height) = (400, 400);
            let mut sc = new_scene(&p.settings, "", 1.0, "paper");
            if kind == "char" {
                let character_id = match id.strip_prefix("preset:") { Some(n) => { let ch = preset_character(n.parse().unwrap_or(0)); p.assets.characters.push(ch.clone()); ch.id } None => id };
                sc.actors.push(Actor { id: "a".into(), character_id, x: 200.0, y: 385.0, scale: 360.0 / actions::rig(p.settings.art_style).height(), ..Default::default() });
                p.settings.height = 480; sc.actors[0].y = 465.0; sc.actors[0].scale *= 1.2;
            } else {
                let tall = ["flag", "stake", "sword", "racket"].contains(&id.as_str());
                let scale = match id.as_str() { "rope" => 0.42, "boat" => 1.05, _ if tall => 1.5, _ => 2.6 };
                sc.props.push(PropInst { id: "p".into(), prop_id: id, x: 200.0, y: if tall { 350.0 } else { 270.0 }, scale, ..Default::default() });
            }
            p.scenes.push(sc); width = 160;
        }
        _ => return Err("kind không hợp lệ".into()),
    }
    let pm = c.host.renderer.lock().unwrap_or_else(|e| e.into_inner()).render(&p, dir.as_deref(), t, width, Opts::default());
    Ok(format!("data:image/png;base64,{}", B64.encode(pm.encode_png().map_err(|e| e.to_string())?)))
}

/// Cổng gọi tool cho các thao tác "thêm" của UI (dùng chung đường với MCP).
#[tauri::command]
async fn call_tool(c: State<'_, Ctx>, name: String, args: Value) -> R<Value> {
    let host = c.host.clone();
    match tauri::async_runtime::spawn_blocking(move || host.call(&name, args)).await.map_err(|e| e.to_string())?? {
        ToolOut::Json(v) => Ok(json!({ "json": v })),
        ToolOut::Image(png, note) => Ok(json!({ "image": B64.encode(png), "note": note })),
    }
}

#[tauri::command]
fn list_projects(c: State<Ctx>) -> Vec<Value> {
    let mut v: Vec<(std::time::SystemTime, Value)> = std::fs::read_dir(&c.root).into_iter().flatten().flatten().filter_map(|e| {
        let file = e.path().join("project.json");
        let title = serde_json::from_str::<Value>(&std::fs::read_to_string(&file).ok()?).ok()?["title"].as_str()?.to_string();
        Some((file.metadata().and_then(|m| m.modified()).ok()?, json!({ "dir": e.path(), "title": title })))
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}
#[tauri::command]
fn open_project(c: State<Ctx>, dir: String) -> R<Value> { c.switch(Studio::open(Path::new(&dir))?) }
/// Tạo dự án mới trong thư mục dự án mặc định, từ phim mẫu hoặc phim trống.
#[tauri::command]
fn create_project(c: State<Ctx>, sample: Option<usize>, art_style: Option<ArtStyle>, width: Option<u32>, height: Option<u32>) -> R<Value> {
    let project = match sample { Some(i) => studio_core::sample(i)?, None => new_project(art_style.unwrap_or_default(), width.unwrap_or(1920), height.unwrap_or(1080), "Phim mới") };
    let mut s = Studio::open(&c.root.join(format!("{}.studio", uid("phim"))))?;
    s.load(project)?;
    c.switch(s)
}

/// Chép một tệp (nhạc nền) vào dự án, trả đường dẫn tương đối.
#[tauri::command]
fn import_file(c: State<Ctx>, path: String) -> R<String> {
    let src = Path::new(&path);
    let ext = src.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).filter(|e| ["mp3", "wav", "m4a", "aac", "ogg"].contains(&e.as_str())).ok_or("Cần tệp âm thanh mp3 / wav / m4a / ogg")?;
    let rel = format!("assets/audio/{}.{ext}", uid("bgm"));
    let dst = c.studio().asset_path(&rel).ok_or("Dự án chưa có thư mục lưu")?;
    std::fs::create_dir_all(dst.parent().unwrap()).and_then(|_| std::fs::copy(src, &dst)).map_err(|e| format!("Không chép được tệp: {e}"))?;
    Ok(rel)
}
/// Đọc tệp tài nguyên trong thư mục dự án (âm thanh để nghe thử). Đường dẫn bị giới hạn trong thư mục dự án.
#[tauri::command(async)]
fn read_asset(c: State<Ctx>, rel: String) -> R<Response> {
    let path = c.studio().asset_path(&rel).ok_or("Đường dẫn tài nguyên không hợp lệ")?;
    std::fs::read(path).map(Response::new).map_err(|e| format!("Không đọc được '{rel}': {e}"))
}
// ---------------- Agent CLI: AI ngoài điều khiển Studio qua MCP in-app ----------------
/// (id, nhãn, binary). Model local chạy qua vòng lặp agent của `codex --oss`.
const AGENTS: &[(&str, &str, &str)] = &[("claude", "Claude Code", "claude"), ("codex", "Codex CLI", "codex"), ("antigravity", "Antigravity (agy)", "agy"), ("ollama", "Model local · Ollama", "ollama"), ("lmstudio", "Model local · LM Studio", "lms")];
/// App GUI trên macOS không thừa hưởng PATH của shell → tự thêm các thư mục hay chứa CLI.
// ponytail: chỉ dò tên binary Unix; Windows cần thêm đuôi .exe/.cmd khi đóng gói cho Windows
fn tool_path() -> std::ffi::OsString {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut dirs: Vec<PathBuf> = [".local/bin", ".cargo/bin", ".bun/bin", ".npm-global/bin", ".volta/bin", ".lmstudio/bin"].iter().map(|d| home.join(d)).collect();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    std::env::join_paths(dirs).unwrap_or_default()
}
fn which(bin: &str) -> Option<PathBuf> { std::env::split_paths(&tool_path()).map(|d| d.join(bin)).find(|p| p.is_file()) }
#[tauri::command]
fn agent_list() -> Vec<Value> {
    AGENTS.iter().map(|(id, label, bin)| json!({ "id": id, "label": label, "available": which(bin).is_some() && (!matches!(*id, "ollama" | "lmstudio") || which("codex").is_some()), "needsModel": matches!(*id, "ollama" | "lmstudio") })).collect()
}
/// Dòng lệnh của từng agent: chạy một lượt không tương tác, chỉ được cấp MCP server `studio`, in sự kiện dạng JSON từng dòng.
fn agent_command(provider: &str, brief: &str, url: &str, model: Option<&str>) -> R<(&'static str, Vec<String>)> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let servers = json!({ "mcpServers": { "studio": { "type": "http", "url": url } } }).to_string();
    let (bin, mut args) = match provider {
        "claude" => ("claude", s(&["-p", brief, "--mcp-config", &servers, "--strict-mcp-config", "--allowedTools", "mcp__studio", "--output-format", "stream-json", "--verbose"])),
        // agy không nhận MCP theo phiên: agent_run đăng ký server `studio` vào cấu hình agy trước khi chạy và gỡ khi xong; quyền chỉ mở cho đúng server đó
        "antigravity" => ("agy", s(&["-p", brief, "--output-format", "stream-json", "--sandbox", "--settings", r#"{"permissions":{"allow":["mcp(studio)","mcp(studio/*)"]}}"#])),
        "codex" | "ollama" | "lmstudio" => {
            let mut a = s(&["exec", "--json", "--skip-git-repo-check", "-c", &format!("mcp_servers.studio.url=\"{url}\"")]);
            if provider != "codex" { if model.is_none() { return Err("Model local cần tên model (ví dụ qwen3:14b)".into()); } a.extend(s(&["--oss", "--local-provider", provider])); }
            ("codex", a)
        }
        _ => return Err(format!("Không có agent '{provider}'")),
    };
    if let Some(m) = model { args.extend(s(&[if bin == "codex" { "-m" } else { "--model" }, m])); }
    if bin == "codex" { args.push(brief.to_string()); } // codex nhận prompt ở cuối
    Ok((bin, args))
}
#[tauri::command]
fn agent_run(app: tauri::AppHandle, c: State<Ctx>, provider: String, prompt: String, model: Option<String>) -> R<()> {
    use std::io::BufRead;
    let port = c.mcp_port.load(Ordering::Relaxed);
    if port == 0 { return Err("MCP server chưa sẵn sàng".into()); }
    let mut slot = c.agent.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() { return Err("Agent đang chạy — bấm Dừng trước".into()); }
    let brief = format!("{}\n\nMCP server tên `studio` đã nối sẵn vào phim đang mở. Chỉ làm việc qua các tool của nó: không đọc/ghi tệp, không chạy lệnh shell.\n\nYÊU CẦU:\n{}", studio_mcp::INSTRUCTIONS.replace("\\n", "\n"), prompt.trim());
    let url = format!("http://127.0.0.1:{port}/mcp");
    let (bin, args) = agent_command(&provider, &brief, &url, model.as_deref().map(str::trim).filter(|m| !m.is_empty()))?;
    let exe = which(bin).ok_or_else(|| format!("Chưa cài `{bin}` (không thấy trong PATH)"))?;
    let agy_mcp = |args: &[&str]| std::process::Command::new(&exe).arg("mcp").args(args).env("PATH", tool_path()).output();
    if bin == "agy" && !agy_mcp(&["add", "studio", &url]).map_err(|e| e.to_string())?.status.success() { return Err("Không đăng ký được MCP `studio` cho agy".into()); }
    let cleanup = (bin == "agy").then(|| exe.clone());
    let cwd = c.studio().dir.clone().unwrap_or_else(|| c.root.clone());
    let mut child = std::process::Command::new(exe).args(args).current_dir(cwd).env("PATH", tool_path()).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().map_err(|e| format!("Không chạy được {bin}: {e}"))?;
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    *slot = Some(child);
    let a = app.clone();
    std::thread::spawn(move || for l in std::io::BufReader::new(err).lines().map_while(Result::ok) { let _ = a.emit("agent-log", ("err", l)); });
    let agent = c.agent.clone();
    std::thread::spawn(move || {
        for l in std::io::BufReader::new(out).lines().map_while(Result::ok) { let _ = app.emit("agent-log", ("out", l)); }
        let code = agent.lock().unwrap_or_else(|e| e.into_inner()).take().and_then(|mut ch| ch.wait().ok()).and_then(|s| s.code());
        if let Some(agy) = cleanup { let _ = std::process::Command::new(agy).args(["mcp", "remove", "studio"]).env("PATH", tool_path()).output(); }
        let _ = app.emit("agent-done", code);
    });
    Ok(())
}
#[tauri::command]
fn agent_stop(c: State<Ctx>) { if let Some(ch) = c.agent.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { let _ = ch.kill(); } }

#[tauri::command]
async fn export_video(c: State<'_, Ctx>, out: String) -> R<PathBuf> {
    let host = c.host.clone();
    tauri::async_runtime::spawn_blocking(move || host.export(Some(PathBuf::from(out)))).await.map_err(|e| e.to_string())?
}
#[tauri::command]
fn cancel_export(c: State<Ctx>) { c.host.cancel_export.store(true, Ordering::Relaxed); }
#[tauri::command(async)]
fn save_png(c: State<Ctx>, t: f64, path: String) -> R<()> {
    let w = c.studio().project.settings.width;
    std::fs::write(path, c.host.snapshot_png(t, w)?).map_err(|e| format!("Không lưu được ảnh: {e}"))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let root = app.path().document_dir()?.join("2D Animation Studio");
            std::fs::create_dir_all(&root)?;
            // Mở lại dự án lần trước; chưa có thì tạo phim mới
            let last = std::fs::read_to_string(root.join(".last")).ok().map(PathBuf::from).filter(|d| d.join("project.json").exists());
            let studio = Studio::open(&last.unwrap_or_else(|| root.join(format!("{}.studio", uid("phim")))))?;
            if let Some(d) = &studio.dir { let _ = std::fs::write(root.join(".last"), d.to_string_lossy().as_bytes()); }
            let mut host = Host::new(studio, app.path().app_data_dir()?);
            let (h1, h2) = (app.handle().clone(), app.handle().clone());
            host.on_change = Box::new(move || { let _ = h1.emit("project-changed", ()); });
            host.on_progress = Box::new(move |a, b| { let _ = h2.emit("export-progress", (a, b)); });
            let host = Arc::new(host);
            app.manage(Ctx { host: host.clone(), root, mcp_port: AtomicU16::new(0), agent: Default::default() });

            // Autosave: ghi project.json khi Scene Graph đổi (UI kéo thả không ghi đĩa từng nhịp)
            let h = host.clone();
            std::thread::spawn(move || { let mut saved = 0; loop {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                let s = h.studio.lock().unwrap_or_else(|e| e.into_inner());
                if s.rev != saved { if let Err(e) = s.save() { eprintln!("autosave: {e}"); } saved = s.rev; }
            } });

            // MCP server in-app (Streamable HTTP, chỉ loopback): cổng 4777, bận thì lấy cổng trống bất kỳ
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let served = match studio_mcp::serve_http(host.clone(), 4777).await { Ok(v) => Ok(v), Err(_) => studio_mcp::serve_http(host, 0).await };
                match served {
                    Ok((port, run)) => { handle.state::<Ctx>().mcp_port.store(port, Ordering::Relaxed); let _ = handle.emit("project-changed", ()); run.await }
                    Err(e) => eprintln!("MCP: {e}"),
                }
            });
            Ok(())
        })
        .on_window_event(|w, e| { if let tauri::WindowEvent::CloseRequested { .. } = e { let c = w.state::<Ctx>(); let _ = c.studio().save(); agent_stop(c); } })
        .invoke_handler(tauri::generate_handler![init, agent_list, agent_run, agent_stop, debug_log, debug_dump, get_state, set_project, undo, redo, frame, preview, call_tool, list_projects, open_project, create_project, import_file, read_asset, export_video, cancel_export, save_png])
        .run(tauri::generate_context!())
        .expect("không khởi động được ứng dụng");
}
