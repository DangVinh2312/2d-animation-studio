// Bảng phải: thuộc tính đối tượng đang chọn · phong cách & cấu hình phim · cảnh, máy quay, Comic VFX · ghi chú · Agent.
import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import type { CharacterAsset } from "./bindings/CharacterAsset";
import type { Easing } from "./bindings/Easing";
import type { Explainer } from "./bindings/Explainer";
import type { ExplainerKind } from "./bindings/ExplainerKind";
import type { View } from "./bindings/View";
import type { Expression } from "./bindings/Expression";
import type { Project } from "./bindings/Project";
import type { Scene } from "./bindings/Scene";
import type { VfxKind } from "./bindings/VfxKind";
import { Agent } from "./Agent";
import type { GagForm } from "./bindings/GagForm";
import { pickFile } from "./Sidebar";
import { ASPECTS, busy, cur, fail, select, tool, uid, updateScene, useStudio } from "./store";
import { Area, Btn, Color, Field, Num, Range, Section, Sel, Txt } from "./ui";

const EASINGS: [string, string][] = [["linear", "Đều"], ["easeInOut", "Mượt"], ["cubicOut", "Chậm dần"], ["elasticOut", "Nảy"]];
const opt = (list: readonly string[]): [string, string][] => list.map((v) => [v, v]);
const Pair = ({ children }: { children: React.ReactNode }) => <div className="flex gap-1">{children}</div>;

/** Đổi khổ hình: co giãn mọi tọa độ theo tỉ lệ mới. */
function setAspect(p: Project, aspect: string) {
  const [W, H] = ASPECTS[aspect], kx = W / p.settings.width, ky = H / p.settings.height, ks = Math.min(W, H) / Math.min(p.settings.width, p.settings.height);
  p.settings.width = W; p.settings.height = H;
  for (const sc of p.scenes) {
    const c = sc.camera;
    c.x *= kx; c.y *= ky; if (c.toX !== undefined) c.toX *= kx; if (c.toY !== undefined) c.toY *= ky;
    for (const a of sc.actors) { a.x *= kx; a.y *= ky; a.scale *= ks; }
    for (const pr of sc.props) { pr.x *= kx; pr.y *= ky; if (!pr.attach) pr.scale *= ks; if (pr.fly) { pr.fly.toX *= kx; pr.fly.toY *= ky; pr.fly.height *= ky; } }
    for (const v of sc.vfx) { v.x *= kx; v.y *= ky; }
    for (const t of sc.subtitles) { if (t.x !== undefined) t.x *= kx; if (t.y !== undefined) t.y *= ky; }
    for (const e of sc.explainers) { e.x *= kx; e.y *= ky; e.w *= kx; e.h *= ky; }
  }
}
/** Thêm đồ họa giải thích (vẽ lộ nét dần) tại playhead. */
function addExplainer(kind: ExplainerKind) {
  const { t } = cur(), { width: W, height: H } = useStudio.getState().project.settings, id = uid("ex");
  const box: Partial<Explainer> = { bar_chart: { values: [3, 5, 8], labels: ["A", "B", "C"], text: "Biểu đồ" }, line_chart: { values: [2, 3, 5, 9], labels: ["Q1", "Q2", "Q3", "Q4"], text: "Tăng trưởng" }, counter: { values: [0, 100], text: "{}%", x: W * 0.3, w: W * 0.4, h: H * 0.2 }, arrow: { x: W * 0.35, y: H * 0.5, w: W * 0.2, h: -H * 0.15 }, circle: { x: W * 0.4, y: H * 0.35, w: W * 0.2, h: H * 0.22 }, equation: { text: "a² + b² = c²", h: H * 0.14 } }[kind];
  updateScene((sc) => { sc.explainers.push({ id, kind, x: W * 0.25, y: H * 0.2, w: W * 0.5, h: H * 0.45, values: [], labels: [], text: "", color: "#e63946", startTime: Math.round(t * 10) / 10, endTime: Math.min(sc.duration, Math.round((t + 4) * 10) / 10), reveal: 1.2, ...box }); });
  select({ type: "explainer", id });
}
/** Thêm Comic VFX tại playhead, bám theo diễn viên / đạo cụ nếu có. */
function addVfx(kind: VfxKind, bind: { actorId?: string; propId?: string } = {}) {
  const { t } = cur(), { width: W, height: H } = useStudio.getState().project.settings, id = uid("v");
  updateScene((sc) => { sc.vfx.push({ id, kind, x: W / 2, y: H / 2, scale: 1, startTime: Math.round(t * 10) / 10, endTime: Math.min(sc.duration, Math.round((t + 1) * 10) / 10), ...bind }); });
  select({ type: "vfx", id });
}

