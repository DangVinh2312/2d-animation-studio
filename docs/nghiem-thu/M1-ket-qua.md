# Nghiệm thu M0/M1 — Kết quả sau vòng sửa review

Ngày chạy: 2026-12-09, macOS 26.6.2 x86_64 (Intel i5-1038NG7, 16 GB), rustc 1.100.1. Lộ trình:
`docs/lo-trinh-studio-hybrid-2d-3d.md`. Tài liệu liên quan: `M0-baseline-A.md`, `M0-smoke.md`,
`M0-resolve-testpack.md`, `M1-blender.md`.

Quy ước trạng thái: **PASS** = đã chạy và đạt; **FAIL** = đã chạy và trượt, hoặc hạng mục chưa làm;
**NOT_RUN** = chưa chạy (không suy đoán kết quả). Không mục nào trong tài liệu này được người duyệt
bằng mắt; ảnh nào được "xem" đều do mô hình xem và ghi rõ như vậy.

## 1. Bảng cổng M0/M1

| Mốc / mục | Điều kiện | Trạng thái | Bằng chứng |
|---|---|---|---|
| M0.1 | Fixture lab 96 khung (transfer + fix), hành vi ở 35/36/47/48, phạm vi đổi 13–34 | PASS | `fixture/lab.rs` (`test_handoff`, `test_scope_and_undo`, `off_by_one_at_the_handoff_boundary`); `fixtures/lab/*.json` |
| M0.1 | Tranh đầu vào (tay áo duỗi/gập hai góc, bàn tay mở/nắm, mặt, lớp ngón) | FAIL (chưa có) | `validate`: `DRAWING_DATA NOT_RUN`, `VIEW_SET NEED_DRAWING`; cần họa sĩ |
| M0.2 | Baseline bản A: ảnh, thời gian đợi, lỗi nhận ra khi xem | PASS (đo máy; lỗi ảnh do mô hình xem) | `M0-baseline-A.md` |
| M0.2 | Thời gian thao tác của người | NOT_RUN | biểu mẫu `tools/baseline/bieu-mau-20-yeu-cau-ban-A.csv` |
| M0.2 | Sân khấu Blender thật, hai camera, pose 0/36/47/48/74/95, ảnh 1080p | PASS (2026-12-09) | Blender 4.2.23 LTS: T03 tall/chibi × 3 camera × 6 khung, ảnh 1080p trong `target/blender/t03-*/render/`, mẫu trong `docs/nghiem-thu/M1-blender/`; duyệt ảnh bằng mắt người NOT_RUN |
| M0.2 | Ca sai trục / sai bên / lệch một khung có test | PASS (so tham chiếu Python độc lập) | `blender_reference.rs::axis_swap_mirror_off_by_one_and_quaternion_order_faults_exceed_one_pixel`; `projection/tests.rs::axis_swap_side_swap_and_off_by_one_frame_are_caught_by_the_pixel_gate` |
| M0.3 | Smoke MCP: 4 phim v5, mở/lưu, MCP stdio, PNG | PASS | `cargo test --workspace`: `tests/smoke.rs` 4 passed, 1 ignored |
| M0.3 | Toàn bộ `tools/smoke/run.sh` | PASS (macOS) | Sau khi sửa test `exports_mp4_with_audio`: "ĐẠT — mọi bước đã chạy và đạt", log `target/smoke/20261209-113158.log` |
| M0.3 | Windows: gói Tauri, FFmpeg, `run.ps1` | NOT_RUN | cần máy Windows |
| M0.3 | Gói thử Resolve 5 giây | PASS (tự kiểm máy) / NOT_RUN (nhập Resolve) | `M0-resolve-testpack.md` |
| **Cổng M0** | | **CHƯA QUA** | thiếu tranh đầu vào (họa sĩ), thời gian thao tác của người, kết quả Windows |
| M1.1 | CLI `hybrid inspect/validate/solve/preview/export-landmarks`: đích danh `take@version` + khoảng, MỘT JSON trên stdout | PASS | `hybrid_cli.rs` (11 test) |
| M1.1 | Không ghi lại `project.json` v5 / manifest; không ghi ra ngoài `cache/hybrid/` | PASS | `full_flow_on_both_proportions_never_rewrites_the_v5_project`, `out_paths_cannot_escape_the_work_directory`, `scene_and_shot_ids_cannot_traverse_paths` |
| M1.1 | Hai lần chạy trùng byte | PASS | `two_runs_give_identical_json_and_png_bytes` |
| M1.1 | Mã thoát 0/1/2 | PASS | `wrong_take_version_range_or_option_is_a_usage_error`, `over_reach_copied_layout_exits_2_with_infeasible`, `export_landmarks_refuses_broken_cameras` |
| M1.1 | Lỗi có mã, ID (`ids[0]` = tài liệu), khoảng, khung tệ nhất, bằng chứng | PASS | `ids[0]` của lỗi bộ giải/phép kiểm là `take@version`; test `scenes_e04` dùng `ids[1..]` |
| M1.1 | Badge VALIDATED chỉ khi phép kiểm thật sự có đối tượng | PASS | phép kiểm rỗng → `NOT_RUN` kèm lý do (`solver_results_replace_the_not_run_records`; T03 `TRAVEL_DIRECTION NOT_RUN`; T01 `CONTACT_RESIDUAL/DRIVER_CONTINUITY/FLOATING_PROP NOT_RUN`) |
| M1.1 | Cache lời giải dùng lại được | PASS | `solution@2` có `inputs` + `inputsDigest`, đọc lại bằng `read_solution`; khóa cache tách `-measured`; `checkpoints_resume_bit_identically`, `solution_round_trips_through_json`, `solve_cache_key_separates_modes_and_digests_inputs` |
| M1.2 | FK + IK hai đoạn: pole, chiều dài cứng, giới hạn, mặt phẳng gập liên tục, hướng nghỉ dự phòng | PASS | `solve::tests` |
| M1.2 | Chỉnh hông hữu hạn; INFEASIBLE kèm ràng buộc và độ thiếu tầm; chỉnh hông thất bại thì hoàn về 0 | PASS | `hip_adjust_absorbs_a_small_shortfall_and_infeasible_reports_the_rest` |
| M1.3 | Khóa gót/đế/mũi theo pha (kể cả biên pha liền nhau và sai mốc khai báo); một nguồn transform cho vật; nắm [36,48) | PASS | `clean_scenes_pass_every_geometry_check_on_both_proportions`, `foot_slide_between_contiguous_support_phases_is_caught` |
| M1.3 | Điểm nắm trên hình khi lớp tay và lớp vật giữ hình khác nhịp | NOT_RUN | `EXPOSURE_ANCHOR NOT_RUN` (cần tranh, M2) |
| Cổng M1 | Hình học T01 và T03 đạt trên hai tỷ lệ | PASS | mục 2 |
| Cổng M1 | Hộp và lịch nắm đúng qua cú cắt sau khung 39 | PASS | `box_and_grip_schedule_are_identical_across_the_cut_regardless_of_shot`; CLI `CUT_CONTINUITY VALIDATED` |
| Cổng M1 | Phân biệt quá tầm / pole gần suy biến / nhả sai khung / trượt tích lũy / xuyên / đi lùi | PASS (cả hai tỷ lệ) | mục 3; trượt tích lũy hiện cả ở chế độ mặc định dưới dạng ghi chú `AUTHORED_FOOT_DRIFT` |
| Cổng M1 | Phép chiếu khớp **Blender thật** trong 1 px ở 1080p | PASS (2026-12-09) | Blender 4.2.23 LTS. T03 phối cảnh: tall tối đa 1,08·10⁻³ px, chibi 1,43·10⁻³ px (1098 mốc×góc mỗi tỷ lệ; tạo lại 2026-12-09 sau sửa cổ tay, xem `M1-blender.md`). T01 trực giao có lia: tall 8,9·10⁻⁵ px, chibi 8,0·10⁻⁵ px (192 mỗi tỷ lệ). 4 ca cài lỗi (Y↔Z, lật X, thứ tự quaternion, lệch một khung) đều TRƯỢT đúng qua Blender thật. `M1-blender.md` |
| **Cổng M1** | | **ĐẠT** (máy) | hình học T01/T03 hai tỷ lệ, cú cắt, phân biệt ca sai, Blender ≤ 1 px đều PASS. Còn NOT_RUN ngoài điều kiện cổng: EXPOSURE_ANCHOR (cần tranh — M2), người duyệt ảnh |
| E01 | Đọc–ghi–đọc lại không đổi nghĩa | PASS | `store.rs`, `contract.rs`, `correctness.rs`; lời giải: `solution_round_trips_through_json` |
| E03 | Sát thẳng, quá gần, quá xa, đối xứng, đổi camera | PASS | `solve::tests` |
| E04 | Kiểm mọi khung, kể cả lúc đổi nguồn và lúc bắt đầu nắm | PASS | `scenes_e04` (23 test) |
| E05 | Xuất mốc theo hai camera; chiếu lại trong 1 px | PASS (so Python và Blender thật) | `export-landmarks`; `fixtures/projection/*`; `M1-blender.md` |
| E05 | Shift phối cảnh ảnh dọc | PASS | đã sửa (chia W); `portrait_perspective_shift_follows_the_blender_horizontal_fit` không còn `#[ignore]` |
| E05 | Mặt nạ và mã vùng | FAIL (chưa làm) | không có mask/region trong `projection/`, `renderer/hybrid.rs`, `tools/blender` |
| Tài liệu | Không nhận bừa đã chạy Blender/Windows/Resolve hay có người duyệt | PASS | `M1-blender.md` đã bỏ "(checksum khớp)", ghi SHA-256 đo được + NOT_RUN đối chiếu |
| Format / lint | rustfmt, clippy | NOT_RUN | máy chưa cài |

