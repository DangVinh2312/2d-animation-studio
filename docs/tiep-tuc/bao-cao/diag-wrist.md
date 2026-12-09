# Báo cáo chẩn đoán diag-wrist (workflow cổng M2, 09.12.2026)

# Chẩn đoán: cổ tay gãy ~95–116° ở T03 (tư thế 3D, không phải lỗi tranh)

Tôi chỉ đọc mã và chạy thử trong scratchpad, không sửa tệp nào trong repo.

## 0. Kết luận

- **Nguyên nhân gốc nằm ở dữ liệu fixture T03, và bộ giải cùng các phép kiểm không có giới hạn cổ tay.**
  - Tiếp xúc `LockPose` ép hệ trục cổ tay trùng hệ trục socket hộp. Socket hộp, socket `grip` của bàn tay và offset đều là quaternion đơn vị.
  - Hộp không bao giờ xoay, nên bàn tay luôn chĩa thẳng xuống −Z thế giới ở mọi khung nắm.
  - Trong khi đó cẳng tay theo sơ đồ lab gần ngang, nhích lên 15–26°. Vì vậy góc gãy = 90° + góc nâng cẳng tay.
- **Ngoài khoảng nắm, cổ tay vẫn gãy 95,8°.** Khóa "nghỉ" của đích IK có hướng `Some(rotation)` (hệ nhân vật, bàn tay buông dọc thân). Nhưng điểm nghỉ trong sơ đồ lab đặt cẳng tay gần ngang (nâng 5,8°).
- **Không phép kiểm nào bắt:**
  - Rig `biped()` không khai báo giới hạn cổ tay.
  - `JointLimit::Ball` có trong model nhưng không phép kiểm nào đánh giá nó.
  - `IK_REACH` chỉ kiểm góc gập của bản lề khớp giữa.
  - `solve_limb` thỏa hướng đích chính xác, chia 50% xoắn vào chính khớp cổ tay, không giới hạn phần lắc còn lại.
  - Mọi phép kiểm khác (nắm, mốc ảnh, chiếu Blender) chỉ so tính nhất quán, mà tư thế sai vẫn nhất quán.
- **Đã thử sửa dữ liệu bằng bộ giải thật (crate scratch).** Phương án đặt lòng tay lên mặt trước hộp (−Y), ngón theo cẳng tay, ngón cái lên trên, cổ tay trung tính:
  - góc cẳng tay–bàn tay ≤ 6,1° (tall) và ≤ 4,0° (chibi), xoắn 0°;
  - mọi phép kiểm M1 vẫn VALIDATED;
  - vị trí cổ tay giữ đúng điểm lab.
  - Nó kéo theo một thay đổi luật thứ tự lớp: cả bàn tay nằm trước hộp, xem mục 5.3.

## 1. Tái hiện và số đo

