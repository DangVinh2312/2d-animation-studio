# TECHNICAL SPECIFICATION: 2D ANIMATION STUDIO (XƯỞNG HOẠT HÌNH CODE)

**Phiên bản:** 1.0 (Bản thảo thảo luận)  
**Mục tiêu:** Xây dựng nền tảng Web App 2D Animation Studio cho phép tạo video hoạt hình 2D mượt mà (30–60 FPS) bằng code, thuật toán đồ họa và AI tự động hóa — hỗ trợ đa phong cách từ Chibi viền đậm, Cel-shading hành động đến Doodle nét chì tối giản.

---

## 1. Tổng quan & Giá trị cốt lõi (Product Vision)

### 1.1. Bài toán cần giải quyết
* Làm hoạt hình 2D truyền thống (như FlipaClip) đòi hỏi vẽ tay lại nhân vật ở từng khung hình, rất tốn thời gian và khó giữ đồng nhất tỷ lệ.
* Các công cụ AI tạo video thuần túy hiện tại lại khó kiểm soát chính xác kịch bản, góc máy, lời thoại, phụ đề và tính nhất quán của nhân vật xuyên suốt phim dài nhiều cảnh.

### 1.2. Giải pháp của Studio
* **Data-Driven Animation (JSON Scene Graph):** Toàn bộ bộ phim (cảnh, nhân vật, hành động, lời thoại, góc máy) được mô tả bằng một tệp JSON chuẩn hóa.
* **Hybrid Rendering Engine:** Kết hợp **Procedural Vector/Rigging** (vẽ và diễn hoạt mượt bằng code/thuật toán) với **AI Asset Generation** (tự động sinh kịch bản JSON, giọng đọc TTS và tài nguyên bối cảnh/đạo cụ đồng nhất).
* **Đa định dạng đầu ra:** Hỗ trợ làm phim ngang dài (`16:9` - YouTube/Kể chuyện lịch sử, kiến thức) và video dọc ngắn (`9:16` / `1:1` - TikTok/Shorts/Reels kiểu truyện tranh Doodle).

---

## 2. Kiến trúc hệ thống & Tech Stack

### 2.1. Sơ đồ luồng dữ liệu tổng quát
```text
[Kịch bản / Prompt] ──▶ [AI Copilot (Gemini Structured Output)] ──▶ [JSON Scene Graph]
                                                                           │
[Thư viện Asset / AI Gen] ─────────────────────────────────────────────────▼
                                                                 [Studio UI (React/Zustand)]
                                                                           │
                                            ┌──────────────────────────────┴──────────────────────────────┐
                                            ▼                                                             ▼
                                [PixiJS / Canvas 2D Engine]                                   [Export Pipeline]
                                (Rigging, IK, Rough.js, Lip-sync)                (Client: WebCodecs | Server: Playwright+FFmpeg)
                                                                                                          │
                                                                                                          ▼
                                                                                                  [File .MP4 (H.264)]
```

### 2.2. Công nghệ đề xuất (Tech Stack)
* **Frontend:** Next.js (App Router) + React + TypeScript + TailwindCSS.
* **State Management:** Zustand + Immer (lưu trữ Scene Graph, hỗ trợ Undo/Redo theo từng thao tác).
* **2D Rendering Core:** PixiJS v8 (WebGL/WebGPU cho hiệu năng 60fps, hỗ trợ Mesh Deform) kết hợp HTML5 Canvas 2D + `rough.js` (cho phong cách nét chì/sáp).
* **Audio & Lip-sync:** Web Audio API (`AudioContext`, `AnalyserNode`) xử lý sóng âm và trích xuất biên độ khẩu hình.
* **Client-side Export:** WebCodecs API (`VideoEncoder`, `AudioEncoder`) + `mp4-muxer`.
* **Backend & Render Server:** Node.js (NestJS hoặc Express) + Playwright (Headless Chromium) + `fluent-ffmpeg`.
* **AI & Services:** Gemini API (sinh kịch bản JSON & tạo ảnh tài nguyên), Vbee / Google Cloud TTS / ElevenLabs (lồng tiếng tiếng Việt tự nhiên).

---

## 3. Đặc tả Giao diện Studio (UI/UX Layout)

Giao diện Dark-mode tối ưu cho màn hình Desktop, chia thành 5 khu vực chính:

### 3.1. Top Bar (Thanh điều hướng & Thao tác chính)
* **Chuyển phân hệ:** *Trang chủ | Kịch bản | Studio | Nhân vật | Shorts | Movie*.
* **Thông tin dự án:** Tên phim, số cảnh hiện tại, tổng thời lượng (`00:08` / `06:21`).
* **Thao tác nhanh:** *Lưu ảnh khung (Snapshot PNG)*, *Xuất Video (.mp4)*, trạng thái đồng bộ AI.

