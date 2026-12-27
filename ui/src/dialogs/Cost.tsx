import { spent } from "../canvas/build";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { call, failure } from "../api";
import { Setting } from "../hints";
import { money, num, percent, t, type Text } from "../i18n";
import { act, actions, notify, set, useApp } from "../store";
import type { Costing, Quote } from "../types";
import { Choice, Icon, Modal, NumberField, Row, TextField } from "../ui";
import { today } from "./Export";

/** `2 sa 05 dk`, `3 dk 20 sn` */
export function clock(seconds: number) {
  const s = Math.round(seconds), h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  const two = (n: number) => String(n).padStart(2, "0");
  return h ? `${h} ${t("hourShort")} ${two(m)} ${t("minuteShort")}` : m ? `${m} ${t("minuteShort")} ${two(s % 60)} ${t("secondsUnit")}` : `${s} ${t("secondsUnit")}`;
}

const MISSING: Record<string, Text> = { price: "c_price", density: "c_density", machine: "c_machine", band: "c_band" };

/** Teklifin koşulları; ayarlardaki varsayılanlar da aynı formu kullanır. */
export function QuoteForm({ value: q, onChange: put, defaults }: { value: Quote; onChange: (x: Partial<Quote>) => void; defaults?: boolean }) {
  const rate = (k: "overhead" | "profit" | "discount" | "vat", label: Text, max = 1000) => (
    <Row label={t(label)}><NumberField max={max} digits={2} suffix="%" value={q[k]} label={t(label)} onChange={(v) => v !== null && put({ [k]: v })} /></Row>
  );
  const long = (k: "delivery" | "payment" | "contact", label: Text) => <Row label={t(label)}><TextField keep value={q[k]} label={t(label)} onChange={(x) => put({ [k]: x })} /></Row>;
  return (
    <>
      {rate("overhead", "overhead")}{rate("profit", "profit")}{rate("discount", "discount", 100)}{rate("vat", "vat", 100)}
      <Row label={t("q_valid")}><NumberField integer max={3650} suffix={t("days")} value={q.valid} label={t("q_valid")} onChange={(valid) => valid !== null && put({ valid })} /></Row>
      <Setting hint="waste" label={t("wasteShare")}>
        <select value={q.waste} aria-label={t("wasteShare")} onChange={(e) => put({ waste: e.target.value as Quote["waste"] })}>
          {(["net", "box", "weight", "job"] as const).map((k) => <option key={k} value={k}>{t(`w_${k}`)}</option>)}
        </select>
      </Setting>
      {!defaults && long("contact", "q_contact")}{long("delivery", "q_delivery")}{long("payment", "q_payment")}
      <label className="area">{t("q_conditions")}<textarea key={q.conditions} defaultValue={q.conditions} rows={3} onBlur={(e) => e.target.value.trim() !== q.conditions && put({ conditions: e.target.value.trim() })} /></label>
    </>
  );
}

