import { useSyncExternalStore } from "react";
import { call, failure, web } from "./api";
import { date, num, type Text, t } from "./i18n";
import { refresh } from "./shop";
import { get, notify, set as setApp, show } from "./store";
import type { View } from "./types";

export const KINDS = ["folder", "rest", "erpnext", "odoo", "fulcrum"] as const;
export type Kind = (typeof KINDS)[number];
/** Bağlantı ayarı; anahtar burada yoktur, kasada durur. */
export interface Setup {
  kind: Kind; url: string; user: string; database: string; company: string; group: string; operation: string; warehouse: string; stock: boolean; submit: boolean; folder: string; format: "json" | "xml" | "csv";
}
export interface Erp { id: number; name: string; on: boolean; write: boolean; every: number; hold: number; attach: boolean; all: boolean; network: boolean; setup: Setup }
export type LetterState = "waiting" | "sent" | "failed" | "cancelled" | "dry" | "ready" | "hand";
export interface Site extends Erp {
  status: { has_secret: boolean; has_key: boolean; busy: boolean; at: string | null; fault: string | null; states: Partial<Record<LetterState, number>>; orders: number; stock: number; unmapped: number; bare: number };
}
type ChangeKind = "number" | "due" | "quantity" | "part" | "added" | "removed" | "cancelled" | "closed" | "reopened" | "revision" | "undrawn" | "manual";
export interface Change {
  id: number; erp: number; at: string; kind: ChangeKind; order: number | null; line: number | null;
  detail: { number?: string; part?: string; name?: string; why?: string; from?: string | number; to?: string | number; cut?: number; released?: number };
}
export interface Letter {
  id: number; erp: number; kind: "released" | "cancelled" | "cut" | "undone"; state: LetterState; number: string; project: string; at: string; ended: string | null; message: string | null; unsure: boolean; names: string[] | null;
  /** Kayıt ERP'de taslak duruyor. */ draft: boolean; settled: boolean; taken: boolean; good: number | null; scrap: number | null;
}
export interface LetterFull extends Letter { steps: { key: string; what: string; target: string; body: unknown }[]; report: Record<string, unknown> | null; manual: { name: string; why: string }[] | null }
/** Adımın özeti: ERP'ye yazılan sayı, malzeme, ölçü veya dosya. Bilinmeyen gövdede boştur; tamamı ayrıca açılır. */
export function gist(what: string, body: unknown): string {
  const b = (body ?? {}) as Record<string, unknown>, list = (v: unknown) => (Array.isArray(v) ? (v as Record<string, unknown>[]) : []);
  const amount = (v: unknown, unit?: unknown) => `${num(Number(v), 3)}${unit ? ` ${unit}` : ""}`;
  if ("from" in b && "to" in b) return `${amount(b.from)} → ${amount(b.to, b.unit)}`;
  switch (what) {
    case "quantity": return "additionalQuantity" in b ? `+${amount(b.additionalQuantity)}` : "";
    case "entry": return list(b.items).map((i) => `${i.item_code}: ${i.is_finished_item ? "+" : "−"}${amount(i.qty, i.uom ?? i.stock_uom)}`).join("\n");
    case "job_card": return b.add ? t("erpGoods", num(Number((b.add as Record<string, unknown>).completed_qty))) : "";
    case "nest": return list(b.plates).map((p) => `${p.sheetName}: ${list(p.parts).map((x) => `${x.partNumber} × ${x.quantity}`).join(", ")}`).join("\n");
    case "remnants": return list(b.remnants).map((r) => `${amount(r.length)} × ${amount(r.width)}`).join("\n");
    case "pick": return "quantity" in b ? `−${amount(b.quantity)}` : "";
    default: return [b.note, b.file].filter((v) => typeof v === "string").join("\n");
  }
}
export interface MapValue { name: string; unit: string; material: string; grade: string; thickness: number; width: number; height: number; per: number; skip: boolean; set: boolean }
export interface MapRow { code: string; map: MapValue; guess: MapValue | null; parts: number | null; sheets: number | null; known_unit: boolean; /** Bir plakanın ERP birimindeki miktarı; hesaplanamıyorsa yok. */ one: number | null }
export interface LogRow { at: string; bad: boolean; code: string; detail: Record<string, unknown> }
export interface Rest { running: boolean; links?: string[]; print?: string; fault?: string | null }
interface Reply { list: Site[]; changes: Change[]; rest: Rest; made: unknown }

export type Tab = "sites" | "letters" | "map" | "log";
export type Owner = { erp: number; name: string };
type Owners = Record<"order" | "line" | "stock" | "item" | "customer", Record<string, Owner>>;
export interface ErpState { sites: Site[]; changes: Change[]; rest: Rest; owners: Owners; ready: boolean; tab: Tab; /** Açık veya sekmelerde seçili bağlantı. */ site: number | null; /** Her yeni okumada artar. */ turn: number }
const NONE: Owners = { order: {}, line: {}, stock: {}, item: {}, customer: {} };
let state: ErpState = { sites: [], changes: [], rest: { running: false }, owners: NONE, ready: false, tab: "sites", site: null, turn: 0 };
const listeners = new Set<() => void>();
export function putErp(p: Partial<ErpState>) {
  state = { ...state, ...p };
  listeners.forEach((f) => f());
}
export const useErp = () => useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), () => state);
/** Kullanıcının bakması gerekenler: değişen sipariş, gitmeyen veya deneme olarak bekleyen sonuç. */
export const pending = (s: Pick<ErpState, "sites" | "changes">) => s.changes.length + s.sites.reduce((n, e) => n + (e.status.states.failed ?? 0), 0);
export const owner = (kind: keyof Owners, id: number | null | undefined) => (id ? state.owners[kind][id] : undefined);

