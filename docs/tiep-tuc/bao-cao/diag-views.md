# Báo cáo chẩn đoán diag-views (workflow cổng M2, 09.12.2026)

# Chẩn đoán M2: góc nhìn thứ hai cho T03 và độ phủ bộ tranh thử

Đây chỉ là chẩn đoán, tôi không sửa tệp nào trong repo. Mọi thử nghiệm chạy bằng `target/release/studio-mcp` (bản release), xuất 960×540, trong `<scratchpad>/m2g-diag-qcam/` và `<scratchpad>/m2g-diag-cams/`. Tranh dùng là **tranh thử do dự án sở hữu, chưa duyệt mỹ thuật**, đánh giá ở mục đích xem thử (preview).

## 0. Kết luận ngắn

- **`--variant q-camera` cho s02 ra FAILED ở cả hai tỷ lệ mà không có phiếu NEED_DRAWING nào** (`needCount = 0`).
  - Lỗi chặn ở tỷ lệ dài: 11. Ở chibi: 7.
  - Gồm IMAGE_ANCHOR_ERROR ở chân (64,6 px dài, 75,3 px chibi) và ở góc hộp (36,6 / 54,9 px, ngưỡng 1 px). Tỷ lệ dài còn có MESH_FLIP.
  - Bộ chọn tranh không ra phiếu vì miền góc khai báo rộng hơn nhiều so với cái mà một tranh 2D biểu diễn đúng được. Vì vậy hệ thống **âm tính giả về độ phủ**.
- Test `q_camera_gives_the_second_shot_a_different_view_direction` (`crates/studio-mcp/tests/hybrid_select_cli.rs:254`) đang khẳng định `drawing-request` trả VALIDATED cho q-camera. Test này đang khóa cứng chính cái âm tính giả đó.
- Đổi sang **máy qua vai** (xoay ±55°, nâng 10°): nhân vật ở 3/4 trước rơi đúng góc chuẩn q (35°). Nhân vật ở 3/4 sau ra NEED_DRAWING đúng cho `head`, `torso`, `legs`: 3 phiếu cho mỗi tỷ lệ, khung 40–95.
  - Tay và bàn tay ở 3/4 sau **không ra phiếu**, vì miền `arm.*.side` là [55°, 150°]. Đây là lỗ phủ bị che đi.
  - Hộp vẫn lệch 55,2 px (dài) và 82,7 px (chibi).
- Có sáu nguyên nhân gốc (mục 3, NN1 đến NN6). Ba cái chặn trực tiếp máy thứ hai:
  1. Miền góc khai quá rộng.
  2. Trọng số lưới của tranh hai chân vẽ chồng phụ thuộc sai số làm tròn (ulp).
  3. Hộp là tranh một mặt, đặt bằng một phép affine.

  Ba cái còn lại:
  4. IMAGE_ANCHOR chỉ đo mốc khung, nên vai của thân lệch khoảng 65 px mà không bị đo.
  5. Chọn tranh duỗi/gập theo góc 3D trong khi biến dạng chạy theo góc trên ảnh.
  6. Test khóa âm tính giả (đã nêu ở trên).

## 1. Tái hiện

```
studio-mcp --project <p> hybrid fixture --case t03 --proportion tall|chibi --variant q-camera --with-art --force
studio-mcp --project <p> hybrid render --take t03-ink_tall@1|t03-chibi@1 --scene handoff --shot s01|s02
```

Với máy qua vai: chép `hybrid/` và artset của dự án q-camera, rồi đặt lại khóa camera s02 bằng `<scratchpad>/m2g-diag-cams/orbit.py`. Script này cùng công thức với `orbit_camera` (`crates/studio-mcp/src/hybrid.rs:2274`); kiểm với 30°/15° cho cùng quaternion tới 1e-16. Sau đó chạy `render` và `drawing-request`. Script chạy: `<scratchpad>/m2g-diag-cams/run.sh`; script gộp kết quả: `<scratchpad>/m2g-diag-cams/agg.py`.

