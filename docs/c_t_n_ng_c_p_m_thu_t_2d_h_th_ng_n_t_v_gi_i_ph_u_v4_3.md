# TECHNICAL SPECIFICATION v4.3: NÂNG CẤP MỸ THUẬT THUẦN 2D, HỆ THỐNG NÉT VẼ, GIẢI PHẪU & TỐI ƯU STUDIO

**Phiên bản:** 4.3 (Nâng cấp trực tiếp từ hiện trạng `2D Animation Studio v0.3.0`)
**Nền tảng cốt lõi:** Tauri v2 + Rust Workspace (53 tests passed) + `tiny-skia` 2D Renderer + Native MCP (17+ tools, `stdio` & HTTP `:4777`) + FFmpeg MP4 Exporter.
**Trọng tâm bản cập nhật:** Tập trung 100% vào mỹ thuật **thuần 2D** — xóa triệt để đường viền cắt khớp xấu, khóa giải phẫu tự nhiên, hỗ trợ đa hướng nhìn & góc quay hợp lý, chuẩn hóa **9 loại nét bút 2D** và **20 phong cách vẽ 2D** hoàn chỉnh, đồng thời ổn định hóa và tối ưu hiệu năng v0.3.0 lên 30–60 FPS.

---

## 1. Đánh giá Hiện trạng v0.3.0 & Mục tiêu Chuyển dịch

| Hạng mục | Hiện trạng v0.3.0 | Mục tiêu v4.3 (Pure-2D Production Engine) |
| :--- | :--- | :--- |
| **Chất lượng nét & khớp nhân vật** | Bộ phận vẽ rời tạo đường viền cắt ngang khớp, dễ gãy khuỷu tay/đầu gối. | **Đường viền Bézier liền khối (Unified Silhouette)** — xóa hoàn toàn đường cắt khớp, giữ nếp gấp tự nhiên và khóa giới hạn góc giải phẫu. |
| **Hướng nhìn & Góc quay** | Nhân vật dễ bị cứng 1 chiều (chỉ lật ngang), hướng đi và hướng nhìn trùng nhau, góc máy thiếu bố cục. | **Rig 5 góc nhìn 2D (Turnaround)** + chuyển góc mặt 2D mượt (Facial Shift) + tách biệt `move_vector` / `body_facing` / `look_at` + kiểm duyệt bố cục tự động. |
| **Hệ thống Nét bút & Phong cách 2D** | Ít mẫu, nét vẽ đều đơn điệu, thiếu các phong cách 2D phổ biến. | **9 Loại Nét Bút 2D** (mực vuốt nhọn, bút lông khô, chì sáp, phấn bảng, khắc gỗ, pixel...) kết hợp **20 Phong cách Vẽ Thuần 2D** hoàn chỉnh. |
| **Module đồ họa 2D chuyên dụng** | Chỉ tập trung nhân vật + nền tĩnh cơ bản. | Tích hợp **SVG Bézier nét tay**, **Đồ họa 2D giải thích số liệu/phương trình**, **Khắc bản đồng lộ nét 2D**, **Bản đồ & Thẻ chương 2D**. |
| **Hiệu năng & Độ ổn định** | `tiny-skia` 15–20 FPS; chưa test thực tế Gemini Copilot/Audio; API Key lưu `localStorage`. | Đạt **30–60 FPS** (Static Layer Cache + Adaptive Preview + `rayon` Export), hoàn thiện Vision QA, bảo mật Key qua OS Keychain. |

---

## 2. Đại phẫu Hình thể, Giải phẫu & Chuyển động Tự nhiên (`studio-core` & `studio-renderer`)

Giải quyết dứt điểm cảm giác "nhân vật lắp ghép bằng code", hướng tới chất lượng nét vẽ liền mạch và chuyển động đúng vật lý/giải phẫu 2D.

### 2.1. Xóa bỏ nét vẽ khớp xấu — Đường viền Bézier Liền khối (Seamless Limb & Silhouette)
Thay vì vẽ từng đoạn xương (bắp tay, cẳng tay; đùi, cẳng chân) thành các hình khối tách biệt có viền đen cắt ngang khớp, Engine áp dụng **2 cơ chế kết hợp**:

