// Timeline 5 track: Cảnh · Chữ · Lời · VFX · Động tác. Kéo thân clip để dời, kéo mép để co giãn.
import { useRef } from "react";
import type { Easing } from "./bindings/Easing";
import type { Project } from "./bindings/Project";
import type { PropInst } from "./bindings/PropInst";
import type { Scene } from "./bindings/Scene";
import { cur, pause, seek, select, setUi, totalDuration, uid, undo, updateScene, useStudio } from "./store";
import { Btn, Thumb } from "./ui";

/* eslint-disable @typescript-eslint/no-explicit-any */
const lerp = (a: number, b: number, k: number) => a + (b - a) * k;
// Khớp với studio_core::math::ease / prop_pos (chỉ dùng để tách cảnh cho liền mạch)
const ease = (e: Easing, t: number) => (e === "linear" ? t : e === "cubicOut" ? 1 - (1 - t) ** 3 : e === "elasticOut" ? (t <= 0 ? 0 : t >= 1 ? 1 : 2 ** (-10 * t) * Math.sin(((t * 10 - 0.75) * 2 * Math.PI) / 3) + 1) : t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);
function propPos(pr: PropInst, t: number): [number, number] {
  const f = pr.fly;
  if (!f || t <= f.startTime) return [pr.x, pr.y];
  const u = Math.max(0, Math.min(1, (t - f.startTime) / Math.max(1e-3, f.endTime - f.startTime)));
  return [lerp(pr.x, f.toX, u), lerp(pr.y, f.toY, u) - f.height * 4 * u * (1 - u)];
}
/** Sao chép sâu, cấp id mới và nối lại các tham chiếu nội bộ (actorId, speakerId, propId của VFX). */
function cloneWithIds<T>(o: T): T {
  const map = new Map<string, string>(), c = JSON.parse(JSON.stringify(o));
  const walk = (v: any, f: (o: any) => void) => { if (Array.isArray(v)) v.forEach((x) => walk(x, f)); else if (v && typeof v === "object") { f(v); Object.values(v).forEach((x) => walk(x, f)); } };
  walk(c, (v) => { if (typeof v.id === "string") { const n = uid("c"); map.set(v.id, n); v.id = n; } });
  walk(c, (v) => { for (const k of ["actorId", "speakerId"]) if (map.has(v[k])) v[k] = map.get(v[k]); if ("kind" in v && "scale" in v && map.has(v.propId)) v.propId = map.get(v.propId); });
  return c;
}