| Máy (shot s02, khung 40–95) | Tỷ lệ | Status | Phiếu | Lỗi chặn |
|---|---|---|---|---|
| q-camera (30°, nâng 15°) | dài | FAILED | 0 | IMAGE_ANCHOR (chân ×8 mốc 15,5–64,6 px; hộp `@corner7` 36,6 px); MESH_FLIP `lan.legs.side` 13 tam giác @40–96; MESH_FLIP `minh.arm.L.side.straight` tam giác 211 @67–96 |
| q-camera | chibi | FAILED | 0 | IMAGE_ANCHOR (chân 75,3 px; hộp 54,9 px) |
| qua vai Lan (−55°, nâng 10°) | dài | FAILED | 168 mẫu = 3 phiếu | NEED_DRAWING lan head/torso/legs; IMAGE_ANCHOR hộp 55,2 px; MESH_FLIP `lan.arm.R.side.straight` @53–63, `minh.arm.L.q.straight` @61–96 |
| qua vai Lan | chibi | FAILED | 3 phiếu | NEED_DRAWING lan head/torso/legs; hộp 82,7 px |
| qua vai Minh (+55°, nâng 10°) | dài | FAILED | 3 phiếu | NEED_DRAWING minh head/torso/legs; hộp 55,2 px; MESH_FLIP `minh.arm.L.side.straight` @40–96 |
| qua vai Minh | chibi | FAILED | 3 phiếu | NEED_DRAWING minh head/torso/legs; hộp 82,7 px |
| s01 của q-camera (không đổi so với bản sạch) | dài / chibi | REVIEW / REVIEW | 0 | 0 |

Góc mà bộ chọn đo được (lấy từ `plan.json`):
- **q-camera:** Lan ở yaw 60, Minh ở −120, hộp 150, pitch 15. Mọi vùng đều chọn tranh `side`; hộp chọn `box.front`.
- **Qua vai Lan:** Lan yaw 145, Minh −35, hộp −125.
- **Qua vai Minh:** Lan 35, Minh −145, hộp 125.

Hai diễn viên đối mặt nên |yaw_Lan| + |yaw_Minh| = 180° với mọi máy ngang. Vì vậy chỉ một người có thể ở nửa trước, trừ khi cả hai cùng ở 90°. Điều này khớp với nhận định trong báo cáo M2.

## 2. NEED_DRAWING sinh ra

Lệnh `drawing-request ... --shot s02`; tệp tại `<dự án>/cache/hybrid/requests/.../requests/<id>/request.json`.

| Phiếu | Vùng | Góc | Khung | Mốc giữ | Lớp |
|---|---|---|---|---|---|
| `need-lan-head-view-0040-0095` | head | ba phần tư sau, bên phải, yaw 140…150°, pitch 5…15° | [40, 96) | chest, head | hair.back, skin.face, hair.front |
| `need-lan-torso-view-0040-0095` | torso | như trên | [40, 96) | chest, hips, shoulder.L/R | shirt |
| `need-lan-legs-view-0040-0095` | legs | như trên | [40, 96) | hip/knee/ankle/toe × L/R | pants |
| `need-minh-{head,torso,legs}-view-0040-0095` (máy qua vai Minh) | cùng ba vùng | yaw −150…−140°, pitch 5…15° | [40, 96) | như trên | như trên |

q-camera: **0 phiếu**. Cả hai tỷ lệ cho cùng bộ phiếu.