1. **Continuous Bézier Tube (Ống Bézier Liền cho Tay / Chân / Cổ):**
   * Toàn bộ một chi (`Vai → Khuỷu → Cổ tay` hoặc `Hông → Gối → Cổ chân`) được dựng thành **một đường path khép kín duy nhất** bằng Cubic Bézier chạy dọc biên ngoài (`outer_contour`) và biên trong (`inner_contour`).
   * Nội suy tiếp tuyến mượt tại khuỷu tay và đầu gối kèm biên dạng cơ bắp giải phẫu (bắp tay/đùi dày hơn cổ tay/cổ chân), loại bỏ hoàn toàn các vòng tròn khớp nối thô cứng.
   * Chỉ thêm **1 nét gập da/vải mảnh (crease tick)** ở mặt trong khi góc gập vượt quá $75^\circ$, tuyệt đối không vẽ đường viền cắt ngang thân chi.
   * Hỗ trợ chế độ **Rubber-Hose Mode** (bỏ góc gập sắc, uốn cả cánh tay/chân thành đường cong trơn đàn hồi cho phong cách hoạt hình cổ điển).
2. **Two-Pass Unified Outline Compositing (Vẽ viền gộp 2 lượt tại vùng giao thân–cổ–vai):**
   * **Lượt 1 (Silhouette Pass):** Vẽ toàn bộ hình khối của cùng một nhóm chất liệu (đầu + cổ, hoặc ống tay áo + thân áo) với nét viền ngoài rộng gấp đôi (`stroke_width * 2`).
   * **Lượt 2 (Fill & Shading Pass):** Tô màu nền và mảng bóng đổ đè lên toàn bộ nhóm. Mọi đường viền cắt chéo nhau bên trong khớp nối tự động biến mất, chỉ giữ lại đường bao ngoài sạch đẹp.

### 2.2. Giải phẫu Hợp lý & Khóa Khớp (Anatomical IK & Constraints)
* **Giới hạn góc sinh học cứng & mềm (Angle Clamps + Soft Damping):**
  * **Khuỷu tay:** Chỉ gập về một phía tự nhiên $[0^\circ, 148^\circ]$ theo hướng xoay thân (`body_facing`).
  * **Đầu gối:** Chỉ gập ra sau $[-145^\circ, 0^\circ]$, tuyệt đối không gập ngược khớp.
  * **Cổ tay & Cổ chân:** Giới hạn $[-55^\circ, 65^\circ]$; **Cổ / Đầu:** Giới hạn nghiêng $[-30^\circ, 35^\circ]$.
* **Pole Vector tự động:** Thuật toán **2-Bone IK** bắt buộc nhận `pole_direction` gắn liền với hướng xoay thân để khuỷu tay luôn hướng ra sau và đầu gối luôn hướng ra trước khi nhân vật đổi hướng.
* **Khóa bàn chân & Chuyển trọng tâm (Foot Grounding & Weight Shift):**
  * Bàn chân trụ luôn ghim chặt lên mặt phẳng sân (`ground_plane_y`) bằng **Foot Lock IK** (chống trượt băng hoặc lơ lửng).
  * Khi bước đi, nhún người hay vung tay, hông (`pelvis`) tự động dịch chuyển trọng tâm về phía chân trụ và hạ thấp độ cao tương ứng.
* **Quỹ đạo cong & Quán tính (Arcs & Follow-through):**
  * Mọi đầu mút chuyển động (bàn tay, vợt, đầu) nội suy theo đường cong (**Arc Interpolation**) thay vì đường thẳng, kết hợp độ trễ quán tính cho tóc, vạt áo và phụ kiện.

### 2.3. Chấm dứt Lỗi 1 Chiều: Đa Góc nhìn 2D, Hướng nhìn & Ngữ pháp Máy quay
* **Hệ thống Rig 5 góc nhìn 2D chuẩn (Multi-View Turnaround):**
  * Mỗi mẫu nhân vật hỗ trợ đầy đủ 5 góc vẽ 2D: `front` (chính diện), `three_quarter_r` (3/4 phải), `three_quarter_l` (3/4 trái), `side_r` / `side_l` (nghiêng), và `back` (lưng).
  * **Chống lật gương mù (Smart Mirroring):** Khi nhân vật đổi chiều trái/phải, Engine tự động sắp xếp lại thứ tự lớp Z-index (tay gần vs tay xa), giữ nguyên tay thuận cầm đạo cụ và giữ cố định hướng nguồn sáng toàn cảnh.
