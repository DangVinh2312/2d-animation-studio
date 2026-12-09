//! Smoke test M0 (lộ trình, M0 mục 3): chạy binary `studio-mcp` thật qua MCP stdio trên dự án tạm
//! cho TỪNG phim trong bốn phim mẫu v5.
//!
//! Mỗi phim một test (chạy song song), theo thứ tự:
//!   1. `mcp_stdio` — ghi `project.json` mẫu → `initialize` → `notifications/initialized` →
//!      `tools/list` (đủ 35 tool gốc) → `tools/call get_project`.
//!   2. `mo_luu`    — `project.json` sau khi mở parse lại được và bằng phim mẫu; mở lần hai cho
//!      đúng nội dung cũ (từng byte trên đĩa và từng trường qua MCP).
//!   3. `png`       — `seek_and_capture` trả PNG giải mã được, đúng kích thước, không một màu.
//!   4. `wav`       — `add_voiceover` với WAV 48 kHz tự sinh; kiểm lip-sync, tệp đã chép, và dữ
//!      liệu còn nguyên sau khi mở lại.
//!   5. `mp4`       — `export_video` rồi dùng FFmpeg kiểm H.264 + AAC 48 kHz, số khung, thời lượng
//!      và tiếng bíp có trong rãnh âm.
//!
//! FFmpeg được tìm theo thứ tự: biến môi trường `STUDIO_FFMPEG` → `ffmpeg` trong PATH →
//! `<repo>/target/ffmpeg/ffmpeg` (nơi test `exports_mp4_with_audio` của studio-exporter tải về).
//! Bản tìm thấy ngoài PATH được nối vào `<dự án>/cache/ffmpeg`, đúng chỗ `ensure_ffmpeg` tìm.
//! KHÔNG có FFmpeg: bước `mp4` in `SMOKE|…|mp4|NOT_RUN|…` và KHÔNG gọi `export_video` (tránh tải
//! mạng ngầm); đặt `STUDIO_SMOKE_REQUIRE_FFMPEG=1` để coi thiếu FFmpeg là trượt. Đặt
//! `STUDIO_SMOKE_SKIP_MP4=1` để chủ động bỏ bước `mp4` (cũng ghi NOT_RUN).
//!
//! Dự án cắt ngắn: trước khi xuất, test xóa mọi cảnh trừ cảnh đầu bằng tool `remove` (giữ nguyên
//! kích thước và fps gốc) để cả bộ chạy dưới 5 phút. Đặt `STUDIO_SMOKE_FULL=1` để xuất cả phim.
//!
//! Mỗi bước in một dòng `SMOKE|<phim>|<bước>|<PASS|NOT_RUN|FAIL>|<ms>ms|<chi tiết>` ra stderr
//! (xem bằng `cargo test -p studio-mcp --test smoke -- --nocapture`); `tools/smoke/run.sh` và
//! `run.ps1` gom các dòng này thành bảng.
use base64::Engine as _;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use studio_core::{parse_project, sample, Project, SAMPLES};

/// 35 tool có trước mốc hybrid (baseline 08.12.2026). Tool mới được phép thêm, tool gốc không
/// được mất.
const BASE_TOOLS: [&str; 35] = [
    "create_scene",
    "set_art_style",
    "spawn_character",
    "play_action",
    "set_rig_pose",
    "set_interaction",
    "swap_face_expression",
    "spawn_prop",
    "set_prop_bend",
    "add_comic_vfx",
    "add_text",
    "set_camera",
    "add_voiceover",
    "remove",
    "set_character_orientation",
    "add_explainer_element",
    "add_engraving_transition",
    "set_scene_lighting",
    "trigger_actor_gag_form",
    "add_impact_decal",
    "set_camera_framing",
    "set_layer_timing",
    "add_scene_transition",
    "get_catalog",
    "new_project",
    "capture_model_sheet",
    "capture_contact_sheet",
    "generate_voiceover",
    "generate_music",
    "get_project",
    "validate_scene_composition",
    "export_storyboard",
    "seek_and_capture",
    "export_video",
    "analyze_reference_image",
];