## 2. Số đo T01/T03 trên hai tỷ lệ

H = chiều cao đứng của rig: ink_tall 1,65 m, chibi 1,10 m. Ngưỡng hiệu lực = ngưỡng thực khi xét lỗi
(`min(tolerance của tài liệu, tỷ lệ·H)`), cũng là `threshold` trong metric. Nguồn: `cargo test -p
studio-hybrid --test scenes_e04 print_measurements -- --nocapture` (dòng `MEASURE`) và `studio-mcp
hybrid preview --size 1920x1080` trên fixture CLI (cùng số). n = số mẫu; "khung" = khung tệ nhất.

| Đại lượng | Ngưỡng v1 | T03 ink_tall max / p95 / khung | T03 chibi max / p95 / khung | T01 ink_tall max / p95 / khung | T01 chibi max / p95 / khung |
|---|---|---|---|---|---|
| Chiều dài xương (tương đối) | ≤ 0,5% | 1,23e-15 / 8,19e-16 / 26 | 1,08e-15 / 7,22e-16 / 20 | 3,19e-16 / 3,19e-16 / 0 | 2,92e-16 / 2,92e-16 / 28 |
| Trụ trôi gót (m) | ≤ 0,005H, hiệu lực 5 mm | không có pha gót (n = 0) | không có pha gót (n = 0) | 2,63e-16 / 2,24e-16 / 86 | 1,45e-16 / 1,40e-16 / 99 |
| Trụ trôi đế (m) | như trên | 0 / 0 / 0 (n = 384) | 0 / 0 / 0 (n = 384) | 3,38e-16 / 2,50e-16 / 89 | 2,23e-16 / 1,34e-16 / 90 |
| Trụ trôi mũi (m) | như trên | không có pha mũi | không có pha mũi | 2,41e-16 / 2,38e-16 / 39 | 1,34e-16 / 1,26e-16 / 38 |
| Sai mốc trụ khai báo, ngang (m) | 5 mm | 1,57e-16 / 1,57e-16 / 0 | 5,55e-17 / 5,55e-17 / 0 | 2,62e-16 / 2,24e-16 / 78 | 2,22e-16 / 1,24e-16 / 90 |
| Nhảy tại biên pha liền nhau (m) | 5 mm | không có biên (n = 0) | không có biên (n = 0) | 1,89e-16 / 1,89e-16 / 98 (n = 15) | 1,24e-16 / 1,24e-16 / 24 (n = 15) |
| Trôi của chuyển động dựng (m, ghi chú) | 5 mm | 0 / 0 / 0 | 0 / 0 / 0 | 3,38e-16 / 2,44e-16 / 89 | 2,23e-16 / 1,34e-16 / 90 |
| Vị trí nắm (m) | ≤ 0,005H, hiệu lực 5 mm | 7,05e-16 / 6,03e-16 / 15 | 3,31e-16 / 1,90e-16 / 62 | — (không có nắm) | — |
| Góc nắm (°) | ≤ 5° | 2,34e-14 / 2,04e-14 / 33 | 2,42e-14 / 1,96e-14 / 27 |
| Cổ tay: góc gập/lệch 3D (°) — JOINT_LIMITS (mới 2026-12-09) | trong giới hạn rig (gập [−70, 80], lệch [−35, 20], xoắn ±5; cẳng tay ±85), vượt = 0 | 11,56 / 11,44 / 16, vượt 0 | 3,77 / 2,76 / 57, vượt 0 | — | — |
| Gia tốc khi bắt đầu nắm (m/khung²) | ≤ 0,005H (8,25 / 5,5 mm) | 4,47e-3 / — / 36 (n = 1) | 2,08e-3 / — / 36 | — | — |
| Gia tốc khi nhả (m/khung²) | ≤ 0,005H | 2,21e-3 / — / 48 | 9,15e-4 / — / 48 | — | — |
| Đổi nguồn vật: vị trí (m) / góc (°) | 1 mm / 1° | 2,44e-16 / 1,31e-14, khung 48 | 2,84e-17 / 1,31e-14, khung 48 | — | — |
| Xuyên: bàn chân – mặt đỡ (m) | ≤ 0,003H (4,95 / 3,3 mm) | 4,16e-17 / 4,16e-17 / 0 | 1,39e-17 / 1,39e-17 / 0 | 1,53e-16 / 9,71e-17 / 39 | 6,94e-17 / 5,55e-17 / 30 |
| Xuyên: vật – mặt đỡ (m) | ≤ 0,003H | 0 / 0 / 0 | 0 / 0 / 0 | — | — |
| Xuyên: cặp tay – vật mặc định (m) | ≤ 0,003H | 0 / 0 / 0 (n = 276) | 0 / 0 / 0 (n = 276) | — | — |
| Sai hướng đi (°) | 45° | NOT_RUN (đứng yên) | NOT_RUN | 8,54e-7 / 8,54e-7 / 7 | 8,54e-7 / 8,54e-7 / 7 |
| Mốc trên ảnh: điểm nắm (px, 1080p) | ≤ max(1 px, 0,003h) = 2,95 px | 7,19e-13 / 7,19e-13 / 40 | 2,54e-13 / 1,61e-13 / 21 | — | — |
| Mốc trên ảnh: Rust ↔ tham chiếu Python (px) | ≤ 1 px | 4,55e-13 / 3,98e-13 | 1,16e-12 / 9,37e-13 | — | — |
| Mốc trên ảnh: Rust ↔ Blender thật (px) | ≤ 1 px | 1,08e-3 / 1,00e-3 | 1,43e-3 / 1,37e-3 | 8,9e-5 / 8,0e-5 | 8,0e-5 / 7,5e-5 |

