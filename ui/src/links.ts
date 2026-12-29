import { useSyncExternalStore } from "react";
import { call, failure, web } from "./api";
import type { OutFile } from "./dialogs/Export";
import type { DxfOptions } from "./dialogs/Export";
import { type Text, t } from "./i18n";
import { get, notify, set as setApp, show } from "./store";
import type { Settings, View } from "./types";

export type LinkKind = "folder" | "ftp" | "ftps" | "ftps_implicit" | "sftp" | "fluidnc" | "grblhal" | "duet" | "masso" | "raw";
/** Dosyanın gideceği yol. Parola burada yoktur; `secret` yalnız kasadaki adıdır. */
export interface Link { kind: LinkKind; host: string; port: number; user: string; path: string; secret: string; key: string; pin: string; machine: string; flash: boolean }
export interface Naming { pattern: string; max: number; case: "keep" | "upper" | "lower"; plain: boolean; extension: string }
export type Reader = "none" | "mtconnect" | "fluidnc" | "duet" | "masso" | "linuxcnc" | "shelly";
/** Durumun okunduğu yer. Parola burada yoktur; `secret` yalnız kasadaki adıdır. */
export interface Source { kind: Reader; host: string; port: number; web: number; user: string; secret: string; device: string; path: string; watts: number }
export interface Machine { id: number; name: string; note: string; kind: string; output: "dxf" | "nc"; dxf: DxfOptions; link: Link; naming: Naming; watch: Source; meter: Source; follow: boolean; post: string; rules: boolean }
export interface Contents { dxf: boolean; pdf: boolean; parts: boolean; drawings: boolean; labels: boolean; nc: boolean; customers: boolean }
export interface Target { id: number; name: string; use: "partner" | "printer"; link: Link; mail: string; contents: Contents; lock: string; sign: boolean }
export interface Delivery {
  id: number; state: "waiting" | "sent" | "failed" | "cancelled"; program: number | null; place: { at: "machine" | "target"; id: number }; place_name: string; what: "dxf" | "nc" | "package" | "labels"; name: string; number: string; project: string;
  revision: number; size: number; tries: number; fault: string | null; created: string; done: string | null; same: boolean; checked: boolean; draft: boolean; ours: number | null; left: boolean; reply: { by: string; at: string; note: string } | null;
  message: string | null; gone: boolean; cut: boolean; old: boolean; now: boolean;
}
interface Machines { active: number; machines: Machine[]; settings?: Settings; forgets?: boolean }
interface Targets { targets: Target[]; forgets: boolean; id: number | null }
interface Log { deliveries: Delivery[]; waiting: number; failed: number }
export type Tab = "machines" | "targets" | "log";

export const LINK: Link = { kind: "folder", host: "", port: 0, user: "", path: "", secret: "", key: "", pin: "", machine: "", flash: false };
export const SOURCE: Source = { kind: "none", host: "", port: 0, web: 0, user: "", secret: "", device: "", path: "", watts: 0 };
export const NAMING: Naming = { pattern: "{no}", max: 0, case: "keep", plain: true, extension: "" };
export const CONTENTS: Contents = { dxf: true, pdf: true, parts: false, drawings: false, labels: false, nc: false, customers: false };
export const PORTS: Record<LinkKind, number> = { folder: 0, ftp: 21, ftps: 21, ftps_implicit: 990, sftp: 22, fluidnc: 80, grblhal: 80, duet: 80, masso: 0, raw: 9100 };
export const READ_PORTS: Record<Reader, number> = { none: 0, mtconnect: 5000, fluidnc: 23, duet: 80, masso: 0, linuxcnc: 5007, shelly: 80 };

export interface Links { active: number; machines: Machine[]; targets: Target[]; deliveries: Delivery[]; waiting: number; failed: number; ready: boolean; tab: Tab; /** Sayfada açık kayıt. */ open: number | null }
let links: Links = { active: 0, machines: [], targets: [], deliveries: [], waiting: 0, failed: 0, ready: false, tab: "machines", open: null };
const listeners = new Set<() => void>();
export const getLinks = () => links;
export function putLinks(p: Partial<Links>) {
  links = { ...links, ...p };
  listeners.forEach((f) => f());
}
export const useLinks = () => useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), getLinks);

export const linked = (l: Link) => !!(l.kind === "folder" ? l.path : l.kind === "masso" ? l.machine : l.host).trim();
export const machineName = (m: { name: string; kind: string }) => m.name || t(`m_${m.kind}` as Text);
export const KINDS = { m_laser: 1, m_plasma: 1, m_waterjet: 1, m_router: 1, m_knife: 1, m_saw: 1, m_shear: 1, m_bandsaw: 1, m_bridge: 1 };
export const printers = () => links.targets.filter((x) => x.use === "printer" && linked(x.link));

