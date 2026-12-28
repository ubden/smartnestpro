import { useSyncExternalStore } from "react";
import { call, failure } from "./api";
import type { Text } from "./i18n";
import { get, notify } from "./store";
import type { CamMeta, Step, Toolpath } from "./types";

/** Takım yolu olan makineler; testere, makas ve şeritte kesim planı kullanılır. */
export const routed = (machine: string) => ["laser", "plasma", "waterjet", "router", "knife"].includes(machine);
export const hasPath = () => {
  const { boot, view: v } = get();
  const method = v?.result?.nest?.method ?? v?.nest.method;
  return !!boot && routed(boot.settings.machine) && method !== "saw" && method !== "bar";
};

/** Benzetimin anı. Kare başına değiştiği için uygulamanın genel durumunda tutulmaz. */
export interface Sim {
  path: Toolpath | null;
  /** Programın başından geçen süre (sn); `total` ise bitmiştir. */
  at: number;
  total: number;
  playing: boolean;
  rate: number;
  /** Her kesimin bittiği an. */
  ends: number[];
  /** Yol hesaplanıyor; "yol yok" demek için bitmesi beklenir. */
  loading: boolean;
  /** Sorunun plakadaki yeri; tuval oraya gider. */
  look: [number, number] | null;
}
const EMPTY: Sim = { path: null, at: 0, total: 0, playing: false, rate: 20, ends: [], loading: false, look: null };
let sim = EMPTY;
const listeners = new Set<() => void>();
export const simOf = () => sim;
export function setSim(p: Partial<Sim>) {
  sim = { ...sim, ...p };
  listeners.forEach((f) => f());
}
export const onSim = (f: () => void) => (listeners.add(f), () => void listeners.delete(f));
export const useSim = () => useSyncExternalStore(onSim, simOf);

const span = (s: Step) => s.time[0] + s.time[1] + s.time[2];

let wanted = 0;
export async function loadPath(sheet: string | null) {
  const mine = ++wanted;
  if (!sheet) return setSim({ ...EMPTY, rate: sim.rate });
  setSim({ loading: true });
  try {
    const path = await call<Toolpath | null>("cam.path", { sheet });
    if (mine !== wanted) return;
    let t = 0;
    const k = path?.factor ?? 1, ends = (path?.steps ?? []).map((s) => (t += span(s) * k));
    // Ayar değişince benzetim aynı plakada kaldığı yerde durur.
    const at = sim.path?.sheet === sheet && sim.at < sim.total ? Math.min(sim.at, t) : t;
    setSim({ path, ends, total: t, at, playing: false, loading: false, look: null });
  } catch (e) {
    if (mine !== wanted) return;
    setSim({ ...EMPTY, rate: sim.rate });
    notify(failure(e));
  }
}

let last = 0;
function tick(now: number) {
  if (!sim.playing) return;
  const at = Math.min(sim.at + ((now - last) / 1000) * sim.rate, sim.total);
  last = now;
  setSim({ at, playing: at < sim.total });
  if (at < sim.total) requestAnimationFrame(tick);
}
export function play(on = !sim.playing) {
  if (!on || !sim.total) return setSim({ playing: false });
  setSim({ playing: true, at: sim.at >= sim.total ? 0 : sim.at });
  last = performance.now();
  requestAnimationFrame(tick);
}
/** Bir kesim ileri veya geri. */
export function jump(by: 1 | -1) {
  const { ends, at } = sim, i = ends.findIndex((e) => e > at + 1e-6), now = i < 0 ? ends.length : i;
  const start = ends[now - 1] ?? 0;
  setSim({ playing: false, at: by > 0 ? (ends[now] ?? sim.total) : at > start + 1e-6 ? start : (ends[now - 2] ?? 0) });
}

/** O andaki kesim, bölümü ve takımın yeri. */
export function moment(s: Sim): { step: number; phase: "idle" | "pierce" | "cut" | "over" | "done"; done: number; tool: [number, number] | null } {
  const steps = s.path?.steps ?? [];
  if (!steps.length || s.at >= s.total) return { step: steps.length, phase: "done", done: 1, tool: null };
  let a = 0, b = s.ends.length - 1;
  while (a < b) {
    const m = (a + b) >> 1;
    if (s.ends[m]! > s.at) b = m;
    else a = m + 1;
  }
  const q = steps[a]!, k = s.path!.factor, from = a ? s.ends[a - 1]! : 0;
  let t = (s.at - from) / k;
  if (t < q.time[0]) {
    const p = steps[a - 1], line = [...(p ? endOf(p) : [0, 0]), ...q.via.flat(), ...q.start], done = q.time[0] ? t / q.time[0] : 1;
    return { step: a, phase: "idle", done, tool: along(line, done).at };
  }
  if ((t -= q.time[0]) < q.time[1]) return { step: a, phase: "pierce", done: t / q.time[1], tool: q.start };
  // Freze pasolarında aynı yol yinelenir.
  const n = Math.max(q.passes.length, 1), whole = q.time[2] ? ((t - q.time[1]) / q.time[2]) * n : n;
  const done = Math.min(whole - Math.floor(Math.min(whole, n - 1e-9)), 1), line = [...trackOf(q), ...q.over];
  const cut = lengthOf(trackOf(q)), all = lengthOf(line);
  return { step: a, phase: all && done * all > cut + 1e-6 ? "over" : "cut", done, tool: along(line, done).at };
}

export const trackOf = (s: Step) => [...s.start, ...s.lead, ...s.path, ...s.out];
export const endOf = (s: Step): [number, number] => {
  const p = [s.over, s.out, s.path, s.lead].find((m) => m.length) ?? s.start;
  return [p[p.length - 2]!, p[p.length - 1]!];
};
export function lengthOf(p: number[]) {
  let sum = 0;
  for (let i = 2; i < p.length; i += 2) sum += Math.hypot(p[i]! - p[i - 2]!, p[i + 1]! - p[i - 1]!);
  return sum;
}
/** Çizginin `part` (0–1) kadarı ve ucu. */
export function along(p: number[], part: number): { line: number[]; at: [number, number] } {
  let left = lengthOf(p) * part;
  const line = p.slice(0, 2);
  for (let i = 2; i < p.length; i += 2) {
    const d = Math.hypot(p[i]! - p[i - 2]!, p[i + 1]! - p[i - 1]!);
    if (d >= left) {
      const k = d ? left / d : 0;
      line.push(p[i - 2]! + (p[i]! - p[i - 2]!) * k, p[i - 1]! + (p[i + 1]! - p[i - 1]!) * k);
      break;
    }
    left -= d;
    line.push(p[i]!, p[i + 1]!);
  }
  return { line, at: [line[line.length - 2]!, line[line.length - 1]!] };
}

export const KINDS: Record<Step["kind"], Text> = { mark: "kd_mark", inner: "kd_inner", outer: "kd_outer", common: "kd_common", offcut: "kd_offcut", skeleton: "kd_skeleton" };

export const camMeta = () => call<CamMeta | null>("cam.meta");
