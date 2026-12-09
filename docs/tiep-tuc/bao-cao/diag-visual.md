# Báo cáo chẩn đoán diag-visual (workflow cổng M2, 09.12.2026)

# Chẩn đoán M2: lỗi nhìn thấy mà phép kiểm chưa bắt, và test còn thiếu

Tôi chỉ đọc mã và chạy thử trong thư mục tạm, **không sửa tệp nào trong repo**. Mọi tranh vẫn là "tranh thử do dự án sở hữu, chưa duyệt mỹ thuật". Mọi nhận xét về hình đều là mô hình xem đọc PNG, không phải người duyệt.

**Kết luận chính.** Lỗi ở `t03-chibi-s02-f47.png` có ba nguyên nhân gốc độc lập. Duyệt các ảnh khác tìm thêm bốn lỗi nhìn thấy nữa. Không phép kiểm hiện có nào đo đúng loại lỗi này. Riêng ALPHA_FRINGE ở 1080p có kêu (0,203–0,205 > 0,2 tại (729,479), khung 40–53), nhưng đó là trúng nhầm: nó vốn đo quầng sáng, không phải mép tô thiếu nét. Ở 540p thì không kêu.

Nguyên mẫu phép kiểm "mép tô không có nét" (A1) bắt được đúng các chỗ lỗi trên năm bản dựng đã chạy (T03 chibi s01+s02 và bốn tổ hợp T02), không có báo nhầm nào. Nếu đưa vào, T03 chibi s02 sẽ không còn VALIDATED cho tới khi sửa tranh. Đó là đúng với hình, không phải lỗi của phép kiểm.

## 0. Tái hiện

- **Dựng:**
  - `studio-mcp hybrid fixture --case t03 --proportion chibi --with-art`
  - `hybrid render --take t03-chibi@1 --shot s02 --size 1920x1080`: REVIEW, 0 lỗi chặn. ALPHA_FRINGE review ở khung 40–53.
  - T02 cả hai tỷ lệ × hai cảnh, và T03 chibi cả take ở 960×540.
- **Ảnh phóng to** (`/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-ink/`):
  - `c47L.png`, `c47Lwide.png`, `c47Link.png`: tay Lan, khung 47, 1080p, ×4.
  - `c47R.png`: tay Minh.
  - `grid-L.png`: các khung 40/44/50/60/80.
  - `h39.png`: tóc. `t02c28.png`, `t02c21.png`: T02 chibi.
- **Chương trình đo** (crate riêng, phụ thuộc path vào repo; xuất lưới đã biến dạng, trọng số đỉnh, góc nét): `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-probe/src/main.rs`, `src/bin/reweight.rs`, `src/bin/wrist3d.rs`.
- **Tái hiện bộ tô nét bằng tiny-skia:** `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-wedge/src/main.rs`.
- **Nguyên mẫu phép kiểm mép tô:** `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-ink/uninked.py` và `uninked_all.py`.

## (a) Lỗi nhìn thấy: nguyên nhân gốc

### A1. Màu áo lòi ra ngoài nét ở đầu ống tay (xanh và đỏ, cả hai tỷ lệ). Lỗi dữ liệu tranh thử, nặng thêm do tư thế cổ tay

**Không phải** do nét và mảng tô biến dạng lệch nhau. Cả hai đi cùng một lưới: mẫu nét được gắn barycentric vào tam giác lưới, `deform.rs:661-704`. Thứ tự lớp tay áo, bàn tay, hộp cũng không phải nguyên nhân.

