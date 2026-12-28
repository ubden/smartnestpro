import { useMemo, useState } from "react";
import { call, failure } from "../api";
import { loadErp, openErp, type Owner, useErp } from "../erp";
import { date, t } from "../i18n";
import { saveTable } from "../output";
import { both, change, customerName, go, left, type Line, type Order, refresh, today, useShop } from "../shop";
import { notify, set, shapes } from "../store";
import { Check, Close, Icon, NumberField, TextField, Thumb } from "../ui";
import { CustomerPicker } from "./Customer";
import { Changes } from "./Erp";

type State = "late" | "open" | "released" | "done" | "closed";
const stateOf = (o: Order): State => {
  if (o.closed) return "closed";
  if (o.lines.length && o.lines.every((l) => l.cut >= l.quantity)) return "done";
  if (o.due && o.due < today()) return "late";
  return o.lines.length && o.lines.every((l) => !left(l)) ? "released" : "open";
};
const STATE = { late: "stLate", open: "stOpen", released: "stReleased", done: "stDone", closed: "stClosed" } as const;

/** Seçilen siparişlerin kalanını işe alır. */
export async function nestOrders(ids: number[]) {
  const r = await both<{ added: number; missing: string[]; other: string[] }>("order.nest", { orders: ids });
  if (!r) return;
  const detail = [r.missing.length ? t("orderMissing", r.missing.join(", ")) : "", r.other.length ? t("orderOther", r.other.join(", ")) : ""].filter(Boolean).join("\n");
  notify({ message: r.added ? t("orderAdded", r.added) : t("orderNothing"), detail, good: !detail && r.added > 0 });
  if (r.added) set({ page: "job", tab: "parts" });
}

