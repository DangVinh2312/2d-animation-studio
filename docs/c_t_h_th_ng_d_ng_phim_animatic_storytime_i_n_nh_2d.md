# TECHNICAL SPECIFICATION: ANIMATIC STORYTIME & 2D CINEMATICS MODULE

**Tài liệu bổ trợ cho:** `2D Animation Studio` (Rust + Tauri v2 + `tiny-skia` + MCP)  
**Mục tiêu:** Đặc tả chi tiết các cơ chế dựng phim, ánh sáng 2D, nhịp cắt cảnh và biến hình hài hước (Slapstick/Gag) để Studio có thể sản xuất trọn vẹn các tập phim **Hand-drawn Animatic Storytime** có chiều sâu cảm xúc và lực diễn hoạt tự nhiên như phim vẽ tay trên FlipaClip.

---

## 1. Hệ thống 2 Lớp Compositing: Ban Ngày (Paper) & Đêm Hồi Tưởng (Halo + Bokeh)

Để tạo sự tương phản cảm xúc mạnh giữa thực tại (ban ngày) và hồi ức (ban đêm) trên nền `tiny-skia`:

### 1.1. Chế độ Ban Ngày (`day_paper_animatic`)
* **Nền giấy:** Trắng ngà (`#FAF9F6`) phủ nhiễu hạt giấy mịn (`opacity: 0.04`).
* **Nét mực:** Đen tuyền hoặc xám than (`#181818`), không tô màu mảng (chỉ đổ kín mảng tóc, bóng sâu hoặc chi tiết nhấn).
* **Line Boil:** Rung nhẹ seed nét vẽ theo chu kỳ 4–6 frames (tương đương 6–8 FPS).

### 1.2. Chế độ Đêm Hồi Tưởng (`night_halo_bokeh`)
Quy trình ghép lớp (Compositing Pipeline) cho từng frame ban đêm:
1. **Lớp Nền Đêm (`bg_night`):** Nền đen/xám tối (`#0D0D0F`) kèm vân chì đánh bóng khô cho kiến trúc (ngõ tối, ban công, cổng nhà).
2. **Lớp Bokeh & Vệt Tốc Độ (`procedural_bokeh`):**
   * `bokeh_party`: Các đốm sáng tròn/sao mờ (Gaussian blur lớn) tạo không gian tiệc sinh nhật, dây đèn.
   * `speed_streaks`: Các vệt đèn đường mờ chạy ngang theo vận tốc xe (`velocity_x`) để tạo cảm giác di chuyển trong đêm.
3. **Lớp Hào Quang Tách Nền (`outer_white_halo`):**
   * Trích xuất alpha mask của toàn bộ cụm nhân vật + đạo cụ chính.
   * Thực hiện giãn nở biên (`dilate: 4px–8px`) và làm mờ (`gaussian_blur: 10px–18px`) với màu trắng tinh (`#FFFFFF`), sau đó vẽ nằm ngay dưới lớp nhân vật.
   * Giúp nhân vật nét đen nền trắng nổi bật hoàn toàn khỏi phông nền đen mà không cần tô màu phức tạp.
4. **Lớp Chóp Ánh Sáng (`light_cones_2d`):**
   * Vẽ đa giác ánh sáng chuyển sắc (Linear/Radial Gradient, chế độ hòa trộn `Screen` hoặc `Additive`) gắn vào socket của đạo cụ: đèn pha xe máy, ô sáng cửa sổ ban công, quầng sáng ngọn nến nhấp nháy.

---

## 2. Cơ chế "Gag Form & Morph Override" (Biến hình Hài & Cường điệu)

Cho phép nhân vật tạm thời thoát khỏi bộ khung xương (Rig) chuẩn để thực hiện các cú "cua gắt" gây cười trong 1–2 giây:

### 2.1. Form Swapping (Đổi hình thái tức thì)
Mỗi `actorId` có thể khai báo danh sách `gagForms` đi kèm. Khi kích hoạt trên Timeline, Renderer chuyển đổi tức thì (hoặc kèm 1 frame chớp trắng) sang hình thái mới mà vẫn giữ nguyên tọa độ gốc:
* `super_saiyan_rage`: Dựng nhọn tóc + bật lớp `aura_flame_loop` (vòng lửa nhấp nháy quanh người).
* `buff_meme_form`: Phóng đại cơ bắp thân trên để tung cú đấm cường điệu.
* `impact_ko_face`: Thay ngũ quan thành mắt chữ `X` + vết xước má.

### 2.2. Smear Frames & Speed Afterimage
* **Smear Punch / Swing:** Khi vận tốc cổ tay vượt ngưỡng `smear_threshold`, tự động nối dài hình khối cánh tay theo vector vận tốc kèm tia va chạm ngôi sao (`impact_star`).
* **Afterimage Rush:** Khi nhân vật lao ngang tốc độ cao, vẽ thêm 2–3 bản sao mờ phía sau (`opacity: 0.4, 0.2`) cắt ngang bởi các đường sọc tốc độ (`horizontal_speed_lines`).

### 2.3. Comic Emoticons & Dynamic Decals
* **Head/Face Attachments:** Gắn tự động vào socket đầu/má: gân nổi tức giận (`anger_vein`), giọt mồ hôi (`sweat_drop`), cục u trên đầu (`bump_head`), bóng thoại dấu `?` (`question_bubble`).
* **Surface Impact Decals:** Vết nứt tường (`wall_crack_decal`) sinh thủ tục dạng nhánh cây tại đúng tọa độ `(x, y)` va chạm và giữ nguyên trên lớp nền cho các cảnh tiếp theo.

---

## 3. Ngữ pháp Máy quay & Bố cục Chiều sâu (Shot Grammar)

Giải quyết triệt để cảm giác khung hình phẳng, đơn điệu bằng hệ thống sắp lớp chiều sâu 2D:

* **Foreground Framing (Tiền cảnh che góc):** Hỗ trợ gắn cờ `depth_layer: "foreground"` cho nhân vật/đồ vật phụ (lưng bạn học, vai nhân vật góc dưới) để tạo khung ngắm tự nhiên (Over-the-Shoulder / Peek Framing).
* **Shot / Reverse-Shot Cận Mặt:** Hỗ trợ chuyển nhanh giữa 2 góc máy cận mặt đối xứng (`closeup_a` ↔ `closeup_b`) để kể chuyện bằng ánh mắt và biểu cảm nhỏ (nhắm mắt ước, mỉm cười, nháy mắt).
* **Perspective Sketch Backgrounds:** Hỗ trợ vẽ nền phối cảnh 1–2 điểm tụ bằng nét đơn/chì khô (góc lớp học, bàn ghế, con ngõ ban đêm, ban công tầng 2) cho phép camera `pan` và `zoom` mượt mà.

---

## 4. Nhịp Dựng Hỗn hợp (Dual-Rate Clock Architecture)

Tách biệt tốc độ cập nhật khung hình ngay trong `studio-core` để vừa giữ chất vẽ tay có lực, vừa tối ưu hiệu năng cho `tiny-skia`:

| Lớp Thành Phần | Tốc độ nhịp (Clock Rate) | Mục đích & Hiệu ứng |
| :--- | :--- | :--- |
| **Nhân vật, Biểu cảm, Line Boil** | **Stepped 8–12 FPS** (Hold Keyframes) | Tạo cảm giác đanh, có lực, đúng chất hoạt hình vẽ tay (FlipaClip/Anime on twos & threes). Giảm 60% tải tính toán hình học cho CPU. |
| **Camera, Bokeh, Đèn xe, Hạt rơi** | **Smooth 30–60 FPS** (Cubic/Linear) | Giữ chuyển động máy quay, sao băng, vệt đèn đường và vật thể rơi (cái chổi, bông hoa) trơn tru, điện ảnh. |

