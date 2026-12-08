import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState, type ReactNode } from "react";
import { sync } from "./store";

export const Btn = ({ children, onClick, active, title, disabled, className = "" }: { children: ReactNode; onClick?: () => void; active?: boolean; title?: string; disabled?: boolean; className?: string }) => (
  <button type="button" title={title} disabled={disabled} onClick={onClick} className={`rounded px-2 py-1 text-xs whitespace-nowrap transition-colors disabled:opacity-40 ${active ? "bg-sky-600 text-white" : "bg-zinc-800 text-zinc-200 hover:bg-zinc-700"} ${className}`}>{children}</button>
);
export const Field = ({ label, children }: { label: string; children: ReactNode }) => (
  <label className="flex items-center justify-between gap-2 text-xs text-zinc-400"><span className="shrink-0">{label}</span><span className="flex min-w-0 max-w-[62%] flex-1 justify-end">{children}</span></label>
);
export const inputCls = "w-full min-w-0 rounded border border-zinc-700 bg-zinc-950 px-1.5 py-1 text-xs text-zinc-100 outline-none focus:border-sky-500";
export const Num = ({ value, onChange, step = 1, min, max }: { value: number | undefined; onChange: (v: number) => void; step?: number; min?: number; max?: number }) => (
  <input type="number" className={inputCls} value={value === undefined ? "" : Math.round(value * 100) / 100} step={step} min={min} max={max} onChange={(e) => { const v = e.target.valueAsNumber; if (Number.isFinite(v)) onChange(v); }} />
);
export const Txt = ({ value, onChange, placeholder, type }: { value: string; onChange: (v: string) => void; placeholder?: string; type?: string }) => (
  <input className={inputCls} type={type} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} />
);
export const Area = ({ value, onChange, placeholder, rows = 3 }: { value: string; onChange: (v: string) => void; placeholder?: string; rows?: number }) => (
  <textarea className={inputCls + " resize-y"} rows={rows} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} />
);
/** options: [giá trị, nhãn, nhóm?] — có nhóm thì gom bằng <optgroup>. */
export const Sel = ({ value, onChange, options }: { value: string; onChange: (v: string) => void; options: [string, string, string?][] }) => {
  const groups = [...new Set(options.map((o) => o[2] ?? ""))], opt = (g: string) => options.filter((o) => (o[2] ?? "") === g).map(([v, l]) => <option key={v} value={v}>{l}</option>);
  return <select className={inputCls} value={value} onChange={(e) => onChange(e.target.value)}>{groups.map((g) => (g ? <optgroup key={g} label={g}>{opt(g)}</optgroup> : opt(g)))}</select>;
};
export const Range = ({ value, onChange, min, max, step }: { value: number; onChange: (v: number) => void; min: number; max: number; step: number }) => (
  <input type="range" className="w-full" min={min} max={max} step={step} value={value} onChange={(e) => onChange(+e.target.value)} />
);
export const Color = ({ value, onChange }: { value: string; onChange: (v: string) => void }) => (
  <input type="color" className="h-6 w-10 cursor-pointer rounded border border-zinc-700 bg-transparent" value={/^#[0-9a-f]{6}$/i.test(value) ? value : "#000000"} onChange={(e) => onChange(e.target.value)} />
);
export const Section = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="space-y-1.5 border-b border-zinc-800 p-3"><h3 className="text-[11px] font-semibold uppercase tracking-wide text-zinc-500">{title}</h3>{children}</section>
);
export const fmt = (t: number) => `${String(Math.floor(t / 60)).padStart(2, "0")}:${String(Math.floor(t % 60)).padStart(2, "0")}`;

/** Ảnh thu nhỏ do renderer Rust vẽ (cảnh, bối cảnh, nhân vật, đạo cụ). `dep` đổi → vẽ lại (trễ 250ms để không vẽ theo từng nhịp kéo thả). */
export function Thumb({ kind, id, dep, dep2, w, h }: { kind: "scene" | "bg" | "char" | "prop"; id: string; dep: unknown; dep2?: unknown; w: number; h: number }) {
  const [src, setSrc] = useState("");
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => sync().then(() => invoke<string>("preview", { kind, id })).then((s) => live && setSrc(s), () => {}), src ? 250 : 0);
    return () => { live = false; clearTimeout(timer); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, id, dep, dep2]);
  return src ? <img src={src} alt="" draggable={false} style={{ width: w, height: h }} className="pointer-events-none shrink-0 rounded-sm bg-zinc-100 object-cover" /> : <span style={{ width: w, height: h }} className="shrink-0 rounded-sm bg-zinc-800" />;
}
