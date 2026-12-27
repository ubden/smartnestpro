import { useEffect, useState } from "react";
import { type Text, t } from "../i18n";
import { change, type Customer, refresh, useShop } from "../shop";
import { Icon, Modal } from "../ui";

const EMPTY: Customer = { id: 0, name: "", contact: "", phone: "", email: "", address: "", note: "", profile: [] };
const FIELDS: [Exclude<keyof Customer, "id" | "profile">, Text][] = [["name", "customerName"], ["contact", "contact"], ["phone", "phone"], ["email", "email"], ["address", "address"], ["note", "note"]];

/** Müşteri seçer; listede yoksa buradan eklenir, seçiliyse düzenlenir. */
export function CustomerPicker({ value, onChange }: { value: number | null; onChange: (id: number | null) => void }) {
  const { customers, ready } = useShop();
  const [edit, setEdit] = useState<Customer | null>(null);
  useEffect(() => {
    if (!ready) void refresh();
  }, [ready]);
  const own = customers.find((c) => c.id === value);
  return (
    <span className="picker">
      <select value={own ? value! : ""} aria-label={t("customer")} onChange={(e) => (e.target.value === "+" ? setEdit(EMPTY) : onChange(e.target.value ? +e.target.value : null))}>
        <option value="">{t("noCustomer")}</option>
        {customers.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
        <option value="+">{t("newCustomer")}</option>
      </select>
      {own && <button type="button" className="quiet" title={t("editCustomer")} aria-label={t("editCustomer")} onClick={() => setEdit(own)}><Icon name="gear" size={15} /></button>}
      {edit && <CustomerDialog customer={edit} close={(id) => (setEdit(null), id && onChange(id))} />}
    </span>
  );
}

function CustomerDialog({ customer, close }: { customer: Customer; close: (id?: number) => void }) {
  const [c, setC] = useState(customer);
  const save = async () => {
    const id = await change("shop.customer.set", { customer: c });
    if (id !== null) close(id);
  };
  return (
    <Modal className="record" label={t("customer")} close={() => close()}>
      <form onSubmit={(e) => (e.preventDefault(), e.stopPropagation(), void save())}>
        <h2>{c.id ? c.name : t("newCustomer")}</h2>
        <div className="form">
          {FIELDS.map(([k, label]) => <label key={k} className={k === "address" || k === "note" || k === "name" ? "full" : ""}>{t(label)}<input className="text" value={c[k]} required={k === "name"} data-focus={k === "name" || undefined} onChange={(e) => setC({ ...c, [k]: e.target.value })} /></label>)}
        </div>
        {!!c.profile.length && (
          <>
            <h3>{t("layerHabit")}</h3>
            <p className="note">{t("layerHabitText")}</p>
            <ul className="habits">
              {c.profile.map((r, i) => (
                <li key={`${r.layer}/${r.color}`}>
                  <i className="swatch" style={{ background: r.color }} /><span>{r.layer || "0"}</span><small>{t(r.op as Text)}</small>
                  <button type="button" className="quiet" title={t("remove")} aria-label={`${t("remove")}: ${r.layer}`} onClick={() => setC({ ...c, profile: c.profile.filter((_, j) => j !== i) })}><Icon name="x" size={14} /></button>
                </li>
              ))}
            </ul>
          </>
        )}
        <footer>
          {!!c.id && <button type="button" className="quiet away" onClick={() => void change("shop.customer.remove", { id: c.id }).then((ok) => ok !== null && close())}>{t("remove")}</button>}
          <button type="button" onClick={() => close()}>{t("cancel")}</button>
          <button className="main" disabled={!c.name.trim()}>{t("save")}</button>
        </footer>
      </form>
    </Modal>
  );
}