Lệnh (release; thư mục `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-wrist/`):
`hybrid fixture --case t01|t02|t03 --proportion tall|chibi`, rồi `hybrid solve --take <id>@1`. Script đo: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-scripts/wrist.py`.

**Quy ước phân tích.** Rig chưa khai báo lòng bàn tay, đây cũng là một lỗ hổng. Tôi giả định trục bàn tay là −Z cục bộ của `wrist`, ngón cái +Y (tư thế trung tính, ngón cái ra trước khi buông), lòng bàn tay −X·side (tay phải −X, tay trái +X).
- Trục gập: +Y với tay R, −Y với tay L.
- Lệch quay (về phía ngón cái): +X cục bộ. Lệch trụ là chiều ngược lại.
- Cách tách: phép xoay cục bộ của cổ tay (so với khuỷu) tách swing–twist quanh Z, lấy thành phần vector quay của swing.
- Xoắn cẳng tay = twist cục bộ của khuỷu quanh Z.

**Bảng 1.1 — T03, cổ tay đang nắm (lan.R, minh.L); tay còn lại 0°:**

| Tỷ lệ | Diễn viên | Góc cẳng tay–bàn tay | Gập | Lệch trụ | Xoắn tại cổ tay | Xoắn cẳng tay |
|---|---|---|---|---|---|---|
| tall | lan.R | 105,0–109,7° (max @18); 95,8° @67–95 | ≤ 77,6° @18 | 74,3–101,5° (max @60) | 45° | 45° |
| tall | minh.L | 95,8° @0 … 110,3° @68 | ≤ 78,0° @68 | 74,3–101,5° (@25) | 45° | 45° |
| chibi | lan.R | 112,7–116,0° @27 | 82,0° @27 | 79,7–102,1° | 45° | 45° |
| chibi | minh.L | 95,8–116,2° @58 | 82,2° @58 | 80,2–102,0° | 45° | 45° |

- Ở mọi khung T03, hướng bàn tay (`wrist.rotation·(0,0,−1)`) đúng bằng (0, 0, −1) thế giới, kể cả khung nghỉ (Lan @95, Minh @0).
- Theo giới hạn đề xuất (gập/duỗi [−70, 80]; lệch [−20 quay, +35 trụ]; xoắn cổ tay ±5°):
  - tall vượt lệch trụ 39–67° và vượt xoắn 40°;
  - chibi vượt lệch trụ 45–67°, vượt gập 2,2° và vượt xoắn 40°.
- **Nếu chỉ thêm giới hạn gập/duỗi thì ca tall vẫn lọt** (77,6 < 80). Phải có cả trục lệch và trục xoắn.

**Bảng 1.2 — Góc trên màn hình**, máy s01/s02 trực giao nhìn +Y, góc giữa (elbow→wrist) và (wrist→grip) chiếu:

| Tỷ lệ | Khung 36/40/47 | Khung 74/95 |
|---|---|---|
| tall | 105,0° | lan 95,8°, minh 110,2° |
| chibi | 115,5° | lan 95,8°, minh 113,4° |

Ảnh và 3D khớp nhau: ảnh trung thành với tư thế 3D sai (`t03-tall-s02-f40.png`: bàn tay dựng đứng, cổ tay áo bị cắt ngang).

**Bảng 1.3 — Các fixture khác:**

| Fixture | Kết quả cổ tay |
|---|---|
| T01 (cả hai tỷ lệ) | 0° mọi khung (tay buông, không có đích IK tay) |
| T02 (cả hai tỷ lệ) | 0° mọi khung (đích IK không có hướng, `end_local = None`) |
| Lab world (`fixture/world.rs`) | 0°: `LockPosition`, khóa đích không có hướng, socket nắm ở tâm cổ tay |

Lab world còn lệch SPEC 237: tâm cổ tay đặt thẳng vào tay cầm, nhưng rig lab không có bàn tay nên không có góc gãy.

Phụ (cùng loại lỗ hổng, chưa kết luận): cổ chân T01 xoay cục bộ tới 39,7° (tall @46) và 48,6° (chibi @45). Rig cũng không có giới hạn cổ chân; phân tích gập/duỗi cổ chân là NOT_RUN.

## 2. Nguyên nhân gốc (chuỗi nhân quả, kèm dòng mã)

1. `fixture/scenes.rs:189-193`, rig: socket `grip.{L,R}` nằm dưới `wrist`, offset (0, 0, −hand), `rotation: IDENTITY`. Trục bàn tay nối tiếp −Z của cẳng tay. Rig không khai báo lòng bàn tay hay ngón cái.
2. `scenes.rs:274-283`, `box_prop`: socket `left`/`right` đặt ở tâm hai mặt đầu ±X (tức mặt quay về phía mỗi người), `rotation: IDENTITY`.
3. `scenes.rs:651-664`: `Contact` dùng `ContactMode::LockPose`, `offset: IDENTITY`. `take.rs:1363-1369` (`bone_from_socket`) tính được hướng cổ tay bằng hướng hộp.
   - Đường hộp chỉ có tịnh tiến (`scenes.rs:698-703`, `Transform::from_translation`).
   - Khóa `carry` của Minh có `Some(Quat::IDENTITY)` (`scenes.rs:631-636`).
   - Kết quả: hướng cổ tay là đơn vị thế giới, bàn tay chĩa xuống.
   - Chú thích ở `scenes.rs:513-514` nói thẳng thiết kế này: *"cổ tay = mốc nắm + hand theo +Z; hộp được hạ hand"* (`lower`, `scenes.rs:523-532`). Đó là bản dịch trực tiếp điểm nắm 2D "hộp ± nửa bề rộng" sang 3D, nhưng không xét giải phẫu.
4. Đích IK `approach` và `release` (`scenes.rs:569-577`, `594`, `601`):
   - khóa nắm là `Some(IDENTITY)`, tức bàn tay chĩa xuống;
   - khóa nghỉ là `Some(rotation)`, tức hệ cổ tay = hệ nhân vật, bàn tay dọc −Z;
   - nhưng điểm nghỉ lab (−112, 31), so với vai (−180, 115), cho cẳng tay gần ngang (nâng 5,8°), nên ra 95,8°.
5. Góc nâng cẳng tay do hình học lab và pole (0, −0,6, −0,8) quyết định.
   - Ví dụ tall khung 0: S→W = (109, −61) đơn vị sơ đồ, d = 124,9. Góc giữa cẳng tay và trục S–W β = 48,7°, nên cẳng tay nâng 19,5° (đo được 19,6°) và góc gãy 109,6°.
   - Ngay cả khi xoay khuỷu tự do quanh trục S–W, góc gãy nhỏ nhất vẫn ≈ 12° (khung 0) và ≈ 41° (khung 36), đạt được khi khuỷu chỉ thẳng lên trời. Tức hướng đích này vốn phi lý; đổi pole không cứu được.
6. `solve/limb.rs`:
   - dòng 20: `DEFAULT_TWIST_SHARE = 0.5`;
   - dòng 372-401: phép xoay đích được thỏa chính xác, `end_local = end_frame⁻¹·wanted` không giới hạn;
   - 50% xoắn rơi vào khớp cổ tay. Vì yaw ±90° giữa hệ nhân vật và hệ hộp, mỗi bên nhận 45°. Cổ tay giải phẫu gần như không xoắn được; SPEC 235 chỉ nói phân bổ xoắn *dọc cẳng tay tới* cổ tay.
7. Dưới quy ước trung tính, lòng bàn tay V0 hướng −X·side thế giới, tức quay về phía chính người cầm. Mu bàn tay áp vào mặt hộp.

## 3. Vì sao không phép kiểm nào bắt

- Rig: `biped()` chỉ có `JointLimit::Hinge` cho khuỷu và gối (`scenes.rs:231-240`). Không có giới hạn cổ tay, xoắn cẳng tay hay cổ chân.
- Model có `JointLimit::Ball` nhưng chỉ `validate.rs:1843` kiểm cú pháp miền số. Không phép kiểm lời giải nào đọc nó; `solve/check.rs:533-564` chỉ tìm `Hinge` của `l.joints[1]`. Khai báo `Ball` cho cổ tay hôm nay cũng không có tác dụng.
- `CONTACT_RESIDUAL` (vị trí và góc nắm) bằng 0: bộ giải đạt đúng đích phi lý. `IK_REACH` (chiều dài xương, gập khuỷu) đạt.
- `NON_PENETRATION` bỏ qua mọi đoạn của tay đang giữ vật (`check.rs:1309`, `holds`). Bàn tay nằm trong hộp khi đang nắm sẽ không bị bắt; bằng chứng ở mục 5.2.
- Hình cuối:
  - mốc tay là khung cứng wrist→grip (`fixture/art.rs:921`, `r.frame(&wr, &wr, &gr)`), nên `IMAGE_ANCHOR` = 0 px là đúng;
  - `FINGER_ORDER` và `LAYER_PLAN` đạt;
  - mối nối cổ tay áo–bàn tay là mối chéo vùng mà bộ tranh thử chưa có (báo cáo M2 mục 4), nên `INK_CONTINUITY` không lấy mẫu ở cổ tay.
- Fixture chiếu Blender chỉ so điểm chiếu, nên trung thành với tư thế sai.
- Kết quả: M1 VALIDATED, và T03 ghi "0 lỗi chặn" ở báo cáo M2. Nhận định đó cần rút lại.

## 4. Thử nghiệm sửa (bộ giải thật, crate scratch dùng `studio-hybrid` qua path, không sửa repo)

Mã: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-wristlab/src/main.rs`. Crate dựng T03 rồi thay `Contact.offset` và khóa đích, giải bằng `solve_take`, chạy `check_solution`.

