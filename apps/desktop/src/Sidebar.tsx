// Thanh trái: Dự án · Nhân vật · Bối cảnh · Đồ vật · Chữ & Lời
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import type { ArtStyle } from "./bindings/ArtStyle";
import type { CharacterAsset } from "./bindings/CharacterAsset";
import type { TextKind } from "./bindings/TextKind";
import { ASPECTS, busy, cur, select, switchProject, tool, uid, updateScene, useStudio } from "./store";
import { Area, Btn, Section, Sel, Thumb } from "./ui";

const IMAGES = [{ name: "Ảnh", extensions: ["png", "jpg", "jpeg", "webp"] }], AUDIO = [{ name: "Âm thanh", extensions: ["mp3", "wav", "m4a", "ogg"] }];
export const pickFile = (filters: typeof IMAGES) => open({ multiple: false, filters }) as Promise<string | null>;
const Tile = ({ children, label, onClick, active }: { children: React.ReactNode; label: string; onClick: () => void; active?: boolean }) => (
  <button type="button" onClick={onClick} className={`flex flex-col items-center gap-1 rounded border p-1 text-[11px] text-zinc-300 hover:border-sky-500 ${active ? "border-sky-500 bg-sky-950" : "border-zinc-800 bg-zinc-900"}`}>{children}<span className="line-clamp-1">{label}</span></button>
);
/** Khóa vẽ lại ảnh thu nhỏ khi đổi phong cách. */
const useLook = () => useStudio((s) => s.project.settings.artStyle + s.project.settings.renderMode + JSON.stringify(s.project.settings.styleConfig));

/** Giọng đọc offline (macOS `say`) cho các cảnh có lời kể. */
const voice = (ids: string[]) => busy("Đang tạo giọng đọc…", async () => {
  for (const id of ids) { const text = useStudio.getState().project.scenes.find((s) => s.id === id)?.audio.text.trim(); if (text) await tool("generate_voiceover", { sceneId: id, text }); }
});
function ProjectTab() {
  const dir = useStudio((s) => s.dir), title = useStudio((s) => s.project.title), catalog = useStudio((s) => s.catalog);
  const [style, setStyle] = useState<ArtStyle>("chibi_bold"), [aspect, setAspect] = useState("16:9"), [films, setFilms] = useState<{ dir: string; title: string }[]>([]);
  useEffect(() => { const h = setTimeout(() => void invoke<typeof films>("list_projects").then(setFilms), 300); return () => clearTimeout(h); }, [dir, title]);
  return (
    <>
      <Section title="Phim mới">
        <div className="flex gap-1.5"><Sel value={style} onChange={(v) => setStyle(v as ArtStyle)} options={catalog.artStyles.map((s) => [s.id, s.label, s.group])} /><div className="w-20 shrink-0"><Sel value={aspect} onChange={setAspect} options={Object.keys(ASPECTS).map((a) => [a, a])} /></div></div>
        <Btn className="w-full" onClick={() => switchProject("create_project", { artStyle: style, width: ASPECTS[aspect][0], height: ASPECTS[aspect][1] })}>+ Tạo phim trống</Btn>
        <p className="text-[11px] text-zinc-500">Muốn AI dựng phim từ ý tưởng? Mở tab ✦ Agent ở bảng bên phải.</p>
      </Section>
      <Section title="Phim mẫu">
        {catalog.samples.map((name, i) => <Btn key={name} className="block w-full truncate text-left" onClick={() => switchProject("create_project", { sample: i })}>{name}</Btn>)}
      </Section>
      <Section title="Dự án của tôi">
        {films.map((f) => <Btn key={f.dir} className="block w-full truncate text-left" active={f.dir === dir} title={f.dir} onClick={() => f.dir !== dir && switchProject("open_project", { dir: f.dir })}>{f.title}</Btn>)}
        <Btn onClick={async () => { const d = await open({ directory: true, title: "Chọn thư mục dự án (.studio)" }); if (d) void switchProject("open_project", { dir: d }); }}>Mở thư mục dự án khác…</Btn>
        <p className="text-[11px] break-all text-zinc-500">Tự động lưu tại: {dir}</p>
      </Section>
    </>
  );
}

