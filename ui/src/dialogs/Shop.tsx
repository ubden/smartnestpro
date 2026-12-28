import { useEffect, useMemo, useState } from "react";
import { blob, call, failure, web } from "../api";
import { sheetsOf } from "../canvas/build";
import { area, date, len, money, num, percent, size, type Text, t, unitName } from "../i18n";
import { type RemnantFormat, printRemnants, saveRemnants } from "../output";
import { CustomerPicker } from "../pages/Customer";
import { SheetPicture } from "../panels/Strip";
import { both, refresh, type Stock, useShop } from "../shop";
import { act, actions, notify, set, useApp } from "../store";
import type { Nest, Plate, Rest, Scenario, Stats } from "../types";
import { Check, Choice, Icon, Modal, NumberField, Row, TextField } from "../ui";
import { PrinterButtons } from "./Export";

const close = () => set({ dialog: null });

/** Plakaları yayımlar: kilitlenir, stoktan ayrılır, sonraki aramalarda değişmez. */
export function ReleaseDialog() {
  const { view, sheet } = useApp();
  const v = view!, sheets = useMemo(() => sheetsOf(v).filter((s) => !s.released), [v]);
  const only = sheet !== null && sheets[sheet];
  const [chosen, setChosen] = useState<string[]>(only ? [only.key] : sheets.map((s) => s.key));
  const go = async () => {
    const before = new Set(v.released.map((r) => r.id));
    const r = await both<typeof v>("sheet.release", { sheets: chosen });
    if (!r) return;
    notify({ message: t("releasedNow", r.released.filter((x) => !before.has(x.id)).map((x) => x.number).join(", ")), good: true });
    set({ dialog: null, sheet: null });
  };
  return (
    <Modal className="choose" title={t("releaseTitle")} close={close}>
      <p className="note">{t("releaseText")}</p>
      <ul className="sheet-tiles">
        {sheets.map((s, i) => (
          <li key={s.key}>
            <label className={chosen.includes(s.key) ? "on" : ""}>
              <input type="checkbox" checked={chosen.includes(s.key)} onChange={(e) => setChosen(e.target.checked ? [...chosen, s.key] : chosen.filter((k) => k !== s.key))} />
              <SheetPicture v={v} sheet={s} />
              <b>{t("sheet")} {i + 1}</b><small>{[s.plate.code, size([s.plate.width, s.plate.height])].filter(Boolean).join(" · ")}</small>
            </label>
          </li>
        ))}
      </ul>
      {sheets.some((s) => chosen.includes(s.key) && s.plate.stock === null) && <p className="note">{t("releaseNoStock")}</p>}
      {!v.path && <p className="note">{t("releaseUnsaved")}</p>}
      <footer><button onClick={close}>{t("cancel")}</button>{!web && <button onClick={() => set({ dialog: "send" })}><Icon name="send" size={16} />{t("sendMachine")}…</button>}<button className="main" disabled={!chosen.length} onClick={() => void go()}><Icon name="lock" size={16} />{t("releaseCount", chosen.length)}</button></footer>
    </Modal>
  );
}

interface Offer { value: number | null; worth: number; rest: Rest }
interface Kept { on: boolean; name: string; location: string; shelf: string; value: number | null }