| Biến thể | tall: góc max / gập / lệch / xoắn cổ tay | chibi: góc max / gập / lệch / xoắn cổ tay | Phép kiểm M1 |
|---|---|---|---|
| V0 hiện tại | 109,7–110,3° / ≤78° / trụ ≤101,5° / 45° | 116,2° / 82,2° / trụ 102° / 45° | VALIDATED hết (lỗ hổng) |
| V1: lòng tay áp mặt đầu ±X, ngón chĩa lên | 75,0° / duỗi 53° / quay 53° / 45° | 67,3° / duỗi 47,6° / quay 47,6° / 45° | VALIDATED, nhưng vượt lệch quay và xoắn |
| V2: trung tính dọc cẳng tay, vẫn ở mặt đầu | ≤7,1° / 0 / ≤7,1° / 0 | ≤3,8° | **chibi NON_PENETRATION FAILED**: `wrist→grip` sâu 1,07 cm trong hộp @30–35 (Minh), 1,12 cm @48–53 (Lan) |
| **V3a**: lòng tay áp mặt trước −Y, ngón theo cẳng tay (nâng e: tall 17°, chibi 25°), ngón cái lên, hộp dời +Y (hw + 1 cm) | **≤6,1° / 0 / trụ ≤6,1° / 0** | **≤4,0° / 0 / ≤4,0° / 0** | VALIDATED hết; cổ tay trùng V0 (0,0000 m), vai và khuỷu không đổi |
| V3b: như V3a, thêm lệch độ cao ±3 cm (Lan trên, Minh dưới) | ≤9,2° | ≤13,2° | VALIDATED hết; cổ tay dời 3 cm so với điểm lab |