Những chỗ thiếu không ra phiếu (do miền quá rộng):
- **Tay gần ở 3/4 sau** (`lan.arm.R`, yaw 128,8–145,6°): dùng `arm.R.side` với miền [55, 150].
- **Bàn tay** `lan.hand.R.side.{open,grip}` ở 145°: hướng ra máy lẽ ra là mu bàn tay, nhưng tranh `side` lại vẽ lòng bàn tay. Không phép kiểm nào bắt được.
- **Tay xa** `lan.arm.L.side` ở 145°.
- **Hộp** `box.front` [120, 240] ở 125°/150°/235°.
- **Đầu Minh ở −120°** (q-camera) vẫn dùng `head.side`, trên đó có mắt và miệng. Nhìn từ sau thì không được thấy mắt, tức đúng lỗi "mắt kép" của T06, nhưng không phép kiểm nào đo.

## 3. Nguyên nhân gốc (có bằng chứng)

### NN1: Miền góc khai rộng hơn khả năng biểu diễn của tranh 2D

Chặn trực tiếp; ảnh sai mà không có phiếu.

- **Dữ liệu:** `crates/studio-hybrid/src/fixture/art.rs:240-251`.
  - Thân/đầu: `side` [55, 125], tức ±35° quanh 90°. `q` [15, 55] quanh 35°.
  - Tay: `side` [55, 150], tức +60° về phía sau. Trễ 5°.
  - Hộp (`art.rs:301-306`): `box.front` [120, 240], tức ±60°.
- **Hai mốc đối xứng trái/phải trùng nhau trên tranh `side`.** Ví dụ `hip.L`/`hip.R` = [81, 44,69] trong `artset.json` của `lan.legs.side`.
  - Ở góc lệch ψ, pitch φ, chúng phải tách nhau một khoảng 2·hh·√(cos²ψ + sin²ψ·sin²φ)·ppm.
  - Với ψ = 60°, φ = 15°, hh = 0,09 m: ra 0,0986 m = **64,6 px** ở 960×540, đúng bằng số đo `hip.R`/`ankle.R` = 64,558 px.
  - Chibi (hh = 0,07, ppm gấp 1,5): ra **75,3 px**, khớp số đo.
- **Vai của thân:** tính từ landmark xuất ra, ở q-camera mỗi vai của tranh `torso.side` lệch **64,6 px** (dài) và **69,9 px** (chibi) so với vai rig. Vai rig là gốc khung của tranh tay, nên sleeve cap bị đặt cách góc vai của thân khoảng 65 px. Số này **không bị phép kiểm nào đo** (xem NN4).
- **SPEC:** 479 ("Ngoài vùng có mẫu, trả NEED_DRAWING thay vì pha hai hình không liên quan") và 464 ("thu ngắn phối cảnh… xử lý theo góc nhìn").

### NN2: Tranh hai chân vẽ chồng gắn trọng số theo sai số ulp

Gây MESH_FLIP và IMAGE_ANCHOR.

- `legs_region` (`art.rs:954-992`) vẽ hai chân vào **một lớp** `pants`, với bốn khung theo thứ tự hip.L, knee.L, hip.R, knee.R.
- `weights_with` (`crates/studio-hybrid/src/art/mesh.rs:83-94`) gán cho khung có đoạn gần nhất bằng so sánh chặt `d < best.0`. Ở góc `side`, đoạn trái và phải trùng nhau. Trên canvas `knee.L` = 100,88478008576044, `knee.R` = 100,88478008576043: lệch đúng 1 ulp, do cos 90° = 6e‑17.
- Tôi viết lại hàm bằng Python và chạy trên lưới 12 px (`<scratchpad>/m2g-diag-qcam/ties.py`):
  - `lan.legs.side` (dài): khoảng 159 đỉnh gắn vào khung R, khoảng 922 vào khung L; 333 đỉnh có khoảng cách hòa chỉ khác nhau ở ulp. Lưới bị xé khi hai chân tách nhau, gây MESH_FLIP 13 tam giác (tam giác 167 ở [195, 534], minRatio −7,69).
  - Chibi: hòa tuyệt đối, toàn bộ đỉnh theo chân L. Mốc R lệch đúng bằng khoảng cách hai hông (75,3 px).
