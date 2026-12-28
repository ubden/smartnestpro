import { useState } from "react";
import { web } from "../api";
import { filled, type Sheet, sheetsOf, spent } from "../canvas/build";
import { SentTo } from "../dialogs/Send";
import { Setting } from "../hints";
import { count, area, date, len, num, percent, size, t, unitName } from "../i18n";
import { both } from "../shop";
import { act, actions, set, shapes, useApp } from "../store";
import { CustomerPicker } from "../pages/Customer";
import type { Method, Outcome, Part, Rotation, Rule, Tag } from "../types";
import { Icon, NumberField, Row, Switch, TextField } from "../ui";
import { FinishBox } from "./Finish";
import { MethodBox } from "./Method";
import { Plates } from "./Plates";
import { Section } from "./Section";

export function Inspector() {
  const { view, selection, picked, sheet, tab, boot } = useApp();
  const v = view!, simple = boot!.settings.simple;
  const chosen = v.parts.filter((p) => selection.includes(p.id));
  const own = tab === "layout" && sheet !== null ? sheetsOf(v)[sheet] : undefined;
  const n = v.nest;
  return (
    <aside className="right" aria-label={t("settings")}>
      <Run />
      <div className="scroll">
        {tab === "layout" && !!picked.length && <Picked />}
        {own && <SheetBox sheet={own} index={sheet!} />}
        {!!chosen.length && <PartBox chosen={chosen} simple={simple} />}
        <JobBox simple={simple} />
        <Plates plates={v.plates} simple={simple} />
        <MethodBox simple={simple} />
        <Section title={t("partDefault")}>
          <RuleEditor rule={n.rule} simple={simple} method={n.method} onChange={(rule) => void actions.nestSettings({ rule })} />
        </Section>
        <Section title={t("searchTitle")}>
          <Setting hint="seconds" label={t("secondsLabel")}><NumberField min={1} max={300} value={n.seconds} suffix={t("secondsUnit")} label={t("secondsLabel")} onChange={(seconds) => seconds !== null && void actions.nestSettings({ seconds })} /></Setting>
          {!simple && (
            <>
              <Setting hint="target" label={t("targetLabel")}><NumberField empty min={1} max={100} value={n.target} suffix="%" placeholder={t("none")} label={t("targetLabel")} onChange={(target) => void actions.nestSettings({ target })} /></Setting>
              <Setting hint="group" label={t("groupLabel")}>
                <select value={n.group} aria-label={t("groupLabel")} onChange={(e) => void actions.nestSettings({ group: e.target.value as typeof n.group })}>
                  <option value="none">{t("groupNone")}</option><option value="order">{t("groupOrder")}</option><option value="customer">{t("groupCustomer")}</option>
                </select>
              </Setting>
              <Setting hint="remnants" label={t("remnantsFirst")}><Switch on={n.remnants_first} label={t("remnantsFirst")} onChange={(remnants_first) => void actions.nestSettings({ remnants_first })} /></Setting>
              <Setting hint="repeatable" label={t("repeatable")}><Switch on={n.repeatable} label={t("repeatable")} onChange={(repeatable) => void actions.nestSettings({ repeatable })} /></Setting>
            </>
          )}
        </Section>
        <p className="mode">
          <button className="link" onClick={() => void actions.settings({ ...boot!.settings, simple: !simple })}>{t(simple ? "showExpert" : "showSimple")}</button>
        </p>
      </div>
    </aside>
  );
}

/** Ortak değer; seçilenler farklıysa `null`. */
function same<T>(list: T[]): T | null {
  return list.every((x) => x === list[0]) ? list[0]! : null;
}