function CharTab() {
  const chars = useStudio((s) => s.project.assets.characters), presets = useStudio((s) => s.catalog.characterPresets), W = useStudio((s) => s.project.settings.width), look = useLook();
  const add = (ch: Partial<CharacterAsset>, characterId?: string) => busy("Đang thêm nhân vật…", async () => {
    const r = await tool("spawn_character", { sceneId: cur().scene.id, characterId, ...ch, id: undefined, x: W / 2 + (Math.random() - 0.5) * W * 0.3 });
    select({ type: "actor", id: r.actorId });
  });
  return (
    <>
      <Section title="Nhân vật trong phim (bấm để đưa vào cảnh)">
        <div className="grid grid-cols-3 gap-1.5">{chars.map((ch) => <Tile key={ch.id} label={ch.name} onClick={() => add({}, ch.id)}><Thumb kind="char" id={ch.id} dep={JSON.stringify(ch) + look} w={64} h={77} /></Tile>)}</div>
      </Section>
      <Section title="Thư viện mẫu (tạo nhân vật mới)">
        <div className="grid grid-cols-3 gap-1.5">{presets.map((pre, i) => <Tile key={pre.name} label={pre.name} onClick={() => add(pre)}><Thumb kind="char" id={`preset:${i}`} dep={look} w={64} h={77} /></Tile>)}</div>
        <p className="text-[11px] text-zinc-500">Chọn nhân vật trên sân khấu để đổi màu, tóc, mũ, trang phục ở bảng bên phải.</p>
      </Section>
    </>
  );
}

/** Nhập ảnh thành tài nguyên của dự án (đạo cụ được tự tách nền). */
const importImage = (assetKind: "prop" | "background") => busy("Đang nhập ảnh…", async () => {
  const path = await pickFile(IMAGES);
  return path ? (await tool("analyze_reference_image", { imagePath: path, mode: "asset", assetKind, name: path.split(/[\\/]/).pop()?.replace(/\.\w+$/, "").slice(0, 30) })).assetId : undefined;
});

function BgTab() {
  const custom = useStudio((s) => s.project.assets.backgrounds), builtin = useStudio((s) => s.catalog.backgrounds), bg = useStudio((s) => cur(s).scene.backgroundId), W = useStudio((s) => s.project.settings.width), H = useStudio((s) => s.project.settings.height), look = useLook();
  const tw = 104, th = Math.round((tw * H) / W);
  const set = (id: string) => updateScene((sc) => { sc.backgroundId = id; });
  return (
    <>
      <Section title="Bối cảnh dựng sẵn">
        <div className="grid grid-cols-2 gap-1.5">{builtin.map((b) => <Tile key={b.id} label={b.label} active={bg === b.id} onClick={() => set(b.id)}><Thumb kind="bg" id={b.id} dep={look + W + H} w={tw} h={th} /></Tile>)}</div>
      </Section>
      <Section title="Bối cảnh riêng">
        <div className="grid grid-cols-2 gap-1.5">{custom.map((b) => <Tile key={b.id} label={b.name} active={bg === b.id} onClick={() => set(b.id)}><Thumb kind="bg" id={b.id} dep={look + W + H} w={tw} h={th} /></Tile>)}</div>
        <Btn onClick={async () => { const id = await importImage("background"); if (id) set(id); }}>Nhập ảnh làm bối cảnh…</Btn>
      </Section>
    </>
  );
}

function PropTab() {
  const builtin = useStudio((s) => s.catalog.props), custom = useStudio((s) => s.project.assets.props), sel = useStudio((s) => s.sel), W = useStudio((s) => s.project.settings.width), H = useStudio((s) => s.project.settings.height), look = useLook();
  const [hand, setHand] = useState<"" | "L" | "R">("");
  const actorId = sel?.type === "actor" ? sel.id : undefined;
  const add = (propId: string) => busy("Đang thêm đạo cụ…", async () => {
    const held = hand && actorId ? { attachToActorId: actorId, hand } : { x: W / 2, y: H * 0.7, scale: (H > W ? 1.7 : 1.35) * (Math.min(W, H) / 1080) };
    select({ type: "prop", id: (await tool("spawn_prop", { sceneId: cur().scene.id, propId, ...held })).propInstId });
  });
  return (
    <Section title="Đạo cụ">
      <div className="text-xs text-zinc-400">Khi thêm: <select className="rounded bg-zinc-800 px-1 py-0.5" value={hand} onChange={(e) => setHand(e.target.value as "")}><option value="">đặt trên sân khấu</option><option value="R">gắn tay phải nhân vật đang chọn</option><option value="L">gắn tay trái nhân vật đang chọn</option></select></div>
      {hand && !actorId && <p className="text-[11px] text-amber-400">Hãy chọn một nhân vật trên sân khấu trước.</p>}
      <div className="grid grid-cols-3 gap-1.5">
        {builtin.map((pr) => <Tile key={pr.id} label={pr.label} onClick={() => add(pr.id)}><Thumb kind="prop" id={pr.id} dep={look} w={64} h={64} /></Tile>)}
        {custom.map((pr) => <Tile key={pr.id} label={pr.name} onClick={() => add(pr.id)}><Thumb kind="prop" id={pr.id} dep={look} w={64} h={64} /></Tile>)}
      </div>
      <Btn onClick={() => importImage("prop")}>Nhập ảnh làm đạo cụ (tự tách nền)…</Btn>
    </Section>
  );
}