**Nguyên nhân gốc 1: dữ liệu tranh.** Xem `fixture/art.rs:744-754, 787-799`.
- Mảng tô `sleeve` khép đầu cổ tay bằng một cạnh thẳng a2⁺→a2⁻ mà **không có nét nào**.
- Nét `cuff` là nét trong (Inner), lùi vào 0,12·|cổ tay − khuỷu|.
- Phần tô giữa `cuff` và đầu ống là "vẽ dư", dựa vào bàn tay để che. Nhưng lòng bàn tay quá hẹp: `palm` ở cổ tay rộng ±0,7·pw (`art.rs:862-870`).
- Số đo (chibi, khung 47, 1080p): đầu ống rộng 145 px ((721,474)→(789,602)), mép gần của lòng bàn tay chỉ rộng 65 px (x 727–792, y 535,6). Tính trên canvas: rf ≈ 21,5 px so với nửa lòng bàn tay 9,6 px. Bàn tay chỉ che được khoảng 45% đầu ống, kể cả khi cổ tay thẳng.
- Theo SPEC 424, chibi màu phải có "biên kín ở vùng tô". Chỗ này vi phạm điều đó.

**Nguyên nhân gốc 2: tư thế T03.**
- Góc 3D giữa cẳng tay và vector cổ tay→điểm nắm trong lời giải (`wrist3d`):
  - chibi: 95,8–116,2°, max ở khung 58 (Minh);
  - dài: 95,8–110,3°;
  - ở tư thế trung tính thì góc này là 0°, vì socket `grip` có offset (0,0,−hand) dọc theo xương, `scenes.rs:189-192`.
- Lý do: khóa IK mang theo `Some(Quat::IDENTITY)` (`scenes.rs:575, 594, 601, 635`) và socket nắm của hộp có `rotation: Quat::IDENTITY` (`scenes.rs:280`). Bàn tay vì thế bị ép chĩa xuống −Z thế giới. Góc này vượt biên độ cổ tay người thường (khoảng 70–80°); cần người duyệt xác nhận.
- Rig chỉ có `JointLimit` cho khuỷu và gối (`scenes.rs:231-240`). `select::joint_angles` chỉ lấy khớp giữa chi. Vì vậy cổ tay 115° không bị phép kiểm IK nào bắt, và cũng không có miền tranh nào để đòi NEED_DRAWING.

**Nét mờ ở mép phần tô lòi ra** là A4 bên dưới.

**Vì sao không phép kiểm nào báo:**
- INK_CONTINUITY chỉ đo ở mối nối đã khai báo.
- OPEN_END_UNDECLARED chỉ xét hai đầu nét chạm nhau. Ở đây hai đầu nét cạnh cách nhau 2rf, khoảng 43 px canvas, lớn hơn 4w.
- JOINT_EXPOSURE chỉ xét khớp bên trong một tranh. Cổ tay là khớp giữa hai tranh, và bản thân báo cáo M2 đã ghi là chưa làm.
- ALPHA_FRINGE đo độ sáng lớn hơn hàng xóm, nên chỉ trúng nhầm ở 1080p.

**Sửa:**
1. **Dữ liệu tranh** (`art.rs` `arm_region`):
   - mảng tô dừng ở đường `cuff`;
   - thêm một nét ngoài khép đầu ống tay, hoặc đổi `cuff` thành Outer, có mối Corner với `pl`/`ml`;
   - `hand_region` thêm phần cổ tay chìm vào ống, để nếu hở thì lộ da có viền chứ không lộ nền.
2. **Tư thế:**
   - đặt hướng socket hộp và khóa carry sao cho trục bàn tay nối tiếp cẳng tay (quay ±90° quanh Y);
   - thêm `JointLimit` cổ tay (nón khoảng 80°) vào rig thử, và kiểm nó trong IK_REACH;
   - đưa góc cổ tay trên ảnh vào `joint_angles`/`PoseDomain` của tranh bàn tay, để góc ngoài miền ra NEED_DRAWING.
3. **Phép kiểm:** FILL_EDGE_UNINKED ở mục "Phép kiểm đề xuất".

**Kiểm sau sửa:** `fill.uninkedRunW` = 0 ở mọi khung của T03 ở cả hai tỷ lệ, ở 540p và 1080p. Chạy lại `wrist3d`, góc max phải ≤ giới hạn mới.

