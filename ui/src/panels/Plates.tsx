import { useState } from "react";
import { Setting } from "../hints";
import { len, parse, t, type Text, unitName } from "../i18n";
import { actions, set, useApp } from "../store";
import { NEW_PLATE, type Plate, type Weave } from "../types";
import { Icon, NumberField, Row, TextField } from "../ui";
import { readSizes, SIDES } from "./Finish";
import { Section } from "./Section";

export function Plates({ plates, simple }: { plates: Plate[]; simple: boolean }) {
  const { view, boot } = useApp();
  const v = view!, method = v.nest.method;
  const [open, setOpen] = useState<number | null>(null);
  const change = (i: number, p: Partial<Plate>) => void actions.plates((now) => now.map((x, j) => (j === i ? { ...x, ...p } : x)));
  const last = plates.at(-1) ?? NEW_PLATE;
  const add = (sizes: [number, number][]) => void actions.plates([...plates, ...sizes.map(([width, height]) => ({ ...NEW_PLATE, width, height, margins: last.margins }))]);
  const known = boot!.settings.materials.find((m) => m.name.toLocaleLowerCase() === v.material.toLocaleLowerCase());
  const offers = (known?.sizes ?? []).filter((s) => !plates.some((p) => p.width === s[0] && p.height === s[1]));
  const [wide, high] = ({ bar: ["barLength", "barHeight"], roll: ["rollLength", "rollWidth"] } as Record<string, [Text, Text]>)[method] ?? ["width", "height"];
  return (
    <Section title={t(method === "bar" ? "bars" : "sheets")} side={
      <span>
        <button className="quiet" title={t("fromStock")} onClick={() => set({ dialog: "stock" })}>{t("fromStock")}</button>
        <button className="quiet" title={t("addPlate")} aria-label={t("addPlate")} onClick={() => add([[last.width, last.height]])}><Icon name="plus" size={16} /></button>
      </span>
    }>
      {!!plates.length && <p className="legend"><span>{t(wide)} ({unitName()})</span><span>{t(high)}</span><span>{t("stock")}</span></p>}
      {!plates.length && <p className="note">{t("noPlates")}</p>}
      {plates.map((p, i) => (
        <div key={p.id}>
          <div className="plate">
            {p.stock === null ? (
              <>
                <NumberField length suffix="" min={1} max={100000} value={p.width} label={t(wide)} onChange={(width) => width !== null && change(i, { width })} />
                <button className="quiet" title={t("turnPlate")} aria-label={t("turnPlate")} onClick={() => change(i, { width: p.height, height: p.width })}>×</button>
                <NumberField length suffix="" min={1} max={100000} value={p.height} label={t(high)} onChange={(height) => height !== null && change(i, { height })} />
              </>
            ) : (
              <span className="from-stock"><b>{len(p.width)} × {len(p.height)}</b><small title={[p.code, p.remnant ? t("remnant") : p.name, p.heat].filter(Boolean).join(" · ")}>{[p.code, p.remnant ? t("remnant") : p.name, p.heat].filter(Boolean).join(" · ")}</small></span>
            )}
            <NumberField integer empty={p.stock === null} max={9999} value={p.count} label={t("stock")} placeholder="∞" onChange={(count) => change(i, { count })} />
            <button className="quiet" title={t("remove")} aria-label={t("remove")} disabled={plates.length < 2} onClick={() => void actions.plates(plates.filter((_, j) => j !== i))}><Icon name="x" size={14} /></button>
          </div>
          {(!simple || !!p.zones?.length || !!p.weave) && <button className="link more" aria-expanded={open === p.id} onClick={() => setOpen(open === p.id ? null : p.id)}>{t("plateMore")}{(p.defects.length > 0 || p.margins.some(Boolean) || !!p.zones?.length || !!p.weave) && " ●"}</button>}
          {open === p.id && <PlateDetail plate={p} change={(x) => change(i, x)} />}
        </div>
      ))}
      <QuickSizes add={add} section={method === "bar" ? last.height : undefined} />
      {!!offers.length && (
        <p className="chips" aria-label={t("standardSizes")} title={t("standardSizes")}>
          {offers.map((s) => <button key={s.join()} onClick={() => add([s])}>{method === "bar" ? len(s[0]) : `${len(s[0])} × ${len(s[1])}`}</button>)}
        </p>
      )}
    </Section>
  );
}

/** Tek satırda birden çok ölçü. */
function QuickSizes({ add, section }: { add: (s: [number, number][]) => void; section?: number }) {
  const [text, setText] = useState("");
  const sizes = readSizes(text, (s) => parse(s), section), bad = !!text.trim() && !sizes?.length;
  const go = () => sizes?.length && (add(sizes), setText(""));
  return (
    <form className="quick" onSubmit={(e) => (e.preventDefault(), go())}>
      <input className={`text${bad ? " bad" : ""}`} value={text} placeholder={t(section ? "lengthsHint" : "sizesHint")} aria-label={t("quickSizes")} title={t("quickSizesText")} aria-invalid={bad} onChange={(e) => setText(e.target.value)} />
      <button disabled={!sizes?.length}>{t("quickSizes")}</button>
    </form>
  );
}

type Ring = [number, number][];
const boxOf = (d: Ring) => {
  const x = d.map((q) => q[0]), y = d.map((q) => q[1]);
  return [Math.min(...x), Math.min(...y), Math.max(...x) - Math.min(...x), Math.max(...y) - Math.min(...y)] as const;
};
const rect = (x: number, y: number, w: number, h: number): Ring => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];

