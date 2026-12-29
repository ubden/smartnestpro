import { useSyncExternalStore } from "react";
import { call, failure, web } from "./api";
import { getLanguage, num, t } from "./i18n";
import { machineName } from "./links";
import { refresh } from "./shop";
import { get, notify, show } from "./store";
import type { View } from "./types";

export const STOPS = ["material", "load", "wear", "gas", "collision", "program", "fault", "break", "other"] as const;
export const SCRAPS = ["quality", "collision", "size", "material", "other"] as const;
/** `signal`: makineden görüldü, nedenini kimse yazmadı. */
export type StopReason = (typeof STOPS)[number] | "signal";
export type ScrapReason = (typeof SCRAPS)[number];
export type Role = "viewer" | "operator";

export interface FloorPart { name: string; code: string; order: string; quantity: number; scrap: number; reason: ScrapReason | null }
export interface Job {
  program: number; number: string; project: string; plate: string; material: string; grade: string; thickness: number; width: number; height: number; seconds: number | null; due: string | null; picture: boolean;
  parts: FloorPart[]; rests: { width: number; height: number; shaped: boolean }[]; /** Makine ve oradaki süresi (sn). */ times: [number, number][];
}
export interface Run { state: "running" | "paused"; started: number; work: number; end: number | null; unsure: boolean; stop: { reason: StopReason; note: string; started: number } | null; /** Süresi ölçü sayılmaz. */ partial: boolean; halted: { at: number; finished: boolean } | null; /** Wh */ energy: number | null }
/** Makineyle kayıt uyuşmuyorsa sorulacak. */
export type Prompt = { what: "done"; at: number; finished: boolean } | { what: "start"; program: number; number: string } | { what: "other"; name: string; number: string | null } | { what: "busy"; name: string } | { what: "quiet" };
export interface Signal {
  /** `null`: yalnız elektriği ölçülüyor. */ state: "unknown" | "idle" | "running" | "paused" | "fault" | null; at: number | null; since: number | null; program: string; percent: number | null; line: number | null; fault: string; watts: number | null;
  follow: boolean; error: string | null; meter_error: string | null; prompt: Prompt | null;
}
export interface FloorMachine {
  id: number; name: string; kind: string; now: (Job & { run: Run }) | null; queue: Job[]; waiting: number; seconds: number; unknown: number; free: number | null; today: number; recent: (Job & { ended: number; work: number })[]; signal?: Signal;
}
export interface Risk { id: number; order: string; due: string; left: number; unplanned: number; end: number | null; level: "late" | "slow" | "today" | "unplanned" }
export interface Shift { start: number; end: number; rest: number; days: boolean[] }
export interface BoardSet { on: boolean; port: number; host: string; months: number; shift: Shift | null }
export interface Panel {
  set: BoardSet; status: { running: boolean; fault?: string | null; link?: string; links?: string[]; print?: string; reached?: boolean; network?: boolean };
  pair: { role: Role; code: string; until: number; link: string; qr: { size: number; path: string } | null } | null;
  asks: { id: number; number: string; name: string; role: Role; peer: string }[]; devices: { id: number; name: string; role: Role; created: number; seen: number }[];
}
interface Floor { at: number; offset: number; active: number; machines: FloorMachine[]; risk: Risk[]; locations: string[]; shelves: string[]; revision: number; board: Panel }
export interface Made { remnants?: { id: number; code: string; name: string }[] }

export interface FloorState { floor: Floor | null; /** Yanıtın geldiği an (ms); aradaki süre bununla akar. */ got: number; tab: "board" | "devices" | "report"; asks: number }
let state: FloorState = { floor: null, got: 0, tab: "board", asks: 0 };
const listeners = new Set<() => void>();
export function putFloor(p: Partial<FloorState>) {
  state = { ...state, ...p };
  listeners.forEach((f) => f());
}
export const getFloor = () => state;
export const useFloor = () => useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), getFloor);

const take = (floor: Floor) => putFloor({ floor, got: Date.now(), asks: floor.board.asks.length });

export async function loadFloor() {
  try {
    take(await call<Floor>("floor.get"));
  } catch (e) {
    notify(failure(e));
  }
}

/** Kesim kaydı değişti: stok, sipariş ve açık projedeki kalan adetler de değişmiş olabilir. */
async function follow() {
  void refresh();
  show(await call<View>("view"));
}

/** Kesim kaydı; olmadıysa hatayı gösterir ve `null` döner. */
export async function record(what: "start" | "stop" | "resume" | "drop" | "scrap" | "done", args: Record<string, unknown>): Promise<Made | null> {
  try {
    const r = await call<{ made: Made | null; board: Floor }>(`floor.${what}`, args);
    take(r.board);
    if (what === "done" || what === "scrap") await follow();
    return r.made ?? {};
  } catch (e) {
    notify(failure(e));
    void loadFloor();
    return null;
  }
}

/** Sıra, cihaz ve ayar komutları; yanıt panonun kendisidir. */
export async function arrange(name: string, args: Record<string, unknown> = {}): Promise<boolean> {
  try {
    take(await call<Floor>(name, args));
    return true;
  } catch (e) {
    notify(failure(e));
    return false;
  }
}

/** Atölye sayfası açıkken veya telefonlar bağlıyken değişiklikleri izler. */
export function watchFloor() {
  if (web) return;
  let last = -1;
  setInterval(() => {
    const open = get().page === "floor";
    if (document.hidden && !open) return;
    void call<{ revision: number; asks: number }>("board.poll").then((r) => {
      if (r.asks > state.asks && !open) notify({ message: t("floorWarn", r.asks), good: true });
      if (r.revision !== last || open) {
        const news = r.revision !== last && last >= 0;
        last = r.revision;
        if (open || r.asks !== state.asks || news) void loadFloor();
        if (news) void follow();
      }
    }, () => undefined);
  }, 3000);
}

/** Sunucunun saatiyle şu an (sn). */
export const now = () => (state.floor?.at ?? 0) + (Date.now() - state.got) / 1000;
export const worked = (r: Run) => r.work + (r.state === "running" ? now() - (state.floor?.at ?? 0) : 0);
/** Anlık güç: `480 W` veya `5,2 kW`. */
export const watts = (w: number) => (w < 1000 ? `${num(w, 0)} W` : `${num(w / 1000, 1)} kW`);
export const kwh = (wh: number) => `${num(wh / 1000, wh < 10000 ? 2 : 1)} kWh`;
export const floorName = (m: { id: number; name: string; kind: string }) => machineName(m as Parameters<typeof machineName>[0]);
/** `14:32`; bugün değilse günüyle. */
export function hour(unix: number, full = false) {
  const iso = (u: number) => new Date((u + (state.floor?.offset ?? 0)) * 1000).toISOString();
  const day = iso(unix).slice(0, 10), clock = iso(unix).slice(11, 16);
  return full || day !== iso(now()).slice(0, 10) ? `${new Date(`${day}T00:00:00Z`).toLocaleDateString(getLanguage() === "en" ? "en-GB" : getLanguage(), { day: "numeric", month: "short", timeZone: "UTC" })} ${clock}` : clock;
}
