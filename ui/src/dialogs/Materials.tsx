import { useState } from "react";
import { len, money, parse, t, type Text, unitName } from "../i18n";
import { readSizes, writeSizes } from "../panels/Finish";
import { actions, useApp } from "../store";
import type { Kind, Material, Per, Price } from "../types";
import { Check, Icon, NumberField, Row, TextField } from "../ui";

const KINDS: Kind[] = ["sheet", "solid", "profile", "band", "veneer", "hardware", "fabric", "leather"];
/** Her türde anlamlı fiyat birimleri; ilki varsayılandır. */
const PER: Record<Kind, Per[]> = {
  sheet: ["kg", "m2", "piece", "lb", "ft2"], solid: ["m3", "m2", "ft3"], profile: ["m", "kg", "piece", "ft", "lb"], band: ["m", "ft"],
  veneer: ["m2", "ft2"], hardware: ["piece"], fabric: ["m", "m2", "kg", "ft"], leather: ["dm2", "m2", "ft2"],
};
const per = (p: Per) => t(`p_${p}` as Text);

/** `0,8; 1; 1,5` */
const readList = (s: string) => {
  const list = s.split(/[;\n]/).map((x) => x.trim()).filter(Boolean).map((x) => parse(x));
  return list.every((x) => x !== null && x > 0) ? (list as number[]) : null;
};

export function MaterialsPage() {
  const { boot, view } = useApp();
  const s = boot!.settings, list = s.materials;
  const [find, setFind] = useState("");
  const [at, setAt] = useState(() => Math.max(0, list.findIndex((m) => m.name === view?.material)));
  const save = (materials: Material[]) => void actions.settings({ ...s, materials });
  const m = list[at], change = (x: Partial<Material>) => save(list.map((y, i) => (i === at ? { ...y, ...x } : y)));
  const shown = list.map((x, i) => [x, i] as const).filter(([x]) => x.name.toLocaleLowerCase().includes(find.toLocaleLowerCase()));
  const add = () => {
    save([...list, { name: `${t("material")} ${list.length + 1}`, kind: "sheet", density: 7.85, grain: false, thicknesses: [], sizes: [], prices: [], scrap: 0, spare: [0, 0, 0] }]);
    setAt(list.length);
    setFind("");
  };
  return (
    <div className="split-list">
      <div>
        <input className="text" type="search" value={find} placeholder={t("findMaterial")} aria-label={t("findMaterial")} onChange={(e) => setFind(e.target.value)} />
        <ul role="listbox" aria-label={t("materialsTitle")}>
          {shown.map(([x, i]) => (
            <li key={i} role="option" aria-selected={i === at}>
              <button onClick={() => setAt(i)}>{x.name}<small>{x.prices.length ? x.prices.slice(0, 2).map((p) => `${money(p.value, s.currency)}/${per(p.per)}`).join(", ") : t("noPrice")}</small></button>
            </li>
          ))}
        </ul>
        <button onClick={add}><Icon name="plus" size={15} />{t("addMaterial")}</button>
      </div>
      {m && (
        <div key={at}>
          <Row label={t("name")}><TextField value={m.name} label={t("name")} onChange={(name) => change({ name })} /></Row>
          <Row label={t("matKind")}>
            <select value={m.kind} aria-label={t("matKind")} onChange={(e) => change({ kind: e.target.value as Kind })}>{KINDS.map((k) => <option key={k} value={k}>{t(`k_${k}`)}</option>)}</select>
          </Row>
          {!["hardware", "band", "leather"].includes(m.kind) && (
            <>
              <Row label={t("densityLabel")}><NumberField max={30} digits={3} suffix="g/cm³" value={m.density} label={t("densityLabel")} onChange={(density) => density !== null && change({ density })} /></Row>
              <Check on={m.grain} onChange={(grain) => change({ grain })} label={t("hasGrain")} hint={t("hasGrainText")} />
            </>
          )}
          {!["hardware", "profile", "leather"].includes(m.kind) && (
            <Row label={`${t("thicknesses")} (${unitName()})`}><TextField keep value={m.thicknesses.map((x) => len(x, 4)).join("; ")} label={t("thicknesses")} onChange={(x) => { const v = readList(x); if (v) change({ thicknesses: v }); }} /></Row>
          )}
          {!["hardware", "leather"].includes(m.kind) && (
            <Row label={`${t("sizes")} (${unitName()})`}><TextField keep value={writeSizes(m.sizes)} placeholder={t("sizesHint")} label={t("sizes")} onChange={(x) => { const v = readSizes(x, (y) => parse(y)); if (v) change({ sizes: v }); }} /></Row>
          )}
          <h4>{t("prices")}<button className="quiet" title={t("addPrice")} aria-label={t("addPrice")} onClick={() => change({ prices: [...m.prices, { value: 0, per: PER[m.kind][0]!, thickness: null, size: null }] })}><Icon name="plus" size={14} /></button></h4>
          {m.prices.length > 1 && <p className="note">{t("pricesText")}</p>}
          {!m.prices.length && <p className="note">{t("noPrice")}</p>}
          {m.prices.map((p, i) => (
            <PriceRow key={i} price={p} material={m} currency={s.currency} change={(x) => change({ prices: m.prices.map((y, j) => (j === i ? { ...y, ...x } : y)) })} remove={() => change({ prices: m.prices.filter((_, j) => j !== i) })} />
          ))}
          {["sheet", "profile"].includes(m.kind) && <Row label={t("scrapPrice")}><NumberField max={1e6} digits={2} suffix={`${s.currency}/kg`} value={m.scrap} label={t("scrapPrice")} onChange={(scrap) => scrap !== null && change({ scrap })} /></Row>}
          {m.kind === "solid" && (
            <>
              <Row label={t("spare")}><span className="pair">{([0, 1, 2] as const).map((i) => <NumberField key={i} length suffix="" max={1000} value={m.spare[i]} label={`${t("spare")} ${i + 1}`} onChange={(v) => v !== null && change({ spare: m.spare.map((x, j) => (j === i ? v : x)) as Material["spare"] })} />)}</span></Row>
              <p className="note">{t("spareText")}</p>
            </>
          )}
          <button className="link" onClick={() => (save(list.filter((_, i) => i !== at)), setAt(Math.max(0, at - 1)))}>{t("remove")}</button>
        </div>
      )}
    </div>
  );
}