**Rủi ro:**
- Digest tranh và take của T03 đổi, nên CONTACT_RESIDUAL, số đo mốc và mọi ảnh bằng chứng thay đổi.
- Mối nối mới phải khai báo, nếu không OPEN_END_UNDECLARED sẽ bắt.

### A2. Viền tay áo gợn, răng cưa, đầu nét bị "móc". Lưới thô cộng dải khớp phủ gần hết cẳng tay ở tranh `bent`

**Bằng chứng.** Tranh `lan.arm.R.side.bent@1`, khung 47, 1080p, nét `sleeve.front.lower` (viền trên cẳng tay):
- 46/77 mẫu gãy quá 2°, max 23,4° ở mẫu 73 (chỗ đổi tam giác 107→106), độ lệch bậc hai 1,68 px;
- **mọi** mẫu đều `rigid=false`;
- trọng số cánh tay trên ở các đỉnh dọc viền dao động 0,41 → 0,05 → 0,27 → 0,15 → 0,28 → 0,01 → 0,16 (tam giác 153/155/154/129/128/131/107).

**Nguyên nhân gốc** (`mesh.rs:83-162`):
- Dải khớp là một dải song song `|s| < b` với s đo dọc phân giác, b = 0,3·min(98,9; 89,5) = 26,8 px canvas. Dải này không bị chặn theo khoảng cách tới khớp.
- Với tranh vẽ sẵn gập khoảng 125°, phân giác gần vuông góc với cẳng tay, nên dải phủ tới khoảng 80% cẳng tay. Ví dụ mẫu nghỉ (150,3; 102,7) gần cổ tay cho s = 22 < b.
- Trọng số ở đỉnh lưới ô 12 px canvas (khoảng 40 px ở 1080p) đổi mạnh giữa đỉnh trong và ngoài viền. Biến dạng tuyến tính từng tam giác (`deform.rs:661-687`) nên tạo gãy C0 ở mỗi cạnh tam giác.
- SPEC 462 yêu cầu "Tăng mật độ ở chỗ uốn", nhưng `auto_mesh` dùng lưới đều.

**Thí nghiệm** (`reweight`: T03, mọi khung, nét ngoài của tay, 1080p):

| Cách biến dạng mẫu nét | Gãy thêm so với tranh nghỉ, max | Số mẫu gãy thêm > 5° |
|---|---|---|
| Hiện tại (bám lưới) | chibi 24,6°; dài 177,5° | chibi 3198; dài 3374 |
| LBS trực tiếp tại vị trí nghỉ (giới hạn khi làm mịn lưới vô hạn) | chibi **2,9°**; dài 29,3° | chibi **0**; dài 553 |
| Chặn dải theo bán kính rb = 1,0·b | 24,6° (không đổi) | chibi 1188 |

- Ở tỷ lệ dài, phần còn lại là INK_TANGENT đã biết ở khuỷu trong của tranh `straight`.
- Chặn dải theo bán kính không lật tam giác thấy được nào, nhưng chưa đủ nếu chỉ làm mỗi việc đó.
- Nét bám lưới lệch khỏi LBS trơn tới **0,60w** (10,2 px, khung 40).

**Vì sao không phép kiểm nào báo:**
- INK_STABILITY đo rung theo **thời gian**, mà chỗ gãy này đứng yên giữa các khung.
- INK_CONTINUITY chỉ đo ở mối nối.
- DEFORMATION chỉ đo diện tích và lật của từng tam giác, không đo độ trơn giữa hai tam giác kề nhau.

**Sửa:**
1. `mesh.rs` `auto_mesh`: chia nhỏ ô (cell/4) ở những ô mà chênh trọng số giữa các góc lớn hơn khoảng 0,1. Sai số tỷ lệ với cell², góc gãy tỷ lệ với cell.
2. `weights_with`: chặn dải khớp theo khoảng cách tới khớp, có đoạn chuyển trơn.
3. Phương án thay thế: biến dạng mẫu nét bằng LBS trực tiếp, kèm phép kiểm khoảng cách nét–lưới ≤ 0,25w để nét vẫn phủ mép tô.

