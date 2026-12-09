# M2 bước III — ảnh bằng chứng hình cuối (E07)

> **Tranh thử do dự án sở hữu, chưa duyệt mỹ thuật.** Mọi tranh ở đây là tranh sinh bằng mã
> (`studio_hybrid::fixture::art`), không phải tranh họa sĩ. Phần "Nhận xét" bên dưới là
> **mô hình xem** (mô hình ngôn ngữ đọc ảnh PNG), **không phải người duyệt** và không thay
> cho duyệt mỹ thuật.

## Cách tạo lại

```sh
B=target/release/studio-mcp
$B --project <thư mục> hybrid fixture --case t02 --proportion tall  --with-art
$B --project <thư mục> hybrid render  --take t02-ink_tall@1 --scene elbow-3q   # hoặc elbow-side
$B --project <thư mục> hybrid fixture --case t03 --proportion chibi --with-art
$B --project <thư mục> hybrid render  --take t03-chibi@1 --shot s02
```

Mặc định 960×540, mục đích `preview`, đủ năm lớp (`final, ink, alpha, region, depth`) và ba
bảng xem. Đầu ra ở `cache/hybrid/render/<take>/<cảnh>/<shot|all>/960x540-preview/`. Hai lần chạy
(trúng hay trượt cache) cho cùng từng byte (test `hybrid_render_cli`).

## Tệp

| Tệp | Nội dung |
|---|---|
| `t02-{tall,chibi}-{3q,side}-fNN.png` | T02 (khuỷu duỗi → gập sâu, bàn tay qua mặt), khung 0/36/40/47, máy 3/4 (phối cảnh, yaw 35°, cao 8°) và máy thứ hai `side` (trực giao, yaw 50°, cao 10°) |
| `t03-{tall,chibi}-s01-fNN.png` | T03 trao hộp, shot s01 (khung 0–39): khung 0, 36 |
| `t03-{tall,chibi}-s02-fNN.png` | T03 shot s02 (khung 40–95): khung 40, 47, 48, 95 |
| `*-sheet-25.png` | bảng xem cả shot ở 25% trên nền bàn cờ (mọi tổ hợp) |
| `t02-{tall,chibi}-3q-sheet-{light,dark}.png`, `t03-tall-s02-sheet-dark.png` | bảng xem 50% nền sáng/tối (chỉ giữ ba bảng để tổng < 15 MB; các bảng còn lại tạo lại bằng lệnh trên) |
| `t02-tall-3q-f40-{ink,alpha,region,depth}.png` | đủ lớp của một khung: nét (RGBA), alpha (xám 8 bit), mã vùng (R = id & 0xFF, G = id >> 8, chú giải ở `regions.json`), độ sâu (xám **16 bit**, milimét độ sâu camera, 0 = không có dữ liệu) |

Khung 48/95 chỉ có ở T03 (T02 dài 48 khung: 0–47).

## Kết quả phép kiểm hình cuối (bản release, đủ khung mỗi shot, sau vòng sửa review)

Số đo: `max / p95 @ khung tệ nhất`. Ngưỡng v1: mốc ≤ max(1 px, 0,003h) với **h = chiều cao rig
trên ảnh** ở độ sâu tương ứng (không phải chiều cao ảnh 540): ngưỡng đo được 1,76 px (T02 3/4),
1,80 px (T02 side), 1,47 px (T03 s01), 3,24 px (T03 s02). Nắm ≤ 0,005H (H = chiều cao đứng
của rig; trên ảnh ≈ 0,005h, tức 2,45 px ở T03 s01); phép kiểm hình cuối dùng ngưỡng chặt hơn
của tiếp xúc max(1 px, 0,003h). Mối nối hở 0,5w / tiếp tuyến 15° / nhảy bề rộng 25%; rung 0,5w;
viền alpha 0,2 luma (tự đặt); xung đột độ sâu 0,02H. Lật tam giác thấy được là **lỗi chặn**
(SPEC dòng 464), không còn là review.