- Tranh `legs.q` không hòa, nhưng hai chân chồng một phần. Báo cáo M2 ghi MESH_FLIP ở `lan.legs.q` cho T02 dài side; tôi chưa chạy lại T02, nhưng đây nhiều khả năng cùng một cơ chế.
- SPEC 462 viết "Cấm truyền trọng số qua khe…".

### NN3: Hộp là tranh một mặt, đặt bằng một phép affine bình phương tối thiểu

- Mã: `deform.rs:438-451`, `art.rs:1131`, `art.rs:1687`.
- Trên tranh `box.front`, góc trước và góc sau trùng nhau. Phần dư của phép fit tăng theo sin(Δ góc):
  - q-camera: 36,6 px (dài), 54,9 px (chibi).
  - Máy qua vai: 55,2 px, 82,7 px.
  - Tỷ lệ chibi/dài đúng bằng 1,5 = tỷ lệ ppm, tức 0,056 m như nhau ở hai tỷ lệ.
- Ngưỡng của hộp là 1 px, nên một tranh góc chỉ hợp lệ trong khoảng ±1° quanh góc vẽ. **Không bộ tranh góc nào phủ được hộp.** Cách sửa đúng là tranh theo **từng mặt phẳng**: dưới phép chiếu trực giao, một mặt phẳng được ánh xạ chính xác bằng affine.
- Thêm: q-camera nâng 15° nằm đúng biên pitch [−15, 15] của hộp; plan ghi pitch 14,99999999999998. Hiện chỉ lọt nhờ sai số và trễ.

### NN4: IMAGE_ANCHOR chỉ đo mốc khung và socket

- Mã: `posed.rs:155-168` (`frame_landmarks`).
- Tranh thân chỉ có một khung `hips → chest`. Các mốc `shoulder.L/R` không bị đo, và cũng không bám vai 3D.
- Đây là chỗ hở khiến lệch vai khoảng 65 px ở NN1 không hiện thành lỗi. Nó cũng là lý do mối vai chéo vùng chưa có mẫu đo.

### NN5: Chọn tranh duỗi/gập theo góc 3D, biến dạng theo góc trên ảnh

- `pose_fit` (`select.rs:463-481`) so `s.joints`, tức góc 3D. Góc trên ảnh chỉ dùng để xét dấu. Riêng `bend_angles` (`select.rs:280-297`) dùng `asin`, nên không vượt quá 90°.
- Đo trên landmark xuất ra, máy qua vai Lan, tỷ lệ dài:

| Khung | Lan elbow.R: 3D / ảnh | Minh elbow.L: 3D / ảnh |
|---|---|---|
| 55 | 83,7° / 113,3° | 68,8° / 83,4° |
| 61 | 101,1° / 121,3° | 79,3° / 92,4° |
| 74 | — | 92,1° / 100,7° |

- Tranh `straight` (miền [0, 100]) bị uốn tới 113–121° trên ảnh, gây MESH_FLIP. Máy chéo làm góc trên ảnh lớn hơn góc 3D từ 9° đến 31°.
- SPEC 450: đổi cấu trúc che là chuyện nhìn thấy trên ảnh.
- Ngoài ra có DEFORM_STRETCH ρ = 0,565–0,566 (mức review) ở tay vươn về máy, tức thiếu tranh "tay đưa về máy" (SPEC 415).

### NN6: Test khóa âm tính giả

`hybrid_select_cli.rs:254-276` khẳng định `status == "VALIDATED"` cho q-camera.

## 4. Bố trí máy thứ hai đề xuất

- **Máy gate cho T03: "qua vai Lan".** Quay ngang −55°, nâng **10°**, trực giao, cao khung 0,5H (như s02), điểm nhìn `place.point([0, 70])`.
  - Lan ở 3/4 sau (145°, đúng góc chuẩn qb). Minh, người nhận rồi bê hộp, ở 3/4 trước (−35°, đúng góc chuẩn q). Hộp ở −125°.
  - Người tắt tiếng thấy được mặt người nhận và bàn tay nhả của người trao. Tay mang của Minh nằm trong miền q đã có tranh.
  - Nâng 10° để không nằm sát biên pitch.
