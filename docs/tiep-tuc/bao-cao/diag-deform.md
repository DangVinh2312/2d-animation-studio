# Báo cáo chẩn đoán diag-deform (workflow cổng M2, 09.12.2026)

# Chẩn đoán biến dạng T02 (M2): lật lưới, lệch mốc, phía gập, gãy tiếp tuyến

Tôi không sửa tệp nào trong repo. Tôi đã tái hiện cả 4 tổ hợp T02 bằng CLI release (960×540, preview, 48 khung). Kết quả trùng với báo cáo nghiệm thu: dài side 35 tam giác lật ở chân, chibi side 15; chibi 3/4 lệch mốc 2,231 px @28; chibi side 2,275 px; BEND_SIDE_MISMATCH 27–33; INK_TANGENT 168,07 / 179,51 / 153,95 / 179,63°.

Để đo sâu hơn, tôi viết công cụ riêng đặt trong scratchpad, liên kết thư viện `studio-hybrid` / `studio-renderer` theo đường dẫn. Nó chạy đúng chuỗi giải → chiếu → `plan_view_raw` → `prepare_art` → `pose_frames_from` như lệnh `render`, rồi xuất số liệu cho từng khung, tam giác, đỉnh và mẫu nét.
- Mã: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-tool/src/main.rs`, `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-tool/src/bin/exp.rs`, `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-tool/src/bin/rest.rs`.
- Dữ liệu: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-t02/*.jsonl`.
- Ảnh cắt: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-t02/crop-*.png`.
- Ở các thử nghiệm "chia lại lưới" và "đổi dải khớp", `exp.rs` dùng một **bản sao** của `mesh::weights_with` có tham số hóa dải khớp. Đó là số đo thử, chưa phải mã đã sửa.

Tất cả số đo dưới đây dùng **tranh thử do dự án sở hữu, chưa duyệt mỹ thuật**, ở mục đích xem thử.

---

## Tóm tắt nguyên nhân gốc

| Lỗi | Ở đâu | Nguyên nhân gốc | Thuật toán hay thiếu tranh |
|---|---|---|---|
| (a) MESH_FLIP chân | dài side 35 tam giác, chibi side 15, **mọi khung** | Tranh `legs.q` vẽ hai chân trong **một lớp tô, một lưới tự động**. Hai chuỗi khung L/R không nối nhau nên trọng số cứng theo đoạn gần nhất. Lưới bắc qua khe giữa hai chân (giãn 1 ô). Ở yaw 50° (vẫn trong miền [15, 55] của tranh), khoảng cách hai hông trên ảnh co hơn một ô lưới, nên dải tam giác ở đường nối bị lộn. | Cả hai: thuật toán lưới vi phạm SPEC 462 ("ràng buộc biên và lỗ", "cấm truyền trọng số qua khe"), và dữ liệu gộp hai chân một tranh |
| (b1) MESH_FLIP @20 chibi 3/4 | tranh `straight`, gập 3D 94,9°, ảnh −98° | Cùng cơ chế với (d): LBS gấp mép lõm | Như (d) |
| (b2) MESH_FLIP 26–34 (3/4), 26–36 (side) | tranh `q.bent` | Cẳng tay chĩa thẳng vào máy (tỷ lệ dọc trục ρ 0,31–0,39; yaw tay −20…+15°, pitch 30–55°). Tranh vẽ gập 141° trên canvas bị ép "duỗi" thêm 79–189°. Tranh vẫn được chọn vì miền tranh khai quá rộng (yaw [−40, 55], pitch [−75, 75]), và bộ chọn không có cổng chặn theo chênh góc gập 2D. | Chủ yếu thiếu tranh (gập sâu cẳng tay hướng máy; gập nhìn từ phía trong). Phụ: bộ chọn thiếu cổng chênh góc gập 2D |
| (b3) IMAGE_ANCHOR_ERROR elbow.R 2,23 / 2,28 px | cùng các khung (b2) | Mốc nội suy trọng tâm trong một ô 12 px nằm giữa dải khớp, nơi hai phép affine lệch nhau khoảng 140°. LBS giải tích lệch 0,00 px; lỗi do lưới tuyến tính từng mảnh. | Thuật toán (lưới đều, SPEC "tăng mật độ ở chỗ uốn"), bị (b2) khuếch đại |
| (c) BEND_SIDE_MISMATCH 27–33 | chibi side | Máy đã vượt qua mặt phẳng gập của tay (yaw tay −15,6…−19,9°), nên trên ảnh tay gập ngược phía: +41…+49° so với bendSign −1. Phát hiện này **đúng**. | Thiếu tranh (không có tranh bendSign +1; gương bị cấm) |
| (d) INK_TANGENT 168–180° ở mối `elbow.front` của `straight` | mọi tổ hợp | Mép lõm của khuỷu bị LBS **gấp thật** (đạo hàm âm). Nét viền chạy qua tam giác lật. Bắt đầu gấp ở khoảng 99° (dài) và 65° (chibi) góc gập trên ảnh; vượt 15° từ khoảng 34° (dài) và 23° (chibi). | Chủ yếu thiếu tranh "gập vừa" (miền `straight` [0, 100] quá rộng). Phụ: dải khớp không tính bề dày chi; hình bù chỉ có phía lồi. **Mối không khai sai loại.** |

---

## (a) MESH_FLIP chân `lan.legs.q` ở máy side

**Bằng chứng** (tall, elbow-side, khung 0; mọi khung giống nhau vì chân đứng yên):
- Khung xương 2D:
  - `hip.L`: O = (501,0; 371,0), o = (166,7; 44,7)
  - `hip.R`: O = (459,0; 379,7), o = (95,3; 44,7)
  - perp = 0,75; ρ ≈ 1,0
- Khoảng cách hai hông:
  - trên ảnh: 42,0 px;
  - trên canvas × perp: 71,5 × 0,75 = 53,6 px;
  - hụt 11,6 px ảnh, tức 15,5 px canvas, lớn hơn cạnh ô 12.
- Tam giác lật chạy theo cột x = 120–144 của canvas, y = 48–276, từ đáy chậu tới gối. Ví dụ t88: đỉnh (120, 48) thuộc `hip.R` = 1 nằm ở ảnh x = 477,6, còn đỉnh (132, 48) thuộc `hip.L` = 1 nằm ở x = 475,0. Thứ tự hai đỉnh bị đảo, tỷ lệ diện tích −0,148 dọc cả cột. Ở gối có trộn hip/knee nên tới −0,17.
- Chibi side giống hệt: hông cách 49,0 px trên ảnh so với 67,2 × 0,938 = 63,0 px; 15 tam giác thấy được bị lật.
- Ở cảnh 3/4 (yaw 35°, đúng yaw đã vẽ), khoảng cách khớp (52,6 so với 52,2), nên không lật trong khung hình.
- Ngưỡng ước tính: 71,5·(1 − cos ψ / cos 35°) > 12, tức ψ > khoảng 47°. Tranh `body.q` tự khai đúng tới 55°, nên **dải 47–55° của miền chính nó luôn lật**.

**Dòng mã liên quan:**
- `fixture/art.rs` `legs_region` (954–994): một lớp `pants`, hai bao lồi, mặt nạ là `hull(all)`, 4 khung không nối nhau.
- `art/mesh.rs`:
  - `auto_mesh` "Giãn 1 ô" (dòng 261) làm lưới bắc qua khe giữa hai chân;
  - `weights_with` (dòng 83) chỉ trộn giữa hai khung liên tiếp, nên đường nối L/R là trọng số cứng, không có độ mềm nào.

**Thử nghiệm** (`exp legs`): tách tranh theo đa giác `leg.{L,R}.outline`, mỗi chân một lưới với khung riêng. Kết quả **0 tam giác lật**, tỷ lệ diện tích nhỏ nhất 0,531 (dài) và 0,836 (chibi), so với −0,168 / −0,158 khi gộp.

**Vấn đề tiềm ẩn cùng gốc** (chưa thành lỗi): ở `lan.legs.side`, mốc L và R trùng nhau trên canvas (hip 81; 44,7 cả hai). Vì `weights_with` chọn khung đầu khi hòa, mọi đỉnh gán về chuỗi L. Khi máy rời 90° hoặc khi đi bộ (T01), chân R sẽ đi theo xương chân L.

**Đề xuất sửa:**
1. **Dữ liệu, chính.** Trong `fixture/art.rs`, tách `legs` thành hai tranh vùng `leg.L` và `leg.R`, cùng bề mặt `pants`. Mỗi tranh chỉ có điểm ảnh, nét `leg.X.outline` và khung của chân đó; mốc chân kia bỏ hoặc giữ làm tham chiếu. Sửa `art_views` để `body.q` và `body.side` có `visible = ["leg.L", "leg.R", "torso"]`. Thứ tự chân gần/xa đi theo độ sâu như các vùng khác. Không cần đổi mô hình.
   - Phương án khác: gắn khung theo lớp (`DrawingLayer` có danh sách khung riêng, mỗi lớp một lưới con). Cách này đổi mô hình và binding TS nên phải chạy typecheck.
2. **Thuật toán, phòng ngừa.** Thêm kiểm tĩnh lúc nhập hoặc `validate` (mức review): một tranh có từ hai thành phần chuỗi khung không nối nhau mà lưới tự động lại liên thông → báo lỗi. Ước lượng thêm độ hụt cho phép là cellPx / khoảng cách giữa hai chuỗi trên canvas, đối chiếu với miền yaw. Như vậy lỗi dữ liệu kiểu này bị bắt từ lúc nhập.
   - Không nên chỉ cắt lưới tại đường nối (nhân đôi đỉnh) trong một tranh. Khi đó điểm ảnh và nét của chân này nằm trong ô gán cho chân kia sẽ bị kéo lệch tới 11,6 px.

**Cách kiểm sau sửa:**
- `hybrid render --scene elbow-side` ở cả hai tỷ lệ: `deform.flipped` = 0 cho vùng chân.
- Thêm test cho yaw 55° (biên miền).
- Test `hybrid_select_cli.rs:147` đang mong tên phiếu `need-…-legs-…`, phải cập nhật theo vùng mới.

**Rủi ro:**
- Đổi điểm ảnh của T02 và T03 (cả hai nhân vật dùng tranh chân), nên phải tăng `FINAL_RENDER_VERSION` và chụp lại ảnh bằng chứng.
- Thêm một cặp lớp chân gần/xa vào thứ tự lớp, nên phải kiểm LAYER_ORDER và `layer.depthExcessH`.

---

## (b) Chibi: MESH_FLIP @20 / @26–36 và IMAGE_ANCHOR_ERROR elbow.R

### b1. @20 (3/4): đây là cơ chế (d)

Tranh `straight` ở gập 94,9°, góc gập ảnh −98°. Tranh này vẫn được dùng tới 100° vì miền `[0, 100]`. Ngoài ra hình bù `elbow.deep` có `replacement` trỏ sang tranh gập, nhưng nó chỉ được xét khi **đã duyệt** (`select.rs:927`), nên ở preview chưa chuyển sang tranh gập từ 85°.

### b2. @26–36: tranh gập bị ép "duỗi"

Góc giữa hai khung, so trên ảnh và trên canvas (canvas của `q.bent` = −141°); "Δ" là số độ tranh bị ép xoay thêm:

| Tổ hợp | Khung | Ảnh | Δ | Tam giác lật thấy được | Lệch mốc khuỷu (lưới) |
|---|---|---|---|---|---|
| dài 3/4 | 23–40 | −98…−132° | ≤ 42° | 0 | ≤ 0,56 |
| dài side | 23–37 | — | ≤ 61° | 0 | ≤ 0,80 |
| chibi 3/4 | 26 / 27 / 28 / 32 / 34 | −62 / −13 / +1 / −40 / −80° | 79 / 128 / 142 / 101 / 61° | 1 / 8 / 10 / 3 / 0 | 1,69 / 2,17 / **2,23** / 1,97 / 1,44 |
| chibi side | 26 / 28 / 32 | +1 / +49 / +28° | 142 / 189 / 169° | 9 / 10 / 11 | 2,25 / 2,26 / 2,27 |

- Ở các khung này: ρ cẳng tay 0,31–0,39 (chibi 3/4), 0,34–0,57 (chibi side). Yaw tay −19,9…+15°, pitch tay 29–55°.
- Cơ chế: hướng máy về tay (0, 0,85, 0,53) gần song song với cẳng tay ở 125° (0, 0,82, 0,57). Tức là **cẳng tay chĩa thẳng vào máy**, mặt phẳng gập bị nhìn ngang mép.
- Bộ chọn chỉ xét:
  - gập 3D 110–127°, nằm trong [85, 150];
  - yaw tay, nằm trong [−40, 55];
  - pitch, nằm trong [−75, 75] (tranh thực ra vẽ ở pitch 0);
  - phía gập, chỉ khi |góc gập ảnh| ≥ 20° + trễ (`select.rs:463–480`, `BEND_SIGN_MIN_DEG` dòng 62).
- Ở chibi 3/4, góc gập ảnh trong khoảng −13…+1°, quá nhỏ để báo gì, nên tranh gập bị xoay 128–142° trên lưới mà không có cảnh báo trước.
- Xem `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-t02/crop-chibi3q-f28.png`: tay áo nhăn, viền gãy vụn quanh khuỷu.
- Vì sao chibi bị còn tỷ lệ dài thì không: với chibi, tay phải đưa xa hơn ra trước để bàn tay qua được cái đầu to. Thân tay xoay, nên yaw tay đi qua khoảng 0. Ở tỷ lệ dài, yaw tay giữ trong 37–58°.

### b3. IMAGE_ANCHOR_ERROR

- Khung 28 chibi 3/4: mốc `elbow.R` nằm trong tam giác 218, tọa độ trọng tâm (0,413; 0,511; 0,076).
- Trọng số `shoulder` của ba đỉnh là 0,751 / 0,338 / 0,202. Hai affine `shoulder.R` và `elbow.R` lệch nhau khoảng 140°.
- Nội suy tuyến tính cho (454,90; 279,01), đích là (452,88; 278,06): lệch **2,23 px**. LBS giải tích lệch 0,00 px.

Thử chia lại lưới (`exp arm`, bỏ hình bù để so cùng điều kiện; gốc 12 / 0,3 khớp số đo render):

| Cấu hình (ô, dải) | Lệch mốc khuỷu, chibi | Tam giác lật thấy được |
|---|---|---|
| 12, 0,3 (gốc) | 2,23–2,27 | 9–11 |
| 6, 0,3 | 0,52–0,56 | 12–18 |
| 4, 0,3 | 0,20–0,24 | 22–28 |

**Lưới mịn chữa lệch mốc nhưng không chữa lật** (lưới mịn còn làm lộ thêm nếp gấp). Nghĩa là lật ở (b2) là gấp của chính ánh xạ LBS, không phải lỗi rời rạc hóa.
- Ước lượng gấp: tan(|Δ|/2) > b / (1,5·r). Với tranh gập chibi: b = 0,3 × 66,4 = 19,9 px, r ≈ 27,9 px, nên gấp khi Δ > khoảng 51°. Với tỷ lệ dài là Δ > khoảng 83°, khớp với việc dài không lật ở Δ ≤ 61°.

### Đề xuất sửa (b)

1. **Thiếu tranh thử, gốc chính.** Trong `fixture/art.rs` thêm cho tay gần:
   - tranh **gập sâu, cẳng tay hướng máy**: vẽ ở yaw tay ≈ 0°, pitch ≈ 30–40°, cẳng tay co ngắn và che bắp tay. SPEC: "cẳng tay che bắp tay … chuyển sang hình gập sâu và lớp che mới";
   - tranh **gập nhìn từ phía trong** (yaw tay ≈ −20°, bendSign +1).
   - Điều kiện: `ArtCamera` (dòng 137) hiện **không có pitch**. Phải thêm pitch vào `project`/`direction` thì mới sinh được hai tranh này.
2. **Khai miền đúng.** Tranh `*.bent` cần miền riêng (`DrawingDomain.yaw_deg/pitch_deg`) hẹp, chỉ phủ chỗ nó biểu diễn được. Ví dụ `q.bent` yaw khoảng [15, 55], pitch khoảng [−25, 25], thay vì kế thừa miền góc `arm.R.q` [−40, 55] / [−75, 75] (`art_views`, dòng 224–253). Cách này **siết** miền, không nới. Thiếu tranh thì chỗ đó ra NEED_DRAWING và có phiếu.
3. **Thuật toán chọn tranh.** Ở `select.rs` `pose_fit`, thêm phép so góc gập 2D:
   - Δ = góc gập trên ảnh (đã có trong `s.bends`) trừ góc giữa hai khung của tranh trên canvas.
   - Δ vượt giới hạn suy ra từ bộ biến dạng, 2·atan(b / (1,5·r_khớp)) tính từ chính tranh, thì coi là ngoài miền: NEED_DRAWING kèm phiếu, thay vì biến dạng ra hình gãy.
   - Đây là cổng mới, chặt hơn, không nới ngưỡng nào. Nó đúng SPEC: "Ngoài vùng có mẫu, trả NEED_DRAWING".
4. **Thuật toán lưới.** Trong `mesh::auto_mesh`, chia ô dày lên (≤ 6 px, hoặc 4 px) trong dải khớp, đúng SPEC 462 "tăng mật độ ở chỗ uốn". Đo được: lệch mốc 2,23 → 0,54 px (ô 6), thấp hơn ngưỡng 1,76.
   - Đây là sửa đo đúng chỗ điểm ảnh, không giấu lỗi. Nhưng **riêng nó không làm T02 chibi qua cổng**; phải kèm mục 1–3.
   - Lưu ý: hình bù dùng chỉ số `vertex:i` sinh sau lưới (`fixture/art.rs` 1488–1531), nên đổi lưới phải sinh lại hình bù. Tranh nhập ngoài có `mesh.kind = auto` cũng đổi chỉ số đỉnh, nên cần đánh phiên bản thuật toán lưới.

**Cách kiểm:**
- Render chibi 3/4 và side: khung 26–36 ra NEED_DRAWING (sau mục 2–3) hoặc dùng tranh mới (sau mục 1).
- `deform.flipped` = 0; `landmark.imagePx` ≤ 1,76 / 1,80.
- Thêm test: chọn tranh khi cẳng tay hướng máy phải ra NEED_DRAWING khi thiếu tranh.

**Rủi ro:**
- Thêm tranh làm đổi bộ chọn (trễ, thứ tự ưu tiên) và đổi các test `view_select.rs`.
- Cổng Δ cần giới hạn tính từ tranh. Nếu lấy hằng số cố định thì phải ghi rõ nguồn gốc (dữ liệu dài: không lật tới Δ = 61°).
- Lưới dày làm tăng số tam giác cục bộ khoảng 4 lần trong dải khớp, nên thời gian dựng tăng.

---

## (c) BEND_SIDE_MISMATCH khung 27–33, chibi side

- Góc gập ảnh: +41 @27, +49 @28, +48, +45, +39, +28 @32, +12 @33. bendSign của mọi tranh tay gần là −1. Khung 26 (+1°) và 34 (−12°) dưới 20° nên không báo.
- Yaw tay −15,6…−19,9°, nghĩa là máy đã sang phía bên kia mặt phẳng gập. Mặt phẳng đó ứng với yaw 0 của tư thế chuẩn tranh: bản lề +X.
- Phép kiểm **đúng**, không phải lỗi thuật toán.
- Gốc: miền `arm.R.q` [−40, 55] (`art_views`) hứa phủ cả phía yaw âm, nhưng chỉ có tranh vẽ ở yaw 35 và 90 với bendSign −1. Gương bị cấm (`MirrorPolicy::Forbid`), mà gương thì cũng đổi tay thuận nên không phải lời giải.
- Sửa: như (b) mục 1–2, tức thêm tranh gập bendSign +1 nhìn từ phía trong và thu miền của tranh gập hiện có.
- **Không** đổi bendSign hay đổi luật gương để qua cổng.

---

## (d) INK_TANGENT 168–180° ở mối Smooth `elbow.front` của tranh `straight`

`elbow.front` là mép lõm khi gập (`plus_front`, `fixture/art.rs` 760–775).

**Bằng chứng** (dài 3/4, khung 21, gập 3D 92,7°, ảnh −101°):
- Nét `sleeve.front.upper`, mẫu k136–k142, nằm trong t216 (tỷ lệ diện tích **−0,030**, không tính là "thấy được"). Ảnh của nó đi lùi (−0,1; +0,23) mỗi bước.
- Nét `sleeve.front.lower`, mẫu k2–k8, nằm trong t230 (**−0,067**). Đi lùi (−0,22; −0,23) mỗi bước, ngược hẳn hướng của k0–k1.
- Nét viền chạy dọc canvas x = 90,8, đúng giữa một cột ô 12 px nửa trong nửa ngoài vùng tô. Nó đi xen kẽ qua tam giác thấy được (t217, t231) và tam giác không thấy được (t216, t230).
- Vậy nét bị **gấp ngược khoảng 1,3 px**, và phép đo dây cung ≥ 1w ở `ink.rs` `deformed_tip` đọc ra 168°.
- Ảnh `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-t02/crop-tall3q-f21.png` cho thấy điểm nhọn và nét đứt ở mép trong khuỷu.

Góc gập ảnh lúc `elbow.front` vượt 15°:

| Tổ hợp | Mốc |
|---|---|
| dài 3/4 | −34° (14,8°), −43° (23,3°) |
| dài side | −35° (14,7°) |
| chibi 3/4 | −23° (17,1°) |
| chibi side | −23° (16,5°) |

Tới −92…−107° thì đạt 150–180°.

Ngưỡng gấp giải tích: smoothstep dốc nhất 1,5/(2b), nên gấp khi tan(θ/2) > b / (1,5·r):

| Tỷ lệ | Xương ngắn L | b = 0,3·L | r (= 0,5(ru + rf)) | r/b | θ* |
|---|---|---|---|---|---|
| dài | 131,5 | 39,5 | 22,3 | 0,56 | ≈ 99° |
| chibi | 89,4 | 26,8 | 27,9 (girth 1,25) | 1,04 | ≈ 65° |

Khớp với số đo. Chibi gãy sớm vì chi to hơn so với dải khớp.

**Thử nghiệm** (`exp arm`, khung 21 dài 3/4; chibi khung 4):

| Cấu hình | elbow.front |
|---|---|
| ô 12 / 6 / 4, dải 0,3 | 168 / 163 / 164° — **lưới mịn không giúp** |
| ô 12, dải 0,45 | 114° |
| ô 6, dải 0,6 | 68° |
| chibi khung 4 (ảnh −31°), dải 0,6 | 8° (so với 26° ở 0,3) |

Vậy đây là gấp của LBS, phụ thuộc tỷ lệ bề dày chi so với dải khớp. Riêng dải rộng không đủ cho góc gập ảnh trên khoảng 45°.

**Mối có khai sai loại không?** Không.
- Đo ở hình nghỉ (`rest`): `straight` có `elbow.front` = 0,0°, tức đúng là G1.
- 168° là nếp gấp thật của lưới, không phải góc nhọn cố ý. Đổi sang `Corner` chỉ che nếp gấp, và là "đổi phân loại để qua cổng": không làm.

**Nguyên nhân gốc:**
1. **Thiếu tranh thử "gập vừa"**, mức SPEC liệt kê là "Khuỷu duỗi, gập vừa, gập sâu". `straight` phủ [0, 100], rộng quá khả năng của LBS.
2. Hình bù thử `elbow.bulge` chỉ dời đỉnh phía **lồi** (`fixture/art.rs` 1488–1515). Không có hình bù phía lõm, mà SPEC yêu cầu "co ngắn nếp ở phía lõm".
3. Dải khớp `JOINT_BAND_RATIO = 0,3` (`mesh.rs:25`) chỉ tỷ lệ theo độ dài xương, không theo bán kính chi.

**Đề xuất sửa:**
- **Dữ liệu:**
  - thêm tranh `arm.X.{q,side}.mid` vẽ ở gập khoảng 60–70°, miền khoảng [40, 105];
  - thu `straight` về khoảng [0, 55];
  - `mid` có `correctiveOf` là `straight`, và `bent` là bản thay thế của `mid`;
  - tùy chọn: thêm hình bù phía lõm vào bộ tranh thử, ghi rõ là tranh thử, chưa duyệt.
- **Thuật toán:** trong `mesh.rs` `weights_with`, đặt b = max(0,3·L_min, κ·r_khớp), với r_khớp là khoảng từ mốc khớp tới biên vùng tô theo pháp tuyến phân giác, đo từ alpha hoặc mặt nạ; κ khoảng 2; chặn b ≤ 0,5·L_min.
  - Ở cấu hình gần tương đương (dải 0,6), chibi ở góc gập ảnh ≤ 31° đạt 8–15°.
  - Kết hợp với tranh `mid` (|Δ| ≤ khoảng 30°), nhiều khả năng đạt ≤ 15°. **Chưa chứng minh; phải đo lại.**

**Cách kiểm:**
- Render 4 tổ hợp, theo dõi `ink.tangentDeg` của `elbow.*` theo từng khung.
- Kiểm `deform.areaLoss` và MESH_COLLAPSE (đang ở 0,024–0,068 trên `straight`, cùng gốc).
- Chạy lại T03 vì tranh tay dùng chung.

**Rủi ro:**
- Dải rộng làm tay "dẻo" hơn, mốc nội suy trong dải đổi. Phải đo lại IMAGE_ANCHOR và rung nét.
- Tranh `mid` thêm một lần chuyển tranh, nên phải kiểm trễ và nháy.

---

## Phát hiện phụ

1. **Phép kiểm MESH_FLIP bỏ sót tam giác mang nét.**
   - `prepare_art` (`hybrid_final.rs` khoảng dòng 271) chỉ coi tam giác là "thấy được" khi ≥ 4/7 điểm mẫu có alpha tô ≥ 128.
   - Tam giác dưới nét viền ở mép vùng tô (t216, t230 ở trên) lật mà không bị đếm. Tổng số lật ở dài 3/4 khung 7–22 là 1–6, nhưng số thấy được = 0.
   - Coi thêm tam giác có mẫu nét là thấy được thì khớp SPEC 464 và **chặt hơn**, không nới. Nhưng khi đó dài 3/4 (hiện REVIEW) sẽ ra FAILED cho tới khi sửa (d). Đề nghị người lead quyết.
2. **Tranh gập chibi ở hình nghỉ đã có `elbow.front` = 31,1° (q.bent) và 17,7° (side.bent).** Dài là 12,2° / 8,6°.
   - Nguyên nhân: đường cong mép trong quá gắt (bán kính khoảng 9 px so với w = 5), nên phép đo dây cung ≥ 1w ra số lớn dù nét G1.
   - Đây là lỗi dữ liệu thử của `arm_region` khi gập với girth 1,25. Nó cũng cho thấy phép đo dây cung có mức nền khác 0 trên nét cong (`cap.*` ở hình nghỉ 4,5–12,1°).
   - Không đề xuất trừ mức nền: như thế là nới phép đo.
3. **Hình bù thay thế chưa duyệt không được xét ở preview** (`select.rs:927`), trong khi hình bù dời đỉnh chưa duyệt vẫn được áp kèm ghi chú.
   - Hệ quả: `straight` bị dùng tới 100° thay vì nhường cho tranh gập từ 85°. Khung 20–22 (dài) và @20 (chibi) rơi vào chỗ gấp tệ nhất.
   - Không đề xuất đổi để qua cổng: chỉ dời vấn đề, và làm mờ ranh giới preview/export.
4. Mốc socket `toe.*` của tranh chân lệch khoảng 27–30 px vì bàn chân đi theo khung gối (không có khung cổ chân). IMAGE_ANCHOR không đo mốc này, và ở T02 nó nằm ngoài khung hình. Chưa kiểm kỹ.

## Thứ tự sửa đề xuất

1. Tách tranh chân. Sửa (a); thuần dữ liệu cộng một kiểm tĩnh.
2. Thêm pitch cho `ArtCamera`; thêm tranh gập hướng máy và tranh gập phía trong; thu miền tranh gập. Sửa (b2), (c).
3. Thêm cổng Δ góc gập 2D ở bộ chọn. Sửa (b2) theo hướng NEED_DRAWING khi thiếu tranh.
4. Thêm tranh `mid`; dải khớp theo bán kính chi. Sửa (d), (b1).
5. Chia ô dày trong dải khớp. Sửa (b3), giảm sai số mốc chung.
6. Quyết phát hiện phụ 1.

Sau mỗi bước, chạy lại 4 tổ hợp T02 và T03, rồi chụp lại ảnh bằng chứng.

## Phép kiểm

| Lệnh | Trạng thái |
|---|---|
| `cargo test --workspace --features studio-core/schema` | NOT_RUN (không sửa repo) |
| `pnpm --filter desktop typecheck` | NOT_RUN |
| `bash tools/smoke/run.sh` | NOT_RUN |
| `cargo build --release -p studio-mcp` | đã chạy, dùng binary sẵn có |
