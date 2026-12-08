# TECHNICAL SPECIFICATION: 2D ANIMATION STUDIO (HYBRID RUST DESKTOP APP)

**Phiên bản:** 3.0 (Tauri v2 Desktop App + Rust Core Engine + AI SDK + Native MCP Server)  
**Mục tiêu:** Xây dựng ứng dụng Desktop (Windows / macOS / Linux) chuyên dụng cho hoạt hình 2D mượt mà (30–60 FPS), kết hợp sức mạnh tính toán/đồ họa native của **Rust** với giao diện linh hoạt của **React/TypeScript** và khả năng tự động hóa toàn diện qua **AI SDK & MCP**.

---

## 1. Tổng quan & Giá trị cốt lõi (Product Vision)

### 1.1. Tại sao là Desktop App (Hybrid Rust + Tauri v2)?
* **Hiệu năng Native & Nhẹ RAM:** Không bị giới hạn bộ nhớ trình duyệt như Web App hay nặng nề như Electron. Bộ cài đặt gọn nhẹ, tận dụng trực tiếp GPU/CPU của máy tính.
* **Offline-First & Xuất MP4 tức thì:** Lưu dự án trực tiếp trên ổ cứng, chạy tách ảnh/nhận diện tư thế cục bộ (ONNX) và kết xuất video MP4 chuẩn H.264 trực tiếp qua FFmpeg tích hợp mà không cần thuê Render Server.
* **AI-Native Dual Control:** Vừa có **AI Copilot** tích hợp ngay trong app (TypeScript AI SDK), vừa có **Native Rust MCP Server** để các AI Agent bên ngoài (Cursor, Claude Desktop, Gemini CLI...) kết nối trực tiếp qua `stdio` để dựng phim thời gian thực.

---

## 2. Kiến trúc hệ thống (Hybrid Rust + TypeScript)

### 2.1. Sơ đồ kiến trúc tổng thể
```text
┌─────────────────────────────────────────────────────────────────────────┐
│                       TAURI v2 DESKTOP APPLICATION                      │
├───────────────────────────────────┬─────────────────────────────────────┤
│   FRONTEND (React + TypeScript)   │       BACKEND & CORE (Rust)         │
│                                   │                                     │
│ • 5-Panel Dark UI & Timeline      │ • studio-core (Scene Graph & Undo)  │
│ • Viewport Canvas (WebGPU/WASM)   │ • 2D Engine (wgpu + vello / skia)   │
│ • In-App AI Copilot (AI SDK)      │ • Rigging (2-Bone IK, Mesh Deform)  │
│ • Zustand UI State                │ • Vision/Image (imageproc, vtracer, │
│                                   │   ort/ONNX: Pose & Segmentation)    │
│           ▲                       │ • Native MP4 Exporter (FFmpeg)      │
│           │ Tauri IPC (invoke/    │ • Local Storage (.studio / SQLite)  │
│           │ events & Shared Mem)  │                                     │
│           ▼                       │           ▲                         │
└───────────────────────────────────┴───────────┼─────────────────────────┘
                                                │ IPC / WebSocket
                                    ┌───────────┴───────────┐
                                    │  Native Rust MCP      │
                                    │  Server (rmcp binary) │
                                    │  (stdio / HTTP SSE)   │
                                    └───────────▲───────────┘
                                                │
                                     [Cursor / Claude / Agents]
```

### 2.2. Tech Stack chi tiết
* **App Shell:** **Tauri v2** (Rust backend + WebView frontend).
* **Rust Core & Đồ họa (`crates/studio-core`):**
  * Rendering 2D: **`wgpu`** + **`vello`** (GPU-accelerated 2D vector renderer) hoặc **`tiny-skia`** (CPU fallback chuẩn xác từng pixel).
  * Toán học & Hình học: `glam` (vector/matrix), `kurbo` (đường cong Bézier), `delaunator` (tam giác hóa lưới Mesh).
  * Xử lý ảnh & AI cục bộ: `image`, `imageproc`, `vtracer` (chuyển ảnh nét đen trắng sang SVG vector), **`ort` (ONNX Runtime)** chạy MediaPipe Pose & SAM 2/RMBG offline.
  * Âm thanh & Lip-sync: `symphonia` (giải mã audio), `rustfft` (tính biên độ khẩu hình theo từng frame).
  * Xuất Video: Render offscreen trực tiếp từ Rust và pipe raw RGBA frames vào **FFmpeg sidecar** (`ffmpeg-sidecar` hoặc `ffmpeg-next`).