/** Tách cảnh tại t thành 2 cảnh nối tiếp, giữ liền mạch vị trí/di chuyển/máy quay. */
function splitScene(p: Project, i: number, t: number) {
  const a = p.scenes[i];
  if (t < 0.2 || t > a.duration - 0.2) return;
  const b: Scene = cloneWithIds(JSON.parse(JSON.stringify(a))), old = a.duration, k = ease(a.camera.easing, t / old), cam = a.camera;
  const mid = { x: lerp(cam.x, cam.toX ?? cam.x, k), y: lerp(cam.y, cam.toY ?? cam.y, k), zoom: lerp(cam.zoom, cam.toZoom ?? cam.zoom, k) };
  if (cam.toX !== undefined || cam.toY !== undefined || cam.toZoom !== undefined) { Object.assign(b.camera, { ...mid, toX: cam.toX ?? cam.x, toY: cam.toY ?? cam.y, toZoom: cam.toZoom ?? cam.zoom }); Object.assign(a.camera, { toX: mid.x, toY: mid.y, toZoom: mid.zoom }); }
  b.camera.shakes = cam.shakes.filter((s) => s.time >= t).map((s) => ({ ...s, time: s.time - t }));
  a.camera.shakes = cam.shakes.filter((s) => s.time < t);
  a.duration = t; b.duration = old - t; b.name = a.name + " (2)"; b.transition = "cut"; b.audio = { text: "" };
  a.actors.forEach((A, n) => {
    const B = b.actors[n], all = A.actions;
    let bx = A.x, by = A.y;
    A.actions = []; B.actions = [];
    for (const c of all) {
      if (c.endTime <= t) { A.actions.push(c); bx += c.dx ?? 0; by += c.dy ?? 0; }
      else if (c.startTime >= t) B.actions.push({ ...c, id: uid("ac"), startTime: c.startTime - t, endTime: c.endTime - t });
      else {
        const f = (t - c.startTime) / (c.endTime - c.startTime), part = (v?: number, m = f) => (v ? v * m : undefined);
        A.actions.push({ ...c, endTime: t, dx: part(c.dx), dy: part(c.dy) });
        B.actions.push({ ...c, id: uid("ac"), startTime: 0, endTime: c.endTime - t, dx: part(c.dx, 1 - f), dy: part(c.dy, 1 - f) });
        bx += (c.dx ?? 0) * f; by += (c.dy ?? 0) * f;
      }
    }
    B.x = bx; B.y = by;
    B.customKeyframes = A.customKeyframes.filter((q) => q.time >= t).map((q) => ({ ...q, time: q.time - t }));
    A.customKeyframes = A.customKeyframes.filter((q) => q.time < t);
    B.faceSwaps = A.faceSwaps.filter((q) => q.time >= t).map((q) => ({ ...q, time: q.time - t }));
    A.faceSwaps = A.faceSwaps.filter((q) => q.time < t);
  });
  a.props.forEach((A, n) => {
    const B = b.props[n], f = A.fly;
    if (!f) return;
    [B.x, B.y] = propPos(A, t);
    B.fly = f.startTime >= t ? { ...f, startTime: f.startTime - t, endTime: f.endTime - t } : undefined; // ponytail: quỹ đạo đang bay dở bị chốt tại điểm tách
  });
  const cut = <T extends { startTime: number; endTime: number }>(list: T[]) => [list.filter((c) => c.startTime < t).map((c) => ({ ...c, endTime: Math.min(c.endTime, t) })), list.filter((c) => c.endTime > t)] as const;
  const [ta, tb] = cut(a.subtitles), [va] = cut(a.vfx), [, vb] = cut(b.vfx);
  a.subtitles = ta; a.vfx = va;
  b.subtitles = tb.map((c) => ({ ...c, id: uid("t"), actorId: c.actorId && b.actors[a.actors.findIndex((x) => x.id === c.actorId)]?.id, startTime: Math.max(0, c.startTime - t), endTime: c.endTime - t }));
  b.vfx = vb.map((c) => ({ ...c, startTime: Math.max(0, c.startTime - t), endTime: c.endTime - t }));
  p.scenes.splice(i + 1, 0, b);
}