- **Cách đưa vào fixture:** làm theo mẫu T02 (nhiều cảnh). Thêm một cảnh thứ hai `handoff-ots`, một shot phủ [0, 96) hoặc [40, 96), dựng bằng `camera_shot` (`scenes.rs:339`) với eye = target + 5·(sin α·cos e, −cos α·cos e, sin e). Như vậy hai máy nhìn cùng một khoảng hành động.
  - Trước khi có tranh qb, để nó sau một biến thể `ots-camera`, vì `clean_t03_selects_every_region_without_tickets…` sẽ ra phiếu.
  - Giữ `q-camera` làm **ca bền**: sau khi sửa, nó phải ra NEED_DRAWING đúng hoặc đạt ngưỡng. Không được FAILED mà 0 phiếu.
- **Tùy chọn (M3):** bố cục không đối mặt (hai người lệch 90°) để có cả hai ở 3/4 trước.

## 5. Bộ tranh thử mở rộng (sinh bằng mã, mở rộng được cho T06)

### 5.1 Bảng góc làm nguồn dữ liệu duy nhất

- Thay hằng `Q_YAW_DEG`/`SIDE_YAW_DEG` và `art_views` (`art.rs:43-44`, `224-252`, `1412`) bằng bảng `VIEW_BANDS`:

| Góc | Yaw chuẩn | Miền |
|---|---|---|
| `front` | 0 | [−17,5, 17,5] |
| `q` | 35 | [17,5, 62,5] |
| `side` | 90 | [62,5, 117,5] |
| `qb` | 145 | [117,5, 162,5] |
| `back` | 180 | [162,5, 197,5] |

- Thêm `PITCH_BANDS`: `level` 0 [−20, 20] và `hi` 45 [20, 60]. Trễ 5°.
- Biên đặt ở điểm giữa hai góc chuẩn. Đây là **siết miền**, không nới.
- `art_views` và `test_art` cùng sinh từ bảng này. T03 dùng {q, side, qb} × level; T06 (M3) dùng {front, q, side, qb, back} × {level, hi}, cho cả hai phía, vì đầu cấm gương do ngôi tóc lệch.
- `ArtCamera` (`art.rs:137-167`) thêm `pitch_deg` vào `project`/`direction`/`toward` để sinh được tranh góc cao.
- Miền tay cũng siết theo bảng, bỏ [55, 150].

### 5.2 Tranh cần thêm cho máy thứ hai, cả hai tỷ lệ

Mỗi nhân vật × phía máy:

| Tranh | Vì sao |
|---|---|
| `{c}.torso.qb` | Phiếu torso. Thêm khung `chest→shoulder.L/R` (NN4) |
| `{c}.legs.qb` | Phiếu legs. **Mỗi chân một lớp** (xem 6.1) |
| `{c}.head.qb` | Phiếu head. Chủ yếu là `hair.back`; không có mắt/miệng (`toward < 0,2` đã tự loại); không có ngôi tóc |
| `{c}.arm.{near}.qb.{straight,mid,bent}` | Tay trao ở 128–146°. Miền tư thế theo góc ảnh (6.3) |
| `{c}.hand.{near}.qb.{open,grip}` | Thấy mu bàn tay. Giữ lớp `palm`/`fingers.front` để FingerRule tự lật thứ tự trước/sau hộp |
| `{c}.arm.{far}.qb`, `{c}.hand.{far}.qb` | Tay xa, phần lớn bị thân che |
| `{c}.arm.{near}.{q,side}.mid` | Gập vừa, ảnh [45, 115]. Bỏ MESH_FLIP của `straight` ở Minh q và Lan side |
| `box` theo mặt: một tranh, các lớp `face.-y` / `face.+x` / `face.top` (mặt đối diện cho phép gương) | Thay `box.front`/`box.side`. Mỗi lớp có affine riêng qua 4 góc của mặt; xếp lớp theo độ sâu tâm mặt |