export async function loadLinks() {
  if (web) return;
  try {
    const [m, targets, log] = await Promise.all([call<Machines>("machine.list"), call<Targets>("target.list"), call<Log>("send.list")]);
    putLinks({ active: m.active, machines: m.machines, targets: targets.targets, ...log, ready: true });
    if (log.waiting) void watch();
  } catch (e) {
    notify(failure(e));
  }
}

const warnForgets = (on?: boolean) => on && notify({ message: t("lkForgets") });

/** Makine kaydını değiştirir; kaydın kimliğini, hata olursa `null` döndürür. */
export async function changeMachine(name: "machine.set" | "machine.use" | "machine.remove", args: Record<string, unknown>): Promise<number | null> {
  try {
    const old = new Set(links.machines.map((m) => m.id));
    const r = await call<Machines>(name, args);
    putLinks({ active: r.active, machines: r.machines });
    // Seçili makinenin hız, kerf ve kod ayarları genel ayarların içindedir.
    if (r.settings) setApp({ boot: { ...get().boot!, settings: r.settings } });
    if (name === "machine.use") show(await call<View>("view"));
    warnForgets(r.forgets);
    void refreshLog();
    return r.machines.find((m) => !old.has(m.id))?.id ?? (args.machine as Machine | undefined)?.id ?? 0;
  } catch (e) {
    notify(failure(e));
    return null;
  }
}

export async function changeTarget(name: "target.set" | "target.remove", args: Record<string, unknown>): Promise<number | null> {
  try {
    const r = await call<Targets>(name, args);
    putLinks({ targets: r.targets });
    warnForgets(r.forgets);
    void refreshLog();
    return r.id ?? 0;
  } catch (e) {
    notify(failure(e));
    return null;
  }
}

function put(log: Log) {
  const before = new Map(links.deliveries.map((d) => [d.id, d.state]));
  const now = log.deliveries.filter((d) => before.get(d.id) === "waiting" && d.state !== "waiting");
  putLinks(log);
  const bad = now.find((d) => d.state === "failed"), sent = now.filter((d) => d.state === "sent");
  if (bad) notify({ message: bad.message ?? t("st_failed") });
  else if (sent.length) notify({ message: sent.length === 1 ? t("sentNow", sent[0]!.place_name, sent[0]!.name) : t("sentMany", sent.length), good: true });
}

async function refreshLog() {
  try {
    put(await call<Log>("send.list"));
    if (links.waiting) void watch();
  } catch (e) {
    notify(failure(e));
  }
}

let watching = false;
/** Bekleyen dosya oldukça listeyi yeniler: gönderim sürerken sık, ulaşılamayan hedefi beklerken seyrek. */
async function watch() {
  if (watching) return;
  watching = true;
  try {
    while (links.waiting) {
      await new Promise((f) => setTimeout(f, links.deliveries.some((d) => d.now) ? 600 : 4000));
      put(await call<Log>("send.list"));
    }
  } catch {
    // Sonraki işlemde yeniden denenir.
  } finally {
    watching = false;
  }
}

/** `send.…` komutu; hata olursa gösterir ve `false` döner. */
export async function sending(name: string, args: Record<string, unknown>): Promise<boolean> {
  try {
    const before = new Set(links.deliveries.map((d) => d.id)), log = await call<Log>(name, args);
    // Yeni kayıt daha ilk listede bitmiş görünebilir; o da bildirilsin.
    putLinks({ deliveries: [...log.deliveries.filter((d) => !before.has(d.id)).map((d) => ({ ...d, state: "waiting" as const })), ...links.deliveries] });
    put(log);
    if (log.waiting) void watch();
    return true;
  } catch (e) {
    notify(failure(e));
    return false;
  }
}

/** Etiketleri ZPL olarak üretip ağ yazıcısına yollar. */
export async function printLabels(target: Target, command: string, args: Record<string, unknown>, name: string) {
  try {
    const { files } = await call<{ files: OutFile[] }>(command, { ...args, final: true });
    await sending("send.labels", { target: target.id, data: files[0]!.data, name });
  } catch (e) {
    notify(failure(e));
  }
}

/** Makineler sayfasını istenen kayıtla açar. */
export function openLinks(tab: Tab, open: number | null = null) {
  putLinks({ tab, open });
  setApp({ page: "machines", dialog: null });
}