**Kiểm sau sửa:** `ink.kinkDeg` và `deform.meshVsLbsW` (mục dưới) với T02/T03 ở cả hai tỷ lệ.

**Rủi ro:** lưới và digest tranh đổi, nên `landmark.imagePx` và số tam giác MESH_FLIP/COLLAPSE đổi. Đặc biệt mốc khuỷu chibi 2,23 px có thể tốt lên hoặc xấu đi. Các test đang ghi cứng số (35 tam giác lật, 7 phiếu…) phải xem lại theo kết quả thật, không được chỉnh để qua.

### A3. Vạch sáng mảnh cắt ngang nét (thấy rõ ở 1080p, mọi nét cong). Lỗi bộ tô nét

**Nguyên nhân gốc:** `push_stroke_path` (`hybrid_final.rs:750-818`) chỉ thêm đĩa ở đỉnh có góc quay > `TURN_DISC_DEG = 10°` (dòng 75, 814). Với góc quay 1–10°, phía lồi của hai hình thang liền nhau để hở một khe hình nêm, rộng khoảng (w/2)·θ.

**Tái hiện bằng tiny-skia**, cung tròn, w = 16,88. Độ phủ nhỏ nhất bên trong thân nét (|d − R| ≤ 0,4w):

| Góc quay mỗi đỉnh | Độ phủ nhỏ nhất | Số điểm có độ phủ < 0,9 |
|---|---|---|
| 1,53° | 191/255 | 293 |
| 3,82° | 127/255 | 165 |
| 4,58° | 96/255 | 187 |
| 7,64° | 32/255 | 15 |
| Đặt đĩa ở **mọi** đỉnh | 255/255 | 0 |

Trên tranh thật: các nét ngoài của tay Lan ở khung 47 có 32–67 đỉnh có góc quay trong (1°, 10°]; `sleeve.cap` có 67/69 đỉnh như vậy.

**Vì sao không bắt:** test `stroke_union_has_no_holes_where_segments_overlap` chỉ thử chữ V gấp lớn, nơi đã có đĩa. Không phép kiểm nào đo độ phủ mực trong thân nét.

**Sửa:** ở mỗi đỉnh trong có góc quay > 0, thêm tam giác nêm (b, b + nₖ·wₖ/2, b + nₖ₊₁·wₖ/2) ở phía lồi, hoặc đặt đĩa ở mọi đỉnh. Tăng `FINAL_RENDER_VERSION` lên `hybrid-final@3`.

**Test đề xuất:** cung R = 60, bước 4, w = 16,88; mọi điểm cách tâm nét ≤ 0,4w phải có độ phủ ≥ 0,99. Code hiện tại sẽ trượt test này (127/255).

**Rủi ro:** pixel đổi, nên phải tạo lại ảnh bằng chứng, và câu "trùng byte" trong `M2-ket-qua.md` mục 3 cần ghi lại.

### A4. Mép mảng tô mờ khi phóng to

**Nguyên nhân gốc:** mảng tô là raster ở độ phân giải canvas, lấy mẫu song tuyến (`hybrid_final.rs:177-205`, `warp_layer`). Ở T03 s02, tỷ lệ phóng `max(along, perp)`:

| Độ phân giải | chibi | dài |
|---|---|---|
| 1080p | 3,375 | — |
| 540p | 1,69 | 1,35 |

Ở s01 là 0,77 / 0,61 (chibi / dài), không phóng. Mép không có nét che sẽ mờ khoảng 3 px ở 1080p. Không phép kiểm nào xét chuyện này; SPEC 446 yêu cầu "kiểm lại khi thu về kích thước phát".

**Sửa:**
- phép kiểm ART_UPSCALE, mức review;
- với tranh sinh bằng mã thì raster ở `reference_height_px` lớn hơn, hoặc theo cỡ xuất.

