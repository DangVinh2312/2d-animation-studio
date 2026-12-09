# Nghiệm thu M0 mục 2 / cổng M1 — Đối chiếu phép chiếu với Blender

Lộ trình: `docs/lo-trinh-studio-hybrid-2d-3d.md`, M0 mục 2 (sân khấu Blender tối giản, hai camera,
pose ở 0/36/47/48/74/95, ca sai trục, sai bên, lệch một khung) và điều kiện qua mốc M1 ("đối chiếu
phép chiếu Blender trong 1 px ở 1080p").

## Trạng thái

| Phép kiểm | Trạng thái | Kết quả |
|---|---|---|
| Rust ↔ tham chiếu Python độc lập (mô hình camera Blender), T03 tall | **ĐẠT** | tối đa 4,55·10⁻¹³ px, p95 3,98·10⁻¹³ px, 1098 mốc×góc nhìn (tạo lại 2026-12-09, xem dưới) |
| Rust ↔ tham chiếu Python độc lập, T03 chibi | **ĐẠT** | tối đa 1,16·10⁻¹² px, p95 9,37·10⁻¹³ px, 1098 mốc×góc nhìn |
| Ca sai (đổi Y/Z, lật X, lệch một khung, sai thứ tự quaternion) bị bắt | **ĐẠT** | xem bảng dưới |
| **Blender thật** T03 tall (`build_stage.py` + `compare.py`) | **ĐẠT** | Blender 4.2.23 LTS: tối đa 1,079·10⁻³ px, p95 0,997·10⁻³ px, 1098 mốc×góc nhìn, 0 trượt; tệ nhất `minh/bone/elbow.R` khung 0 `s02.camera` |
| **Blender thật** T03 chibi | **ĐẠT** | tối đa 1,434·10⁻³ px, p95 1,372·10⁻³ px, 1098 mốc×góc nhìn, 0 trượt; tệ nhất `box/socket/left` khung 36 `s02.camera` |
| Ca cài lỗi qua Blender thật (đổi Y/Z, lật X, thứ tự quaternion, lệch một khung) | **ĐẠT** (cả 4 bị bắt) | xem mục "Lần chạy Blender thật" |
| Duyệt ảnh render của Blender bằng mắt người | **NOT_RUN** | ảnh đã có; mô hình đã xem sơ bộ 2 ảnh, chưa có người duyệt |

**Blender thật: ĐẠT ngày 2026-12-09** (Blender 4.2.23 LTS do người dùng cài tại
`/Applications/Blender.app`, build date 2026-07-21; 16 ký tự đầu SHA-256 của binary
`Contents/MacOS/Blender`: `9518414e80cd2500`). Đối chiếu checksum bộ cài với danh sách chính thức của
blender.org: NOT_RUN (người dùng tự cài). Sai lệch ~10⁻³ px đến từ độ chính xác float32 của Blender.

## Thành phần

| Tệp | Vai trò |
|---|---|
| `tools/blender/build_stage.py` | Dựng sân khấu trong Blender 4.2 LTS từ tệp mốc, render ảnh màu phẳng 1920×1080, ghi `blender_landmarks.json` bằng `world_to_camera_view`. |
| `tools/blender/reference_projection.py` | Tham chiếu độc lập, Python thuần: hiện thực lại camera Blender (sensor fit AUTO/HORIZONTAL/VERTICAL, lens mm, sensor width, shift, ortho_scale, pixel aspect 1) theo tài liệu Blender, không dựa vào mã Rust. Chỉ đọc phần camera và mốc thế giới. |
| `tools/blender/compare.py` | Python thuần: so `blender_landmarks.json` (hoặc tệp tham chiếu) với tệp mốc của Rust, báo tối đa/p95/khung tệ nhất, trượt nếu > 1 px. |
| `crates/studio-hybrid/fixtures/projection/` | Đầu vào (`*.landmarks.json` của Rust) và đầu ra tham chiếu (`*.reference.json`) cho T03 tall và chibi. |
| `crates/studio-mcp/tests/blender_reference.rs` | Test Rust: dựng lại fixture, so với tham chiếu, cài lỗi. |

## Cách chạy với Blender thật

Cần Blender 4.2 LTS (`blender` trong PATH hoặc đường dẫn đầy đủ, ví dụ
`/Applications/Blender.app/Contents/MacOS/Blender`).

```sh
# 1. Tệp mốc: dùng fixture có sẵn (ba camera), hoặc xuất từ một dự án bằng CLI
#    (chỉ camera của cảnh):
#    studio-mcp --project <dir>.studio hybrid fixture --case t03 --proportion tall
#    studio-mcp --project <dir>.studio hybrid export-landmarks --take t03-ink_tall@1 \
#        --size 1920x1080 --out cache/hybrid/lm-tall.json   (--out phải nằm dưới cache/hybrid/)
LM=crates/studio-hybrid/fixtures/projection/t03-tall.landmarks.json
OUT=target/blender/t03-tall

# 2. Dựng sân khấu, render, ghi pixel của Blender
# --python-exit-code 1: không có cờ này Blender trả 0 cả khi script lỗi.
blender -b --factory-startup --python-exit-code 1 -P tools/blender/build_stage.py -- "$LM" "$OUT"

# 3. So với Rust (mã thoát 0 đạt, 1 trượt, 2 lỗi đầu vào)
python3 -I tools/blender/compare.py "$LM" "$OUT/blender_landmarks.json" --report "$OUT/compare.json"
```

Lặp lại với `t03-chibi.landmarks.json`. Kết quả cần ghi lại vào bảng trạng thái ở trên: phiên bản
Blender (`blenderVersion` trong `blender_landmarks.json`), `maxPx`, `p95Px`, `worst`, và tên người
đã xem ảnh trong `$OUT/render/`.

Đầu ra của `build_stage.py`:

- `stage.blend`: sàn, hộp (dựng từ 8 góc), hai hình người bằng khối đơn giản (cầu ở khớp, trụ nối
  khớp, khối nhỏ ở socket), một Empty `LM:<mốc>` cho mỗi mốc, ba camera; mọi thứ được khóa hình ở
  các khung của tệp mốc.
- `render/<camera>/frame-NNNN.png`: Workbench, ánh sáng Flat, màu theo đối tượng, không khử răng
  cưa, view transform Standard.
- `blender_landmarks.json` (lược đồ `studio-hybrid/camera-landmarks@1`): pixel tính bằng
  `bpy_extras.object_utils.world_to_camera_view` trên `matrix_world` của các Empty, đổi
  `u = x·W`, `v = (1 − y)·H`; tham số camera được ĐỌC LẠI từ dữ liệu Blender; `warnings` ghi mọi
  chỗ tham số trong tệp mốc lệch với giá trị suy từ nội tham.

Bàn: take T03 không có đạo cụ bàn (hộp nằm trên tay từ khung 0, mặt đỡ duy nhất là sàn `floor`),
nên sân khấu T03 không có bàn. `build_stage.py` dựng mọi đạo cụ có 8 góc trong tệp mốc, nên bàn sẽ
xuất hiện khi take có đạo cụ bàn. Sàn được dựng ở z = 0 theo quy ước sàn XY (tệp mốc không mang mặt
đỡ).

### Quy đổi hệ trục

| | Studio | Blender | Quy đổi |
|---|---|---|---|
| Thế giới | tay phải, mét, Z lên, nhân vật nghỉ nhìn +Y | tay phải, Z lên, mét | dùng nguyên `(x, y, z)` |
| Camera cục bộ | nhìn −Z, +Y lên ảnh, +X phải ảnh | như nhau | không nhân thêm phép xoay |
| Quaternion | `[x, y, z, w]` | `rotation_quaternion = (w, x, y, z)` | đổi thứ tự rõ ràng |
| Pixel | gốc trên-trái, Y xuống, liên tục | `world_to_camera_view`: gốc dưới-trái, chuẩn hóa | `u = x·W`, `v = (1 − y)·H` |
| Trực giao | `height` (m theo chiều cao ảnh) | `ortho_scale`, `sensor_fit = 'AUTO'` | `ortho_scale = height·max(W, H)/H` |
| Phối cảnh | `fx, fy, cx, cy` (px) | `lens`, `sensor_width = 36`, `sensor_fit = 'HORIZONTAL'`, `shift_x/y` | `lens = fx·36/W`, `shift_x = (W/2 − cx)/W`, `shift_y = (cy − H/2)/W`, cần `fx = fy` |

## Ba camera của fixture

- `s01.camera`, `s02.camera`: camera của cảnh T03 (trực giao, nhìn ngang theo +Y từ y = −5).
- `q34.camera`: camera sân khấu chỉ có trong test, phối cảnh ba phần tư nhìn hơi từ trên: mắt
  (3,0; −4,0; 2,2) m nhìn về (0; 0,1; 0,8) m, `fx = fy = 2000 px`, tâm quang ở giữa ảnh
  (`lens = 37,5 mm`, shift 0).

## Ca sai (test `axis_swap_mirror_off_by_one_and_quaternion_order_faults_exceed_one_pixel`)

Mỗi ca chiếu lại mốc thế giới bằng Rust sau khi cài lỗi, rồi so với tệp tham chiếu. Ngưỡng 1 px.

| Ca cài lỗi | tall: tối đa / mốc trượt | chibi: tối đa / mốc trượt | Bắt được |
|---|---|---|---|
| Sai trục: đổi Y và Z của thế giới | 1780 px / 1062 trên 1062 | 1367 px / 1062 trên 1062 | mọi khung × camera |
| Sai bên: lật X | 1643 px / 1054 trên 1062 | 1416 px / 1054 trên 1062 | mọi khung × camera |
| Quaternion đọc sai thứ tự (xyzw như wxyz) | 4,7·10⁴ px; 543 mốc ra sau camera | 2,9·10⁴ px; 684 mốc ra sau camera | có |
| Lệch một khung (pose f + 1 gắn nhãn f; khung 95 dùng 94) | 8,59 px / 30 mốc | 5,00 px / 23 mốc | khung 47 và 48 |

Lệch một khung chỉ thấy được khi pose thật sự đổi giữa hai khung. Ở khung 0, 36, 74, 95 lời giải
T03 đứng yên (pose f ± 1 trùng pose f tới 10⁻⁹ m) nên lệch một khung **không quan sát được trên
ảnh** ở đó; test kiểm điều này một cách tường minh thay vì bỏ qua. Ở khung 47 (pose 48): tall
3,03 px, chibi 1,75 px; khung 48 (pose 49): tall 8,59 px, chibi 5,00 px — đều vượt 1 px.

## Lỗi đã sửa: shift của camera phối cảnh ảnh dọc

Bản đầu của `crates/studio-hybrid/src/projection/landmarks.rs` ghi `shiftX = (W/2 − cx)/max(W, H)`
và `shiftY = (cy − H/2)/max(W, H)` cùng `sensor_fit = 'HORIZONTAL'`. Với fit HORIZONTAL, Blender tính
shift theo bề ngang W, nên ảnh dọc có tâm quang lệch giữa sẽ lệch `(W/2 − cx)(1 − W/H)` px mỗi trục
(1080×1920, `cx = 600`, `cy = 900`: 37,1 px). Đã sửa thành chia cho W. Test hồi quy (không còn
`#[ignore]`): `portrait_perspective_shift_follows_the_blender_horizontal_fit`. Fixture hiện có là
1920×1080 tâm giữa (shift 0) nên không phải tạo lại.

## Đã chạy và chưa chạy

Đã chạy (macOS x86_64, Python 3.12 với `-I`):

- `reference_projection.py` trên hai tệp mốc của fixture; chạy hai lần cho cùng byte.
- `compare.py` của tham chiếu với fixture và với đầu ra thật của CLI `hybrid export-landmarks
  --size 1920x1080` (hai camera của cảnh, 708 mốc×góc nhìn mỗi ca): tối đa 4,55·10⁻¹³ px (tall),
  1,16·10⁻¹² px (chibi). Một tệp tham chiếu bị lật X được `compare.py` báo TRƯỢT (mã thoát 1).
- `cargo test -p studio-mcp --test blender_reference`: 2 test đạt, 1 test lỗi đã biết đang bỏ qua.
- Chạy thử luồng `build_stage.py` với `bpy`/`mathutils` GIẢ LẬP (stub tự viết trong thư mục tạm,
  `world_to_camera_view` và `Camera.view_frame` chép lại theo mã Blender): script chạy hết, ghi
  `blender_landmarks.json`, `compare.py` ĐẠT. Đây **không** phải chạy Blender; nó chỉ cho thấy luồng
  điều khiển của script không có lỗi cú pháp/logic hiển nhiên. Stub dùng số thực 64 bit; Blender
  dùng 32 bit cho `matrix_world`, sai số dự kiến cỡ 10⁻⁴ px.

NOT_RUN:

- Blender thật (dựng sân khấu, render, `world_to_camera_view` thật, `compare.py` trên kết quả
  Blender).
- Duyệt ảnh render bằng mắt người.
- `cargo fmt`, `cargo clippy` (chưa cài).

## Tạo lại fixture — 2026-12-09 (sửa cổ tay T03)

**Lý do:** dữ liệu nắm cũ của T03 ép bàn tay chĩa thẳng xuống (−Z thế giới) nên cổ tay gập 95–116°
(vượt biên độ giải phẫu). Sửa: rig có giới hạn cổ tay (`JointLimit::Swing`) và cẳng tay
(`JointLimit::Twist`), bộ giải `studio-hybrid/solve@3` dồn xoắn vào cẳng tay và báo
`IK_ORIENTATION_LIMIT` thay vì bẻ cổ tay; T03 đặt lòng tay áp mặt trước hộp (socket mới
`front.left`/`front.right`, ngón theo hướng cẳng tay, ngón cái lên), hai bàn tay lệch độ cao
±nửa bề rộng bàn tay ở tỷ lệ cao (chibi không lệch), tâm hộp dời `(0; hw + 0,01; hand·z̄)`. Lịch nắm
[36, 48), cú cắt và mọi ngưỡng M1 giữ nguyên. Vì vị trí khớp và socket đổi (thêm 2 socket hộp:
1062 → 1098 mốc×góc nhìn), `t03-{tall,chibi}.{landmarks,reference}.json` được tạo lại theo README và
chạy lại `tools/blender/check_projection.sh` với Blender thật:

| Ca | compare.py | maxPx | p95Px | Mốc trượt / tổng | Tệ nhất |
|---|---|---:|---:|---:|---|
| T03 tall ↔ tham chiếu Python | **ĐẠT** | 4,55·10⁻¹³ | 3,98·10⁻¹³ | 0 / 1098 | `lan/bone/ankle.R` khung 0 `s01` |
| T03 chibi ↔ tham chiếu Python | **ĐẠT** | 1,16·10⁻¹² | 9,37·10⁻¹³ | 0 / 1098 | `minh/bone/hips` khung 0 `s02` |
| T03 tall ↔ Blender 4.2.23 | **ĐẠT** | 0,00108 | 0,00100 | 0 / 1098 | `minh/bone/elbow.R` khung 0 `s02` |
| T03 chibi ↔ Blender 4.2.23 | **ĐẠT** | 0,00143 | 0,00137 | 0 / 1098 | `box/socket/left` khung 36 `s02` |
| Lỗi cài: đổi Y↔Z | **TRƯỢT** — đúng | 1780 | 1570 | 1098 / 1098 | `minh/bone/shoulder.L` khung 0 `s02` |
| Lỗi cài: lật X | **TRƯỢT** — đúng | 1643 | 1504 | 1090 / 1098 | `lan/bone/elbow.R` khung 74 `s02` |
| Lỗi cài: quaternion wxyz | **TRƯỢT** — đúng | 47311 | 15427 | 1098 / 1098 | `minh/socket/heel.L` khung 0 `q34` |
| Lỗi cài: lệch một khung | **TRƯỢT** — đúng | 3,11 | 0,18 | 6 / 1098 | `lan/bone/elbow.R` khung 47 `s02` |

Kết luận `check_projection.sh`: "test result: ok. đối chiếu Blender đạt, 4/4 ca cài lỗi bị bắt". Các tệp
`docs/nghiem-thu/M1-blender/t03-*-compare.json`, `fault-*-compare.json` và 6 ảnh render đã thay bằng
lần chạy này. Mô hình đã xem `t03-tall-s01.camera-frame-0047.png`: bàn tay nối tiếp cẳng tay, hai tay
lệch độ cao trên mặt trước hộp (mô hình xem, chưa có người duyệt). Bảng "Lần chạy Blender thật" bên
dưới là số của lần chạy đầu (dữ liệu nắm cũ, 1062 mốc×góc nhìn), giữ lại làm lịch sử. T01 không đổi
(không có giới hạn nào bị vượt, cổ tay 0°), không tạo lại.

## Lần chạy Blender thật — 2026-12-09 (dữ liệu nắm cũ)

Máy: macOS 26.6.2 x86_64. Lệnh đúng như mục "Cách chạy" (với `B=/Applications/Blender.app/Contents/MacOS/Blender`),
đầu ra ở `target/blender/t03-{tall,chibi}/` (ảnh 18 khung × mỗi tỷ lệ, `stage.blend`,
`blender_landmarks.json`, `compare.json`). Thời gian: tall 20,9 s (lần đầu), chibi 8,0 s.

| Ca | Blender | compare.py | maxPx | p95Px | Mốc trượt / tổng |
|---|---|---|---:|---:|---:|
| T03 tall | thoát 0 | **ĐẠT** (0) | 0,00108 | 0,00100 | 0 / 1062 |
| T03 chibi | thoát 0 | **ĐẠT** (0) | 0,00140 | 0,00137 | 0 / 1062 |

**Ca cài lỗi đi qua Blender thật** (`python3 -I tools/blender/make_fault_cases.py <tall.landmarks.json> <dir>`, mỗi
tệp chạy `build_stage.py` rồi `compare.py` với tệp mốc Rust GỐC):

| Lỗi cài | compare.py | maxPx | Mốc trượt / tổng | Tệ nhất |
|---|---|---:|---:|---|
| Đổi Y↔Z mốc thế giới | **TRƯỢT** (1) — đúng | 1780 | 1062 / 1062 | `minh/bone/shoulder.L` khung 0 `s02` |
| Lật trái/phải (X → −X) | **TRƯỢT** (1) — đúng | 1643 | 1054 / 1062 | `lan/bone/elbow.R` khung 74 `s02` |
| Quaternion camera đọc nhầm wxyz | **TRƯỢT** (1) — đúng | 47311 | 1062 / 1062 | `minh/socket/heel.L` khung 0 `q34` |
| Lệch một khung (47 mang thế giới 48) | **TRƯỢT** (1) — đúng | 3,03 | 6 / 1062 | `lan/bone/elbow.R` khung 47 `s02` |

Bằng chứng lưu trong repo: `docs/nghiem-thu/M1-blender/` (6 ảnh render 1080p, `t03-*-compare.json`,
`fault-*-compare.json`). Mô hình đã xem `t03-tall-s01.camera-frame-0047.png` (hai tay cùng nắm hộp ở hai
socket) và `t03-chibi-q34.camera-frame-0036.png` (Minh vừa với tới hộp, chân trên sàn) — đây là "mô hình
xem", không phải người duyệt.

**T01 (đi/dừng/lùi, camera trực giao có lia) — Blender thật.** Dự án sinh bằng
`studio-mcp --project target/blender/t01/<tỷ lệ>.studio hybrid fixture --case t01 --proportion <tall|chibi>`, mốc xuất bằng
`hybrid export-landmarks --take t01-<ink_tall|chibi>@1 --scene walk --frames 0,12,24,48,62,80,100,123 --size 1920x1080 --out cache/hybrid/lm.json`.

| Ca | compare.py | maxPx | p95Px | Mốc trượt / tổng |
|---|---|---:|---:|---:|
| T01 tall | **ĐẠT** | 8,95·10⁻⁵ | 8,02·10⁻⁵ | 0 / 192 |
| T01 chibi | **ĐẠT** | 8,02·10⁻⁵ | 7,52·10⁻⁵ | 0 / 192 |

Báo cáo: `docs/nghiem-thu/M1-blender/t01-*-compare.json`.
