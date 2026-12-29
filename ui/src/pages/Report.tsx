import { useCallback, useEffect, useState } from "react";
import { call, failure } from "../api";
import { clock } from "../dialogs/Cost";
import { arrange, floorName, getFloor, kwh, type ScrapReason, type Shift, type StopReason, useFloor } from "../floor";
import { len, num, percent, t, type Text, unitName } from "../i18n";
import { loadLinks } from "../links";
import { get, notify, set } from "../store";
import type { Boot } from "../types";
import { Check, Choice } from "../ui";
import { months } from "./Devices";

interface Data {
  machines: { id: number; name: string | null; kind: string | null; runs: number; counted: number; work: number; stopped: number; stop: StopReason | null; ratio: number | null; parts: number; scrap: number; oee: { available: number; pace: number; good: number; total: number } | null }[];
  stops: { reason: StopReason; count: number; seconds: number }[]; scraps: { reason: ScrapReason; quantity: number }[];
  learn: { machine: number; name: string; kind: string; material: string; thickness: number; runs: number; now: number; factor: number }[]; shift: boolean;
  /** Makineden okunan süreler (sn) ve elektrik (Wh). */ signals: { id: number; name: string | null; kind: string | null; running: number; paused: number; idle: number; fault: number; energy: number | null }[];
  power: { machine: number; name: string; kind: string; runs: number; now: number; power: number }[];
}

const SHIFT: Shift = { start: 480, end: 1080, rest: 60, days: [true, true, true, true, true, false, false] };

