# Nghiệm thu M2 — Kết quả sau vòng sửa review

Ngày: 2026-12-09. Nhánh `hybrid-roadmap` (chưa commit). Máy: macOS, Intel Core i5-1038NG7, 8 luồng.

> **Tranh thử do dự án sở hữu, chưa duyệt mỹ thuật.** Mọi tranh dùng trong M2 sinh bằng mã
> (`studio_hybrid::fixture::art`). Không có họa sĩ, không có người xem nào tham gia. Ở mọi chỗ ghi
> "mô hình xem", đó là mô hình ngôn ngữ đọc PNG, **không** phải người duyệt.
> Badge VALIDATED chỉ được tính cho phép kiểm đã chạy trên dữ liệu có đối tượng; phép kiểm rỗng
> ghi NOT_RUN kèm lý do.

## 1. Bảng cổng M2

Điều kiện qua mốc (lộ trình, mục M2): *T02 và T03 đạt trên hình cuối từ hai máy. Nhận ra người,
tư thế và việc chuyển chủ hộp khi tắt tiếng. Có ca nét hở chủ ý được chấp nhận, ca khớp lộ bị bắt
và phiếu yêu cầu tranh cho góc ngoài miền.*

| Mục | Điều kiện | Trạng thái | Bằng chứng |
|---|---|---|---|
| Cổng | T02 đạt trên hình cuối, hai máy × hai tỷ lệ | **FAIL** | Đã chạy cả 4 tổ hợp, bản release, 960×540, 48 khung. dài 3/4: REVIEW. dài side: FAILED (MESH_FLIP chặn ở chân `lan.legs.q`). chibi 3/4: FAILED (MESH_FLIP @20, 28; IMAGE_ANCHOR_ERROR elbow.R 2,23 px @28). chibi side: FAILED (BEND_SIDE_MISMATCH 27–33, MESH_FLIP, IMAGE_ANCHOR_ERROR 2,28 px @32). Mục 2. |
| Cổng | T03 đạt trên hình cuối, hai máy × hai tỷ lệ | **FAIL (chưa chứng minh)** | 0 lỗi chặn ở 4/4 tổ hợp shot × tỷ lệ: dài s01/s02 REVIEW, chibi s01 REVIEW, chibi s02 VALIDATED. Các mục REVIEW chưa ai duyệt. s01 và s02 cùng hướng nhìn trực giao. Biến thể `--variant q-camera` cho s02 xoay 30° và nâng 15° (test `q_camera_gives_the_second_shot_a_different_view_direction`), nhưng chưa dựng hình cuối cho tổ hợp đó. Hai diễn viên đối mặt nhau nên một máy không thấy cả hai ở 3/4 trước. |
| Cổng | Nhận ra người, tư thế, chuyển chủ hộp khi tắt tiếng | **NOT_RUN** | Chưa có người xem. Quy trình điền ở mục 5. |
| Cổng | Nét hở chủ ý được chấp nhận | **PASS** | `declared_open_stroke_is_accepted_as_note`: INK_OPEN_ALLOWED là ghi chú, `ink.openGapW` khoảng 2w. Mới: độ nới khe so với hình nghỉ `ink.openGrowthW` có cận trên `gapW`; siết ngưỡng thì ra INK_OPEN_TOO_WIDE. Nét hở không khai báo → OPEN_END_UNDECLARED (`review_m2_static_faults_are_caught`). |
| Cổng | Khớp lộ bị bắt | **PASS** (mức review) | `exposed_joint_is_caught_as_joint_seam`, `joint_ring_fault_is_caught`, `alpha_hole_fault_is_caught_on_final_image`. Cắt viền rồi bỏ mối → OPEN_END_UNDECLARED. Vai, cổ tay, hông (mối chéo vùng): mục 4. |
| Cổng | Phiếu yêu cầu tranh cho góc ngoài miền | **PASS** | `back_camera_render_reports_need_drawing_and_placeholders`; `high_camera_writes_contract_tickets_for_the_raised_shot`: 7 phiếu, gồm hộp vì miền pitch của tranh hộp đã thu về [−15°, 15°]. Miền riêng của tranh → NEED_DRAWING (`review_m2_drawing_domain_narrower_than_view_needs_drawing`). |
| **Cổng M2** | | **CHƯA QUA** | T02 FAIL; T03 chưa chứng minh từ hai hướng nhìn thật; người xem NOT_RUN |
| E02 | Nhập PNG/SVG/manifest/digest, ảnh phẳng thành nháp | PASS | `art_import.rs` (17 test). Mới: chặn FIFO và tệp quá cỡ trước khi đọc, ngân sách điểm ảnh mỗi tranh, BAD_ID cho mọi ID, vùng phải thuộc `visible`, bỏ `<?xml-stylesheet`, digest không phụ thuộc tên thư mục (`review_m2_import_hardening`, `svg_syntax_errors_carry_a_position`) |
| E02 | Duyệt không tự khai được | PASS | Nhập ép mọi duyệt về nháp, kèm ART_APPROVAL_RESET; `validate --purpose export` chặn NOT_APPROVED (`review_m2_import_hardening`) |
| E02 | Phát hiện lúc nhập không mất | PASS | `ArtSetIndex.importIssues` được `validate` phát lại dưới ART_OBJECTS (`review_m2_alpha_hole_survives_import`) |
| E02 | Quyền chặn xuất (cả khi dựng) | PASS | `render --purpose export` chạy RIGHTS_PURPOSE và từ chối trước khi dựng (`review_m2_render_gates_out_guard_cache_and_subrange`) |
| E06 | Chọn theo góc thân, đầu, tay; trễ; miền riêng của tranh; gương | PASS | `view_select.rs` (26 test); `mirrored_drawing_expects_flipped_bend_side`, `mirror_yaw_reflects_through_the_view_pair`, `mirror_allowed_flips_source_drawing` |
| E06 | Hình bù: chỉ áp hình đã duyệt khi xuất; plan khớp bộ biến dạng | PASS | `review_m2_plan_correctives_match_deformer_weight`: k(θ) > 0 ở mọi hình bù trong plan. Xuất: không áp hình chưa duyệt. Xem thử: áp kèm ghi chú CORRECTIVE_NOT_APPROVED. |
| E06 | Lòng tay sau hộp, ngón trước hộp; đổi nhãn bề mặt bị bắt | PASS | FINGER_ORDER/LAYER_PLAN; GRIP_LAYER_MISMATCH tĩnh (`review_m2_static_faults_are_caught`) |
| E06 | Bảng thử khớp và che khuất được duyệt (12 tư thế) | **NOT_RUN** | Cần họa sĩ. Mục 5. |
| E07 | Hình cuối, nét, alpha, mã vùng, độ sâu; tất định | PASS | `renders_are_byte_identical_across_runs_and_thread_counts`, `depth_and_region_outputs_are_consistent`. Hai lần `--no-cache` cho 243 PNG trùng byte. Dựng một khung lẻ trùng byte với dựng cả shot (`review_m2_render_gates_…`). |
| E07 | Điểm nắm và mốc đo sau biến dạng (trên lưới) | PASS (đo thật) | Mục 2.1. Ca dời đỉnh lưới bị bắt (`review_m2_vertex_offset_corrective_is_caught_on_the_mesh`). |
| E07 | Lỗi cài được báo ở hai tỷ lệ | PASS | hair-over-hand ở chibi nay đổi điểm ảnh và bị bắt (`review_m2_hair_over_hand_fault_works_on_chibi_too`). Lật lưới → MESH_FLIP chặn (`mirrored_forearm_frame_flips_mesh`). |
| E07 | Rung nét đo cả dải khớp | PASS | `boil_measures_joint_band_samples_with_local_affine` (rung ±1,5 px lớn hơn 0,5w) |
| E07 | Kiểm giải (E04–E06) gộp vào báo cáo dựng | PASS | `render` ghi IK_REACH, FOOT_LOCK, PROJECTION… (`review_m2_render_gates_…`) |
| E07 | EXPOSURE_ANCHOR (nhịp giữ hình `exposureFrames`) | **NOT_RUN** | v1 dựng mọi lớp theo khung hiện tại; `Style.exposureFrames` chưa dùng |
| Nền tảng | Windows (gói Tauri, `run.ps1`) | **NOT_RUN** | Cần máy Windows. Mục 5. |
| Định dạng | rustfmt, clippy | **NOT_RUN** | Máy chưa cài; định dạng bằng tay |