/** Kesildi: stok düşer, seçilen artıklar etiketiyle stoğa girer. */
export function CutDialog({ id }: { id: number }) {
  const { view, boot } = useApp();
  const v = view!, sheet = sheetsOf(v).find((s) => s.released?.id === id);
  const process = boot!.settings.process;
  const [least, setLeast] = useState(process.remnant);
  const [exact, setExact] = useState(false);
  const [offers, setOffers] = useState<Offer[] | null>(null);
  const [kept, setKept] = useState<Kept[]>([]);
  const [made, setMade] = useState<Stock[] | null>(null);
  useEffect(() => {
    let live = true;
    setOffers(null);
    call<Offer[]>("sheet.remnants", { released: id, size: least, exact }).then((r) => {
      if (!live) return;
      setOffers(r);
      setKept(r.map((o) => ({ on: true, name: "", location: "", shelf: "", value: o.value === null ? null : Math.round(o.value * 100) / 100 })));
    }, (e) => live && notify(failure(e)));
    return () => void (live = false);
  }, [id, least, exact]);
  if (made) return <RemnantDialog ids={made.map((s) => s.id)} title={t("cutDone", sheet?.released?.number ?? "")} />;
  if (!sheet) return null;
  const p = sheet.plate, m = Math.max(p.width, p.height);
  const ring = (r: [number, number][]) => `M${r.map(([x, y]) => `${x} ${p.height - y}`).join("L")}Z`;
  // `outline` artığın kendi sıfırına göredir; plakadaki yeri `at`.
  const shape = (r: Rest) => (r.outline.length ? r.outline.flatMap((g) => [g.outer, ...g.holes]) : [[[0, 0], [r.width, 0], [r.width, r.height], [0, r.height]] as [number, number][]]).map((g) => ring(g.map(([x, y]) => [x + r.at[0], y + r.at[1]]))).join("");
  const put = (i: number, x: Partial<Kept>) => setKept(kept.map((k, j) => (j === i ? { ...k, ...x } : k)));
  const go = async () => {
    const remnants = (offers ?? []).flatMap((o, i) => (kept[i]!.on ? [{ rest: o.rest, name: kept[i]!.name, location: kept[i]!.location, shelf: kept[i]!.shelf, value: kept[i]!.value }] : []));
    const r = await both<{ remnants: Stock[] }>("sheet.cut", { id, remnants });
    if (!r) return;
    if (r.remnants.length) setMade(r.remnants);
    else {
      notify({ message: t("cutDone", sheet.released!.number), good: true });
      close();
    }
  };
  return (
    <Modal className="cut" title={`${t("markCut")}: ${sheet.released!.number}`} close={close}>
      <div className="cut-body">
        <div className="cut-picture">
          <SheetPicture v={v} sheet={sheet} />
          <svg viewBox={`0 0 ${p.width} ${p.height}`} aria-hidden>
            {offers?.map((o, i) => (
              <g key={i} className={kept[i]?.on ? "on" : ""} onClick={() => put(i, { on: !kept[i]!.on })}>
                <path d={shape(o.rest)} fillRule="evenodd" vectorEffect="non-scaling-stroke" />
                <text x={o.rest.at[0] + o.rest.width / 2} y={p.height - o.rest.at[1] - o.rest.height / 2} fontSize={m / 18}>{i + 1}</text>
              </g>
            ))}
          </svg>
        </div>
        <div className="options">
          <p className="note">{t("cutText")}</p>
          <Choice value={exact ? "exact" : "rect"} label={t("remnantShape")} options={[["rect", t("rectangle")], ["exact", t("trueShape")]]} onChange={(k) => setExact(k === "exact")} />
          <Row label={t("leastSide")}><NumberField length min={10} max={5000} value={least} label={t("leastSide")} onChange={(x) => x !== null && setLeast(x)} /></Row>
          {offers && !offers.length && <p className="note">{t("noRemnant")}</p>}
          <ul className="keeps">
            {offers?.map((o, i) => kept[i] && (
              <li key={i} className={kept[i]!.on ? "" : "off"}>
                <Check on={kept[i]!.on} onChange={(on) => put(i, { on })} label={`${i + 1} · ${size([o.rest.width, o.rest.height])} ${unitName()}`} hint={area(o.rest.area)} />
                {kept[i]!.on && (
                  <div className="form">
                    <label>{t("location")}<TextField keep value={kept[i]!.location} label={t("location")} onChange={(location) => put(i, { location })} /></label>
                    <label>{t("shelf")}<TextField keep value={kept[i]!.shelf} label={t("shelf")} onChange={(shelf) => put(i, { shelf })} /></label>
                    <label>{t("value")}<NumberField empty max={1e9} digits={2} suffix={boot!.settings.currency} value={kept[i]!.value} label={t("value")} onChange={(value) => put(i, { value })} /></label>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </div>
      </div>
      <footer><button onClick={close}>{t("cancel")}</button><button className="main" disabled={!offers} onClick={() => void go()}><Icon name="check" size={16} />{t("markCut")}</button></footer>
    </Modal>
  );
}

/** Artık etiketi: önizleme, yazdır, kaydet. */
export function RemnantDialog({ ids, title }: { ids: number[]; title?: string }) {
  const { stocks } = useShop();
  const [format, setFormat] = useState<RemnantFormat>("labels");
  const [url, setUrl] = useState<string | null>(null);
  const rows = stocks.filter((s) => ids.includes(s.id));
  useEffect(() => {
    let live = true, made: string | null = null;
    setUrl(null);
    if (format === "zpl") return;
    call<{ files: { data: string }[] }>("list.remnants", { ids, format, date: new Date().toLocaleDateString("sv-SE") }).then((r) => live && setUrl((made = URL.createObjectURL(blob(r.files[0]!.data, "application/pdf")))), (e) => live && notify(failure(e)));
    return () => {
      live = false;
      if (made) URL.revokeObjectURL(made);
    };
  }, [ids.join(), format]);
  return (
    <Modal className="choose labels" title={title ?? t("remnantLabel")} close={close}>
      <p className="note">{rows.map((s) => `${s.code} (${size([s.width, s.height])} ${unitName()})`).join(", ")}</p>
      <Choice value={format} label={t("remnantLabel")} options={[["labels", t("label")], ["pdf", t("remnantSheet")], ["zpl", "Zebra (ZPL)"]]} onChange={setFormat} />
      {format !== "zpl" && <div className="preview">{url && <iframe src={`${url}#toolbar=0&navpanes=0&view=FitH`} title={t("preview")} />}</div>}
      <footer>
        <button onClick={close}>{t("close")}</button>
        {format !== "pdf" && <PrinterButtons command="list.remnants" args={{ ids, format: "zpl", date: new Date().toLocaleDateString("sv-SE") }} name={rows.map((s) => s.code).join(", ").slice(0, 60)} />}
        <button onClick={() => void saveRemnants(ids, format)}><Icon name="save" size={16} />{t("save")}</button>
        {format === "labels" && <button className="main" onClick={() => void printRemnants(ids)}><Icon name="print" size={16} />{t("print")}</button>}
      </footer>
    </Modal>
  );
}

const lower = (a: number, b: number) => a - b, higher = (a: number, b: number) => b - a;
type Metric = [Text, (s: Stats) => number | null, (v: number, currency: string) => string, ((a: number, b: number) => number) | null];
const minutes = (s: number) => `${Math.floor(s / 60)}:${String(Math.round(s % 60)).padStart(2, "0")}`;
const METRICS: Metric[] = [
  ["utilization", (s) => s.utilization, (v) => percent(v), higher],
  ["placed", (s) => s.placed, (v) => num(v), higher],
  ["sheets", (s) => s.sheets, (v) => num(v), lower],
  ["cutTime", (s) => s.seconds, (v) => minutes(v), lower],
  ["pierces", (s) => s.pierces, (v) => num(v), lower],
  ["cutLength", (s) => s.cut, (v) => `${num(v / 1000, 1)} m`, lower],
  ["remnantArea", (s) => s.remnant, (v) => area(v), higher],
  ["remnantValue", (s) => s.remnant_value, (v, c) => money(v, c), higher],
  ["cost", (s) => s.cost, (v, c) => money(v, c), lower],
];

/** Ayar farkları: senaryoyu ötekilerden ayıran kısa satır. */
function about(s: Scenario): string {
  const plates = [...new Set(s.plates.map((p) => size([p.width, p.height])))];
  const n = s.nest;
  return [plates.slice(0, 2).join(", ") + (plates.length > 2 ? ` +${plates.length - 2}` : ""), t(n.rule.rotation.kind), `${t("gapShort")} ${len(n.gap)}`, n.remnants_first ? t("remnantsFirst") : ""].filter(Boolean).join(" · ");
}

/** Senaryolar yan yana: aynı parçalar, başka ayar veya başka plaka. */
export function ScenarioDialog() {
  const { view, boot, search } = useApp();
  const { stocks } = useShop();
  const v = view!, list = v.scenarios, cur = boot!.settings.currency;
  const [seconds, setSeconds] = useState(Math.min(30, v.nest.seconds));
  const running = v.running || !!search?.running;
  useEffect(() => void refresh(), []);
  const add = (name: string, nest?: Partial<Nest>, plates?: Plate[]) => act("scenario.add", { name, ...(nest && { nest: { ...v.nest, ...nest } }), ...(plates && { plates }) });
  const turn = (kind: "free" | "quarter" | "grain") => () => void add(t(kind), { rule: { ...v.nest.rule, rotation: { kind } } });
  const kind = v.nest.rule.rotation.kind;
  const other = stocks.filter((s) => s.count > s.reserved && !v.plates.some((p) => p.stock === s.id) && (!v.thickness || !s.thickness || s.thickness === v.thickness));
  const fromStock = (s: Stock): Plate => ({ id: 0, name: s.name, width: s.width, height: s.height, count: s.count - s.reserved, stock: s.id, remnant: s.remnant, code: s.code, heat: s.heat, cost: s.cost, margins: [0, 0, 0, 0], outline: s.outline, defects: s.defects });
  const waiting = list.filter((s) => !s.ready || s.stale);
  return (
    <Modal className="scenarios" title={t("compareTitle")} close={close}>
      <p className="note">{t("compareText")}</p>
      <div className="adders">
        <button onClick={() => void add(t("currentSettings"))}><Icon name="plus" size={15} />{t("currentSettings")}</button>
        {kind !== "free" && <button onClick={turn("free")}><Icon name="plus" size={15} />{t("free")}</button>}
        {kind !== "quarter" && <button onClick={turn("quarter")}><Icon name="plus" size={15} />{t("quarter")}</button>}
        {kind !== "grain" && <button onClick={turn("grain")}><Icon name="plus" size={15} />{t("grain")}</button>}
        {v.plates.some((p) => p.stock === null && p.width !== p.height) && <button onClick={() => void add(t("turnedSheet"), undefined, v.plates.map((p) => (p.stock === null ? { ...p, width: p.height, height: p.width } : p)))}><Icon name="plus" size={15} />{t("turnedSheet")}</button>}
        {!!other.length && (
          <select value="" aria-label={t("otherSheet")} onChange={(e) => {
            const s = other.find((x) => x.id === +e.target.value);
            if (s) void add(s.name || size([s.width, s.height]), undefined, [fromStock(s)]);
          }}>
            <option value="">{t("otherSheet")}</option>
            {other.map((s) => <option key={s.id} value={s.id}>{`${s.code} · ${size([s.width, s.height])}`}</option>)}
          </select>
        )}
      </div>
      {!list.length ? <p className="none">{t("noScenarios")}</p> : (
        <div className="scroll">
          <table className="compare">
            <thead>
              <tr><td />{list.map((s) => (
                <th key={s.id} scope="col">
                  <b>{s.name}</b><small>{about(s)}</small>
                  <small className="status">{search?.scenario === s.id ? `${t("searching")} ${num(search.seconds, 0)} ${t("secondsUnit")}` : search?.waiting?.includes(s.id) ? t("inQueue") : !s.ready ? t("notRun") : s.stale ? t("staleShort") : ""}</small>
                </th>
              ))}</tr>
            </thead>
            <tbody>
              {METRICS.map(([name, read, write, order]) => {
                const values = list.map((s) => (s.stats && !s.stale ? read(s.stats) : null));
                if (values.every((x) => x === null) && (name === "cost" || name === "remnantValue")) return null;
                const known = values.filter((x): x is number => x !== null), best = order && known.length > 1 && new Set(known).size > 1 ? [...known].sort(order)[0] : undefined;
                return (
                  <tr key={name}><th scope="row">{t(name)}</th>{values.map((x, i) => <td key={list[i]!.id} className={x !== null && x === best ? "best" : ""}>{x === null ? "–" : write(x, cur)}{x !== null && x === best && <span className="sr">{t("best")}</span>}</td>)}</tr>
                );
              })}
              <tr><td />{list.map((s) => (
                <td key={s.id}><div className="buttons">
                  <button className="main" disabled={!s.ready || running} onClick={() => void act("scenario.apply", { id: s.id }).then((ok) => ok && set({ dialog: null, tab: "layout" }))}>{t("apply")}</button>
                  <button className="quiet" title={t("remove")} aria-label={`${t("remove")}: ${s.name}`} disabled={running} onClick={() => void act("scenario.remove", { ids: [s.id] })}><Icon name="trash" size={15} /></button>
                </div></td>
              ))}</tr>
            </tbody>
          </table>
        </div>
      )}
      <footer>
        <span className="note">{t("compareNote")}</span>
        <Row label={t("secondsEach")}><NumberField min={1} max={300} value={seconds} suffix={t("secondsUnit")} label={t("secondsEach")} onChange={(x) => x !== null && setSeconds(x)} /></Row>
        {running ? <button className="main stop" onClick={() => void actions.stop()}><Icon name="stop" />{t("stop")}</button>
          : <button className="main" disabled={!list.length} onClick={() => void actions.compare((waiting.length ? waiting : list).map((s) => s.id), seconds)}>{t(waiting.length || !list.length ? "runScenarios" : "runAgain")}</button>}
      </footer>
    </Modal>
  );
}

/** Adlı sürümler: projenin bütün hâli; dönmek de geri alınabilir. */
export function VersionsDialog() {
  const { view } = useApp();
  const v = view!;
  const [name, setName] = useState("");
  return (
    <Modal className="choose" title={t("versions")} close={close}>
      <p className="note">{t("versionsText")}</p>
      <form className="tools" onSubmit={(e) => (e.preventDefault(), void act("version.save", { name }).then((ok) => ok && setName("")))}>
        <input className="text" data-focus value={name} placeholder={t("versionName")} aria-label={t("versionName")} onChange={(e) => setName(e.target.value)} /><button className="main">{t("saveVersion")}</button>
      </form>
      <ul className="options-list">
        {[...v.versions].reverse().map((x) => (
          <li key={x.id}><div>
            <span><b>{x.name}</b><small>{date(x.date)}</small></span>
            <button onClick={() => void act("version.restore", { id: x.id }).then((ok) => ok && (close(), notify({ message: t("restored", x.name), good: true })))}>{t("restore")}</button>
            <button className="quiet" title={t("remove")} aria-label={`${t("remove")}: ${x.name}`} onClick={() => void act("version.remove", { id: x.id })}><Icon name="trash" size={15} /></button>
          </div></li>
        ))}
        {!v.versions.length && <li className="note">{t("noVersions")}</li>}
      </ul>
      <footer><button onClick={close}>{t("close")}</button></footer>
    </Modal>
  );
}

/** Projedeki parçalardan sipariş açar. */
export function OrderDialog() {
  const { view, selection } = useApp();
  const v = view!;
  const all = v.parts.filter((p) => p.quantity > 0 || p.most);
  const [only, setOnly] = useState(selection.length > 1 && selection.length < all.length); // tek parçaya dokunmak siparişi daraltmasın
  const { customers } = useShop();
  const [chosen, setCustomer] = useState<number | null | undefined>(v.customer ?? undefined);
  const [typed, setDue] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const parts = only ? all.filter((p) => selection.includes(p.id)) : all;
  // Parça listesinden gelen müşteri ve en erken termin hazır gelir.
  const customer = chosen === undefined ? customers.find((c) => parts.some((p) => p.tag.customer === c.name))?.id ?? null : chosen;
  const due = typed ?? parts.map((p) => p.tag.due).filter(Boolean).sort()[0] ?? "";
  const taken = [...new Set(parts.map((p) => p.tag.order).filter(Boolean))];
  const go = async () => {
    const r = await both<{ number: string }>("order.make", { order: { customer, due, note }, parts: parts.map((p) => p.id) });
    if (!r) return;
    notify({ message: t("orderMade", r.number), good: true });
    close();
  };
  return (
    <Modal className="record" title={t("makeOrder")} close={close}>
      <form onSubmit={(e) => (e.preventDefault(), void go())}>
        <p className="note">{t("makeOrderText", parts.length, parts.reduce((s, p) => s + p.quantity, 0))}</p>
        {!!selection.length && selection.length < all.length && <Check on={only} onChange={setOnly} label={t("onlySelected")} />}
        {!!taken.length && <p className="problem"><Icon name="warn" size={16} />{t("alreadyOrdered", taken.join(", "))}</p>}
        <div className="form">
          <label className="full">{t("customer")}<CustomerPicker value={customer} onChange={setCustomer} /></label>
          <label>{t("due")}<input type="date" className="text" value={due} onChange={(e) => setDue(e.target.value)} /></label>
          <label className="full">{t("note")}<input className="text" value={note} onChange={(e) => setNote(e.target.value)} /></label>
        </div>
        <footer><button type="button" onClick={close}>{t("cancel")}</button><button className="main" disabled={!parts.length}>{t("makeOrder")}</button></footer>
      </form>
    </Modal>
  );
}
