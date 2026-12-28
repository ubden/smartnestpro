import { Fragment, useState } from "react";
import { call, chooseCuts, failure } from "../api";
import { len, num, type Text, t, unitName } from "../i18n";
import { actions, notify, useApp } from "../store";
import type { Cutting, ImportedCut, Process, Settings } from "../types";
import { Check, Icon, NumberField, Row } from "../ui";
import { ActiveMachine } from "../pages/Machines";
import { QuoteForm } from "./Cost";

type Field = Exclude<keyof Process, "table">;

function useProcess() {
  const s = useApp().boot!.settings, p = s.process;
  const put = (x: Partial<Process>) => void actions.settings({ ...s, process: { ...p, ...x } });
  const row = (k: Field, label: Text, suffix: string, o: { length?: boolean; max?: number; min?: number; digits?: number } = {}) => (
    <Row label={t(label)}><NumberField max={1e6} {...o} value={p[k]} suffix={suffix} label={t(label)} onChange={(v) => v !== null && put({ [k]: v })} /></Row>
  );
  return { s, p, put, row };
}

interface CellOptions { length?: boolean; integer?: boolean; min?: number; max?: number; digits?: number }
/** Kesim yolunun kullandığı sütunlar; boş kalan genel ayardan veya öneriden gelir. */
const MORE: [Exclude<keyof Cutting, "material">, Text, CellOptions, string[]?][] = [
  ["kerf", "kerf", { length: true, max: 60 }], ["lead", "leadCol", { length: true, max: 200 }, ["laser", "plasma", "waterjet", "router"]], ["power", "cutPower", { max: 100 }, ["laser"]],
  ["number", "camNumber", { integer: true, max: 999999 }, ["plasma"]], ["pierce_height", "pierceHeight", { length: true, max: 100 }, ["plasma"]], ["cut_height", "cutHeight", { length: true, max: 100 }, ["plasma"]], ["volts", "volts", { max: 1000 }, ["plasma"]], ["amps", "amps", { max: 2000 }, ["plasma"]],
];
const BLANK = { kerf: 0, lead: 0, number: 0, pierce_height: 0, cut_height: 0, volts: 0, amps: 0, power: 0 };

