// Zustand giữ bản sao Scene Graph để UI phản hồi tức thì; nguồn sự thật nằm ở Rust (Studio). Mỗi thay đổi được đẩy về Rust qua set_project,
// còn thay đổi từ agent / MCP đi chiều ngược lại qua sự kiện project-changed.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { produce } from "immer";
import { create } from "zustand";
import { clearAudio, startBgm, startVoice, stopAudio } from "./audio";
import type { CharacterAsset } from "./bindings/CharacterAsset";
import type { Project } from "./bindings/Project";
import type { Scene } from "./bindings/Scene";

export type Item = { id: string; label: string };
export type Catalog = { actions: Item[]; props: Item[]; backgrounds: Item[]; expressions: string[]; artStyles: (Item & { group: string; brush: string })[]; brushes: Item[]; views: Item[]; shots: Item[]; explainers: Item[]; vfx: Item[]; gagForms: Item[]; lightModes: Item[]; bokeh: Item[]; transitions: Item[]; hats: Item[]; fonts: string[]; voices: string[]; samples: string[]; characterPresets: CharacterAsset[] };
export type ToolSpec = { name: string; description: string; schema: Record<string, unknown> };
type Remote = { project: Project; dir: string | null; canUndo: boolean; canRedo: boolean; mcpUrl: string | null };
export type Sel = { type: "scene" | "actor" | "prop" | "text" | "action" | "vfx" | "explainer"; id: string; actorId?: string } | null;
const UI = { mute: false, bgm: true, loop: false, subs: true, grid: false, onion: false, pose: false, snap: true, zoom: 70 };
export const ASPECTS: Record<string, [number, number]> = { "16:9": [1920, 1080], "9:16": [1080, 1920], "1:1": [1080, 1080] };

