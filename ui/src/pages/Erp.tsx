import { useEffect, useRef, useState } from "react";
import { call, chooseFolder, failure } from "../api";
import { type Change, changeErp, changeText, type Erp, eventText, gist, KINDS, type Kind, type Letter, type LetterFull, type LetterState, loadErp, logText, type LogRow, type MapRow, type MapValue, openErp, putErp, type Setup, type Site, type Tab, useErp } from "../erp";
import { date, getLanguage, len, num, size, type Text, t, unitName } from "../i18n";
import { go, refresh, useShop } from "../shop";
import { notify, set, useApp } from "../store";
import { Check, Choice, Close, Icon, NumberField } from "../ui";

const SETUP: Setup = { kind: "folder", url: "", user: "", database: "", company: "", group: "", operation: "", warehouse: "", stock: true, submit: false, folder: "", format: "json" };
const NEW: Erp = { id: 0, name: "", on: true, write: false, every: 5, hold: 2, attach: true, all: false, network: false, setup: SETUP };
/** Gerçek bir kurulumla denenmemiş bağlantılar; klasör ve yerel API bizim biçimimizdir. */
const UNTRIED: Kind[] = ["erpnext", "fulcrum"];
const BRAND: Partial<Record<Kind, string>> = { erpnext: "ERPNext", odoo: "Odoo", fulcrum: "Fulcrum" };
const how = () => `https://github.com/ubden/smartnestpro/blob/main/docs/${getLanguage() === "tr" ? "ALISVERIS" : "EXCHANGE"}.md`;
const when = (s?: string | null) => (s ? date(s.slice(0, 16)) : "");

