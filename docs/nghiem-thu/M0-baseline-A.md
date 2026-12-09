# Nghiệm thu M0 mục 2 — Baseline bản A (engine 2D v5 hiện tại)

Lộ trình: `docs/lo-trinh-studio-hybrid-2d-3d.md`, M0 mục 2 ("Dựng bản A bằng engine 2D hiện tại và ghi
baseline ảnh, thời gian thao tác, thời gian đợi, lỗi nhận ra khi xem") và M3 mục 4 (bốn yêu cầu sửa chuẩn).
Bản B (sân khấu Blender) **không** thuộc tài liệu này và chưa làm được trên máy này (Blender bị chặn quyền).

| Thành phần | Tệp |
|---|---|
| Kịch bản dựng + đo + bốn yêu cầu sửa | `crates/studio-exporter/examples/baseline_a.rs` |
| Ảnh 1080p khung 0/36/47/48/74/95 | `docs/nghiem-thu/baseline-A/A_khung_{000,036,047,048,074,095}.png` |
| Contact sheet 6 khung mốc | `docs/nghiem-thu/baseline-A/A_contact_sheet.png` |
| Sheet đoạn trao 28–62 (bước 2 khung), sheet cú cắt 38–41 | `A_sheet_trao_28-62.png`, `A_sheet_cut_38-41.png` |
| Ảnh kiểm mốc tay của `layout()` chồng lên hình (khung 36/39/40/47) + tọa độ | `A_moc_layout_khung_*.png`, `moc-layout-ban-A.json` |
| Trước/sau bốn yêu cầu sửa (trên = gốc, dưới = sau sửa) | `A_sua1_cham-tre-4-khung.png`, `A_sua2_nang-hop-5cm.png`, `A_sua3_them-goc-cao.png`, `A_sua4_doi-rieng-tay-ao.png` |
| Dự án v5 đã chuẩn hóa ID | `docs/nghiem-thu/baseline-A/baseline_a.project.json` |
| Số đo tất định (lệnh, hình học, phạm vi sửa) | `docs/nghiem-thu/baseline-A/so-do-ban-A.json` |
| Số đo thời gian (phụ thuộc máy, không commit) | `target/baseline-A/timing.json`, MP4 `target/baseline-A/baseline_a.mp4` |
| Biểu mẫu đo thời gian thao tác của người (20 yêu cầu) | `tools/baseline/bieu-mau-20-yeu-cau-ban-A.csv` |

## Cách chạy

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo run --release -p studio-exporter --example baseline_a          # đủ: ảnh, đo, 4 sửa, MP4 (~5–10 phút)
BASELINE_A_QUICK=1 cargo run --release -p studio-exporter --example baseline_a   # chỉ ảnh + hình học bản gốc
```

FFmpeg lấy như exporter (`PATH` hoặc `target/ffmpeg/`). Hai lần chạy đầy đủ liên tiếp cho mọi tệp trong
`docs/nghiem-thu/baseline-A/` (ảnh + JSON) **giống hệt từng byte** (đã so SHA-256).

Tất định cần một bước NGOÀI bộ lệnh v5: `uid()` của v5 sinh ID theo đồng hồ, mà renderer gieo ngẫu nhiên
(chớp mắt, nhịp thở, độ lệch dáng) theo ID — nên trước khi dựng hình, ví dụ đổi mọi ID sang tên ổn định
theo thứ tự (`normalize`). Mọi thay đổi nội dung vẫn đi qua `Studio::exec(Command)`.

## Cảnh dựng bằng lệnh v5

"Lan trao hộp cho Minh", 96 khung, 24 fps (nhân vật giữ hình 12 fps — `steppedFps` mặc định), 1920×1080,
phong cách `animatic_ink`, camera trung hai người (zoom 2,3, cùng khung cho cả hai cảnh).

| Khung | Hành động | Cách làm bằng v5 |
|---|---|---|
| 0–35 | Lan bưng hộp (dáng `carry`), Minh đứng chờ | `play_action carry` cho cả hai; Minh hạ hai tay bằng `set_rig_pose` (tránh `idle` vì renderer cộng độ lệch dáng ngẫu nhiên THEO CẢNH, làm giật ở cú cắt) |
| 29→36 | Minh với tay, khuỵu gối + chúi người; Lan chúi nhẹ | `set_interaction hold_hands` riêng cho từng người, bắt đầu 36 − 0,3 s (thời gian trộn cố định của renderer); bù tầm với bằng keyframe `hip`/`lean` |
| 36–47 | Hai tay cùng giữ hộp | tiếp tục `hold_hands` (điểm gặp do renderer đặt ngang hông, không chỉnh được) |
| 40 | **cú cắt** sang cảnh 2 | v5 không đổi được chủ đạo cụ trong một cảnh (`attach` cố định cả cảnh, `fly` một đoạn, không có hiện/ẩn) ⇒ cảnh 1 hộp gắn tay Lan, cảnh 2 hộp gắn tay Minh |
| 48 | Lan nhả | kết thúc `hold_hands` của Lan + keyframe tay trái về dáng buông |
| 56→ | Minh kéo hộp về | kết thúc `hold_hands` của Minh, trả dáng đứng |

Không có đạo cụ "hộp" trong kho v5: dùng `cake` (bánh có nến trên đĩa) làm "hộp bánh". Không có
`InteractKind` "đưa–nhận": dùng `hold_hands`.

### Số lệnh và tham số phải viết

| Giai đoạn | Lệnh | Tham số | Byte JSON |
|---|---:|---:|---:|
| Khởi tạo (`new_project` host, `set_project` để đổi fps 30→24, `remove` cảnh rỗng mặc định) | 3 | 7 | 878 |
| Cảnh 1 | 19 | 112 | 2 154 |
| Cảnh 2 | 24 | 132 | 2 621 |
| **Tổng** | **46** | **251** | **5 653** |

Theo loại: `set_rig_pose` 21, `spawn_character` 4, `set_character_orientation` 4, `play_action` 4,
`set_interaction` 4, `create_scene` 2, `spawn_prop` 2, `set_camera` 2, `set_project` 1, `remove` 1,
`new_project` 1. "Tham số" = số khóa trong `args` (`set_project` mang cả dự án nhưng chỉ tính 2 khóa).
Thời gian máy để thực thi 46 lệnh: 0,4–3,2 ms (hai lần chạy).

Ngoài số lệnh, còn phải **dò tay** 4 hằng số dàn dựng (khoảng cách hai người 190 px, Minh khuỵu 0,14 chiều
dài chân, Minh chúi 0,22 rad, Lan chúi 0,18 rad) để hai bàn tay gặp được nhau vì điểm gặp của
`hold_hands` là hằng số ngang hông trong renderer. Số lần dò của lượt làm trước không được ghi lại → NOT_RUN.

## Thời gian đợi (máy)

Máy: Intel Core i5-1038NG7 @ 2,0 GHz (4 nhân / 8 luồng), RAM 16 GB, macOS 26.6.2, x86_64, bản release,
8 luồng dựng. Hai lần chạy đầy đủ; các agent khác có thể đang biên dịch song song trên cùng máy nên số đo
có nhiễu (lần 1 có các khung dựng chậm bất thường 1,6–2,2 s).

| Phép đo | Lần 1 | Lần 2 |
|---|---:|---:|
| Dựng 1 khung 1080p, 1 luồng — trung vị | 394 ms | 312 ms |
| … p95 / tối đa | 1 904 / 2 159 ms | 366 / 519 ms |
| … khung đầu (nguội) | 1 588 ms | 334 ms |
| … tổng 96 khung | 62,2 s | 30,7 s |
| Dựng 96 khung 1080p song song 8 luồng | 9,8 s | 12,2 s |
| Dựng 1 khung 540p, 1 luồng — trung vị / p95 | 125 / 143 ms | 123 / 137 ms |
| Dựng 96 khung 540p song song | 4,3 s | 3,1 s |
| **Xem lại 2 giây (48 khung) ở 540p, renderer ấm, 1 luồng** | **10,1 s** | **6,9 s** |
| Xuất MP4 1080p H.264/AAC (`export_mp4`, 96 khung) | 15,4 s | 15,2 s |

Chỉ tiêu v1 "xem lại đoạn 2 giây ở 540p dưới 5 giây khi cache ấm": bản A **không đạt** (6,9–10,1 s, chưa
có cache khung; dựng song song 96 khung 540p mất 3,1–4,3 s nên 48 khung song song ước ~2 s — không đo riêng).

## Số đo hình học (từ `studio_renderer::layout`, cùng đường tính với hình vẽ)

Đơn vị px sân khấu (× 2,3 = px ảnh 1080p). H = chiều cao đứng của rig thấp hơn = Lan 330,1 px (Minh 363,9);
0,005H = 1,65 px; 0,003H = 0,99 px. Giá trị: tối đa / p95 / khung tệ nhất.

| Hạng mục | Kết quả | Ngưỡng v1 | Nhận xét |
|---|---|---|---|
| Sai vị trí nắm (khoảng cách hai tay phải) trong [36,48) | 1,112 / 1,112 / khung 38 (0,0034H) | ≤ 0,005H | đạt **theo số**, nhưng điểm nắm bị hộp che trên ảnh (xem lỗi 2) |
| Khung đầu tiên hai tay cách ≤ 0,005H | 36 | 36 | đúng |
| Chiều dài tay/chân so với khung 0 | 0,0% | ≤ 0,5% | IK hai đoạn giữ cứng chiều dài |
| Trụ trôi (bàn chân so với khung 0) — Lan | 0 | ≤ 0,005H | không tách pha gót/mũi: rig 2D chỉ có một điểm chân |
| Trụ trôi — Minh | 0,504 / 0,359 / khung 60 (0,0015H) | ≤ 0,005H | đạt |
| Hộp nhảy ở cú cắt 39→40 | 1,41 px (0,004H) | — | hộp gần như đứng yên qua cú cắt |
| Bước hộp mỗi khung | 40,3 / 16,9 / khung 60 | — | lúc Minh kéo hộp về (56–62) |
| Xuyên cặp bị cấm | NOT_RUN | ≤ 0,003H | v5 không có hình khối/cặp va chạm để đo |
| Sai mốc trên ảnh | NOT_RUN (đo số) | ≤ max(1 px, 0,003h) | không có bộ dò mốc trên ảnh; đã chồng mốc `layout()` lên ảnh để xem (lỗi 2–3) |

## Bốn yêu cầu sửa chuẩn

Mỗi yêu cầu làm trên bản sao của dự án gốc, chỉ bằng lệnh v5. "Phạm vi ngoài ý muốn" = điểm/khung đổi mà
yêu cầu không nhắm tới (so `layout()` từng khung, ngưỡng 0,05 px; so điểm ảnh ở 960×540).

| # | Yêu cầu | Làm được? | Lệnh / tham số | Thời gian máy (thực thi lệnh; dựng lại 96 khung 1080p song song) | Phạm vi ngoài ý muốn |
|---|---|---|---|---|---|
| 1 | Minh chạm trễ 4 khung (36→40) | **Làm được, có tác dụng phụ** | 7 / 42 (`set_interaction` ×1, `set_rig_pose` ×6: v5 không xóa/dời được keyframe, phải ghi đè mốc cũ bằng giá trị nội suy tính tay) | 0,08 ms; 13,5 / 10,5 s | Tay phải Lan **và hộp** lệch tới 5,9 px khung 32–39 (điểm gặp `hold_hands` là trung điểm hai người); đầu Minh lệch tới 31,9 px. Tạo **giật mới ở cú cắt 39→40**: đầu Minh 19,7 px, hai tay Minh ~10 px (cảnh 2 bắt đầu ở dáng khuỵu đủ). Khung chạm mới trùng đúng cú cắt nên "chạm" ở 40 là nhờ cảnh 2 bắt đầu đã nắm. Điểm ảnh đổi: khung 30–39, khung bao 29% ảnh. |
| 2 | Nâng hộp ~5 cm khi trao | **Một phần** | 8 / 48 (`set_rig_pose` ×8) | 0,05 ms; 11,6 / 10,2 s | Hộp lên đúng 10,32–10,36 px (yêu cầu 10,315 = H_Lan/32 ⇔ 5 cm nếu Lan cao 1,60 m) nhưng chỉ bằng cách nâng **hông cả hai người**: đầu Lan 12,8 px, tay trái Lan 11,2 px, đầu/tay trái Minh 10,3 px; **chân Lan trượt 8,4 px (0,026H — vượt ngưỡng trụ 0,005H gấp 5 lần)** khung 30–55. Điểm ảnh đổi: khung 30–63 (34 khung), khung bao 33% ảnh. |
| 3 | Thêm góc cao | **Không làm được** | 1 / 3 (`set_camera_framing high_angle`) | 0,45–0,47 ms; 11,5 / 15,6 s | v5 chỉ có camera 2D mỗi cảnh: `high_angle` = khung rộng + nhích lên + nghiêng 3°, không có phối cảnh nhìn xuống; chỉ áp được cho cả cảnh 2 (khung 40–95 đổi hết, 56 khung, khung bao 64% ảnh). Nhân vật thu nhỏ còn ~1/3 ở cú cắt 39→40; **lộ nêm đen ở mép trên** do nền không phủ khi nghiêng. Không đổi hình học. |
| 4 | Đổi riêng tay áo một người | **Không làm được** | 1 / 2 (`set_project` mang cả dự án 5 083 byte: v5 không có lệnh sửa nhân vật đã tạo) | 0,02 ms; 12,3 / 12,0 s | Không có lớp tay áo: áo + hai tay áo là một nhóm tô theo `top` ⇒ cả thân áo Minh đổi màu ở **toàn bộ 96 khung** (khung bao 6,1% ảnh). |

Thời gian thao tác của người cho bốn yêu cầu: **NOT_RUN** (xem mục cuối).

## Lỗi nhận ra khi xem ảnh

Xem bằng mô hình trên các ảnh PNG 1080p, contact sheet và ảnh kiểm mốc ở trên — **không phải người duyệt**,
và chưa xem MP4 chạy theo thời gian thực (lỗi nhịp/chuyển động chỉ suy từ sheet). Chỉ ghi điều thấy trên ảnh.

| # | Khung | Lỗi thấy | Ảnh |
|---|---|---|---|
| 1 | 0 (và đoạn Lan bưng, 0–35) | Không thấy tay Lan đỡ hộp: hộp vẽ đè lên bàn tay phải, trông như hộp lơ lửng trước bụng Lan. | `A_khung_000.png` |
| 2 | 36–47 | Điểm nắm mà `layout()` báo (hai tay phải gặp nhau ở ≈ (960, 752) px ảnh, giữa mép trước đĩa) **bị hộp vẽ đè** — trên ảnh không thấy bàn tay nào nắm hộp. Ở 36 chỉ thấy tay Minh vẽ đè lên bánh xuống mép đĩa, tay Lan biến sau bánh. Ở 47/48 hai cẳng tay thấy được **cắm vào mặt bánh giữa các cây nến** (trông như tay xuyên qua bánh/nến). Số đo nắm đạt (≤ 1,1 px) nhưng hình không đọc được là "hai người cùng cầm". | `A_khung_036.png`, `A_khung_047.png`, `A_khung_048.png`, `A_moc_layout_khung_036.png`, `…_047.png` |
| 3 | 39→40 (cú cắt) | Cánh tay phải Minh đang vẽ **trước** bánh ở 39 thì ở 40 **biến ra sau** bánh (thứ tự lớp đổi theo người được `attach`). Hộp không nhảy thấy được (1,4 px sân khấu). | `A_sheet_cut_38-41.png`, `A_moc_layout_khung_039.png`, `…_040.png` |
| 4 | ~30–62 (thấy rõ ở 34–56 trên sheet) | Khi Minh khuỵu gối, hai chân chụm/bắt chéo, ống quần bị xô lệch thành hình bình hành méo. | `A_khung_036.png`, `A_khung_047.png`, `A_sheet_trao_28-62.png` |
| 5 | 0, 36, 47, 48, 74, 95 (mọi khung đã xem) | Một mảng đen bo tròn nhô lên trên cạp quần ở hông Lan (phía Minh) — không rõ là bộ phận nào, trông như vết mực lạ. | `A_khung_074.png`, `A_khung_095.png` |
| 6 | 74, 95 | Đĩa bánh Minh cầm chồng lên vai/cánh tay Lan (vẽ đè lên người Lan — xuyên hình 2D); Minh giữ hộp ngang ngực, tay duỗi về phía Lan sau khi đã nhận. | `A_khung_074.png`, `A_khung_095.png` |
| 7 | toàn phim | Đạo cụ là bánh sinh nhật có nến, không phải hộp. | mọi ảnh |
| 8 | (sửa 3) 40–95 | Nêm đen ở mép trên ảnh; nhân vật đột ngột nhỏ còn ~1/3 ở cú cắt. | `A_sua3_them-goc-cao.png` |
| 9 | (sửa 4) 0–95 | Cả áo Minh đổi màu, không riêng tay áo. | `A_sua4_doi-rieng-tay-ao.png` |

Không thấy: tay kéo dài rõ rệt (layout báo chiều dài tay đổi 0%), chân trượt ở bản gốc (≤ 0,5 px), hộp nhảy
ở cú cắt. Ô đen ở cuối `A_sheet_*` và `A_sua*` là ô trống của công cụ contact sheet, không phải lỗi phim.

## Thời gian thao tác của người — NOT_RUN

Không đo được trong môi trường này (không có người thao tác app; mọi lệnh ở trên do script gửi). Biểu mẫu:
`tools/baseline/bieu-mau-20-yeu-cau-ban-A.csv`, cột giống hệt `examples/benchmark.csv` của starter
(`method,style,shot,change,setup_min,artist_min,edit_min,wait_min,machine_cost,retries,new_drawings,hard_errors,acting_1to5,ink_1to5,approved_seconds,notes`).
Gồm R00 (dựng cảnh — thời gian chuẩn bị, không tính vào 20) và R01–R20: 12 yêu cầu theo `benchmark.csv`
(3 loại shot `handoff`/`turn`/`walk_occlusion` × 4 sửa chuẩn) + 8 yêu cầu đề xuất trên cảnh trao hộp
(nhả trễ 2 khung, đổi tay nhận, đổi hướng nhìn, khóa chân, bỏ giật ở cú cắt, đứng xa thêm 10 cm, đổi biểu
cảnh, sửa nét cổ tay). Hai loại shot `turn` và `walk_occlusion` **chưa được dựng** ở bản A.

Cách đo đề xuất: một người dựng quen v5 làm trên app Tauri (không dùng script), bấm giờ từ lúc đọc yêu cầu
đến lúc chấp nhận kết quả; `edit_min` = thao tác, `wait_min` = chờ dựng/xem lại, `retries` = số lần làm lại,
`hard_errors` = lỗi cứng còn lại (theo bảng trên); đo ít nhất 30 lần trên cấu hình ghi rõ (chỉ tiêu v1).

## Chưa chạy / giới hạn

- Thời gian thao tác của người, duyệt mắt người, xem MP4 theo thời gian thực: **NOT_RUN**.
- Xuyên cặp và sai mốc trên ảnh dạng số: **NOT_RUN** (v5 không có dữ liệu để đo; đã có ảnh chồng mốc).
- Trụ trôi không tách pha gót/mũi (rig 2D v5 chỉ có một điểm bàn chân).
- Bản B (Blender, hai camera) và ca sai trục/sai bên/lệch một khung: ngoài phạm vi, chưa làm.
- Số đo thời gian có nhiễu do máy dùng chung; số lần dò hằng số dàn dựng của lượt dựng không được ghi.