export function OrdersPage() {
  const { orders, customers, ready } = useShop();
  const { owners, changes } = useErp();
  const [open, setOpen] = useState<number | null>(null);
  const [chosen, setChosen] = useState<number[]>([]);
  const [find, setFind] = useState("");
  const [past, setPast] = useState(false);
  const rows = useMemo(() => {
    const q = find.toLocaleLowerCase();
    return orders
      .map((o) => ({ o, state: stateOf(o), customer: customers.find((c) => c.id === o.customer)?.name ?? "" }))
      .filter((r) => (past || (r.state !== "done" && r.state !== "closed")) && (!q || [r.o.number, r.customer, r.o.note, ...r.o.lines.flatMap((l) => [l.name, l.code])].some((s) => s.toLocaleLowerCase().includes(q))))
      .sort((a, b) => (a.o.due || "9999").localeCompare(b.o.due || "9999") || b.o.id - a.o.id);
  }, [orders, customers, find, past]);
  const own = orders.find((o) => o.id === open);
  const add = async () => {
    const id = await change("shop.order.set", { order: { lines: [] } });
    if (id) setOpen(id);
  };
  return (
    <div className="page">
      <header>
        <h1>{t("pageOrders")}</h1>
        <label className="search"><Icon name="search" size={16} /><input value={find} placeholder={t("findOrder")} aria-label={t("findOrder")} onChange={(e) => setFind(e.target.value)} /></label>
        <Check on={past} onChange={setPast} label={t("showDone")} />
        <div className="actions">
          {!!orders.length && <><button onClick={() => void saveTable("orders", "xlsx")}><Icon name="out" />Excel</button><button onClick={() => void saveTable("orders", "csv")}>CSV</button></>}
          <button className={chosen.length ? "" : "main"} onClick={() => void add()}><Icon name="plus" />{t("newOrder")}</button>
          {!!chosen.length && <button className="main" onClick={() => void nestOrders(chosen).then(() => setChosen([]))}>{t("nestChosen", chosen.length)}</button>}
        </div>
      </header>
      <div className="split">
        <div className="scroll">
          {ready && !orders.length ? (
            <div className="none"><h2>{t("noOrders")}</h2><p>{t("noOrdersText")}</p><button onClick={() => go("job")}>{t("toJob")}</button></div>
          ) : (
            <table className="grid">
              <thead><tr><th /><th>{t("numberLabel")}</th><th>{t("customer")}</th><th>{t("due")}</th><th>{t("progress")}</th><th>{t("state")}</th></tr></thead>
              <tbody>
                {rows.map(({ o, state, customer }) => (
                  <tr key={o.id} className={o.id === open ? "on" : ""} onClick={(e) => !(e.target as HTMLElement).closest("input") && setOpen(o.id)}>
                    <td><input type="checkbox" checked={chosen.includes(o.id)} aria-label={t("choose1", o.number)} onChange={(e) => setChosen(e.target.checked ? [...chosen, o.id] : chosen.filter((x) => x !== o.id))} /></td>
                    <td><button className="link" onClick={() => setOpen(o.id)}>{o.number}</button>{owners.order[o.id] && <span className="state from" title={t("fromErp", owners.order[o.id]!.name)}>ERP</span>}</td>
                    <td className="long" title={customer}>{customer}</td>
                    <td>{o.due && date(o.due)}</td>
                    <td><Progress lines={o.lines} /></td>
                    <td><span className={`state ${state}`}>{t(STATE[state])}</span>{changes.some((c) => c.order === o.id) && <span className="state halt">{t("orderChanged")}</span>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
        {own && <Detail key={own.id} order={own} close={() => setOpen(null)} />}
      </div>
    </div>
  );
}

function Progress({ lines }: { lines: Line[] }) {
  const all = lines.reduce((s, l) => s + l.quantity, 0), cut = lines.reduce((s, l) => s + Math.min(l.cut, l.quantity), 0), out = lines.reduce((s, l) => s + Math.min(l.released, l.quantity), 0);
  return (
    <span className="bar" role="img" aria-label={t("progressOf", cut, out, all)} title={t("progressOf", cut, out, all)}>
      <i style={{ width: `${(cut / (all || 1)) * 100}%` }} /><i className="out" style={{ width: `${(out / (all || 1)) * 100}%` }} /><small>{cut} / {all}</small>
    </span>
  );
}

function Detail({ order: o, close }: { order: Order; close: () => void }) {
  const { items } = useShop();
  // Bağlantıdan gelen siparişin numarası, müşterisi, termini ve satırları ERP'nindir.
  const { owners } = useErp(), from: Owner | undefined = owners.order[o.id];
  const tie = (line: number, item: number) => void call("erp.item", { line, item }).then(() => Promise.all([refresh(), loadErp()]), (e) => notify(failure(e)));
  const save = (p: Partial<Order>) => void change("shop.order.set", { order: { ...o, ...p } });
  const line = (i: number, p: Partial<Line>) => save({ lines: o.lines.map((l, j) => (j === i ? { ...l, ...p } : l)) });
  const waiting = o.lines.some((l) => left(l) > 0 && l.item !== null);
  return (
    <aside className="record-side" aria-label={o.number}>
      <header><h2>{o.number}</h2><small title={customerName(o.customer)}>{customerName(o.customer)}</small><Close close={close} /></header>
      <div className="scroll">
        <Changes order={o.id} />
        {from && <p className="own-note"><button className="link" onClick={() => openErp("sites", from.erp)}>{t("fromErp", from.name)}</button> · {t("fromErpText", from.name)}</p>}
        <div className="form">
          <label className="full">{t("customer")}{from ? <input className="text" disabled value={customerName(o.customer)} /> : <CustomerPicker value={o.customer} onChange={(customer) => save({ customer })} />}</label>
          <label>{t("due")}<input type="date" className="text" disabled={!!from} value={o.due} onChange={(e) => save({ due: e.target.value })} /></label>
          <label>{t("numberLabel")}{from ? <input className="text" disabled value={o.number} /> : <TextField value={o.number} label={t("numberLabel")} onChange={(number) => save({ number })} />}</label>
          <label className="full">{t("note")}<TextField keep value={o.note} label={t("note")} onChange={(note) => save({ note })} /></label>
        </div>
        <h3>{t("parts")}</h3>
        <ul className="order-lines">
          {o.lines.map((l, i) => {
            const item = items.find((x) => x.id === l.item);
            return (
              <li key={l.id}>
                <Thumb shape={item && shapes.get(item.shape)} />
                <span><b>{l.name}</b><small>{[l.code || item?.code, item && t("revisionOf", item.revision), !item && t("noDrawing")].filter(Boolean).join(" · ")}</small><small>{t("lineState", l.cut, l.released, left(l))}</small></span>
                {from ? <b className="n">{l.quantity}</b> : <NumberField integer min={Math.max(1, l.cut + l.released)} max={100000} value={l.quantity} label={`${l.name}, ${t("quantity")}`} onChange={(quantity) => quantity !== null && line(i, { quantity })} />}
                {!from && <button className="quiet" disabled={l.cut + l.released > 0} title={t("remove")} aria-label={`${t("remove")}: ${l.name}`} onClick={() => save({ lines: o.lines.filter((_, j) => j !== i) })}><Icon name="x" size={14} /></button>}
                {from && !item && <select value="" aria-label={`${l.name}: ${t("pickItem")}`} onChange={(e) => tie(l.id, +e.target.value)}><option value="">{t("pickItem")}</option>{items.map((i) => <option key={i.id} value={i.id}>{[i.code, i.name].filter(Boolean).join(" · ")}</option>)}</select>}
              </li>
            );
          })}
        </ul>
        {!from && <select value="" aria-label={t("addLine2")} onChange={(e) => {
          const item = items.find((x) => x.id === +e.target.value);
          if (item) save({ lines: [...o.lines, { id: 0, item: item.id, code: item.code, name: item.name, quantity: 1, note: "", cut: 0, released: 0 }] });
        }}>
          <option value="">{t("addLine2")}</option>
          {items.map((i) => <option key={i.id} value={i.id}>{[i.code, i.name].filter(Boolean).join(" · ")}</option>)}
        </select>}
      </div>
      <footer>
        {!from && <button className="quiet" onClick={() => void change("shop.order.remove", { id: o.id }).then((ok) => ok !== null && close())}>{t("remove")}</button>}
        <button onClick={() => save({ closed: !o.closed })}>{t(o.closed ? "reopen" : "closeOrder")}</button>
        <button className="main" disabled={!waiting} onClick={() => void nestOrders([o.id])}>{t("nestOrder")}</button>
      </footer>
    </aside>
  );
}
