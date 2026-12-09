# Tài sản bên thứ ba: Kenney (kenney.nl)

- **Giấy phép:** CC0 1.0 (public domain) — https://creativecommons.org/publicdomain/zero/1.0/.
  Trang hỗ trợ (https://kenney.nl/support): "all game assets on the asset pages are public domain
  licensed (CC0). You're free to use them, even in commercial projects… Attribution is not required."
  Mỗi gói có `License.txt`/`license.txt` gốc đi kèm trong thư mục. Ghi công "Kenney (www.kenney.nl)"
  là tự nguyện; dự án vẫn ghi trong phần ghi công của gói hậu kỳ (M5). Không dùng logo Kenney riêng.
- **Quyền theo mục đích của dự án** (transform / publish / shareSource / externalService / train):
  CC0 cho phép cả năm; khi nhập vào kho hybrid đặt `rightsHolder = "Kenney (CC0)"`,
  `license = "CC0-1.0"`. Trạng thái duyệt mỹ thuật vẫn là nháp tới khi người duyệt.
- **Ngày tải:** 2026-12-09, qua nút tải công khai của trang gói (`/download-link/<id>` → link ký).

| Gói | Trang | SHA-256 tệp zip gốc | Đã chép vào repo | Dùng cho |
|---|---|---|---|---|
| Toon Characters (1.0, 2019) | https://kenney.nl/assets/toon-characters | `d4c0eb31f9d9af074315af251a53e8c74925dec84fbd53703c91c9ed4a4cace9` | `toon-characters/{male-person,female-person}/` (PNG bộ phận trước/sau: đầu, thân, tay, bàn tay, chân, chân gập; 45 tư thế; SVG; tilesheet), `Preview.png` | Mẫu **chibi** thứ hai đối chiếu nét mực (lộ trình M4.1), T09; có bộ phận trước/sau cho thử miền góc |
| Modular Characters | https://kenney.nl/assets/modular-characters | `ff08976d4b93c10cca1e2d67a99588fa82e63737676be543d6f5929606c13b93` | `modular-characters/` (PNG bộ phận da/áo/quần/giày/tóc/mặt nhiều màu, SVG theo nhóm) | Nguồn bộ phận nhìn trước tỷ lệ thường; tham khảo tách lớp tay áo/bàn tay |
| Impact Sounds (1.0, 2019) | https://kenney.nl/assets/impact-sounds | `029d734af1582474edf3a694d1b0cebc97c1c152f2f39fa34d4c2bafc5de77f8` | `impact-sounds/Audio/` chỉ chọn `footstep_*` (gỗ, thảm, bê tông, cỏ, tuyết), `impactSoft_*`, `impactWood_*`, `impactPlank_*`, `impactGeneric_*` (OGG) | Cue M5: bước chân, chạm hộp (soft), đặt sách lên bàn (wood/plank). Chuyển WAV 48 kHz bằng FFmpeg khi dùng |
| Shape Characters | https://kenney.nl/assets/shape-characters | `6d56877922af39e0ac9153c057c9cff1654973567514a32ae86454e37a2dfb93` | không chép | Nhân vật hình khối, không hợp phim thử |

Giới hạn đã biết (không che đi):

- Toon Characters: tay là **một mảnh** (không có khuỷu, không tay áo vai→cổ tay), bộ phận PNG rất nhỏ
  (tay 21×30 px, đầu 53×48 px); phải dựng từ SVG để đủ nét ở 1080p. Chỉ có nhìn trước, sau và một
  tư thế nghiêng toàn thân; không có 3/4. Không có nét viền mực (phong cách phẳng có đổ bóng).
- Modular Characters: chỉ nhìn trước; tay chia đoạn nhưng không có tranh gập/hình bù.
- Không gói nào có hộp các-tông, sách hay bàn dạng 2D phù hợp; đạo cụ vẫn dùng tranh của dự án.
- Phông chữ Kenney không được dùng (chưa xác nhận hỗ trợ dấu tiếng Việt).