function PartBox({ chosen, simple }: { chosen: Part[]; simple: boolean }) {
  const { view, selection } = useApp();
  const v = view!, one = chosen.length === 1 ? chosen[0]! : null;
  const change = (patch: Parameters<typeof actions.part>[1]) => void actions.part(selection, patch);
  const tag = (k: keyof Tag) => same(chosen.map((p) => p.tag[k])) as string | null;
  const field = (k: "code" | "customer" | "next_op" | "note" | "order", label: string) => (
    <Row label={label}><TextField keep value={tag(k) ?? ""} placeholder={tag(k) === null ? t("mixed") : ""} label={label} onChange={(x) => change({ tag: { [k]: x } })} /></Row>
  );
  const most = chosen.every((p) => p.most), old = chosen.filter((p) => p.outdated);
  return (
    <Section title={one ? one.name : `${count(chosen.length, "piece")} ${t("selected")}`} side={<button className="quiet" title={t("deletePart")} aria-label={t("deletePart")} onClick={() => void act("part.remove", { ids: selection })}><Icon name="trash" size={15} /></button>}>
      {one && (
        <p className="facts">
          {size(one.size)} {unitName()} · {area(one.area)}
          {!!one.holes && ` · ${one.holes} ${t(one.holes === 1 ? "hole" : "holes")}`}
          {!!one.bridges && ` · ${count(one.bridges, "bridges")}`}
        </p>
      )}
      {!!old.length && (
        <p className="problem">
          <Icon name="warn" size={16} />
          <span>{t("outdated", old[0]!.outdated!)}<button className="link" onClick={() => void act("item.refresh", { parts: old.map((p) => p.id) })}>{t("refreshPart")}</button></span>
        </p>
      )}
      <Row label={t("quantity")}>
        <NumberField integer max={10000} empty value={most ? null : same(chosen.map((p) => p.quantity))} placeholder={most ? t("asMany") : ""} label={t("quantity")} onChange={(q) => q !== null && change({ quantity: q, most: false })} />
      </Row>
      {one && one.released > 0 && <p className="facts">{t("releasedOf", one.released)}</p>}
      {!simple && (
        <>
          <Setting hint="most" label={t("mostLabel")}><Switch on={most} label={t("mostLabel")} onChange={(x) => change({ most: x })} /></Setting>
          <Setting hint="filler" label={t("fillerLabel")}><Switch on={chosen.every((p) => p.filler)} label={t("fillerLabel")} onChange={(filler) => change({ filler })} /></Setting>
          <Setting hint="priority" label={t("priorityLabel")}>
            <select value={same(chosen.map((p) => p.priority)) ?? ""} aria-label={t("priorityLabel")} onChange={(e) => change({ priority: +e.target.value })}>
              {same(chosen.map((p) => p.priority)) === null && <option value="" />}
              {([[2, "urgent"], [1, "high"], [0, "normal"], [-1, "low"]] as const).map(([n, k]) => <option key={n} value={n}>{t(k)}</option>)}
            </select>
          </Setting>
          <Setting hint="due" label={t("due")}><input type="date" className="text" value={tag("due") ?? ""} aria-label={t("due")} onChange={(e) => change({ tag: { due: e.target.value } })} /></Setting>
        </>
      )}
      {!simple && <RuleEditor rule={chosen[0]!.rule ?? v.nest.rule} method={v.nest.method} onChange={(rule) => change({ rule })} />}
      {chosen.some((p) => p.rule) && (
        <p className="exception">
          <span className="mark">●</span> {t("exception")}
          <button className="link" onClick={() => change({ rule: null })}>{t("useDefault")}</button>
        </p>
      )}
      <FinishBox chosen={chosen} simple={simple} />
      {!simple && (
        <details>
          <summary>{t("partInfo")}</summary>
          {field("code", t("code"))}{field("customer", t("customer"))}{field("order", t("order"))}{field("next_op", t("nextOp"))}{field("note", t("note"))}
        </details>
      )}
      <div className="buttons">
        <button onClick={() => set({ dialog: "drawing" })}><Icon name="file" size={16} />{t("drawing")}</button>
        <button onClick={() => void both<{ kept: number }>("item.keep", { parts: selection }).then((r) => r && set({ notice: { message: t("keptItems", r.kept), good: true } }))}>{t("toLibrary")}</button>
      </div>
    </Section>
  );
}

