//! studio-exporter: vòng lặp offscreen `t = frame / fps` → RGBA thô → stdin của FFmpeg (H.264 + AAC).
pub mod audio;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use studio_core::Project;
use studio_renderer::{Opts, Renderer};

const BIN: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

/// FFmpeg trong PATH, hoặc bản đã tải về `cache`.
pub fn find_ffmpeg(cache: &Path) -> Option<PathBuf> {
    let ok = |p: &Path| Command::new(p).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    [PathBuf::from(BIN), cache.join(BIN)].into_iter().find(|p| ok(p))
}
/// Tìm FFmpeg; chưa có thì tải bản dựng sẵn về `cache` (một lần, vài chục MB).
pub fn ensure_ffmpeg(cache: &Path) -> Result<PathBuf, String> {
    if let Some(p) = find_ffmpeg(cache) { return Ok(p); }
    use ffmpeg_sidecar::download::*;
    let fail = |e: anyhow::Error| format!("Không tải được FFmpeg ({e}). Hãy cài FFmpeg thủ công rồi thử lại.");
    std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let archive = download_ffmpeg_package(ffmpeg_download_url().map_err(fail)?, cache).map_err(fail)?;
    unpack_ffmpeg_without_extras(&archive, cache).map_err(fail)?;
    find_ffmpeg(cache).ok_or_else(|| "Đã tải FFmpeg nhưng không chạy được".to_string())
}