export const ops = {
  split() {
    const s = useStudio.getState(), { index, t } = cur(s), sel = s.sel;
    s.update((p) => {
      const sc = p.scenes[index];
      const list = sel?.type === "text" ? sc.subtitles : sel?.type === "action" ? sc.actors.find((a) => a.id === sel.actorId)?.actions : undefined;
      const c = list?.find((x) => x.id === sel!.id);
      if (list && c && t > c.startTime + 0.05 && t < c.endTime - 0.05) { (list as any[]).push({ ...c, id: uid("c"), startTime: t }); c.endTime = t; }
      else splitScene(p, index, t);
    });
  },
  duplicate() {
    const s = useStudio.getState(), { index } = cur(s), sel = s.sel;
    s.update((p) => {
      const sc = p.scenes[index];
      if (sel?.type === "actor") { const a = sc.actors.find((x) => x.id === sel.id); if (a) sc.actors.push({ ...cloneWithIds(a), x: a.x + 120 }); }
      else if (sel?.type === "prop") { const a = sc.props.find((x) => x.id === sel.id); if (a) sc.props.push({ ...cloneWithIds(a), x: a.x + 80 }); }
      else if (sel?.type === "text" || sel?.type === "vfx") { const list: any[] = sel.type === "text" ? sc.subtitles : sc.vfx, a = list.find((x) => x.id === sel.id); if (a) list.push({ ...a, id: uid("c"), startTime: Math.min(a.endTime, sc.duration - 0.5), endTime: Math.min(sc.duration, a.endTime * 2 - a.startTime) }); }
      else if (sel?.type === "action") { const list = sc.actors.find((x) => x.id === sel.actorId)?.actions, a = list?.find((x) => x.id === sel.id); if (list && a) list.push({ ...a, id: uid("ac"), startTime: a.endTime, endTime: a.endTime * 2 - a.startTime }); }
      else p.scenes.splice(index + 1, 0, { ...cloneWithIds(sc), name: sc.name + " (bản sao)" });
    });
  },
  remove() {
    const s = useStudio.getState(), { index } = cur(s), sel = s.sel;
    s.update((p) => {
      const sc = p.scenes[index];
      if (sel?.type === "explainer") sc.explainers = sc.explainers.filter((x) => x.id !== sel.id);
      else if (sel?.type === "actor") { sc.actors = sc.actors.filter((x) => x.id !== sel.id); sc.props = sc.props.filter((x) => x.attach?.actorId !== sel.id); sc.vfx = sc.vfx.filter((x) => x.actorId !== sel.id); }
      else if (sel?.type === "prop") { sc.props = sc.props.filter((x) => x.id !== sel.id); sc.vfx = sc.vfx.filter((x) => x.propId !== sel.id); }
      else if (sel?.type === "text") sc.subtitles = sc.subtitles.filter((x) => x.id !== sel.id);
      else if (sel?.type === "vfx") sc.vfx = sc.vfx.filter((x) => x.id !== sel.id);
      else if (sel?.type === "action") { const a = sc.actors.find((x) => x.id === sel.actorId); if (a) a.actions = a.actions.filter((x) => x.id !== sel.id); }
      else if (p.scenes.length > 1) p.scenes.splice(index, 1);
    });
    select(null);
    seek(useStudio.getState().time);
  },
  addScene() {
    const s = useStudio.getState(), { index, scene, start } = cur(s), { width, height } = s.project.settings;
    // Giữ bối cảnh + dàn diễn viên, bỏ hành động
    const sc: Scene = { id: uid("s"), name: `Cảnh ${s.project.scenes.length + 1}`, duration: 4, backgroundId: scene.backgroundId, transition: "fade", transitionDuration: 0.5, transitionDensity: 1, camera: { x: width / 2, y: height / 2, zoom: 1, roll: 0, easing: "easeInOut", shakes: [] }, props: [], explainers: [], vfx: [], audio: { text: "" }, subtitles: [], lighting: { ...scene.lighting, cones: [] },
      actors: scene.actors.map((a) => ({ ...a, id: uid("a"), actions: [], customKeyframes: [], faceSwaps: [], gags: [] })) };
    s.update((p) => { p.scenes.splice(index + 1, 0, sc); });
    seek(start + scene.duration);
  },
};