| Ca | Trạng thái | Lỗi chặn | Phát hiện cần duyệt (mã, vùng) |
|---|---|---|---|
| T02 dài, 3/4 | REVIEW | — | INK_TANGENT ×4 (arm.R), MESH_COLLAPSE ×1 (arm.R `q.straight`, khung 22) |
| T02 dài, side | FAILED | MESH_FLIP (legs `lan.legs.q`, mọi khung) | MESH_COLLAPSE ×1, INK_TANGENT ×6 (arm.R), DEFORM_STRETCH (hand.R) |
| T02 chibi, 3/4 | FAILED | MESH_FLIP ×2 (arm.R, khung 20, 28), IMAGE_ANCHOR_ERROR (elbow.R 2,23 px @28) | MESH_COLLAPSE ×1, INK_TANGENT ×9, DEFORM_STRETCH ×2 |
| T02 chibi, side | FAILED | BEND_SIDE_MISMATCH (27–33), MESH_FLIP ×2, IMAGE_ANCHOR_ERROR (2,28 px @32) | JOINT_SEAM ×2, INK_TANGENT ×7, DEFORM_STRETCH ×3, MESH_COLLAPSE ×2 |
| T03 dài, s01 | REVIEW | — | INK_TANGENT ×3, MESH_COLLAPSE ×1 (minh arm.L @30) |
| T03 dài, s02 | REVIEW | — | INK_TANGENT ×3 |
| T03 chibi, s01 | REVIEW | — | INK_TANGENT ×1 (16,6°) |
| T03 chibi, s02 | VALIDATED | — | — |

IMAGE_ANCHOR nay đo mốc trên **lưới đã biến dạng** (nội suy trọng tâm trên tam giác đã đặt — nơi
điểm ảnh thật nằm) và lấy max với vị trí giải tích; trước vòng sửa nó luôn ≈ 1e‑13 theo cách dựng
(phát hiện của review). Số đo `landmark.imagePx`: T02 dài 3/4 0,579 / 0,157 @22; T02 dài side
0,796 @28; T02 chibi 3/4 **2,231** @28 (FAILED); T02 chibi side **2,275** @32 (FAILED); T03 dài
0,380 (s01) / 0,949 (s02); T03 chibi 0,485 / 1,067. Điểm nắm T03 `grip.imagePx` ≈ 4·10⁻¹³ px
(mốc nắm là đầu khung xương cổ tay, các tam giác quanh nó cứng theo bàn tay). Độ nhạy được chứng
minh bằng ca dời **đỉnh lưới** (test `review_m2_vertex_offset_corrective_is_caught_on_the_mesh`)
và ca dời mốc (`grip-corrective`). INK_STABILITY nay đo cả dải khớp bằng affine cục bộ ±3 mẫu:
`ink.boilW` T02 dài 0,015w, chibi 0,10w, T03 ≤ 0,055w (ngưỡng 0,5w); rung giả ±1,5 px bị bắt
(test `boil_measures_joint_band_samples_with_local_affine`). Nét mảnh ở 25% nay ghi dưới dạng
thiếu hụt `sheet.inkDeficitPx25 = 0,5 − w25` (T02 dài: 0,139 px, tức nét mảnh nhất 0,361 px;
con số "0,61 px" của bản trước là SAI — max của số đo cận dưới trỏ vào khung tốt nhất).

Giải thích các phát hiện trên ca đúng (không che đi):

- **INK_TANGENT ở khuỷu tranh `straight`**: nếp trong khuỷu là mối Smooth của tranh duỗi; khi
  tranh duỗi còn được dùng ở góc gập màn hình lớn nét gãy tới 168°. Cần tranh trung gian (gập
  vừa) — giới hạn của bộ tranh thử.
