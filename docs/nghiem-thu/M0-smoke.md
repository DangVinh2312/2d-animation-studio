# Nghiệm thu M0 mục 3 — Smoke test lặp lại được

Lộ trình: `docs/lo-trinh-studio-hybrid-2d-3d.md`, M0 mục 3.

| Thành phần | Tệp |
|---|---|
| Test tích hợp Rust (binary `studio-mcp` thật qua MCP stdio) | `crates/studio-mcp/tests/smoke.rs` |
| Kịch bản macOS/Linux | `tools/smoke/run.sh` |
| Kịch bản Windows PowerShell | `tools/smoke/run.ps1` (CHƯA CHẠY) |
| Log mỗi lần chạy | `target/smoke/<ngày giờ>.log` |

## Cách chạy

```sh
tools/smoke/run.sh            # đủ các bước, in bảng tóm tắt
tools/smoke/run.sh --strict   # bước NOT_RUN cũng tính là chưa đạt (mã thoát 2)
tools/smoke/run.sh --full     # xuất MP4 cả phim thay vì chỉ cảnh đầu (lâu hơn nhiều)

# chỉ riêng smoke MCP, xem từng dòng SMOKE|…
STUDIO_FFMPEG=target/ffmpeg/ffmpeg STUDIO_SMOKE_REQUIRE_FFMPEG=1 \
  cargo test -p studio-mcp --test smoke -- --nocapture
```

```powershell
powershell -ExecutionPolicy Bypass -File tools\smoke\run.ps1   # Windows; -Strict -Full -SkipBundle -NoDownload
```

Mã thoát: 0 = không bước nào trượt, 1 = có bước trượt, 2 = `--strict` và còn bước NOT_RUN.

## Nội dung `smoke.rs`

Mỗi phim mẫu v5 (`studio_core::SAMPLES`, 4 phim) là một test riêng, chạy song song, dự án tạm ở
`target/tmp/smoke/phim-<i>-<slug>.studio` (xóa sạch trước mỗi lần). Mỗi bước in một dòng
`SMOKE|<phim>|<bước>|PASS/NOT_RUN/FAIL|<ms>|<chi tiết>`; bước đang dở lúc panic in `FAIL`.

| Bước | Kiểm gì |
|---|---|
| `mcp_stdio` | Ghi nguyên văn `project.json` mẫu → `initialize` → `notifications/initialized` → `tools/list`: không phân trang, không trùng tên, mỗi tool có mô tả và `inputSchema` kiểu object, chứa đủ 35 tên gốc (liệt kê trong `BASE_TOOLS`; tool mới như hybrid được phép thêm và được ghi vào log) → tool lạ `set_project` bị từ chối → `get_project`. Đóng stdin → server thoát mã 0. |
| `mo_luu` | `project.json` sau khi mở parse lại được và bằng phim mẫu; `get_project` bằng phim mẫu; khớp số liệu baseline (kích thước, fps, số cảnh, thời lượng); mở lần hai: `get_project` giống hệt lần đầu và `project.json` không đổi một byte. |
| `png` | `seek_and_capture` giữa cảnh đầu (rộng mặc định 960) và giữa cảnh cuối (`width` 640): đúng một ảnh PNG, có chữ ký, giải mã được, đúng kích thước (tỉ lệ khung, làm chẵn), không một màu. |
| `wav` | WAV PCM 16-bit mono 48 kHz tự viết header (1,0 s: 0,2 s lặng, 0,5 s bíp 880 Hz, 0,3 s lặng) → `add_voiceover` có `audioPath`: tệp được chép nguyên byte vào `cache/tts/*.wav`, 30 giá trị lip-sync khớp vùng lặng/bíp, có phụ đề tiếng Việt, độ dài cảnh theo quy tắc core, đĩa = bộ nhớ, còn nguyên sau khi mở lại. |
| `mp4` | Tìm FFmpeg: `STUDIO_FFMPEG` → PATH → `target/ffmpeg/ffmpeg`; bản ngoài PATH được nối vào `<dự án>/cache/ffmpeg` (đúng chỗ `ensure_ffmpeg` tìm, tránh tải mạng). Cắt dự án còn cảnh 1 bằng tool `remove` (giữ kích thước, fps gốc; `STUDIO_SMOKE_FULL=1` để xuất cả phim) → `export_video` → FFmpeg kiểm: H.264 yuv420p đúng kích thước và 30 fps; AAC 48000 Hz mono; số khung = ⌈thời lượng × fps⌉; `Duration` lệch ≤ 0,1 s; rãnh âm dài đúng (±0,1 s) và có tiếng bíp (đỉnh > −20 dB); không còn tệp `.part`. |

