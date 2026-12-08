// Tab Agent: giao đề bài cho một agent CLI (Claude Code / Codex / Antigravity / model local). Rust spawn CLI và nối nó vào MCP in-app;
// agent tự dựng phim bằng tool, sân khấu cập nhật trực tiếp, con người chỉ xem và can thiệp khi cần.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { fail, refresh, sync } from "./store";
import { Btn, Field, inputCls, Sel, Txt } from "./ui";

type Provider = { id: string; label: string; available: boolean; needsModel: boolean };
type Entry = { role: "user" | "assistant" | "tool" | "error"; text: string };
const saved = (k: string, d = "") => { try { return localStorage.getItem(k) ?? d; } catch { return d; } };
export const useAgent = create<{ providers: Provider[]; provider: string; model: string; log: Entry[]; running: boolean }>(() => ({ providers: [], provider: saved("agent.provider", "claude"), model: saved("agent.model"), log: [], running: false }));
const say = (role: Entry["role"], text: string) => text.trim() && useAgent.setState((s) => ({ log: [...s.log.slice(-400), { role, text: text.trim().slice(0, 4000) }] }));
const brief = (v: unknown) => JSON.stringify(v ?? {}).slice(0, 300);

/** Một dòng JSON của CLI → dòng nhật ký dễ đọc. Mỗi CLI một kiểu sự kiện; không nhận ra thì bỏ qua (dòng không phải JSON in nguyên văn). */
// ponytail: chỉ bóc các sự kiện chính của claude / codex / agy; thêm nhánh khi CLI đổi định dạng.
export function readLine(line: string): Entry[] {
  let e: any;
  try { e = JSON.parse(line); } catch { return [{ role: "tool", text: line }]; }
  if (e?.event) { // agy
    const su = e.step_update, p = su?.tool_info?.parameters;
    if (e.event === "result") return e.result?.response ? [{ role: "assistant", text: e.result.response }] : e.result?.denied_actions?.length ? [{ role: "error", text: `agy từ chối quyền: ${brief(e.result.denied_actions)}` }] : [];
    if (su?.step_type !== "tool" || su.state === "ACTIVE") return [];
    if (su.state === "ERROR") return [{ role: "error", text: `${p?.ToolName ?? su.tool_name}: ${brief(su.tool_info?.error)}` }];
    return su.tool_name === "call_mcp_tool" ? [{ role: "tool", text: `→ ${p?.ToolName} ${brief(p?.Arguments)}` }] : [];
  }
  const parts: any[] = e?.message?.content ?? (e?.item ? [e.item] : [e]), out: Entry[] = [];
  if (e?.type === "result" && e.is_error) return [{ role: "error", text: String(e.result ?? e.subtype) }];
  if (e?.type === "result" || e?.type === "system" || e?.type === "user" || e?.type === "item.started") return [];
  for (const p of Array.isArray(parts) ? parts : []) {
    if (p?.type === "tool_use") out.push({ role: "tool", text: `→ ${String(p.name).replace("mcp__studio__", "")} ${brief(p.input)}` });
    else if (p?.type === "mcp_tool_call") out.push({ role: "tool", text: `→ ${p.tool} ${brief(p.arguments)}` });
    else if (p?.type === "error" || e?.type === "error") out.push({ role: "error", text: String(p.message ?? e.message ?? brief(p)) });
    else if (typeof p?.text === "string" && p.type !== "reasoning") out.push({ role: "assistant", text: p.text });
    else if (typeof p?.message === "string") out.push({ role: "assistant", text: p.message });
  }
  return out;
}

void invoke<Provider[]>("agent_list").then((providers) => useAgent.setState((s) => ({ providers, provider: providers.find((p) => p.id === s.provider)?.available ? s.provider : providers.find((p) => p.available)?.id ?? s.provider })), () => {});
void listen<[string, string]>("agent-log", ({ payload: [stream, line] }) => { for (const x of stream === "err" ? [{ role: "tool" as const, text: line }] : readLine(line)) say(x.role, x.text); });
void listen<number | null>("agent-done", ({ payload }) => { useAgent.setState({ running: false }); say(payload === 0 ? "assistant" : "error", payload === 0 ? "✓ Agent đã xong." : `Agent dừng (mã thoát ${payload ?? "bị ngắt"}).`); void refresh(); });