- Số tranh: khoảng 38 → khoảng 62 cho mỗi tỷ lệ.
- Sinh cho cả hai nhân vật × hai phía máy để máy qua vai Minh và T06 dùng lại được, không cần đổi code.

## 6. Sửa mã đề xuất

### 6.1 Gắn khung theo lớp (NN2)

- `DrawingLayer` (`crates/studio-hybrid/src/model/drawing.rs:17`) thêm `anchors: Vec<String>` (tùy chọn). Đó là các mốc mà lưới của lớp được gắn vào: với nhân vật, giới hạn các khung mà origin/axis nằm trong `anchors`; với đạo cụ, là tập mốc cho affine bình phương tối thiểu của lớp.
- `auto_mesh` (`mesh.rs:184`) dựng **lưới riêng cho từng lớp**, không dùng chung đỉnh giữa các lớp có tập khung khác nhau. `weights_with` nhận danh sách khung đã lọc.
- Hòa khoảng cách: phá hòa theo thứ tự khai báo, có dung sai tương đối khoảng 1e‑9, thay cho `<` chặt dựa vào ulp. Có lớp thì hết hòa.
- `legs_region`: hai lớp `leg.L`, `leg.R`; `order` theo chân gần/xa máy (dùng `toward`).

### 6.2 Hộp theo mặt (NN3)

- `pose_drawing` nhánh đạo cụ (`deform.rs:438-487`): một phép affine cho mỗi lớp có `anchors`, độ sâu theo lớp.
- `box_region`: mỗi mặt một lớp với 4 góc của mặt làm landmark.
- Sau khi có tranh theo mặt, miền góc của hộp mở rộng được một cách chính đáng, vì sai số theo lý thuyết bằng 0 khi chiếu trực giao.

### 6.3 Miền tư thế theo góc ảnh (NN5)

- `PoseDomain` thêm `measure: "joint" | "image"` (mặc định `joint`).
- `bend_angles` tính bằng `atan2(cross, dot)` để có góc ảnh đủ 0–180°.
- `pose_fit` so góc ảnh khi `measure = image`.
- Tranh thử dùng: `straight` [0, 85], `mid` [45, 115], `bent` [100, 160], đơn vị là góc ảnh.

### 6.4 IMAGE_ANCHOR đo thêm mốc nối chéo vùng (NN4)

- `frame_landmarks` (`posed.rs:155`) thêm các mốc có `bone` được mối chéo vùng tham chiếu (6.5), hoặc mọi mốc có `bone`.
- Tranh thân thêm khung `{bone: "shoulder.X", origin: "chest", axis: "shoulder.X"}` để góc vai bám vai 3D.

### 6.5 Mối chéo vùng (vai, cổ tay áo → bàn tay, hông)

**Dữ liệu tranh thử** (`art.rs`):

- **Vai:**
  - Viền thân tách thành các nét mở `torso.front`, `torso.back`, `torso.top`, `torso.hem`, nối với nhau bằng Corner trong cùng vùng.
  - Tay khai thêm `StrokeJoin{ a: (sleeve.<phía nách>.upper, Start), b: {region: "torso", stroke: "torso.<phía>", end}, kind: Corner }`.
  - Bộ đo sẵn có ở `posed.rs:347-395` sẽ có mẫu thật: gap, tangent, widthJump.