* **Chuyển góc mặt 2D mượt (Smooth 2D Facial Shift):**
  * Khi nhân vật quay đầu từ góc 3/4 sang chính diện hoặc nghiêng, cụm ngũ quan (mắt, chân mày, mũi, miệng) và hai tai trượt ngang/dọc theo mặt cong khối đầu kèm co giãn tỉ lệ chiều ngang (foreshortening) của mắt phía xa — mượt mà, không giật khung.
* **Tách độc lập 3 vector định hướng cho mỗi nhân vật:**
  1. `move_vector`: Hướng di chuyển thực tế trong cảnh 2D.
  2. `body_facing`: Hướng xoay của thân và bước chân.
  3. `look_at`: Tọa độ điểm nhìn `(x, y)` hoặc ID đối tượng mục tiêu (cho phép nhân vật chạy sang trái nhưng vẫn ngoái đầu nhìn quả cầu/đối phương ở bên phải).
* **Ngữ pháp Máy quay 2D & Bộ kiểm duyệt Bố cục (Camera Staging & Composition Linter):**
  * Preset cỡ cảnh điện ảnh: `ELS` (Toàn cảnh), `MS` (Trung cảnh), `MCU` (Cận vừa), `CU` (Cận mặt biểu cảm), `OTS` (Qua vai đối thoại), `Dutch Angle` (Nghiêng kịch tính).
  * **Tự động kiểm tra bố cục:** Cảnh báo ngay trên Viewport (và trả metadata cho AI qua MCP) nếu khung hình cắt ngang khớp cổ/mắt cá, thiếu khoảng trống trước hướng nhìn (**Lead Room / Look Room**), nhảy trục 180 độ khi cắt cảnh, hoặc phụ đề đè lên mặt nhân vật.

---

## 3. Hệ thống Nét Bút & 20 Phong cách Vẽ Thuần 2D (Pure-2D Brush & Art Style Engine)

Mở rộng `studio-renderer` trên nền `tiny-skia` theo kiến trúc **Style Pipeline 3 tầng**:
`2D Brush Geometry (Sinh biên dạng nét bút)` → `Fill & Shading Pass (Tô màu/bóng/loang/lưới)` → `2D Post-Process Pass (Vân giấy, halftone, lệch bản in)`.

### 3.1. Hệ thống 9 Loại Nét Bút & Cọ Vẽ 2D (2D Brush & Stroke Library)
Bổ sung đầy đủ các loại đầu bút 2D thực thụ để thay thế nét vẽ đồng đều đơn điệu hiện tại:

| Mã Nét Bút | Tên Loại Nét | Kỹ thuật Render trên `tiny-skia` | Ứng dụng tốt nhất |
| :--- | :--- | :--- | :--- |
| `clean_monoline` | **Nét Kỹ thuật Đều** | Đường stroke bo tròn đầu (`LineCap::Round`), độ dày ổn định, phân cấp viền ngoài / viền trong. | Flat Cartoon, Chibi, Storytime |
| `tapered_ink` | **Nét Mực Vuốt Nhọn** | Sinh polygon bao dọc đường Bézier theo hàm áp lực bút (nhọn hai đầu, dày ở đoạn cong lực nhấn). | Anime Cel, Slapstick, Line Art |
| `calligraphy_brush` | **Nét Bút Lông (Khô–Ướt)** | Biến thiên độ dày mạnh ($0.5\text{px} \to 6\text{px}$), chừa khe trắng (dry-brush streak) ở đuôi nét khi kéo nhanh. | Thủy mặc, Cổ trang, Manga hành động |
| `crayon_pencil` | **Nét Chì / Sáp Nhám** | Thêm nhiễu Perlin dọc đường Bézier kết hợp mask hạt giấy (grain alpha) tạo cảm giác sáp/chì bám giấy. | Doodle, Sách tranh, Phác thảo |
| `marker_chalk` | **Nét Bút Dạ / Phấn Bảng** | Đầu nét vát nghiêng góc cố định (chisel tip) hoặc hạt bụi phấn rải dọc biên nét. | Whiteboard / Chalkboard Explainer |
| `woodcut_chisel` | **Nét Khắc Gỗ Mộc** | Cạnh nét hơi gãy góc sắc bén, hai đầu vát nhọn kiểu dao trổ, không quá trơn bóng. | Khắc gỗ dân gian, Truyện cổ tích |
| `engraving_hatch` | **Nét Dao Khắc Bản Đồng** | Tạo cụm đường nét mảnh song song hoặc đan chéo (**Cross-hatching**) có mật độ tỉ lệ thuận với độ tối. | Engraving tiền giấy, Chuyển cảnh |
| `pixel_bresenham` | **Nét Pixel 1px** | Rasterize theo thuật toán Bresenham trên lưới độ phân giải thấp, tắt anti-aliasing hoàn toàn. | 8-bit / 16-bit Pixel Sprite |
| `lineless_soft` | **Không Viền / Biên Loang** | Tắt viền ngoài (`stroke = 0`), phân tách khối bằng tương phản màu hoặc viền mềm loang sắc tố ở rìa. | Flat hiện đại, Màu nước, Rối bóng |

### 3.2. Bộ 20 Phong cách Vẽ Thuần 2D Chuẩn hóa (20 Pure-2D Art Style Presets)

#### Nhóm A — Hoạt hình 2D & Giải trí (Animation & Cartoon)
| Mã Style | Tên Phong cách | Nét bút mặc định | Đặc trưng Mỹ thuật Thuần 2D |
| :--- | :--- | :--- | :--- |
| `flat_cartoon` | **Flat Cartoon** | `lineless_soft` / `clean_monoline` | Hình khối tối giản, màu tươi sáng, không viền đen (hoặc viền cùng tông đậm hơn 20%), bóng mảng phẳng. |
| `chibi_bold` | **Chibi Viền Đậm** | `clean_monoline` | Tỉ lệ đầu:thân `1:1.3`, viền đậm `3.5–4px`, má hồng tròn, đổ bóng cel-shading 2 lớp rõ rệt. |
| `slapstick_ink` | **Slapstick / Meme 2D** | `tapered_ink` | Nét mực áp lực linh hoạt, hỗ trợ mạnh **Squash & Stretch**, **Smear Frames**, đạo cụ uốn cong & đổi biểu cảm mặt 1 frame. |
| `anime_cel` | **Anime Cel-Shading** *(Mới)* | `tapered_ink` | Nét mảnh sắc sảo, cắt bóng 2–3 tầng rõ nét, tự động thêm viền sáng ngược (**Rim Light**) theo góc đèn toàn cảnh. |
| `rubber_hose` | **Rubber Hose 1930s** *(Mới)* | `clean_monoline` | Tay chân uốn cong như ống cao su (không góc khớp), mắt cắt bánh (pie-cut eyes), bảng màu sepia/đen trắng kèm nhiễu phim cổ. |
| `storytime_minimal` | **Storytime YouTube 2D** *(Mới)* | `clean_monoline` | Nét sạch đơn giản, tô màu phẳng tối giản trên nền sáng, tối ưu tốc độ dựng nhanh & nhấn mạnh biểu cảm hài hước. |

