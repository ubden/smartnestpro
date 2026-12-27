import { area, len, percent, size, t, unitName } from "../i18n";
import type { Slice } from "../store";
import type { Outcome, Placement, Plate, Released, Shape, Used, View } from "../types";
import type { Board, Item, Scene } from "./scene";

/** Ekranda gösterilen plaka: sonuçtaki veya yayımlanmış. Alt şerit ve kanvas aynı sırayı kullanır. */
export interface Sheet { key: string; plate: Plate; parts: Used[]; placements: Placement[]; released: Released | null }

export function sheetsOf(v: View): Sheet[] {
  const r = v.result;
  return [
    ...(r?.layout.sheets ?? []).map((s) => ({
      key: s.id, plate: r!.plates.find((p) => String(p.id) === s.stock_id)!, parts: r!.parts, placements: r!.layout.placements.filter((q) => q.sheet_id === s.id), released: null,
    })),
    ...v.released.map((x) => ({ key: `r${x.id}`, plate: x.plate, parts: x.parts, placements: x.placements, released: x })),
  ];
}

const ring = (p: number[]) => {
  let s = 0;
  for (let i = 0, j = p.length - 2; i < p.length; j = i, i += 2) s += p[j]! * p[i + 1]! - p[i]! * p[j + 1]!;
  return Math.abs(s) / 2;
};
/** Çizilen çokgenin alanı; yalnız doluluk yüzdesi için. */
const areaOf = (s?: Shape) => (s ? ring(s.near.outer) - s.near.holes.reduce((a, h) => a + ring(h), 0) : 0);
const outline = (p: [number, number][]) => ring(p.flat());
export const plateArea = (p: Plate) => (p.outline.length ? outline(p.outline) : p.width * p.height) - p.defects.reduce((s, d) => s + outline(d), 0);

export function filled(s: Sheet, shapes: Map<string, Shape>): number {
  const areas = new Map(s.parts.map((p) => [String(p.id), areaOf(shapes.get(p.shape))]));
  return s.placements.reduce((sum, q) => sum + (areas.get(q.part_id) ?? 0), 0) / plateArea(s.plate);
}

/** Harcanan malzeme: çubukta boy, diğerlerinde alan. */
export function spent(v: View, mm2: number): string {
  const section = (v.result?.nest?.method ?? v.nest.method) === "bar" ? (v.result?.plates[0] ?? v.plates[0])?.height : 0;
  return section ? `${len(mm2 / section, 0)} ${unitName()}` : area(mm2);
}

/** Plakaların ekranda en büyük göründüğü satır genişliği. */
function widest(sizes: [number, number][], gap: number, ratio: number): number {
  let best = [0, Infinity], sum = 0;
  const widths = sizes.slice(0, 60).map(([w]) => (sum += w + gap) - gap + 1);
  for (const limit of new Set(widths.map((w) => Math.max(w, ...sizes.map((s) => s[0] + 1))))) {
    let x = 0, row = 0, high = 0, wide = 0;
    for (const [w, h] of sizes) {
      if (x > 0 && x + w > limit) [x, high, row] = [0, high + row + 2 * gap, 0];
      wide = Math.max(wide, x + w);
      x += w + gap;
      row = Math.max(row, h);
    }
    const need = Math.max(wide / ratio, high + row);
    if (need < best[1]!) best = [limit, need];
  }
  return best[0]!;
}