## 2. Số đo thực (release, 960×540, đủ khung mỗi shot)

### 2.1 Sai mốc trên ảnh, điểm nắm sau biến dạng

Mốc được đo bằng nội suy trọng tâm trên tam giác lưới đã biến dạng, tức đúng chỗ điểm ảnh nằm, rồi
lấy max với vị trí LBS giải tích. Ngưỡng là max(1 px, 0,003h), với **h là chiều cao rig trên ảnh**.

| Ca | `landmark.imagePx` max / p95 @ khung | Ngưỡng | Trạng thái |
|---|---|---|---|
| T02 dài 3/4 | 0,579 / 0,157 @22 | 1,761 | VALIDATED |
| T02 dài side | 0,796 / 0,193 @28 | 1,800 | VALIDATED |
| T02 chibi 3/4 | **2,231** / 0,073 @28 (elbow.R) | 1,761 | FAILED |
| T02 chibi side | **2,275** / 0,083 @32 (elbow.R) | 1,800 | FAILED |
| T03 dài s01 / s02 | 0,380 @30 / 0,949 @74 | 1,473 / 3,240 | VALIDATED |
| T03 chibi s01 / s02 | 0,485 @36 / 1,067 @40 | 1,473 / 3,240 | VALIDATED |

Điểm nắm T03 (`grip.imagePx`, cả hai shot, cả hai tỷ lệ): max ≤ 3,6·10⁻¹³ px. Ngưỡng 0,005H trên
ảnh ≈ 0,005h là 2,45 px ở s01. Mốc nắm là đầu khung xương cổ tay, các tam giác quanh nó cứng theo
bàn tay, nên số đo về 0. Độ nhạy:
- hình bù dời mọi đỉnh tay nắm 12 px → IMAGE_ANCHOR_ERROR, test `review_m2_vertex_offset_…`;
- hình bù dời mốc → `grip_corrective_moves_grip_landmark_and_is_caught`;
- mốc nắm đặt xa hơn 15% so với rig → LANDMARK_SCALE (kiểm tĩnh).

