import { useState } from "react";
import { Setting } from "../hints";
import { len, size, t, unitName } from "../i18n";
import { act, actions, shapes, useApp } from "../store";
import type { Band, Extra, Finish, Material, Part } from "../types";
import { Icon, NumberField, Row, Switch, TextField, Thumb } from "../ui";

export const SIDES = ["left", "bottom", "right", "top"] as const;

/** Malzeme listesindeki kenar bandı kalemi → parçaya yazılan bant. */
const bandOf = (m: Material): Band => ({ name: m.name, thickness: m.thicknesses[0] ?? 0, width: m.sizes[0]?.[1] ?? 0, deduct: true });

/** Değişikliği seçili her parçanın kendi değerine uygular. */
type Put = (change: (f: Finish) => Partial<Finish>) => void;
/** İkilinin tek değerini değiştirir. */
const pair = <T,>(now: [T, T], i: 0 | 1, x: T): [T, T] => (i ? [now[0], x] : [x, now[1]]);

function same<T>(list: T[]): T | undefined {
  return list.every((x) => JSON.stringify(x) === JSON.stringify(list[0])) ? list[0] : undefined;
}

/** Parçaya yapılan işler: kenar bandı, paylar, dikiş, kat, kalite, ek işlem. Yalnız işe yarayanlar görünür. */
export function FinishBox({ chosen, simple }: { chosen: Part[]; simple: boolean }) {
  const { view, boot } = useApp();
  const v = view!, s = boot!.settings, ids = chosen.map((p) => p.id);
  const f = chosen.map((p) => p.finish);
  const put: Put = (change) => void actions.finish(ids, change);
  const any = (test: (x: Finish) => boolean) => v.parts.some((p) => test(p.finish));
  const wood = ["wood", "kitchen", "hobby"].includes(s.sector), cloth = s.sector === "textile" || v.nest.method === "roll";
  const showBands = !cloth && (!simple || wood || v.nest.method === "saw" || any((x) => x.bands.some(Boolean)));
  const showCloth = cloth || !simple || any((x) => x.seam > 0 || x.fold !== null || x.grade !== null || !!x.point);
  const used = f.some((x) => x.bands.some(Boolean) || x.seam || x.fold !== null || x.flip || x.grade !== null || x.point || x.extras.length || x.allow.some(Boolean) || x.turn || x.faces.some(Boolean));
  const one = chosen.length === 1 ? chosen[0]! : null;
  return (
    <details className="finish" open={used || undefined}>
      <summary>{t("opsTitle")}</summary>
      {one?.cut_size && size(one.cut_size) !== size(one.size) && <p className="facts">{t("cutSize", `${size(one.cut_size)} ${unitName()}`)}</p>}
      {showBands && <Bands chosen={chosen} put={put} />}
      {showBands && (
        <>
          <Setting hint="allow" label={t("allowance")}>
            <span className="pair">{([0, 1] as const).map((i) => <NumberField key={i} length suffix="" max={500} empty value={same(f.map((x) => x.allow[i])) ?? null} label={`${t("allowance")}, ${t(i ? "height" : "width")}`} onChange={(n) => n !== null && put((x) => ({ allow: pair(x.allow, i, n) }))} />)}</span>
          </Setting>
          {!simple && ([0, 1] as const).map((i) => <Row key={i} label={t(i ? "faceBack" : "faceFront")}><TextField keep value={same(f.map((x) => x.faces[i])) ?? ""} label={t(i ? "faceBack" : "faceFront")} onChange={(text) => put((x) => ({ faces: pair(x.faces, i, text) }))} /></Row>)}
        </>
      )}
      {showCloth && (
        <>
          <Setting hint="seam" label={t("seam")}><NumberField length max={200} empty value={same(f.map((x) => x.seam)) ?? null} label={t("seam")} onChange={(seam) => seam !== null && put(() => ({ seam }))} /></Setting>
          <Setting hint="fold" label={t("fold")}>
            <select value={same(f.map((x) => x.fold)) ?? ""} aria-label={t("fold")} onChange={(e) => { const fold = e.target.value === "" ? null : +e.target.value; put(() => ({ fold })); }}>
              <option value="">{t("foldNone")}</option>
              {SIDES.map((k, i) => <option key={k} value={i}>{t(k)}</option>)}
            </select>
          </Setting>
          <Setting hint="grade" label={t("leastGrade")}>
            <select value={same(f.map((x) => x.grade)) ?? ""} aria-label={t("leastGrade")} onChange={(e) => { const grade = e.target.value === "" ? null : +e.target.value; put(() => ({ grade })); }}>
              <option value="">{t("anyGrade")}</option>
              {[1, 2, 3, 4].map((g) => <option key={g} value={g}>{g}</option>)}
            </select>
          </Setting>
          {one && <Point part={one} put={put} />}
        </>
      )}
      {!simple && <Setting hint="grainTurn" label={t("grainTurn")}><NumberField min={-360} max={360} suffix="°" empty value={same(f.map((x) => x.turn)) ?? null} label={t("grainTurn")} onChange={(turn) => turn !== null && put(() => ({ turn }))} /></Setting>}
      {(showCloth || !simple) && (
        <Row label={f.every((x) => x.flip) ? t("flipped") : ""}><button onClick={() => void act("part.twin", { ids })}><Icon name="mirror" size={16} />{t("twin")}</button></Row>
      )}
      <Extras list={same(f.map((x) => x.extras)) ?? []} put={(change) => put((x) => ({ extras: change(x.extras) }))} />
    </details>
  );
}