#### Nhóm B — Nét vẽ Tay, Mực & Phác thảo (Hand-Drawn & Sketch)
| Mã Style | Tên Phong cách | Nét bút mặc định | Đặc trưng Mỹ thuật Thuần 2D |
| :--- | :--- | :--- | :--- |
| `line_art` | **Line Art (Clean Ink)** | `tapered_ink` | Nền trắng/kem tinh giản, nổi bật hoàn toàn bằng nét mực đen sắc nét có phân cấp độ dày rõ ràng. |
| `doodle_crayon` | **Doodle / Nét Chì Sáp** | `crayon_pencil` | Nét vẽ run tự nhiên, màu pastel tô chệch biên nhẹ (`±2px`), bật **Boil Effect** (đổi seed nét mỗi 4 frames). |
| `whiteboard_sketch` | **Whiteboard Explainer** *(Mới)* | `marker_chalk` | Nét bút dạ đen/xanh/đỏ trên nền bảng trắng, hỗ trợ hiệu ứng vẽ lộ nét từng nét (`stroke-trim reveal`). |
| `chalkboard_sketch` | **Chalkboard (Phấn Bảng)** *(Mới)* | `marker_chalk` | Nét phấn trắng & pastel có bụi phấn mịn trên nền bảng xanh rêu/đen nhám, rất hợp video giáo dục & giải thích. |
| `manga_screentone` | **Manga & Screentone** *(Mới)* | `tapered_ink` / `calligraphy_brush` | Truyện tranh đen trắng tương phản cao, mảng bóng dùng lưới chấm **Screentone**, kèm vạch tốc độ (`speed_lines`) và tia cảm xúc. |

#### Nhóm C — Hội họa, Thủ công & Truyền thống (Painterly, Craft & Folk)
| Mã Style | Tên Phong cách | Nét bút mặc định | Đặc trưng Mỹ thuật Thuần 2D |
| :--- | :--- | :--- | :--- |
| `watercolor_wash` | **Màu nước (Watercolor)** *(Mới)* | `crayon_pencil` / `lineless_soft` | Lớp màu trong suốt có biên đậm sắc tố (watercolor bloom), pha trộn mềm trên nền vân giấy vẽ màu nước. |
| `gouache_storybook` | **Sách Tranh Gouache** *(Mới)* | `lineless_soft` | Màu bột đục ấm áp, cạnh hình hơi sần kiểu cọ dẹt, chiều sâu nhẹ kiểu sách tranh thiếu nhi. |
| `ink_wash_sumie` | **Thủy Mặc / Bút Lông** *(Mới)* | `calligraphy_brush` | Nét cọ khô–ướt biến thiên mạnh, sắc độ mực đen–xám loang trên giấy dó kết hợp điểm nhấn màu đỏ son (hợp đề tài lịch sử/cổ trang). |
| `paper_cutout` | **Paper Cutout (Cắt Giấy)** | `lineless_soft` | Mỗi bộ phận và lớp nền phủ vân giấy mỹ thuật, mép cắt có vệt sáng mảnh và bóng đổ mềm lệch $45^\circ$ tạo chiều sâu lớp giấy 2D. |
| `silhouette` | **Silhouette (Rối Bóng)** | `lineless_soft` | Nhân vật và tiền cảnh tô đen tuyền hoặc đơn sắc đậm nhấn mạnh đường dáng trên nền chuyển sắc rực rỡ (hoàng hôn, ánh trăng). |
| `woodcut_folk` | **Khắc Gỗ / Tranh Dân Gian** *(Mới)* | `woodcut_chisel` | Đường nét khắc mộc mạc, mảng màu bản địa (đỏ son, vàng nghệ, xanh chàm, nâu đất) phủ vân giấy điệp/giấy dó. |

#### Nhóm D — In ấn Cổ điển & Pixel 2D (Print & Retro Pixel)
| Mã Style | Tên Phong cách | Nét bút mặc định | Đặc trưng Mỹ thuật Thuần 2D |
| :--- | :--- | :--- | :--- |
| `vintage_comic` | **Vintage Comic** | `tapered_ink` | Viền mực đậm có mảng bóng đen tuyền (ink spotting), lệch màu in CMYK nhẹ (`±1.5px`), bảng màu hoài cổ trên vân giấy báo cũ. |
| `halftone_print` | **Halftone Print** | `tapered_ink` | Biến đổi vùng bóng đổ và sắc độ trung gian thành **lưới chấm bi Ben-Day** xoay góc $45^\circ$, kích thước chấm tỉ lệ theo độ tối. |
| `risograph_print` | **Risograph Indie** *(Mới)* | `lineless_soft` / `crayon_pencil` | In chồng 2–3 màu theo chế độ hòa trộn `Multiply`, lệch bản in nhẹ có chủ đích và phủ hạt mực Riso mịn. |
| `engraving_copper` | **Engraving (Khắc Bản Đồng)** | `engraving_hatch` | Chuyển độ sáng tối thành hệ thống đường khắc song song & đan chéo kiểu tiền giấy/bản đồng, hỗ trợ lộ hình dần. |
| `8bit_sprite` | **8-bit / 16-bit Pixel** | `pixel_bresenham` | Render trên lưới pixel cứng (nearest-neighbor), bảng màu giới hạn (16–32 màu), đổ bóng hạt **Bayer Dithering**. |

