import { useEffect, useMemo, useState } from "react";
import { call, failure, web } from "../api";
import { sheetsOf } from "../canvas/build";
import { hasPath } from "../cam";
import { date, t } from "../i18n";
import { CONTENTS, type Contents, linked, loadLinks, machineName, openLinks, sending, useLinks } from "../links";
import { ContentsPick, contentsOf, stateText } from "../pages/Machines";
import { refresh } from "../shop";
import { notify, set, show, useApp } from "../store";
import type { Boot, Failure, View } from "../types";
import { Check, Icon, Modal, Row } from "../ui";
import { saveOutput, today } from "./Export";

const close = () => set({ dialog: null });
interface Look { program: number; number: string; project: string; cut: boolean; name?: string; revision?: number; size?: number; sent?: string | null; old?: string[]; error?: Failure }

/** Yayımlanan plakaları makineye yollar. Yayımlanmamış plaka seçilirse önce yayımlanır. */
export function SendMachineDialog({ programs }: { programs?: number[] }) {
  const { view, sheet } = useApp();
  const { machines, active } = useLinks();
  const v = view!;
  const own = useMemo(() => programs ?? v.released.flatMap((r) => (r.program ? [r.program] : [])), [programs, v]);
  const fresh = useMemo(() => (programs || !v.result || v.stale || v.running ? [] : sheetsOf(v).filter((s) => !s.released)), [programs, v]);
  // Şeritte önce yeni, sonra yayımlanmış plakalar durur; plaka seçiliyken yalnız o işaretli açılır.
  const only = programs || sheet === null ? null : sheetsOf(v)[sheet];
  const [to, setTo] = useState(active);
  const [chosen, setChosen] = useState<Set<number>>(() => new Set(only ? (only.released?.program ? [only.released.program] : []) : own));
  const [news, setNews] = useState<Set<string>>(() => new Set(only && !only.released ? [only.key] : []));
  const [rows, setRows] = useState<Look[] | null>(null);
  const [accepted, setAccepted] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const m = machines.find((x) => x.id === to) ?? machines.find((x) => x.id === active) ?? machines[0];
  useEffect(() => void loadLinks(), []);
  useEffect(() => {
    if (!m) return;
    let live = true;
    setRows(null);
    setError(null);
    call<Look[]>("send.preview", { programs: own, machine: m.id }).then((r) => {
      if (!live) return;
      setRows(r);
      // Kesilmiş veya bu hâliyle gönderilmiş plaka kendiliğinden işaretli gelmez.
      if (!programs && !only) setChosen((c) => new Set(r.filter((x) => c.has(x.program) && !x.cut && !x.sent).map((x) => x.program)));
    }, (e) => live && setError(failure(e)));
    return () => void (live = false);
  }, [m?.id, own.join()]);
  if (!m) return null;
  const list = rows?.filter((r) => chosen.has(r.program)) ?? [];
  const first = list.some((r) => r.error?.code === "CamFirst"), broken = (r: Look) => !!r.error && r.error.code !== "CamFirst";
  const good = list.filter((r) => !broken(r)), n = good.length + news.size;
  const ready = linked(m.link) && !!rows && n > 0 && (!first || accepted) && !busy;
  const go = async () => {
    setBusy(true);
    setError(null);
    try {
      const ids = good.map((r) => r.program);
      if (news.size) {
        const before = new Set(v.released.map((r) => r.id));
        const next = await call<View>("sheet.release", { sheets: [...news] });
        show(next);
        void refresh();
        const made = next.released.filter((r) => !before.has(r.id)).flatMap((r) => (r.program ? [r.program] : []));
        ids.push(...made);
        setNews(new Set());
        setChosen((c) => new Set([...c, ...made]));
        // Yayımlanan plakanın dosyası üretilemiyorsa pencere açık kalır ve nedeni satırında görünür.
        const looks = await call<Look[]>("send.preview", { programs: made, machine: m.id });
        if (looks.some((x) => x.error && !(x.error.code === "CamFirst" && accepted))) return;
      }
      if (await sending("send.start", { programs: ids, machine: m.id, accept: accepted })) {
        // Onay arka uçta saklandı; ekrandaki ayar da onu bilsin.
        if (accepted) void call<Boot>("boot").then((boot) => set({ boot }));
        close();
      }
    } catch (e) {
      setError(failure(e));
    } finally {
      setBusy(false);
    }
  };
  const flip = <T,>(all: Set<T>, x: T) => new Set(all.has(x) ? [...all].filter((y) => y !== x) : [...all, x]);
  return (
    <Modal className="send" title={t("sendMachine")} close={close}>
      <Row label={t("sendTo")}><select value={m.id} aria-label={t("sendTo")} data-focus onChange={(e) => (setTo(+e.target.value), setAccepted(false))}>{machines.map((x) => <option key={x.id} value={x.id}>{machineName(x)}</option>)}</select></Row>
      {!linked(m.link) && <p className="problem"><Icon name="warn" size={16} /><span>{t("noLinkYet", machineName(m))}<button className="link" onClick={() => openLinks("machines", m.id)}>{t("setLink")}</button></span></p>}
      {!own.length && !fresh.length ? <p className="note">{t("nothingToSend")}</p> : (
        <ul className="options-list send-list">
          {rows?.map((r) => (
            <li key={r.program}>
              <label>
                <input type="checkbox" checked={chosen.has(r.program) && !broken(r)} disabled={broken(r)} onChange={() => setChosen(flip(chosen, r.program))} />
                <span>
                  <b>{r.number}{r.name && <> → {r.name}</>}</b>
                  <small>{[programs && r.project, r.revision && r.revision > 1 && t("revisionShort", r.revision), r.cut && t("alreadyCut"), r.sent && t("sentBefore", date(r.sent.slice(0, 16)))].filter(Boolean).join(" · ")}</small>
                  {!!r.old?.length && <small className="warn">{t("oldThere", r.old.join(", "))}</small>}
                  {broken(r) && <small className="warn">{r.error!.message}</small>}
                </span>
              </label>
            </li>
          ))}
          {fresh.map((s, i) => (
            <li key={s.key}><label><input type="checkbox" checked={news.has(s.key)} onChange={() => setNews(flip(news, s.key))} /><span><b>{t("sheet")} {i + 1}</b><small>{t("notReleased")}</small></span></label></li>
          ))}
        </ul>
      )}
      {first && (
        <section className="missing">
          <p><Icon name="warn" size={16} /><b>{t("firstTitle")}</b></p>
          <p className="note">{t("firstText")}</p>
          <ol>{t(["router", "knife"].includes(m.kind) ? "firstTool" : "firstList").split("\n").map((x) => <li key={x}>{x}</li>)}</ol>
          <Check on={accepted} label={t("firstAccept")} onChange={setAccepted} />
        </section>
      )}
      {error && <p className="problem" role="alert"><Icon name="warn" size={16} />{error.message}</p>}
      <p className="note">{t("machinesText")}</p>
      <footer><button onClick={close}>{t("cancel")}</button><button className="main" disabled={!ready} onClick={() => void go()}><Icon name="send" size={16} />{t(news.size ? "releaseAndSend" : "sendCount", n)}</button></footer>
    </Modal>
  );
}

