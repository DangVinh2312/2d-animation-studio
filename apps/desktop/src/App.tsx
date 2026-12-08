// Khung Studio 5 khu: Top Bar · Sidebar · Stage · Inspector (+ Agent) · Timeline
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { useAgent } from "./Agent";
import { Inspector } from "./Inspector";
import { Sidebar } from "./Sidebar";
import { Stage } from "./Stage";
import { boot, busy, cur, fail, pause, play, seek, sync, tool, totalDuration, undo, useStudio } from "./store";
import { ops, Timeline } from "./Timeline";
import { Btn, fmt } from "./ui";

const Dot = ({ on }: { on: boolean }) => <span className={`inline-block size-2 rounded-full ${on ? "bg-emerald-400" : "bg-zinc-600"}`} />;

function TopBar() {
  const title = useStudio((s) => s.project.title), scenes = useStudio((s) => s.project.scenes.length), total = useStudio((s) => totalDuration(s.project));
  const index = useStudio((s) => cur(s).index), time = useStudio((s) => s.time), busyLabel = useStudio((s) => s.busy), toast = useStudio((s) => s.toast), mcpUrl = useStudio((s) => s.mcpUrl), sketch = useStudio((s) => s.project.settings.renderMode === "sketch");
  const hasKey = useAgent((s) => s.providers.some((p) => p.available)), aiBusy = useAgent((s) => s.running);
  const [exp, setExp] = useState<{ done: number; total: number } | null>(null), [mcp, setMcp] = useState(false), [note, setNote] = useState("");
  useEffect(() => { const un = listen<[number, number]>("export-progress", (e) => setExp({ done: e.payload[0], total: e.payload[1] })); return () => void un.then((f) => f()); }, []);

  const snapshot = async () => {
    const s = useStudio.getState(), path = await save({ defaultPath: `${s.project.title}-${fmt(s.time).replace(":", "m")}s.png`, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (path) { await sync(); await invoke("save_png", { t: s.time, path }).then(() => setNote(`Đã lưu ${path}`), fail); }
  };
  const exportVideo = async () => {
    pause();
    const out = await save({ defaultPath: `${useStudio.getState().project.title}.mp4`, filters: [{ name: "Video MP4", extensions: ["mp4"] }] });
    if (!out) return;
    setExp({ done: 0, total: 0 }); setNote("");
    try { await sync(); setNote(`Đã xuất ${await invoke<string>("export_video", { out })}`); } catch (e) { fail(e); } finally { setExp(null); }
  };
  const config = JSON.stringify({ mcpServers: { "2d-animation-studio": { url: mcpUrl } } }, null, 2);

  return (
    <header className="relative flex h-11 shrink-0 items-center gap-3 border-b border-zinc-800 bg-zinc-900 px-3">
      <span className="text-sm font-bold text-sky-400">▶ 2D Animation Studio</span>
      <span className="max-w-56 truncate text-sm text-zinc-200">{title}</span>
      <span className="text-xs text-zinc-500">Cảnh {index + 1}/{scenes} · <span className="font-mono">{fmt(time)} / {fmt(total)}</span> · {sketch ? "✎ Sketch" : "◐ Color"}</span>
      <span className={`ml-auto max-w-[30%] truncate text-xs ${toast ? "cursor-pointer text-red-400" : "text-violet-300"}`} title={toast ?? note} onClick={() => { useStudio.setState({ toast: null }); setNote(""); }}>{busyLabel ?? (toast ? `⚠ ${toast}` : note)}</span>
      <span className="flex items-center gap-1.5 text-xs text-zinc-400" title={hasKey ? "Có agent CLI trên máy (tab ✦ Agent)" : "Chưa thấy claude / codex / agy trong PATH"}><Dot on={hasKey} />Agent{aiBusy ? "…" : ""}</span>
      <button type="button" className="flex items-center gap-1.5 text-xs text-zinc-400 hover:text-white" title="MCP server cho agent ngoài (Claude Code / Codex / Antigravity…)" onClick={() => setMcp(!mcp)}><Dot on={!!mcpUrl} />MCP</button>
      <Btn onClick={snapshot}>Lưu ảnh khung</Btn>
      <Btn title="Xuất bảng phân cảnh: mỗi cảnh một ô kèm lời kể" onClick={async () => { const outputPath = await save({ defaultPath: `${title}-storyboard.png`, filters: [{ name: "PNG", extensions: ["png"] }] }); if (outputPath) void busy("Đang dựng storyboard…", async () => { await tool("export_storyboard", { outputPath }); setNote(`Đã lưu ${outputPath}`); }); }}>Storyboard</Btn>
      <Btn className="bg-sky-600 text-white hover:bg-sky-500" disabled={!!exp} onClick={exportVideo}>Xuất Video (.mp4)</Btn>
      {mcp && (
        <div className="absolute top-10 right-3 z-50 w-96 space-y-2 rounded border border-zinc-700 bg-zinc-900 p-3 text-xs shadow-xl">
          {mcpUrl ? <>
            <p className="text-zinc-300">MCP server đang chạy tại <span className="font-mono text-emerald-300 select-text">{mcpUrl}</span> (Streamable HTTP, chỉ trong máy này). LLM ngoài sửa phim → sân khấu cập nhật ngay.</p>
            <pre className="overflow-x-auto rounded bg-zinc-950 p-2 text-[11px] text-zinc-400 select-text">{config}</pre>
            <div className="flex gap-1.5"><Btn onClick={() => void navigator.clipboard.writeText(config)}>Chép cấu hình</Btn><Btn onClick={() => setMcp(false)}>Đóng</Btn></div>
            <p className="text-zinc-500">Client chỉ hỗ trợ stdio: dùng binary <span className="font-mono">studio-mcp --project &lt;thư mục .studio&gt;</span> (đóng app trước để tránh hai bên cùng ghi).</p>
          </> : <p className="text-amber-400">MCP server chưa khởi động được.</p>}
        </div>
      )}
      {exp && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70">
          <div className="w-96 space-y-3 rounded-lg border border-zinc-700 bg-zinc-900 p-5 text-sm">
            <div>{exp.total ? `Đang dựng khung hình ${exp.done}/${exp.total}…` : "Đang chuẩn bị FFmpeg (lần đầu cần tải về, khoảng 80MB)…"}</div>
            <div className="h-2 overflow-hidden rounded bg-zinc-800"><div className="h-full bg-sky-500 transition-all" style={{ width: `${exp.total ? (exp.done / exp.total) * 100 : 0}%` }} /></div>
            <Btn onClick={() => void invoke("cancel_export")}>Hủy</Btn>
          </div>
        </div>
      )}
    </header>
  );
}

export default function App() {
  const ready = useStudio((s) => s.ready);
  const [error, setError] = useState("");
  useEffect(() => {
    const un = boot().catch((e) => setError(String(e)));
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest("input,textarea,select")) return;
      const s = useStudio.getState(), mod = e.metaKey || e.ctrlKey, fps = s.project.settings.fps;
      if (e.code === "Space") s.playing ? pause() : play();
      else if (mod && e.key.toLowerCase() === "z") void undo(e.shiftKey);
      else if (mod && e.key.toLowerCase() === "d") ops.duplicate();
      else if ((e.key === "Delete" || e.key === "Backspace") && s.sel && s.sel.type !== "scene") ops.remove();
      else if (e.key.toLowerCase() === "s" && !mod) ops.split();
      else if (e.key === "ArrowLeft" || e.key === "ArrowRight") { pause(); seek(Math.round(s.time * fps + (e.key === "ArrowLeft" ? -1 : 1)) / fps); }
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", key);
    return () => { void un.then((f) => f?.()); window.removeEventListener("keydown", key); };
  }, []);
  if (!ready) return <div className="flex h-screen items-center justify-center text-sm text-zinc-400">{error || "Đang mở Studio…"}</div>;
  return (
    <div className="flex h-screen min-w-[1100px] flex-col overflow-hidden bg-zinc-950 text-zinc-100">
      <TopBar />
      <div className="flex min-h-0 flex-1"><Sidebar /><Stage /><Inspector /></div>
      <Timeline />
    </div>
  );
}