*(Ghi chú: Tổng cộng gồm 22 preset, cho phép chọn lọc 20 preset mặc định hiển thị trong bộ sưu tập nhanh và bật/tắt thêm trong thư viện mở rộng.)*

### 3.3. Bộ Tham số Làm đẹp Nét vẽ Chung (Global 2D Beautifier)
Áp dụng chéo cho mọi phong cách để nâng tầm độ hoàn thiện hình ảnh:
* **Line Weight Hierarchy:** Tự động phân cấp độ dày nét (`silhouette_weight > interior_weight > crease_weight`).
* **Colored Outlines (Sel-out):** Tự động tính màu viền đậm hơn màu mảng bên trong 40–60% (tùy chọn thay cho đen tuyền `#000000`).
* **Controlled Boil Effect:** Rung nhẹ seed nét vẽ theo chu kỳ 4–6 frames (chuẩn hoạt hình vẽ tay 2D) với thanh trượt điều chỉnh cường độ.
* **Paper Grain & Subtle Vignette:** Lớp phủ vân giấy/nhiễu phim nhẹ (`opacity 3%–8%`) giúp hình ảnh ấm áp và bớt cảm giác "nhựa/vector cứng".
* **Global Light Angle:** Một góc chiếu sáng thống nhất cho toàn cảnh để bóng đổ nhân vật, đạo cụ và nền khớp nhau tuyệt đối.

---

## 4. Các Module Đồ họa 2D Chuyên biệt & Quy trình Dựng cảnh

### 4.1. Hand-Drawn SVG Character & Bézier Pose Editor
* Nhập trực tiếp nhân vật SVG nét tay có đường viền Bézier liền khối.
* Cho phép chỉnh sửa trực tiếp điểm neo/tay nắm Bézier và các khớp tư thế ngay trên từng keyframe mà không làm vỡ nét hay méo độ dày viền.

### 4.2. Hand-Drawn 2D Explainer Layer (Đồ họa Giải thích Nét tay)
* Track đồ họa 2D chuyên dụng phục vụ video kiến thức, phân tích, tài chính:
  * **Biểu đồ & Cột chi phí nét vẽ tay:** Biểu đồ cột, đường tăng trưởng, số đếm chạy mượt (`animated counter`) vẽ bằng nét bút đang chọn (`doodle_crayon`, `whiteboard_sketch`, `flat_cartoon`...).
  * **Phương trình & Chú thích:** Render công thức toán học (LaTeX → SVG path) và mũi tên/vòng khoanh nhấn mạnh với hiệu ứng **vẽ lộ nét dần theo thời gian (`stroke-trim reveal`)**.

### 4.3. Engraving Plate & Stroke-Reveal Transition Module
* Bộ sinh hình khắc 2D kiểu tiền giấy / bản đồng dùng cho **Intro, Thumbnail và Chuyển cảnh (Transitions)**.
* Hỗ trợ hiệu ứng **lộ hình theo thứ tự nét khắc** (nét bao chính → nét bóng song song/đan chéo → hoàn thiện khối).