/// Số liệu baseline của một phim mẫu v5. Đổi phim mẫu có chủ ý thì cập nhật bảng này.
struct Film {
    index: usize,
    slug: &'static str,
    width: u32,
    height: u32,
    fps: u32,
    scenes: usize,
    /// Tổng thời lượng (giây)
    duration: f64,
}

const fn film(i: usize, slug: &'static str, size: (u32, u32), scenes: usize, secs: f64) -> Film {
    Film { index: i, slug, width: size.0, height: size.1, fps: 30, scenes, duration: secs }
}

const FILMS: [Film; 4] = [
    film(0, "bach_dang", (1920, 1080), 4, 23.5),
    film(1, "dap_cau_hut", (1920, 1080), 2, 11.0),
    film(2, "vi_cua_tui", (1080, 1920), 2, 11.0),
    film(3, "sinh_nhat_nam_ay", (1920, 1080), 20, 81.2),
];

const PROTOCOL: &str = "2025-06-18";
const CALL_TIMEOUT: Duration = Duration::from_secs(60);
const WAV_RATE: u32 = 48_000;
/// WAV thử: 1,0 s gồm 0,2 s lặng, 0,5 s bíp 880 Hz, 0,3 s lặng.
const WAV_SECONDS: f64 = 1.0;
const BEEP: (f64, f64) = (0.2, 0.7);
const FFMPEG_BIN: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

// ---------------- Nhật ký bước ----------------

/// In một dòng `SMOKE|…` cho mỗi bước; bước đang dở lúc panic được ghi `FAIL`.
struct Log {
    film: &'static str,
    step: Option<(&'static str, Instant)>,
}

impl Log {
    fn begin(&mut self, name: &'static str) {
        self.step = Some((name, Instant::now()));
    }
    fn end(&mut self, status: &str, detail: &str) {
        let (name, t0) = self.step.take().expect("chưa gọi begin");
        let ms = t0.elapsed().as_millis();
        eprintln!("SMOKE|{}|{name}|{status}|{ms}ms|{detail}", self.film);
    }
    fn pass(&mut self, detail: impl AsRef<str>) {
        self.end("PASS", detail.as_ref());
    }
    fn not_run(&mut self, detail: impl AsRef<str>) {
        self.end("NOT_RUN", detail.as_ref());
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        if std::thread::panicking() && self.step.is_some() {
            self.end("FAIL", "xem thông báo panic của test");
        }
    }
}

// ---------------- MCP client tối giản qua stdio ----------------

struct ToolResult {
    is_error: bool,
    texts: Vec<String>,
    images: Vec<Vec<u8>>,
}

impl ToolResult {
    fn text(&self) -> &str {
        self.texts.first().map(String::as_str).unwrap_or("")
    }
}

/// Một phiên `studio-mcp --project <dir>`: JSON-RPC 2.0, mỗi thông điệp một dòng.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    stderr: Arc<Mutex<String>>,
    next_id: u64,
}

