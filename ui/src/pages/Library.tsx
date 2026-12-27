import { useEffect, useState } from "react";
import { len, size, t, unitName } from "../i18n";
import { both, change, customerName, go, type Item, refresh, useShop } from "../shop";
import { notify, set, shapes } from "../store";
import { Icon, Modal, NumberField, TextField, Thumb } from "../ui";
import { CustomerPicker } from "./Customer";

const matches = (i: Item, q: string) => !q || [i.code, i.name, i.material, customerName(i.customer)].some((s) => s.toLocaleLowerCase().includes(q.toLocaleLowerCase()));

/** Kütüphane parçalarını işe ekler. */
async function addItems(items: [number, number][]) {
  const r = await both<{ other: string[] }>("item.add", { items });
  if (r?.other.length) notify({ message: t("otherMaterial", r.other.join(", ")) });
  return !!r;
}

export function LibraryPage() {
  const { items, uses, ready } = useShop();
  const [open, setOpen] = useState<number | null>(null);
  const [find, setFind] = useState("");
  const own = items.find((i) => i.id === open);
  return (
    <div className="page">
      <header>
        <h1>{t("pageLibrary")}</h1>
        <label className="search"><Icon name="search" size={16} /><input value={find} placeholder={t("findPart")} aria-label={t("findPart")} onChange={(e) => setFind(e.target.value)} /></label>
      </header>
      {ready && !items.length ? <div className="none"><h2>{t("noItems")}</h2><p>{t("noItemsText")}</p><button onClick={() => go("job")}>{t("toJob")}</button></div> : (
        <div className="split">
          <ul className="gallery scroll">
            {items.filter((i) => matches(i, find)).map((i) => {
              const old = uses.filter((u) => u.item === i.id && u.revision !== i.revision).length;
              return (
                <li key={i.id}>
                  <button className={i.id === open ? "on" : ""} aria-pressed={i.id === open} onClick={() => setOpen(i.id)}>
                    <Thumb shape={shapes.get(i.shape)} /><b>{i.name}</b>
                    <small>{[i.code, t("revisionOf", i.revision)].filter(Boolean).join(" · ")}</small><small>{size(i.size)} {unitName()}</small>
                    {old > 0 && <em>{t("oldUses", old)}</em>}
                  </button>
                </li>
              );
            })}
          </ul>
          {own && <Detail key={own.id} item={own} close={() => setOpen(null)} />}
        </div>
      )}
    </div>
  );
}

function Detail({ item: i, close }: { item: Item; close: () => void }) {
  const { uses } = useShop();
  const [count, setCount] = useState(1);
  const save = (p: Partial<Item>) => void change("shop.item.set", { item: { ...i, ...p } });
  const own = uses.filter((u) => u.item === i.id);
  return (
    <aside className="record-side" aria-label={i.name}>
      <header><h2>{i.name}</h2><small>{t("revisionOf", i.revision)}</small><button className="quiet" title={t("close")} aria-label={t("close")} onClick={close}><Icon name="x" size={16} /></button></header>
      <div className="scroll">
        <Thumb shape={shapes.get(i.shape)} />
        <p className="facts">{size(i.size)} {unitName()} · {t("revisionCount", i.revisions)}</p>
        <div className="form">
          <label className="full">{t("name")}<TextField value={i.name} label={t("name")} onChange={(name) => save({ name })} /></label>
          <label>{t("code")}<TextField keep value={i.code} label={t("code")} onChange={(code) => save({ code })} /></label>
          <label>{t("nextOp")}<TextField keep value={i.next_op} label={t("nextOp")} onChange={(next_op) => save({ next_op })} /></label>
          <label>{t("material")}<TextField keep value={i.material} label={t("material")} onChange={(material) => save({ material })} /></label>
          <label>{t("thickness")}<NumberField length value={i.thickness} label={t("thickness")} onChange={(thickness) => thickness !== null && save({ thickness })} /></label>
          <label className="full">{t("customer")}<CustomerPicker value={i.customer} onChange={(customer) => save({ customer })} /></label>
          <label className="full">{t("note")}<TextField keep value={i.note} label={t("note")} onChange={(note) => save({ note })} /></label>
        </div>
        {!!own.length && (
          <>
            <h3>{t("usedIn")}</h3>
            <ul className="uses">{own.map((u) => <li key={u.path} title={u.path}>{u.name || u.path}<small className={u.revision === i.revision ? "" : "old"}>{u.revision === i.revision ? t("revisionOf", u.revision) : t("oldRevision", u.revision, i.revision)}</small></li>)}</ul>
          </>
        )}
      </div>
      <footer>
        <button className="quiet" onClick={() => void change("shop.item.remove", { id: i.id }).then((ok) => ok !== null && close())}>{t("remove")}</button>
        <NumberField integer min={1} max={10000} value={count} label={t("quantity")} onChange={(v) => v !== null && setCount(v)} />
        <button className="main" onClick={() => void addItems([[i.id, count]]).then((ok) => ok && set({ page: "job", tab: "parts" }))}>{t("addToJob")}</button>
      </footer>
    </aside>
  );
}

/** İş ekranından kütüphane parçası ekleme. */
export function LibraryDialog() {
  const { items, ready } = useShop();
  const [find, setFind] = useState("");
  const [counts, setCounts] = useState<Record<number, number>>({});
  useEffect(() => void refresh(), []);
  const close = () => set({ dialog: null });
  const list = Object.entries(counts).filter(([, n]) => n > 0).map(([id, n]) => [+id, n] as [number, number]);
  return (
    <Modal className="choose" label={t("fromLibrary")} close={close}>
      <h2>{t("fromLibrary")}</h2>
      <div className="tools"><label className="search"><Icon name="search" size={16} /><input value={find} data-focus placeholder={t("findPart")} aria-label={t("findPart")} onChange={(e) => setFind(e.target.value)} /></label></div>
      <ul className="options-list">
        {items.filter((i) => matches(i, find)).map((i) => (
          <li key={i.id}><div>
            <Thumb shape={shapes.get(i.shape)} />
            <span><b>{i.name}</b><small>{[i.code, t("revisionOf", i.revision), i.material, i.thickness ? `${len(i.thickness)} ${unitName()}` : "", customerName(i.customer)].filter(Boolean).join(" · ")}</small></span>
            <NumberField integer max={10000} value={counts[i.id] ?? 0} label={`${i.name}, ${t("quantity")}`} onChange={(n) => setCounts({ ...counts, [i.id]: n ?? 0 })} />
          </div></li>
        ))}
        {ready && !items.length && <li className="note">{t("noItemsText")}</li>}
      </ul>
      <footer><button onClick={close}>{t("cancel")}</button><button className="main" disabled={!list.length} onClick={() => void addItems(list).then((ok) => ok && close())}>{t("addToJob")}</button></footer>
    </Modal>
  );
}