/** Yerleşimde seçili kopyalar: çevir, sabitle, plakadan kaldır. */
function Picked() {
  const { view, picked } = useApp();
  const v = view!, r = v.result;
  const pinned = new Set(r?.pinned.map((k) => k.join(":")));
  const all = picked.every((k) => pinned.has(k.join(":")));
  const [step, setStep] = useState(90);
  if (!r) return null;
  return (
    <Section title={t("pickedTitle", picked.length)}>
      <p className="note">{t("pickedText")}</p>
      <div className="buttons">
        <button onClick={() => void actions.pin()} aria-pressed={all}><Icon name="pin" size={16} />{t(all ? "unpin" : "pin")}</button>
        <button onClick={() => void act("layout.remove", { items: picked })}><Icon name="x" size={16} />{t("offSheet")}</button>
      </div>
      <Row label={t("turn")}>
        <span className="turning">
          <button className="quiet" aria-label={t("turnLeft", num(step))} title={t("turnLeft", num(step))} onClick={() => void actions.move([0, 0], step)}><Icon name="undo" size={16} /></button>
          <NumberField value={step} min={0.1} max={180} suffix="°" label={t("turn")} onChange={(s) => s !== null && setStep(s)} />
          <button className="quiet" aria-label={t("turnRight", num(step))} title={t("turnRight", num(step))} onClick={() => void actions.move([0, 0], -step)}><Icon name="redo" size={16} /></button>
        </span>
      </Row>
    </Section>
  );
}

/** Seçili plaka: yayımla, kesildi, geri al. */
function SheetBox({ sheet, index }: { sheet: Sheet; index: number }) {
  const { view } = useApp();
  const v = view!, r = sheet.released, p = sheet.plate;
  return (
    <Section title={r ? r.number : `${t("sheet")} ${index + 1}`} side={<button className="quiet" title={t("close")} aria-label={t("close")} onClick={() => set({ sheet: null })}><Icon name="x" size={15} /></button>}>
      <p className="facts">
        {[p.code, p.name, `${len(p.width)} × ${len(p.height)} ${unitName()}`, count(sheet.placements.length, "copies"), `${percent(filled(sheet, shapes))} ${t("full")}`].filter(Boolean).join(" · ")}
      </p>
      {r ? (
        <>
          <p className="facts">{t(r.cut ? "cutSince" : "releasedSince", date(r.date))}</p>
          <SentTo program={r.program} />
          <div className="buttons">
            {!r.cut && <button className="main" onClick={() => set({ dialog: { cut: r.id } })}><Icon name="check" size={16} />{t("markCut")}</button>}
            <button onClick={() => void both(r.cut ? "sheet.uncut" : "sheet.unrelease", { id: r.id })}><Icon name="undo" size={16} />{t(r.cut ? "undoCut" : "unrelease")}</button>
            {!web && !r.cut && r.program !== null && <button onClick={() => set({ dialog: "send" })}><Icon name="send" size={16} />{t("sendMachine")}</button>}
          </div>
        </>
      ) : (
        <div className="buttons">
          <button disabled={v.stale || v.running} onClick={() => set({ dialog: "release" })}><Icon name="lock" size={16} />{t("release")}</button>
        </div>
      )}
    </Section>
  );
}

/** Malzeme ve müşteri. */
function JobBox({ simple }: { simple: boolean }) {
  const { view, boot } = useApp();
  // Bant ve hırdavat plakaya yerleşmez.
  const v = view!, list = boot!.settings.materials.filter((m) => m.kind !== "band" && m.kind !== "hardware");
  const known = list.find((m) => m.name.toLocaleLowerCase() === v.material.toLocaleLowerCase());
  return (
    <Section title={t("jobTitle")}>
      <Row label={t("material")}>
        <input
          className="text" list="materials" key={v.material} defaultValue={v.material} aria-label={t("material")}
          onBlur={(e) => {
            const material = e.target.value.trim();
            if (material === v.material) return;
            const m = list.find((x) => x.name.toLocaleLowerCase() === material.toLocaleLowerCase());
            void act("project.set", { material: m?.name ?? material, ...(m && { density: m.density }), ...(m?.thicknesses.length === 1 && { thickness: m.thicknesses[0] }) });
          }}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        <datalist id="materials">{list.map((m) => <option key={m.name} value={m.name} />)}</datalist>
      </Row>
      <Row label={t("thickness")}><NumberField length max={1000} value={v.thickness} label={t("thickness")} onChange={(thickness) => thickness !== null && void act("project.set", { thickness })} /></Row>
      {!!known && known.thicknesses.length > 1 && !known.thicknesses.includes(v.thickness) && (
        <p className="chips" aria-label={t("thicknesses")}>{known.thicknesses.map((x) => <button key={x} onClick={() => void act("project.set", { thickness: x })}>{len(x)}</button>)}</p>
      )}
      {!simple && <Row label={t("densityLabel")}><NumberField max={30} digits={3} value={v.density} suffix="g/cm³" label={t("densityLabel")} onChange={(density) => density !== null && void act("project.set", { density })} /></Row>}
      {!simple && <Row label={t("customer")}><CustomerPicker value={v.customer} onChange={(customer) => void act("project.set", { customer })} /></Row>}
    </Section>
  );
}

