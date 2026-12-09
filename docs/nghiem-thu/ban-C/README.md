# Bản C (toon 3D) — chạy thử đầu tiên, 2026-12-09

Đối chứng chi phí theo lộ trình M3.4 ("So A phẳng, B hybrid và C toon 3D trên cùng cảnh trao hộp").
Đây là **lần chạy thử** quy trình, chưa phải phép so A/B/C (việc đó thuộc M3).

**Cách tạo lại:** `tools/blender/toon_c.sh <blender> target/blender/t03-tall/stage.blend <thư mục ra>`.
- Sân khấu `stage.blend` do `tools/blender/build_stage.py` dựng từ tệp mốc T03 người cao, gồm 6 khung
  khóa 0/36/47/48/74/95; các khung giữa là nội suy của Blender.
- `toon_c_prep.py` làm dày hình que thành hình nộm (chỉ đổi bán kính, không đổi vị trí khớp), gán
  vật liệu theo vai và đặt Cycles.
- Tô toon 2 dải sáng/tối, rim 0,3 bằng `toon_setup.py` của plugin `blender-agent-skills` (skill
  `blender-stylized-npr`).
- Render Cycles CPU 16 mẫu, 960×540, khoảng 1 s mỗi khung trên máy phát triển.

**Phiên bản:**
- Quy trình nhắm Blender **5.2+**: viền bằng Line Art qua `toon_setup.py --line-art`.
- Máy phát triển chỉ có Blender **4.2.23 LTS**, nên lần chạy này dùng nhánh tương thích: viền bằng
  Freestyle 2 px.
- Chạy trên Blender 5.2+: **NOT_RUN**.

**Kiểm `blender-asset-qa` (`qa_check.py`, profile `game`):** không đạt theo profile game. Từng mục:
- `unapplied scale`: cố ý, vì độ dài xương chạy bằng scale có khóa theo dữ liệu giải.
- `no UV map`: màu phẳng nên không cần UV.
- `floating part in box`: hộp đang được hai tay cầm.
- N-gon và `lowest point z=-0.01`: đáy trụ và mặt sàn dày 1 cm.

Không mục nào là lỗi của dữ liệu giải. Đây là sân khấu đối chứng, không phải tài sản giao cho engine.

**Giới hạn đã thấy:**
- Dữ liệu là lời giải T03 **trước** khi sửa lỗi cổ tay gãy ~105° mà người dùng phát hiện; workflow
  hoàn thiện cổng M2 đang sửa lỗi này. Ở bản C, đoạn cổ tay→điểm nắm cũng mang góc đó.
- Hình nộm trụ/cầu chưa có bàn tay, ngón, mặt.

Ảnh do mô hình xem sơ bộ, chưa có người duyệt:

| Ảnh | Camera, khung |
|---|---|
| `C-s01-f00.png`, `C-s01-f36.png` | s01 (trung cảnh trực giao), khung 0, 36 |
| `C-s02-f47.png` | s02 (cận tay), khung 47: hai tay cùng giữ hộp |
| `C-q34-f40.png`, `C-q34-f47.png` | q34 (3/4 phối cảnh), khung 40, 47 |