### 2.2 Liền nét (ngưỡng hở 0,5w, tiếp tuyến 15°, nhảy bề rộng 25%)

| Ca | `ink.gapW` max | `ink.tangentDeg` max / p95 @ | `ink.widthJump` max | `ink.openGrowthW` max |
|---|---|---|---|---|
| T02 dài 3/4 | 0 | 168,1 / 21,4 @21 | 0 | 0,053 |
| T02 dài side | 0 | 179,5 / 43,3 @22 | 0 | 0 |
| T02 chibi 3/4 | 0 | 177,8 / 101,8 @32 | 0 | — |
| T02 chibi side | 0 | 179,6 / 84,9 @19 | 0 | — |
| T03 dài s01 / s02 | 0 / 0 | 103,5 @22 / 179,5 @62 | 0 | ≈0 / 0,004 |
| T03 chibi s01 / s02 | 0 / 0 | 16,6 @0 / 14,97 @67 | 0 | — |

Góc gãy lớn đều nằm ở mối Smooth trong khuỷu của tranh `straight` khi tay gập sâu (INK_TANGENT,
review). Cần tranh gập vừa (mục 4).

### 2.3 Rung nét sau bù chuyển động (ngưỡng 0,5w)

`ink.boilW` đo cả dải khớp, mỗi mẫu so với affine cục bộ ±3 mẫu lân cận (bỏ chính nó):

| Ca | max / p95 @ khung |
|---|---|
| T02 dài 3/4 | 0,0151 / 0,0018 @4 |
| T02 chibi 3/4 | 0,1009 / 0,0030 @27 |
| T02 dài side / chibi side | 0,0150 @4 / 0,1036 @27 |
| T03 dài s01 / s02 | 0,0117 @31 / 0,0546 @73 |
| T03 chibi s01 / s02 | 0,0022 @30 / 0,0020 @58 |

### 2.4 Các số khác

- `layer.depthExcessH` (ngưỡng 0,02H): max 0,0113 ở T02 dài side, 0 ở T03.
- `alpha.fringeLuma` (ngưỡng 0,2): max 0,162 ở T02 chibi side.
- `sheet.inkDeficitPx25 = 0,5 − w25` (≤ 0 là đạt): T02 dài 0,139 px, tức nét mảnh nhất ở 25% là
  0,361 px. Đây là ghi chú INK_TOO_THIN. Con số "0,61 px" của báo cáo trước là sai.

### 2.5 Thời gian dựng 2 s (48 khung) ở 540p

T02 `elbow-3q`, đủ năm lớp và ba bảng xem, `--timing`. Mỗi tỷ lệ: 3 dự án mới, mỗi dự án 1 lần
lạnh và 2 lần ấm.