export async function runAgent(prompt: string) {
  const { provider, model } = useAgent.getState();
  say("user", prompt);
  useAgent.setState({ running: true });
  try { await sync(); await invoke("agent_run", { provider, prompt, model: model || null }); } catch (e) { useAgent.setState({ running: false }); say("error", String(e)); }
}
const setCfg = (patch: { provider?: string; model?: string }) => { useAgent.setState(patch); for (const [k, v] of Object.entries(patch)) try { localStorage.setItem(`agent.${k}`, v); } catch { /* không lưu được thì thôi */ } };

const HINTS = ["Dựng một phim animatic storytime ~40 giây: ban ngày trên lớp bị bạn trêu rồi nổi giận, tối đến nhớ lại sinh nhật năm ấy, kết bằng thẻ chữ viết tay. Tự kiểm bằng capture_contact_sheet rồi sửa cho đẹp.", "Xem lại phim đang mở bằng capture_contact_sheet, tìm 3 chỗ bố cục yếu nhất và sửa.", "Thêm lời kể tiếng Việt cho mọi cảnh rồi tạo giọng đọc bằng generate_voiceover."];
const TONE = { user: "ml-6 bg-sky-900/60", assistant: "mr-6 bg-zinc-800", tool: "font-mono text-[10px] text-zinc-500", error: "bg-red-950 text-red-300" };

export function Agent() {
  const { providers, provider, model, log, running } = useAgent();
  const [text, setText] = useState("");
  const end = useRef<HTMLDivElement>(null), cur = providers.find((p) => p.id === provider);
  useEffect(() => end.current?.scrollIntoView({ block: "end" }), [log]);
  const send = (t = text) => { if (!t.trim() || running) return; void runAgent(t.trim()); setText(""); };
  return (
    <>
      <div className="space-y-1.5 border-b border-zinc-800 p-2">
        <Field label="Agent"><Sel value={provider} onChange={(v) => setCfg({ provider: v })} options={providers.map((p) => [p.id, p.available ? p.label : `${p.label} — chưa cài`])} /></Field>
        <Field label="Model"><Txt value={model} onChange={(v) => setCfg({ model: v.trim() })} placeholder={cur?.needsModel ? "bắt buộc, ví dụ qwen3:14b" : "mặc định của CLI"} /></Field>
        <p className="text-[11px] text-zinc-500">Dùng đăng nhập sẵn có của CLI trên máy — Studio không giữ API key. Agent chỉ được cấp các tool MCP của Studio.{cur?.needsModel ? " Model local chạy qua `codex --oss`, cần model biết gọi tool." : ""}</p>
      </div>
      <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-2 text-xs">
        {!log.length && <div className="space-y-1.5 text-zinc-500"><p>Giao đề bài — agent tự dựng, tự xem khung hình, tự sửa. Thử:</p>{HINTS.map((h) => <button key={h} type="button" className="block w-full rounded border border-zinc-800 p-1.5 text-left hover:border-sky-600 hover:text-zinc-300" onClick={() => send(h)}>{h}</button>)}</div>}
        {log.map((e, i) => <div key={i} className={`rounded px-2 py-1 break-words whitespace-pre-wrap select-text ${TONE[e.role]}`}>{e.text}</div>)}
        {running && <div className="animate-pulse text-violet-300">Agent đang làm việc…</div>}
        <div ref={end} />
      </div>
      <div className="space-y-1.5 border-t border-zinc-800 p-2">
        <textarea className={inputCls + " resize-none"} rows={3} value={text} placeholder="Đề bài cho agent… (Enter để gửi, Shift+Enter xuống dòng)" onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(); } }} />
        <div className="flex gap-1.5">
          <Btn onClick={() => useAgent.setState({ log: [] })} disabled={running}>Xóa nhật ký</Btn>
          {running ? <Btn className="ml-auto bg-red-900 hover:bg-red-800" onClick={() => void invoke("agent_stop").catch(fail)}>■ Dừng</Btn> : <Btn className="ml-auto bg-violet-700 text-white hover:bg-violet-600" disabled={!text.trim() || !cur?.available} onClick={() => send()}>Chạy ➤</Btn>}
        </div>
      </div>
    </>
  );
}