function Selection({ scene, t }: { scene: Scene; t: number }) {
  const sel = useStudio((s) => s.sel), p = useStudio((s) => s.project), update = useStudio((s) => s.update), cat = useStudio((s) => s.catalog);
  if (!sel || sel.type === "scene") return null;
  const actions: [string, string][] = cat.actions.map((a) => [a.id, a.label]), vfxLabel = (k: string) => cat.vfx.find((v) => v.id === k)?.label ?? k;
  const actors: [string, string][] = scene.actors.map((a) => [a.id, p.assets.characters.find((c) => c.id === a.characterId)?.name ?? "?"]);
  const del = (fn: (sc: Scene) => void) => <Btn className="w-full bg-red-900/60 hover:bg-red-800" onClick={() => { updateScene(fn); select(null); }}>Xóa</Btn>;

  if (sel.type === "actor") {
    const a = scene.actors.find((x) => x.id === sel.id), ch = p.assets.characters.find((c) => c.id === a?.characterId);
    if (!a || !ch) return null;
    const set = (fn: (x: NonNullable<typeof a>) => void) => updateScene((sc) => fn(sc.actors.find((x) => x.id === sel.id)!));
    const setCh = (patch: Partial<CharacterAsset>) => update((pr) => { Object.assign(pr.assets.characters.find((c) => c.id === ch.id)!, patch); });
    const tk = Math.round(t * 100) / 100;
    return (
      <>
        <Section title="Diễn viên">
          <Field label="Nhân vật"><Sel value={a.characterId} onChange={(v) => set((x) => { x.characterId = v; })} options={p.assets.characters.map((c) => [c.id, c.name])} /></Field>
          <Field label="Vị trí X / Y"><Pair><Num value={a.x} onChange={(v) => set((x) => { x.x = v; })} /><Num value={a.y} onChange={(v) => set((x) => { x.y = v; })} /></Pair></Field>
          <Field label="Tỉ lệ"><Num value={a.scale} step={0.05} min={0.1} onChange={(v) => set((x) => { x.scale = v; })} /></Field>
          <Field label="Lớp (z)"><Num value={a.zIndex} onChange={(v) => set((x) => { x.zIndex = v; })} /></Field>
          <Field label="Góc nhìn"><Sel value={a.view} onChange={(v) => set((x) => { x.view = v as View; })} options={cat.views.map((v) => [v.id, v.label])} /></Field>
          <Field label="Nhìn theo"><Sel value={a.lookAt?.targetId ?? ""} onChange={(v) => set((x) => { x.lookAt = v ? { targetId: v } : undefined; })} options={[["", "Thẳng phía trước"], ...actors.filter(([id]) => id !== a.id), ...scene.props.map((x): [string, string] => [x.id, cat.props.find((q) => q.id === x.propId)?.label ?? x.propId])]} /></Field>
          <Field label="Quay người tại playhead"><Sel value="" onChange={(v) => { if (v) set((x) => { x.turns = [...x.turns.filter((q) => Math.abs(q.time - tk) > 0.01), v === "flip" ? { time: tk, flipX: !x.flipX } : { time: tk, view: v as View }]; }); }} options={[["", "— chọn hướng mới —"], ...cat.views.map((v): [string, string] => [v.id, v.label]), ["flip", "⇋ Quay mặt sang bên kia"]]} /></Field>
          {!!a.turns.length && <div className="flex flex-wrap gap-1.5">{[...a.turns].sort((x, y) => x.time - y.time).map((k) => <Btn key={k.time} title="Bấm để xóa" onClick={() => set((x) => { x.turns = x.turns.filter((q) => q.time !== k.time); })}>{k.view ?? "⇋"} @{k.time.toFixed(1)}s ✕</Btn>)}</div>}
          <Field label="Kiểu chi"><Sel value={a.limbMode ?? ""} onChange={(v) => set((x) => { x.limbMode = (v || undefined) as typeof a.limbMode; })} options={[["", "Theo phong cách"], ["anatomical", "Giải phẫu (gập khớp)"], ["rubber_hose", "Rubber hose (uốn cong)"]]} /></Field>
          <Field label={`Squash & Stretch (${a.squash.toFixed(1)})`}><Range min={0} max={3} step={0.1} value={a.squash} onChange={(v) => set((x) => { x.squash = v; })} /></Field>
          <div className="flex flex-wrap gap-1.5"><Btn active={a.flipX} onClick={() => set((x) => { x.flipX = !x.flipX; })}>⇋ Lật ngang</Btn>
            {!!a.customKeyframes.length && <Btn onClick={() => set((x) => { x.customKeyframes = []; })}>Xóa {a.customKeyframes.length} keyframe tư thế</Btn>}</div>
          <Field label="+ Hành động"><Sel value="" onChange={(v) => { if (!v) return; const id = uid("ac"); set((x) => { x.actions.push({ id, actionName: v, startTime: t, endTime: Math.max(t + 1, Math.min(scene.duration, t + 2)), easing: "easeInOut" }); }); select({ type: "action", id, actorId: a.id }); }} options={[["", "— chọn tại playhead —"], ...actions]} /></Field>
          {del((sc) => { sc.actors = sc.actors.filter((x) => x.id !== sel.id); sc.props = sc.props.filter((x) => x.attach?.actorId !== sel.id); sc.vfx = sc.vfx.filter((x) => x.actorId !== sel.id); })}
        </Section>
        <Section title="Animatic: tiền cảnh & biến hình gag">
          <label className="flex items-center gap-2 text-xs text-zinc-400"><input type="checkbox" checked={a.foreground} onChange={(e) => set((x) => { x.foreground = e.target.checked; })} />Tiền cảnh che góc (vẽ trên cùng, bỏ qua hào quang)</label>
          <Field label="Gag tại playhead (1.5s)"><Sel value="" onChange={(v) => { if (v) set((x) => { x.gags.push({ form: v as GagForm, startTime: tk, endTime: Math.min(scene.duration, tk + 1.5) }); }); }} options={[["", "+ Thêm…"], ...cat.gagForms.map((g): [string, string] => [g.id, g.label])]} /></Field>
          {a.gags.map((g, i) => <Btn key={i} className="block w-full truncate text-left" title="Bấm để xóa" onClick={() => set((x) => { x.gags.splice(i, 1); })}>✕ {cat.gagForms.find((x) => x.id === g.form)?.label} · {g.startTime.toFixed(1)}–{g.endTime.toFixed(1)}s</Btn>)}
        </Section>
        <Section title="Đổi mặt tức thì & Comic VFX">
          <Field label="Mặt tại playhead"><Sel value="" onChange={(v) => { if (v) set((x) => { x.faceSwaps = [...x.faceSwaps.filter((f) => Math.abs(f.time - tk) > 0.01), { time: tk, expression: v === "-" ? undefined : (v as Expression) }]; }); }} options={[["", "— cắt sang biểu cảm —"], ...opt(cat.expressions), ["-", "↩ trả về theo hành động"]]} /></Field>
          <div className="flex flex-wrap gap-1.5">{[...a.faceSwaps].sort((x, y) => x.time - y.time).map((f) => <Btn key={f.time} title="Bấm để xóa" onClick={() => set((x) => { x.faceSwaps = x.faceSwaps.filter((q) => q.time !== f.time); })}>{f.expression ?? "↩"} @{f.time.toFixed(1)}s ✕</Btn>)}</div>
          <div className="flex gap-1.5"><Btn onClick={() => addVfx("sweat", { actorId: a.id })}>+ Giọt mồ hôi</Btn><Btn onClick={() => addVfx("shock", { actorId: a.id })}>+ Tia giật mình</Btn></div>
        </Section>
        <Section title="Tạo hình nhân vật">
          <Field label="Tên"><Txt value={ch.name} onChange={(v) => setCh({ name: v })} /></Field>
          <Field label="Da / Tóc"><Pair><Color value={ch.skin} onChange={(v) => setCh({ skin: v })} /><Color value={ch.hair} onChange={(v) => setCh({ hair: v })} /></Pair></Field>
          <Field label="Áo / Quần"><Pair><Color value={ch.top} onChange={(v) => setCh({ top: v })} /><Color value={ch.bottom} onChange={(v) => setCh({ bottom: v })} /></Pair></Field>
          <Field label="Kiểu tóc"><Sel value={ch.hairStyle} onChange={(v) => setCh({ hairStyle: v as CharacterAsset["hairStyle"] })} options={[["short", "Ngắn"], ["long", "Dài"], ["bun", "Búi"], ["spiky", "Dựng"], ["bald", "Trọc"]]} /></Field>
          <Field label="Mũ"><Sel value={ch.hat} onChange={(v) => setCh({ hat: v as CharacterAsset["hat"] })} options={cat.hats.map((h) => [h.id, h.label])} /></Field>
          <Field label="Trang phục"><Sel value={ch.outfit} onChange={(v) => setCh({ outfit: v as CharacterAsset["outfit"] })} options={[["casual", "Đời thường"], ["striped", "Áo sọc"], ["student", "Học sinh (ba lô)"], ["soldier", "Bộ đội"], ["ancient", "Cổ trang"]]} /></Field>
          <Field label="Dáng người"><Sel value={ch.build ?? "normal"} onChange={(v) => setCh({ build: v as CharacterAsset["build"] })} options={[["normal", "Bình thường"], ["slim", "Gầy"], ["chubby", "Mập"], ["tall", "Cao"], ["small", "Nhỏ con"], ["broad", "Vai rộng"]]} /></Field>
        </Section>
      </>
    );
  }
  if (sel.type === "action") {
    const c = scene.actors.find((a) => a.id === sel.actorId)?.actions.find((x) => x.id === sel.id);
    if (!c) return null;
    const set = (fn: (x: NonNullable<typeof c>) => void) => updateScene((sc) => fn(sc.actors.find((a) => a.id === sel.actorId)!.actions.find((x) => x.id === sel.id)!));
    return (
      <Section title="Khối hành động">
        <Field label="Hành động"><Sel value={c.actionName} onChange={(v) => set((x) => { x.actionName = v; })} options={actions} /></Field>
        <Field label="Bắt đầu / Kết thúc"><Pair><Num value={c.startTime} step={0.1} min={0} onChange={(v) => set((x) => { x.startTime = Math.min(v, x.endTime - 0.1); })} /><Num value={c.endTime} step={0.1} onChange={(v) => set((x) => { x.endTime = Math.max(v, x.startTime + 0.1); })} /></Pair></Field>
        <Field label="Nhịp vào"><Sel value={c.easing} onChange={(v) => set((x) => { x.easing = v as Easing; })} options={EASINGS} /></Field>
        <Field label="Biểu cảm"><Sel value={c.expression ?? ""} onChange={(v) => set((x) => { x.expression = (v || undefined) as Expression | undefined; })} options={[["", "Theo hành động"], ...opt(cat.expressions)]} /></Field>
        <Field label="Di chuyển X / Y (px)"><Pair><Num value={c.dx ?? 0} step={10} onChange={(v) => set((x) => { x.dx = v || undefined; })} /><Num value={c.dy ?? 0} step={10} onChange={(v) => set((x) => { x.dy = v || undefined; })} /></Pair></Field>
        {del((sc) => { const a = sc.actors.find((x) => x.id === sel.actorId)!; a.actions = a.actions.filter((x) => x.id !== sel.id); })}
      </Section>
    );
  }
  if (sel.type === "prop") {
    const pr = scene.props.find((x) => x.id === sel.id);
    if (!pr) return null;
    const set = (fn: (x: NonNullable<typeof pr>) => void) => updateScene((sc) => fn(sc.props.find((x) => x.id === sel.id)!));
    return (
      <Section title={`Đạo cụ — ${cat.props.find((x) => x.id === pr.propId)?.label ?? p.assets.props.find((x) => x.id === pr.propId)?.name ?? pr.propId}`}>
        <Field label="Gắn vào tay"><Sel value={pr.attach ? `${pr.attach.actorId}|${pr.attach.hand}` : ""} onChange={(v) => set((x) => { const [actorId, hand] = v.split("|"); x.attach = v ? { actorId, hand: hand as "L" | "R" } : undefined; })} options={[["", "Không (đặt trên sân khấu)"], ...actors.flatMap(([id, n]): [string, string][] => [[`${id}|R`, `${n} — tay phải`], [`${id}|L`, `${n} — tay trái`]])]} /></Field>
        {!pr.attach && <Field label="Vị trí X / Y"><Pair><Num value={pr.x} onChange={(v) => set((x) => { x.x = v; })} /><Num value={pr.y} onChange={(v) => set((x) => { x.y = v; })} /></Pair></Field>}
        <Field label="Tỉ lệ / Xoay°"><Pair><Num value={pr.scale} step={0.1} min={0.1} onChange={(v) => set((x) => { x.scale = v; })} /><Num value={pr.rotation} step={5} onChange={(v) => set((x) => { x.rotation = v; })} /></Pair></Field>
        <Field label={`Độ uốn cong (${pr.bend.toFixed(2)})`}><input type="range" min={-1} max={1} step={0.05} value={pr.bend} title="Đạo cụ cầm tay còn tự uốn theo tốc độ vung" onChange={(e) => set((x) => { x.bend = +e.target.value; })} className="w-full" /></Field>
        <Field label="Lớp (z)"><Num value={pr.zIndex} onChange={(v) => set((x) => { x.zIndex = v; })} /></Field>
        {!pr.attach && (pr.fly ? (
          <>
            <Field label="Bay tới X / Y"><Pair><Num value={pr.fly.toX} onChange={(v) => set((x) => { x.fly!.toX = v; })} /><Num value={pr.fly.toY} onChange={(v) => set((x) => { x.fly!.toY = v; })} /></Pair></Field>
            <Field label="Độ cao parabol"><Num value={pr.fly.height} step={10} onChange={(v) => set((x) => { x.fly!.height = v; })} /></Field>
            <Field label="Từ giây / đến giây"><Pair><Num value={pr.fly.startTime} step={0.1} min={0} onChange={(v) => set((x) => { x.fly!.startTime = v; })} /><Num value={pr.fly.endTime} step={0.1} onChange={(v) => set((x) => { x.fly!.endTime = v; })} /></Pair></Field>
            <div className="flex flex-wrap gap-1.5">
              <Btn onClick={() => { const f = pr.fly!, id = uid("v"); updateScene((sc) => { sc.vfx.push({ id, kind: "speed_lines", x: pr.x, y: pr.y, scale: 1, startTime: f.startTime, endTime: f.endTime, propId: pr.id }); }); }}>+ Vạch tốc độ bám theo</Btn>
              <Btn onClick={() => set((x) => { x.fly = undefined; })}>Bỏ quỹ đạo bay</Btn>
            </div>
          </>
        ) : <Btn onClick={() => set((x) => { x.fly = { toX: x.x + 500, toY: x.y, height: 250, startTime: t, endTime: Math.min(scene.duration, t + 1.5) }; })}>+ Quỹ đạo bay (parabol)</Btn>)}
        {del((sc) => { sc.props = sc.props.filter((x) => x.id !== sel.id); sc.vfx = sc.vfx.filter((x) => x.propId !== sel.id); })}
      </Section>
    );
  }
  if (sel.type === "vfx") {
    const v = scene.vfx.find((x) => x.id === sel.id);
    if (!v) return null;
    const set = (fn: (x: NonNullable<typeof v>) => void) => updateScene((sc) => fn(sc.vfx.find((x) => x.id === sel.id)!));
    return (
      <Section title={`Comic VFX — ${vfxLabel(v.kind)}`}>
        <Field label="Loại"><Sel value={v.kind} onChange={(k) => set((x) => { x.kind = k as VfxKind; })} options={cat.vfx.map((x) => [x.id, x.label])} /></Field>
        <Field label="Bắt đầu / Kết thúc"><Pair><Num value={v.startTime} step={0.1} min={0} onChange={(n) => set((x) => { x.startTime = Math.min(n, x.endTime - 0.1); })} /><Num value={v.endTime} step={0.1} onChange={(n) => set((x) => { x.endTime = Math.max(n, x.startTime + 0.1); })} /></Pair></Field>
        <Field label="Bám theo diễn viên"><Sel value={v.actorId ?? ""} onChange={(id) => set((x) => { x.actorId = id || undefined; })} options={[["", "Không"], ...actors]} /></Field>
        <Field label="Bám theo đạo cụ bay"><Sel value={v.propId ?? ""} onChange={(id) => set((x) => { x.propId = id || undefined; })} options={[["", "Không"], ...scene.props.filter((x) => x.fly).map((x): [string, string] => [x.id, cat.props.find((q) => q.id === x.propId)?.label ?? x.propId])]} /></Field>
        {!v.actorId && !v.propId && <Field label="Vị trí X / Y"><Pair><Num value={v.x} step={10} onChange={(n) => set((x) => { x.x = n; })} /><Num value={v.y} step={10} onChange={(n) => set((x) => { x.y = n; })} /></Pair></Field>}
        <Field label="Tỉ lệ"><Num value={v.scale} step={0.1} min={0.1} onChange={(n) => set((x) => { x.scale = n; })} /></Field>
        {del((sc) => { sc.vfx = sc.vfx.filter((x) => x.id !== sel.id); })}
      </Section>
    );
  }
  if (sel.type === "explainer") {
    const e = scene.explainers.find((x) => x.id === sel.id);
    if (!e) return null;
    const set = (fn: (x: Explainer) => void) => updateScene((sc) => fn(sc.explainers.find((x) => x.id === sel.id)!));
    const chart = e.kind === "bar_chart" || e.kind === "line_chart";
    return (
      <Section title={`Đồ họa giải thích — ${cat.explainers.find((x) => x.id === e.kind)?.label ?? e.kind}`}>
        <Field label="Loại"><Sel value={e.kind} onChange={(v) => set((x) => { x.kind = v as ExplainerKind; })} options={cat.explainers.map((x) => [x.id, x.label])} /></Field>
        {e.kind !== "arrow" && e.kind !== "circle" && <Field label={e.kind === "counter" ? "Mẫu chữ ({} = số)" : e.kind === "equation" ? "Công thức" : "Tiêu đề"}><Txt value={e.text} onChange={(v) => set((x) => { x.text = v; })} /></Field>}
        {(chart || e.kind === "counter") && <Field label={e.kind === "counter" ? "Từ, đến" : "Giá trị (cách nhau dấu phẩy)"}><Txt value={e.values.join(", ")} onChange={(v) => set((x) => { x.values = v.split(",").map((n) => parseFloat(n)).filter(Number.isFinite); })} /></Field>}
        {chart && <Field label="Nhãn"><Txt value={e.labels.join(", ")} onChange={(v) => set((x) => { x.labels = v.split(",").map((l) => l.trim()); })} /></Field>}
        <Field label="Màu"><Color value={e.color} onChange={(v) => set((x) => { x.color = v; })} /></Field>
        <Field label={e.kind === "arrow" ? "Điểm đầu X / Y" : "Vị trí X / Y"}><Pair><Num value={e.x} step={10} onChange={(v) => set((x) => { x.x = v; })} /><Num value={e.y} step={10} onChange={(v) => set((x) => { x.y = v; })} /></Pair></Field>
        <Field label={e.kind === "arrow" ? "Vectơ tới điểm cuối" : "Rộng / Cao"}><Pair><Num value={e.w} step={10} onChange={(v) => set((x) => { x.w = v; })} /><Num value={e.h} step={10} onChange={(v) => set((x) => { x.h = v; })} /></Pair></Field>
        <Field label="Bắt đầu / Kết thúc"><Pair><Num value={e.startTime} step={0.1} min={0} onChange={(v) => set((x) => { x.startTime = Math.min(v, x.endTime - 0.1); })} /><Num value={e.endTime} step={0.1} onChange={(v) => set((x) => { x.endTime = Math.max(v, x.startTime + 0.1); })} /></Pair></Field>
        <Field label="Thời gian vẽ lộ nét (s)"><Num value={e.reveal} step={0.1} min={0.1} onChange={(v) => set((x) => { x.reveal = v; })} /></Field>
        {del((sc) => { sc.explainers = sc.explainers.filter((x) => x.id !== sel.id); })}
      </Section>
    );
  }
  const c = scene.subtitles.find((x) => x.id === sel.id);
  if (!c) return null;
  const set = (fn: (x: NonNullable<typeof c>) => void) => updateScene((sc) => fn(sc.subtitles.find((x) => x.id === sel.id)!));
  return (
    <Section title="Chữ">
      <Field label="Loại"><Sel value={c.kind} onChange={(v) => set((x) => { x.kind = v as typeof c.kind; })} options={[["subtitle", "Phụ đề"], ["title", "Tiêu đề"], ["bubble", "Bong bóng thoại"], ["chapter", "Thẻ chương"]]} /></Field>
      <Area value={c.text} onChange={(v) => set((x) => { x.text = v; })} />
      <Field label="Bắt đầu / Kết thúc"><Pair><Num value={c.startTime} step={0.1} min={0} onChange={(v) => set((x) => { x.startTime = Math.min(v, x.endTime - 0.1); })} /><Num value={c.endTime} step={0.1} onChange={(v) => set((x) => { x.endTime = Math.max(v, x.startTime + 0.1); })} /></Pair></Field>
      {c.kind === "bubble" && <Field label="Bám theo"><Sel value={c.actorId ?? ""} onChange={(v) => set((x) => { x.actorId = v || undefined; })} options={[["", "Vị trí tự do"], ...actors]} /></Field>}
      <Field label="X / Y (trống = tự động)"><Pair><Num value={c.x} onChange={(v) => set((x) => { x.x = v; })} /><Num value={c.y} onChange={(v) => set((x) => { x.y = v; })} /></Pair></Field>
      <Btn onClick={() => set((x) => { x.x = undefined; x.y = undefined; })}>Vị trí tự động</Btn>
      {del((sc) => { sc.subtitles = sc.subtitles.filter((x) => x.id !== sel.id); })}
    </Section>
  );
}