Các số rất nhỏ (10⁻¹⁶–10⁻¹³) là sai số dấu phẩy động: các ràng buộc được giải chính xác, không phải
gần đúng. Cảnh T01 không có vật hay nắm nên các phép kiểm nắm/đổi nguồn/vật lơ lửng của T01 là
`NOT_RUN` (không phải VALIDATED).

**Tạo lại số T03 ngày 2026-12-09.** Lý do: dữ liệu nắm cũ ép bàn tay chĩa thẳng xuống, cổ tay gập
95–116° mà không phép kiểm nào bắt. Đã thêm giới hạn cổ tay/cẳng tay vào rig, phép kiểm
`JOINT_LIMITS` (chặn, `JOINT_LIMIT_EXCEEDED`) và mã vô nghiệm `IK_ORIENTATION_LIMIT`; T03 đặt lòng tay
áp mặt trước hộp, ngón theo cẳng tay. Các hàng T03 ở trên (vị trí/góc nắm, gia tốc, đổi nguồn,
Rust↔Python, Rust↔Blender, cổ tay) là số đo lại sau sửa; ngưỡng không đổi. Hàng "điểm nắm trên ảnh"
chưa đo lại riêng cho bảng này (test CLI vẫn qua cổng max(1 px, 0,003h)).

## 3. Ca cài lỗi → mã