### A5. Một vạch ngang cắt qua mặt ở mọi ảnh, mép tóc mái không có nét. Lỗi dữ liệu tranh

**Nguyên nhân:** `art.rs:1096-1099`, `let fringe = hull(&fringe);`. Nét `hair.front.outline` được vẽ theo **bao lồi**, tức một dây cung ngang qua trán. Trong khi đó mảng tô là đa giác lõm: mái chéo, có khía ngôi, và có tam giác "clear" mảnh ở ngôi tóc.

**Số đo:** nguyên mẫu đo được đoạn mép tóc không có nét dài 311 px (69w) ở T03 chibi s01 khung 39, 408–414 px ở T02 chibi, 141 px (35w) ở T02 dài. Xem `h39.png`.

**Sửa:** vẽ nét theo chính `fringe` (đa giác lõm), và thêm nét cho khe ngôi. Mặt nạ thì vẫn dùng bao lồi được.

### A6. Cổ không có nét; ở T02 chibi cổ che mất mép trên của áo

**Nguyên nhân:** `art.rs:1022-1033` tô một hình thang da từ mốc `chest` lên tới tâm đầu, nhưng không có nét hai bên. Khi đầu được xếp lớp trên thân, cổ đè lên mép trên của áo.

**Số đo:**
- hai bên cổ, ở `skin.face`: 154–187 px (9–11w) ở 1080p khung 47; 91 px (9,1w) ở 540p;
- mép áo `shirt` ở T02 chibi 3/4 và side: 95–115 px (16–19w), khung 27–28. Xem `t02c28.png`.

**Sửa:** thêm nét hai bên cổ, và cho cổ bắt đầu từ mép trên của thân (hoặc nằm dưới lớp áo).

### A7. Các ảnh khác

- **T02 chibi 3/4 khung 21** (`t02c21.png`): nắm tay có vạch sáng giữa các ngón (A3), đầu ống tay hở (A1, 3,9–5,0w).
- **T03 dài s02:** cùng lỗi A1 ở cả hai người.
- **T02 dài side:** 5,0w ở `arm.R`.
- Vòng tóc sau lệch tạo viền đôi ở đầu: có vẻ là chủ ý của tranh thử. Ghi lại để người duyệt xem, không xếp vào lỗi.

## Phép kiểm ảnh cuối đề xuất

Các ngưỡng đều lấy từ SPEC (0,5w, 15°) hoặc là giá trị khởi điểm. Không nới ngưỡng nào hiện có.

| Mã / số đo | Đặt ở đâu và đo thế nào | Ngưỡng | Số đo hiện tại |
|---|---|---|---|
| **FILL_EDGE_UNINKED** `fill.uninkedRunW` | Cuối `render_with`, sau khi ghép. (1) Điểm biên của mã vùng: lân cận 4 hướng khác mã vùng, bỏ mép khung ảnh; coi các bề mặt cùng thực thể và cùng `surface` là một vùng (SPEC 440). (2) Bỏ điểm cách mực cuối (alpha ≥ 0,5) không quá r = max(1,5 px; 0,25w), tính bằng biến đổi khoảng cách 2 lượt. (3) Lấy đoạn liền 8 hướng dài nhất, chia cho w của bề mặt. Mức review (SPEC 713). Chỉ miễn khi dữ liệu tranh khai báo cạnh hở và có người duyệt (nét đen thưa, SPEC 424). | 0,5w | Đầu ống tay 1,5–2,2w (540p và 1080p), cổ 9–11w, tóc 35–69w, áo T02 16–19w. 0 báo nhầm trên 5 bản dựng; T03 dài chưa chạy |
| **INK_RASTER_GAP** `ink.bodyHole` | Trên `surf.ink`, trước khi nhân mặt nạ. Với mỗi mẫu nét và mỗi trung điểm đoạn, lấy mẫu song tuyến tại p ± 0,4w·n. Giá trị = 1 − độ phủ nhỏ nhất. | 0,05 | Tái hiện: tới 0,87 |
| **INK_KINK** `ink.kinkDeg` (thuộc INK_CONTINUITY) | Với mỗi nét đã biến dạng: góc quay trên cửa sổ khoảng ±1w độ dài cung, trừ góc tương ứng ở tranh nghỉ, nên góc nhọn có chủ ý tự bị trừ đi. Mối nối do INK_TANGENT lo. | 15° (SPEC 706) | Gãy từng mẫu: chibi 24,6°; còn 2,9° nếu biến dạng trơn |
| `deform.meshVsLbsW` (thuộc DEFORMATION) | Lấy max của \|mẫu bám lưới − LBS trực tiếp\| / w: kiểm lưới có đủ mịn không. | 0,25w (khởi điểm) | 0,60w |
| **ART_UPSCALE** `art.upscale` | max(along, perp) của các `FrameMap`. Mức review. | 1,0 | s02: 1,69 (chibi 540p), 3,375 (1080p), 1,35 (dài) |
| Cổ tay | `JointLimit` cổ tay trong IK_REACH, cộng PoseDomain cổ tay cho tranh bàn tay | khoảng 80° (cần duyệt) | 96–116° |