function TextTab() {
  const scene = useStudio((s) => cur(s).scene), sel = useStudio((s) => s.sel), ids = useStudio((s) => s.project.scenes.map((x) => x.id).join());
  const add = (kind: TextKind) => {
    const t = cur().t, id = uid("t");
    updateScene((sc) => { sc.subtitles.push({ id, kind, text: kind === "title" ? "Tiêu đề" : kind === "bubble" ? "Xin chào!" : kind === "chapter" ? "Chương 1" : "Phụ đề", startTime: t, endTime: Math.min(sc.duration, t + 2.5), actorId: kind === "bubble" ? (sel?.type === "actor" ? sel.id : sc.actors[0]?.id) : undefined }); });
    select({ type: "text", id });
  };
  return (
    <>
      <Section title="Thêm chữ tại vị trí playhead">
        <div className="flex gap-1.5"><Btn onClick={() => add("title")}>+ Tiêu đề</Btn><Btn onClick={() => add("bubble")}>+ Bong bóng thoại</Btn><Btn onClick={() => add("subtitle")}>+ Phụ đề</Btn></div>
        <Btn title="Thẻ chương che toàn khung (chuyển đoạn phim giải thích / lịch sử)" onClick={() => add("chapter")}>+ Thẻ chương</Btn>
        {scene.subtitles.map((c) => <Btn key={c.id} className="block w-full truncate text-left" active={sel?.id === c.id} onClick={() => select({ type: "text", id: c.id })}>{c.kind === "title" ? "T" : c.kind === "bubble" ? "💬" : c.kind === "chapter" ? "§" : "▬"} {c.text}</Btn>)}
      </Section>
      <Section title={`Lời kể — ${scene.name}`}>
        <Area rows={4} value={scene.audio.text} onChange={(v) => updateScene((sc) => { sc.audio.text = v; })} placeholder="Lời người kể / lời thoại của cảnh này…" />
        <div className="flex flex-wrap gap-1.5">
          <Btn className="bg-violet-700 hover:bg-violet-600" disabled={!scene.audio.text.trim()} onClick={() => voice([scene.id])}>✦ Tạo giọng đọc</Btn>
          <Btn onClick={() => voice(ids.split(","))}>Giọng đọc cho mọi cảnh</Btn>
          <Btn onClick={() => busy("Đang xử lý giọng…", async () => { const path = await pickFile(AUDIO); if (path) await tool("add_voiceover", { sceneId: scene.id, text: scene.audio.text, audioPath: path }); })}>Nhập tệp giọng…</Btn>
          {scene.audio.audioFile && <Btn onClick={() => updateScene((sc) => { sc.audio.audioFile = undefined; sc.audio.lipSyncFrames = undefined; sc.audio.lipSyncZcr = undefined; })}>Gỡ giọng</Btn>}
        </div>
        <p className="text-[11px] text-zinc-500">{scene.audio.audioFile ? "Đã có giọng đọc — khẩu hình bám theo biên độ âm thanh." : "Chưa có giọng — khẩu hình chạy theo nhịp mô phỏng."}</p>
      </Section>
    </>
  );
}

const TABS = [["Dự án", ProjectTab], ["Nhân vật", CharTab], ["Bối cảnh", BgTab], ["Đồ vật", PropTab], ["Chữ & Lời", TextTab]] as const;
export function Sidebar() {
  const [tab, setTab] = useState(0);
  const Tab = TABS[tab][1];
  return (
    <aside className="flex w-80 shrink-0 border-r border-zinc-800 bg-zinc-900">
      <nav className="flex w-16 shrink-0 flex-col gap-1 border-r border-zinc-800 p-1">
        {TABS.map(([label], i) => <button key={label} type="button" onClick={() => setTab(i)} className={`rounded px-1 py-2.5 text-[11px] ${tab === i ? "bg-sky-600 text-white" : "text-zinc-400 hover:bg-zinc-800"}`}>{label}</button>)}
      </nav>
      <div className="min-w-0 flex-1 overflow-y-auto"><Tab /></div>
    </aside>
  );
}
