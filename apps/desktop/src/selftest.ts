// Tự kiểm đầu-cuối trong webview thật (chạy khi đặt biến môi trường STUDIO_SELFTEST=1): đi qua các đường IPC chính và in kết quả ra terminal.
import { invoke } from "@tauri-apps/api/core";
import { readLine } from "./Agent";
import { cur, seek, select, switchProject, sync, tool, undo, updateScene, useStudio } from "./store";

const log = (msg: string) => invoke("debug_log", { msg });
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const check = (name: string, ok: boolean, info = "") => log(`${ok ? "PASS" : "FAIL"} ${name} ${info}`);
async function shot(name: string) {
  await wait(900);
  const c = document.querySelector("canvas")!, px = c.getContext("2d")!.getImageData(0, 0, c.width, c.height).data;
  let varied = 0;
  for (let i = 0; i < px.length; i += 4001 * 4) if (px[i] !== px[0] || px[i + 1] !== px[1]) varied++;
  check(`khung hình ${name}`, c.width > 300 && varied > 5, `${c.width}x${c.height}, ${varied} điểm mẫu khác màu → ${await invoke("debug_dump", { name: `selftest-${name}.png`, dataUrl: c.toDataURL("image/png") })}`);
}

export async function run() {
  const get = useStudio.getState;
  await switchProject("create_project", { sample: 1 });
  check("mở phim mẫu", get().project.scenes.length > 0 && !get().toast, `"${get().project.title}", ${get().project.scenes.length} cảnh, lỗi=${get().toast}`);
  seek(2.3);
  await shot("mau");
  const texts = [...document.querySelectorAll("button")].map((b) => b.textContent).join("|");
  check("giao diện 5 khu", ["Dự án", "Nhân vật", "✦ Agent", "✂ Tách", "Xuất Video (.mp4)", "✎ Sketch"].every((t) => texts.includes(t)), `${document.querySelectorAll("img").length} ảnh thu nhỏ`);

  // Sửa cục bộ → Rust → undo
  const actor = cur().scene.actors[0], x0 = actor.x;
  select({ type: "actor", id: actor.id });
  updateScene((sc) => { sc.actors[0].x += 300; });
  await sync();
  const remote = await invoke<{ project: typeof get extends () => infer S ? S extends { project: infer P } ? P : never : never }>("get_state");
  check("set_project tới Rust", Math.abs(remote.project.scenes[cur().index].actors[0].x - x0 - 300) < 1e-6, `x0=${x0} rust=${remote.project.scenes[cur().index].actors[0].x} toast=${get().toast} id=${actor.id}/${remote.project.scenes[cur().index].actors[0].id}`);
  await undo();
  check("undo", Math.abs(cur().scene.actors[0].x - x0) < 1e-6 && get().canRedo);

  // Tool (đường dùng chung với agent/MCP) + sự kiện project-changed
  const n = cur().scene.vfx.length;
  await tool("add_comic_vfx", { sceneId: cur().scene.id, kind: "shock", startTime: 2, endTime: 3, actorId: actor.id });
  check("call_tool add_comic_vfx", cur().scene.vfx.length === n + 1);
  const bad = await tool("play_action", { sceneId: cur().scene.id, actorId: actor.id, actionName: "khong_co", startTime: 0, endTime: 1 }).then(() => "", (e) => String(e));
  check("tool sai tham số trả lỗi", bad.includes("Không có hành động"), bad.slice(0, 60));

  // v4.3: phong cách + góc nhìn + đồ họa giải thích + cỡ cảnh + linter + storyboard + keychain
  await tool("set_art_style", { artStyle: "manga_screentone" });
  await tool("set_character_orientation", { sceneId: cur().scene.id, actorId: actor.id, view: "three_quarter" });
  const ex = await tool("add_explainer_element", { sceneId: cur().scene.id, kind: "bar_chart", values: [3, 5, 8], labels: ["A", "B", "C"], text: "Tự kiểm", startTime: 0, endTime: cur().scene.duration });
  check("explainer + góc nhìn", cur().scene.explainers.length === 1 && cur().scene.actors[0].view === "three_quarter" && get().project.settings.artStyle === "manga_screentone", JSON.stringify(ex));
  await shot("manga");
  await tool("set_camera", { sceneId: cur().scene.id, shot: "cu", targetActorId: actor.id });
  check("cỡ cảnh cu", cur().scene.camera.zoom > 1.5, `zoom=${cur().scene.camera.zoom}`);
  const lint = await tool<{ issues?: unknown[] }>("validate_scene_composition", { sceneId: cur().scene.id });
  check("validate_scene_composition", Array.isArray(lint.issues), JSON.stringify(lint).slice(0, 200));
  await shot("cu");
  const board = await invoke<{ note?: string; image?: string }>("call_tool", { name: "export_storyboard", args: {} }); // tool trả ảnh + ghi chú, không có json
  check("export_storyboard", !!board.image && !!board.note?.includes(".png"), board.note);
  const agents = await invoke<{ id: string; available: boolean }[]>("agent_list");
  check("agent_list", agents.length === 5, agents.map((a) => `${a.id}:${a.available ? "có" : "thiếu"}`).join(" "));
  check("readLine bóc sự kiện CLI", readLine('{"type":"assistant","message":{"content":[{"type":"tool_use","name":"mcp__studio__spawn_character","input":{"x":1}}]}}')[0]?.text.startsWith("→ spawn_character") && readLine('{"type":"item.completed","item":{"type":"agent_message","text":"xong"}}')[0]?.text === "xong" && readLine('{"event":"step_update","step_update":{"state":"DONE","step_type":"tool","tool_name":"call_mcp_tool","tool_info":{"parameters":{"ToolName":"add_text","Arguments":{}}}}}')[0]?.text.startsWith("→ add_text") && readLine("không phải json")[0]?.role === "tool");
  check("catalog v5", get().catalog.artStyles.length === 23 && get().catalog.gagForms.length === 3 && get().catalog.brushes.length === 9 && get().catalog.shots.length >= 6, `${get().catalog.artStyles.length} phong cách, ${get().catalog.brushes.length} nét bút`);

  // Sketch + onion + chỉnh tư thế
  get().update((p) => { p.settings.renderMode = "sketch"; });
  useStudio.setState((s) => ({ ui: { ...s.ui, onion: true, pose: true } }));
  await shot("sketch");
  get().update((p) => { p.settings.renderMode = "color"; });

  // v5: phim mẫu animatic ngày/đêm — cảnh đêm phải tối, có hào quang; giọng đọc offline
  await switchProject("create_project", { sample: 3 });
  const night = get().project.scenes.findIndex((s) => s.lighting.mode === "night_halo_bokeh"), nightStart = get().project.scenes.slice(0, night).reduce((a, s) => a + s.duration, 0);
  check("mẫu animatic", night > 0 && get().project.settings.artStyle === "animatic_ink" && get().project.settings.steppedFps === 12, `${get().project.scenes.length} cảnh, đêm từ cảnh ${night + 1}`);
  seek(0.6); await shot("animatic-ngay");
  seek(nightStart + get().project.scenes[night].duration * 0.6); await shot("animatic-dem");
  const v = await tool("generate_voiceover", { sceneId: get().project.scenes[0].id, text: "Hồi đó, tôi ngồi ngay sau lưng nó." }).then(() => "", (e) => String(e));
  check("generate_voiceover (say)", !v && !!get().project.scenes[0].audio.audioFile, v || String(get().project.scenes[0].audio.audioFile));

  // Âm thanh của dự án đọc được qua read_asset; đường dẫn thoát thư mục bị chặn
  const escaped = await invoke("read_asset", { rel: "../project.json" }).then(() => "đọc được!", (e) => String(e));
  check("read_asset chặn ..", escaped.includes("không hợp lệ"), escaped);
  check("MCP in-app", !!get().mcpUrl, String(get().mcpUrl));
  const projects = await invoke<unknown[]>("list_projects");
  check("list_projects", projects.length > 0, `${projects.length} dự án`);
  await log("SELFTEST DONE");
}