Không có FFmpeg: bước `mp4` in `NOT_RUN` kèm lý do và KHÔNG gọi `export_video` (không âm thầm coi
là đạt, không tải mạng ngầm). `STUDIO_SMOKE_REQUIRE_FFMPEG=1` (run.sh/ps1 tự đặt khi đã thấy
FFmpeg) biến thiếu FFmpeg thành trượt. `STUDIO_SMOKE_SKIP_MP4=1` chủ động bỏ bước này (cũng NOT_RUN).

Test thứ năm `smoke_generate_voiceover_bao_loi_ngoai_macos` chỉ dành cho Windows/Linux:
`generate_voiceover` phải báo lỗi chứa "chỉ chạy trên macOS" và "add_voiceover", dự án không đổi.
Trên macOS nó bị `#[ignore]` (tool gọi `say` thật).

## Cập nhật 2026-12-09 11:31 — smoke ĐẠT toàn bộ

Test `exports_mp4_with_audio` đã được sửa (kỳ vọng tính từ `total_duration() × fps` thay cho
hằng `(72, 72)`, kèm kiểm cảnh không ngắn hơn giọng). Chạy lại `tools/smoke/run.sh`:
**"KẾT QUẢ: ĐẠT — mọi bước đã chạy và đạt, tổng 142s"**, mã thoát 0, log
`target/smoke/20261209-113158.log`; `exporter_mp4`: `1 passed; 0 failed`; `smoke_mcp`:
`4 passed; 0 failed; 1 ignored`. Các bước Windows bên dưới vẫn NOT_RUN.
Mục "Kết quả chạy thật trên macOS" dưới đây là lần chạy 09:01, giữ nguyên làm lịch sử.

## Kết quả chạy thật trên macOS

- Ngày: 2026-12-09 09:01:00 +0700 (lần chạy `20261209-090100`), tổng **139 s**.
- Lệnh: `tools/smoke/run.sh` (không `--full`, không `--strict`).
- Log: `target/smoke/20261209-090100.log` (816 dòng).
- Máy: macOS 26.6.2 (25G83), Darwin 25.6.0 x86_64; Intel Core i5-1038NG7 @ 2.00GHz, 8 luồng,
  RAM 16 GB.
- Công cụ: rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1, node v24.20.0, pnpm 12.14.0;
  FFmpeg 9.0.2 (bản dựng martin-riedl.de) ở `target/ffmpeg/ffmpeg`, không có trong PATH.
- Mã nguồn: git `fcda631` + 10 mục chưa commit (các agent khác đang sửa song song).

**Kết luận: TRƯỢT 1 bước (`exporter_mp4`, lỗi có sẵn ngoài phạm vi smoke — xem dưới), mọi bước
smoke MCP đều ĐẠT, không bước nào NOT_RUN trừ phép kiểm chỉ dành cho Windows/Linux.**