/** Parçanın resmi ve dört kenarı: kenara basınca seçili bant takılır veya çıkar. */
function Bands({ chosen, put }: { chosen: Part[]; put: Put }) {
  const { view, boot } = useApp();
  const known = boot!.settings.materials.filter((m) => m.kind === "band").map(bandOf);
  // Örnek işteki veya başka bilgisayardan gelen projedeki bant listede olmayabilir.
  const seen = view!.parts.flatMap((p) => p.finish.bands).filter((b): b is Band => !!b);
  const all = [...known, ...seen].filter((b, i, list) => list.findIndex((x) => x.name === b.name) === i);
  const now = SIDES.map((_, i) => same(chosen.map((p) => p.finish.bands[i]!)));
  const [name, setName] = useState<string | null>(null);
  const pick = all.find((b) => b.name === name) ?? now.find((b): b is Band => !!b) ?? all[0];
  if (!pick) return <p className="note">{t("bandMissing")}</p>;
  const on = now.map((b) => !!b), some = on.some(Boolean);
  const write = (change: (b: Band | null, i: number, all: (Band | null)[]) => Band | null) => put((x) => ({ bands: x.bands.map(change) as Finish["bands"] }));
  const fresh = (all: (Band | null)[]): Band => ({ ...pick, deduct: all.find(Boolean)?.deduct ?? true });
  const full = on.every(Boolean);
  return (
    <div className="bands">
      <Row label={t("bandTitle")}>
        <select value={pick.name} aria-label={t("bandPick")} onChange={(e) => {
          const next = all.find((b) => b.name === e.target.value)!;
          setName(next.name);
          if (some) write((b) => b && { ...next, deduct: b.deduct });
        }}>
          {all.map((b) => <option key={b.name}>{b.name}</option>)}
        </select>
      </Row>
      <div className="band-box" role="group" aria-label={t("bandTitle")}>
        {SIDES.map((k, i) => <button key={k} className={k} aria-pressed={on[i]} aria-label={t(k)} title={t(k)} onClick={() => write((b, j, all) => (j !== i ? b : on[i] ? null : fresh(all)))} />)}
        <Thumb shape={shapes.get(chosen[0]!.shape)} />
      </div>
      <p className="note">{t("bandText")} <button className="link" onClick={() => write((b, _, all) => (full ? null : b ?? fresh(all)))}>{t(full ? "bandClear" : "bandAll")}</button></p>
      {some && <Setting hint="deduct" label={t("bandDeduct")}><Switch on={chosen.flatMap((p) => p.finish.bands).every((b) => !b || b.deduct)} label={t("bandDeduct")} onChange={(deduct) => write((b) => b && { ...b, deduct })} /></Setting>}
    </div>
  );
}

function Point({ part, put }: { part: Part; put: Put }) {
  const at = part.finish.point;
  return (
    <>
      <Setting hint="point" label={t("matchPoint")}><Switch on={!!at} label={t("matchPoint")} onChange={(x) => put(() => ({ point: x ? [part.size[0] / 2, part.size[1] / 2] : null }))} /></Setting>
      {at && (
        <Row label={at[0] === part.size[0] / 2 && at[1] === part.size[1] / 2 ? t("matchCenter") : ""}>
          <span className="pair">{([0, 1] as const).map((i) => <NumberField key={i} length suffix={i ? "y" : "x"} min={-100000} max={100000} value={at[i]} label={`${t("matchPoint")} ${i ? "y" : "x"}`} onChange={(n) => n !== null && put((x) => ({ point: pair(x.point ?? at, i, n) }))} />)}</span>
        </Row>
      )}
    </>
  );
}

function Extras({ list, put }: { list: Extra[]; put: (change: (now: Extra[]) => Extra[]) => void }) {
  const currency = useApp().boot!.settings.currency;
  const change = (i: number, x: Partial<Extra>) => put((now) => now.map((e, j) => (j === i ? { ...e, ...x } : e)));
  return (
    <>
      <h4>{t("extras")}<button className="quiet" title={t("addExtra")} aria-label={t("addExtra")} onClick={() => put((now) => [...now, { name: "", count: 1, price: 0 }])}><Icon name="plus" size={14} /></button></h4>
      {!!list.length && <p className="note">{t("extrasText")}</p>}
      {list.map((e, i) => (
        <div className="extra" key={i}>
          <TextField keep value={e.name} placeholder={t("name")} label={`${t("extras")} ${i + 1}, ${t("name")}`} onChange={(name) => change(i, { name })} />
          <NumberField max={1e6} suffix="×" value={e.count} label={`${t("extras")} ${i + 1}, ${t("each")}`} onChange={(count) => count !== null && change(i, { count })} />
          <NumberField max={1e9} digits={2} suffix={currency} value={e.price} label={`${t("extras")} ${i + 1}, ${t("price")}`} onChange={(price) => price !== null && change(i, { price })} />
          <button className="quiet" title={t("remove")} aria-label={t("remove")} onClick={() => put((now) => now.filter((_, j) => j !== i))}><Icon name="x" size={14} /></button>
        </div>
      ))}
    </>
  );
}

/** Ölçü listesini okur: `2800x2070; 2500x1250`, çubukta yalnız boy: `6000; 12000`. Anlaşılmayan varsa `null`. */
export function readSizes(text: string, read: (s: string) => number | null, section?: number): [number, number][] | null {
  const rows = text.split(/[;\n]/).map((s) => s.trim()).filter(Boolean).map((s) => s.split(/\s*[x×*]\s*/i).map(read)).map((r) => (r.length === 1 && section ? [r[0]!, section] : r));
  return rows.every((r) => r.length === 2 && r.every((n) => n !== null && n > 0)) ? (rows as [number, number][]) : null;
}
export const writeSizes = (list: [number, number][]) => list.map((s) => `${len(s[0], 4)}x${len(s[1], 4)}`).join("; ");