/** Bölgenin yeri ve ölçüsü; dikdörtgen olmayan bölge biçimini korur. */
function RingRow({ ring, label, change, remove }: { ring: Ring; label: string; change: (r: Ring) => void; remove: () => void }) {
  const b = boxOf(ring);
  const put = (j: number, v: number | null) => {
    if (v === null) return;
    const n = b.map((x, k) => (k === j ? v : x)) as [number, number, number, number];
    change(ring.map(([x, y]) => [n[0] + ((x - b[0]) * n[2]) / (b[2] || 1), n[1] + ((y - b[1]) * n[3]) / (b[3] || 1)]));
  };
  return (
    <div className="four">
      {(["x", "y", t("width"), t("height")] as const).map((k, j) => <label key={k}>{k}<NumberField length suffix="" min={j > 1 ? 0.1 : 0} max={100000} value={b[j]!} label={`${label}, ${k}`} onChange={(v) => put(j, v)} /></label>)}
      <button className="quiet" title={t("remove")} aria-label={t("remove")} onClick={remove}><Icon name="x" size={14} /></button>
    </div>
  );
}

function PlateDetail({ plate: p, change }: { plate: Plate; change: (p: Partial<Plate>) => void }) {
  const { boot, view } = useApp();
  const zones = p.zones ?? [], cloth = view!.nest.method === "roll" || !!p.weave;
  const fresh = (): Ring => rect(p.width * 0.4, p.height * 0.4, Math.min(300, p.width / 5), Math.min(300, p.height / 5));
  return (
    <div className="plate-more">
      {p.stock === null && <Row label={t("name")}><TextField keep value={p.name} label={t("name")} onChange={(name) => change({ name })} /></Row>}
      <Row label={t("costEach")}><NumberField empty max={1e9} digits={2} value={p.cost} suffix={boot!.settings.currency} label={t("costEach")} onChange={(cost) => change({ cost })} /></Row>
      <Setting hint="margins" label={t("clamps")}><span /></Setting>
      <div className="four">
        {SIDES.map((k, i) => (
          <label key={k}>{t(k)}<NumberField length suffix="" max={5000} value={p.margins[i]!} label={`${t("clamps")}, ${t(k)}`} onChange={(v) => v !== null && change({ margins: p.margins.map((m, j) => (j === i ? v : m)) as Plate["margins"] })} /></label>
        ))}
      </div>
      <h4>{t("defects")}<button className="quiet" title={t("addDefect")} aria-label={t("addDefect")} onClick={() => change({ defects: [...p.defects, fresh()] })}><Icon name="plus" size={14} /></button></h4>
      {p.defects.map((d, i) => <RingRow key={i} ring={d} label={`${t("defects")} ${i + 1}`} change={(r) => change({ defects: p.defects.map((x, k) => (k === i ? r : x)) })} remove={() => change({ defects: p.defects.filter((_, j) => j !== i) })} />)}
      <h4>{t("zones")}<button className="quiet" title={t("addZone")} aria-label={t("addZone")} onClick={() => change({ zones: [...zones, { grade: 2, shape: fresh() }] })}><Icon name="plus" size={14} /></button></h4>
      {zones.map((z, i) => (
        <div key={i} className="zone">
          <Row label={t("zoneGrade")}><select value={z.grade} aria-label={`${t("zones")} ${i + 1}, ${t("zoneGrade")}`} onChange={(e) => change({ zones: zones.map((x, k) => (k === i ? { ...x, grade: +e.target.value } : x)) })}>{[2, 3, 4, 5].map((g) => <option key={g}>{g}</option>)}</select></Row>
          <RingRow ring={z.shape} label={`${t("zones")} ${i + 1}`} change={(shape) => change({ zones: zones.map((x, k) => (k === i ? { ...x, shape } : x)) })} remove={() => change({ zones: zones.filter((_, j) => j !== i) })} />
        </div>
      ))}
      {cloth && <WeaveRows weave={p.weave ?? null} change={(weave) => change({ weave })} />}
    </div>
  );
}

function WeaveRows({ weave, change }: { weave: Weave | null; change: (w: Weave | null) => void }) {
  const kind = !weave ? "none" : weave.step[0] && weave.step[1] ? "check" : weave.step[1] ? "along" : "across";
  const pick = (k: string) => change(k === "none" ? null : { step: [k === "along" ? 0 : (weave?.step[0] || 100), k === "across" ? 0 : (weave?.step[1] || 100)], offset: weave?.offset ?? [0, 0] });
  const row = (field: "step" | "offset", label: Text) => (
    <Row label={t(label)}>
      <span className="pair">
        {([0, 1] as const).filter((i) => weave!.step[i] > 0).map((i) => (
          <NumberField key={i} length suffix={i ? "y" : "x"} min={field === "step" ? 1 : 0} max={5000} value={weave![field][i]} label={`${t(label)} ${i ? "y" : "x"}`} onChange={(v) => v !== null && change({ ...weave!, [field]: i ? [weave![field][0], v] : [v, weave![field][1]] })} />
        ))}
      </span>
    </Row>
  );
  return (
    <>
      <Setting hint="weave" label={t("weave")}>
        <select value={kind} aria-label={t("weave")} onChange={(e) => pick(e.target.value)}>
          <option value="none">{t("weaveNone")}</option><option value="along">{t("weaveAlong")}</option><option value="across">{t("weaveAcross")}</option><option value="check">{t("weaveCheck")}</option>
        </select>
      </Setting>
      {weave && row("step", "weaveStep")}
      {weave && row("offset", "weaveFirst")}
    </>
  );
}
