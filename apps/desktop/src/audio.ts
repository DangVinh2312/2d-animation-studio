// Nghe thử trong Studio: giải mã tệp âm thanh của dự án (đọc qua lệnh read_asset) và phát bằng Web Audio. Trộn âm khi xuất do Rust đảm nhận.
import { invoke } from "@tauri-apps/api/core";
import type { Project } from "./bindings/Project";
import { locate } from "./store";

let ac: AudioContext | null = null;
const audioCtx = () => (ac ??= new AudioContext());
const buffers = new Map<string, Promise<AudioBuffer>>();
export const clearAudio = () => { stopAudio(); buffers.clear(); };

function getBuffer(rel: string) {
  let b = buffers.get(rel);
  if (!b) {
    b = invoke<ArrayBuffer>("read_asset", { rel }).then((a) => audioCtx().decodeAudioData(a));
    buffers.set(rel, b);
    b.catch(() => buffers.delete(rel));
  }
  return b;
}

const playing: Record<"voice" | "bgm", AudioBufferSourceNode | null> = { voice: null, bgm: null };
const gen = { voice: 0, bgm: 0 };
export function stopAudio(kind?: "voice" | "bgm") {
  for (const k of kind ? [kind] : (["voice", "bgm"] as const)) { gen[k]++; try { playing[k]?.stop(); } catch { /* chưa phát */ } playing[k] = null; }
}
async function start(kind: "voice" | "bgm", rel: string | undefined, offset: number, speed: number, volume: number) {
  stopAudio(kind);
  if (!rel) return;
  const token = gen[kind], ctx = audioCtx(), t0 = performance.now();
  await ctx.resume();
  const buf = await getBuffer(rel).catch(() => null);
  if (!buf || token !== gen[kind]) return;
  offset += ((performance.now() - t0) / 1000) * speed; // bù thời gian chờ giải mã
  if (kind === "voice" && offset >= buf.duration) return;
  const n = ctx.createBufferSource(), g = ctx.createGain();
  n.buffer = buf; n.loop = kind === "bgm"; n.playbackRate.value = speed; g.gain.value = volume;
  n.connect(g).connect(ctx.destination);
  n.start(0, offset % buf.duration);
  playing[kind] = n;
}
export const startVoice = (p: Project, T: number, speed: number) => { const { scene, t } = locate(p, T); return start("voice", scene.audio.audioFile, t, speed, 1); };
export const startBgm = (p: Project, T: number, speed: number) => start("bgm", p.settings.bgmFile, T, speed, p.settings.bgmVolume);