/** ERP bağlantıları, giden sonuçlar, malzeme eşleme ve günlük. */
export function ErpPage() {
  const { sites, ready, tab, site } = useErp();
  const [adding, setAdding] = useState(false);
  useEffect(() => void loadErp(), []);
  const chosen = sites.find((s) => s.id === site), own = chosen ?? sites[0];
  const on = sites.filter((s) => s.on), busy = on.some((s) => s.status.busy);
  return (
    <div className="page erp">
      <header>
        <h1>{t("pageErp")}</h1>
        <Choice value={tab} label={t("pageErp")} options={[["sites", t("tabSites")], ["letters", t("tabLetters")], ["map", t("tabMap")], ["log", t("tabErpLog")]]} onChange={(tab: Tab) => (setAdding(false), putErp({ tab, site: tab === "sites" ? null : (own?.id ?? null) }))} />
        {tab !== "sites" && sites.length > 1 && <select className="site-pick" aria-label={t("erpWhich")} value={own?.id} onChange={(e) => putErp({ site: +e.target.value })}>{sites.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}</select>}
        {tab === "sites" && (
          <div className="actions">
            {on.some((s) => s.setup.kind !== "rest") && <button disabled={busy} onClick={() => void Promise.all(on.map((s) => changeErp("erp.sync", { id: s.id })))}><Icon name="turn" size={16} />{t(busy ? "erpBusy" : "erpSync")}</button>}
            <button className="main" onClick={() => (putErp({ site: null }), setAdding(true))}><Icon name="plus" />{t("newErp")}</button>
          </div>
        )}
      </header>
      <div className="split">
        {ready && !sites.length && !adding ? (
          <div className="none"><h2>{t("noErp")}</h2><p>{t("noErpText")}</p>{tab !== "sites" && <button onClick={() => (putErp({ tab: "sites" }), setAdding(true))}>{t("newErp")}</button>}</div>
        ) : tab === "sites" ? (
          <>
            <div className="scroll"><Changes /><Sites open={adding ? null : site} show={(id) => (setAdding(false), putErp({ site: id }))} /></div>
            {adding ? <SiteForm key="new" value={NEW} close={() => setAdding(false)} /> : chosen && <SiteForm key={chosen.id} value={chosen} status={chosen.status} close={() => putErp({ site: null })} />}
          </>
        ) : own && (tab === "letters" ? <Letters key={own.id} site={own} /> : tab === "map" ? <Mapping key={own.id} site={own} /> : <Log key={own.id} site={own} />)}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- uyarılar

/** ERP'de değişen siparişler; kullanıcı gördüğünü söyleyince kalkar. */
export function Changes({ order }: { order?: number }) {
  const { changes, sites } = useErp(), rows = order === undefined ? changes : changes.filter((c) => c.order === order);
  if (!rows.length) return null;
  const seen = (list: Change[]) => void changeErp("erp.seen", { ids: list.map((c) => c.id) });
  return (
    <section className="erp-changes" aria-label={t("chTitle")}>
      <header><Icon name="warn" size={16} /><h3>{t("chTitle")}</h3>{rows.length > 1 && <button type="button" onClick={() => seen(rows)}>{t("chAll")}</button>}</header>
      <ul>
        {rows.map((c) => (
          <li key={c.id}>
            <span>{order === undefined && <b>{c.detail.number}</b>} {changeText(c)}<small>{[sites.length > 1 && sites.find((s) => s.id === c.erp)?.name, when(c.at)].filter(Boolean).join(" · ")}</small></span>
            <button type="button" className="quiet" onClick={() => seen([c])}>{t("chSeen")}</button>
          </li>
        ))}
      </ul>
      {rows.some((c) => c.kind !== "manual") && <p className="note">{t("chText")}</p>}
    </section>
  );
}

// ---------------------------------------------------------------- bağlantılar

/** Bağlantının tek bakışta durumu. */
function State({ s }: { s: Site }) {
  const { rest } = useErp(), x = s.status, local = s.setup.kind === "rest";
  const fault = x.fault || (local && s.on && x.has_key && !rest.running ? rest.fault : null);
  const bare = s.on && !fault && s.setup.kind !== "folder" && !(local ? x.has_key : x.has_secret);
  return (
    <>
      <span className={`state ${!s.on ? "" : fault || bare ? "late" : "done"}`} title={fault ?? undefined}>{t(!s.on ? "erpOff" : fault ? "erpFaulty" : bare ? "erpNoKey" : x.busy ? "erpBusy" : "erpFine")}</span>
      {s.on && !s.write && <span className="state halt">{t("erpDry")}</span>}
      {fault && s.on && <p className="problem">{fault}</p>}
    </>
  );
}

function Sites({ open, show }: { open: number | null; show: (id: number) => void }) {
  const { sites } = useErp();
  if (!sites.length) return null;
  const link = (n: number | undefined, text: Text, tab: Tab, id: number, bad = false) => !!n && <button className={`link${bad ? " bad" : ""}`} onClick={(e) => (e.stopPropagation(), openErp(tab, id))}>{t(text, num(n, 0))}</button>;
  return (
    <table className="grid log">
      <thead><tr><th>{t("erpSites")}</th><th>{t("state")}</th><th>{t("erpBrings")}</th><th className="sends">{t("erpSends")}</th><th className="minor">{t("erpReadAt")}</th></tr></thead>
      <tbody>
        {sites.map((s) => (
          <tr key={s.id} className={s.id === open ? "on" : ""} onClick={() => show(s.id)}>
            <td className="long"><button className="link" onClick={() => show(s.id)}>{s.name}</button><small className="under">{t(`ek_${s.setup.kind}`)}{UNTRIED.includes(s.setup.kind) && ` · ${t("erpUntriedShort")}`}</small></td>
            <td className="why"><State s={s} /></td>
            <td className="stack">{t("erpOrders", num(s.status.orders, 0))}{s.setup.stock && <small>{t("erpSheets", num(s.status.stock, 0))}</small>}{link(s.status.unmapped, "erpUnmapped", "map", s.id, true)}{!!s.status.bare && <button className="link bad" onClick={(e) => (e.stopPropagation(), go("orders"))}>{t("erpBare", s.status.bare)}</button>}</td>
            <td className="stack sends">{link(s.status.states.failed, "erpFailed", "letters", s.id, true)}{link((s.status.states.waiting ?? 0) + (s.status.states.ready ?? 0), "erpWaiting", "letters", s.id)}{link(s.status.states.dry, "erpDries", "letters", s.id)}</td>
            <td className="minor">{s.setup.kind === "rest" ? "" : when(s.status.at) || t("erpNeverRead")}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

type Hello = { user?: string; version?: string; orders?: number; sheets?: number | null; waiting?: number; in?: string; out?: string };
/** Yazılan anahtar yalnız denerken ve kaydederken gider; `undefined`: dokunulmadı, kasadaki kalır. */
type Secret = string | undefined;

function SiteForm({ value, status, close }: { value: Erp; status?: Site["status"]; close: () => void }) {
  const [e, setE] = useState<Erp>(value);
  const [secret, setSecret] = useState<Secret>();
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ hello?: Hello; bad?: string } | "busy" | null>(null);
  // Alan değişince geç gelen eski sonuç gösterilmez.
  const turn = useRef(0);
  const put = (p: Partial<Erp>) => setE((e) => ({ ...e, ...p }));
  const setup = (p: Partial<Setup>) => {
    turn.current++;
    setResult(null);
    setE((e) => ({ ...e, setup: { ...e.setup, ...p } }));
  };
  const s = e.setup, k = s.kind, api = k === "erpnext" || k === "odoo" || k === "fulcrum", brand = BRAND[k] ?? "ERP";
  // Durum bilgisi her okumada yenilenir; yalnız ayar alanları karşılaştırılır.
  const own = (x: Erp) => JSON.stringify([x.name, x.on, x.write, x.every, x.hold, x.attach, x.all, x.network, Object.entries(x.setup).sort()]);
  const changed = !e.id || secret !== undefined || own(e) !== own(value);
  // Adı yazılmayan bağlantı programın adını alır; klasör ve yerel API'nin adını kullanıcı verir.
  const name = e.name.trim() || BRAND[k] || "";
  const plain = () => ({ id: e.id, name, on: e.on, write: e.write, every: e.every, hold: e.hold, attach: e.attach, all: e.all, network: e.network, setup: s });
  const args = () => ({ erp: plain(), ...(secret !== undefined && { secret }) });
  const test = async () => {
    const mine = ++turn.current;
    setResult("busy");
    const r = await call<Hello>("erp.test", args()).then((hello) => ({ hello }), (x) => ({ bad: failure(x).message }));
    if (mine === turn.current) setResult(r);
  };
  const save = async () => {
    setBusy(true);
    const r = await changeErp<{ id: number }>("erp.set", args());
    setBusy(false);
    if (!r) return;
    const local = k === "rest" && !e.id;
    notify({ message: t("erpSaved", name), good: true });
    close();
    // Yerel API'nin anahtarı kaydettikten sonra üretilir; pencere bunun için açık kalır.
    if (local) putErp({ site: r.id });
  };
  const remove = () => set({ dialog: { ask: t("erpRemoveAsk", value.name), text: t("erpRemoveText"), actions: [
    { label: t("remove"), run: () => (set({ dialog: null }), void changeErp("erp.remove", { id: e.id }).then((r) => r && close())) },
    { label: t("cancel"), main: true, run: () => set({ dialog: null }) },
  ] } });
  const text = (f: "url" | "user" | "database" | "company" | "group" | "operation" | "warehouse", label: Text, hint = "", full = false) => (
    <label className={full ? "full" : ""}>{t(label)}<input className="text" spellCheck={false} value={s[f]} placeholder={hint} title={hint || undefined} onChange={(x) => setup({ [f]: x.target.value })} /></label>
  );
  const hello = result && result !== "busy" ? result.hello : undefined;
  return (
    <form className="record-side" onSubmit={(x) => (x.preventDefault(), void save())} aria-label={value.name || t("newErp")}>
      <header><h2>{e.id ? value.name : t("newErp")}</h2>{!!e.id && <small>{t(`ek_${k}`)}</small>}<Close close={close} /></header>
      <div className="scroll">
        <div className="form">
          <label className="full">{t("kind")}<select data-focus value={k} disabled={!!e.id} onChange={(x) => (setSecret(undefined), setup({ ...SETUP, kind: x.target.value as Kind }))}>{KINDS.map((k) => <option key={k} value={k}>{t(`ek_${k}`)}</option>)}</select></label>
          <p className="note full">{t(`ek_${k}Text`)}</p>
          {UNTRIED.includes(k) && <p className="problem full"><Icon name="warn" size={16} /><span>{t("erpUntried", brand)}</span></p>}
          <label className="full">{t("name")}<input className="text" value={e.name} placeholder={BRAND[k]} onChange={(x) => put({ name: x.target.value })} /></label>
          <div className="full"><Check on={e.on} label={t("erpOn")} onChange={(on) => put({ on })} /></div>
        </div>
        {k === "rest" ? <Local e={value} status={status} network={e.network} setNetwork={(network) => put({ network })} /> : (
          <>
            <h3>{t("linkTitle")}</h3>
            <div className="form">
              {k === "folder" && (
                <>
                  <label className="full">{t("lkFolder")}<span className="with-button"><input className="text" spellCheck={false} value={s.folder} placeholder={t("lkFolderHint")} onChange={(x) => setup({ folder: x.target.value })} /><button type="button" onClick={(x) => (x.preventDefault(), void chooseFolder().then((folder) => folder && setup({ folder })))}>{t("lkChoose")}</button></span></label>
                  <p className="note full">{t("erpFolderText")} {t("erpFormatText")} <a className="link" href={how()} target="_blank" rel="noreferrer">{t("restHow")}</a></p>
                  <div className="full field-choice"><span>{t("erpFormat")}</span><Choice value={s.format} label={t("erpFormat")} options={[["json", "JSON"], ["xml", "XML"], ["csv", "CSV"]]} onChange={(format) => setup({ format })} /></div>
                </>
              )}
              {api && (
                <>
                  {text("url", "erpUrl", { erpnext: "https://erp.example.com", odoo: "https://odoo.example.com", fulcrum: "https://api.fulcrumpro.com" }[k as "odoo"], true)}
                  {k === "erpnext" && text("user", "erpUser", "", true)}
                  <label className="full">{t(k === "erpnext" ? "erpSecretNext" : k === "odoo" ? "erpKeyOdoo" : "erpToken")}<input className="text" type="password" autoComplete="new-password" value={secret ?? ""} placeholder={status?.has_secret && secret === undefined ? `•••••• (${t("lkKept")})` : ""} onChange={(x) => (turn.current++, setResult(null), setSecret(x.target.value))} /></label>
                  <p className="note full">{t("erpVault")}</p>
                  {k === "odoo" && text("database", "erpDatabase", t("erpDatabaseHint"))}
                  {k !== "fulcrum" && text("company", "erpCompany", t("erpCompanyHint"), k === "erpnext")}
                  {text("operation", "erpOperation", t("erpOperationHint"), true)}
                  <p className="note full">{t("erpOperationText")}</p>
                </>
              )}
              {api && <div className="full"><Check on={s.stock} label={t("erpStock")} onChange={(stock) => setup({ stock })} /></div>}
              {api && s.stock && k !== "fulcrum" && <>{text("group", k === "odoo" ? "erpGroupOdoo" : "erpGroupNext")}{text("warehouse", "erpWarehouse", t("erpWarehouseHint"))}</>}
              <div className="full tested">
                <button type="button" disabled={result === "busy" || (k === "folder" ? !s.folder.trim() : k !== "fulcrum" && !s.url.trim())} onClick={() => void test()}>{t(result === "busy" ? "lkTesting" : "lkTest")}</button>
                {result && result !== "busy" && (result.bad ? <p className="problem" role="alert"><Icon name="warn" size={16} />{result.bad}</p> : hello && (
                  <div role="status">
                    {k === "folder" ? <><p className="good"><Icon name="check" size={16} />{t("erpFolderGood", hello.waiting ?? 0)}</p><code className="path">{hello.in}</code></> : (
                      <><p className="good"><Icon name="check" size={16} />{hello.user ? t("erpGoodAs", [hello.user, hello.version].filter(Boolean).join(", ")) : t("erpGood")}</p><p className="note">{t("erpSaw", hello.orders ?? 0)}{typeof hello.sheets === "number" && ` ${t("erpSawSheets", hello.sheets)}`}</p></>
                    )}
                  </div>
                ))}
              </div>
              {api && <label>{t("erpEvery")}<NumberField integer min={1} max={1440} value={e.every} suffix={t("minutesUnit")} label={t("erpEvery")} onChange={(v) => v !== null && put({ every: v })} /></label>}
            </div>
          </>
        )}
        <h3>{t("erpWriting")}</h3>
        <Check on={e.write} label={t("erpWrite")} hint={t("erpWriteText")} onChange={(write) => put({ write })} />
        {k === "erpnext" && <Check on={s.submit} label={t("erpSubmitNext")} hint={t("erpSubmitNextText")} onChange={(submit) => setup({ submit })} />}
        {k === "odoo" && <Check on={s.submit} label={t("erpSubmitOdoo")} hint={t("erpSubmitOdooText")} onChange={(submit) => setup({ submit })} />}
        {k === "fulcrum" && <Check on={s.submit} label={t("erpSubmitFulcrum")} hint={t("erpSubmitFulcrumText")} onChange={(submit) => setup({ submit })} />}
        <Check on={e.attach} label={t("erpAttach")} onChange={(attach) => put({ attach })} />
        {!api && <Check on={e.all} label={t("erpAll")} onChange={(all) => put({ all })} />}
        <div className="form">
          <label>{t("erpHold")}<NumberField integer min={0} max={1440} value={e.hold} suffix={t("minutesUnit")} label={t("erpHold")} onChange={(v) => v !== null && put({ hold: v })} /></label>
          <p className="note full">{t("erpHoldText")}</p>
        </div>
      </div>
      <footer>
        {!!e.id && <button type="button" className="quiet" onClick={remove}>{t("remove")}</button>}
        <button className="main" disabled={!changed || busy || !name}>{t("save")}</button>
      </footer>
    </form>
  );
}

/** Yerel API: anahtar, adresler ve ağa açma. Anahtar yalnız üretildiği an görünür. */
function Local({ e, status, network, setNetwork }: { e: Erp; status?: Site["status"]; network: boolean; setNetwork: (v: boolean) => void }) {
  const { rest } = useErp();
  const [key, setKey] = useState<string | null>(null);
  const make = () => void changeErp<string>("erp.key", { id: e.id }).then((k) => typeof k === "string" && setKey(k));
  const copy = (s: string) => void navigator.clipboard.writeText(s).then(() => notify({ message: t("restCopied"), good: true }), (x) => notify(failure(x)));
  return (
    <>
      <h3>{t("restTitle")}</h3>
      <Check on={network} label={t("restNetwork")} hint={t("restNetworkText")} onChange={setNetwork} />
      {!e.id ? <p className="note">{t("restSaveFirst")}</p> : (
        <div className="tested">
          {key ? (
            <div className="trust" role="status"><p>{t("restShown")}</p><code>{key}</code><button type="button" onClick={() => copy(key)}><Icon name="copy" size={16} />{t("restCopy")}</button></div>
          ) : (
            <><p className="note">{t(status?.has_key ? "restHasKey" : "restNoKey")}</p><button type="button" title={status?.has_key ? t("restAgainText") : undefined} onClick={make}>{t(status?.has_key ? "restAgain" : "restMake")}</button>{status?.has_key && <p className="note">{t("restAgainText")}</p>}</>
          )}
        </div>
      )}
      {!!e.id && rest.running && !!rest.links?.length && (
        <div className="rest-links"><span className="note">{t("restLinks")}</span>{rest.links.map((l) => <code key={l} className="path">{l}</code>)}{e.network && rest.print && <><span className="note">{t("restPrint")}</span><code className="path">{rest.print}</code></>}</div>
      )}
      <p className="links"><a className="link" href={how()} target="_blank" rel="noreferrer">{t("restHow")}</a></p>
    </>
  );
}

// ---------------------------------------------------------------- giden sonuçlar

const CHIP: Partial<Record<LetterState, string>> = { sent: "done", hand: "done", failed: "late", dry: "halt" };
const letterState = (l: Letter) => t(l.state === "ready" && l.taken ? "lt_taken" : `lt_${l.state}`);
const open = (l: Letter) => l.state === "failed" || l.state === "dry" || l.state === "waiting" || l.state === "ready";

function Letters({ site }: { site: Site }) {
  const { turn } = useErp();
  const [rows, setRows] = useState<Letter[] | null>(null), [shown, setShown] = useState<number | null>(null);
  useEffect(() => {
    let live = true;
    call<Letter[]>("erp.letters", { erp: site.id }).then((r) => live && setRows(r), (x) => live && notify(failure(x)));
    return () => void (live = false);
  }, [site.id, turn]);
  const decide = async (name: "erp.send" | "erp.hand", ids: number[]) => {
    try {
      setRows(await call<Letter[]>(name, { erp: site.id, ids }));
      void loadErp();
    } catch (x) {
      notify(failure(x));
    }
  };
  if (!rows) return <div className="scroll" />;
  if (!rows.length) return <div className="none"><h2>{t("noLetters")}</h2><p>{t("noLettersText")}</p></div>;
  const dry = rows.filter((r) => r.state === "dry").map((r) => r.id), own = rows.find((r) => r.id === shown);
  const ask = () => set({ dialog: { ask: t("letterSendAsk", dry.length), text: t("letterSendText"), actions: [
    { label: t("letterSend"), run: () => (set({ dialog: null }), void decide("erp.send", dry)) },
    { label: t("cancel"), main: true, run: () => set({ dialog: null }) },
  ] } });
  return (
    <>
      <div className="scroll">
        {!site.write && <p className="note page-note">{t("letterDry")}</p>}
        {dry.length > 1 && <p className="bulk"><button onClick={ask}>{t("letterSendAll")}</button></p>}
        <table className="grid log">
          <thead><tr><th>{t("numberLabel")}</th><th>{t("erpEvent")}</th><th className="minor">{t("project")}</th><th className="minor">{t("logWhen")}</th><th>{t("logState")}</th></tr></thead>
          <tbody>
            {rows.map((l) => (
              <tr key={l.id} className={l.id === shown ? "on" : l.state === "cancelled" ? "off" : ""} onClick={() => setShown(l.id)}>
                <td><button className="link" onClick={() => setShown(l.id)}>{l.number}</button></td>
                <td>{eventText(l.kind)}{l.kind === "cut" && l.good !== null && <small className="under">{[t("erpGoods", l.good), l.scrap ? t("erpScraps", l.scrap) : ""].filter(Boolean).join(", ")}</small>}</td>
                <td className="minor long" title={l.project}>{l.project}</td><td className="minor">{when(l.ended ?? l.at)}</td>
                <td className="why"><span className={`state ${CHIP[l.state] ?? ""}`}>{letterState(l)}</span>{l.draft && l.state === "sent" && <span className="state halt">{t("erpDraft")}</span>}{!!l.names?.length && <small className="under">{l.names.join(", ")}</small>}{l.state === "failed" && l.message && <p className="problem">{l.message}</p>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {own && <LetterSide key={`${own.id}${own.state}`} letter={own} decide={decide} close={() => setShown(null)} />}
    </>
  );
}

/** Bir sonucun ERP'ye yazdıkları; deneme kipinde yazacakları. */
function LetterSide({ letter: l, decide, close }: { letter: Letter; decide: (name: "erp.send" | "erp.hand", ids: number[]) => Promise<void>; close: () => void }) {
  const [full, setFull] = useState<LetterFull | null>(null);
  useEffect(() => {
    let live = true;
    call<LetterFull>("erp.letter", { id: l.id }).then((r) => live && setFull(r), (x) => live && notify(failure(x)));
    return () => void (live = false);
  }, [l.id, l.state]);
  const hand = () => set({ dialog: { ask: t("letterHandAsk", l.number), text: t("letterHandText"), actions: [
    { label: t("letterHand"), main: true, run: () => (set({ dialog: null }), void decide("erp.hand", [l.id])) },
    { label: t("cancel"), run: () => set({ dialog: null }) },
  ] } });
  const what = (w: string) => t(`wh_${w}` as Text);
  return (
    <aside className="record-side letter" aria-label={l.number}>
      <header><h2>{l.number}</h2><small>{eventText(l.kind)} · {letterState(l)}</small><Close close={close} /></header>
      <div className="scroll">
        {l.message && l.state !== "sent" && <p className="problem"><Icon name="warn" size={16} />{l.message}</p>}
        {full?.manual?.map((m, i) => <p key={i} className="problem"><Icon name="warn" size={16} /><span><b>{m.name}</b>: {t(`why_${m.why}` as Text)}</span></p>)}
        {full && (
          <>
            <h3>{t(l.state === "dry" ? "letterPlan" : "letterSteps")}</h3>
            {!full.steps.length ? <p className="note">{t("letterNoSteps")}</p> : (
              <ol className="steps">{full.steps.map((s) => <li key={s.key}><b>{what(s.what)}</b> <small>{s.target}</small>{gist(s.what, s.body) && <p>{gist(s.what, s.body)}</p>}<details><summary>{t("letterRaw")}</summary><pre>{JSON.stringify(s.body, null, 2)}</pre></details></li>)}</ol>
            )}
          </>
        )}
      </div>
      {open(l) && !(l.state === "ready" && l.taken) && (
        <footer>
          <button type="button" className="quiet" onClick={hand}>{t("letterHand")}</button>
          {(l.state === "failed" || l.state === "dry") && <button type="button" className="main" onClick={() => void decide("erp.send", [l.id])}>{t(l.state === "failed" ? "letterAgain" : "letterSend")}</button>}
        </footer>
      )}
    </aside>
  );
}

// ---------------------------------------------------------------- malzeme eşleme

const mapped = (m: MapValue) => [[m.material, m.grade].filter(Boolean).join(" "), m.thickness ? `${len(m.thickness)} ${unitName()}` : "", m.width && m.height ? size([m.width, m.height]) : ""].filter(Boolean).join(" · ");

function Mapping({ site }: { site: Site }) {
  const { turn } = useErp();
  const [rows, setRows] = useState<MapRow[] | null>(null), [code, setCode] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    call<MapRow[]>("erp.map", { id: site.id }).then((r) => live && setRows(r), (x) => live && notify(failure(x)));
    return () => void (live = false);
  }, [site.id, turn]);
  if (!rows) return <div className="scroll" />;
  if (!rows.length) return <div className="none"><h2>{t("noMap")}</h2><p>{t("noMapText")}</p></div>;
  const own = rows.find((r) => r.code === code);
  return (
    <>
      <div className="scroll">
        <p className="note page-note">{t("mapText")}</p>
        <table className="grid log">
          <thead><tr><th>{t("mapCode")}</th><th>{t("mapOurs")}</th><th className="minor">{t("mapUses")}</th></tr></thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.code} className={r.code === code ? "on" : ""} onClick={() => setCode(r.code)}>
                <td className="long"><button className="link" onClick={() => setCode(r.code)}>{r.code}</button>{r.map.name && r.map.name !== r.code && <small className="under">{r.map.name}</small>}</td>
                <td className="why">{!r.map.set ? <span className="state late">{t("mapOpen")}</span> : r.map.skip ? <span className="state">{t("mapSkipped")}</span> : mapped(r.map)}
                  {r.map.set && !r.map.skip && !!r.sheets && (r.one === null ? <p className="problem">{t("mapStuck", r.map.unit)}</p> : r.one !== 1 && <small className="under">{t("mapOne", num(r.one, 3), r.map.unit)}</small>)}</td>
                <td className="minor">{[r.parts ? t("mapParts", r.parts) : "", r.sheets ? t("mapSheets", r.sheets) : ""].filter(Boolean).join(", ")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {own && <MapForm key={own.code} row={own} site={site.id} done={(r) => (setRows(r), setCode(r.find((x) => !x.map.set)?.code ?? null))} close={() => setCode(null)} />}
    </>
  );
}

function MapForm({ row, site, done, close }: { row: MapRow; site: number; done: (rows: MapRow[]) => void; close: () => void }) {
  const { boot } = useApp();
  const { stocks } = useShop();
  // Ölçü ve birim ERP'nin yazdığından, kalanı addan tahmin edilir; kullanıcı kaydedene kadar geçerli değildir.
  const guess = !row.map.set && row.guess && (row.guess.material || row.guess.thickness) ? row.guess : null;
  const [m, setM] = useState<MapValue>(guess ? { ...row.map, material: guess.material, grade: guess.grade, thickness: guess.thickness, width: row.map.width || guess.width, height: row.map.height || guess.height } : row.map);
  const put = (p: Partial<MapValue>) => setM((m) => ({ ...m, ...p }));
  const materials = [...new Set([...boot!.settings.materials.map((x) => x.name), ...stocks.map((x) => x.material)])].filter(Boolean);
  const save = async () => {
    try {
      done(await call<MapRow[]>("erp.map.set", { id: site, code: row.code, map: { ...m, set: true } }));
      void loadErp();
      void refresh();
    } catch (x) {
      notify(failure(x));
    }
  };
  return (
    <form className="record-side" onSubmit={(e) => (e.preventDefault(), void save())} aria-label={row.code}>
      <header><h2>{row.code}</h2><small title={row.map.name}>{row.map.name !== row.code && row.map.name}</small><Close close={close} /></header>
      <div className="scroll">
        {guess && <p className="problem"><Icon name="warn" size={16} />{t("mapGuess")}</p>}
        <Check on={m.skip} label={t("mapSkip")} onChange={(skip) => put({ skip })} />
        {!m.skip && (
          <div className="form">
            <label>{t("material")}<input className="text" data-focus list="erp-materials" value={m.material} onChange={(e) => put({ material: e.target.value })} /><datalist id="erp-materials">{materials.map((x) => <option key={x} value={x} />)}</datalist></label>
            <label>{t("grade")}<input className="text" value={m.grade} onChange={(e) => put({ grade: e.target.value })} /></label>
            <label className="full">{t("thickness")}<NumberField length empty min={0} max={1000} value={m.thickness || null} label={t("thickness")} onChange={(v) => put({ thickness: v ?? 0 })} /></label>
            {!!row.sheets && (
              <>
                <h3 className="full">{t("mapSize")}</h3>
                <label>{t("width")}<NumberField length empty min={0} max={1e6} value={m.width || null} label={t("width")} onChange={(v) => put({ width: v ?? 0 })} /></label>
                <label>{t("height")}<NumberField length empty min={0} max={1e6} value={m.height || null} label={t("height")} onChange={(v) => put({ height: v ?? 0 })} /></label>
                {m.unit && <><label className="full">{t("mapPer", m.unit)}<NumberField empty min={0} max={1e9} digits={3} value={m.per || null} placeholder={row.known_unit ? t("mapPerHint") : ""} label={t("mapPer", m.unit)} onChange={(v) => put({ per: v ?? 0 })} /></label><p className="note full">{row.known_unit ? t("mapPerText") : t("mapUnitText", m.unit)}</p></>}
              </>
            )}
          </div>
        )}
      </div>
      <footer><button className="main" disabled={!m.skip && (!m.material.trim() || !m.thickness)}>{t("save")}</button></footer>
    </form>
  );
}

// ---------------------------------------------------------------- günlük

function Log({ site }: { site: Site }) {
  const { turn } = useErp();
  const [rows, setRows] = useState<LogRow[] | null>(null);
  useEffect(() => {
    let live = true;
    call<LogRow[]>("erp.log", { id: site.id }).then((r) => live && setRows(r), (x) => live && notify(failure(x)));
    return () => void (live = false);
  }, [site.id, turn]);
  if (!rows) return <div className="scroll" />;
  if (!rows.length) return <div className="none"><h2>{t("noErpLog")}</h2><p>{t("noErpLogText")}</p></div>;
  return (
    <div className="scroll">
      <ul className="erp-log">{rows.map((r, i) => <li key={i} className={r.bad ? "bad" : ""}><time>{when(r.at)}</time><span>{r.bad && <Icon name="warn" size={14} />}{logText(r)}</span></li>)}</ul>
    </div>
  );
}