- **MESH_COLLAPSE / MESH_FLIP ở mặt trong khuỷu**: LBS 2D ép mặt trong khi gập sâu. Bộ tranh thử
  có mọi hình bù `approved: false`; chúng chỉ được áp ở bản xem thử (ghi chú
  CORRECTIVE_NOT_APPROVED) và bản xuất KHÔNG áp. Vì vậy **chưa đo được "lỗi còn lại sau hình bù
  đã duyệt"** — câu cũ "đã đo được, đủ lý do đưa ARAP" bị rút lại; ARAP chưa có cơ sở.
- **MESH_FLIP chân ở máy side**: 35 tam giác của tranh `lan.legs.q` lật (sát mép đáy khung) khi
  máy yaw 50° dùng tranh chân `q`; nay là lỗi chặn.
- **BEND_SIDE_MISMATCH T02 chibi side**: tranh `q.bent` gập sai phía khi nhìn từ máy thứ hai.
  **T02 chưa đạt trên hai máy ở cả hai tỷ lệ** (tall side: MESH_FLIP chân; chibi: lệch mốc khuỷu,
  lật lưới, sai phía gập).

## Nhận xét (mô hình xem, không phải người duyệt)

- `t02-tall-3q-f40.png`, `t02-tall-side-f36.png`: nhận ra một người đứng, tay phải gập sâu,
  bàn tay mở đưa lên trước mặt; tay vẽ đè lên thân và cằm đúng thứ tự; không thấy lỗ alpha hay
  đường nối ở khuỷu. Chân bị khung hình cắt ở đáy (bố cục máy, không phải lỗi dựng).
- `t02-chibi-3q-sheet-dark.png`: chuỗi 48 khung đọc được động tác duỗi → nâng → đưa tay qua cằm,
  liên tục, không nhảy hình giữa các khung; trên nền tối không thấy viền sáng.
- `t03-chibi-s02-f48.png`: hai người cầm chung một hộp, mỗi tay một bên, ngón ở trước hộp; đọc
  được việc trao hộp. Mép ống tay áo xanh gần cổ tay có răng cưa nhẹ ở nét viền (biến dạng gập
  cổ tay) — chưa có phép kiểm nào gắn cờ chỗ này.
- Chưa có người nào xem các ảnh này; "nhận ra người/tư thế/chuyển chủ hộp khi tắt tiếng" ở điều
  kiện qua mốc M2 vẫn cần người xem thật — **NOT_RUN**.

## Thời gian dựng (2 s video, 48 khung, 960×540)

Máy: Intel Core i5-1038NG7 2,0 GHz, 8 luồng, macOS; `target/release/studio-mcp` sau vòng sửa
review (`hybrid-final@2`); T02 cảnh `elbow-3q`, 48 khung, đủ năm lớp + ba bảng xem; mỗi tỷ lệ
3 dự án mới, mỗi dự án 1 lần lạnh + 2 lần ấm (`--timing`, đồng hồ trong tiến trình):

| Tỷ lệ | Lần | Tổng (ms) | Giải + chiếu + chọn + biến dạng (ms) | Dựng pixel (ms) |
|---|---|---|---|---|
| dài | lạnh ×3 | 3763 / 3664 / 3762 | 184 / 177 / 181 | 2648 / 2569 / 2652 |
| dài | ấm ×6 (trúng 48/48) | 1181–1258 | 173–179 | 69–72 |
| chibi | lạnh ×3 | 3832 / 3835 / 3783 | 161 / 153 / 156 | 2595 / 2760 / 2693 |
| chibi | ấm ×6 (trúng 48/48) | 1158–1314 | 145–154 | 66–73 |

Phần còn lại của tổng là ghi 240 ảnh + 3 bảng xem + JSON. Cache khung nay kiểm SHA-256 từng tệp
(`digests.json`) trước khi dùng. Hai lần dựng `--no-cache` ra 243 PNG trùng từng byte.