Hai điều suy ra từ thử nghiệm:
- **Mâu thuẫn hình học.** "Lòng tay áp mặt bên ±X + ngón theo cẳng tay" là không thể: cẳng tay ≈ ±X vuông góc mặt đó, ngón sẽ đâm vào hộp (V2). Mặt áp phải song song cẳng tay.
- **Tay trung tính của cả hai rơi vào cùng một mặt.**
  - Tay phải Lan cầm kiểu bắt tay có lòng hướng +Y, nên chỉ áp được mặt −Y (phía máy).
  - Tay trái Minh cũng vậy.
  - Áp mặt +Y cần sấp 180°, bất khả.
- **Chồng ngón ở tỷ lệ tall khi không lệch độ cao.**
  - Theo hình tranh thử (ngón tới 1,65·hand, nửa bề rộng 1,12·0,42·hand·girth), V3a tall cho hai đầu ngón chồng nhau khoảng 1,7 cm ở giữa hộp trong [36, 48).
  - Muốn tách ra cần lệch độ cao s ≥ 0,033 m (đề xuất 0,035).
  - Chibi không chồng (khe 7 cm).
- **Ảnh hình cuối của V3 chưa dựng (NOT_RUN):** CLI không nhập được take tùy chỉnh.

## 5. Đề xuất sửa

### 5.1 Giới hạn khớp trong Character (model, validate, bindings)

- Thêm biến thể vào `model/character.rs`:
  `JointLimit::Swing { joint, twist_axis: Vec3, flex_axis: Vec3, flex_deg: [lo, hi], dev_deg: [lo, hi], twist_deg: [lo, hi] }`.
  - `dev_axis = twist_axis × flex_axis`.
  - Dùng elip lắc theo góc phần tư (asymmetric).
- Thêm `twist_deg: Option<[f64; 2]>` cho `Hinge`, dùng làm xoắn cẳng tay ở khuỷu.
- Thêm khai báo bàn tay (trục ngón, ngón cái, pháp tuyến lòng) để quy ước không còn ngầm định:
  - hoặc qua `Character.hands`;
  - hoặc chốt quy ước khung của socket `grip`: +Y ngón, +X ngón cái, +Z ra khỏi lòng. Socket Grip của vật dùng +Z hướng vào mặt vật.
- `validate.rs`:
  - trục đơn vị và vuông góc trục xương;
  - miền chứa 0;
  - **tay có tiếp xúc `LockPose` hoặc đích có hướng mà không khai báo giới hạn cổ tay thì phép kiểm ghi NOT_RUN có lý do, không VALIDATED.**
- Rig `biped`:
  - `wrist.R`: `flex_axis = +Y`; `wrist.L`: `flex_axis = −Y`; `twist_axis = −Z`;
  - gập/duỗi [−70, 80]; lệch [−20 quay, +35 trụ];
  - xoắn cổ tay [−5, 5] (gần 0);
  - khuỷu `twist_deg` [−85, 85] (sấp/ngửa quanh tư thế trung tính).