| Tỷ lệ | Lạnh, tổng (ms) | Ấm, tổng (ms) | Lạnh, dựng pixel (ms) | Ấm, dựng pixel (ms) |
|---|---|---|---|---|
| dài | 3664–3763 | 1181–1258 | 2569–2652 | 69–72 |
| chibi | 3783–3835 | 1158–1314 | 2595–2760 | 66–73 |

Lần ấm đọc cache khung, có kiểm SHA-256 từng tệp. Phần còn lại của tổng là ghi 240 PNG, 3 bảng xem
và JSON. T03 cả cảnh (96 khung, hai nhân vật và hộp) dựng lạnh trong 22,0 s ở tỷ lệ dài và 11,9 s
ở chibi.

## 3. Ảnh bằng chứng

Thư mục `docs/nghiem-thu/M2-anh/` (45 PNG; mô tả và lệnh tạo lại ở `README.md`):

- T02, khung 0/36/40/47: `t02-{tall,chibi}-{3q,side}-f{00,36,40,47}.png`.
- Bảng xem 25%: `t02-*-sheet-25.png`.
- Bảng xem 50% nền sáng/tối: `t02-{tall,chibi}-3q-sheet-{light,dark}.png`.
- Đủ năm lớp của một khung: `t02-tall-3q-f40-{ink,alpha,region,depth}.png`.
- T03: `t03-{tall,chibi}-s01-f{00,36}.png`, `t03-{tall,chibi}-s02-f{40,47,48,95}.png`,
  `t03-*-sheet-25.png`, `t03-tall-s02-sheet-dark.png`.

Sau vòng sửa, các ảnh vẫn trùng từng byte với bản dựng lại. Đã kiểm bằng `cmp` T02 dài và chibi
3/4: khung 0/36/40/47 và bảng xem. Ảnh ca lỗi không lưu trong repo; test tự dựng lại chúng.

## 4. Giới hạn còn lại (không che đi)

- **T02 chưa đạt:**
  - Chibi lệch mốc khuỷu 2,2 px và có lật lưới ở gập sâu.
  - Chibi side có BEND_SIDE_MISMATCH.
  - Dài side lật 35 tam giác ở chân `lan.legs.q`, nay là lỗi chặn theo SPEC dòng 464.
  - Cần thêm tranh gập vừa, tranh side thật cho tay, và gắn xương theo lớp cho tranh hai chân
    vẽ chồng.
- **Hình bù:** mọi hình bù của bộ tranh thử đều chưa duyệt. Chưa đo được lỗi còn lại sau hình bù
  đã duyệt, nên chưa có cơ sở đưa ARAP vào. Câu cũ trong README đã được rút lại.
- **Mối chéo vùng (vai, cổ tay, hông):**
  - Đã kiểm tham chiếu tĩnh (BAD_REFERENCE) và đã đo trên hình cuối khi cả hai tranh cùng có
    trong khung.
  - Bộ tranh thử chưa có mối chéo vùng nào, nên số đo này chưa có mẫu.
  - JOINT_EXPOSURE chưa xét khớp nằm giữa hai tranh.
- **RENDER_FAILED:** luồng dựng panic nay trả lỗi chặn có khung, nhưng chưa có test cài panic.
- **Trễ quanh ngưỡng:**
  - Đã thêm trễ cho thứ tự ngón trước/sau (`order.rs`).
  - Phía gập dùng `BEND_SIGN_MIN_DEG + margin`.
  - Chưa có test riêng cho chuyện nháy quanh ngưỡng; mọi test chọn tranh và thứ tự lớp cũ vẫn qua.
- **Khung xương suy biến trên đoạn con:**
  - Đã sửa: làm nóng từ đầu shot, và đưa hướng `image_u` của khung suy biến vào khóa cache.
  - Test trùng byte chạy trên fixture sạch, nên ca suy biến dựng riêng chưa có test.
- **Gợi ý mốc ảnh phẳng:** vẫn chỉ là heuristic chiếu rig vào hộp alpha, đã ghi trung thực.
  Phân vùng ảnh để lại cho M3/M4.

## 5. Phần cần họa sĩ, người xem hoặc Windows (NOT_RUN) — quy trình điền

