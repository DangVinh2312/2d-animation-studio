# Hàng đợi duyệt của người

> **Quyết định 09.12.2026:** việc duyệt sẽ làm **ngay trong app** (màn hình duyệt đưa lên làm sớm).
> Tệp này chỉ là danh sách tạm, dùng tới khi màn hình duyệt xong. Các mục C (Windows/Resolve) và
> D (người xem mù) là **tùy chọn, không chặn phát hành v1**.

Đây là các việc mà máy không được tự nhận là đã đạt. Người dùng (chủ dự án) đảm nhận vai người
duyệt, kiêm duyệt mỹ thuật, người dựng và người nghiệm thu.

**Cách ghi kết quả:** điền cột **Kết quả** bằng `ĐẠT`, `KHÔNG ĐẠT` hoặc `NGOẠI LỆ`, kèm ngày và ghi chú
(vùng, khung, lý do). Sau khi có lệnh duyệt ở M3, tôi sẽ nhập các kết quả `ĐẠT` hoặc `NGOẠI LỆ` vào
manifest. Mỗi bản ghi giữ tên người duyệt, phạm vi, phiên bản và lý do. Tới lúc đó, mọi tài sản vẫn ở
trạng thái nháp trong dữ liệu.

**Giới hạn vai trò:**

- **Người xem mù** (M2, M5) phải là **ít nhất 3 người khác**, chưa xem kịch bản và không biết phương
  pháp. Chủ dự án không đóng vai này được, nhưng tổ chức buổi xem được: mục D có quy trình.
- **Duyệt trên Windows hoặc Resolve** cần máy Windows có DaVinci Resolve Free (mục C).

## A. Duyệt được ngay

| # | Việc | Xem ở đâu | Câu hỏi cần trả lời | Kết quả |
|---|---|---|---|---|
| A1 | Ảnh render Blender của sân khấu T03 (cổng M1, M0.2) | `docs/nghiem-thu/M1-blender/*.png` (6 ảnh 1080p) | Hai người và hộp đúng vị trí? Hai tay cùng nắm ở khung 47? Chân chạm sàn? Có gì vô lý không? *Lưu ý: dữ liệu trước khi sửa cổ tay.* | |
| A2 | Danh sách lỗi nhìn thấy của bản A (baseline M0.2) | `docs/nghiem-thu/M0-baseline-A.md` mục "Lỗi nhận ra khi xem ảnh"; ảnh trong `docs/nghiem-thu/baseline-A/` | Danh sách do mô hình lập. Có đúng không? Còn thiếu lỗi nào bạn thấy? | |
| A3 | Bấm giờ 20 yêu cầu sửa trên bản A (M0.2, chỉ tiêu thời gian sửa) | biểu mẫu `tools/baseline/bieu-mau-20-yeu-cau-ban-A.csv`; mở dự án `docs/nghiem-thu/baseline-A/baseline_a.project.json` trong app v5 | Làm từng yêu cầu trong app, ghi thời gian thao tác, thời gian chờ, số lần thử. Đây là mốc gốc để M5 so mức giảm 30%. | |
| A4 | Tài sản Kenney cho phim thử | `assets/third-party/kenney/` (`toon-characters/*/Tilesheet/*HD.png`, `Preview.png`), `PROVENANCE.md` | Toon Characters có hợp làm **mẫu chibi thứ hai** (M4.1) không? Tiếng Impact Sounds có hợp cho chạm hộp, đặt sách, bước chân không (`impact-sounds/Audio/*.ogg`)? | |
| A5 | Bản C toon 3D, chạy thử | `docs/nghiem-thu/ban-C/*.png`, `README.md` | Hướng nhìn có đáng làm đối chứng cho so sánh A/B/C ở M3 không? Muốn chỉnh gì (độ dày, màu, viền)? | |

## B. Duyệt sau khi workflow M2 xong (ảnh sẽ được dựng lại)

| # | Việc | Xem ở đâu | Câu hỏi | Kết quả |
|---|---|---|---|---|
| B1 | **Cổ tay sau khi sửa** (lỗi bạn phát hiện) | `docs/nghiem-thu/M2-anh/t03-*` (bản mới) | Cổ tay còn gãy không? Tay nắm hai bên hộp có tự nhiên không? | |
| B2 | Hình cuối T02 (gập khuỷu, tay qua mặt), 2 máy × 2 tỷ lệ | `docs/nghiem-thu/M2-anh/t02-*`, bảng xem `*-sheet-*` | Khuỷu, tay áo, viền có liền? Tay đè mặt và tóc đúng lớp? Có khung nào giật? | |
| B3 | Hình cuối T03 từ hai máy khác hướng, 2 tỷ lệ | `docs/nghiem-thu/M2-anh/t03-*` | Ngón trước hộp, lòng tay sau hộp? Hộp đổi chủ có đọc được không? | |
| B4 | Các ca chương trình báo REVIEW | `docs/nghiem-thu/M2-ket-qua.md` (bảng cổng và số đo) | Với từng phát hiện cần duyệt: chấp nhận (NGOẠI LỆ, kèm lý do), hay yêu cầu sửa? | |
| B5 | **Bộ tranh thử dùng cho phim thử** | ảnh M2 + `crates/studio-hybrid/src/fixture/art.rs` sinh ra | Tranh do mã sinh có đủ dùng cho phim thử 20–30 s, hay cần họa sĩ hoặc nguồn khác? Đây là quyết định lớn nhất về mỹ thuật. | |
| B6 | Bảng thử 12 tư thế khớp và che khuất (E06) | sẽ dựng sau M2 | Từng tư thế đạt hay không | |

## C. Cần máy Windows (nếu bạn có)

| # | Việc | Quy trình | Kết quả |
|---|---|---|---|
| C1 | Smoke test trên Windows, đóng gói Tauri, FFmpeg | `tools/smoke/run.ps1`; bảng điền ở `docs/nghiem-thu/M0-smoke.md` mục Windows | |
| C2 | Nhập gói thử 5 giây vào DaVinci Resolve Free | `docs/nghiem-thu/M0-resolve-testpack.md` mục "Quy trình kiểm nhập" (bảng 18 hàng). Gói tạo bằng `cargo run -p studio-exporter --example resolve_testpack` | |
| C3 | (M5) Nhập gói hậu kỳ phim thử vào Resolve | quy trình sẽ có ở M5 | |

## D. Cần người xem mù (bạn tổ chức, không tự xem)

| # | Việc | Quy trình | Kết quả |
|---|---|---|---|
| D1 | (M2) Xem T03 không tiếng: nhận ra người, tư thế, ai đưa hộp cho ai | `docs/nghiem-thu/M2-ket-qua.md` mục 5: ghép `final.png` thành video 24 fps, cho ≥ 3 người xem một lần, ghi câu trả lời | |
| D2 | (M5) Xem mù phim thử: chấm 1–5 cho sức nặng, ý định, nhận diện, liền nét, nhịp; hỏi ai chủ động và hộp chuyển cho ai khi tắt tiếng | quy trình sẽ có ở M5 | |

## E. Người dựng thao tác trong app (M4)

| # | Việc | Kết quả |
|---|---|---|
| E1 | Năm thao tác sửa chính ngay trong app: kéo khoảng khóa chân, kéo đích tay, thay hoặc vẽ đè nét neo mốc, chọn phạm vi vá và duyệt, hoàn tác | |
| E2 | Đo lại 20 yêu cầu sửa trên bản hybrid (≥ 30 lần đo ở M5) | |