/** Ortağa tek ZIP: klasörüne veya sunucusuna, e-posta taslağına ya da dosyaya. */
export function SendPartnerDialog() {
  const { view } = useApp();
  const { targets } = useLinks();
  const v = view!, partners = targets.filter((x) => x.use === "partner");
  const [to, setTo] = useState(partners[0]?.id ?? 0);
  const [contents, setContents] = useState<Contents>(CONTENTS);
  const [zip, setZip] = useState("");
  const [sign, setSign] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const target = partners.find((x) => x.id === to), stale = v.stale && !!v.result, released = v.released.length;
  const plates = stale ? released : released + (v.result?.layout.sheets.length ?? 0);
  // Eski yerleşimin plakaları pakete girmez; belgelerde yayımlanmışlar öndedir.
  const args = { date: today(), number: "", ...(stale && { stale_ok: true, sheets: v.released.map((_, i) => i) }) };
  const attempt = async (f: () => Promise<boolean>) => {
    setBusy(true);
    setError(null);
    try {
      if (await f()) close();
    } catch (e) {
      setError(failure(e));
    }
    setBusy(false);
  };
  const empty = !target && !(["dxf", "pdf", "parts", "drawings", "labels", "nc"] as const).some((k) => contents[k]);
  const ready = plates > 0 && !busy;
  return (
    <Modal className="send" title={t("sendPartner")} close={close}>
      {!web && <Row label={t("sendTo")}><select value={to} aria-label={t("sendTo")} data-focus onChange={(e) => setTo(+e.target.value)}>{partners.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}<option value={0}>{t("toFile")}</option></select></Row>}
      {target ? (
        <p className="facts">{t("contents")}: {contentsOf(target.contents)}. <button className="link" onClick={() => openLinks("targets", target.id)}>{t("editTarget")}</button></p>
      ) : (
        <>
          <h3>{t("contents")}</h3>
          <div className="checks"><ContentsPick value={contents} onChange={setContents} nc={hasPath()} /></div>
          {!web && (
            <>
              <Row label={t("zipLock")}><input className="text" type="password" autoComplete="new-password" aria-label={t("zipLock")} value={zip} onChange={(e) => setZip(e.target.value)} /></Row>
              {zip && <p className="note">{t("zipLockText")}</p>}
              <Check on={sign} label={t("signPackage")} hint={t("signPackageText")} onChange={setSign} />
              {!partners.length && <button className="link" onClick={() => openLinks("targets")}>{t("newPartner")}</button>}
            </>
          )}
        </>
      )}
      {!plates && <p className="problem"><Icon name="warn" size={16} />{t("nothingToSend")}</p>}
      {plates > 0 && stale && <p className="note">{t("replacesNote")}</p>}
      {plates > released && <p className="note">{t("draftSheets")}</p>}
      {error && <p className="problem" role="alert"><Icon name="warn" size={16} />{error.message}</p>}
      <footer>
        <button onClick={close}>{t("cancel")}</button>
        {target && <button className={linked(target.link) ? "" : "main"} disabled={!ready} onClick={() => void attempt(async () => (await call("send.package", { ...args, target: to, mail: true }), notify({ message: t("mailDraftDone"), good: true }), true))}>{t("mailDraft")}</button>}
        {target && linked(target.link) && <button className="main" disabled={!ready} onClick={() => void attempt(() => sending("send.package", { ...args, target: to }))}><Icon name="send" size={16} />{t("send")}</button>}
        {!target && <button className="main" disabled={!ready || empty} onClick={() => void attempt(() => saveOutput(v.name || t("untitled"), "zip", { ...args, format: "package", contents, ...(!web && { zip_password: zip, sign }) }))}><Icon name="save" />{t("savePackage")}</button>}
      </footer>
    </Modal>
  );
}

/** Programın en son nereye gittiği. */
export function SentTo({ program }: { program: number | null }) {
  const { deliveries } = useLinks();
  const d = program === null ? undefined : deliveries.find((x) => x.program === program && x.state !== "cancelled");
  if (!d) return null;
  if (d.state === "failed") return <p className="problem"><Icon name="warn" size={14} /><span>{d.place_name}: {d.message ?? stateText(d)}</span></p>;
  return <p className="facts">{t("sentAt", d.place_name, [stateText(d), date((d.done ?? d.created).slice(0, 16))].join(", "))}</p>;
}