- Bindings ts-rs đổi (`apps/desktop/src/bindings/hybrid/JointLimit.ts`, `Character.ts`), nên phải chạy `pnpm --filter desktop typecheck`.

### 5.2 Phép kiểm chặn trên lời giải và cách bộ giải xử lý

**Phép kiểm `JOINT_LIMIT`.** Đặt trong `solve/check.rs`, cùng chỗ `IK_REACH` hoặc tách riêng.
- Với mỗi khung, mỗi giới hạn:
  - `q = (W_cha·rest)⁻¹·W_khớp`, ép `w ≥ 0`;
  - `τ = 2·atan2(q.v·b̂, q.w)`;
  - `s = q·twist(τ)⁻¹`;
  - `r = 2·acos(s.w)·ŝ`;
  - `flex = r·f̂`, `dev = r·d̂`.
- Elip: `ρ = √((flex/F)² + (dev/D)²)`, với F, D lấy theo dấu (cận trên hoặc cận dưới tương ứng).
- Số đo:
  - `wrist.flexDeg`, `wrist.devDeg`, `wrist.twistDeg`, `forearm.twistDeg`;
  - `jointLimit.overDeg`;
  - mỗi số đo có max, p95, khung tệ nhất.
- Lỗi mới: `JOINT_LIMIT_EXCEEDED` (chặn), bằng chứng dạng `joint=wrist.R flexDeg dev twist limit overDeg`, gộp dải khung như các lỗi khác. Gộp vào báo cáo `render` như IK_REACH.
- Kỳ vọng trên dữ liệu hiện tại: tall chặn với lệch trụ 101,5° @60 (vượt 66,5°) và xoắn 45° (vượt 40°); chibi tương tự, thêm gập vượt 2,2°.

**Bộ giải (`solve/limb.rs`).**
1. Xoắn đi hết vào cẳng tay: `twist_share` = 1,0 cho tay. Cổ tay không được xoắn.
2. Đo phần lắc còn lại theo giới hạn. Vượt thì trả `Infeasible { kind: JointLimit, joint, over_deg, axis }`, giữ lời giải vị trí, **không kẹp**.
   - Khóa vị trí vẫn đúng, nên hình vẫn cho thấy lỗi, nhưng báo cáo bị chặn (mã thoát 2), đúng tinh thần SPEC 228 "không giấu sai số".
3. (Tùy chọn, sau) tìm góc xoay khuỷu quanh trục S–W trong dải khai báo quanh pole, ví dụ ±30°, bằng lấy mẫu tất định cộng trễ để không gây BEND_FLIP. Hết dải mà vẫn vượt thì INFEASIBLE.
   - Với dữ liệu V0, lời giải duy nhất là khuỷu chỉ lên trời (mục 2.5), nằm ngoài dải, nên ra INFEASIBLE. Đúng như mong muốn.
4. Tăng `SOLVER_VERSION`.

### 5.3 Sửa dữ liệu nắm T03 (`fixture/scenes.rs`)

Giữ lịch nắm [36, 48), nhả ở 48, cú cắt sau khung 39.

1. **Hộp** thêm hai socket Grip ở mặt trước (−Y), ví dụ `front.left` (tay R) và `front.right` (tay L), rotation theo quy ước khung tay:
   - ngón ±X hướng vào tâm hộp;
   - ngón cái +Z;
   - lòng +Y (đẩy vào mặt).
   - Thêm `FingerZone` tương ứng. Giữ `left`/`right` vì test `second_hand_on_a_self_led_prop…` đang dùng.
2. **Offset tiếp xúc** = nghiêng e quanh pháp tuyến lòng (e = góc nâng cẳng tay: tall ≈ 17°, chibi ≈ 25°) cộng khe 1 cm. Tính e từ IK tay tại điểm nắm khi dựng fixture, cách T01 đang làm với chân, không dùng hằng số.
3. **Đường hộp**: dời +Y (hw + khe), z dời `hand·sin e` thay cho `− hand`. Bỏ `lower`. Cổ tay giữ đúng điểm lab (đã kiểm ở V3a: 0,0000 m).
4. **Lệch độ cao tránh chồng ngón**: tall s = 0,035 m (Lan trên, Minh dưới), chibi s = 0. Cái giá: ở tall, cổ tay lệch điểm lab ±s theo z.
5. **Khóa đích**:
   - khóa nắm dùng đúng hướng nắm mới;
   - khóa nghỉ thay `Some(rotation)` bằng hướng trung tính của cẳng tay tại điểm nghỉ (giải IK tay lúc dựng fixture, `wrist` local = đơn vị).
   - V3 dùng cách này: góc gãy lúc chuyển tiếp ≤ 6–13°.