Đề xuất "độ lệch pháp tuyến bậc hai" trong yêu cầu đo được 1,68 px = 0,10w: quá nhỏ so với w để đặt ngưỡng tách bạch. Đo theo góc tiếp tuyến trên cửa sổ khoảng 1w tách tốt hơn. Ở Minh, nét trơn chỉ có 5–8°; ở Lan, nét gợn có 23°.

## (b) Test còn thiếu

### RENDER_FAILED

Đọc mã thấy thêm **hai lỗi** ngoài chuyện thiếu test:
1. `render_many` (`hybrid_final.rs:1373-1434`): khi một luồng panic, vector `done` của luồng đó mất theo. Vì thế **mọi** khung của luồng (t, t+n, …), kể cả khung đã dựng xong, đều bị báo RENDER_FAILED.
2. `hybrid.rs:1678-1712` vẫn ghi ảnh rỗng, sự kiện và `digests.json` của khung lỗi vào cache. Lần chạy sau trúng cache nên không bao giờ dựng lại; lỗi vẫn được báo, nhưng bị "dính" mãi.

**Đề xuất:**
- Tách hàm nội bộ `render_many_with(items, threads, f: impl Fn(usize) -> (FrameImages, Vec<PixelEvent>) + Sync)`, bọc `catch_unwind(AssertUnwindSafe(..))` quanh **từng khung**.
- Unit test trong `hybrid_final::tests`: 10 khung, 3 luồng, closure panic ở khung 4.
  - Chỉ khung 4 được có RENDER_FAILED.
  - Các khung khác phải trùng byte với lần chạy không panic.
  - Với code hiện tại, test này trượt: khung 1/4/7 đều lỗi.
- Ở CLI: không ghi cache cho khung có RENDER_FAILED. Thêm unit test cho một hàm `cacheable(events)`. Nếu cần test đầu-cuối thì thêm tham số hook nội bộ cho hàm render (không dùng biến môi trường trong bản release). Test kiểm `status` FAILED, `next` có RENDER_FAILED, exit code là blocked.

### Nháy quanh ngưỡng

Đã có test cho góc tư thế và góc nhìn: `pose_oscillating_around_threshold_does_not_flicker`, `view_oscillating_around_domain_edge_keeps_view`. Còn thiếu:

1. **Phía gập** (`select.rs:475`, ngưỡng 20° + `POSE_HYSTERESIS_DEG` = 3°):
   - Unit test `pose_fit` trong `select.rs` (hàm private), dạng bảng: |bend| ∈ {19,9; 20,0; 22,9; 23,0} × margin ∈ {0; 3}, kiểm `bend_ok` mong đợi.
   - Test tích hợp trong `view_select.rs`, thêm helper `set_bend(frames, actor, "elbow.R", deg)`: quay pixel ảnh của `wrist.R` quanh `elbow.R`, giữ nguyên độ dài.
   - Ca đạt: đúng phía +30° → sai phía, dao động 19 ↔ 22,5°. Kỳ vọng: tranh không đổi, `regionSwitchesInWindow` ≤ 1, không SELECTION_FLICKER, không BEND_SIDE_MISMATCH.
   - Ca hỏng: nhảy 10 ↔ 40° → BEND_SIDE_MISMATCH chặn.
2. **Ngón trước/sau hộp** (`order.rs:255-262`):
   - band = 0,005·min(`height_m`) (`DEPTH_DEADBAND_RATIO` = 0,01, nhân 0,5).
   - Trên T03, sửa độ sâu tâm hộp hoặc `source_at.depth` sao cho margin đi theo dãy: +1·band → dao động −1,5 ↔ −0,5 band (phải giữ "trước") → −2,5 band (đổi sang "sau") → dao động −0,5 ↔ −0,1 band (phải giữ "sau") → +0,1 band (đổi lại "trước").
   - Kiểm `FingerRule.fingers_front` có đúng 2 lần đổi, và vị trí lớp ngón so với hộp khớp với cờ đó.
   - Kiểm thêm: đoạn con bắt đầu giữa dải trễ cho kết quả trùng lần chạy cả take, nhờ trạng thái `#fingers/...` trong `SelectionState.depths`. Đáng kiểm vì ngưỡng khởi đầu `None` (−band) khác hai ngưỡng có trạng thái.
3. **Miền riêng của tranh** (`drawing_covers`): pitch hộp dao động 14 ↔ 16° quanh biên 15° → giữ nguyên tranh.
4. **Cửa sổ hình bù** k(θ) quanh a0: không có hình bù nào bật/tắt mỗi khung.

### Đoạn con bắt đầu ở khung xương suy biến

Test trong `studio-renderer/tests/hybrid_final_m2.rs`:
- Lập kế hoạch từ khung chiếu gốc, rồi trong các `ShotFrame` đưa vào `pose_frames*`, đặt pixel `wrist.R` = `elbow.R` + (0,2; 0,1) ở khung k..k+2 (k = 20). Như vậy |ảnh| < `DEGENERATE_PX` = 0,5.
- So sánh `full = pose_frames(cả shot)`, `sub = pose_frames_from(warmup = [đầu shot..k), items = [k..])`, `cold = pose_frames([k..])`.
- Kỳ vọng:
  - `sub` ở khung k có `frames[1].degenerate == true`, `image_u` trùng `full`, và PNG của `render_frame` trùng byte;
  - `cold` phải lệch `image_u` > 1°, để chứng minh test thực sự đi qua nhánh suy biến.
- Unit test trong `hybrid.rs`: `frame_cache_key` ở khung k phải khác nhau khi hướng cẳng tay ở khung k−1 khác nhau. Hàm này private, nên test đặt trong module.
- Nếu muốn test cả CLI: thêm biến thể fixture có máy nhìn dọc cẳng tay, rồi so `--frames k` với dựng cả shot.

## Lệnh và trạng thái

- `cargo build --release -p studio-mcp`: không có gì đổi (0,3 s).
- `cargo test --workspace --features studio-core/schema`: **NOT_RUN**. Không sửa repo nên không có gì để kiểm.
- `bash tools/smoke/run.sh`: **NOT_RUN**, cùng lý do.
- `pnpm --filter desktop typecheck`: **NOT_RUN**, binding không đổi.
- Nguyên mẫu FILL_EDGE_UNINKED trên T03 dài: **NOT_RUN**. Tôi gọi sai tên take; tên đúng là `t03-ink_tall@1`.
- Mọi số đo ở đây là trên bản xem thử với tranh nháp, chưa có người duyệt.