async function take(r: Reply) {
  // Yeni okunan sipariş ve stok öbür sayfalarda da görünsün.
  const news = state.ready && r.list.some((e) => state.sites.find((x) => x.id === e.id)?.status.at !== e.status.at);
  const owners = news || !state.ready || r.list.length !== state.sites.length ? await call<Owners>("erp.owners") : state.owners;
  putErp({ sites: r.list, changes: r.changes, rest: r.rest, owners, ready: true, turn: state.turn + 1 });
  if (news) {
    void refresh();
    show(await call<View>("view"));
  }
}

export async function loadErp() {
  if (web) return;
  try {
    await take(await call<Reply>("erp.list"));
  } catch (e) {
    notify(failure(e));
  }
}

/** Bağlantıyı değiştirir; komutun döndürdüğünü, hata olursa `null` verir. */
export async function changeErp<T>(name: string, args: Record<string, unknown>): Promise<T | null> {
  try {
    const r = await call<Reply>(name, args);
    await take(r);
    return (r.made ?? {}) as T;
  } catch (e) {
    notify(failure(e));
    return null;
  }
}

/** Arka planda okunan ve gönderilenler: sayfa açıkken sık, değilken seyrek bakılır. */
export function watchErp() {
  if (web) return;
  void loadErp();
  let last = Date.now();
  setInterval(() => {
    const open = get().page === "erp", busy = state.sites.some((s) => s.status.busy);
    if (!state.sites.some((s) => s.on) || (document.hidden && !open)) return;
    if (Date.now() - last < (busy ? 900 : open ? 2900 : 14_000)) return;
    last = Date.now();
    void call<Reply>("erp.list").then(take, () => undefined);
  }, 1000);
}

/** ERP sayfasını istenen sekme ve bağlantıyla açar. */
export function openErp(tab: Tab, site: number | null = null) {
  putErp({ tab, site });
  setApp({ page: "erp", dialog: null });
}

const day = (v: unknown) => (v ? date(String(v)) : t("erpNoDue"));
/** Değişikliğin kullanıcı dilindeki cümlesi. */
export function changeText(c: Change): string {
  const d = c.detail, s = (v: unknown) => String(v ?? "");
  const text = {
    number: () => t("ch_number", s(d.from), s(d.to)), due: () => t("ch_due", day(d.from), day(d.to)), quantity: () => t("ch_quantity", s(d.part), s(d.from), s(d.to)), part: () => t("ch_part", s(d.from), s(d.to)), added: () => t("ch_added", s(d.part), s(d.to)),
    removed: () => t("ch_removed", s(d.part), s(d.from)), cancelled: () => t("ch_cancelled"), closed: () => t("ch_closed"), reopened: () => t("ch_reopened"), revision: () => t("ch_revision", s(d.part), s(d.from) || "–", s(d.to) || "–"),
    undrawn: () => t("ch_undrawn", s(d.part), s(d.to) || "–"), manual: () => t("ch_manual", s(d.name), t(`why_${d.why}` as Text)),
  }[c.kind]();
  const done = [d.cut ? t("ch_cut", d.cut) : "", d.released ? t("ch_released", d.released) : ""].filter(Boolean).join(", ");
  return done && c.kind !== "due" && c.kind !== "number" ? `${text} ${t("ch_already", done)}` : text;
}

const EVENT = { released: "ev_released", cancelled: "ev_cancelled", cut: "ev_cut", undone: "ev_undone" } as const;
export const eventText = (kind: string) => t(EVENT[kind as keyof typeof EVENT] ?? "ev_cut");

/** Günlük satırının cümlesi. */
export function logText(r: LogRow): string {
  const d = r.detail, n = (k: string) => Number(d[k] ?? 0), s = (k: string) => String(d[k] ?? "");
  switch (r.code) {
    case "read": {
      const all = ([["orders", "lg_orders"], ["changed", "lg_changed"], ["parts", "lg_parts"], ["stock", "lg_stock"]] as const).filter(([k]) => n(k) > 0).map(([k, id]) => t(id, num(n(k), 0)));
      return `${t("lg_read")}: ${all.join(", ")}`;
    }
    case "repeated": return t("lg_repeated", s("name"));
    case "refused": return [s("name"), s("text")].filter(Boolean).join(": ");
    case "lost": return t("lg_lost", s("name"), s("text"));
    case "fault": return s("text");
    case "failed": return `${s("number")}, ${eventText(s("kind"))}: ${s("text")}`;
    default: {
      const names = Array.isArray(d.names) ? d.names.join(", ") : "";
      return `${s("number")}, ${eventText(s("kind"))}: ${t(({ sent: "lt_sent", dry: "lt_dry", ready: "lt_ready", hand: "lt_hand" } as const)[r.code as "sent"] ?? "lt_sent")}${names ? ` (${names})` : ""}${d.draft ? `, ${t("erpDraft")}` : ""}`;
    }
  }
}