export function RuleEditor({ rule, onChange, simple, method }: { rule: Rule; onChange: (r: Rule) => void; simple?: boolean; method: Method }) {
  // Testere ve çubukta parça yalnız dik açılarda durur; kumaşta açı kumaşın yönüyle anılır.
  const square = method === "saw" || method === "bar", kind = square && rule.rotation.kind === "free" ? "quarter" : rule.rotation.kind;
  const names = method === "roll" ? ({ fixed: "oneWay", grain: "twoWay", quarter: "fourWay", free: "free", list: "list" } as const) : ({ free: "free", quarter: "quarter", grain: "grain", fixed: "fixed", list: "list" } as const);
  const kinds = (method === "roll" ? ["fixed", "grain", "quarter", "free", "list"] : square ? ["quarter", "grain", "fixed"] : ["free", "quarter", "grain", "fixed", "list"]) as Rotation["kind"][];
  const pick = (k: Rotation["kind"]) => onChange({ ...rule, rotation: k === "list" ? { kind: k, degrees: [0, 45, 90] } : { kind: k } });
  return (
    <>
      <Setting hint="rotation" label={t("rotation")}>
        <select value={kind} onChange={(e) => pick(e.target.value as Rotation["kind"])} aria-label={t("rotation")}>
          {kinds.filter((k) => !simple || k !== "list" || kind === "list").map((k) => <option key={k} value={k}>{t(names[k])}</option>)}
        </select>
      </Setting>
      {rule.rotation.kind === "list" && (
        <Row label="°">
          <TextField value={rule.rotation.degrees.join("; ")} label={t("list")} onChange={(s) => {
            const degrees = s.split(/[;\s]+/).filter(Boolean).map((x) => Number(x.replace(",", ".")));
            if (degrees.length && degrees.every(Number.isFinite)) onChange({ ...rule, rotation: { kind: "list", degrees } });
          }} />
        </Row>
      )}
      {(!simple || rule.mirror) && <Setting hint="mirror" label={t("mirror")}><Switch on={rule.mirror} label={t("mirror")} onChange={(mirror) => onChange({ ...rule, mirror })} /></Setting>}
    </>
  );
}

/** Rulolarda harcanan toplam boy. */
function reach(r: Outcome) {
  const all = r.layout.sheets.reduce((s, x) => s + (r.plates.find((p) => String(p.id) === x.stock_id)?.width ?? 0), 0);
  return all - (r.metrics.rest?.[2] ?? 0);
}

