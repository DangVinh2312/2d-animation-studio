// Sân khấu: hiển thị khung hình do renderer Rust vẽ + gizmo (kéo vị trí, co giãn, tay nắm IK) + thanh Playback.
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import type { Bone } from "./bindings/Bone";
import { cur, fail, pause, play, seek, select, setSpeed, setUi, sync, totalDuration, updateScene, useStudio } from "./store";
import { Btn, fmt } from "./ui";

type V = [number, number];
type Handle = { pos: V; origin: V; unit: number };
type Layout = {
  camera: { x: number; y: number; zoom: number };
  actors: { id: string; x: number; y: number; z: number; height: number; halfW: number; flip: number; handles: Record<Limb, Handle> }[];
  props: { id: string; x: number; y: number; r: number; z: number }[];
  explainers: { id: string; x: number; y: number; w: number; h: number }[];
  lint: { rule: string; actorId: string | null; message: string }[];
};
type Limb = Exclude<Bone, "hip" | "lean" | "head">;
const BONES: [Limb, string][] = [["hL", "#f472b6"], ["hR", "#38bdf8"], ["fL", "#fb923c"], ["fR", "#a3e635"]];
/** Bố cục của khung hình đang hiển thị (Rust trả kèm mỗi frame) — dùng để chọn/kéo đối tượng. */
let layout: Layout | null = null;

function overlay(ctx: CanvasRenderingContext2D, k: number) {
  const s = useStudio.getState(), { width: W, height: H } = s.project.settings, L = layout;
  if (s.playing || !L) return;
  ctx.save(); ctx.scale(k, k);
  if (s.ui.grid) {
    ctx.strokeStyle = "rgba(56,189,248,.6)"; ctx.lineWidth = 2;
    ctx.beginPath();
    for (const f of [1 / 3, 2 / 3]) { ctx.moveTo(W * f, 0); ctx.lineTo(W * f, H); ctx.moveTo(0, H * f); ctx.lineTo(W, H * f); }
    ctx.stroke();
    ctx.setLineDash([14, 10]); ctx.strokeRect(W * 0.05, H * 0.05, W * 0.9, H * 0.9); ctx.setLineDash([]); // vùng an toàn
  }
  const cam = L.camera;
  ctx.translate(W / 2, H / 2); ctx.scale(cam.zoom, cam.zoom); ctx.translate(-cam.x, -cam.y);
  ctx.strokeStyle = "#22d3ee"; ctx.lineWidth = 3 / cam.zoom; ctx.setLineDash([10, 8]);
  const actorId = s.sel?.type === "actor" ? s.sel.id : s.sel?.type === "action" ? s.sel.actorId : undefined, a = L.actors.find((x) => x.id === actorId);
  if (a) {
    ctx.strokeRect(a.x - a.halfW, a.y - a.height, a.halfW * 2, a.height);
    ctx.setLineDash([]); ctx.fillStyle = "#22d3ee"; ctx.fillRect(a.x + a.halfW - 12, a.y - a.height - 12, 24, 24); // tay nắm co giãn
    const keys = cur(s).scene.actors.find((x) => x.id === a.id)?.customKeyframes ?? [];
    if (s.ui.pose) for (const [b, color] of BONES) {
      const [x, y] = a.handles[b].pos;
      ctx.beginPath(); ctx.arc(x, y, 14, 0, 7);
      ctx.fillStyle = keys.some((q) => q.bone === b) ? color : "rgba(0,0,0,.45)"; ctx.fill();
      ctx.strokeStyle = color; ctx.lineWidth = 4; ctx.stroke();
    }
  }
  const pr = s.sel?.type === "prop" ? L.props.find((x) => x.id === s.sel!.id) : undefined;
  if (pr) { ctx.beginPath(); ctx.arc(pr.x, pr.y, pr.r, 0, 7); ctx.stroke(); }
  const ex = s.sel?.type === "explainer" ? L.explainers.find((x) => x.id === s.sel!.id) : undefined;
  if (ex) ctx.strokeRect(ex.x, ex.y, ex.w, ex.h);
  // Diễn viên dính cảnh báo bố cục → gạch chân cam
  ctx.setLineDash([]); ctx.strokeStyle = "#f59e0b"; ctx.lineWidth = 5 / cam.zoom;
  for (const w of L.lint) { const b = L.actors.find((x) => x.id === w.actorId); if (b) { ctx.beginPath(); ctx.moveTo(b.x - b.halfW, b.y + 8); ctx.lineTo(b.x + b.halfW, b.y + 8); ctx.stroke(); } }
  ctx.restore();
}