---

## 5. Chuyển cảnh, Vòng lặp Nhỏ & Thẻ Tiêu đề (Transitions & Beats)

* **Transitions (Chuyển cảnh theo nhịp cảm xúc):**
  * `hard_cut`: Cắt thẳng (dùng cho nhịp hài, đối thoại nhanh).
  * `flash_white` (2–4 frames): Chớp trắng đột ngột tại điểm va chạm mạnh hoặc cú đấm bay.
  * `fade_black` (0.5s–1.5s): Tối dần sang đen để chuyển chương (Ngày → Đêm hồi tưởng) hoặc kết thúc phim.
* **Micro-Loops (`loop_clip`):** Cho phép gắn vòng lặp ngắn (2–4 frames) chạy độc lập trên đạo cụ hoặc hiệu ứng: sóng ngại ngùng trên nền, ngọn lửa nến rung rinh, giọt nước mắt rơi, bông hoa đung đưa.
* **Handwritten Title Card:** Khối chữ tiêu đề cuối phim dùng font viết tay kèm hiệu ứng Line Boil nhẹ trên nền đen.

---

## 6. Giao diện MCP Tools Chuyên dụng

Bổ sung các tool điều khiển trực tiếp ngôn ngữ điện ảnh và nhịp Animatic cho AI Agent / Copilot:

* `set_scene_lighting(sceneId, mode: "day_paper_animatic" | "night_halo_bokeh", haloRadius, bokehPreset)`
* `trigger_actor_gag_form(sceneId, actorId, formId, startTime, duration)`
* `add_impact_decal(sceneId, decalType: "wall_crack" | "impact_star", x, y, scale)`
* `set_camera_framing(sceneId, shotType: "wide" | "over_shoulder" | "closeup" | "high_angle", foregroundActorId?)`
* `set_layer_timing(layerId, mode: "stepped_12fps" | "smooth_30fps")`
* `add_scene_transition(fromSceneId, toSceneId, type: "hard_cut" | "flash_white" | "fade_black", duration)`

---

## 7. Cấu trúc JSON Minh họa (Tái hiện 2 Phân cảnh Mẫu)

```json
{
  "projectId": "animatic_story_01",
  "fps": 30,
  "scenes": [
    {
      "id": "scene_classroom_punch",
      "duration": 5.0,
      "lighting": {
        "mode": "day_paper_animatic",
        "paperGrain": 0.04,
        "lineBoilFps": 8
      },
      "camera": {
        "shotType": "over_shoulder",
        "foregroundActorId": "classmate_fg",
        "timing": "smooth_30fps"
      },
      "actors": [
        {
          "id": "girl_main",
          "timing": "stepped_12fps",
          "gagForms": [
            { "start": 1.2, "end": 3.5, "formId": "super_saiyan_rage", "auraLoop": true }
          ]
        },
        {
          "id": "boy_main",
          "timing": "stepped_12fps",
          "decals": [
            { "time": 3.5, "type": "impact_ko_face" }
          ]
        }
      ],
      "decals": [
        { "time": 3.5, "type": "wall_crack", "x": 320, "y": 410, "scale": 1.2 }
      ],
      "transitionOut": { "type": "flash_white", "duration": 0.12 }
    },
    {
      "id": "scene_night_birthday",
      "duration": 6.5,
      "lighting": {
        "mode": "night_halo_bokeh",
        "haloRadius": 14,
        "bokehPreset": "bokeh_party",
        "lightCones": [
          { "attachTo": "birthday_candle", "radius": 180, "flickerLoop": true }
        ]
      },
      "actors": [
        { "id": "boy_main", "timing": "stepped_12fps" },
        {
          "id": "girl_main",
          "timing": "stepped_12fps",
          "gagForms": [
            { "start": 4.2, "end": 6.5, "formId": "buff_meme_form" }
          ]
        }
      ],
      "transitionIn": { "type": "fade_black", "duration": 0.8 }
    }
  ]
}
```