function Properties() {
  const p = useStudio((s) => s.project), update = useStudio((s) => s.update), scene = useStudio((s) => cur(s).scene), t = useStudio((s) => cur(s).t), cat = useStudio((s) => s.catalog), sel = useStudio((s) => s.sel);
  const st = p.settings, cam = scene.camera, { width: W, height: H } = st;
  const setS = (fn: (s: Project["settings"]) => void) => update((pr) => fn(pr.settings));
  const setCam = (fn: (c: Scene["camera"]) => void) => updateScene((sc) => fn(sc.camera));
  const sc0 = st.styleConfig, preset = cat.artStyles.find((x) => x.id === st.artStyle);
  const setStyle = (fn: (c: typeof sc0) => void) => setS((s) => fn(s.styleConfig));
  const target = (sel?.type === "actor" ? sel.id : sel?.type === "action" ? sel.actorId : undefined) ?? scene.actors[0]?.id;
  return (
    <>
      <Selection scene={scene} t={t} />
      <Section title="Phong cách">
        <Field label="Kiểu vẽ"><Sel value={st.artStyle} onChange={(v) => setS((s) => { s.artStyle = v as typeof st.artStyle; s.styleConfig = { lineWeight: 1, lightAngle: s.styleConfig.lightAngle, palette: s.styleConfig.palette }; })} options={cat.artStyles.map((s) => [s.id, s.label, s.group])} /></Field>
        <Field label="Chế độ dựng"><Sel value={st.renderMode} onChange={(v) => setS((s) => { s.renderMode = v as typeof st.renderMode; })} options={[["color", "Color — dựng màu đầy đủ"], ["sketch", "Sketch — Animatic nét phác"]]} /></Field>
        <Field label="Nét bút"><Sel value={sc0.brush ?? ""} onChange={(v) => setStyle((c) => { c.brush = (v || undefined) as typeof c.brush; })} options={[["", `Theo phong cách (${cat.brushes.find((b) => b.id === preset?.brush)?.label ?? "mặc định"})`], ...cat.brushes.map((b): [string, string] => [b.id, b.label])]} /></Field>
        <Field label={`Độ dày nét (×${sc0.lineWeight.toFixed(1)})`}><Range min={0.4} max={2.5} step={0.1} value={sc0.lineWeight} onChange={(v) => setStyle((c) => { c.lineWeight = v; })} /></Field>
        <Field label={`Vân giấy (${sc0.grain?.toFixed(2) ?? "tự động"})`}><Range min={0} max={1} step={0.05} value={sc0.grain ?? 0} onChange={(v) => setStyle((c) => { c.grain = v; })} /></Field>
        <Field label={`Rung nét — Boil (${sc0.boil?.toFixed(1) ?? "tự động"})`}><Range min={0} max={2} step={0.1} value={sc0.boil ?? 0} onChange={(v) => setStyle((c) => { c.boil = v; })} /></Field>
        <Field label={`Hướng sáng (${Math.round(sc0.lightAngle)}°)`}><Range min={0} max={360} step={5} value={sc0.lightAngle} onChange={(v) => setStyle((c) => { c.lightAngle = v; })} /></Field>
        <Field label="Viền Sel-out"><Sel value={sc0.selOut === undefined ? "" : String(sc0.selOut)} onChange={(v) => setStyle((c) => { c.selOut = v ? v === "true" : undefined; })} options={[["", "Theo phong cách"], ["true", "Viền theo màu mảng"], ["false", "Viền mực"]]} /></Field>
        <Field label="Kiểu chi"><Sel value={sc0.limbMode ?? ""} onChange={(v) => setStyle((c) => { c.limbMode = (v || undefined) as typeof c.limbMode; })} options={[["", "Theo phong cách"], ["anatomical", "Giải phẫu (gập khớp)"], ["rubber_hose", "Rubber hose (uốn cong)"]]} /></Field>
        <Btn onClick={() => setS((s) => { s.styleConfig = { lineWeight: 1, lightAngle: 45, palette: s.styleConfig.palette }; })}>↺ Về mặc định của phong cách</Btn>
        <div className="flex flex-wrap items-center gap-1.5">
          <Btn onClick={() => busy("Đang phân tích ảnh…", async () => { const path = await pickFile([{ name: "Ảnh", extensions: ["png", "jpg", "jpeg", "webp"] }]); if (path) await tool("analyze_reference_image", { imagePath: path, mode: "style", apply: true }); })}>Lấy phong cách từ ảnh tham chiếu…</Btn>
          {st.styleConfig.palette.map((c, i) => <span key={i} title={c} className="size-4 rounded-sm border border-zinc-700" style={{ background: c }} />)}
        </div>
      </Section>
      <Section title="Cơ bản">
        <Field label="Tên phim"><Txt value={p.title} onChange={(v) => update((pr) => { pr.title = v; })} /></Field>
        <Field label="Khổ hình"><Sel value={Object.keys(ASPECTS).find((k) => ASPECTS[k][0] === W && ASPECTS[k][1] === H) ?? "16:9"} onChange={(v) => update((pr) => setAspect(pr, v))} options={opt(Object.keys(ASPECTS))} /></Field>
        <Field label="FPS"><Sel value={String(st.fps)} onChange={(v) => setS((s) => { s.fps = +v; })} options={opt(["24", "30", "60"])} /></Field>
        <Field label="Nhịp vẽ tay"><Sel value={String(st.steppedFps)} onChange={(v) => setS((s) => { s.steppedFps = +v; })} options={[["0", "Mượt (theo FPS)"], ["12", "Giữ hình 12 FPS"], ["8", "Giữ hình 8 FPS"]]} /></Field>
        <Field label="Nhạc nền"><div className="flex items-center gap-1"><Btn onClick={() => busy("Đang nhập nhạc…", async () => { const path = await pickFile([{ name: "Âm thanh", extensions: ["mp3", "wav", "m4a", "ogg"] }]); if (!path) return; const rel = await invoke<string>("import_file", { path }); setS((s) => { s.bgmFile = rel; }); })}>{st.bgmFile ? "Đổi" : "Chọn tệp…"}</Btn>{st.bgmFile && <Btn onClick={() => setS((s) => { s.bgmFile = undefined; })}>✕</Btn>}</div></Field>
        <Field label="Âm lượng nhạc"><input type="range" min={0} max={1} step={0.05} value={st.bgmVolume} onChange={(e) => setS((s) => { s.bgmVolume = +e.target.value; })} className="w-full" /></Field>
        <Field label="Font chữ"><Sel value={st.font} onChange={(v) => setS((s) => { s.font = v; })} options={opt(cat.fonts)} /></Field>
        <Field label="Nền phụ đề"><Sel value={st.subtitleBg} onChange={(v) => setS((s) => { s.subtitleBg = v; })} options={[["rgba(0,0,0,0.55)", "Đen mờ"], ["rgba(0,0,0,0)", "Trong suốt"], ["rgba(20,40,90,0.75)", "Xanh đậm"], ["rgba(255,214,10,0.85)", "Vàng"]]} /></Field>
      </Section>
      <Section title={`Cảnh — ${scene.name}`}>
        <Field label="Tên cảnh"><Txt value={scene.name} onChange={(v) => updateScene((sc) => { sc.name = v; })} /></Field>
        <Field label="Thời lượng (s)"><Num value={scene.duration} step={0.1} min={0.5} onChange={(v) => updateScene((sc) => { sc.duration = Math.max(0.5, v); })} /></Field>
        <Field label="Bối cảnh"><Sel value={scene.backgroundId} onChange={(v) => updateScene((sc) => { sc.backgroundId = v; })} options={[...cat.backgrounds.map((b): [string, string] => [b.id, b.label]), ...p.assets.backgrounds.map((b): [string, string] => [b.id, b.name])]} /></Field>
        <Field label="Chuyển cảnh vào"><Sel value={scene.transition} onChange={(v) => updateScene((sc) => { sc.transition = v as Scene["transition"]; })} options={cat.transitions.map((x) => [x.id, x.label])} /></Field>
        {scene.transition !== "cut" && <Field label={scene.transition === "engrave" ? "Thời lượng / Mật độ nét" : "Thời lượng chuyển (s)"}><Pair><Num value={scene.transitionDuration} step={0.1} min={0.1} onChange={(v) => updateScene((sc) => { sc.transitionDuration = v; })} />{scene.transition === "engrave" && <Num value={scene.transitionDensity} step={0.1} min={0.3} max={3} onChange={(v) => updateScene((sc) => { sc.transitionDensity = v; })} />}</Pair></Field>}
        <Field label="Ánh sáng"><Sel value={scene.lighting.mode} onChange={(v) => updateScene((sc) => { sc.lighting.mode = v as typeof sc.lighting.mode; })} options={cat.lightModes.map((x) => [x.id, x.label])} /></Field>
        {scene.lighting.mode === "night_halo_bokeh" && <>
          <Field label="Bokeh"><Sel value={scene.lighting.bokeh} onChange={(v) => updateScene((sc) => { sc.lighting.bokeh = v as typeof sc.lighting.bokeh; })} options={cat.bokeh.map((x) => [x.id, x.label])} /></Field>
          <Field label={`Hào quang (${scene.lighting.haloRadius}px)`}><Range min={0} max={40} step={1} value={scene.lighting.haloRadius} onChange={(v) => updateScene((sc) => { sc.lighting.haloRadius = v; })} /></Field>
        </>}
        <Field label="Người nói (lip-sync)"><Sel value={scene.audio.speakerId ?? ""} onChange={(v) => updateScene((sc) => { sc.audio.speakerId = v || undefined; })} options={[["", "Người kể (ai đang 'Đứng nói' thì nhép)"], ...scene.actors.map((a): [string, string] => [a.id, p.assets.characters.find((c) => c.id === a.characterId)?.name ?? "?"])]} /></Field>
      </Section>
      <Section title="Comic VFX của cảnh">
        <div className="flex flex-wrap gap-1.5">{cat.vfx.map((v) => <Btn key={v.id} title="Thêm tại playhead" onClick={() => addVfx(v.id as VfxKind)}>+ {v.label}</Btn>)}</div>
        {scene.vfx.map((v) => <Btn key={v.id} className="block w-full truncate text-left" active={sel?.id === v.id} onClick={() => select({ type: "vfx", id: v.id })}>✸ {cat.vfx.find((x) => x.id === v.kind)?.label} · {v.startTime.toFixed(1)}–{v.endTime.toFixed(1)}s</Btn>)}
      </Section>
      <Section title="Đồ họa giải thích (vẽ lộ nét)">
        <div className="flex flex-wrap gap-1.5">{cat.explainers.map((e) => <Btn key={e.id} title="Thêm tại playhead" onClick={() => addExplainer(e.id as ExplainerKind)}>+ {e.label}</Btn>)}</div>
        {scene.explainers.map((e) => <Btn key={e.id} className="block w-full truncate text-left" active={sel?.id === e.id} onClick={() => select({ type: "explainer", id: e.id })}>✎ {cat.explainers.find((x) => x.id === e.kind)?.label} · {e.startTime.toFixed(1)}–{e.endTime.toFixed(1)}s</Btn>)}
      </Section>
      <Section title="Máy quay">
        <div className="flex flex-wrap gap-1.5">
          {cat.shots.map((s) => <Btn key={s.id} title="Tự đặt khung quanh nhân vật đang chọn (chừa lead room phía trước mặt)" onClick={() => void tool("set_camera", { sceneId: scene.id, shot: s.id, targetActorId: target }).catch(fail)}>{s.label}</Btn>)}
          <Btn onClick={() => setCam((c) => { Object.assign(c, { x: W / 2, y: H / 2, zoom: 1, roll: 0, follow: undefined, toX: undefined, toY: H * 0.55, toZoom: 1.25 }); })}>Đẩy máy vào</Btn>
        </div>
        <Field label="Máy bám theo"><Sel value={cam.follow ?? ""} onChange={(v) => setCam((c) => { c.follow = v || undefined; })} options={[["", "Đứng yên"], ...scene.actors.map((a): [string, string] => [a.id, p.assets.characters.find((c) => c.id === a.characterId)?.name ?? a.id])]} /></Field>
        <Field label="Nghiêng máy (°)"><Num value={cam.roll} step={1} min={-45} max={45} onChange={(v) => setCam((c) => { c.roll = v; })} /></Field>
        <Field label="Tâm X / Y"><Pair><Num value={cam.x} step={10} onChange={(v) => setCam((c) => { c.x = v; })} /><Num value={cam.y} step={10} onChange={(v) => setCam((c) => { c.y = v; })} /></Pair></Field>
        <Field label="Zoom"><Num value={cam.zoom} step={0.05} min={0.3} onChange={(v) => setCam((c) => { c.zoom = v; })} /></Field>
        <Field label="Pan tới X / Y"><Pair><Num value={cam.toX} step={10} onChange={(v) => setCam((c) => { c.toX = v; })} /><Num value={cam.toY} step={10} onChange={(v) => setCam((c) => { c.toY = v; })} /></Pair></Field>
        <Field label="Zoom tới"><Num value={cam.toZoom} step={0.05} min={0.3} onChange={(v) => setCam((c) => { c.toZoom = v; })} /></Field>
        <Field label="Nhịp máy"><Sel value={cam.easing} onChange={(v) => setCam((c) => { c.easing = v as Easing; })} options={EASINGS} /></Field>
        <div className="flex flex-wrap gap-1.5">
          <Btn onClick={() => setCam((c) => { c.shakes.push({ time: Math.round(t * 10) / 10, duration: 0.6, intensity: 24 }); })}>+ Rung máy tại playhead</Btn>
          {cam.shakes.map((sh, i) => <Btn key={i} title="Bấm để xóa" onClick={() => setCam((c) => { c.shakes.splice(i, 1); })}>rung @{sh.time.toFixed(1)}s ✕</Btn>)}
        </div>
      </Section>
    </>
  );
}

export function Inspector() {
  const [tab, setTab] = useState(0);
  const scene = useStudio((s) => cur(s).scene);
  return (
    <aside className="flex w-80 shrink-0 flex-col border-l border-zinc-800 bg-zinc-900">
      <div className="flex border-b border-zinc-800">{["Thuộc tính", "Ghi chú", "✦ Agent"].map((l, i) => <button key={l} type="button" onClick={() => setTab(i)} className={`flex-1 py-2 text-xs ${tab === i ? "border-b-2 border-sky-500 text-white" : "text-zinc-400"}`}>{l}</button>)}</div>
      {/* Agent luôn được giữ trong cây để không mất nhật ký khi đổi tab */}
      <div className={tab === 2 ? "flex min-h-0 flex-1 flex-col" : "hidden"}><Agent /></div>
      {tab !== 2 && <div className="min-h-0 flex-1 overflow-y-auto">
        {tab === 1 ? <Section title={`Ghi chú đạo diễn — ${scene.name}`}><Area rows={14} value={scene.note ?? ""} onChange={(v) => updateScene((sc) => { sc.note = v || undefined; })} placeholder="Ý đồ cảnh quay, nhịp, cảm xúc…" /></Section> : <Properties />}
      </div>}
    </aside>
  );
}