/** Yerleşim: plakalar yan yana, geniş ekrana göre satırlara bölünür. */
export function layoutScene(v: View, r: Outcome | null, shapes: Map<string, Shape>, ratio: number, cuts: Record<string, Slice[]> = {}): Scene {
  const boards: Board[] = [], items: Item[] = [];
  const sheets = sheetsOf(v), made = r?.nest?.method ?? v.nest.method;
  const banded = new Map(v.parts.filter((p) => p.finish.bands.some(Boolean)).map((p) => [p.id, p.finish.bands.map(Boolean)]));
  const number = new Map(v.parts.map((p, i) => [p.id, i]));
  const pinned = new Set(r?.pinned.map((k) => k.join(":")));
  const gap = Math.max(...sheets.map((s) => Math.max(s.plate.width, s.plate.height)), 1) * 0.08;
  const limit = widest(sheets.map((s) => [s.plate.width, s.plate.height]), gap, ratio);
  let x = 0, y = 0, row = 0;
  sheets.forEach((s, i) => {
    const p = s.plate, rel = s.released;
    if (x > 0 && x + p.width > limit) {
      x = 0;
      y -= row + 2 * gap;
      row = 0;
    }
    const rest = !rel && i === r?.metrics.last_sheet ? (r.metrics.rest ?? undefined) : undefined;
    boards.push({
      x, y: y - p.height, w: p.width, h: p.height, paper: true, edge: v.stale || rel ? 0 : v.nest.edge, margins: rel ? undefined : p.margins, outline: p.outline, defects: p.defects, frozen: !!rel,
      bar: made === "bar", rest, seen: rest && made === "roll" && rest[0] > 0 ? Math.min(p.width, rest[0] * 1.06) : undefined, zones: p.zones, weave: p.weave, cuts: cuts[s.key], sheet: rel ? undefined : s.key,
      title: [
        rel ? `${rel.number} · ${t(rel.cut ? "stateCut" : "stateReleased")}` : `${t(made === "bar" ? "bars" : made === "roll" ? "onRoll" : "sheet")} ${i + 1}`, [p.code, p.name].filter(Boolean).join(" "), made === "bar" ? `${len(p.width)} ${unitName()}` : `${len(p.width)} × ${len(p.height)}`, `${percent(filled(s, shapes))} ${t("full")}`,
        rest && rest[2] * rest[3] > p.width * p.height * 0.05 ? `${t("restOf")} ${len(rest[2], 0)}${made === "bar" ? "" : ` × ${len(rest[3], 0)}`}` : "",
      ].filter(Boolean).join("   "),
    });
    const index = new Map(s.parts.map((q, j) => [String(q.id), j]));
    for (const q of s.placements) {
      const j = index.get(q.part_id);
      if (j === undefined) continue;
      const part = s.parts[j]!;
      items.push({
        shape: part.shape, x: x + q.transform.translation[0], y: y - p.height + q.transform.translation[1], angle: q.transform.rotation_radians, mirror: q.transform.mirrored,
        group: i, hue: number.get(part.id) ?? j, ref: part.id, copy: rel ? -1 : q.copy_index, pinned: !rel && pinned.has(`${part.id}:${q.copy_index}`), name: part.name, ops: part.ops, styles: part.styles, bands: banded.get(part.id),
      });
    }
    x += p.width + gap;
    row = Math.max(row, p.height);
  });
  return { boards, items, numbers: true };
}

/** Parça görünümü: her parçadan bir tane, satırlar hâlinde. */
export function partsScene(v: View, shapes: Map<string, Shape>, ratio: number): Scene {
  const boards: Board[] = [], items: Item[] = [];
  const known = v.parts.filter((p) => shapes.has(p.shape));
  const pad = Math.max(...known.map((p) => Math.max(...p.size)), 10) * 0.07;
  const limit = Math.max(Math.sqrt(known.reduce((s, p) => s + (p.size[0] + 2 * pad) * (p.size[1] + 4 * pad), 0) * ratio) * 1.05, ...known.map((p) => p.size[0] + 1));
  let x = 0, y = 0, row = 0;
  for (const p of [...known].sort((a, b) => b.size[1] - a.size[1])) {
    if (x > 0 && x + p.size[0] > limit) {
      x = 0;
      y -= row + 4 * pad;
      row = 0;
    }
    const f = v.files.find((q) => q.id === p.file);
    boards.push({ x, y: y - p.size[1], w: p.size[0], h: p.size[1], paper: false, title: `${p.name}   ${size(p.size)}   × ${p.quantity}` });
    items.push({ shape: p.shape, x, y: y - p.size[1], angle: 0, mirror: false, group: boards.length - 1, hue: v.parts.indexOf(p), ref: p.id, copy: -1, name: p.name, ops: f?.settings.ops ?? [], styles: f?.styles ?? [] });
    x += p.size[0] + 2 * pad;
    row = Math.max(row, p.size[1]);
  }
  return { boards, items, numbers: false };
}