| Bước | Kết quả | Giây | Ghi chú / dòng test result |
|---|---|---:|---|
| `frontend_typecheck` (`pnpm --filter desktop typecheck`) | PASS | 1 | `tsc --noEmit` mã thoát 0 |
| `frontend_build` (`pnpm --filter desktop build`) | PASS | 2 | `tsc --noEmit && vite build` mã thoát 0 |
| `cargo_build` (`cargo build --workspace`) | PASS | 2 | đã có cache; lần chạy 04:29 từ bản build cũ mất 29 s |
| `cargo_test_workspace` (`cargo test --workspace --features studio-core/schema -- --skip smoke_`) | PASS | 44 | 448 đạt, 0 trượt, 1 bỏ qua qua 19 dòng `test result: ok.` (lớn nhất: `302 passed; 0 failed; 0 ignored`, `84 passed; 0 failed; 0 ignored`) |
| `ffmpeg` | PASS | 0 | `target/ffmpeg/ffmpeg`, `ffmpeg version 9.0.2` |
| `exporter_mp4` (`cargo test -p studio-exporter -- --ignored --nocapture exports_mp4_with_audio`) | **FAIL** | 8 | `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.88s` |
| `smoke_mcp` (`cargo test -p studio-mcp --test smoke -- --nocapture`) | PASS | 80 | `test result: ok. 4 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 79.43s` |
| `smoke_mcp_stdio` | PASS | – | 4/4 phim; 35 tool = 35 gốc + 0 mới |
| `smoke_mo_luu` | PASS | – | 4/4 phim |
| `smoke_png` | PASS | – | 4/4 phim |
| `smoke_wav` | PASS | – | 4/4 phim |
| `smoke_mp4` | PASS | – | 4/4 phim, FFmpeg thật, không NOT_RUN |
| `smoke_generate_voiceover_loi` | N/A (NOT_RUN trên macOS) | – | chỉ áp dụng Windows/Linux; test bị `ignore` |

### Từng phim

| Phim | Bước | Kết quả | ms | Chi tiết |
|---|---|---|---:|---|
| bach_dang | mcp_stdio | PASS | 174 | 35 tool = 35 gốc + 0 mới |
| bach_dang | mo_luu | PASS | 29 | 4 cảnh, 23,5 s, 1920x1080@30; project.json 14214 byte, mở 2 lần không đổi |
| bach_dang | png | PASS | 179 | t=2,75 s 960x540 40135 byte; t=20,75 s 640x360 39601 byte |
| bach_dang | wav | PASS | 126 | WAV 96044 byte 48 kHz mono → `cache/tts/voice_*.wav`; 30 giá trị lip-sync; còn sau khi mở lại |
| bach_dang | mp4 | PASS | 13028 | cắt còn cảnh 1/4 (5,5 s), xuất 12009 ms: h264 yuv420p 1920x1080 30 fps; aac 48000 Hz mono; 165 khung; 5,50 s; âm 5,500 s, đỉnh −6 dB |
| dap_cau_hut | mcp_stdio | PASS | 148 | 35 tool = 35 gốc + 0 mới |
| dap_cau_hut | mo_luu | PASS | 29 | 2 cảnh, 11 s, 1920x1080@30; project.json 9774 byte, mở 2 lần không đổi |
| dap_cau_hut | png | PASS | 169 | t=2,00 s 960x540 57099 byte; t=7,50 s 640x360 33879 byte |
| dap_cau_hut | wav | PASS | 125 | như trên |
| dap_cau_hut | mp4 | PASS | 11595 | cắt còn cảnh 1/2 (4 s), xuất 10279 ms: h264 yuv420p 1920x1080 30 fps; aac 48000 Hz mono; 120 khung; 4,00 s; âm 4,000 s, đỉnh −6 dB |
| vi_cua_tui | mcp_stdio | PASS | 171 | 35 tool = 35 gốc + 0 mới |
| vi_cua_tui | mo_luu | PASS | 30 | 2 cảnh, 11 s, 1080x1920@30; project.json 9063 byte, mở 2 lần không đổi |
| vi_cua_tui | png | PASS | 1364 | t=3,00 s 960x1706 1265561 byte; t=8,50 s 640x1138 850511 byte |
| vi_cua_tui | wav | PASS | 297 | như trên |
| vi_cua_tui | mp4 | PASS | 46303 | cắt còn cảnh 1/2 (6 s), xuất 45307 ms: h264 yuv420p 1080x1920 30 fps; aac 48000 Hz mono; 180 khung; 6,00 s; âm 6,000 s, đỉnh −6 dB |
| sinh_nhat_nam_ay | mcp_stdio | PASS | 194 | 35 tool = 35 gốc + 0 mới |
| sinh_nhat_nam_ay | mo_luu | PASS | 36 | 20 cảnh, 81,2 s, 1920x1080@30; project.json 48748 byte, mở 2 lần không đổi |
| sinh_nhat_nam_ay | png | PASS | 617 | t=2,00 s 960x540 379936 byte; t=79,50 s 640x360 3382 byte |
| sinh_nhat_nam_ay | wav | PASS | 156 | như trên |
| sinh_nhat_nam_ay | mp4 | PASS | 78248 | cắt còn cảnh 1/20 (4 s), xuất 76548 ms: h264 yuv420p 1920x1080 30 fps; aac 48000 Hz mono; 120 khung; 4,00 s; âm 4,000 s, đỉnh −6 dB |