/** Başlat/durdur, ilerleme ve başlayamama nedeni aynı yerde. */
function Run() {
  const { view, search, review } = useApp();
  const v = view!, r = v.result;
  const running = v.running || search?.running;
  const history = search?.history ?? [];
  const name = (id: number) => v.parts.find((p) => p.id === id)?.name ?? "?";
  const missing = r && !v.stale ? r.metrics.requested_parts - r.metrics.placed_parts : 0;
  const waiting = v.parts.filter((p) => p.most || p.quantity > p.released);
  const all = v.blocked.length > 0 && v.blocked.length === waiting.length;
  const advice = running && search?.advice;
  const made = (r?.nest ?? v.nest).method;
  const add = !!r && !running && (v.stale || missing > 0) && !review.length;
  return (
    <section className="run">
      {running ? (
        <button className="main stop" onClick={() => void actions.stop()}><Icon name="stop" />{t("stop")}</button>
      ) : (
        <button className="main" disabled={!waiting.length || !v.plates.length || all || !!review.length} onClick={() => void actions.nest()}>{t(r && !v.stale ? "nestMore" : "nest")}</button>
      )}
      {add && <button onClick={() => void actions.nest("all")} title={t("addMissingText")}>{t("addMissing")}</button>}
      {running && search && (
        <div className="progress" role="status">
          <progress value={Math.min(search.seconds, search.limit)} max={search.limit || 1} aria-label={t("searching")} />
          <small>{t("searching")} {num(search.seconds, 0)} / {num(search.limit, 0)} {t("secondsUnit")}</small>
          {advice && <small className="good">{advice.gain === null ? t("canStopFirst", num(advice.idle, 0)) : t("canStop", num(advice.idle, 0), percent(advice.gain))}</small>}
        </div>
      )}
      {v.blocked.slice(0, 3).map((b) => (
        <p key={b.part} className="problem">
          <Icon name="warn" size={16} />
          <span>
            {t("blockedOne", name(b.part), len(b.need[0]), `${len(b.need[1])} ${unitName()}`)} {b.turned && t("blockedTurn")}
            {b.turned && <button className="link" onClick={() => void actions.plates(v.plates.map((p) => (p.stock === null ? { ...p, width: p.height, height: p.width } : p)))}>{t("turnPlate")}</button>}
          </span>
        </p>
      ))}
      {v.blocked.length > 3 && <p className="problem"><Icon name="warn" size={16} />{t("blockedMany", v.blocked.length)}</p>}
      {!waiting.length && v.released.length > 0 && <p className="note">{t("allReleased")}</p>}
      {r && (
        <div className={`result${v.stale ? " stale" : ""}`}>
          {v.stale && <p className="problem"><Icon name="warn" size={16} />{t("stale")}</p>}
          <strong>{percent(r.metrics.utilization)}</strong>
          <span>{t("utilization")}</span>
          <dl>
            <dt>{t(made === "bar" ? "bars" : made === "roll" ? "onRoll" : "sheet")}</dt><dd>{r.metrics.sheets_used}</dd>
            {!!v.programs && v.programs.length < r.metrics.sheets_used && <><dt>{t("programCount")}</dt><dd>{v.programs.length}</dd></>}
            <dt>{t("placed")}</dt><dd className={missing > 0 ? "bad" : ""}>{r.metrics.placed_parts} / {r.metrics.requested_parts}</dd>
            <dt>{t(made === "roll" || made === "bar" ? "usedLength" : "used")}</dt><dd>{made === "roll" ? `${len(reach(r), 0)} ${unitName()}` : spent(v, r.metrics.material_area)}</dd>
          </dl>
          {r.proof?.proven && !v.stale && <p className="proven"><Icon name="check" size={15} />{t("proven")}</p>}
          {/* Az program için biraz fazla malzeme seçildiyse grafik kötüleşme gibi görünür. */}
          {history.length > 1 && history.at(-1)![2] <= history[0]![2] && <Spark history={history} end={search!.seconds} text={(mm2) => spent(v, mm2)} />}
          {!running && !v.stale && (
            <div className="buttons">
              <button onClick={() => set({ dialog: "release" })}><Icon name="lock" size={16} />{t("release")}</button>
              <button onClick={() => set({ dialog: "scenarios" })}><Icon name="compare" size={16} />{t("compare")}</button>
              <button onClick={() => set({ dialog: "cost" })}><Icon name="coin" size={16} />{t("costTitle")}</button>
            </div>
          )}
        </div>
      )}
    </section>
  );
}

/** İyileşme grafiği: kullanılan malzeme zamanla düşer. */
function Spark({ history, end, text }: { history: [number, number, number][]; end: number; text: (mm2: number) => string }) {
  const W = 240, H = 36;
  // Eksen en az %5'lik bir aralığı gösterir; göze görünmeyen iyileşme uçurum gibi durmasın.
  const hi = Math.max(...history.map((h) => h[2])), lo = Math.min(hi * 0.95, ...history.map((h) => h[2]));
  const x = (s: number) => (s / Math.max(end, 0.1)) * W, y = (m: number) => 3 + ((hi - m) / (hi - lo || 1)) * (H - 6);
  let d = `M${x(history[0]![0])} ${y(history[0]![2])}`;
  for (const [s, , m] of history.slice(1)) d += `H${x(s).toFixed(1)}V${y(m).toFixed(1)}`;
  return (
    <figure className="spark">
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden><path d={`${d}H${W}`} vectorEffect="non-scaling-stroke" /></svg>
      <figcaption>{t("used")}: {text(history[0]![2])} → {text(history.at(-1)![2])}</figcaption>
    </figure>
  );
}