/** Dosyadan okunan satırlar; malzemesi seçilip kalınlığı denetlenir. */
function ImportCuts({ rows, materials, start, add, close }: { rows: ImportedCut[]; materials: string[]; start: string; add: (list: Cutting[]) => void; close: () => void }) {
  const [material, setMaterial] = useState(materials.includes(start) ? start : (materials[0] ?? ""));
  const [list, setList] = useState(() => rows.map((r) => ({ ...r, on: r.thickness > 0 })));
  const change = (i: number, x: Partial<(typeof list)[number]>) => setList(list.map((y, j) => (j === i ? { ...y, ...x } : y)));
  const chosen = list.filter((r) => r.on && r.thickness > 0);
  return (
    <div className="import-cuts" role="group" aria-label={t("importTitle")}>
      <Row label={t("importFor")}><select value={material} aria-label={t("importFor")} onChange={(e) => setMaterial(e.target.value)}>{materials.map((m) => <option key={m}>{m}</option>)}</select></Row>
      <div className="wide-table">
        <table className="cutting">
          <thead><tr><th>{t("inFile")}</th><th>{t("thickness")}</th><th>{t("speed")}</th><th>{t("kerf")}</th><th>{t("pierceTime")}</th><th>{t("amps")}</th></tr></thead>
          <tbody>
            {list.map((r, i) => (
              <tr key={i}>
                <td><Check on={r.on} label={`${r.number || ""} ${r.name}`.trim() || "–"} onChange={(on) => change(i, { on })} /></td>
                <td><NumberField length suffix="" value={r.thickness || null} empty placeholder="?" max={500} label={`${r.name}, ${t("thickness")}`} onChange={(v) => change(i, { thickness: v ?? 0, on: !!v })} /></td>
                <td>{len(r.speed, 0)}</td><td>{len(r.kerf, 3)}</td><td>{num(r.pierce, 2)}</td><td>{num(r.amps)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="links">
        <button onClick={close}>{t("cancel")}</button>
        <button className="main" disabled={!chosen.length || !material} onClick={() => add(chosen.map((r) => ({ ...BLANK, material, thickness: r.thickness, speed: r.speed, pierce: r.pierce, gas: 0, factor: 1, kerf: r.kerf, number: r.number, pierce_height: r.pierce_height, cut_height: r.cut_height, volts: r.volts, amps: r.amps })))}>{t("importAdd", chosen.length)}</button>
      </p>
    </div>
  );
}

/** Makinenin hızları ve malzemeye özel kesim tablosu. */
export function MachinePage() {
  const { s, p, put, row } = useProcess();
  const minute = `${unitName()}/${t("minuteShort")}`, second = t("secondsUnit");
  const sawn = ["saw", "bridge", "shear", "bandsaw"].includes(s.machine);
  const table = (list: Cutting[]) => put({ table: list });
  const { view } = useApp();
  const [found, setFound] = useState<ImportedCut[] | null>(null);
  // Makinenin kullanmadığı sütun gösterilmez.
  const more = sawn ? [] : MORE.filter(([, , , only]) => !only || only.includes(s.machine));
  const reset = async () => {
    try {
      // Yalnız makinenin süre modeli döner; malzemeler, plaka ve teklif kalır.
      const x = await call<Settings>("sector.apply", { settings: s, sector: s.sector, machine: s.machine });
      put(x.process);
    } catch (e) {
      notify(failure(e));
    }
  };
  return (
    <>
      <ActiveMachine />
      <p className="note">{t("processText")}</p>
      {row("speed", "speed", minute, { length: true })}
      {row("mark", "markSpeed", minute, { length: true })}
      {row("rapid", "rapid", minute, { length: true })}
      {row("accel", "accel", `${unitName()}/s²`, { length: true })}
      {row("pierce", sawn ? "cutHandling" : "pierceTime", second, { max: 600 })}
      {row("head", "headTime", second, { max: 600 })}
      {row("load", "loadTime", second, { max: 36000 })}
      {row("factor", "factor", "×", { min: 0.05, max: 20, digits: 3 })}
      <button className="link" onClick={() => void reset()}>{t("resetMachine")}</button>
      <h4>{t("cuttingTable")}<button className="quiet" title={t("addRow")} aria-label={t("addRow")} onClick={() => table([...p.table, { material: s.materials[0]?.name ?? "", thickness: s.materials[0]?.thicknesses[0] ?? 0, speed: 0, pierce: 0, gas: 0, factor: 1, ...BLANK }])}><Icon name="plus" size={14} /></button></h4>
      <p className="note">{t("cuttingTableText")}</p>
      {!sawn && (
        <p className="links">
          <button onClick={() => void chooseCuts().then((f) => f && call<{ rows: ImportedCut[] }>("cam.import", { ...f }).then((x) => setFound(x.rows))).catch((e) => notify(failure(e)))}><Icon name="folder" size={15} />{t("importCuts")}</button>
          <small>{t("importCutsText")}</small>
        </p>
      )}
      {found && <ImportCuts rows={found} materials={s.materials.map((m) => m.name)} start={view?.material ?? ""} close={() => setFound(null)} add={(list) => (table([...p.table, ...list]), setFound(null), notify({ message: t("importDone", list.length), good: true }))} />}
      {!!p.table.length && (
        <div className="wide-table">
          <table className="cutting">
            <thead><tr><th>{t("material")}</th><th>{t("thickness")}</th><th>{t("speed")}</th><th>{t("pierceTime")}</th><th>{t("gasHour")}</th><th>×</th>{more.map(([k, name]) => <th key={k}>{t(name)}</th>)}<th /></tr></thead>
            <tbody>
              {p.table.map((r, i) => {
                const change = (x: Partial<Cutting>) => table(p.table.map((y, j) => (j === i ? { ...y, ...x } : y)));
                const cell = (k: Exclude<keyof Cutting, "material">, o: CellOptions = {}) => (
                  <td><NumberField suffix="" {...o} empty={k !== "factor" && k !== "thickness"} placeholder="–" value={r[k] || (k === "thickness" ? 0 : null)} label={`${r.material}, ${k}`} onChange={(v) => change({ [k]: v ?? 0 })} /></td>
                );
                return (
                  <tr key={i}>
                    <td><select value={r.material} aria-label={t("material")} onChange={(e) => change({ material: e.target.value })}>{[...new Set([r.material, ...s.materials.map((m) => m.name)])].map((m) => <option key={m}>{m}</option>)}</select></td>
                    {cell("thickness", { length: true })}{cell("speed", { length: true })}{cell("pierce", { max: 600 })}{cell("gas", { digits: 2 })}{cell("factor", { min: 0.05, max: 20, digits: 3 })}
                    {more.map(([k, , o]) => <Fragment key={k}>{cell(k, o)}</Fragment>)}
                    <td><button className="quiet" title={t("remove")} aria-label={t("remove")} onClick={() => table(p.table.filter((_, j) => j !== i))}><Icon name="x" size={14} /></button></td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}

/** Saat ücretleri, kesim birim fiyatları ve teklifin varsayılanları. */
export function CostPage() {
  const { s, p, put, row } = useProcess();
  const c = s.currency, money = { digits: 2, max: 1e9 };
  return (
    <>
      <p className="note">{t("costText")}</p>
      {row("hourly", "hourly", c, money)}
      {row("operator", "operator", c, money)}
      {row("gas", "gasHour", c, money)}
      {row("wear", "wearHour", c, money)}
      {row("power", "power", "kW", { max: 1000, digits: 2 })}
      {row("energy", "energyPrice", c, money)}
      {row("per_metre", "perMetre", `${c}/m`, money)}
      {row("per_pierce", "perPierce", c, money)}
      {row("setup", "setupCost", c, money)}
      <Row label={t("credit")}><NumberField max={100} value={p.credit * 100} suffix="%" label={t("credit")} onChange={(v) => v !== null && put({ credit: v / 100 })} /></Row>
      {row("remnant", "leastRemnant", unitName(), { length: true, max: 5000 })}
      {row("band_spare", "bandSpare", unitName(), { length: true, max: 1000 })}
      <h4>{t("quoteDefaults")}</h4>
      <QuoteForm defaults value={s.quote} onChange={(x) => void actions.settings({ ...s, quote: { ...s.quote, ...x } })} />
    </>
  );
}