export function Report() {
  const floor = useFloor().floor!, own = floor.board.set;
  const [days, setDays] = useState<"7" | "30" | "90">("30"), [data, setData] = useState<Data | null>(null);
  const load = useCallback(() => call<Data>("floor.report", { days: +days }).then(setData, (e) => notify(failure(e))), [days]);
  useEffect(() => void load(), [load, floor.revision, own.shift]);
  const learn = async (l: Data["learn"][number]) => {
    try {
      setData(await call<Data>("floor.learn", { days: +days, machine: l.machine, material: l.material, thickness: l.thickness, factor: l.factor }));
      // Katsayı ayarların içindedir; açık proje ve Makineler sayfası yenisini görsün.
      set({ boot: { ...get().boot!, settings: (await call<Boot>("boot")).settings } });
      void loadLinks();
      notify({ message: t("learned", num(l.factor, 2)), good: true });
    } catch (e) {
      notify(failure(e));
    }
  };
  const correct = async (p: Data["power"][number]) => {
    try {
      setData(await call<Data>("floor.power", { days: +days, machine: p.machine, power: p.power }));
      set({ boot: { ...get().boot!, settings: (await call<Boot>("boot")).settings } });
      void loadLinks();
      notify({ message: t("pwDone", num(p.power, 1)), good: true });
    } catch (e) {
      notify(failure(e));
    }
  };
  const save = (x: Partial<typeof own>) => void arrange("board.set", { board: { ...getFloor().floor!.board.set, ...x } });
  const name = (m: { id: number; name: string | null; kind: string | null }) => (m.kind === null ? `#${m.id}` : floorName({ id: m.id, name: m.name ?? "", kind: m.kind }));
  const uncounted = data?.machines.reduce((n, m) => n + m.runs - m.counted, 0) ?? 0, most = data?.stops[0]?.seconds ?? 0;
  return (
    <div className="scroll summary-page report">
      <Choice value={days} label={t("tabReport")} options={[["7", t("days7")], ["30", t("days30")], ["90", t("days90")]]} onChange={setDays} />
      {data && !data.machines.length ? <div className="nothing"><b>{t("rpNone")}</b><p className="note">{t("rpNoneText")}</p></div> : data && (
        <>
          <div className="wide-table"><table className="grid">
            <thead><tr><th>{t("tabMachines1")}</th><th className="n">{t("rpSheets")}</th><th className="n">{t("rpWork")}</th><th className="n">{t("rpRatio")}</th><th className="n">{t("rpStop")}</th><th>{t("rpWhy")}</th><th className="n">{t("rpParts")}</th><th className="n">{t("rpScrap")}</th><th className="n">{t("rpOee")}</th></tr></thead>
            <tbody>
              {data.machines.map((m) => (
                <tr key={m.id}><td>{name(m)}</td><td className="n">{m.runs}</td><td className="n">{clock(m.work)}</td><td className="n">{m.ratio === null ? "—" : num(m.ratio, 2)}</td><td className="n">{m.stopped ? clock(m.stopped) : ""}</td><td>{m.stop && t(`sr_${m.stop}`)}</td><td className="n">{m.parts}</td><td className="n">{m.scrap || ""}</td>
                  <td className="n">{m.oee ? <>{percent(m.oee.total)}<small className="under">{t("oeeParts", percent(m.oee.available), percent(m.oee.pace), percent(m.oee.good))}</small></> : "—"}</td></tr>
              ))}
            </tbody>
          </table></div>
          {uncounted > 0 && <p className="note">{t("rpUncounted", uncounted)}</p>}
          {!data.shift && <p className="note">{t("oeeNeeds")}</p>}
          {!!data.stops.length && <><h2>{t("rpStops")}</h2><ul className="bars">{data.stops.map((s) => <li key={s.reason}><span>{t(`sr_${s.reason}`)}</span><i style={{ width: `${(100 * s.seconds) / Math.max(most, 1)}%` }} /><span className="n">{clock(s.seconds)}<small>{s.count} ×</small></span></li>)}</ul></>}
          {!!data.scraps.length && <><h2>{t("rpScraps")}</h2><ul className="bars">{data.scraps.map((s) => <li key={s.reason}><span>{t(`sc_${s.reason}`)}</span><i style={{ width: `${(100 * s.quantity) / data.scraps[0]!.quantity}%` }} /><span className="n">{s.quantity} {t("copies")}</span></li>)}</ul></>}
        </>
      )}
      {!!data?.signals.length && (
        <>
          <h2>{t("sgTitle")}</h2>
          <p className="note">{t("sgText")}</p>
          <div className="wide-table"><table className="grid">
            <thead><tr><th>{t("tabMachines1")}</th><th className="n">{t("sgRun")}</th><th className="n">{t("sgPause")}</th><th className="n">{t("sgIdle")}</th><th className="n">{t("sgFault")}</th><th className="n">{t("sgEnergy")}</th></tr></thead>
            <tbody>{data.signals.map((m) => <tr key={m.id}><td>{name(m)}</td>{([m.running, m.paused, m.idle, m.fault] as const).map((s, i) => <td key={i} className="n">{s ? clock(s) : ""}</td>)}<td className="n">{m.energy === null ? "—" : kwh(m.energy)}</td></tr>)}</tbody>
          </table></div>
        </>
      )}
      {!!data?.power.length && (
        <>
          <h2>{t("pwTitle")}</h2>
          <p className="note">{t("pwText")}</p>
          <ul className="learn">{data.power.map((p) => (
            <li key={p.machine}>
              <div><b>{floorName({ id: p.machine, name: p.name, kind: p.kind })}</b><small>{t("learnRow", p.runs)}</small></div>
              <span>{t("pwNow")}<b>{num(p.now, 1)} kW</b></span><span>{t("learnNew")}<b>{num(p.power, 1)} kW</b></span><button className="main" onClick={() => void correct(p)}>{t("learnApply")}</button>
            </li>
          ))}</ul>
        </>
      )}
      {!!data?.learn.length && (
        <>
          <h2>{t("learnTitle")}</h2>
          <p className="note">{t("learnText")}</p>
          <ul className="learn">{data.learn.map((l) => (
            <li key={`${l.machine} ${l.material} ${l.thickness}`}>
              <div><b>{[l.material || t("noMaterial"), l.thickness ? `${len(l.thickness)} ${unitName()}` : ""].filter(Boolean).join(" · ")}</b><small>{floorName({ id: l.machine, name: l.name, kind: l.kind })} · {t("learnRow", l.runs)}</small></div>
              <span>{t("learnNow")}<b>{num(l.now, 2)}</b></span><span>{t("learnNew")}<b>{num(l.factor, 2)}</b></span><button className="main" onClick={() => void learn(l)}>{t("learnApply")}</button>
            </li>
          ))}</ul>
        </>
      )}
      <h2>{t("shiftTitle")}</h2>
      <Check on={!!own.shift} onChange={(on) => save({ shift: on ? SHIFT : null })} label={t("shiftOn")} hint={t("shiftText")} />
      {own.shift && <ShiftForm key={JSON.stringify(own.shift)} shift={own.shift} save={(shift) => save({ shift })} />}
      <h2>{t("keepTitle")}</h2>
      <label className="keep"><span>{t("keepMonths")}<small>{t("keepText")}</small></span><select value={own.months} onChange={(e) => save({ months: +e.target.value })}>{[...new Set([6, 12, 24, 60, 0, own.months])].map((n) => <option key={n} value={n}>{months(n)}</option>)}</select></label>
    </div>
  );
}

function ShiftForm({ shift: s, save }: { shift: Shift; save: (s: Shift) => void }) {
  const text = (m: number) => `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
  const time = (label: Text, k: "start" | "end") => (
    <label>{t(label)}<input type="time" className="text" defaultValue={text(s[k])} onBlur={(e) => {
      const [h, m] = e.target.value.split(":").map(Number), v = h! * 60 + m!;
      if (Number.isFinite(v) && v !== s[k]) save({ ...s, [k]: v });
    }} /></label>
  );
  return (
    <div className="shift">
      {time("shiftStart", "start")}{time("shiftEnd", "end")}
      <label>{t("shiftRest")}<select value={s.rest} onChange={(e) => save({ ...s, rest: +e.target.value })}>{[...new Set([0, 15, 30, 45, 60, 75, 90, 120, s.rest])].sort((a, b) => a - b).map((m) => <option key={m} value={m}>{m} {t("minuteShort")}</option>)}</select></label>
      <fieldset><legend>{t("shiftDays")}</legend>{s.days.map((on, i) => <label key={i} className={on ? "on" : ""}><input type="checkbox" checked={on} onChange={() => save({ ...s, days: s.days.map((x, k) => (k === i ? !x : x)) })} />{t(`d${i}` as Text)}</label>)}</fieldset>
    </div>
  );
}