- **Cổ tay áo → bàn tay:**
  - Bàn tay vẽ dư dưới tay áo: `palm` kéo từ `at(-0.05, …)` sang `at(-0.25, …)` (SPEC 438).
  - Thêm nét mở `hand.edge.front/back`.
  - Thêm `JoinKind::Tuck` (mới; cần sinh lại binding rồi chạy `pnpm --filter desktop typecheck`): đầu nét của vùng bị che phải nằm trong vùng tô của vùng che, sâu ≥ 1w. Metric `seam.tuckW`; ngưỡng ≥ 1w, siết chứ không nới.
- **Hông:**
  - `torso.hem` Tuck lên `legs` (áo che cạp quần).

**Phép đo JOINT_EXPOSURE cho khớp nằm giữa hai tranh:**
- Trong `hybrid_final.rs` (vòng lỗ alpha khoảng dòng 985–1033, hiện chỉ theo từng bề mặt): sau khi ghép xong một thực thể, chạy `enclosed_holes` trên alpha hợp của thực thể quanh các mốc mối chéo vùng (`shoulder.*`, `wrist.*`, `hip.*`) với dải `JOINT_BAND_RATIO_H·h`.

**Biến thể cài lỗi** (ca phải bị bắt):
- `seam-gap`: bỏ phần vẽ dư của lòng bàn tay → Tuck fail khi cổ tay gập.
- `shoulder-drift`: bỏ khung vai của thân → gap Corner ở vai > 0,5w trên máy qua vai và q-camera.

## 7. Thứ tự làm, cách kiểm, rủi ro

### Thứ tự

1. Siết miền (5.1) và sửa test q-camera theo chiều chặt hơn: ra NEED_DRAWING có phiếu, không VALIDATED.
2. Gắn khung theo lớp và sửa hòa khoảng cách (6.1).
3. Hộp theo mặt (6.2).
4. Miền tư thế theo góc ảnh và tranh `mid` (6.3).
5. Mốc vai và mối chéo vùng (6.4, 6.5).
6. Sinh tranh qb.
7. Thêm cảnh `handoff-ots`.

### Kiểm sau sửa

- Mỗi tỷ lệ: `fixture --case t03 --with-art [--variant ots-camera]`, rồi `render --scene handoff` và `render --scene handoff-ots`. Kỳ vọng:
  - 0 lỗi chặn.
  - `landmark.imagePx` ≤ max(1 px, 0,003h).
  - `prop.imagePx` ≤ 1 px.
  - `grip.imagePx` ≤ 0,005H.
  - `deform.flipped = 0`.
  - Có mẫu `ink.*` cho mối chéo vùng và có `seam.tuckW`.
- q-camera: NEED_DRAWING hoặc đạt ngưỡng; không được "FAILED + 0 phiếu". Thêm test khẳng định điều này.
- Dựng hai lần `--no-cache`: PNG phải trùng byte.
- Test đơn vị:
  - Ca hai chân chồng ở góc `side`, xoay sang 60°: hip.R lệch ≤ ngưỡng, 0 tam giác lật.
  - Hộp ở 125°/150°: lệch góc < 1 px.
  - Góc ảnh 113° phải chọn `mid`/`bent`.
  - Hai biến thể cài lỗi bị bắt.
- `cargo test --workspace --features studio-core/schema`; `pnpm --filter desktop typecheck` (binding `DrawingLayer.anchors`, `JoinKind::Tuck`, `PoseDomain.measure`); `bash tools/smoke/run.sh`.

### Rủi ro