1. **Người xem — "nhận ra người, tư thế, chuyển chủ hộp khi tắt tiếng":**
   - Dựng T03 (`hybrid fixture --case t03 --proportion {tall,chibi} --with-art`, rồi
     `hybrid render --take t03-<tỷ lệ>@1 --scene handoff`).
   - Ghép `frame-*/final.png` thành video 24 fps không tiếng:
     `target/ffmpeg/ffmpeg -framerate 24 -i frame-%04d/final.png`.
   - Cho ít nhất 3 người chưa xem kịch bản xem một lần. Ghi vào bảng: nhận ra mấy người, ai cầm
     hộp lúc đầu, ai cầm lúc cuối, khung (giây) đổi chủ, chỗ khó hiểu.
   - PASS khi ≥ 2/3 người trả lời đúng chủ đầu, chủ cuối và thời điểm trao lệch ≤ 0,5 s.
   - Thêm kết quả vào mục 1 kèm ngày và mã người xem (không ghi tên).
2. **Họa sĩ — duyệt tranh và hình bù, bảng thử 12 tư thế:**
   - Họa sĩ vẽ hoặc duyệt bộ tranh thật theo `artset.json`. Nhập bằng `hybrid import-drawing`; mọi
     tranh sẽ ở trạng thái nháp.
   - Duyệt từng tranh và hình bù bằng thao tác duyệt riêng có `approvedBy` (M3/M4).
   - Dựng bảng thử 12 tư thế (khuỷu 0/45/90/135°, cổ tay, nắm/mở × 3/4 và side). Họa sĩ đánh dấu
     từng ô đạt/không đạt.
   - Sau đó chạy lại mục 2 với `--purpose export` để đo lỗi còn lại sau hình bù đã duyệt.
3. **Windows:**
   - Chạy `tools/smoke/run.ps1` trên Windows 11 x64 có FFmpeg.
   - Dựng T02/T03 bằng `studio-mcp.exe` và so SHA-256 PNG với bản macOS. Ghi rõ khác biệt nếu có:
     dấu phẩy động có thể khác giữa hai nền tảng.
   - Điền kết quả PASS/FAIL kèm log.

## 6. Kết quả lệnh

| Lệnh | Kết quả |
|---|---|
| `cargo test --workspace --features studio-core/schema` | 657 passed, 0 failed |
| `cargo build --workspace` | xong. Chỉ còn cảnh báo ts-rs có từ trước (`alias` trong studio-core); không có cảnh báo mới. |
| `pnpm --filter desktop typecheck` | `tsc --noEmit` đạt. Binding đổi: `ArtSetIndex.importIssues?` |
| `bash tools/smoke/run.sh` | `KẾT QUẢ: ĐẠT — mọi bước đã chạy và đạt, tổng 346s` (log `target/smoke/20261209-174807.log`) |

## 7. Lưu ý cho M3

- **Khóa cache khung** gồm `FINAL_RENDER_VERSION` (`hybrid-final@2`), `RENDER_CHECK_LOGIC`
  (`render-checks@2`), luật thứ tự lớp của shot, hướng các khung xương suy biến và digest tranh,
  phong cách. Phải tăng phiên bản mỗi khi đổi pixel hoặc phép đo.
- **Sửa cục bộ (M3)** phải đi qua `select_frame`/`plan_view_raw` với `SelectionState` làm nóng từ
  `plan_start_frame`. Riêng tư thế đặt tranh phải dùng `pose_frames_from` với các khung làm nóng
  từ đầu shot, không thì đoạn con lệch lần dựng cả take.
- **`render` báo `status`:**
  - FAILED thắng NEED_DRAWING.
  - NEED_DRAWING chỉ khi lỗi chặn duy nhất là NEED_DRAWING/MIRROR_FORBIDDEN.
  - `next` liệt kê các lỗi chặn khác.
  - Giao diện M3 nên hiện cả hai.
- **Duyệt:** nhập luôn ép về nháp. M3/M4 cần thao tác duyệt riêng, có người duyệt và thời điểm,
  để đặt `approval`, `corrective.approved` và `exception.approver`.
- **Ngưỡng:** nới `Style.tolerances` quá v1 sinh STYLE_TOLERANCE_LOOSENED (review). Ngoại lệ phải
  đi qua `CheckException` có người duyệt (SPEC 713).
- **Camera M3:** hướng nhìn hai shot T03 còn giống nhau. Biến thể `q-camera` là điểm bắt đầu.
  Muốn có 3/4 thật cho cả hai diễn viên thì cần tranh 3/4 sau, hoặc bố cục không đối mặt.