Đã cắt gì: bước `mp4` xóa mọi cảnh trừ cảnh đầu (bach_dang 4→1, dap_cau_hut 2→1, vi_cua_tui
2→1, sinh_nhat_nam_ay 20→1), giữ nguyên kích thước và fps gốc. Các bước trước dùng phim đầy đủ.
Phim chậm nhất (sinh_nhat_nam_ay) mất ~78 s cho 4 s phim ở 1920x1080 trên máy này, nên cả bộ
smoke MCP 80 s, cả kịch bản 139 s — dưới mục tiêu 5 phút. Chế độ `--full` chưa chạy (NOT_RUN).

Ổn định: ba lần chạy trên máy này (04:09, 04:29, 09:01 ngày 2026-12-09) cho cùng số byte của
từng PNG, cùng số khung/thời lượng MP4 và cùng kết quả từng bước; chỉ thời gian và tên tệp
`voice_<dấu thời gian>.wav` khác nhau.

### Bước trượt: `exporter_mp4` (lỗi có sẵn, ngoài phạm vi)

```
thread 'tests::exports_mp4_with_audio' panicked at crates/studio-exporter/src/lib.rs:116:9:
assertion `left == right` failed
  left: (120, 120)
 right: (72, 72)
```

Test có sẵn trong `crates/studio-exporter/src/lib.rs` (không bị sửa so với commit `fcda631`) giả
định cảnh 1 của `sample(1)` co về 2,4 s (giọng 2,0 s + 0,4 s đệm), nhưng cảnh đó dài 4,0 s và quy
tắc core chỉ kéo dài cảnh, không rút ngắn (`max(thời lượng cảnh, giọng + 0,4)`), nên đúng là
4,0 s × 30 = 120 khung. Smoke MCP xác nhận cùng hành vi (`dap_cau_hut` cảnh 1 = 4 s, 120 khung).
Đây là kỳ vọng cũ của test, không phải lỗi xuất MP4; MP4 xuất ra vẫn được tạo. Sửa nằm ngoài
phạm vi nhiệm vụ này (không được sửa crate khác): chủ của `studio-exporter` cần đổi kỳ vọng thành
`(120, 120)` hoặc dùng giọng dài hơn 3,6 s. Kịch bản smoke cố ý vẫn báo bước này là FAIL.

### Chưa chạy / chưa kiểm trên máy này

| Hạng mục | Trạng thái | Lý do |
|---|---|---|
| `smoke_generate_voiceover_bao_loi_ngoai_macos` | NOT_RUN | chỉ áp dụng Windows/Linux; macOS chạy `say` thật |
| `--full` (xuất MP4 cả phim) | NOT_RUN | ước tính ~26 phút cho sinh_nhat_nam_ay trên máy này (78 s cho 4 s phim × 81,2 s) |
| Gói Tauri (`pnpm build`) | NOT_RUN | run.sh không có bước này; chỉ run.ps1 kiểm |
| `run.ps1` | NOT_RUN | máy không có PowerShell; chỉ kiểm được BOM UTF-8 của tệp |
| Xem ảnh PNG/MP4 bằng mắt người | NOT_RUN | smoke chỉ kiểm máy (giải mã, kích thước, codec, số khung, âm lượng) |