### 3.2. Left Sidebar (Quản lý Dự án & Kho Tài nguyên)
Gồm 5 tab chuyển đổi dọc:
1. **Dự án:** Tạo phim trống, AI viết kịch bản, Tải JSON, Mở tệp JSON, danh sách Phim mẫu & Phim đã lưu.
2. **Nhân vật:** Thư viện nhân vật phân loại theo phong cách, nút tạo/tùy chỉnh nhân vật mới hoặc upload ảnh tách khớp.
3. **Bối cảnh:** Kho nền phân lớp (Lịch sử, Đời thường, Sân thể thao, Nội thất, Nền giấy trắng Doodle).
4. **Đồ vật (Props):** Đạo cụ gắn vào tay nhân vật hoặc đặt trên sân khấu (vợt cầu lông, quả cầu, dây thừng, pháo, điện thoại, ví tiền...).
5. **Chữ & Lời:** Quản lý tiêu đề cảnh, bong bóng thoại (Speech Bubble) và phụ đề.

### 3.3. Center Stage (Sân khấu Canvas & Playback)
* Khung hiển thị tương tác trực tiếp (Gizmo kéo thả vị trí, xoay, phóng to/thu nhỏ, lật ngang nhân vật).
* Hỗ trợ lớp lưới căn chỉnh (Grid / Safe Area) và chế độ **Onion Skinning** (hiển thị mờ frame trước) khi chỉnh tư thế thủ công.
* **Thanh Playback:** Play/Pause, lùi/tiến 1 frame, chỉnh tốc độ (`0.5x`, `1x`, `1.5x`, `2x`), bật/tắt nhanh *Tiếng, Giọng & nhịp, Lặp cảnh, Âm nền, Hiệu ứng mờ, Phụ đề, Xem toàn màn hình*.

### 3.4. Right Inspector Panel (Thuộc tính & Cấu hình Style)
* **Tab Thuộc tính:**
  * *Cơ bản:* Tên phim, Khổ hình (`16:9`, `9:16`, `1:1`), **Kiểu vẽ** (Vẽ tay viền đậm, Nét chì màu, Cel-shading), **Kiểu vẽ nhân vật** (Preset thư viện), Kiểu phim (Giải thích, Bí ẩn, Đời thường hài hước), Nhạc nền, Ngôn ngữ, Giọng người kể (TTS).
  * *Máy quay & Hình:* Góc máy, Zoom, Pan, Rung lắc (Camera Shake), Chuyển cảnh (Fade, Cut, Wipe).
  * *Chữ & Đồ họa:* Font chữ (hỗ trợ font viết tay tiếng Việt cho Doodle), viền chữ, màu nền phụ đề.
* **Tab Ghi chú:** Ghi chú đạo diễn/kịch bản cho từng cảnh.

### 3.5. Bottom Multi-Track Timeline (Dòng thời gian đa lớp)
* **Thanh công cụ Timeline:** Undo/Redo, Tách (`Split`), Nhân bản (`Duplicate`), Xóa, `+ Cảnh`, bật/tắt Hút mép (`Snap`), thanh Zoom Timeline.
* **4 Track đồng bộ:**
  1. `Cảnh (Scenes)`: Hiển thị chuỗi thumbnail cảnh, kéo giãn trực tiếp để thay đổi thời lượng.
  2. `Chữ (Text)`: Các khối phụ đề, tiêu đề, bong bóng thoại.
  3. `Lời (Audio)`: Hiển thị dạng sóng (Waveform) của giọng đọc TTS và nhạc nền.
  4. `Động tác (Actions)`: Các khối hành động (`action clips`) và điểm Keyframe của từng nhân vật.

---

## 4. Cấu trúc dữ liệu lõi (JSON Scene Graph Schema)

Mọi thay đổi trên Studio đều cập nhật vào một đối tượng JSON duy nhất để đảm bảo khả năng render chính xác 100% (deterministic rendering) ở cả Client và Server.