interface State extends Remote {
  ready: boolean; catalog: Catalog; tools: ToolSpec[];
  time: number; playing: boolean; speed: number; sel: Sel; ui: typeof UI; busy: string | null; toast: string | null;
  /** record=false: không tạo bước undo (đang kéo thả, sau khi đã checkpoint()). */
  update(fn: (p: Project) => void, record?: boolean): void;
  checkpoint(): void;
}
export const useStudio = create<State>((set) => ({
  ready: false, catalog: null as unknown as Catalog, tools: [], project: null as unknown as Project, dir: null, canUndo: false, canRedo: false, mcpUrl: null,
  time: 0, playing: false, speed: 1, sel: null, ui: UI, busy: null, toast: null,
  update: (fn, record = true) => { set((s) => ({ project: produce(s.project, fn) })); push(record); },
  checkpoint: () => { needCheckpoint = true; },
}));
const get = useStudio.getState, set = useStudio.setState;
export const uid = (p: string) => `${p}_${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
export const fail = (e: unknown) => set({ toast: e instanceof Error ? e.message : String(e) });

// ---- Đồng bộ với Rust: gộp các thay đổi liên tiếp, gửi tuần tự để giữ đúng thứ tự ----
let dirty = false, needCheckpoint = false, flushing: Promise<void> | null = null;
function push(record: boolean) { dirty = true; needCheckpoint ||= record; void sync(); }
/** Chờ mọi thay đổi cục bộ tới được Rust (gọi trước khi xin khung hình hay gọi tool). */
export async function sync(): Promise<void> {
  // Lặp tới khi không còn gì chờ gửi: một lượt flush đang kết thúc có thể không kịp mang theo thay đổi vừa phát sinh
  while (dirty || flushing) await (flushing ??= flush().finally(() => { flushing = null; }));
}
async function flush() {
  try {
    while (dirty) {
      const checkpoint = needCheckpoint;
      dirty = needCheckpoint = false;
      await invoke("set_project", { project: get().project, checkpoint });
      if (checkpoint) set({ canUndo: true, canRedo: false });
    }
  } catch (e) { dirty = false; fail(e); apply(await invoke<Remote>("get_state")); } // Rust từ chối → lấy lại bản đúng
}
function apply(r: Remote) {
  set(r);
  const total = totalDuration(r.project);
  if (get().time >= total) set({ time: Math.max(0, total - 1e-3) });
}
/** Lấy lại Scene Graph từ Rust (sau khi agent/MCP/tool sửa). */
export async function refresh() { await sync(); const r = await invoke<Remote>("get_state"); if (!dirty) apply(r); }
export async function undo(redo = false) { await sync(); apply(await invoke<Remote>(redo ? "redo" : "undo")); }
/** Gọi tool của Studio (cùng đường với agent qua MCP). Trả về JSON kết quả. */
export async function tool<T = Record<string, string>>(name: string, args: Record<string, unknown>): Promise<T> {
  await sync();
  const r = await invoke<{ json?: T }>("call_tool", { name, args });
  await refresh();
  return r.json as T;
}
/** Đổi sang dự án khác: open_project | create_project. */
export const switchProject = (cmd: "open_project" | "create_project", args: Record<string, unknown>) => busy("Đang mở dự án…", async () => {
  pause(); await sync(); clearAudio();
  apply(await invoke<Remote>(cmd, args));
  set({ time: 0, sel: null });
});
export async function boot() {
  const report = (m: unknown) => void invoke("debug_log", { msg: String(m instanceof ErrorEvent ? `${m.message} @ ${m.filename}:${m.lineno}` : m instanceof PromiseRejectionEvent ? m.reason : m) });
  window.addEventListener("error", report); window.addEventListener("unhandledrejection", report);
  const r = await invoke<{ selftest: boolean; catalog: Catalog; tools: ToolSpec[]; state: Remote }>("init");
  set({ ...r.state, catalog: r.catalog, tools: r.tools, ready: true });
  if (r.selftest) void import("./selftest").then((m) => m.run()).catch(report);
  return listen("project-changed", () => void refresh().catch(fail));
}

// ---- Truy vấn thời gian ----
export const totalDuration = (p: Project) => p.scenes.reduce((a, s) => a + s.duration, 0);
export function locate(p: Project, T: number) {
  let start = 0;
  for (let i = 0; i < p.scenes.length; i++) { const sc = p.scenes[i]; if (T < start + sc.duration || i === p.scenes.length - 1) return { index: i, scene: sc, t: Math.min(T - start, sc.duration), start }; start += sc.duration; }
  throw new Error("Phim không có cảnh nào");
}
export const cur = (s = get()) => locate(s.project, s.time);
export const setUi = (patch: Partial<typeof UI>) => { set((s) => ({ ui: { ...s.ui, ...patch } })); if (get().playing) audio(); };
export const select = (sel: Sel) => set({ sel });
/** Sửa cảnh hiện tại (cảnh chứa playhead). */
export const updateScene = (fn: (sc: Scene, p: Project) => void, record = true) => { const i = cur().index; get().update((p) => fn(p.scenes[i], p), record); };

// ---- Playback ----
let raf = 0, last = 0, lastScene = -1;
function audio() {
  const s = get();
  if (s.ui.mute) return stopAudio();
  void startVoice(s.project, s.time, s.speed);
  if (s.ui.bgm) void startBgm(s.project, s.time, s.speed); else stopAudio("bgm");
}
export function seek(T: number) {
  const s = get(), total = totalDuration(s.project);
  set({ time: Math.max(0, Math.min(T, total - 1e-3)) });
  if (s.playing) { lastScene = cur().index; audio(); }
}
export function pause() { set({ playing: false }); cancelAnimationFrame(raf); stopAudio(); }
export function play() {
  const s = get();
  if (s.time >= totalDuration(s.project) - 0.05) set({ time: 0 });
  set({ playing: true }); last = performance.now(); lastScene = cur().index; audio();
  raf = requestAnimationFrame(tick);
}
function tick(now: number) {
  const s = get();
  if (!s.playing) return;
  const c = cur(s), total = totalDuration(s.project), T = s.time + ((now - last) / 1000) * s.speed;
  last = now;
  if (s.ui.loop && T >= c.start + c.scene.duration) { set({ time: c.start }); audio(); }
  else if (T >= total) { pause(); set({ time: 0 }); return; }
  else { set({ time: T }); const i = cur().index; if (i !== lastScene) { lastScene = i; if (!s.ui.mute) void startVoice(s.project, T, s.speed); } }
  raf = requestAnimationFrame(tick);
}
export const setSpeed = (speed: number) => { set({ speed }); if (get().playing) audio(); };

export async function busy<T>(label: string, fn: () => Promise<T>) {
  set({ busy: label, toast: null });
  try { return await fn(); } catch (e) { fail(e); } finally { set({ busy: null }); }
}