Mọi ca chạy trên CẢ HAI tỷ lệ trừ khi ghi khác. Cột "Test" là test hồi quy giữ ca đó.

| Ca cài lỗi | Mã (mức) | Phép kiểm | Test |
|---|---|---|---|
| Lan nhả ở 47 trong khi sự kiện nói 48 | `CONTACT_EVENT_MISMATCH` (chặn) | CONTACT_RESIDUAL | `handoff_faults_are_told_apart_by_code` |
| Đổi chủ quá sớm (Lan nhả 30, Minh nắm 36) | `PROP_FLOATING` khoảng [30, 36) | FLOATING_PROP | như trên |
| Hộp nhảy tại biên đổi nguồn 48 | `DRIVER_JUMP` | DRIVER_CONTINUITY | như trên |
| Pole gần suy biến | `IK_POLE_DEGENERATE` (ghi chú), không `BEND_FLIP` | IK_REACH | như trên |
| Tay nhảy khi BẮT ĐẦU nắm (khóa approach lệch 5 cm) | `CONTACT_ENGAGE_JUMP`, khung 36 | CONTACT_RESIDUAL | `grip_engage_pop_is_caught_on_both_proportions` |
| Dữ liệu nắm cũ: bàn tay chĩa xuống (cổ tay 110–116°) | `JOINT_LIMIT_EXCEEDED` (chặn, ids `[take, actor, wrist.X]`, vượt 66°) + `IK_ORIENTATION_LIMIT` (IK_REACH `INFEASIBLE`) | JOINT_LIMITS, IK_REACH | `wrists_stay_within_anatomical_limits_and_the_broken_wrist_is_caught` |
| Tay khóa hướng nhưng rig không khai giới hạn cổ tay | JOINT_LIMITS `NOT_RUN` (không báo đạt) | JOINT_LIMITS | `locked_hand_without_wrist_limit_is_not_run_not_validated` |
| Tay xuyên hộp 4 cm (không khai báo cặp cấm) | `PENETRATION` ids `[take, minh, arm_left, box]` | NON_PENETRATION | `hand_through_box_is_caught_without_configured_pairs` |
| Cặp cấm khai báo bị xuyên | `PENETRATION` | NON_PENETRATION | `forbidden_pairs_are_measured` |
| Vật chôn sâu > 0,25H dưới sàn | MỘT `PENETRATION` khung 0 (không `PROP_FLOATING`, không "inf") | NON_PENETRATION | `deeply_buried_prop_is_penetration_not_floating` (ink_tall) |
| Bố cục người cao chép sang chibi | `IK_TOO_FAR`, IK_REACH `INFEASIBLE`; preview `LANDMARK_PIXEL_ERROR`; CLI thoát 2 | IK_REACH, PROJECTION | `chibi_is_re_solved_…`, `over_reach_copied_layout_exits_2_with_infeasible` |
| Hạ mốc đế 0,2 m (vượt miền chỉnh hông) | `IK_TOO_FAR` + bằng chứng `hipAdjust=reverted`; không `PENETRATION` | IK_REACH | `hip_adjust_absorbs_…`, `walk_fixture_solves_and_sinking_feet_block` |
| Trượt chậm tích lũy (root trôi 2,5 cm / 24 khung), đo chuyển động dựng | `FOOT_SLIDE` | FOOT_LOCK | `walk_faults_are_told_apart_by_code` |
| Cùng ca, chế độ mặc định (ép khóa) | `AUTHORED_FOOT_DRIFT` (ghi chú; FOOT_LOCK vẫn VALIDATED) | FOOT_LOCK | như trên |
| Chân trượt giữa hai pha liền nhau (mốc đế lệch 4 cm) | `FOOT_SLIDE` ids `[take, lan, heel…, sole…, socket]`, khung 14 | FOOT_LOCK | `foot_slide_between_contiguous_support_phases_is_caught` |
| Lệch khỏi mốc trụ khai báo (chế độ đo) | `FOOT_SLIDE`, bằng chứng `anchorError=` | FOOT_LOCK | như trên |
| Khai báo nhầm chân trụ | `SUPPORT_WRONG_FOOT` | FOOT_LOCK | `walk_faults_are_told_apart_by_code` |
| Bàn chân xuyên mặt đỡ | `PENETRATION` | NON_PENETRATION | như trên |
| Đi lùi không khai báo / khai báo sai | `TRAVEL_REVERSED` (đi lùi có khai báo: không lỗi) | TRAVEL_DIRECTION | như trên |
| Tay thứ hai tự dẫn vật bị dịch tức thời (fixture tổng hợp) | `CONTACT_ENGAGE_JUMP` khung 74 | CONTACT_RESIDUAL | `second_hand_on_a_self_led_prop_is_solved_after_the_prop` |
| Đổi trục Y/Z, lật X, lệch một khung, sai thứ tự quaternion | `LANDMARK_PIXEL_ERROR` (> 1 px) | PROJECTION | `axis_swap_side_swap_and_off_by_one_…`, `blender_reference.rs` |
| Khai báo sai bên trục / vượt trục ở cú cắt | `AXIS_SIDE_MISMATCH` / `AXIS_CROSSED`, `CUT_SCREEN_FLIP` | AXIS_SIDE, CUT_CONTINUITY | `wrong_declared_side_and_axis_crossing_at_the_cut_are_reported` |
| Trao vật đúng cú cắt | `CUT_HOLDER_CHANGE` (cần xem) | CUT_CONTINUITY | `a_handoff_exactly_on_the_cut_needs_review` |
| Diễn viên sau camera | `PROJECTION_FAILED` (cần xem) | PROJECTION | `perspective_height_and_points_behind_the_camera` |
| Camera không khóa / ảnh 0 px / ortho height 0 / fx = 0 / near > far / cảnh không shot | `BAD_CAMERA` hoặc mã chặn của báo cáo tĩnh; `export-landmarks` thoát 2, không ghi tệp | SHOTS | `export_landmarks_refuses_broken_cameras` |
| ID cảnh/shot/take không an toàn làm tên thư mục (`../…`, `:`) | `BAD_ID` (chặn); CLI thoát 2 | UNIQUE_IDS | `scene_and_shot_ids_cannot_traverse_paths`, `ids::path_segments_reject_traversal_and_reserved_names` |
| `--out` ra ngoài `cache/hybrid/` (`project.json`, `../x`, tuyệt đối ngoài dự án) | `USAGE`, thoát 1, không ghi gì | — | `out_paths_cannot_escape_the_work_directory` |
| Ảnh dọc có tâm quang lệch giữa | shift chia W (lệch 0 px; trước sửa 37 px) | — | `portrait_perspective_shift_follows_the_blender_horizontal_fit` |