impl Server {
    fn start(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_studio-mcp"))
            .arg("--project")
            .arg(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("không chạy được binary studio-mcp");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("thiếu stdout");
        let mut err = child.stderr.take().expect("thiếu stderr");
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let stderr = Arc::new(Mutex::new(String::new()));
        let sink = stderr.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut s = sink.lock().unwrap_or_else(|e| e.into_inner());
                s.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        });
        Self { child, stdin, lines, stderr, next_id: 1 }
    }

    fn stderr_text(&self) -> String {
        self.stderr.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Panic kèm stderr của server để biết vì sao nó hỏng.
    fn fail(&self, why: &str) -> ! {
        panic!("{why}\nstderr của studio-mcp:\n{}", self.stderr_text())
    }

    fn send(&mut self, msg: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin đã đóng");
        let sent = writeln!(stdin, "{msg}").and_then(|_| stdin.flush());
        if let Err(e) = sent {
            self.fail(&format!("không ghi được vào stdin của studio-mcp: {e}"));
        }
    }

    /// Gửi request và chờ đúng response có cùng `id`; trả về `result`.
    fn request(&mut self, method: &str, params: Option<Value>, timeout: Duration) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let mut msg = json!({ "jsonrpc": "2.0", "id": id, "method": method });
        if let Some(p) = params {
            msg["params"] = p;
        }
        self.send(&msg);
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = match self.lines.recv_timeout(left) {
                Ok(l) => l,
                Err(RecvTimeoutError::Timeout) => {
                    self.fail(&format!("'{method}' quá {timeout:?} chưa trả lời"))
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.fail(&format!("studio-mcp đóng stdout khi chờ '{method}'"))
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("stdout không phải JSON-RPC ({e}): {line}"));
            assert_eq!(v["jsonrpc"], "2.0", "thiếu jsonrpc 2.0: {line}");
            if v.get("id") != Some(&json!(id)) {
                continue; // thông báo hoặc request từ server — không thuộc lượt này
            }
            assert!(v.get("error").is_none(), "'{method}' trả lỗi JSON-RPC: {}", v["error"]);
            return v["result"].clone();
        }
    }

    /// `initialize` + `notifications/initialized`.
    fn handshake(&mut self) -> Value {
        let params = json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": { "name": "studio-smoke", "version": "0" },
        });
        let init = self.request("initialize", Some(params), CALL_TIMEOUT);
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        init
    }

    fn call(&mut self, tool: &str, args: Value, timeout: Duration) -> ToolResult {
        let params = json!({ "name": tool, "arguments": args });
        let r = self.request("tools/call", Some(params), timeout);
        let mut out = ToolResult {
            is_error: r["isError"].as_bool().unwrap_or(false),
            texts: vec![],
            images: vec![],
        };
        let Some(content) = r["content"].as_array() else {
            panic!("'{tool}' thiếu content: {r}")
        };
        for c in content {
            match c["type"].as_str() {
                Some("text") => out.texts.push(c["text"].as_str().unwrap_or("").to_string()),
                Some("image") => {
                    assert_eq!(c["mimeType"], "image/png", "'{tool}' trả ảnh không phải PNG");
                    let data = c["data"].as_str().expect("ảnh thiếu data");
                    let png = base64::engine::general_purpose::STANDARD
                        .decode(data)
                        .expect("ảnh không phải base64 hợp lệ");
                    out.images.push(png);
                }
                other => panic!("'{tool}' trả content lạ: {other:?}"),
            }
        }
        out
    }

    /// Gọi tool phải thành công và trả JSON ở khối text đầu.
    fn call_json(&mut self, tool: &str, args: Value, timeout: Duration) -> Value {
        let r = self.call(tool, args, timeout);
        assert!(!r.is_error, "'{tool}' báo lỗi: {}", r.text());
        serde_json::from_str(r.text())
            .unwrap_or_else(|e| panic!("'{tool}' không trả JSON ({e}): {}", r.text()))
    }

    /// `get_project` → (project, totalDuration).
    fn project(&mut self) -> (Value, f64) {
        let v = self.call_json("get_project", json!({}), CALL_TIMEOUT);
        let total = v["totalDuration"].as_f64().expect("get_project thiếu totalDuration");
        assert!(v["project"].is_object(), "get_project thiếu project");
        (v["project"].clone(), total)
    }

    /// Đóng stdin → server phải tự thoát với mã 0.
    fn shutdown(mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            match self.child.try_wait().expect("không đợi được studio-mcp") {
                Some(status) if status.success() => return,
                Some(status) => self.fail(&format!("studio-mcp thoát {status}")),
                None if Instant::now() > deadline => {
                    self.fail("studio-mcp không thoát sau khi đóng stdin")
                }
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---------------- Tiện ích ----------------

/// Thư mục dự án tạm `target/tmp/smoke/<pid>-<tên>.studio` (xóa sạch trước mỗi lần chạy; có pid
/// nên hai tiến trình test chạy cùng lúc không giẫm lên nhau).
fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("smoke")
        .join(format!("{}-{name}.studio", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("không xóa được dự án tạm cũ");
    }
    std::fs::create_dir_all(&dir).expect("không tạo được dự án tạm");
    dir
}

/// Ghi nguyên văn JSON của phim mẫu (chưa qua sanitize) làm `project.json`.
fn write_sample(dir: &Path, index: usize) {
    std::fs::write(dir.join("project.json"), SAMPLES[index].1)
        .expect("không ghi được project.json");
}

fn read_disk(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("project.json")).expect("không đọc được project.json")
}

fn as_project(v: &Value) -> Project {
    serde_json::from_value(v.clone()).expect("JSON từ MCP không phải Project v5")
}

/// WAV PCM 16-bit mono 48 kHz tự viết header: bíp 880 Hz biên độ 0,5 trong `BEEP`, mờ 10 ms
/// hai đầu.
fn write_beep_wav(path: &Path) -> Vec<u8> {
    let n = (WAV_SECONDS * WAV_RATE as f64) as usize;
    let mut pcm = Vec::with_capacity(n * 2);
    for i in 0..n {
        let t = i as f64 / WAV_RATE as f64;
        let fade = ((t - BEEP.0) / 0.01).min((BEEP.1 - t) / 0.01).clamp(0.0, 1.0);
        let s = 0.5 * fade * (std::f64::consts::TAU * 880.0 * t).sin();
        pcm.extend_from_slice(&((s * 32767.0).round() as i16).to_le_bytes());
    }
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // kích thước khối fmt
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&WAV_RATE.to_le_bytes());
    wav.extend_from_slice(&(WAV_RATE * 2).to_le_bytes()); // byte/giây
    wav.extend_from_slice(&2u16.to_le_bytes()); // byte/mẫu
    wav.extend_from_slice(&16u16.to_le_bytes()); // bit/mẫu
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    wav.extend_from_slice(&pcm);
    std::fs::write(path, &wav).expect("không ghi được WAV thử");
    wav
}

