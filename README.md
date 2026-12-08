# 2D Animation Studio (v0.5 — Studio cho AI agent)

Ứng dụng desktop dựng phim hoạt hình 2D: lõi Rust (Scene Graph, IK, renderer, exporter), giao diện React trong Tauri và MCP server gốc. Studio được làm cho **AI agent dùng là chính** (Claude Code, Codex, Antigravity, model local); con người xem và can thiệp khi cần. Không có Copilot/API key trong app.

## Chạy

```bash
pnpm install
pnpm dev      # mở app (tauri dev)
pnpm build    # đóng gói .app / .dmg
pnpm test     # cargo test toàn workspace
```

Cần Rust (rustup) và Node + pnpm. FFmpeg được app tự tải về thư mục dữ liệu của app ở lần xuất video đầu tiên.
Dự án phim lưu tại `~/Documents/2D Animation Studio/<id>.studio/` (`project.json`, `assets/`, `cache/`), tự động lưu.

## Cấu trúc

| Thư mục | Vai trò |
| --- | --- |
| `crates/studio-core` | Scene Graph, bộ lệnh (`Command`) + Undo/Redo, 2-Bone IK, thư viện hành động, lưu `.studio`; sinh kiểu TS (ts-rs) vào `apps/desktop/src/bindings` khi `cargo test -p studio-core` |
| `crates/studio-renderer` | Renderer CPU tất định (tiny-skia): 3 phong cách, Sketch/Color, Ink Taper, Boil, Comic VFX, đạo cụ uốn cong |
| `crates/studio-vision` | K-Means bảng màu, gợi ý phong cách, tách nền, nhập ảnh thành tài nguyên |
| `crates/studio-exporter` | Dựng offscreen `t = frame/fps` → RGBA → FFmpeg (H.264 + AAC), trộn âm, lip-sync |
| `crates/studio-mcp` | `Host` (cổng gọi tool dùng chung) + MCP server (rmcp): stdio và Streamable HTTP |
| `apps/desktop` | Tauri v2 + React 19 + Tailwind + Zustand; tab Agent spawn CLI ngoài nối vào MCP in-app |

## MCP

- **Trong app**: tự chạy tại `http://127.0.0.1:4777/mcp` (Streamable HTTP, chỉ loopback). Bấm **MCP** trên thanh trên cùng để chép cấu hình. LLM sửa phim → sân khấu cập nhật ngay.
- **Headless (stdio)**: `cargo build --release -p studio-mcp`, rồi khai báo `{"command": ".../target/release/studio-mcp", "args": ["--project", "/đường/dẫn/phim.studio"]}`.

Tools: `create_scene, set_art_style, spawn_character, play_action, set_rig_pose, swap_face_expression, spawn_prop, set_prop_bend, add_comic_vfx, add_text, set_camera, add_voiceover, remove, get_project, seek_and_capture, export_video, analyze_reference_image`.
Resources: `studio://project/meta`, `studio://project/scene-graph`, `studio://scenes/{sceneId}`, `studio://assets/catalog`, `studio://viewport/snapshot?t={sec}`.

## Agent

Tab **✦ Agent** ở bảng phải: chọn agent, nhập đề bài, bấm Chạy. App spawn CLI ở chế độ không tương tác, chỉ cấp cho nó MCP server `studio` của phim đang mở, và hiện nhật ký từng tool. Dùng đăng nhập sẵn có của CLI — app không giữ key.

| Agent | Lệnh app chạy |
| --- | --- |
| Claude Code | `claude -p … --mcp-config {studio} --strict-mcp-config --allowedTools mcp__studio --output-format stream-json` |
| Codex | `codex exec --json -c mcp_servers.studio.url=… …` |
| Antigravity | `agy mcp add studio <url>` (gỡ lại khi xong) rồi `agy -p … --sandbox --settings {permissions.allow: mcp(studio)}` |
| Model local | `codex exec --oss --local-provider ollama\|lmstudio -m <model> …` (model phải biết gọi tool) |

Vòng làm việc của agent: `get_catalog` → `new_project` → dựng cảnh bằng tool → `capture_contact_sheet` để tự xem → sửa → `generate_voiceover` → `export_video`.

## Animatic Storytime (v5 schema)

Phong cách `animatic_ink` (nét mực trên giấy, giữ hình 12 FPS) + ánh sáng theo cảnh: `day_paper_animatic` hoặc `night_halo_bokeh` (nền đêm, hào quang trắng tách nền, bokeh, chóp sáng). Tool: `set_scene_lighting`, `trigger_actor_gag_form` (rage / buff / KO), `add_impact_decal`, `set_camera_framing` (tiền cảnh over-shoulder), `set_layer_timing`, `add_scene_transition` (`flash_white`, `fade_black`, `ink_drip`). Phim mẫu: "Sinh nhật năm ấy".
