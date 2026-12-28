import { useMemo, useState } from "react";
import { area, date, len, money, num, percent, size, type Text, t, unitName } from "../i18n";
import { both, change, free, go, type Program, refresh, type Stock, useShop } from "../shop";
import { web } from "../api";
import { SentTo } from "../dialogs/Send";
import { openErp, useErp } from "../erp";
import { useLinks } from "../links";
import { saveTable } from "../output";
import { act, set, useApp } from "../store";
import { Check, Choice, Close, Icon, Modal, NumberField } from "../ui";
import { stateText } from "./Machines";

type Tab = "sheets" | "programs" | "summary";
const EMPTY: Stock = {
  id: 0, code: "", name: "", remnant: false, material: "", grade: "", thickness: 0, width: 3000, height: 1500, count: 1, cost: null, unit: "", location: "", shelf: "", heat: "", supplier: "",
  on_order: 0, note: "", outline: [], defects: [], parent: "", program: null, created: "", reserved: 0,
};

/** Plakanın küçük resmi: gerçek dış hat ve kusurlar. */
export function StockShape({ s }: { s: Stock }) {
  const m = Math.max(s.width, s.height), ring = (r: [number, number][]) => `M${r.map(([x, y]) => `${x} ${s.height - y}`).join("L")}Z`;
  return (
    <svg className="thumb plate-shape" viewBox={`${(s.width - m) / 2} ${(s.height - m) / 2} ${m} ${m}`} aria-hidden>
      {s.outline.length ? <path d={ring(s.outline)} /> : <rect width={s.width} height={s.height} />}
      {s.defects.map((d, i) => <path key={i} className="hole" d={ring(d)} />)}
    </svg>
  );
}

const matches = (s: Stock, q: string) => !q || [s.code, s.name, s.material, s.grade, s.location, s.shelf, s.heat, s.supplier, s.parent].some((x) => x.toLocaleLowerCase().includes(q));

export function StockPage() {
  const [tab, setTab] = useState<Tab>("sheets");
  return (
    <div className="page">
      <header>
        <h1>{t("pageStock")}</h1>
        <Choice value={tab} label={t("pageStock")} options={[["sheets", t("sheets")], ["programs", t("programs")], ["summary", t("summary")]]} onChange={setTab} />
        {tab === "sheets" && <Sheets.Tools />}
      </header>
      {tab === "sheets" ? <Sheets /> : tab === "programs" ? <Programs /> : <SummaryView />}
    </div>
  );
}

// Süzgeç durumu başlık ile tablo arasında ortaktır; sayfa kapanınca da korunur.
let filter = { find: "", kind: "all" as "all" | "sheet" | "remnant", empty: false };