/** Maliyet ve teklif: her tutarın hesabı, üstüne gelince veya odaklanınca açılır. */
export function CostDialog({ start = "cost" }: { start?: "cost" | "quote" }) {
  const { view, boot } = useApp();
  const v = view!, s = boot!.settings;
  const [tab, setTab] = useState(start);
  const [data, setData] = useState<Costing | null | undefined>();
  const [tip, setTip] = useState<{ text: string; x: number; y: number; up: boolean } | null>(null);
  const [minutes, setMinutes] = useState<number | null>(null);
  const live = useRef(0), latest = useRef<Quote | null>(null), waiting = useRef(0);
  const close = () => set({ dialog: null });
  useEffect(() => {
    const n = ++live.current;
    call<Costing | null>("cost.get").then((d) => {
      if (n !== live.current) return;
      if (d && waiting.current && latest.current) d.quote = latest.current;
      latest.current = d?.quote ?? null;
      setData(d);
    }, (e) => (notify(failure(e)), setData(null)));
    // Görünüm her kayıttan sonra yenilenir; ayar da kaydedilmiş hâliyle hesaplanır.
  }, [v]);
  const currency = data?.quoted.currency ?? s.currency, cash = (x: number) => money(x, currency);
  const settings = (page: "materials" | "machine" | "cost") => set({ dialog: { settings: page, back: true } });

  /** Tutar ve hesabı. */
  const how = (text: string, children: ReactNode) => {
    const open = (e: { currentTarget: HTMLElement }) => {
      const r = e.currentTarget.getBoundingClientRect();
      setTip({ text, x: Math.min(Math.max(r.right - 320, 12), innerWidth - 340), y: r.top > innerHeight - 140 ? innerHeight - r.top + 6 : r.bottom + 6, up: r.top > innerHeight - 140 });
    };
    if (!text) return children;
    return <span className="how" tabIndex={0} onMouseEnter={open} onFocus={open} onMouseLeave={() => setTip(null)} onBlur={() => setTip(null)}>{children}<span className="sr">{text}</span></span>;
  };

  const quote = data?.quote;
  /** Hızlı yazılan alanlar birbirini ezmesin: her değişiklik en son yazılanın üstüne gelir. */
  const putQuote = async (x: Partial<Quote>) => {
    latest.current = { ...latest.current!, ...x };
    setData((d) => d && { ...d, quote: latest.current! });
    waiting.current++;
    const ok = await act("quote.set", { quote: latest.current });
    waiting.current--;
    return ok;
  };
  const pdf = async () => {
    // Numarasız teklif gönderilmez: sıradaki numara ilk PDF'te verilir.
    if (quote && !quote.number) {
      try {
        const number = await call<string>("doc.quote_number", { date: today() });
        if (!(await putQuote({ number, date: quote.date || today() }))) return;
      } catch (e) {
        return notify(failure(e));
      }
    }
    set({ dialog: "quote-pdf" });
  };
  const c = data?.cost;
  return (
    <Modal close={close} className="cost" label={t("costTitle")}>
      <header>
        <h2>{t("costTitle")}</h2>
        <Choice value={tab} label={t("costTitle")} options={[["cost", t("costTab")], ["quote", t("quoteTab")]]} onChange={setTab} />
        <button className="quiet" onClick={close} title={t("close")} aria-label={t("close")}><Icon name="x" /></button>
      </header>
      {data === undefined ? <p className="center">…</p> : !data || !c || !quote ? <p className="center">{t("costNone")}</p> : (
        <>
          {(v.stale || data.left > 0 || c.missing.length > 0) && (
            <div className="gaps">
              {v.stale && <p className="problem"><Icon name="warn" size={16} />{t("stale")}</p>}
              {data.left > 0 && <p className="problem"><Icon name="warn" size={16} />{t("costLeft", data.left)}</p>}
              {c.missing.map((m) => (
                <p className="problem" key={m}><Icon name="warn" size={16} /><span>{t(MISSING[m] ?? "c_price")} <button className="link" onClick={() => settings(m === "machine" ? "cost" : "materials")}>{t("fixInSettings")}</button></span></p>
              ))}
            </div>
          )}
          {tab === "cost" ? (
            <div className="cost-body">
              <section>
                <p className="note">{t("howHint")}</p>
                <table className="sums">
                  <tbody>{c.lines.map((l, i) => <tr key={`${l.id}${i}`}><th>{l.name}</th><td>{how(l.how, cash(l.amount))}</td></tr>)}</tbody>
                  <tfoot><tr><th>{t("costTotal")}</th><td>{how(c.lines.map((l) => cash(l.amount)).join(" + "), cash(c.total))}</td></tr></tfoot>
                </table>
                <h3>{t("timeTitle")}</h3>
                <table className="sums">
                  <tbody>{c.time.map((l, i) => <tr key={`${l.id}${i}`}><th>{l.name}</th><td>{how(l.how, clock(l.seconds))}</td></tr>)}</tbody>
                  <tfoot><tr><th>{t("total")}</th><td>{clock(c.seconds)}</td></tr></tfoot>
                </table>
                <div className="calibrate">
                  <b>{t("measuredTitle")}</b>
                  <p className="note">{t("measuredText")}{data.row && Math.abs(data.row.factor - 1) > 0.001 && ` ${t("factorNow", num(data.row.factor, 2))}`}</p>
                  <div>
                    <NumberField empty max={100000} suffix={t("minutes")} value={minutes} placeholder={num(c.seconds / 60)} label={t("realTime")} onChange={setMinutes} />
                    <button disabled={!minutes || v.stale} onClick={() => void act("cost.measured", { minutes }).then(async (ok) => {
                      if (!ok) return;
                      setMinutes(null);
                      const settings = (await call<{ settings: typeof s }>("boot")).settings;
                      set({ boot: { ...boot!, settings } });
                      notify({ message: t("calibrated"), good: true });
                    })}>{t("applyMeasured")}</button>
                  </div>
                </div>
              </section>
              <section>
                <h3>{t("areaUse")}</h3>
                <AreaBar text={(mm2) => spent(view!, mm2)} net={c.net} kept={c.kept} waste={c.waste} gross={c.gross} />
                <h3>{t("perPart")}</h3>
                <div className="wide-table">
                  <table>
                    <thead><tr><th>{t("partCol")}</th><th>{t("copies")}</th><th>{t("materialCost")}</th><th>{t("cuttingCost")}</th><th>{t("extraCost")}</th><th>{t("total")}</th><th>{t("unitCost")}</th></tr></thead>
                    <tbody>
                      {c.parts.map((p) => (
                        <tr key={p.id}>
                          <th>{p.name}{p.code && <small>{p.code}</small>}</th><td>{p.count}</td>
                          <td>{how(p.how[0], cash(p.material))}</td><td>{how(p.how[1], cash(p.cutting))}</td><td>{p.extra ? how(p.how[2], cash(p.extra)) : "–"}</td>
                          <td><b>{cash(p.total)}</b></td><td>{cash(p.total / Math.max(p.count, 1))}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            </div>
          ) : (
            <div className="cost-body quote-body">
              <section className="terms">
                <Row label={t("q_number")}><TextField keep value={quote.number} label={t("q_number")} onChange={(number) => void putQuote({ number })} /></Row>
                <Row label={t("q_date")}><input type="date" className="text" value={quote.date || today()} aria-label={t("q_date")} onChange={(e) => void putQuote({ date: e.target.value })} /></Row>
                <QuoteForm value={quote} onChange={(x) => void putQuote(x)} />
                <button className="link" onClick={() => void actions.settings({ ...s, quote: { ...quote, number: "", date: "", contact: "", items: [] } }).then(() => notify({ message: t("quoteSaved"), good: true }))}>{t("quoteDefault")}</button>
              </section>
              <section>
                <div className="wide-table">
                  <table>
                    <thead><tr><th>{t("quoteRows")}</th><th>{t("copies")}</th><th>{t("unitPrice")}</th><th>{t("amount")}</th></tr></thead>
                    <tbody>
                      {data.quoted.rows.map((r, i) => <tr key={i}><th>{r.name}{r.code && <small>{r.code}</small>}</th><td>{num(r.count, 2)}</td><td>{cash(r.price)}</td><td>{how(r.how, cash(r.amount))}</td></tr>)}
                    </tbody>
                  </table>
                </div>
                <h4>{t("quoteItems")}<button className="quiet" title={t("addItem")} aria-label={t("addItem")} onClick={() => void putQuote({ items: [...quote.items, { name: t("itemName"), count: 1, price: 0 }] })}><Icon name="plus" size={14} /></button></h4>
                {quote.items.map((x, i) => {
                  const change = (p: Partial<typeof x>) => void putQuote({ items: quote.items.map((y, j) => (j === i ? { ...y, ...p } : y)) });
                  return (
                    <div className="extra" key={i}>
                      <TextField value={x.name} label={`${t("quoteItems")} ${i + 1}, ${t("name")}`} onChange={(name) => change({ name })} />
                      <NumberField max={1e6} suffix="×" value={x.count} label={`${t("quoteItems")} ${i + 1}, ${t("each")}`} onChange={(count) => count !== null && change({ count })} />
                      <NumberField max={1e9} digits={2} suffix={currency} value={x.price} label={`${t("quoteItems")} ${i + 1}, ${t("price")}`} onChange={(price) => price !== null && change({ price })} />
                      <button className="quiet" title={t("remove")} aria-label={t("remove")} onClick={() => void putQuote({ items: quote.items.filter((_, j) => j !== i) })}><Icon name="x" size={14} /></button>
                    </div>
                  );
                })}
                <table className="sums final">
                  <tbody>{data.quoted.steps.map((l, i) => <tr key={`${l.id}${i}`}><th>{l.name}</th><td>{how(l.how, cash(l.amount))}</td></tr>)}</tbody>
                  <tfoot><tr><th>{t("total")}</th><td>{cash(data.quoted.total)}</td></tr></tfoot>
                </table>
              </section>
            </div>
          )}
          <footer>
            <button className="quiet" onClick={() => settings("cost")}><Icon name="gear" />{t("se_cost")}</button>
            <span className="grow" />
            <button className="main" onClick={() => void pdf()}><Icon name="file" size={16} />{t("quotePdf")}</button>
          </footer>
        </>
      )}
      {tip && <div className="tip" role="tooltip" style={{ left: tip.x, ...(tip.up ? { bottom: tip.y } : { top: tip.y }) }}>{tip.text}</div>}
    </Modal>
  );
}

/** Plakanın ne kadarı parça, artık ve fire oldu? */
function AreaBar({ net, kept, waste, gross, text }: { text: (mm2: number) => string; net: number; kept: number; waste: number; gross: number }) {
  const all = [["net", net], ["kept", kept], ["wasteName", waste]] as const;
  return (
    <figure className="area-bar">
      <div>{all.map(([k, v]) => <span key={k} className={k} style={{ flexGrow: v / Math.max(gross, 1) }} />)}</div>
      <figcaption>{all.map(([k, v]) => <span key={k}><i className={k} />{t(k)} {percent(v / Math.max(gross, 1))} <small>{text(v)}</small></span>)}</figcaption>
    </figure>
  );
}
