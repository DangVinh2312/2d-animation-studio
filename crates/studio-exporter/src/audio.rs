//! Âm thanh: giải mã (symphonia), phân tích biên độ cho lip-sync, trộn lời thoại + nhạc nền ra WAV.
use std::path::Path;
use studio_core::{uid, Project, LIPSYNC_RATE};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::{probe::Hint, TrackType};
use symphonia::core::io::MediaSourceStream;

pub const MIX_RATE: u32 = 48000;
const EXTS: &[&str] = &["wav", "mp3", "m4a", "aac", "ogg"];

/// Giải mã tệp âm thanh → (mẫu mono f32, tần số lấy mẫu).
pub fn decode(path: &Path) -> Result<(Vec<f32>, u32), String> {
    let bad = |e: &dyn std::fmt::Display| format!("Không đọc được âm thanh '{}': {e}", path.display());
    let mss = MediaSourceStream::new(Box::new(std::fs::File::open(path).map_err(|e| bad(&e))?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(ext); }
    let mut format = symphonia::default::get_probe().probe(&hint, mss, Default::default(), Default::default()).map_err(|e| bad(&e))?;
    let track = format.default_track(TrackType::Audio).ok_or_else(|| bad(&"không có track âm thanh"))?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| bad(&"thiếu thông số codec"))?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|e| bad(&e))?;
    let track_id = track.id;
    let (mut mono, mut rate, mut buf) = (Vec::<f32>::new(), 0u32, Vec::<f32>::new());
    loop {
        let packet = match format.next_packet() { Ok(Some(p)) => p, Ok(None) => break, Err(Error::IoError(_)) => break, Err(e) => return Err(bad(&e)) };
        if packet.track_id != track_id { continue; }
        match decoder.decode(&packet) {
            Ok(audio) => {
                rate = audio.spec().rate();
                let ch = audio.spec().channels().count().max(1);
                audio.copy_to_vec_interleaved(&mut buf);
                mono.extend(buf.chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32));
            }
            Err(Error::DecodeError(_)) => {} // bỏ qua gói hỏng
            Err(e) => return Err(bad(&e)),
        }
        if mono.len() > 48000 * 60 * 30 { return Err(bad(&"dài quá 30 phút")); }
    }
    if mono.is_empty() || rate == 0 { return Err(bad(&"không có mẫu âm thanh nào")); }
    Ok((mono, rate))
}

/// Biên độ RMS theo từng cửa sổ 1/30 giây, chuẩn hóa 0..1 theo đỉnh → khẩu hình.
// ponytail: RMS biên độ + ZCR (bên dưới), chưa phân tích phổ (rustfft) để tách nguyên âm — 4 khẩu hình theo độ to đã đủ cho chibi/doodle. Thêm FFT/viseme khi cần nhép miệng theo âm vị.
pub fn lip_sync(mono: &[f32], rate: u32) -> Vec<f64> {
    let win = (rate as f64 / LIPSYNC_RATE) as usize;
    let rms: Vec<f64> = mono.chunks(win.max(1)).map(|c| (c.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / c.len() as f64).sqrt()).collect();
    let peak = rms.iter().cloned().fold(1e-4, f64::max);
    rms.iter().map(|v| ((v / peak).powf(0.7) * 100.0).round() / 100.0).collect()
}

/// Tần số trội ước lượng từ Zero-Crossing Rate theo từng cửa sổ 1/30 giây, chuẩn hóa 0..1 (1 ≈ 6 kHz). Âm xát/gió (s, x, ch…) cho giá trị cao → khép môi.
pub fn lip_sync_zcr(mono: &[f32], rate: u32) -> Vec<f64> {
    let win = (rate as f64 / LIPSYNC_RATE) as usize;
    mono.chunks(win.max(1)).map(|c| {
        if c.iter().map(|s| s.abs()).fold(0.0, f32::max) < 0.01 { return 0.0; } // lặng: nhiễu nền không tính
        let crossings = c.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count();
        ((crossings as f64 / c.len() as f64 * rate as f64 / 2.0 / 6000.0).min(1.0) * 100.0).round() / 100.0
    }).collect()
}

pub struct Voice { /** Đường dẫn tương đối trong thư mục dự án */ pub file: String, pub lip_sync: Vec<f64>, pub zcr: Vec<f64>, pub duration: f64 }

/// Chép tệp giọng vào `cache/tts` của dự án rồi phân tích lip-sync.
pub fn import_voice(dir: &Path, src: &Path) -> Result<Voice, String> {
    let ext = src.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).filter(|e| EXTS.contains(&e.as_str())).ok_or_else(|| format!("Định dạng âm thanh không hỗ trợ (cần: {})", EXTS.join(", ")))?;
    let (mono, rate) = decode(src)?;
    let file = format!("cache/tts/{}.{ext}", uid("voice"));
    std::fs::create_dir_all(dir.join("cache/tts")).and_then(|_| std::fs::copy(src, dir.join(&file))).map_err(|e| format!("Không chép được tệp âm thanh: {e}"))?;
    Ok(Voice { file, lip_sync: lip_sync(&mono, rate), zcr: lip_sync_zcr(&mono, rate), duration: mono.len() as f64 / rate as f64 })
}

fn resample(mono: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to { return mono.to_vec(); }
    let k = from as f64 / to as f64;
    (0..(mono.len() as f64 / k) as usize).map(|i| { let x = i as f64 * k; let j = x as usize; let f = (x - j as f64) as f32; mono[j] * (1.0 - f) + mono.get(j + 1).copied().unwrap_or(0.0) * f }).collect() // nội suy tuyến tính
}

/// Trộn lời thoại từng cảnh + nhạc nền (lặp, mờ dần 1s cuối) → mono 48kHz dài đúng bằng phim. None nếu phim không có âm thanh.
pub fn mix(p: &Project, dir: &Path) -> Result<Option<Vec<f32>>, String> {
    let load = |rel: &str| -> Result<Vec<f32>, String> { let (m, r) = decode(&studio_core::safe_join(dir, rel).ok_or("Đường dẫn âm thanh không hợp lệ")?)?; Ok(resample(&m, r, MIX_RATE)) };
    let mut out = vec![0f32; (p.total_duration() * MIX_RATE as f64) as usize];
    let (mut any, mut start) = (false, 0.0);
    for sc in &p.scenes {
        if let Some(f) = &sc.audio.audio_file {
            let (voice, at) = (load(f)?, (start * MIX_RATE as f64) as usize);
            let n = voice.len().min((sc.duration * MIX_RATE as f64) as usize).min(out.len().saturating_sub(at));
            for i in 0..n { out[at + i] += voice[i]; }
            any = true;
        }
        start += sc.duration;
    }
    if let Some(f) = &p.settings.bgm_file {
        let (bgm, vol, len) = (load(f)?, p.settings.bgm_volume as f32, out.len());
        for (i, s) in out.iter_mut().enumerate() { *s += bgm[i % bgm.len()] * vol * ((len - i) as f32 / MIX_RATE as f32).min(1.0); }
        any = true;
    }
    Ok(any.then(|| { for s in &mut out { *s = s.clamp(-1.0, 1.0); } out }))
}

pub fn write_wav(path: &Path, mono: &[f32], rate: u32) -> Result<(), String> {
    let mut w = hound::WavWriter::create(path, hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int }).map_err(|e| e.to_string())?;
    for s in mono { w.write_sample((s * 32767.0) as i16).map_err(|e| e.to_string())?; }
    w.finalize().map_err(|e| e.to_string())
}