/// Xuất MP4. `dir` = thư mục `.studio` (ảnh, âm thanh). `progress(frame đã xong, tổng)`. Đặt `cancel` = true để hủy.
pub fn export_mp4(p: &Project, dir: Option<&Path>, out: &Path, ffmpeg: &Path, cancel: &AtomicBool, mut progress: impl FnMut(u32, u32)) -> Result<(), String> {
    let (fps, w) = (p.settings.fps, p.settings.width);
    let total = ((p.total_duration() * fps as f64).ceil() as u32).max(1);
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(8);
    let mut renderers: Vec<Renderer> = (0..n).map(|_| Renderer::new()).collect();
    let h = renderers[0].render(p, dir, 0.0, w, Opts::default()).height(); // chiều cao thực (đã làm chẵn)

    let part = out.with_extension("part.mp4");
    let wav = out.with_extension("part.wav");
    let has_audio = match dir.map(|d| audio::mix(p, d)).transpose()?.flatten() { Some(m) => { audio::write_wav(&wav, &m, audio::MIX_RATE)?; true } None => false };
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-"]);
    if has_audio { cmd.arg("-i").arg(&wav); }
    cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-preset", "medium", "-movflags", "+faststart"]);
    if has_audio { cmd.args(["-c:a", "aac", "-b:a", "192k"]); }
    let mut child = cmd.arg(&part).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Không chạy được FFmpeg: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let log = std::thread::spawn(move || { let mut s = String::new(); let _ = stderr.read_to_string(&mut s); s });

    let (mut frame, mut failed) = (0u32, None);
    while frame < total && failed.is_none() {
        if cancel.load(Ordering::Relaxed) { failed = Some("Đã hủy xuất video".to_string()); break; }
        // Dựng song song một lô khung hình (mỗi luồng một Renderer), ghi theo đúng thứ tự
        let batch: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = renderers.iter_mut().enumerate().filter(|(i, _)| frame + (*i as u32) < total).map(|(i, r)| s.spawn(move || r.render(p, dir, (frame + i as u32) as f64 / fps as f64, w, Opts::default()))).collect();
            jobs.into_iter().map(|j| j.join().expect("luồng dựng hình bị lỗi")).collect()
        });
        for pm in &batch { if stdin.write_all(pm.data()).is_err() { failed = Some(String::new()); break; } }
        frame += batch.len() as u32;
        progress(frame.min(total), total);
    }
    drop(stdin);
    if failed.as_deref().is_some_and(|m| !m.is_empty()) { let _ = child.kill(); }
    let status = child.wait().map_err(|e| e.to_string())?;
    let log = log.join().unwrap_or_default();
    let _ = std::fs::remove_file(&wav);
    let err = match failed { Some(m) if !m.is_empty() => Some(m), _ if !status.success() => Some(format!("FFmpeg báo lỗi: {}", log.trim().lines().last().unwrap_or("không rõ"))), _ => None };
    if let Some(e) = err { let _ = std::fs::remove_file(&part); return Err(e); }
    std::fs::rename(&part, out).map_err(|e| format!("Không ghi được '{}': {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_core::*;

    fn tone(path: &Path, secs: f64) {
        // 0.5s im lặng rồi tới tiếng 220Hz
        let s: Vec<f32> = (0..(secs * 24000.0) as usize).map(|i| if i < 12000 { 0.0 } else { (i as f32 * 220.0 * std::f32::consts::TAU / 24000.0).sin() * 0.6 }).collect();
        audio::write_wav(path, &s, 24000).unwrap();
    }
    #[test]
    fn voice_import_gives_lip_sync_and_rejects_non_audio() {
        let dir = std::env::temp_dir().join(uid("studio-test"));
        std::fs::create_dir_all(&dir).unwrap();
        tone(&dir.join("v.wav"), 2.0);
        let v = audio::import_voice(&dir, &dir.join("v.wav")).unwrap();
        assert!((v.duration - 2.0).abs() < 0.01 && v.lip_sync.len() == 60 && dir.join(&v.file).exists());
        assert!(v.lip_sync[..14].iter().all(|a| *a < 0.05) && v.lip_sync[20..].iter().all(|a| *a > 0.8), "{:?}", v.lip_sync);
        std::fs::write(dir.join("x.wav"), b"day khong phai am thanh").unwrap();
        // ZCR: nguyên âm trầm thấp, âm xát 5 kHz cao
        let hiss: Vec<f32> = (0..48000).map(|i| (i as f32 * 5000.0 * std::f32::consts::TAU / 48000.0).sin() * 0.5).collect();
        assert!(v.zcr.iter().all(|z| *z < 0.3) && audio::lip_sync_zcr(&hiss, 48000).iter().all(|z| *z > 0.6), "{:?}", v.zcr);
        assert!(audio::import_voice(&dir, &dir.join("x.wav")).is_err() && audio::import_voice(&dir, &dir.join("v.exe")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// Chạy tay: `cargo test -p studio-exporter -- --ignored --nocapture` (tải FFmpeg nếu máy chưa có).
    #[test]
    #[ignore]
    fn exports_mp4_with_audio() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let ffmpeg = ensure_ffmpeg(&root.join("ffmpeg")).unwrap();
        let mut s = Studio::open(&root.join("export-test.studio")).unwrap();
        let mut p = sample(1).unwrap();
        p.scenes.truncate(1);
        p.settings.width = 640; p.settings.height = 360;
        s.load(p).unwrap();
        let dir = s.dir.clone().unwrap();
        tone(&dir.join("v.wav"), 2.0);
        let v = audio::import_voice(&dir, &dir.join("v.wav")).unwrap();
        let (scene_id, text) = (s.project.scenes[0].id.clone(), s.project.scenes[0].audio.text.clone());
        s.exec(studio_core::Command::AddVoiceover(AddVoiceover { scene_id, text, speaker_id: None, audio_path: None, audio_file: Some(v.file), lip_sync_frames: Some(v.lip_sync), lip_sync_zcr: Some(v.zcr), duration: Some(v.duration) })).unwrap();
        let out = root.join("export-test.mp4");
        let mut last = (0, 0);
        export_mp4(&s.project, Some(&dir), &out, &ffmpeg, &AtomicBool::new(false), |a, b| last = (a, b)).unwrap();
        // Lồng tiếng chỉ kéo dài cảnh, không rút ngắn: số khung = ceil(thời lượng cảnh × fps),
        // và cảnh phải đủ dài để chứa giọng 2 s.
        let fps = s.project.settings.fps as f64;
        let expected = ((s.project.total_duration() * fps).ceil() as u32).max(1);
        assert!(s.project.total_duration() >= v.duration, "cảnh ngắn hơn giọng");
        assert_eq!(last, (expected, expected));
        let info = String::from_utf8_lossy(&std::process::Command::new(&ffmpeg).arg("-i").arg(&out).output().unwrap().stderr).to_string();
        println!("{info}");
        assert!(info.contains("h264") && info.contains("yuv420p") && info.contains("640x360") && info.contains("aac"));
        assert!(export_mp4(&s.project, Some(&dir), &out, &ffmpeg, &AtomicBool::new(true), |_, _| {}).is_err()); // hủy → lỗi, không xóa tệp đã xuất
        assert!(out.exists());
    }
}