6. **Thứ tự lớp (`art/order.rs:250-280`)**:
   - Luật hiện có hai trạng thái: ngón trước/lòng sau, hoặc cả tay sau. Không có trạng thái "điểm nắm nằm trước mặt gần của vật".
   - Với V3, điểm nắm trước tâm hộp 0,11 m, nên luật hiện tại sẽ đặt lòng tay **sau** hộp, sai.
   - Cần trạng thái thứ ba: `margin ≥ nửa bề dày vật theo hướng nhìn − band` thì cả vùng tay vẽ sau vật (nằm trên). Đây là phần đối xứng của nhánh "sau", không phải nới luật.
   - Cần sửa đồng bộ `check_order`, `FingerRule` và tranh nắm thử (`fixture/art.rs` `hand_region(grip=true)`: mu bàn tay và ngón duỗi áp mặt).
   - **Cần người quyết** vì đổi ngữ nghĩa test `gripping_hand_palm_behind_box_fingers_in_front`.

Phương án thay thế V1 (ép lòng vào mặt đầu, ngón chĩa lên) cần sấp 90°, duỗi 75° ở tall (vượt 70°), và không thật sự giữ được hộp khi một người cầm [0, 36). Không khuyến nghị.

### 5.4 Phép kiểm hình cuối: góc cẳng tay–bàn tay trên màn hình

- Đặt trong `art/posed.rs`, ngay sau IMAGE_ANCHOR (dòng ~319-345).
- `θ_img` = góc giữa (wrist − elbow), lấy từ mốc của tranh tay sau biến dạng, và (grip − wrist), lấy từ mốc tranh bàn tay sau biến dạng.
- `θ_proj` = góc tương ứng tính từ ảnh chiếu các khớp 3D.
- Ngưỡng suy từ ngưỡng mốc: `2·atan(tol_px / L_px)`, với L là độ dài bàn tay trên ảnh. Ví dụ s02 tall 540p: tol 3,24 px, L ≈ 46 px, ngưỡng ≈ 8°.
- Bỏ qua khi `L_px < 8·tol` (bàn tay bị nhìn dọc trục).
- Số đo `wrist.screenDeltaDeg`; vượt ngưỡng thì `HAND_AXIS_MISMATCH` (chặn).
- Ghi kèm `wrist.screenDeg` và các số `wrist.*Deg` 3D vào báo cáo dựng.
- Lưu ý: ở V0, θ_img = θ_proj = 105°, nên phép kiểm này **không** bắt lỗi hiện tại; lỗi hiện tại do `JOINT_LIMIT` 3D bắt. Phép kiểm này bắt lệch giữa tranh và 3D (hình bù xoay bàn tay, gắn khung sai, gương).
- Nên thêm mối chéo vùng cổ tay áo ↔ bàn tay vào tranh thử để `INK_TANGENT` đo được chỗ nối này.

### 5.5 Ca cài lỗi chứng minh độ nhạy

1. `--variant grip-hand-down` = dữ liệu V0 hiện tại. Kỳ vọng `JOINT_LIMIT_EXCEEDED`:
   - tall: worst @60, lệch trụ 101,5°, vượt 66,5°;
   - chibi tương tự;
   - CLI mã thoát 2.
2. Xoay offset nắm thêm 60° quanh trục ngón: xoắn cẳng tay vượt 85°, hoặc xoắn cổ tay vượt nếu `twist_share` < 1.
3. Hình bù tranh xoay bàn tay 40° trên ảnh trong khi 3D đúng: ra `HAND_AXIS_MISMATCH`.
4. Unit test ranh giới: duỗi 69° đạt, 71° chặn; q và −q cho cùng kết quả; elip theo góc phần tư.
5. Ca V2 (ngón đâm vào hộp) bị `NON_PENETRATION` bắt ở chibi ngoài khoảng nắm, nhưng **lọt trong khoảng nắm** do `holds` (`check.rs:1309`). Đề xuất vẫn kiểm đoạn `wrist→grip` của tay đang giữ với hộp, cho phép sâu ≤ ngưỡng tiếp xúc.