function Clip({ x, w, top = 2, h, cls, selected, edges = "lr", onSelect, onDrag, children, title }: { x: number; w: number; top?: number; h: number; cls: string; selected?: boolean; edges?: "lr" | "r" | ""; onSelect: () => void; onDrag?: (mode: "m" | "l" | "r", ds: number) => void; children?: React.ReactNode; title?: string }) {
  const d = useRef<{ mode: "m" | "l" | "r"; x0: number } | null>(null);
  return (
    <div title={title} style={{ left: x, width: Math.max(w, 6), top, height: h }}
      className={`absolute flex touch-none items-center gap-1 overflow-hidden rounded border px-1 text-[10px] leading-none select-none ${cls} ${selected ? "border-white ring-1 ring-white" : "border-black/40"}`}
      onPointerDown={(e) => {
        pause(); onSelect();
        if (!onDrag) return;
        const r = e.currentTarget.getBoundingClientRect(), ox = e.clientX - r.left;
        const mode = edges.includes("r") && ox > r.width - 7 ? "r" : edges.includes("l") && ox < 7 ? "l" : "m";
        if (mode === "m" && edges === "r") return;
        d.current = { mode, x0: e.clientX };
        useStudio.getState().checkpoint();
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => { if (d.current && onDrag) { onDrag(d.current.mode, (e.clientX - d.current.x0) / useStudio.getState().ui.zoom); d.current.x0 = e.clientX; } }}
      onPointerUp={() => (d.current = null)} onPointerCancel={() => (d.current = null)}>
      {children}
      {edges.includes("r") && <span className="absolute top-0 right-0 h-full w-1.5 cursor-ew-resize bg-white/30" />}
      {edges.includes("l") && <span className="absolute top-0 left-0 h-full w-1.5 cursor-ew-resize bg-white/30" />}
    </div>
  );
}

const ROW = 20;
export function Timeline() {
  const p = useStudio((s) => s.project), time = useStudio((s) => s.time), sel = useStudio((s) => s.sel), ui = useStudio((s) => s.ui), canUndo = useStudio((s) => s.canUndo), canRedo = useStudio((s) => s.canRedo), cat = useStudio((s) => s.catalog);
  const z = ui.zoom, total = totalDuration(p), curIndex = cur().index, look = p.settings;
  const actionLabel = (id: string) => cat.actions.find((a) => a.id === id)?.label ?? id;
  const starts: number[] = [];
  p.scenes.reduce((at, sc) => (starts.push(at), at + sc.duration), 0);
  const rows = Math.max(2, ...p.scenes.map((s) => s.actors.length));
  // Hút mép: bám lưới 0.1s. Kéo thả cộng dồn delta thô rồi mới làm tròn để không bị "kẹt".
  const acc = useRef(0);
  const span = (c: { startTime: number; endTime: number }, mode: "m" | "l" | "r", ds: number, max: number) => {
    acc.current += ds;
    const step = ui.snap ? Math.trunc(acc.current * 10) / 10 : acc.current;
    if (!step) return;
    acc.current -= step;
    const r = (v: number) => (ui.snap ? Math.round(v * 10) / 10 : v), len = c.endTime - c.startTime;
    if (mode === "m") { c.startTime = r(Math.max(0, Math.min(max - 0.1, c.startTime + step))); c.endTime = c.startTime + len; }
    if (mode === "l") c.startTime = r(Math.max(0, Math.min(c.endTime - 0.1, c.startTime + step)));
    if (mode === "r") c.endTime = r(Math.max(c.startTime + 0.1, c.endTime + step));
  };
  const drag = (i: number, pick: (sc: Scene) => { startTime: number; endTime: number } | undefined) => (m: "m" | "l" | "r", ds: number) => useStudio.getState().update((pr) => { const x = pick(pr.scenes[i]); if (x) span(x, m, ds, pr.scenes[i].duration); }, false);
  const scrub = (e: React.PointerEvent) => { const r = e.currentTarget.getBoundingClientRect(); seek((e.clientX - r.left) / z); };
  const tick = z >= 60 ? 1 : z >= 25 ? 2 : 5;
  const label = (s: string) => <div className="flex items-center border-b border-zinc-800 px-2 text-[11px] text-zinc-400">{s}</div>;

  return (
    <div className="flex h-64 shrink-0 flex-col border-t border-zinc-800 bg-zinc-900">
      <div className="flex items-center gap-1.5 border-b border-zinc-800 px-2 py-1">
        <Btn title="Hoàn tác (⌘Z)" disabled={!canUndo} onClick={() => void undo()}>↶</Btn><Btn title="Làm lại (⇧⌘Z)" disabled={!canRedo} onClick={() => void undo(true)}>↷</Btn>
        <span className="mx-1 h-4 w-px bg-zinc-700" />
        <Btn title="Tách clip đang chọn hoặc cảnh tại playhead (S)" onClick={ops.split}>✂ Tách</Btn>
        <Btn title="Nhân bản đối tượng đang chọn hoặc cảnh (⌘D)" onClick={ops.duplicate}>⧉ Nhân bản</Btn>
        <Btn title="Xóa đối tượng đang chọn hoặc cảnh (Delete)" onClick={ops.remove}>🗑 Xóa</Btn>
        <Btn onClick={ops.addScene}>+ Cảnh</Btn>
        <Btn className="ml-auto" active={ui.snap} onClick={() => setUi({ snap: !ui.snap })}>Hút mép</Btn>
        <input title="Zoom timeline" type="range" min={15} max={200} value={z} onChange={(e) => setUi({ zoom: +e.target.value })} className="w-28" />
      </div>
      <div className="flex min-h-0 flex-1 overflow-y-auto">
        <div className="grid w-16 shrink-0 border-r border-zinc-800" style={{ gridTemplateRows: `20px 52px 46px 30px 20px ${rows * ROW + 4}px` }}>
          <div className="border-b border-zinc-800" />{label("Cảnh")}{label("Chữ")}{label("Lời")}{label("VFX")}{label("Động tác")}
        </div>
        <div className="min-w-0 flex-1 overflow-x-auto">
          <div className="relative" style={{ width: total * z + 200 }} onPointerDown={() => (acc.current = 0)}>
            {/* Thước thời gian */}
            <div className="relative h-5 cursor-pointer touch-none border-b border-zinc-800" onPointerDown={(e) => { pause(); e.currentTarget.setPointerCapture(e.pointerId); scrub(e); }} onPointerMove={(e) => { if (e.buttons) scrub(e); }}>
              {Array.from({ length: Math.ceil(total / tick) + 1 }, (_, i) => <span key={i} className="absolute top-0 h-full border-l border-zinc-700 pl-0.5 text-[9px] text-zinc-500" style={{ left: i * tick * z }}>{i * tick}s</span>)}
            </div>
            {/* Cảnh */}
            <div className="relative h-[52px] border-b border-zinc-800">
              {p.scenes.map((sc, i) => (
                <Clip key={sc.id} x={starts[i] * z} w={sc.duration * z - 1} h={47} edges="r" cls={i === curIndex ? "bg-sky-900" : "bg-zinc-800"} selected={sel?.type === "scene" && sel.id === sc.id} title={`${sc.name} — ${sc.duration.toFixed(1)}s (kéo mép phải để đổi thời lượng)`}
                  onSelect={() => { select({ type: "scene", id: sc.id }); if (i !== cur().index) seek(starts[i]); }}
                  onDrag={(_m, ds) => useStudio.getState().update((pr) => { const c = { startTime: 0, endTime: pr.scenes[i].duration }; span(c, "r", ds, 1e9); pr.scenes[i].duration = Math.max(0.5, c.endTime); }, false)}>
                  <Thumb kind="scene" id={sc.id} dep={sc} dep2={look} w={Math.round((41 * look.width) / look.height)} h={41} /><span className="truncate text-zinc-200">{i + 1}. {sc.name}</span>
                </Clip>
              ))}
            </div>
            {/* Chữ */}
            <div className="relative h-[46px] border-b border-zinc-800">
              {p.scenes.flatMap((sc, i) => sc.subtitles.map((c) => (
                <Clip key={c.id} x={(starts[i] + c.startTime) * z} w={(Math.min(c.endTime, sc.duration) - c.startTime) * z - 1} top={2 + ["title", "bubble", "subtitle"].indexOf(c.kind) * 14} h={13} cls={c.kind === "title" ? "bg-amber-700" : c.kind === "bubble" ? "bg-emerald-700" : "bg-indigo-700"} selected={sel?.id === c.id} title={c.text}
                  onSelect={() => { if (i !== cur().index) seek(starts[i] + c.startTime); select({ type: "text", id: c.id }); }} onDrag={drag(i, (s) => s.subtitles.find((q) => q.id === c.id))}>
                  <span className="truncate text-white">{c.text}</span>
                </Clip>
              )))}
            </div>
            {/* Lời */}
            <div className="relative h-[30px] border-b border-zinc-800">
              {p.scenes.map((sc, i) => {
                const f = sc.audio.lipSyncFrames;
                if (!sc.audio.text && !f) return null;
                return (
                  <div key={sc.id} className="absolute top-0.5 h-[25px] overflow-hidden rounded border border-black/40 bg-teal-950 px-1 text-[10px] text-teal-200" style={{ left: starts[i] * z, width: sc.duration * z - 1 }} title={sc.audio.text}>
                    {f ? <svg width={(f.length / 30) * z} height={25} preserveAspectRatio="none" viewBox={`0 0 ${f.length} 2`} className="absolute top-0 left-0"><path d={f.map((v, k) => `M${k},${1 - v}V${1 + v}`).join("")} stroke="#2dd4bf" strokeWidth={0.7} /></svg> : <span className="leading-[23px] whitespace-nowrap opacity-70">(chưa có giọng) {sc.audio.text}</span>}
                  </div>
                );
              })}
            </div>
            {/* VFX */}
            <div className="relative h-5 border-b border-zinc-800">
              {p.scenes.flatMap((sc, i) => sc.vfx.map((c) => (
                <Clip key={c.id} x={(starts[i] + c.startTime) * z} w={(Math.min(c.endTime, sc.duration) - c.startTime) * z - 1} top={2} h={15} cls="bg-yellow-700" selected={sel?.id === c.id} title={cat.vfx.find((v) => v.id === c.kind)?.label}
                  onSelect={() => { if (i !== cur().index) seek(starts[i] + c.startTime); select({ type: "vfx", id: c.id }); }} onDrag={drag(i, (s) => s.vfx.find((q) => q.id === c.id))}>
                  <span className="truncate text-white">✸ {cat.vfx.find((v) => v.id === c.kind)?.label}</span>
                </Clip>
              )))}
            </div>
            {/* Động tác */}
            <div className="relative" style={{ height: rows * ROW + 4 }}>
              {p.scenes.flatMap((sc, i) => sc.actors.flatMap((a, row) => [
                ...a.actions.map((c) => (
                  <Clip key={c.id} x={(starts[i] + c.startTime) * z} w={(c.endTime - c.startTime) * z - 1} top={row * ROW + 2} h={ROW - 2} cls={["bg-rose-800", "bg-cyan-800", "bg-lime-800", "bg-fuchsia-800"][row % 4]} selected={sel?.id === c.id} title={`${p.assets.characters.find((x) => x.id === a.characterId)?.name}: ${actionLabel(c.actionName)}`}
                    onSelect={() => { if (i !== cur().index) seek(starts[i] + c.startTime); select({ type: "action", id: c.id, actorId: a.id }); }} onDrag={drag(i, (s) => s.actors[row]?.actions.find((q) => q.id === c.id))}>
                    <span className="truncate text-white">{actionLabel(c.actionName)}</span>
                  </Clip>
                )),
                ...a.customKeyframes.map((k, n) => <span key={a.id + n} title={`Keyframe ${k.bone} — bấm để xóa`} onClick={() => { seek(starts[i] + k.time); updateScene((s2) => { const ac = s2.actors.find((q) => q.id === a.id); if (ac) ac.customKeyframes = ac.customKeyframes.filter((q) => !(q.bone === k.bone && q.time === k.time)); }); }} className="absolute z-10 size-2 rotate-45 cursor-pointer bg-yellow-300" style={{ left: (starts[i] + k.time) * z - 4, top: row * ROW + 7 }} />),
                ...a.faceSwaps.map((k, n) => <span key={a.id + "f" + n} title={`Đổi mặt: ${k.expression ?? "theo hành động"}`} className="absolute z-10 size-2 rounded-full bg-pink-400" style={{ left: (starts[i] + k.time) * z - 4, top: row * ROW + 7 }} />),
              ]))}
            </div>
            {/* Playhead */}
            <div className="pointer-events-none absolute top-0 bottom-0 z-20 w-px bg-red-500" style={{ left: time * z }}><div className="absolute -top-0 -left-1.5 size-0 border-x-[6px] border-t-8 border-x-transparent border-t-red-500" /></div>
          </div>
        </div>
      </div>
    </div>
  );
}