* **Rust MCP Server (`crates/studio-mcp`):**
  * Dùng **`rmcp`** (Official Rust MCP SDK) + `schemars` (sinh JSON Schema tự động từ Rust Structs).
* **Frontend UI (`apps/desktop-ui`):**
  * **React 19 + TypeScript + Vite + TailwindCSS + Radix UI**.
  * **In-App AI Copilot:** Vercel AI SDK (`ai`, `@ai-sdk/google`, `@google/genai`) + Zod.

---

## 3. Đặc tả Giao diện Studio (UI/UX Layout)

Giao diện Desktop Dark-mode 5 phân khu tối ưu cho màn hình 16:9:
1. **Top Bar:** Chuyển phân hệ (*Trang chủ | Kịch bản | Studio | Nhân vật | Shorts 9:16 | Movie 16:9*), chuyển nhanh **Animatic/Sketch Mode ↔ Color Mode**, nút *Lưu ảnh khung*, *Xuất MP4*, trạng thái **AI Copilot & MCP**.
2. **Left Sidebar:** 5 tab (*Dự án & Nạp ảnh phân tích*, *Nhân vật*, *Bối cảnh*, *Đồ vật/Props*, *Chữ & Lời*).
3. **Center Stage:** Sân khấu tương tác trực tiếp (Gizmo di chuyển/xoay/kéo điểm đích IK), thanh Playback (Play/Pause, từng frame, tốc độ, bật/tắt Onion Skinning, Phụ đề, Tiếng), khung chat **AI Copilot** có thể thu gọn.
4. **Right Inspector:** Cấu hình Khổ hình, **Kiểu vẽ** (*Chibi viền đậm*, *Cel-shading Slapstick*, *Doodle nét chì*), Bảng màu, Giọng kể (TTS), Máy quay (Zoom/Pan/Shake), Comic VFX.
5. **Bottom Multi-Track Timeline:** Công cụ *Undo/Redo, Tách, Nhân bản, Xóa, + Cảnh, Hút mép*. 4 Track đồng bộ: `Cảnh`, `Chữ`, `Lời (Waveform)`, `Động tác & Biểu cảm`.

---

## 4. Cấu trúc dữ liệu lõi & Lưu trữ cục bộ (Local-First)

### 4.1. Định dạng dự án `.studio`
Mỗi dự án là một thư mục (hoặc file nén `.studio`) trên máy tính, đảm bảo mở lại offline 100%:
```text
my_movie.studio/
├── project.json          # Toàn bộ Scene Graph (Single Source of Truth)
├── assets/
│   ├── characters/       # File SVG/PNG tách lớp & cấu hình khớp xương
│   ├── expressions/      # Kho biểu cảm Meme/Face Swap
│   ├── props/            # Đạo cụ tĩnh & đạo cụ uốn cong (Bendable)
│   └── backgrounds/      # Bối cảnh nhiều lớp Parallax
└── cache/
    ├── tts/              # File giọng đọc đã sinh (.wav/.mp3) + mảng Lip-sync
    └── thumbnails/       # Ảnh thu nhỏ cho Timeline
```

### 4.2. Core Schema (Chia sẻ giữa Rust Structs & TypeScript Types qua `ts-rs`)
Sử dụng crate `ts-rs` trong Rust để tự động sinh file TypeScript interfaces từ Rust structs, đảm bảo Frontend và Backend không bao giờ lệch kiểu dữ liệu:
* `ProjectSchema`: `settings` (`width`, `height`, `fps`, `renderMode`, `artStyle`, `styleConfig`), `assets`, `scenes`.
* `SceneNode`: `id`, `name`, `duration`, `backgroundId`, `camera`, `actors`, `props`, `vfx`, `audio`, `subtitles`.
* `ActorInstance`: `id`, `characterId`, `transform`, `actions`, `faceSwaps` (đổi lớp mặt độc lập), `customKeyframes` (góc khớp / tọa độ đích IK).
* `PropInstance`: `id`, `propId`, `attachTo` (gắn vào socket tay/đầu), `bendAmount` (độ uốn cong đàn hồi), `trajectory`.

---

## 5. Engine Đồ họa & Diễn hoạt 2D trong Rust (`studio-core`)