```typescript
interface ProjectSchema {
  version: "1.0";
  id: string;
  title: string;
  settings: {
    width: number;           // 1920 | 1080
    height: number;          // 1080 | 1920
    fps: number;             // 30 | 60
    artStyle: "chibi_bold" | "cel_action" | "doodle_crayon";
    voiceId: string;
    bgmUrl?: string;
    bgmVolume: number;       // 0.0 - 1.0
  };
  assets: {
    characters: CharacterAsset[];
    props: PropAsset[];
    backgrounds: BackgroundAsset[];
  };
  scenes: SceneNode[];
}

interface SceneNode {
  id: string;
  name: string;
  duration: number;          // Tính bằng giây
  backgroundId: string;
  camera: CameraTrack;
  actors: ActorInstance[];
  props: PropInstance[];
  audio: {
    text: string;
    audioUrl?: string;
    lipSyncFrames?: number[]; // Mảng biên độ 0..1 theo từng frame
  };
  subtitles: SubtitleClip[];
}

interface ActorInstance {
  id: string;
  characterId: string;
  x: number;
  y: number;
  scale: number;
  flipX: boolean;
  zIndex: number;
  actions: ActionClip[];     // Chuỗi hành động nối tiếp nhau
  customKeyframes?: BoneKeyframe[]; // Ghi đè góc khớp thủ công nếu cần
}

interface ActionClip {
  id: string;
  actionName: string;        // VD: "idle", "walk", "pull_rope", "badminton_smash_miss", "cry"
  startTime: number;
  endTime: number;
  easing: "linear" | "easeInOut" | "cubicOut" | "elasticOut";
  expression?: "neutral" | "happy" | "angry" | "shocked" | "comic_impact";
}
```

---

## 5. Hệ thống Phong cách vẽ & Tài nguyên (Art Style Engine)

Để đáp ứng đồng thời các phong cách tranh như ảnh mẫu, Engine hỗ trợ 3 hệ thống render chính:

### 5.1. Phong cách 1: 2D Chibi Viền Đậm (`chibi_bold`)
* **Đặc trưng:** Tỉ lệ đầu:thân = `1:1.3`, viền đen dày `3px–4px` bo tròn (`lineCap: 'round'`), đổ bóng cel-shading 2 lớp, má hồng nhẹ.
* **Cấu tạo nhân vật:** Hệ thống **Modular Vector Rig** — lắp ghép từ các bộ phận rời (Đầu, Tóc/Mũ, Mắt, Miệng, Thân áo, 2 Tay, 2 Chân) có thể đổi màu, đổi trang phục (bộ đội, cổ trang, đời thường) bằng tham số code.

### 5.2. Phong cách 2: 2D Cel-Shading Hành Động (`cel_action`)
* **Đặc trưng:** Tỉ lệ cơ thể giải phẫu chuẩn hơn (như nhân vật đánh cầu lông), các khớp vai, khuỷu tay, cổ tay, hông, gối, cổ chân tách biệt rõ ràng để diễn hoạt biên độ lớn.
* **Hỗ trợ ảnh tùy chỉnh:** Cho phép nạp ảnh vẽ tay (PNG tách lớp hoặc tách vùng bằng thuật toán) và gắn vào khung xương chuẩn.

### 5.3. Phong cách 3: Doodle / Nét Chì Tối Giản (`doodle_crayon`)
* **Đặc trưng:** Nền trắng tinh giản, nét viền hơi run như bút chì/bút sáp màu pastel, bố cục chia khung so sánh (VD: *"Của tui"* vs *"Của cô ấy"*), bong bóng thoại viết tay.
* **Kỹ thuật thực hiện:**
  * Sử dụng thư viện **`rough.js`** để vẽ khung, nhân vật, đạo cụ (ví tiền, điện thoại, ly cà phê) với thông số `roughness`, `bowing` và nét tô gạch chéo (`hachure`).
  * Áp dụng **Boil Effect:** Thay đổi nhẹ `seed` ngẫu nhiên của nét vẽ mỗi 4–5 frame (tương đương 6fps) để tạo cảm giác tranh vẽ tay sống động.

---

## 6. Engine Diễn hoạt 2D & Thuật toán Lõi (Animation Core)

### 6.1. Hệ thống Xương phân cấp & Động học Ngược (Hierarchical Rig & 2-Bone IK)
* **Cây xương chuẩn (Skeleton Tree):** `Root (Hông) -> Torso (Thân) -> Head (Đầu) | ShoulderL/R -> ElbowL/R -> HandL/R -> PropSocket | HipL/R -> KneeL/R -> FootL/R`.
* **Thuật toán 2-Bone IK (Analytic IK):** Dùng định lý hàm số Cos tính góc vai và khuỷu tay từ tọa độ mục tiêu `(targetX, targetY)` của bàn tay/bàn chân. Đảm bảo khớp không bao giờ bị gập ngược giải phẫu khi nhân vật vung vợt hoặc kéo dây.

### 6.2. Biến dạng Lưới (2D Mesh Deform)
* Dành cho các bộ phận mềm (áo, tóc, dây thừng, hoặc nhân vật tải lên từ ảnh tĩnh):
* Phủ lưới tam giác (Delaunay Triangulation) lên texture và tính toán chuyển vị đỉnh theo trọng số xương (Linear Blend Skinning) để uốn cong mượt mà không bị hở khớp.