- Siết miền làm thay đổi số phiếu ở `high_camera_writes_contract_tickets…` (đang khẳng định 7 phiếu), `clean_t03…` và `view_select.rs`. Phải cập nhật kỳ vọng theo hướng chặt hơn.
- Ảnh tham chiếu trong `docs/nghiem-thu/M2-anh/` sẽ đổi byte nếu đổi binding hoặc lớp (lưới chân, hộp). Phải tăng `FINAL_RENDER_VERSION` và `RENDER_CHECK_LOGIC`.
- Đo thêm mốc ở IMAGE_ANCHOR có thể làm lộ lỗi mới ở T02 (vai, tranh q của T02 chibi). Đó là lỗi thật, không được nới.
- Affine theo mặt chỉ chính xác với camera trực giao. Với máy phối cảnh còn phần dư nhỏ; cần homography nếu T04 dùng hộp/cửa ở cự ly gần.
- Miền yaw `back` [162,5, 197,5] vượt qua ±180°. `box.front` [120, 240] cho thấy có hỗ trợ dạng này, nhưng cần test riêng cho tranh nhân vật.
- Thời gian dựng tăng: tranh nhiều hơn khoảng 60%, lưới theo lớp.
- Tranh qb vẫn là tranh thử chưa duyệt. Cổng hình cuối chỉ đánh giá ở mục đích xem thử, và báo cáo phải nói rõ điều đó.

## 8. NOT_RUN

- Không chạy T02 trên máy mới, và không chạy lại T02 legs.q. Giả thuyết NN2 cho `lan.legs.q` chưa được kiểm.
- Không kiểm tính tất định của các bản dựng thử nghiệm.
- Không có người xem hay họa sĩ.
- Không có thử nghiệm sửa mã nào: mọi đề xuất ở mục 6 chưa được hiện thực hay đo.
- Số lượng gán trọng số ở NN2 đến từ mô phỏng Python với gốc lưới gần đúng, không phải từ lưới thật trong Rust.

## 9. Tệp liên quan

Trong repo:
- `crates/studio-hybrid/src/fixture/art.rs` (dòng 43–44, 224–306, 954–992, 1131, 1412, 1687)
- `crates/studio-hybrid/src/art/mesh.rs` (dòng 83–94, 184)
- `crates/studio-hybrid/src/art/deform.rs` (dòng 438–487)
- `crates/studio-hybrid/src/art/posed.rs` (dòng 155–168, 347–395)
- `crates/studio-hybrid/src/art/select.rs` (dòng 280–297, 463–481)
- `crates/studio-hybrid/src/fixture/scenes.rs` (dòng 339, 761–780)
- `crates/studio-mcp/src/hybrid.rs` (dòng 2062–2093, 2274)
- `crates/studio-mcp/tests/hybrid_select_cli.rs` (dòng 135, 254)
- `crates/studio-renderer/src/hybrid_final.rs` (dòng 985–1033)

Kết quả thử nghiệm:
- JSON dựng q-camera: `<scratchpad>/m2g-diag-qcam/tall-render-s02.json`, `<scratchpad>/m2g-diag-qcam/chibi-render-s02.json`, `<scratchpad>/m2g-diag-qcam/tall-render-s01.json`, `<scratchpad>/m2g-diag-qcam/chibi-render-s01.json`
- Mô phỏng gán trọng số: `<scratchpad>/m2g-diag-qcam/ties.py`
- JSON dựng và phiếu, máy qua vai Lan: `<scratchpad>/m2g-diag-cams/otslan-tall-render.json`, `<scratchpad>/m2g-diag-cams/otslan-chibi-render.json`, `<scratchpad>/m2g-diag-cams/otslan-tall-req.json`
- JSON dựng và phiếu, máy qua vai Minh: `<scratchpad>/m2g-diag-cams/otsminh-tall-render.json`, `<scratchpad>/m2g-diag-cams/otsminh-chibi-render.json`, `<scratchpad>/m2g-diag-cams/otsminh-chibi-req.json`
- Ảnh khung: `<scratchpad>/m2g-diag-qcam/tall.studio/cache/hybrid/render/t03-ink_tall@1/handoff/s02/960x540-preview/frame-0040/final.png` (q-camera, dài) và `<scratchpad>/m2g-diag-cams/otslan-tall.studio/cache/hybrid/render/t03-ink_tall@1/handoff/s02/960x540-preview/frame-0044/final.png` (qua vai Lan, dài; có ô giữ chỗ cho vùng thiếu)