### 4.4. Scene Composition, Bản đồ 2D & Quy trình Tập phim
* **Bố cục cảnh 2D chuẩn (`Scene Composer`):** Phân tách rõ các lớp 2D `Nền tĩnh` → `Đạo cụ` → `Nhân vật SVG/Rig` → `Hiệu ứng Comic VFX (vạch tốc độ, tia cảm xúc)` → `Thẻ tiêu đề & Phụ đề`.
* **Bộ tài nguyên Bản đồ & Thẻ chương 2D (Tùy chọn theo dự án):** Template bản đồ giấy da 2D, mũi tên hướng tiến quân vẽ nét tay, cờ hiệu và thẻ chương mở đầu (phối hợp mượt với phong cách `woodcut_folk`, `ink_wash_sumie` hoặc `engraving_copper`).
* **Quy trình làm tập phim tích hợp:** Chuyển đổi nhanh 4 chế độ trong cùng một dự án `.studio`: `Kịch bản` → `Bảng phân cảnh (Storyboard Sheet 2×2 / 3×3)` → `Bản nháp 2D (Animatic Sketch + Onion Skin)` → `Bản màu hoàn thiện & Xuất MP4`.

---

## 5. Ổn định hóa v0.3.0, AI Copilot & Tối ưu Hiệu năng 30–60 FPS

### 5.1. Kiểm chứng Gemini Copilot, Vision QA & Bảo mật
* **Khắc phục cơ chế nhìn ảnh qua `seek_and_capture`:**
  * Trả về đồng thời đường dẫn ảnh snapshot, bounding box của nhân vật/phụ đề và báo cáo từ **Composition Linter**.
  * Nếu model/SDK không đọc được ảnh nhúng trực tiếp trong `functionResponse`, lớp Copilot tự động đính kèm ảnh PNG vào lượt tin nhắn tiếp theo để bảo đảm AI luôn "nhìn thấy" kết quả trước khi chỉnh sửa tiếp.
* **Kiểm thử Model & Đa nguồn TTS:**
  * Test trực tiếp Gemini API thật, cập nhật danh sách model mặc định chuẩn xác và bổ sung tùy chọn TTS linh hoạt (Gemini TTS, Edge-TTS miễn phí để dựng nháp nhanh, Vbee tiếng Việt).
* **Bảo mật API Key:** Chuyển lưu trữ API Key từ `localStorage` sang **OS Keychain** thông qua crate `keyring` (macOS Keychain / Windows Credential Manager).

### 5.2. Tăng tốc Xem trước lên 30–60 FPS trên `tiny-skia`
* **Static Layer Caching:** Render nền tĩnh, bản đồ và các lớp không chuyển động 1 lần ra `Pixmap` đệm; các frame tiếp theo chỉ blit bộ nhớ ($< 0.5\text{ms}$).
* **Adaptive Preview Resolution:** Tự động hạ độ phân giải xem trước về `50%` (960×540) khi đang kéo scrub Timeline hoặc phát nhanh, tự động sắc nét lại `100%` (1080p) khi dừng.
* **Đa luồng xuất Video (`rayon`):** Render song song từng nhóm frame trên đa nhân CPU trước khi pipe tuần tự vào FFmpeg sidecar, tăng tốc xuất MP4 lên 3–5 lần.

### 5.3. Hoàn thiện Thao tác Chuột, Audio & Xử lý Ảnh nhập
* **Kiểm thử tương tác thực tế trên macOS:** Chạy kiểm tra đầy đủ thao tác kéo thả nhân vật/chốt IK trên sân khấu, cắt/ghép/hút mép Timeline, hộp thoại chọn file và thanh tiến trình tải FFmpeg trong app.
* **Phát Audio đồng bộ Playhead:** Giải mã và phát thử giọng đọc TTS + nhạc nền khớp thời gian thực ngay khi bấm Play/Scrub trong Studio.
* **Nâng cấp Lip-sync & Tách nền ảnh nhập:**
  * Nâng Lip-sync từ RMS thuần sang **RMS + Zero-Crossing Rate** để phân biệt rõ khẩu hình nguyên âm mở (*A, O*) và âm khép (*I, E, S*).
  * Thêm thanh trượt **Tolerance + Edge Feather** cho tách nền ảnh nhập và tùy chọn tải mở rộng model tách nền cục bộ (**RMBG ONNX**, ~40MB) cho ảnh có nền phức tạp.

---

## 6. Mở rộng Giao diện MCP Tools (Cho Studio Agent & Copilot)

Giữ gọn gàng danh sách công cụ cốt lõi, bổ sung các tool phục vụ trực tiếp hệ thống nét vẽ, phong cách 2D và giải phẫu mới:

* `set_art_style(preset, brushProfile, beautifierConfig)`: Đổi giữa các phong cách 2D, chọn 1 trong 9 loại nét bút và tinh chỉnh độ dày nét, Sel-out, độ nhám giấy, góc chiếu sáng.
* `set_character_orientation(actorId, viewAngle, bodyFacing, moveVector, lookAt)`: Điều khiển tách bạch hướng đi, góc thân 5 chiều 2D và điểm nhìn.
* `set_rig_pose(actorId, time, ikTargets, limbMode, squashStretch)`: Chỉnh tư thế qua IK có khóa góc giải phẫu, chọn chế độ chi liền khớp (`anatomical` hoặc `rubber_hose`).
* `swap_face_expression(actorId, time, expressionId)`: Đổi biểu cảm khuôn mặt độc lập trong 1 frame.
* `add_explainer_element(sceneId, type, data, revealDuration)`: Thêm biểu đồ, cột số liệu, phương trình hoặc mũi tên nét vẽ tay 2D.
* `add_engraving_transition(sceneId, density, duration)`: Tạo chuyển cảnh hoặc intro khắc bản đồng lộ nét 2D.
* `validate_scene_composition(sceneId, time)`: Chạy Composition Linter kiểm tra cỡ cảnh, Lead Room và che khuất phụ đề.

---

## 7. Lộ trình Triển khai (Phased Delivery Plan)

### Phase 1: Ổn định hóa v0.3.0 & Bảo mật (Verification Sprint)
* [ ] Test thực tế Gemini Copilot, TTS và luồng đính kèm ảnh cho `seek_and_capture`.
* [ ] Chuyển lưu trữ API Key sang **OS Keychain** (`keyring`).
* [ ] Kiểm thử tay toàn bộ thao tác chuột trên macOS (Canvas, Timeline, Audio Preview, tải FFmpeg) và commit mốc chuẩn `v0.3.0-verified`.

### Phase 2: Đại phẫu Nét vẽ Liền, Giải phẫu & Đa Góc nhìn 2D (Anatomy & Beauty Sprint)
* [ ] Triển khai **Continuous Bézier Tube** (kèm chế độ `rubber_hose`) và **Two-Pass Unified Outline** trong `studio-renderer` để xóa hoàn toàn đường cắt khớp.
* [ ] Áp dụng **Anatomical Angle Clamps**, **Pole Vector IK**, **Foot Grounding** và tách biệt `move_vector` / `body_facing` / `look_at`.
* [ ] Xây dựng **Rig 5 góc nhìn 2D**, chuyển góc mặt mượt (**Facial Shift**) và **Composition Linter**.

### Phase 3: Hệ thống 9 Nét Bút, Bộ Phong cách 2D & Tối ưu 60 FPS (2D Styles & Speed Sprint)
* [ ] Triển khai **9 loại nét bút 2D** (`tapered_ink`, `calligraphy_brush`, `crayon_pencil`, `marker_chalk`, `woodcut_chisel`, `engraving_hatch`, `pixel_bresenham`, `clean_monoline`, `lineless_soft`).
* [ ] Hoàn thiện toàn bộ **Bộ Phong cách Vẽ Thuần 2D** (4 nhóm: Hoạt hình, Nét tay/Phác thảo, Hội họa/Thủ công, In ấn/Pixel) cùng **Global 2D Beautifier**.
* [ ] Triển khai **Static Layer Cache**, **Adaptive Preview (50%/100%)** và **Parallel Export (`rayon`)**.

### Phase 4: Các Module Đồ họa 2D Chuyên biệt & Phát hành v0.4.0 (2D Modules Sprint)
* [ ] Triển khai **Hand-Drawn SVG Pose Editor**, **Hand-Drawn 2D Explainer Layer** (biểu đồ/phương trình lộ nét) và **Engraving Reveal Transition**.
* [ ] Bổ sung chế độ xem/xuất **Storyboard Sheet** và bộ tài nguyên **Bản đồ 2D / Thẻ chương**.
* [ ] Cập nhật MCP Tools, chạy full test suite và đóng gói bản **`v0.4.0`**.