### 5.1. Hệ thống Phong cách vẽ (Art Style Engine)
1. **Chibi Viền Đậm (`chibi_bold`):** Tỉ lệ đầu:thân `1:1.3`, viền đen dày `3–4px`, đổ bóng cel-shading 2 lớp, nền Parallax.
2. **Cel-Shading Hành Động / Slapstick (`cel_action`):** Khớp tay chân rõ ràng cho hành động biên độ lớn (đập cầu, lao người, ngã).
3. **Doodle Nét Chì Tối Giản (`doodle_crayon`):** Thuật toán vẽ nét sáp/chì mô phỏng `rough.js` viết bằng Rust + **Boil Effect** (dịch chuyển nhẹ seed nét vẽ mỗi 4–5 frame).
4. **Nét Mực Biến thiên (Variable-Width Ink Taper):** Thuật toán polygon stroke vuốt nhọn hai đầu nét vẽ mô phỏng áp lực bút Photoshop/Procreate.
5. **Chế độ Animatic / Sketch Mode:** Chỉ render nét đen trắng kèm lớp **Onion Skinning** mờ để dựng nhịp phim siêu nhanh.

### 5.2. Thuật toán Diễn hoạt 2D & Slapstick/Meme
* **Hierarchical Rig & 2-Bone Analytic IK:** Giải lượng giác khớp vai–khuỷu–cổ tay và hông–gối–cổ chân theo tọa độ đích, chống gập ngược khớp.
* **2D Mesh Deform:** Tam giác hóa Delaunay và biến dạng lưới (Linear Blend Skinning) trên GPU (`wgpu`) để uốn cong ảnh gốc liền mạch.
* **Face / Meme Layer Swapping:** Tách ngũ quan thành slot độc lập để cắt cảnh đổi biểu cảm hài hước chỉ trong 1 frame.
* **Bendable Props & Squash/Stretch:** Đạo cụ dài (vợt, gậy, nạng) gắn Bezier Spine tự uốn cong theo vận tốc góc; hỗ trợ kéo giãn cục bộ cổ/thân khi va chạm.
* **Procedural Comic VFX:** Tự sinh `speed_lines` bám theo vector vận tốc vật thể, kèm sticker động (tia giật mình, giọt mồ hôi, vệt va chạm).
* **Auto Secondary Motion:** Nhịp thở (`sin`), chớp mắt tự động (PRNG theo `seed` cố định), Lip-sync trích xuất từ `rustfft`.

---

## 6. Pipeline Phân tích Ảnh đầu vào (Offline + Vision AI)

Xử lý tối đa tại máy bằng Rust để tiết kiệm chi phí API và tăng tốc độ:
1. **Style & Palette Extractor (`mode: 'style'`):** K-Means Clustering trong Rust lấy bảng màu chính xác + Vision LLM phân tích nét viền/tỉ lệ → xuất `StyleConfig`.
2. **Pose-to-Rig Analyzer (`mode: 'pose'`):** Chạy model MediaPipe Pose qua **`ort` (ONNX Runtime)** ngay trên máy để trích xuất tọa độ khớp 2D từ ảnh phác thảo → áp thẳng thành Keyframe IK.
3. **Sketch-to-Scene (`mode: 'scene'`):** Gửi tranh phác thảo/storyboard qua AI SDK Vision (`generateObject`) → tự dựng sẵn `SceneNode`, vị trí nhân vật, đạo cụ và vạch tốc độ.
4. **Smart Asset Ingestion (`mode: 'asset'`):** Tách nền bằng model `RMBG` (ONNX) + vector hóa nét đen trắng bằng **`vtracer`** (Rust) để nạp thành tài nguyên sắc nét vào thư viện.

---

## 7. Tầng AI SDK (In-App Copilot) & Native MCP Server

### 7.1. Shared Command Architecture
Mọi thao tác sửa đổi dự án (tạo cảnh, chỉnh khớp xương, đổi biểu cảm, thêm VFX, xuất video) đều được định nghĩa là các **Commands** trong `studio-core` (hỗ trợ Undo/Redo tự động). Cả 2 luồng AI đều gọi vào cùng một bộ Command này:

1. **In-App AI Copilot (TypeScript + Vercel AI SDK):**
   * Chạy ngay trong khung chat của app, hỗ trợ BYOK (Gemini, OpenAI, Claude).
   * Dùng `generateObject` để biến kịch bản chữ thành `ProjectSchema` chuẩn 100%.
   * Gọi Tauri IPC (`invoke('execute_command', payload)`) để cập nhật Canvas trực tiếp.