## Windows đích

`tools/smoke/run.ps1` viết cho Windows PowerShell 5.1+, CHƯA CHẠY lần nào. Lần chạy đầu điền
vào bảng dưới (kết quả hoặc lỗi cụ thể, kèm dòng `test result`) và chép bảng TÓM TẮT từ log.

- Ngày chạy: _(điền)_
- Máy: Windows _(phiên bản, build)_, CPU _(…)_, RAM _(…)_
- Công cụ: rustc _(…)_, cargo _(…)_, node _(…)_, pnpm _(…)_, PowerShell _(…)_
- Lệnh: `powershell -ExecutionPolicy Bypass -File tools\smoke\run.ps1`
- Log: `target\smoke\<ngày giờ>.log`

| Bước | Kiểm gì | Trạng thái | Giây | Kết quả / lỗi cụ thể |
|---|---|---|---:|---|
| `frontend_typecheck` | `pnpm --filter desktop typecheck` | NOT_RUN | | |
| `frontend_build` | `pnpm --filter desktop build` | NOT_RUN | | |
| `cargo_build` | `cargo build --workspace` | NOT_RUN | | |
| `cargo_test_workspace` | `cargo test --workspace --features studio-core/schema -- --skip smoke_` | NOT_RUN | | |
| `exporter_mp4` | `ensure_ffmpeg(target\ffmpeg)` tải FFmpeg nếu chưa có, rồi xuất MP4 có âm (test đã sửa ngày 2026-12-09, dự kiến PASS) | NOT_RUN | | |
| `ffmpeg_repo` | `target\ffmpeg\ffmpeg.exe` repo tự tải chạy được `-version` | NOT_RUN | | |
| `ffmpeg` | bản FFmpeg dùng cho smoke: `STUDIO_FFMPEG` → PATH → `target\ffmpeg` | NOT_RUN | | |
| `smoke_mcp` | `cargo test -p studio-mcp --test smoke -- --nocapture` (5 test, không có test bị ignore) | NOT_RUN | | |
| `smoke_mcp_stdio` | 4 phim: handshake, đủ 35 tool gốc, `get_project` | NOT_RUN | | |
| `smoke_mo_luu` | 4 phim: mở/lưu, mở lần hai không đổi | NOT_RUN | | |
| `smoke_png` | 4 phim: `seek_and_capture` PNG hợp lệ | NOT_RUN | | |
| `smoke_wav` | 4 phim: đường nhập WAV 48 kHz bằng `add_voiceover` | NOT_RUN | | |
| `smoke_mp4` | 4 phim: `export_video` H.264 + AAC 48 kHz, số khung, thời lượng | NOT_RUN | | |
| `smoke_generate_voiceover_loi` | `generate_voiceover` báo "chỉ chạy trên macOS — hãy dùng add_voiceover…", dự án không đổi | NOT_RUN | | |
| `tauri_bundle` | `pnpm build` (`tauri build`) | NOT_RUN | | |
| `tauri_installer` | có `.exe`/`.msi` mới trong `target\release\bundle` | NOT_RUN | | |

Điểm cần để ý khi chạy lần đầu trên Windows (chưa kiểm được):

- Tệp `run.ps1` lưu UTF-8 có BOM để PowerShell 5.1 đọc đúng tiếng Việt; giữ BOM khi sửa.
- Mỗi bước chạy qua `cmd.exe /d /c` (pnpm là tệp `.cmd`); log mỗi bước ghi stdout rồi stderr.
- Smoke nối FFmpeg vào `<dự án>\cache\ffmpeg.exe` bằng hard link, không được thì chép tệp.
- Nếu PATH đã có `ffmpeg.exe`, `ensure_ffmpeg` dùng bản đó và không tải bản riêng, nên
  `ffmpeg_repo` báo NOT_RUN; tạm gỡ khỏi PATH rồi chạy lại để kiểm đường tải.