### 6.3. Diễn hoạt tự động (Procedural Secondary Motion)
* **Nhịp thở (Breathing):** Dao động hình sin nhẹ trên trục `scaleY` của `Torso` (`1 + 0.015 * sin(t * 2.5)`).
* **Chớp mắt (Auto-blink):** Tự động chuyển trạng thái mắt sang nhắm trong `120ms` sau mỗi khoảng thời gian ngẫu nhiên `2.5s–5s` (dựa trên PRNG theo `seed` để đảm bảo render lại luôn giống nhau).
* **Lip-sync tự động:** Phân tích file âm thanh giọng kể thành mảng biên độ RMS theo từng frame (`30 giá trị/giây`), ánh xạ thành 4 khẩu hình miệng (`closed`, `small`, `medium`, `wide`).
* **Vật lý cơ bản (Physics):** Quỹ đạo parabol cho vật thể bay (quả cầu lông), hiệu ứng nảy (`elasticOut`) và rung máy quay (`Camera Shake`) tại thời điểm va chạm.

---

## 7. Pipeline AI Tự động hóa (AI Copilot)

1. **Tạo kịch bản JSON từ ý tưởng:**
   * Input: Chủ đề + Phong cách vẽ + Thời lượng mong muốn.
   * Xử lý: Gọi Gemini API với chế độ **Structured Output (JSON Schema)** ép trả về đúng cấu trúc `ProjectSchema` (tự chia cảnh, viết lời thoại, chọn hành động từ thư viện `ActionLibrary` có sẵn).
2. **Tạo giọng đọc & Đồng bộ thời lượng:**
   * Gửi `audio.text` của từng cảnh sang TTS API -> nhận về file `.mp3` -> đo thời lượng thực tế của file âm thanh -> tự động cập nhật lại `scene.duration` và chia mốc thời gian cho `subtitles`.
3. **Sinh tài nguyên thiếu (On-demand Asset Gen):**
   * Nếu kịch bản yêu cầu bối cảnh hoặc đạo cụ chưa có trong kho, gọi Image API kèm Style Prompt cố định + tách nền tự động rồi đưa vào `assets`.

---

## 8. Pipeline Kết xuất Video (MP4 Export Engine)

Đảm bảo render **Deterministic** (chạy theo thời gian ảo `t = frameIndex / fps`, không phụ thuộc vào `requestAnimationFrame` hay tốc độ máy) để không bao giờ bị rớt frame.

### 8.1. Chế độ 1: Client-side Export (Nhanh, cho video < 60 giây / Shorts)
* Dùng `VideoEncoder` (WebCodecs API) mã hóa trực tiếp từng khung hình Canvas sang luồng H.264 (`avc1.42E01E`, bitrate 6–8 Mbps).
* Trộn luồng âm thanh (TTS + BGM) qua `OfflineAudioContext` và đóng gói bằng `mp4-muxer` thành file `.mp4` tải thẳng về máy.

### 8.2. Chế độ 2: Server-side Render (Ổn định, cho phim dài 5–15 phút)
* Frontend gửi JSON dự án lên Node.js Render Worker.
* Worker mở Headless Chromium (Playwright) ở chế độ `/render-view`, điều khiển `window.__renderFrame(frameIndex)` để chụp tuần tự từng frame và đẩy trực tiếp qua `stdin` vào tiến trình **FFmpeg** (`-c:v libx264 -pix_fmt yuv420p -crf 18`) ghép cùng track âm thanh tổng hợp.

---

## 9. Lộ trình triển khai (Implementation Roadmap)

* **Phase 1 – Core Engine & Studio Shell (2 tuần):**
  * Dựng giao diện 5 panel + Zustand Store đọc/xuất JSON.
  * Xây dựng Canvas Engine hỗ trợ 1 nhân vật Modular (Chibi) + 1 bộ Doodle (`rough.js`), phát lại trên Timeline và xuất MP4 bằng WebCodecs.
* **Phase 2 – Rigging, IK & Thư viện Hành động (2 tuần):**
  * Cài đặt thuật toán 2-Bone IK, Mesh Deform cơ bản, Auto-blink, Lip-sync.
  * Xây dựng thư viện 20 hành động chuẩn (đứng nói, đi bộ, chạy, kéo dây, đánh cầu, khóc, giật mình...) và hiệu ứng Camera.
* **Phase 3 – AI Copilot & Server Render (2 tuần):**
  * Tích hợp Gemini API sinh kịch bản JSON, kết nối TTS tiếng Việt.
  * Dựng Node.js Render Worker (Playwright + FFmpeg) để xuất video dài và hàng đợi (Queue) xử lý nền.