2. **Native Rust MCP Server (`crates/studio-mcp`):**
   * Đóng gói kèm app dưới dạng binary nhẹ, hỗ trợ `stdio` (cho Cursor/Claude Desktop) và `Streamable HTTP`.
   * **MCP Resources:**
     * `studio://project/meta` & `studio://project/scene-graph`
     * `studio://scenes/{sceneId}` & `studio://assets/catalog`
     * `studio://viewport/snapshot?t={sec}` (Rust render trực tiếp frame tại giây `t` sang PNG Base64 để AI tự làm **Visual QA**).
   * **MCP Tools:** `create_scene`, `set_art_style`, `spawn_character`, `set_rig_pose`, `swap_face_expression`, `spawn_prop`, `set_prop_bend`, `add_comic_vfx`, `analyze_reference_image`, `add_voiceover`, `seek_and_capture`, `export_video`.

---

## 8. Pipeline Kết xuất Video Offline (Native MP4 Exporter)

* **Deterministic Frame Loop:** Rust Engine chạy vòng lặp thời gian ảo `t = frame_index / fps` (không phụ thuộc tốc độ màn hình).
* **Zero-Copy / Direct Pipe sang FFmpeg:**
  1. Render từng frame chuẩn 1080p/4K vào offscreen buffer (GPU `wgpu` hoặc CPU `tiny-skia`).
  2. Trộn toàn bộ track âm thanh (TTS + nhạc nền + SFX) thành một luồng WAV tổng hợp.
  3. Pipe trực tiếp luồng raw frames + audio vào tiến trình **FFmpeg sidecar** (`-c:v libx264 -pix_fmt yuv420p -crf 18 -c:a aac`) để xuất file `.mp4` siêu nhanh, hoàn toàn offline.

---

## 9. Cấu trúc thư mục Monorepo đề xuất

```text
animation-studio/
├── Cargo.toml                  # Rust Workspace
├── package.json                # pnpm Workspace
├── crates/
│   ├── studio-core/            # Scene Graph, Command Pattern (Undo/Redo), IK, Mesh
│   ├── studio-renderer/        # wgpu + vello / tiny-skia, Ink Taper, Rough/Boil, VFX
│   ├── studio-vision/          # imageproc, K-Means, vtracer, ONNX (Pose/RMBG)
│   ├── studio-exporter/        # Offscreen render loop + FFmpeg sidecar pipe
│   └── studio-mcp/             # Native Rust MCP Server (rmcp)
└── apps/
    └── desktop/                # Tauri v2 App
        ├── src-tauri/          # Tauri Rust bridge (IPC commands, local file I/O)
        └── src/                # React + TypeScript UI (5 panels, Timeline, AI SDK Copilot)
```

---

## 10. Lộ trình triển khai (Implementation Roadmap)

* **Phase 1 – Tauri Shell & Rust Core MVP (Tuần 1–2):**
  * Khởi tạo Monorepo (Tauri v2 + Rust Workspace + React/Tailwind).
  * Xây dựng `studio-core` (JSON Scene Graph, Undo/Redo, `ts-rs` typegen) và `studio-renderer` cơ bản (vẽ nhân vật Chibi + Doodle + Ink Taper).
  * Nối nút **Export MP4** qua FFmpeg sidecar.
* **Phase 2 – Rigging, Slapstick 2D & Offline Vision (Tuần 3–4):**
  * Hoàn thiện 2-Bone IK, Mesh Deform, Face Swapping, Bendable Props, Comic VFX và Lip-sync (`rustfft`).
  * Tích hợp `studio-vision` (K-Means, `vtracer`, ONNX Pose/RMBG) cho tính năng nạp ảnh phân tích.
* **Phase 3 – In-App AI SDK & Native MCP Server (Tuần 5–6):**
  * Tích hợp Vercel AI SDK + Gemini API vào khung chat Copilot (Structured Output + Vision QA).
  * Build `studio-mcp` (`rmcp`) kết nối trực tiếp vào Tauri App để Cursor/Claude điều khiển sân khấu theo thời gian thực.
* **Phase 4 – Đóng gói & Tối ưu (Tuần 7–8):**
  * Tối ưu hiệu năng Timeline cho phim dài (> 50 cảnh), đóng gói bộ cài `.exe` / `.dmg` / `.AppImage` và tự động cập nhật (Tauri Updater).