/// Chiều cao ảnh chụp theo đúng quy tắc của renderer (tỉ lệ khung, làm chẵn).
fn capture_height(f: &Film, width: u32) -> u32 {
    ((f.height as f64 * width as f64 / f.width as f64).round() as u32 / 2 * 2).max(2)
}

fn check_png(png: &[u8], width: u32, height: u32) {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "thiếu chữ ký PNG");
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .expect("PNG không giải mã được")
        .to_rgba8();
    assert_eq!((img.width(), img.height()), (width, height), "sai kích thước PNG");
    let first = *img.get_pixel(0, 0);
    assert!(img.pixels().any(|p| *p != first), "PNG chỉ có một màu");
}

/// Biến môi trường bật/tắt: chỉ giá trị `1` là bật.
fn flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

fn runs(ffmpeg: &Path) -> bool {
    Command::new(ffmpeg)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Tìm FFmpeg → (đường dẫn, nguồn). `Err` = không có ở cả ba nơi.
fn find_ffmpeg() -> Result<(PathBuf, &'static str), String> {
    if let Some(v) = std::env::var_os("STUDIO_FFMPEG").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        assert!(runs(&p), "STUDIO_FFMPEG = '{}' không chạy được `-version`", p.display());
        return Ok((p, "STUDIO_FFMPEG"));
    }
    if runs(Path::new(FFMPEG_BIN)) {
        return Ok((PathBuf::from(FFMPEG_BIN), "PATH"));
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ffmpeg").join(FFMPEG_BIN);
    if runs(&repo) {
        return Ok((repo, "target/ffmpeg"));
    }
    Err(format!(
        "không có FFmpeg: STUDIO_FFMPEG trống, PATH không có {FFMPEG_BIN}, chưa có {}",
        repo.display()
    ))
}

/// Đặt FFmpeg vào `<dự án>/cache/ffmpeg` — nơi `ensure_ffmpeg` tìm sau PATH — để binary dùng
/// đúng bản đã kiểm mà không tải mạng.
fn place_ffmpeg(dir: &Path, ffmpeg: &Path) {
    let src = ffmpeg.canonicalize().expect("không chuẩn hóa được đường dẫn FFmpeg");
    let dst = dir.join("cache").join(FFMPEG_BIN);
    std::fs::create_dir_all(dir.join("cache")).expect("không tạo được cache");
    let _ = std::fs::remove_file(&dst);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&src, &dst).expect("không nối được FFmpeg vào cache");
    #[cfg(not(unix))]
    std::fs::hard_link(&src, &dst)
        .or_else(|_| std::fs::copy(&src, &dst).map(|_| ()))
        .expect("không chép được FFmpeg vào cache");
    assert!(runs(&dst), "FFmpeg trong cache không chạy được");
}