## 6. Ảnh hưởng

- **`fixtures/projection/t03-{tall,chibi}.landmarks.json` (+ `.reference.json`)** phải sinh lại (`STUDIO_REGEN_PROJECTION_FIXTURES=1 cargo test -p studio-mcp --test blender_reference`, rồi `tools/blender/reference_projection.py`).
  - Với V3a: quaternion của `wrist.R`/`wrist.L`, vị trí `grip.*`, `box/center`, `box/corner/*` và `box/socket/*` đổi; vị trí vai, khuỷu, cổ tay không đổi.
  - Với V3b: tall đổi thêm khuỷu.
  - Chưa chạy lại với Blender thật (NOT_RUN); kết quả cũ ở `docs/nghiem-thu/M1-blender.md` thành cũ.
- **Test cần cập nhật:**
  - `studio-hybrid/tests/scenes_e04.rs:259` `ink_tall_handoff_matches_the_lab_frames_after_unit_change`: đang khẳng định `box + hand·Z` = tâm hộp lab. Đổi theo offset khai báo; với V3b cổ tay = lab ± s, khuỷu giải lại.
  - `scenes_e04.rs:781` `hand_through_box_is_caught_without_configured_pairs`: khóa dùng `Some(IDENTITY)`, phải dùng hướng nắm mới.
  - `scenes_e04.rs:83` (cảnh sạch đạt mọi phép kiểm): thêm `JOINT_LIMIT`.
  - `view_select.rs:507`, `:529`, `:547` (thứ tự ngón và lòng tay); tranh nắm trong `fixture/art.rs` (test dòng ~1922).
  - `studio-renderer/tests/hybrid_final_m2.rs:276` (`grip.imagePx`); `studio-mcp/tests/hybrid_render_cli.rs`, `hybrid_select_cli.rs`, `hybrid_art_cli.rs`.
  - `solve/tests.rs`: thêm test giới hạn và twist share.
  - Không ảnh hưởng: `projection/tests.rs` (dùng lab world, `LockPosition`).
- **Tài liệu:**
  - ảnh `docs/nghiem-thu/M2-anh/t03-*` phải dựng lại;
  - `M2-ket-qua.md` mục 1, 2: T03 chuyển thành FAIL do `JOINT_LIMIT` cho tới khi sửa dữ liệu;
  - ghi rõ đánh giá ở mục đích preview với tranh nháp.
- **Bộ đệm:** `SOLVER_VERSION` đổi nên digest lời giải và cache dựng mất hiệu lực. Đây là thay đổi chủ ý.

## 7. Rủi ro

- Thêm `JOINT_LIMIT` sẽ làm đỏ T03 cho tới khi dữ liệu sửa xong. Cần làm cùng một đợt.
- Quy ước lòng bàn tay và ngón cái phải chốt trước; sai trục gập/lệch thì số đo hoán vị nhau.
- Luật lớp trạng thái thứ ba và đổi tranh nắm là thay đổi ngữ nghĩa, cần người duyệt.
- Lệch độ cao làm yếu ràng buộc "trùng lab" ở tỷ lệ tall.
- Một tay ép mặt trước hộp khi Lan cầm một mình [0, 36) vẫn kém thuyết phục về lực (bộ giải không mô phỏng lực). Ghi là quyết định mỹ thuật cho tranh nháp.
- Tìm góc xoay khuỷu tự động có thể gây lật mặt phẳng gập; nên làm sau, có trễ.

## 8. Phép kiểm chưa chạy (NOT_RUN)

- Dựng hình cuối cho V3.
- Chạy lại với Blender thật.
- `cargo test --workspace`, smoke test, typecheck (không sửa repo nên không chạy).
- Phân tích gập/duỗi cổ chân.

## Tệp

- Kết quả giải: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-wrist/t0{1,2,3}-{tall,chibi}.studio/cache/hybrid/solve/*/*/solution.json`
- Script đo: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-scripts/wrist.py`
- Crate thí nghiệm: `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-wristlab/src/main.rs` (chạy `./target/release/wristlab`)
- Take V3b đã ghi (lệch độ cao 0,03): `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-wristlab/v3-ink_tall.take.json`, `/private/tmp/claude-501/s/199222958286/scratchpad/m2g-diag-wristlab/v3-chibi.take.json`