let painting = false, again = false, lastLint = "[]", onLint: (l: Layout["lint"]) => void = () => {};
/** Xin khung hình mới từ Rust; nếu trạng thái đổi trong lúc chờ thì xin tiếp ngay sau đó (không dồn hàng). */
async function paint(canvas: HTMLCanvasElement, cssW: number) {
  if (painting) { again = true; return; }
  painting = true;
  try {
    do {
      again = false;
      await sync();
      const s = useStudio.getState(), dpr = Math.min(window.devicePixelRatio || 1, 2);
      // Đang phát → giảm độ phân giải để giữ nhịp; dừng → nét theo màn hình
      const width = Math.round(Math.min(s.project.settings.width, s.playing ? Math.min(cssW, 800) : cssW * dpr));
      const buf = await invoke<ArrayBuffer>("frame", { t: s.time, width, subtitles: s.ui.subs, onion: s.ui.onion && !s.playing });
      const head = new Uint32Array(buf, 0, 3), [w, h, n] = head;
      layout = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 12, n)));
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      const ctx = canvas.getContext("2d")!;
      ctx.putImageData(new ImageData(new Uint8ClampedArray(buf, 12 + n, w * h * 4), w, h), 0, 0);
      overlay(ctx, w / s.project.settings.width);
      const lint = JSON.stringify(layout!.lint);
      if (!s.playing && lint !== lastLint) { lastLint = lint; onLint(layout!.lint); }
    } while (again);
  } catch (e) { fail(e); } finally { painting = false; }
}