/// Chạy FFmpeg và trả stderr (nơi FFmpeg in thông tin tệp và thống kê).
fn ffmpeg_stderr(ffmpeg: &Path, args: &[&str], file: &Path, tail: &[&str]) -> String {
    let out = Command::new(ffmpeg)
        .args(args)
        .arg("-i")
        .arg(file)
        .args(tail)
        .stdin(Stdio::null())
        .output()
        .expect("không chạy được FFmpeg để kiểm MP4");
    String::from_utf8_lossy(&out.stderr).replace('\r', "\n")
}

/// Số sau nhãn `key` cuối cùng trong `text` (vd. `frame=  165`, `max_volume: -6.0 dB`).
fn number_after(text: &str, key: &str) -> Option<f64> {
    let rest = &text[text.rfind(key)? + key.len()..];
    let token = rest.split_whitespace().next()?;
    token.parse().ok()
}

/// `Duration: HH:MM:SS.xx` → giây.
fn container_seconds(info: &str) -> Option<f64> {
    let rest = &info[info.find("Duration: ")? + "Duration: ".len()..];
    let mut parts = rest.split(',').next()?.trim().split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

/// Kiểm MP4: H.264 yuv420p đúng kích thước/fps, AAC 48 kHz mono, đủ khung, đúng thời lượng và
/// rãnh âm có tiếng bíp. Trả chuỗi tóm tắt cho nhật ký.
fn check_mp4(ffmpeg: &Path, mp4: &Path, f: &Film, total: f64) -> String {
    let info = ffmpeg_stderr(ffmpeg, &["-hide_banner"], mp4, &[]);
    let line = |tag: &str| {
        info.lines()
            .find(|l| l.contains(tag))
            .unwrap_or_else(|| panic!("MP4 thiếu rãnh {tag}\n{info}"))
            .to_string()
    };
    let (video, audio) = (line("Video:"), line("Audio:"));
    let size = format!("{}x{}", f.width, f.height);
    let fps = format!("{} fps", f.fps);
    for want in ["h264", "yuv420p", size.as_str(), fps.as_str()] {
        assert!(video.contains(want), "rãnh hình thiếu '{want}': {video}");
    }
    for want in ["aac", "48000 Hz", "mono"] {
        assert!(audio.contains(want), "rãnh âm thiếu '{want}': {audio}");
    }

    let frames_want = ((total * f.fps as f64).ceil() as u64).max(1);
    let copy = ffmpeg_stderr(
        ffmpeg,
        &["-hide_banner"],
        mp4,
        &["-map", "0:v:0", "-c", "copy", "-f", "null", "-"],
    );
    let Some(frames) = number_after(&copy, "frame=") else {
        panic!("không đọc được số khung\n{copy}")
    };
    assert_eq!(frames as u64, frames_want, "sai số khung hình\n{copy}");

    let Some(seconds) = container_seconds(&info) else {
        panic!("không đọc được Duration\n{info}")
    };
    let seconds_want = frames_want as f64 / f.fps as f64;
    let off = (seconds - seconds_want).abs();
    assert!(off <= 0.1, "thời lượng {seconds} s, cần ≈ {seconds_want} s");

    let vol = ffmpeg_stderr(
        ffmpeg,
        &["-hide_banner"],
        mp4,
        &["-map", "0:a:0", "-af", "volumedetect", "-f", "null", "-"],
    );
    let Some(peak) = number_after(&vol, "max_volume:") else {
        panic!("không đo được âm lượng\n{vol}")
    };
    assert!(peak > -20.0, "rãnh âm không có tiếng bíp (đỉnh {peak} dB)");
    let Some(samples) = number_after(&vol, "n_samples:") else {
        panic!("không đếm được mẫu âm\n{vol}")
    };
    let audio_seconds = samples / WAV_RATE as f64;
    let off = (audio_seconds - total).abs();
    assert!(off <= 0.1, "rãnh âm dài {audio_seconds} s, cần ≈ {total} s");

    format!(
        "h264 yuv420p {size} {fps}; aac 48000 Hz mono; {frames_want} khung; {seconds:.2} s; \
         âm {audio_seconds:.3} s, đỉnh {peak} dB"
    )
}

// ---------------- Kịch bản cho một phim ----------------

fn run_film(index: usize) {
    assert_eq!(SAMPLES.len(), FILMS.len(), "số phim mẫu v5 đã đổi — cập nhật FILMS");
    let f = &FILMS[index];
    assert_eq!(f.index, index);
    let mut log = Log { film: f.slug, step: None };
    let dir = fresh_dir(&format!("phim-{index}-{}", f.slug));
    let want = sample(index).expect("phim mẫu không parse được");
    assert_eq!(want, sample(index).unwrap(), "phim mẫu parse hai lần phải giống nhau");

    // 1. MCP stdio: initialize → initialized → tools/list → get_project
    log.begin("mcp_stdio");
    write_sample(&dir, index);
    let mut s = Server::start(&dir);
    let init = s.handshake();
    assert_eq!(init["serverInfo"]["name"], "2d-animation-studio");
    assert!(init["capabilities"]["tools"].is_object(), "server không khai báo tools: {init}");
    let listed = s.request("tools/list", None, CALL_TIMEOUT);
    assert!(listed.get("nextCursor").is_none_or(Value::is_null), "tools/list bị phân trang");
    let tools = listed["tools"].as_array().expect("tools/list thiếu tools");
    let mut names: Vec<&str> = vec![];
    for t in tools {
        names.push(t["name"].as_str().expect("tool thiếu name"));
        assert_eq!(t["inputSchema"]["type"], "object", "tool {} thiếu inputSchema", t["name"]);
        let described = t["description"].as_str().is_some_and(|d| !d.is_empty());
        assert!(described, "tool {} thiếu mô tả", t["name"]);
    }
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "tools/list có tên trùng: {names:?}");
    let missing: Vec<&str> = BASE_TOOLS.iter().copied().filter(|b| !names.contains(b)).collect();
    assert!(missing.is_empty(), "tools/list thiếu tool gốc: {missing:?}");
    let extra: Vec<&str> = names.iter().copied().filter(|n| !BASE_TOOLS.contains(n)).collect();
    assert!(names.len() >= BASE_TOOLS.len());
    let hidden = s.call("set_project", json!({}), CALL_TIMEOUT);
    assert!(hidden.is_error && hidden.text().contains("Tool không tồn tại"), "{}", hidden.text());
    let (first, first_total) = s.project();
    s.shutdown();
    log.pass(format!("{} tool = 35 gốc + {} mới {extra:?}", names.len(), extra.len()));

    // 2. Mở/lưu: tệp sau khi mở parse lại được, đúng phim mẫu; mở lần hai không đổi gì
    log.begin("mo_luu");
    let disk_first = read_disk(&dir);
    let reopened = parse_project(&disk_first).expect("project.json sau khi mở không parse được");
    assert_eq!(reopened, want, "project.json sau khi mở khác phim mẫu");
    assert_eq!(as_project(&first), want, "get_project khác phim mẫu");
    assert_eq!(want.version, "5.0");
    let settings = &want.settings;
    assert_eq!((settings.width, settings.height, settings.fps), (f.width, f.height, f.fps));
    assert_eq!(want.scenes.len(), f.scenes, "số cảnh khác baseline");
    assert!((want.total_duration() - f.duration).abs() < 1e-9, "thời lượng khác baseline");
    assert!((first_total - f.duration).abs() < 1e-9, "totalDuration khác baseline");
    let mut s = Server::start(&dir);
    s.handshake();
    let (second, second_total) = s.project();
    assert_eq!(second, first, "get_project lần mở hai khác lần đầu");
    assert_eq!(second_total, first_total);
    assert_eq!(read_disk(&dir), disk_first, "project.json đổi sau lần mở hai");
    log.pass(format!(
        "{} cảnh, {} s, {}x{}@{}; project.json {} byte, mở 2 lần không đổi",
        f.scenes,
        f.duration,
        f.width,
        f.height,
        f.fps,
        disk_first.len()
    ));

    // 3. Ảnh chụp: giữa cảnh đầu (bề ngang mặc định 960) và giữa cảnh cuối (640)
    log.begin("png");
    let last = want.scenes.last().unwrap().duration;
    let shots = [
        (want.scenes[0].duration / 2.0, None, 960u32),
        (f.duration - last / 2.0, Some(640u32), 640),
    ];
    let mut sizes = vec![];
    for (t, width, w) in shots {
        let mut args = json!({ "t": t });
        if let Some(w) = width {
            args["width"] = json!(w);
        }
        let r = s.call("seek_and_capture", args, CALL_TIMEOUT);
        assert!(!r.is_error, "seek_and_capture lỗi: {}", r.text());
        let note = r.text();
        assert!(note.starts_with("Khung hình tại t=") && note.contains("sceneId"), "{note}");
        assert_eq!(r.images.len(), 1, "seek_and_capture phải trả đúng một ảnh");
        let h = capture_height(f, w);
        check_png(&r.images[0], w, h);
        sizes.push(format!("t={t:.2}s {w}x{h} {} byte", r.images[0].len()));
    }
    log.pass(sizes.join("; "));

    // 4. Nhập WAV 48 kHz qua add_voiceover, rồi mở lại để kiểm đường lưu sau khi sửa
    log.begin("wav");
    let wav_path = dir.join("smoke-beep.wav");
    let wav = write_beep_wav(&wav_path);
    let scene = &want.scenes[0];
    let text = "Tiếng bíp thử smoke M0 — có dấu tiếng Việt.";
    let mut args = json!({ "sceneId": scene.id, "text": text, "audioPath": wav_path });
    if let Some(a) = scene.actors.first() {
        args["speakerId"] = json!(a.id);
    }
    let added = s.call_json("add_voiceover", args, CALL_TIMEOUT);
    // Quy tắc của core: cảnh dài ít nhất bằng giọng + 0,4 s đệm, làm tròn lên 0,1 s
    let scene_seconds = scene.duration.max(((WAV_SECONDS + 0.4) * 10.0).ceil() / 10.0);
    assert_eq!(added["hasAudio"], true, "{added}");
    assert!((added["duration"].as_f64().unwrap() - scene_seconds).abs() < 1e-9, "{added}");
    let (voiced, voiced_total) = s.project();
    let audio = &voiced["scenes"][0]["audio"];
    let rel = audio["audioFile"].as_str().expect("cảnh thiếu audioFile");
    assert!(rel.starts_with("cache/tts/") && rel.ends_with(".wav"), "audioFile lạ: {rel}");
    assert_eq!(std::fs::read(dir.join(rel)).expect("tệp giọng chưa được chép"), wav);
    assert_eq!(audio["text"], text);
    let lips: Vec<f64> =
        serde_json::from_value(audio["lipSyncFrames"].clone()).expect("thiếu lipSyncFrames");
    let zcr = audio["lipSyncZcr"].as_array().expect("thiếu lipSyncZcr");
    assert_eq!((lips.len(), zcr.len()), (30, 30), "lip-sync phải có 30 giá trị cho 1 s");
    // Khung 1/30 s: 0–5 lặng, 7–19 nằm trọn trong tiếng bíp, 22–29 lặng
    assert!(lips[..6].iter().all(|a| *a < 0.05), "{lips:?}");
    assert!(lips[7..20].iter().all(|a| *a > 0.8), "{lips:?}");
    assert!(lips[22..].iter().all(|a| *a < 0.05), "{lips:?}");
    let subtitle = voiced["scenes"][0]["subtitles"].to_string();
    assert!(subtitle.contains("Tiếng bíp thử smoke M0"), "thiếu phụ đề: {subtitle}");
    assert!((voiced_total - (f.duration - scene.duration + scene_seconds)).abs() < 1e-9);
    let disk_voiced = parse_project(&read_disk(&dir)).expect("project.json sau add_voiceover hỏng");
    assert_eq!(disk_voiced, as_project(&voiced), "đĩa khác bộ nhớ sau add_voiceover");
    s.shutdown();
    let mut s = Server::start(&dir);
    s.handshake();
    assert_eq!(s.project().0, voiced, "giọng đã nhập mất sau khi mở lại");
    log.pass(format!(
        "WAV {} byte 48 kHz mono → {rel}; 30 giá trị lip-sync; còn sau khi mở lại",
        wav.len()
    ));

    // 5. MP4 (cần FFmpeg)
    log.begin("mp4");
    let found = if flag("STUDIO_SMOKE_SKIP_MP4") {
        Err("STUDIO_SMOKE_SKIP_MP4=1".to_string())
    } else {
        find_ffmpeg()
    };
    let (ffmpeg, source) = match found {
        Ok(found) => found,
        Err(why) => {
            let required = flag("STUDIO_SMOKE_REQUIRE_FFMPEG");
            assert!(!required, "STUDIO_SMOKE_REQUIRE_FFMPEG=1 nhưng {why}");
            s.shutdown();
            log.not_run(format!("{why} — KHÔNG kiểm export_video"));
            return;
        }
    };
    if source != "PATH" {
        place_ffmpeg(&dir, &ffmpeg);
    }
    let full = flag("STUDIO_SMOKE_FULL");
    let cut = if full {
        "cả phim".to_string()
    } else {
        for sc in &want.scenes[1..] {
            let r = s.call("remove", json!({ "sceneId": sc.id }), CALL_TIMEOUT);
            assert!(!r.is_error, "remove cảnh {} lỗi: {}", sc.id, r.text());
        }
        format!("cắt còn cảnh 1/{}", f.scenes)
    };
    let (cut_project, total) = s.project();
    let scenes_left = cut_project["scenes"].as_array().unwrap().len();
    assert_eq!(scenes_left, if full { f.scenes } else { 1 });
    let export_timeout = Duration::from_secs(if full { 3600 } else { 300 });
    let t0 = Instant::now();
    let exported = s.call_json("export_video", json!({}), export_timeout);
    let export_ms = t0.elapsed().as_millis();
    let mp4 = exported["outputPath"].as_str().expect("export_video thiếu outputPath");
    let mp4 = PathBuf::from(mp4);
    assert!(mp4.starts_with(dir.join("exports")), "MP4 nằm ngoài exports: {}", mp4.display());
    assert_eq!(mp4.extension().and_then(|e| e.to_str()), Some("mp4"));
    assert!(std::fs::metadata(&mp4).is_ok_and(|m| m.len() > 0), "MP4 trống hoặc không có");
    for part in ["part.mp4", "part.wav"] {
        assert!(!mp4.with_extension(part).exists(), "còn tệp tạm .{part}");
    }
    s.shutdown();
    let summary = check_mp4(&ffmpeg, &mp4, f, total);
    log.pass(format!("{cut} ({total} s), FFmpeg từ {source}, xuất {export_ms} ms: {summary}"));
}