function Sheets() {
  const { stocks, ready } = useShop();
  const { owners } = useErp();
  const { page } = useApp();
  void page;
  const [open, setOpen] = useState<number | null>(null);
  const [chosen, setChosen] = useState<number[]>([]);
  const rows = useMemo(() => {
    const q = filter.find.toLocaleLowerCase();
    return stocks.filter((s) => (filter.kind === "all" || (filter.kind === "remnant") === s.remnant) && (filter.empty || s.count > 0 || s.on_order > 0) && matches(s, q));
    // Süzgeç modül düzeyinde; başlık değiştirince sayfa yeniden çizilir.
  }, [stocks, filter.find, filter.kind, filter.empty]);
  const own = stocks.find((s) => s.id === open);
  const use = async () => {
    if (await act("plates.stock", { ids: chosen, replace: true })) go("job");
  };
  if (ready && !stocks.length) return <div className="none"><h2>{t("noStock")}</h2><p>{t("noStockText")}</p></div>;
  return (
    <div className="split">
      <div className="scroll">
        {!!chosen.length && <p className="bulk"><button className="main" onClick={() => void use()}>{t("useInJob", chosen.length)}</button></p>}
        <table className="grid">
          <thead><tr><th /><th>{t("code")}</th><th>{t("sheet")}</th><th>{t("material")}</th><th className="n">{t("thicknessShort")}</th><th className="n">{t("size")} ({unitName()})</th><th className="n">{t("count")}</th><th className="n minor">{t("reserved")}</th><th className="minor">{t("place")}</th><th className="minor">{t("heat")}</th></tr></thead>
          <tbody>
            {rows.map((s) => (
              <tr key={s.id} className={`${s.id === open ? "on" : ""}${s.count ? "" : " off"}`} onClick={(e) => !(e.target as HTMLElement).closest("input") && setOpen(s.id)}>
                <td><input type="checkbox" disabled={!free(s)} checked={chosen.includes(s.id)} aria-label={t("choose1", s.code)} onChange={(e) => setChosen(e.target.checked ? [...chosen, s.id] : chosen.filter((x) => x !== s.id))} /></td>
                <td><button className="link" onClick={() => setOpen(s.id)}>{s.code}</button>{owners.stock[s.id] && <span className="state from" title={t("fromErp", owners.stock[s.id]!.name)}>ERP</span>}</td>
                <td className="long" title={s.name}><div className="with"><StockShape s={s} /><span>{s.name}{s.remnant && <small>{s.parent ? t("remnantOf", s.parent) : t("remnant")}</small>}</span></div></td>
                <td>{[s.material, s.grade].filter(Boolean).join(" ")}</td>
                <td className="n">{s.thickness ? len(s.thickness) : ""}</td><td className="n">{size([s.width, s.height])}</td>
                <td className="n">{s.count}{s.on_order > 0 && <small> +{s.on_order}</small>}</td><td className="n minor">{s.reserved || ""}</td>
                <td className="minor">{[s.location, s.shelf].filter(Boolean).join(" / ")}</td><td className="minor">{s.heat}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {own && <StockForm key={own.id} stock={own} close={() => setOpen(null)} />}
    </div>
  );
}

Sheets.Tools = function Tools() {
  const [, again] = useState(0);
  const [adding, setAdding] = useState(false);
  const put = (p: Partial<typeof filter>) => {
    filter = { ...filter, ...p };
    again((n) => n + 1);
    // Tablo aynı veriyi yeni süzgeçle çizsin.
    set({});
  };
  return (
    <>
      <label className="search"><Icon name="search" size={16} /><input value={filter.find} placeholder={t("findStock")} aria-label={t("findStock")} onChange={(e) => put({ find: e.target.value })} /></label>
      <Choice value={filter.kind} label={t("kind")} options={[["all", t("all")], ["sheet", t("fullSheets")], ["remnant", t("remnants")]]} onChange={(kind) => put({ kind })} />
      <Check on={filter.empty} onChange={(empty) => put({ empty })} label={t("showEmpty")} />
      <div className="actions">
        <button onClick={() => void saveTable("stock", "xlsx")}><Icon name="out" />Excel</button>
        <button onClick={() => void saveTable("stock", "csv")}>CSV</button>
        <button className="main" onClick={() => setAdding(true)}><Icon name="plus" />{t("newStock")}</button>
      </div>
      {adding && <Modal className="record" label={t("newStock")} close={() => setAdding(false)}><StockForm stock={EMPTY} close={() => setAdding(false)} /></Modal>}
    </>
  );
};

export function StockForm({ stock, close }: { stock: Stock; close: () => void }) {
  const { boot } = useApp();
  const { stocks } = useShop();
  // Bağlantıdan gelen plakanın sayısı, malzemesi ve ölçüsü ERP'nindir.
  const from = useErp().owners.stock[stock.id], fixed = (k: string) => !!from && ["grade", "heat", "count", "thickness", "width", "height"].includes(k);
  const [s, setS] = useState(stock);
  const put = (p: Partial<Stock>) => setS({ ...s, ...p });
  const field = (k: "name" | "grade" | "location" | "shelf" | "heat" | "supplier" | "note" | "unit", label: Text, full = false) => (
    <label className={full ? "full" : ""}>{t(label)}<input className="text" disabled={fixed(k)} value={s[k]} onChange={(e) => put({ [k]: e.target.value })} data-focus={k === "name" || undefined} /></label>
  );
  const number = (k: "width" | "height" | "thickness" | "count" | "on_order" | "cost", label: Text, p: { length?: boolean; integer?: boolean; empty?: boolean; suffix?: string; min?: number; digits?: number }) => (
    <label>{t(label)}<NumberField {...p} disabled={fixed(k)} max={1e9} value={s[k]} label={t(label)} onChange={(v) => (v !== null || p.empty) && put({ [k]: v })} /></label>
  );
  const changed = JSON.stringify(s) !== JSON.stringify(stock);
  const materials = [...new Set([...boot!.settings.materials.map((m) => m.name), ...stocks.map((x) => x.material)])].filter(Boolean);
  const save = async () => {
    if ((await change("shop.stock.set", { stock: s })) !== null) close();
  };
  return (
    <form className="record-side" onSubmit={(e) => (e.preventDefault(), void save())} aria-label={s.code || t("newStock")}>
      <header><h2>{s.code || t("newStock")}</h2>{s.remnant && <small>{s.parent ? t("remnantOf", s.parent) : t("remnant")}</small>}<Close close={close} /></header>
      <div className="scroll">
        {from && <p className="own-note"><button type="button" className="link" onClick={() => openErp("sites", from.erp)}>{t("fromErp", from.name)}</button> · {t("stockErpText", from.name)}</p>}
        <div className="form">
          {field("name", "name", true)}
          <label>{t("material")}<input className="text" list="stock-materials" disabled={!!from} value={s.material} onChange={(e) => put({ material: e.target.value })} /><datalist id="stock-materials">{materials.map((m) => <option key={m} value={m} />)}</datalist></label>
          {field("grade", "grade")}
          {number("thickness", "thickness", { length: true })}
          {number("count", "count", { integer: true, min: s.reserved })}
          {!s.outline.length && number("width", "width", { length: true, min: 1 })}
          {!s.outline.length && number("height", "height", { length: true, min: 1 })}
          {number("cost", "costEach", { empty: true, suffix: boot!.settings.currency, digits: 2 })}
          {field("unit", "stockUnit")}
          {field("location", "location")}{field("shelf", "shelf")}{field("heat", "heat")}{field("supplier", "supplier")}
          {number("on_order", "onOrder", { integer: true })}
          <label>{t("reserved")}<input className="text" disabled value={s.reserved} readOnly /></label>
          {field("note", "note", true)}
        </div>
        {!!s.outline.length && <p className="facts">{t("trueShape")} · {size([s.width, s.height])} {unitName()}</p>}
        {s.created && <p className="facts">{t("created", date(s.created))}</p>}
      </div>
      <footer>
        {!!s.id && !from && <button type="button" className="quiet" onClick={() => void change("shop.stock.remove", { id: s.id }).then((ok) => ok !== null && close())}>{t("remove")}</button>}
        {!!s.id && <button type="button" onClick={() => set({ dialog: { remnants: [s.id] } })}><Icon name="tag" size={16} />{t("label")}</button>}
        <button className="main" disabled={!changed || !(s.name.trim() || s.id)}>{t("save")}</button>
      </footer>
    </form>
  );
}

function Programs() {
  const { programs, stocks, ready } = useShop();
  const { deliveries } = useLinks();
  const [open, setOpen] = useState<number | null>(null);
  const cancel = (p: Program) => void change("shop.program.cancel", { id: p.id });
  const sent = (id: number) => {
    const d = deliveries.find((x) => x.program === id && x.state !== "cancelled");
    return d && <span className={`state ${d.state === "failed" ? "late" : ""}`} title={d.place_name}>{stateText(d)}</span>;
  };
  if (ready && !programs.length) return <div className="none"><h2>{t("noPrograms")}</h2><p>{t("noProgramsText")}</p></div>;
  return (
    <div className="scroll">
      <table className="grid">
        <thead><tr><th>{t("numberLabel")}</th><th>{t("project")}</th><th>{t("sheet")}</th><th className="minor">{t("material")}</th><th className="n">{t("piece")}</th><th className="n">{t("full")}</th><th className="minor">{t("releasedOn")}</th><th>{t("cutOn")}</th><th /></tr></thead>
        <tbody>
          {programs.flatMap((p) => [
            <tr key={p.id} className={open === p.id ? "on" : ""} onClick={(e) => !(e.target as HTMLElement).closest("button:not(.link)") && setOpen(open === p.id ? null : p.id)}>
              <td><button className="link" aria-expanded={open === p.id}>{p.number}</button></td><td className="long" title={p.doc.project}>{p.doc.project}</td>
              <td>{[p.doc.code, size([p.doc.width, p.doc.height])].filter(Boolean).join(" · ")}</td><td className="minor">{[p.doc.material, p.doc.thickness ? `${len(p.doc.thickness)} ${unitName()}` : ""].filter(Boolean).join(" ")}</td>
              <td className="n">{p.doc.parts.reduce((s, x) => s + x.quantity, 0)}</td><td className="n">{percent(p.doc.placed / (p.doc.area || 1))}</td>
              <td className="minor">{date(p.released)}</td><td>{p.cut ? date(p.cut) : <span className="state open">{t("stateReleased")}</span>}{!p.cut && sent(p.id)}</td>
              <td className="does"><div>{!web && p.state === "released" && <button title={t("sendMachine")} onClick={() => set({ dialog: { send: [p.id] } })}><Icon name="send" size={15} />{t("send")}</button>}{p.state === "released" && <button onClick={() => cancel(p)}>{t("cancelProgram")}</button>}</div></td>
            </tr>,
            ...(open === p.id ? [
              <tr key={`${p.id}d`} className="inner"><td /><td colSpan={8}>
                <p className="facts">{[p.doc.material, p.doc.thickness ? `${len(p.doc.thickness)} ${unitName()}` : ""].filter(Boolean).join(" ")} · {t("releasedSince", date(p.released))}</p>
                <SentTo program={p.id} />
                <ul>{p.doc.parts.map((x, i) => <li key={i}>{x.name} × {x.quantity} <small>{[x.code, x.order, x.customer].filter(Boolean).join(" · ")}</small></li>)}</ul>
                {!!p.doc.remnants.length && <p>{t("remnants")}: {p.doc.remnants.map((id) => stocks.find((s) => s.id === id)?.code ?? "?").join(", ")}</p>}
              </td></tr>,
            ] : []),
          ])}
        </tbody>
      </table>
    </div>
  );
}

const Save = ({ what }: { what: "summary" | "waste" }) => <><button onClick={() => void saveTable(what, "xlsx")}>Excel</button><button onClick={() => void saveTable(what, "csv")}>CSV</button></>;

function SummaryView() {
  const { summary } = useShop();
  const { boot } = useApp();
  const cur = boot!.settings.currency;
  if (!summary) return null;
  const waste = summary.waste.reduce((s, w) => ({ area: s.area + w.area, placed: s.placed + w.placed, remnant: s.remnant + w.remnant, kg: s.kg + w.scrap_kg }), { area: 0, placed: 0, remnant: 0, kg: 0 });
  return (
    <div className="scroll summary-page">
      <h2>{t("materialSummary")}<Save what="summary" /></h2>
      <table className="grid">
        <thead><tr><th>{t("material")}</th><th className="n">{t("thicknessShort")}</th><th className="n">{t("fullSheets")}</th><th className="n">{t("reserved")}</th><th className="n">{t("sheetArea")}</th><th className="n">{t("remnants")}</th><th className="n">{t("remnantArea")}</th><th className="n">{t("value")}</th></tr></thead>
        <tbody>
          {summary.stock.map((s, i) => (
            <tr key={i}><td>{[s.material, s.grade].filter(Boolean).join(" ") || t("noMaterial")}</td><td className="n">{s.thickness ? len(s.thickness) : ""}</td><td className="n">{s.sheets}</td><td className="n">{s.reserved || ""}</td><td className="n">{area(s.sheet_area)}</td><td className="n">{s.remnants || ""}</td><td className="n">{s.remnants ? area(s.remnant_area) : ""}</td><td className="n">{s.value ? money(s.value, cur) : ""}</td></tr>
          ))}
        </tbody>
      </table>
      <h2>{t("wasteTitle")}{!!summary.waste.length && <Save what="waste" />}</h2>
      {!summary.waste.length ? <p className="note">{t("noWaste")}</p> : (
        <>
          <p className="facts">{t("wasteTotal", percent(waste.placed / waste.area), percent(waste.remnant / waste.area), percent(Math.max(0, 1 - (waste.placed + waste.remnant) / waste.area)))}</p>
          <table className="grid">
            <thead><tr><th>{t("month")}</th><th>{t("material")}</th><th className="n">{t("thicknessShort")}</th><th className="n">{t("sheets")}</th><th className="n">{t("used")}</th><th className="n">{t("inParts")}</th><th className="n">{t("toRemnant")}</th><th className="n">{t("scrap")}</th><th className="n">kg</th></tr></thead>
            <tbody>
              {summary.waste.map((w, i) => (
                <tr key={i}><td>{w.month}</td><td>{w.material}</td><td className="n">{w.thickness ? len(w.thickness) : ""}</td><td className="n">{w.sheets}</td><td className="n">{area(w.area)}</td><td className="n">{percent(w.placed / w.area)}</td><td className="n">{percent(w.remnant / w.area)}</td><td className="n">{percent(w.scrap / w.area)}</td><td className="n">{w.scrap_kg ? num(w.scrap_kg, 1) : ""}</td></tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </div>
  );
}

/** İşe stoktan plaka seçer; malzemesi ve kalınlığı uyanlar üstte durur. */
export function StockDialog() {
  const { stocks, ready } = useShop();
  const { view } = useApp();
  const v = view!;
  const [chosen, setChosen] = useState<number[]>(v.plates.flatMap((p) => (p.stock === null ? [] : [p.stock])));
  const [find, setFind] = useState("");
  const [everything, setEverything] = useState(false);
  if (!ready) void refresh();
  const close = () => set({ dialog: null });
  const suits = (s: Stock) => (!v.material || !s.material || s.material.toLocaleLowerCase() === v.material.toLocaleLowerCase()) && (!v.thickness || !s.thickness || Math.abs(s.thickness - v.thickness) < 0.01);
  const list = stocks.filter((s) => (free(s) > 0 || chosen.includes(s.id)) && (everything || suits(s)) && matches(s, find.toLocaleLowerCase()));
  const use = async () => {
    if (await both("plates.stock", { ids: chosen, replace: true })) close();
  };
  return (
    <Modal className="choose" title={t("fromStock")} close={close}>
      <div className="tools"><label className="search"><Icon name="search" size={16} /><input value={find} data-focus placeholder={t("findStock")} aria-label={t("findStock")} onChange={(e) => setFind(e.target.value)} /></label><Check on={everything} onChange={setEverything} label={t("otherMaterials")} /></div>
      <ul className="options-list">
        {list.map((s) => (
          <li key={s.id}>
            <label>
              <input type="checkbox" checked={chosen.includes(s.id)} onChange={(e) => setChosen(e.target.checked ? [...chosen, s.id] : chosen.filter((x) => x !== s.id))} />
              <StockShape s={s} />
              <span><b>{size([s.width, s.height])} {unitName()}</b><small>{[s.code, s.remnant ? t("remnant") : s.name, s.material, s.thickness ? `${len(s.thickness)} ${unitName()}` : "", s.location].filter(Boolean).join(" · ")}</small></span>
              <span className="n">{t("freeCount", free(s))}</span>
            </label>
          </li>
        ))}
        {!list.length && <li className="note">{t(stocks.length ? "noMatch" : "noStock")}</li>}
      </ul>
      <footer><button className="quiet away" onClick={() => (close(), go("stock"))}>{t("openStock")}</button><button onClick={close}>{t("cancel")}</button><button className="main" disabled={!chosen.length} onClick={() => void use()}>{t("useChosen")}</button></footer>
    </Modal>
  );
}