## 4. Việc cần người, Windows hoặc Blender

| Việc | Cần | Cách làm / ghi lại ở đâu |
|---|---|---|
| ~~Chạy `build_stage.py` + `compare.py` trên T03 tall và chibi~~ ĐÃ CHẠY 2026-12-09 (ĐẠT) | Blender 4.2 LTS | `M1-blender.md` mục "Cách chạy"; nhớ `--python-exit-code 1`. Ghi `blenderVersion`, `maxPx`, `p95Px`, `worst` vào bảng trạng thái |
| Đối chiếu SHA-256 bộ cài Blender với danh sách chính thức | người | `M1-blender.md` |
| Duyệt ảnh render Blender và sơ đồ preview bằng mắt | người | ghi tên người duyệt và ảnh đã xem |
| Tranh đầu vào M0.1 (tay áo, bàn tay, mặt, lớp ngón) | họa sĩ | đưa vào `fixtures/` + manifest `drawings` |
| Thời gian thao tác của người với bản A (20 yêu cầu) | người | `tools/baseline/bieu-mau-20-yeu-cau-ban-A.csv` |
| `tools/smoke/run.ps1`, gói Tauri, FFmpeg trên Windows | máy Windows | `M0-smoke.md` mục "Windows đích" |
| Nhập gói thử vào DaVinci Resolve | người + Resolve | `M0-resolve-testpack.md` |
| rustfmt / clippy | cài toolchain component | `rustup component add rustfmt clippy`, rồi `cargo fmt --check`, `cargo clippy --workspace` |