export function Stage() {
  const wrap = useRef<HTMLDivElement>(null), ref = useRef<HTMLCanvasElement>(null);
  const [box, setBox] = useState({ w: 0, h: 0 });
  const W = useStudio((s) => s.project.settings.width), H = useStudio((s) => s.project.settings.height), fps = useStudio((s) => s.project.settings.fps), sketch = useStudio((s) => s.project.settings.renderMode === "sketch");
  const time = useStudio((s) => s.time), playing = useStudio((s) => s.playing), speed = useStudio((s) => s.speed), ui = useStudio((s) => s.ui);
  const total = useStudio((s) => totalDuration(s.project));
  const [lint, setLint] = useState<Layout["lint"]>([]), [showLint, setShowLint] = useState(false);
  useEffect(() => { onLint = setLint; return () => { onLint = () => {}; }; }, []);

  useEffect(() => {
    const el = wrap.current!;
    const fit = () => { const k = Math.min(el.clientWidth / W, el.clientHeight / H); setBox({ w: Math.floor(W * k), h: Math.floor(H * k) }); };
    const ro = new ResizeObserver(fit);
    ro.observe(el); fit();
    return () => ro.disconnect();
  }, [W, H]);

  useEffect(() => {
    if (!box.w) return;
    const req = () => void paint(ref.current!, box.w);
    req();
    return useStudio.subscribe((s, prev) => { if (s.project !== prev.project || s.time !== prev.time || s.ui !== prev.ui || s.sel !== prev.sel || s.playing !== prev.playing) req(); });
  }, [box]);

  // ---- Gizmo ----
  const drag = useRef<{ mode: "move" | "scale" | Limb; type: "actor" | "prop" | "explainer"; id: string; last: V; base: number; dist: number } | null>(null);
  const world = (e: React.PointerEvent): V => {
    const r = ref.current!.getBoundingClientRect(), c = layout?.camera ?? { x: W / 2, y: H / 2, zoom: 1 };
    return [(((e.clientX - r.left) / r.width) * W - W / 2) / c.zoom + c.x, (((e.clientY - r.top) / r.height) * H - H / 2) / c.zoom + c.y];
  };
  const down = (e: React.PointerEvent) => {
    pause();
    const s = useStudio.getState(), w = world(e), L = layout;
    if (!L) return;
    const begin = (d: NonNullable<typeof drag.current>) => { drag.current = d; s.checkpoint(); (e.target as Element).setPointerCapture(e.pointerId); };
    const a = s.sel?.type === "actor" ? L.actors.find((x) => x.id === s.sel!.id) : undefined;
    if (a) {
      if (s.ui.pose) for (const [b] of BONES) { const j = a.handles[b].pos; if (Math.hypot(w[0] - j[0], w[1] - j[1]) < 26) return begin({ mode: b, type: "actor", id: a.id, last: w, base: 0, dist: 0 }); }
      const hx = a.x + a.halfW, hy = a.y - a.height, scale = cur(s).scene.actors.find((x) => x.id === a.id)?.scale ?? 1;
      if (Math.hypot(w[0] - hx, w[1] - hy) < 30) return begin({ mode: "scale", type: "actor", id: a.id, last: w, base: scale, dist: Math.hypot(hx - a.x, hy - a.y) });
    }
    // Chọn đối tượng trên cùng (z lớn nhất) nằm dưới con trỏ
    const hits = [
      ...L.actors.filter((x) => Math.abs(w[0] - x.x) < x.halfW && w[1] > x.y - x.height && w[1] < x.y).map((x) => ({ type: "actor" as const, id: x.id, z: x.z })),
      ...L.props.filter((x) => Math.hypot(w[0] - x.x, w[1] - x.y) < x.r).map((x) => ({ type: "prop" as const, id: x.id, z: x.z })),
      ...L.explainers.filter((x) => w[0] > x.x && w[0] < x.x + x.w && w[1] > x.y && w[1] < x.y + x.h).map((x) => ({ type: "explainer" as const, id: x.id, z: -1 })), // dưới cùng: không chắn nhân vật đứng trước biểu đồ
    ].sort((p, q) => q.z - p.z);
    const hit = hits[0];
    select(hit ? { type: hit.type, id: hit.id } : null);
    if (hit) begin({ mode: "move", type: hit.type, id: hit.id, last: w, base: 0, dist: 0 });
  };
  const move = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const w = world(e), dx = w[0] - d.last[0], dy = w[1] - d.last[1], t = cur().t, la = layout?.actors.find((x) => x.id === d.id);
    updateScene((sc) => {
      const item = d.type === "actor" ? sc.actors.find((a) => a.id === d.id) : d.type === "prop" ? sc.props.find((x) => x.id === d.id) : sc.explainers.find((x) => x.id === d.id);
      if (!item) return;
      if (d.mode === "move") { item.x += dx; item.y += dy; }
      else if (!la) return;
      else if (d.mode === "scale") { if ("scale" in item) item.scale = Math.max(0.1, d.base * (Math.hypot(w[0] - la.x, w[1] - la.y) / d.dist)); }
      else {
        // Kéo tay nắm → đặt keyframe đích IK tại frame hiện tại (đơn vị: chiều dài tay/chân, x theo hướng mặt)
        const a = sc.actors.find((x) => x.id === d.id)!, h = la.handles[d.mode];
        const key = { time: Math.round(t * fps) / fps, bone: d.mode, x: ((w[0] - h.origin[0]) / h.unit) * la.flip, y: (w[1] - h.origin[1]) / h.unit };
        a.customKeyframes = [...a.customKeyframes.filter((q) => !(q.bone === key.bone && Math.abs(q.time - key.time) < 0.5 / fps)), key];
      }
    }, false);
    d.last = w;
  };

  const step = (n: number) => { pause(); seek(Math.round(useStudio.getState().time * fps + n) / fps); };
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-zinc-950">
      <div ref={wrap} className="flex min-h-0 flex-1 items-center justify-center overflow-hidden p-3">
        <canvas ref={ref} style={{ width: box.w, height: box.h }} className="touch-none rounded shadow-lg shadow-black/60" onPointerDown={down} onPointerMove={move} onPointerUp={() => (drag.current = null)} onPointerCancel={() => (drag.current = null)} />
      </div>
      <div className="flex flex-wrap items-center gap-1.5 border-t border-zinc-800 bg-zinc-900 px-3 py-1.5">
        <Btn title="Lùi 1 frame (←)" onClick={() => step(-1)}>⏮</Btn>
        <Btn title="Phát / Dừng (Space)" active={playing} onClick={() => (playing ? pause() : play())} className="w-10">{playing ? "❚❚" : "▶"}</Btn>
        <Btn title="Tiến 1 frame (→)" onClick={() => step(1)}>⏭</Btn>
        <span className="mx-1 font-mono text-xs text-zinc-300">{fmt(time)} / {fmt(total)}</span>
        <select className="rounded bg-zinc-800 px-1 py-1 text-xs" value={speed} onChange={(e) => setSpeed(+e.target.value)}>{[0.5, 1, 1.5, 2].map((v) => <option key={v} value={v}>{v}x</option>)}</select>
        <span className="mx-1 h-4 w-px bg-zinc-700" />
        <span className="flex overflow-hidden rounded" title="Animatic nét phác (dựng nhanh) ↔ dựng màu đầy đủ">
          <Btn className="rounded-none" active={sketch} onClick={() => useStudio.getState().update((p) => { p.settings.renderMode = "sketch"; })}>✎ Sketch</Btn>
          <Btn className="rounded-none" active={!sketch} onClick={() => useStudio.getState().update((p) => { p.settings.renderMode = "color"; })}>◐ Color</Btn>
        </span>
        <Btn active={ui.onion} title="Bóng mờ tư thế trước/sau (chỉ ở chế độ Sketch)" onClick={() => setUi({ onion: !ui.onion })}>Onion</Btn>
        <Btn active={ui.pose} title="Chọn nhân vật rồi kéo các tay nắm tay/chân để đặt keyframe tư thế (IK)" onClick={() => setUi({ pose: !ui.pose })}>Chỉnh tư thế</Btn>
        <span className="mx-1 h-4 w-px bg-zinc-700" />
        <Btn active={!ui.mute} onClick={() => setUi({ mute: !ui.mute })}>Tiếng</Btn>
        <Btn active={ui.bgm} onClick={() => setUi({ bgm: !ui.bgm })}>Âm nền</Btn>
        <Btn active={ui.loop} onClick={() => setUi({ loop: !ui.loop })}>Lặp cảnh</Btn>
        <Btn active={ui.subs} onClick={() => setUi({ subs: !ui.subs })}>Phụ đề</Btn>
        <Btn active={ui.grid} onClick={() => setUi({ grid: !ui.grid })}>Lưới</Btn>
        {!!lint.length && !playing && <span className="relative ml-auto">
          <Btn className="bg-amber-700 text-white hover:bg-amber-600" title="Composition Linter: lỗi bố cục điện ảnh ở khung hình này" onClick={() => setShowLint(!showLint)}>⚠ {lint.length} cảnh báo bố cục</Btn>
          {showLint && <ul className="absolute right-0 bottom-8 z-40 w-96 space-y-1 rounded border border-amber-700 bg-zinc-900 p-2 text-xs text-amber-200 shadow-xl">{lint.map((w, i) => <li key={i} className="cursor-pointer hover:text-white" onClick={() => w.actorId && select({ type: "actor", id: w.actorId })}>• {w.message}</li>)}</ul>}
        </span>}
      </div>
    </div>
  );
}
