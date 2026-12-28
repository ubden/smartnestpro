import { useSyncExternalStore } from "react";
import { call, failure } from "./api";
import { notify, set as setApp, shapes, show } from "./store";
import type { Shape, View } from "./types";

export interface Customer { id: number; name: string; contact: string; phone: string; email: string; address: string; note: string; profile: { layer: string; color: string; op: string }[] }
export interface Item {
  id: number; code: string; name: string; customer: number | null; material: string; grade: string; thickness: number; next_op: string; note: string;
  revision: string; revisions: number; shape: string; size: [number, number];
}
export interface Use { item: number; path: string; name: string; revision: string }
export interface Line { id: number; item: number | null; code: string; name: string; quantity: number; note: string; cut: number; released: number }
export interface Order { id: number; number: string; customer: number | null; due: string; created: string; note: string; closed: boolean; lines: Line[] }
export interface Stock {
  id: number; code: string; name: string; remnant: boolean; material: string; grade: string; thickness: number; width: number; height: number; count: number; cost: number | null; unit: string;
  location: string; shelf: string; heat: string; supplier: string; on_order: number; note: string; outline: [number, number][]; defects: [number, number][][]; parent: string; program: number | null; created: string; reserved: number;
}
export interface Program {
  id: number; number: string; project: string; state: "released" | "cut"; stock: number | null; released: string; cut: string | null;
  doc: { project: string; plate: string; code: string; heat: string; material: string; grade: string; thickness: number; density: number; width: number; height: number; area: number; placed: number; remnant: number; cost: number | null; parts: { name: string; code: string; order: string; customer: string; quantity: number }[]; remnants: number[] };
}
export interface Summary {
  stock: { material: string; grade: string; thickness: number; sheets: number; remnants: number; sheet_area: number; remnant_area: number; value: number; reserved: number }[];
  waste: { month: string; material: string; thickness: number; sheets: number; area: number; placed: number; remnant: number; scrap: number; scrap_kg: number }[];
}

/** Atölye kayıtları; sayfa açılınca okunur, her değişiklikte sunucudan yenilenir. */
export interface Shop { customers: Customer[]; items: Item[]; uses: Use[]; orders: Order[]; stocks: Stock[]; programs: Program[]; summary: Summary | null; ready: boolean }

let shop: Shop = { customers: [], items: [], uses: [], orders: [], stocks: [], programs: [], summary: null, ready: false };
const listeners = new Set<() => void>();
export const getShop = () => shop;
function put(p: Partial<Shop>) {
  shop = { ...shop, ...p };
  listeners.forEach((f) => f());
}
export const useShop = () => useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), getShop);

/** Kütüphane parçalarının çizimleri projedekilerle aynı önbellekte durur. */
async function drawings() {
  const keys = [...new Set(shop.items.map((i) => i.shape))].filter((k) => !shapes.has(k));
  if (!keys.length) return;
  Object.entries(await call<Record<string, Shape>>("shop.shapes", { keys })).forEach(([k, s]) => shapes.set(k, s));
  put({});
}

export async function refresh() {
  try {
    const [customers, items, orders, stocks, programs, summary] = await Promise.all([
      call<Customer[]>("shop.customers"), call<{ items: Item[]; uses: Use[] }>("shop.items"), call<Order[]>("shop.orders"), call<Stock[]>("shop.stocks"), call<Program[]>("shop.programs"), call<Summary>("shop.summary"),
    ]);
    put({ customers, items: items.items, uses: items.uses, orders, stocks, programs, summary, ready: true });
    await drawings();
  } catch (e) {
    notify(failure(e));
  }
}

/** Atölye kaydını değiştirir. Yeni kaydın kimliğini, hata olursa `null` döndürür. */
export async function change(name: string, args: Record<string, unknown>): Promise<number | null> {
  try {
    const r = await call<{ id?: number }>(name, args);
    await refresh();
    // Siparişin müşterisi ve termini projedeki parçalarda da görünür.
    if (name === "shop.order.set") show(await call<View>("view"));
    return r && typeof r === "object" && "id" in r ? r.id! : 0;
  } catch (e) {
    notify(failure(e));
    return null;
  }
}

/** Hem projeyi hem atölye kaydını değiştiren komut; cevaptaki görünüm gösterilir. */
export async function both<T extends object>(name: string, args: Record<string, unknown>): Promise<T | null> {
  try {
    const r = await call<T & { view?: View }>(name, args);
    show(r.view ?? (r as unknown as View));
    void refresh();
    return r;
  } catch (e) {
    notify(failure(e));
    return null;
  }
}

export const left = (l: Line) => Math.max(0, l.quantity - l.cut - l.released);
export const customerName = (id: number | null) => shop.customers.find((c) => c.id === id)?.name ?? "";
export const free = (s: Stock) => Math.max(0, s.count - s.reserved);
export const go = (page: "job" | "orders" | "stock" | "library" | "machines" | "floor" | "erp") => {
  setApp({ page });
  if (page !== "job" && page !== "machines" && page !== "erp") void refresh();
};
/** Bugünün tarihi, yerel saatle: `2026-12-31`. */
export const today = () => new Date(Date.now() - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 10);