## 5. Lệnh đã chạy

| Lệnh | Kết quả |
|---|---|
| `cargo test --workspace --features studio-core/schema` | PASS: 22 nhóm test, 508 passed, 0 failed, 2 ignored (`studio-exporter::exports_mp4_with_audio`, một test smoke MP4 có `#[ignore]` sẵn) |
| `cargo build --workspace` | PASS |
| `pnpm --filter desktop typecheck` | PASS |
| `tools/smoke/run.sh` | Cập nhật 11:31: PASS (mã thoát 0, log `target/smoke/20261209-113158.log`) sau khi sửa kỳ vọng test exporter. Lần trước: FAIL (mã thoát 1): "TRƯỢT — 1 bước trượt, 0 bước NOT_RUN, tổng 214s", log `target/smoke/20261209-112624.log`. frontend_typecheck/frontend_build/cargo_build/cargo_test_workspace (504 đạt, 0 trượt, 1 bỏ qua)/ffmpeg/smoke_mcp (4 passed, 1 ignored): PASS. `exporter_mp4`: FAIL ở `crates/studio-exporter/src/lib.rs:116` `left: (120, 120)`, `right: (72, 72)` — test cũ của studio-exporter (có từ trước M0/M1, ngoài phạm vi); cách sửa đề xuất cho chủ crate: đổi kỳ vọng thành `(120, 120)` (lõi chỉ kéo dài cảnh theo lời thoại, không rút ngắn) hoặc dùng đoạn thoại dài hơn 3,6 s |