function PriceRow({ price: p, material: m, currency, change, remove }: { price: Price; material: Material; currency: string; change: (p: Partial<Price>) => void; remove: () => void }) {
  const units = PER[m.kind].includes(p.per) ? PER[m.kind] : [p.per, ...PER[m.kind]];
  return (
    <div className="price">
      <NumberField max={1e9} digits={4} suffix={currency} value={p.value} label={t("price")} onChange={(value) => value !== null && change({ value })} />
      <select value={p.per} aria-label={t("unit")} onChange={(e) => change({ per: e.target.value as Per })}>{units.map((u) => <option key={u} value={u}>/ {per(u)}</option>)}</select>
      {m.thicknesses.length > 0 && (
        <select value={p.thickness ?? ""} aria-label={t("thickness")} title={t("thickness")} onChange={(e) => change({ thickness: e.target.value ? +e.target.value : null })}>
          <option value="">{t("thickness")}: {t("anyValue")}</option>
          {m.thicknesses.map((x) => <option key={x} value={x}>{len(x, 4)} {unitName()}</option>)}
        </select>
      )}
      {m.sizes.length > 0 && (
        <select value={p.size?.join("x") ?? ""} aria-label={t("size")} title={t("size")} onChange={(e) => change({ size: e.target.value ? (e.target.value.split("x").map(Number) as [number, number]) : null })}>
          <option value="">{t("size")}: {t("anyValue")}</option>
          {m.sizes.map((x) => <option key={x.join("x")} value={x.join("x")}>{len(x[0])} × {len(x[1])}</option>)}
        </select>
      )}
      <button className="quiet" title={t("remove")} aria-label={t("remove")} onClick={remove}><Icon name="x" size={14} /></button>
    </div>
  );
}