#[test]
fn smoke_phim_0_bach_dang() {
    run_film(0);
}

#[test]
fn smoke_phim_1_dap_cau_hut() {
    run_film(1);
}

#[test]
fn smoke_phim_2_vi_cua_tui() {
    run_film(2);
}

#[test]
fn smoke_phim_3_sinh_nhat_nam_ay() {
    run_film(3);
}

/// Windows/Linux không có `say`: `generate_voiceover` phải báo lỗi chỉ sang `add_voiceover` và
/// không đụng tới dự án. Trên macOS tool gọi `say` thật (phụ thuộc giọng đã cài) nên phép kiểm
/// này không áp dụng — test bị `ignore` ở đó và in NOT_RUN nếu vẫn bị ép chạy.
#[test]
#[cfg_attr(target_os = "macos", ignore = "chỉ áp dụng ngoài macOS (Windows/Linux)")]
fn smoke_generate_voiceover_bao_loi_ngoai_macos() {
    let mut log = Log { film: "generate_voiceover", step: None };
    log.begin("loi_ngoai_macos");
    if cfg!(target_os = "macos") {
        log.not_run("macOS chạy `say` thật — phép kiểm lỗi chỉ dành cho Windows/Linux");
        return;
    }
    let dir = fresh_dir("generate-voiceover");
    write_sample(&dir, 1);
    let mut s = Server::start(&dir);
    s.handshake();
    let (before, _) = s.project();
    let args = json!({ "sceneId": before["scenes"][0]["id"], "text": "Xin chào" });
    let r = s.call("generate_voiceover", args, CALL_TIMEOUT);
    assert!(r.is_error, "generate_voiceover phải báo lỗi ngoài macOS");
    let why = r.text();
    assert!(why.contains("chỉ chạy trên macOS") && why.contains("add_voiceover"), "{why}");
    assert_eq!(s.project().0, before, "dự án đổi dù generate_voiceover lỗi");
    s.shutdown();
    log.pass(format!("lỗi đúng: {}", r.text()));
}
