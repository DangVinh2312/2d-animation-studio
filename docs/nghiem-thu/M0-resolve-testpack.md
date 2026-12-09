# Nghiệm thu M0 mục 3 — Gói thử nhập DaVinci Resolve 5 giây

Lộ trình: `docs/lo-trinh-studio-hybrid-2d-3d.md`, M0 mục 3 (gói thử) và hàng "Bàn giao" của bảng chỉ tiêu.
Mục đích: chốt thiết lập nhập Resolve Free trên máy Windows đích (frame rate, alpha, màu, âm, phụ đề)
**trước** khi viết exporter ở M5. Gói này không đi qua renderer của studio: hình vẽ bằng tiny-skia + font
của repo để mọi mốc kiểm (vị trí, màu, alpha, số khung) biết trước và đọc lại được bằng máy.

| Thành phần | Tệp |
|---|---|
| Bộ sinh gói + tự kiểm | `crates/studio-exporter/examples/resolve_testpack.rs` |
| Gói sinh ra (không commit, tái tạo được) | `target/resolve-testpack/` |
| Kết quả tự kiểm lúc sinh | `target/resolve-testpack/selfcheck.json` |

## Cách sinh

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo run --release -p studio-exporter --example resolve_testpack
```

- FFmpeg được tìm như exporter của repo (`studio_exporter::find_ffmpeg`: PATH hoặc `target/ffmpeg/`).
  Không có FFmpeg thì vẫn sinh PNG/WAV/SRT/CSV/manifest, phần MP4/MOV ghi `NOT_RUN`.
- Thư mục gói bị xóa và dựng lại mỗi lần chạy. Mã thoát 1 nếu có phép tự kiểm `FAIL`.
- Tất định: không có dấu thời gian trong tệp; FFmpeg chạy `+bitexact`, `-map_metadata -1`, một luồng
  mã hóa. Hai lần chạy liên tiếp cho `checksums.sha256` giống hệt (xem mục kết quả).
- Thời gian một lần chạy trên máy phát triển (Intel macOS, release): 51–75 giây, phần lớn là giải mã lại
  để tự kiểm và mã hóa ProRes.

Để mang sang Windows: chép nguyên thư mục `target/resolve-testpack/` (136 MB, phần lớn là hai MOV tham
chiếu: ProRes 77 MB, PNG 18,6 MB; chuỗi PNG 35 MB), rồi kiểm `checksums.sha256` trên máy đích (PowerShell: `Get-FileHash -Algorithm SHA256 <tệp>`).

## Nội dung gói

| Tệp | Nội dung |
|---|---|
| `png/testpack_0001.png` … `testpack_0120.png` | PNG RGBA 8 bit, **alpha thẳng** (straight), 1920×1080, 24 fps, nền trong suốt, đánh số liên tục từ 1. Tệp số N chứa khung N−1 (khung đếm từ 0). PNG không gắn chunk màu (giá trị sRGB/Rec.709, dải đầy đủ). |
| `audio/testpack_48k_stereo.wav` | PCM 16 bit, 48 kHz, stereo, đúng 240 000 mẫu (5 giây), cùng điểm gốc với khung 0. Im lặng tuyệt đối trừ **một** tiếng chạm 2 400 mẫu bắt đầu đúng mẫu **120 000 = khung 60 × 2 000**, đỉnh ở mẫu đầu, hai kênh giống hệt. |
| `subtitles/testpack_vi.srt` | UTF-8 không BOM, LF, dạng dựng sẵn (NFC). 3 câu: 0–2,500 s câu mẫu; 2,500–3,500 s "CHẠM — khung 60, mẫu 120000"; 3,500–5,000 s dãy dấu khó. |
| `shots.csv` | `shot_id,in_frame,out_frame_exclusive,frames,fps,path_pattern,start_number,first_file,last_file,handle_head,handle_tail,ghi_chu`. SH010 = [0,60), SH020 = [60,120); out **loại trừ**; phần dư (handles) đầu/cuối = 0. |
| `preview/testpack_preview_light.mp4`, `…_dark.mp4` | H.264 yuv420p (dải tv, gắn nhãn Rec.709 đủ ma trận/primaries/trc) + AAC 48 kHz stereo; chuỗi PNG ghép alpha thẳng lên nền #F0F0F0 và #101010. Chỉ để xem nhanh. |
| `reference/testpack_reference_png.mov` | MOV codec PNG RGBA + PCM: giải mã lại giống hệt từng byte chuỗi PNG. Tham chiếu "một tệp có alpha". |
| `reference/testpack_reference_prores4444.mov` | ProRes 4444 có alpha (yuva444p, nhãn Rec.709) + PCM. Tham chiếu dạng trung gian quen thuộc của Resolve. |
| `manifest.json` | Thông số video/âm/phụ đề/shot, khung chạm, tọa độ các mốc kiểm, phiên bản FFmpeg, tóm tắt tự kiểm, SHA-256 + kích thước từng tệp (trừ chính nó và `checksums.sha256`). |
| `checksums.sha256` | Dòng `sha256  đường-dẫn` cho mọi tệp (kể cả `manifest.json`). |
| `selfcheck.json`, `README.txt` | Kết quả tự kiểm; mô tả ngắn cho người nhận gói. |

### Trên mỗi khung PNG

- **Bộ đếm khung** `KHUNG 060 / 119`, dòng phụ `tệp testpack_0061.png · TC 00:00:02:12 · mẫu âm 120000`.
- **Mã nhị phân 8 bit** của số khung (8 ô tại x = 60 + 52·i, y = 190; trắng = 1, trái = bit cao) — máy đọc
  lại được sau khi mã hóa để phát hiện rơi/lặp khung.
- **Ô vuông 16 px màu (255,0,255)** ở đúng bốn góc — soát cắt xén/co giãn.
- **Vật chuyển động nhanh**: thanh quét 80 px/khung (hết bề ngang mỗi giây) và quả bóng lao 77,5 px/khung
  từ khung 48, mép bóng chạm mép hộp **đúng khung 60**.
- **Khung chạm (khung 60, tệp `testpack_0061.png`, TC 00:00:02:12)**: viền đỏ 24 px quanh ảnh + chữ "CHẠM" +
  sao va chạm — chỉ có ở khung này; 3 khung trước/sau ghi nhãn "chạm −3 … +3".
- **Hình nét đen + màu phẳng**: hộp, bóng, sao, thanh quét.
- **Ô thử alpha KHÔNG viền** (để lộ quầng biên): A = đĩa (255,204,0) đặc; B = vuông (0,170,255) alpha 128;
  C = dốc alpha trắng 1→255 (mỗi mức 2 px, x = 462…971).
- **Chữ tiếng Việt có dấu** "Lan trao hộp bánh cho Minh — đặt sách xuống" bằng cả bốn font của repo
  (`crates/studio-renderer/fonts`: Be Vietnam Pro Bold/Regular, Baloo 2 wght 700, Patrick Hand) và dãy
  "ă â ê ô ơ ư đ Đ — ấ ầ ẩ ẫ ậ ẳ ỡ ữ ỵ ỷ". Chữ trắng viền đen và chữ đen viền trắng để đọc được trên cả nền
  sáng lẫn tối.

## Kết quả tự kiểm trên macOS

Chạy ngày 09.12.2026 trên máy phát triển (Intel Core i5-1038NG7, macOS 26.6.2, x86_64, bản release),
FFmpeg `9.0.2` (bản dựng martin-riedl.de tại `target/ffmpeg/ffmpeg`). Kết quả: **31 PASS, 0 FAIL, 1 NOT_RUN**
(nhập Resolve). Thời gian một lần chạy: 51–75 giây (ba lần chạy).

**Tất định:** chạy hai lần liên tiếp với cùng mã → `checksums.sha256` (130 tệp, kể cả `manifest.json`, MP4,
MOV) giống hệt từng byte.

| Nhóm | Phép kiểm (giải mã lại tệp đã ghi) | Số đo | Kết quả |
|---|---|---|---|
| PNG | 120 tệp `testpack_0001…0120.png`, liên tục, không thừa/thiếu | 120 tệp | PASS |
| PNG | Mọi tệp giải mã được, RGBA 8 bit, 1920×1080 | 0 tệp lỗi | PASS |
| PNG | Mã nhị phân đọc lại = số khung (tệp N ↔ khung N−1) | 0 khung lệch | PASS |
| PNG | **Alpha thẳng**: mọi điểm có alpha > 0 quanh đĩa A (không viền) giữ đúng RGB (255,204,0) — không quầng tối | 42 720 điểm biên bán trong suốt / 120 khung, 0 lệch | PASS |
| PNG | Tâm ô A = (255,204,0,255), ô B = (0,170,255,128) | 0 khung lệch | PASS |
| PNG | Dốc C đủ 255 mức alpha, RGB luôn 255 | 0 khung lệch | PASS |
| PNG | Điểm trống luôn (0,0,0,0); trung bình 81% điểm ảnh trong suốt | 0 khung lệch | PASS |
| PNG | Viền đỏ chỉ ở khung 60 | 0 khung lệch | PASS |
| WAV | 48 kHz, 2 kênh, 16 bit, 240 000 mẫu | đúng | PASS |
| WAV | Mẫu khác 0 đầu tiên = đỉnh = **120 000** (= 60 × 2 000) | 120 000 | PASS |
| WAV | Mẫu khác 0 cuối cùng = 122 399 (một tiếng chạm 2 400 mẫu), sau đó im lặng tuyệt đối | 122 399 | PASS |
| WAV | Hai kênh giống hệt | đỉnh 26 214 | PASS |
| Văn bản | SRT, CSV, README: UTF-8 hợp lệ, không BOM, 0 dấu tổ hợp (NFC), có câu mẫu | 0 dấu tổ hợp | PASS |
| Văn bản | SRT 3 câu; câu 2 bắt đầu 00:00:02,500; câu 3 hết 00:00:05,000 | đúng | PASS |
| Font | Bốn font của repo có đủ glyph cho câu mẫu + dãy dấu (Baloo 2 và Patrick Hand không cần font dự phòng) | 0 glyph thiếu | PASS |
| MP4 sáng/tối | Giải mã lại đủ 120 khung; mã nhị phân từng khung đúng thứ tự (không rơi/lặp); viền đỏ chỉ ở khung 60 | 120/120 | PASS ×2 |
| MP4 sáng | Ghép alpha: tâm ô A/B/nền lệch tối đa 2,86 mức so với tính tay; hàng qua ô thử lệch độ chói TB 1,36, tối đa 3,0; 0 điểm vượt khỏi khoảng [nền, màu] ±12 (không quầng) | 112 800 điểm | PASS |
| MP4 tối | Như trên: lệch tâm tối đa 1,30 mức; độ chói TB 0,60, tối đa 2,38; 0 điểm quầng | 112 800 điểm | PASS |
| MP4 sáng/tối | Âm sau AAC: điểm vượt 10% FS đầu tiên = mẫu 120 000 (lệch 0), đỉnh 120 001; trước mẫu 117 952 biên độ tối đa 0 | lệch 0 mẫu | PASS ×2 |
| MP4 sáng/tối | `h264 … yuv420p(tv, bt709, progressive)`, 24 fps, AAC 48 kHz stereo | đúng | PASS ×2 |
| MOV PNG | 120 khung RGBA giống hệt từng byte chuỗi PNG; PCM: mẫu khác 0 đầu tiên 120 000, đủ 240 000 mẫu | 0 khung khác | PASS ×2 |
| MOV ProRes 4444 | 120 khung, alpha lệch tối đa 1 mức, màu vùng đặc lệch tối đa 2 mức, `yuva444p12le(tv, bt709, progressive)`; PCM đúng | — | PASS ×2 |
| Resolve | Nhập trên Resolve Free/Windows | — | **NOT_RUN** |

Ghi chú trung thực:
- Lần chạy đầu tiên (trước khi sửa) MP4 chỉ gắn ma trận màu: `yuv420p(tv, bt709/unknown/unknown)` — FFmpeg 9
  lấy nhãn primaries/trc từ khung chứ không từ tùy chọn đầu ra. Đã thêm bộ lọc `setparams` và siết phép kiểm
  thành `(tv, bt709, progressive)`; số liệu bảng trên là của lần chạy sau khi sửa.
- "Không quầng" ở MP4 được kiểm theo hàng điểm ảnh qua tâm các ô thử (y = 870, x = 60…999), không phải toàn ảnh.
- Ảnh khung 60 của MP4 nền tối đã được xem lại (trích bằng FFmpeg): chữ có dấu, viền đỏ, bộ đếm hiển thị đúng.
  Đây là xem bằng mô hình, không phải người duyệt.

## Quy trình kiểm nhập trên DaVinci Resolve Free / Windows (làm tay — NOT_RUN)

Chuẩn bị: chép gói sang máy đích, kiểm SHA-256 (ít nhất `png/testpack_0061.png`,
`audio/testpack_48k_stereo.wav`, `subtitles/testpack_vi.srt`) khớp `checksums.sha256`.

1. **Tạo project mới** → File › Project Settings:
   - Master Settings: Timeline resolution 1920×1080 HD; **Timeline frame rate 24**; **Playback frame rate 24**
     (đặt TRƯỚC khi nhập bất cứ gì — Resolve khóa timeline frame rate sau khi có clip).
   - Color Management: Color science **DaVinci YRGB**; Timeline color space **Rec.709 Gamma 2.4**; Output color
     space **Rec.709 Gamma 2.4** (ghi lại nếu máy dùng thiết lập khác).
   - General Options/Conform: ghi lại giá trị mặc định nếu có thay đổi.
   - Preferences › User › Editing (hoặc Media Pool): kiểm "Standard still duration" không ảnh hưởng chuỗi ảnh
     (chuỗi phải hiện thành MỘT clip, không phải 120 ảnh tĩnh).
2. **Nhập chuỗi PNG**: Media Pool › Import Media › chọn thư mục `png` (Media Pool hiển thị dạng chuỗi
   `testpack_[0001-0120].png`). Nếu hiện 120 ảnh rời: bật "Show Individual Frames" = tắt, nhập lại.
   - Chuột phải clip › Clip Attributes: **Video Frame Rate = 24**; **Alpha mode = Straight** (không chọn
     Premultiplied); ghi lại giá trị Resolve tự nhận trước khi sửa.
   - Kiểm Metadata/Clip Attributes: Frames = **120**, Start TC 00:00:00:00, End TC 00:00:04:23 (hoặc tương đương).
3. **Nhập WAV và SRT**: kéo `audio/testpack_48k_stereo.wav` (48 kHz, 2 kênh) và `subtitles/testpack_vi.srt`
   (File › Import › Subtitle) vào Media Pool.
4. **Dựng timeline**: tạo timeline 24 fps mới; đặt clip PNG ở V2, WAV ở A1 cùng bắt đầu tại 00:00:00:00; phụ
   đề vào track Subtitle tại 0; thêm một Solid Color (Effects › Generators) ở V1 làm nền — kiểm lần lượt với
   nền trắng/xám sáng và nền đen.
5. **So frame count đầu/cuối**: đầu timeline hiển thị "KHUNG 000 / 119" và tệp 0001; khung cuối hiển thị
   "KHUNG 119 / 119" và tệp 0120; độ dài clip trên timeline = 120 khung = 5:00 giây. Nhảy tới
   00:00:02:12 phải thấy viền đỏ "CHẠM" và chỉ khung này có viền.
6. **Quầng biên / alpha**: phóng 400–800% (Viewer zoom) vào mép đĩa vàng A và chữ trắng viền đen trên nền đen
   và nền sáng:
   - đúng (straight): mép đĩa A chuyển mượt vàng → nền, không có viền tối trên nền sáng, không viền sáng trên nền tối;
   - sai (bị coi là premultiplied): mép sáng/tối hơn rõ rệt, ô B 50% đổi màu so với `manifest.json`
     (`probes.patchB.onLight/onDark`), dốc C có bậc hoặc đổi màu.
   Dùng Color page › Digital Meter / con trỏ đo màu nếu có để so tâm ô A/B với `onLight/onDark`.
7. **Âm**: phóng waveform A1; phần đầu (0 → 2,5 s) và cuối (sau ~2,55 s) phải phẳng tuyệt đối; tiếng chạm
   bắt đầu đúng 00:00:02:12 (khung 60). Bật "Show audio waveform" và bước từng khung: tiếng chạm không được
   trễ/sớm so với khung có viền đỏ.
8. **Phụ đề tiếng Việt**: track Subtitle hiện đúng dấu (không ô vuông, không tách dấu rời) cho cả ba câu; câu
   2 bắt đầu đúng 00:00:02:12; câu 3 kết thúc 00:00:05:00. Kiểm cả chữ trong ảnh PNG (bốn font) có hiển thị
   dấu đúng trong Viewer.
9. **Màu**: trên nền Solid đen, tâm ô A (đặc) phải đọc ≈ (255,204,0) trong Viewer/scope ở Rec.709; ghi lại nếu
   lệch rõ (dấu hiệu Resolve hiểu sai dải màu hoặc gamma của PNG).
10. **Xuất lại để đối chiếu (tùy chọn)**: Deliver › H.264 MP4 1920×1080 24 fps; so với
    `preview/testpack_preview_dark.mp4` hoặc `_light.mp4` bằng mắt; đếm khung bằng
    `ffprobe -count_frames` nếu có FFmpeg trên Windows.
11. **Nhập MOV tham chiếu (tùy chọn)**: `reference/testpack_reference_prores4444.mov` và `…_png.mov` — kiểm
    Resolve Free giải mã được không và alpha có tự nhận không (ghi lại kết quả; không phải điều kiện qua M0).

### Bảng kết quả (người kiểm điền — hiện tại NOT_RUN)

Máy: ……………… · Windows (bản/build): ……………… · GPU/driver: ……………… · DaVinci Resolve (Free) phiên bản: ……………… ·
Ngày: ……………… · Người kiểm: ……………… · SHA-256 `checksums.sha256` của gói: ………………

| # | Hạng mục | Thiết lập dùng | Kỳ vọng | Kết quả thực tế | Trạng thái |
|---|---|---|---|---|---|
| 1 | Frame rate project/timeline/clip | 24 / 24 / 24 | clip PNG = 24 fps, không đổi tốc độ | | NOT_RUN |
| 2 | Số khung chuỗi PNG | — | 120 khung, một clip, đầu 0001 / cuối 0120 | | NOT_RUN |
| 3 | Khung đầu / khung cuối trên timeline | — | "KHUNG 000" tại 00:00:00:00, "KHUNG 119" tại 00:00:04:23 | | NOT_RUN |
| 4 | Khung chạm | — | viền đỏ CHỈ tại 00:00:02:12 (khung 60) | | NOT_RUN |
| 5 | Alpha mode tự nhận / đã đặt | Straight | Resolve nhận: …… ; đặt Straight | | NOT_RUN |
| 6 | Quầng biên nền sáng | Solid trắng/xám | không viền tối quanh đĩa A, chữ | | NOT_RUN |
| 7 | Quầng biên nền tối | Solid đen | không viền sáng quanh đĩa A, chữ | | NOT_RUN |
| 8 | Ô B 50% và dốc C | — | màu ô B ≈ `onLight/onDark` trong manifest; dốc mượt | | NOT_RUN |
| 9 | Màu (Rec.709) | YRGB, Rec.709 G2.4 | tâm ô A ≈ (255,204,0) | | NOT_RUN |
| 10 | WAV: định dạng | — | 48 kHz, 2 kênh, 5:00 s | | NOT_RUN |
| 11 | WAV: im lặng đầu/cuối | — | phẳng trước 2,5 s và sau ~2,55 s | | NOT_RUN |
| 12 | WAV: vị trí tiếng chạm | — | đúng khung 60 (00:00:02:12), lệch 0 khung | | NOT_RUN |
| 13 | SRT: dấu tiếng Việt | — | 3 câu đúng dấu, không ô vuông | | NOT_RUN |
| 14 | SRT: thời điểm | — | câu 2 tại 00:00:02:12, câu 3 hết 00:00:05:00 | | NOT_RUN |
| 15 | Chữ có dấu trong ảnh (4 font) | — | hiển thị đúng | | NOT_RUN |
| 16 | CSV shot đọc được | Excel/LibreOffice UTF-8 | 2 shot, out loại trừ, dấu đúng | | NOT_RUN |
| 17 | MOV ProRes 4444 / PNG (tùy chọn) | — | nhập được, alpha đúng | | NOT_RUN |
| 18 | Xuất lại MP4 (tùy chọn) | H.264 24 fps | 120 khung | | NOT_RUN |

Lỗi hoặc khác biệt cụ thể trên máy Windows đích: ghi ở đây và xử lý trước mốc phát hành (điều kiện qua M0).

## Chưa chạy / giới hạn

- **Nhập Resolve Free trên Windows: NOT_RUN** (không có máy Windows/Resolve trong môi trường này). Không có
  kết quả nào ở trên được duyệt bằng mắt người trong Resolve.
- Tự kiểm alpha chỉ chứng minh tệp PNG là alpha thẳng và FFmpeg ghép đúng; nó không chứng minh Resolve diễn
  giải đúng — đó là mục đích của bảng NOT_RUN.
- PNG không gắn chunk `sRGB`/`gAMA`/`cICP`; cách Resolve hiểu gamma của PNG phải ghi nhận ở hàng 9.
- `checksums.sha256` chỉ tất định với cùng phiên bản FFmpeg (MP4/MOV) và cùng crate `image`/`png` (PNG).
