import { type ReactNode, useEffect, useState } from "react";
import { desktop } from "../api";
import { getLanguage, num, t } from "../i18n";
import { actions, useApp } from "../store";
import { check, install, LINKS, visit } from "../update";
import { Check, Icon } from "../ui";

/** Parçaları iç içe geçmiş plaka: uygulamanın simgesiyle aynı çizim. */
export const Logo = ({ size = 56 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 26 26" aria-hidden className="logo">
    <path d="M2 2h22v22H2z" /><path d="M6 6h9v4h-5v5H6zM20 20h-9v-4h5v-5h4z" />
  </svg>
);

export const Link = ({ to, children }: { to: string; children: ReactNode }) => (
  <a href={to} target="_blank" rel="noopener" onClick={(e) => (e.preventDefault(), visit(to))}>{children}</a>
);

export const Powered = () => <span className="powered">Powered by <Link to={LINKS.site}>Ubden®</Link></span>;

/** `**kalın**` ve `[yazı](adres)`; başka hiçbir biçim yorumlanmaz. */
function Inline({ text }: { text: string }) {
  return text.split(/(\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\))/).map((x, i) => {
    const link = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(x);
    return link ? <Link key={i} to={link[2]!}>{link[1]}</Link> : x.startsWith("**") ? <b key={i}>{x.slice(2, -2)}</b> : x;
  });
}

/** Koşullar ve sürüm notları için küçük Markdown gösterici: başlık, paragraf, liste. */
export function Prose({ text }: { text: string }) {
  const blocks = text.replaceAll("\r", "").split(/\n{2,}|\n(?=#|[-*] )/).map((b) => b.trim()).filter(Boolean);
  return (
    <div className="prose">
      {blocks.map((b, i) => {
        const line = b.replaceAll("\n", " ");
        if (/^#{1,6} /.test(b)) return <h4 key={i}><Inline text={line.replace(/^#+ /, "")} /></h4>;
        if (/^[-*] /.test(b)) return <p key={i} className="item"><Inline text={line.slice(2)} /></p>;
        return <p key={i}><Inline text={line} /></p>;
      })}
    </div>
  );
}

type Paper = "terms" | "licenceFull" | "notices";
const PAPERS: Record<Paper, () => Promise<{ default: string }>> = {
  terms: () => (getLanguage() === "en" ? import("../../../docs/TERMS.md?raw") : import("../../../docs/KULLANIM-KOSULLARI.md?raw")),
  licenceFull: () => import("../../../LICENSE?raw"),
  notices: () => import("../../../THIRD_PARTY_NOTICES.md?raw"),
};

function Reader({ paper, back }: { paper: Paper; back: () => void }) {
  const [text, setText] = useState("");
  useEffect(() => void PAPERS[paper]().then((m) => setText(m.default)), [paper]);
  return (
    <>
      <button className="link" onClick={back}><Icon name="back" size={14} />{t("se_about")}</button>
      <h4>{t(paper)}</h4>
      {paper === "terms" ? <Prose text={text.replace(/^# .*\n/, "")} /> : <pre className="paper">{text}</pre>}
    </>
  );
}

function Updates() {
  const { boot, update: u, byStore } = useApp();
  const s = boot!.settings;
  if (byStore) return <section className="updates"><h4>{t("updates")}</h4><p>{t("updateStore")}</p></section>;
  return (
    <section className="updates" aria-live="polite">
      <h4>{t("updates")}{u?.state !== "new" && <button className="link" disabled={u?.state === "busy"} onClick={() => void check()}>{t(u?.state === "busy" ? "updateBusy" : "updateNow")}</button>}</h4>
      {u?.state === "latest" && <p className="good"><Icon name="check" size={16} />{t("updateNone")}</p>}
      {u?.state === "none" && <p>{t("updateNoRelease")}</p>}
      {u?.state === "failed" && <><p className="bad">{u.text}</p><p><Link to={LINKS.latest}>{t("updatePage")}</Link></p></>}
      {u?.state === "new" && (
        <div className="fresh">
          <b>{t("updateNew", u.release.version)}</b>
          {u.release.notes && <Prose text={u.release.notes} />}
          {u.progress !== undefined ? (
            <><progress value={u.progress} aria-label={t("updateGet")} /><small>{u.progress < 1 ? t("updateLoading", Math.round(u.progress * 100)) : t("updateStarting")}</small></>
          ) : u.release.size ? (
            <button className="main" onClick={install}>{t("updateGet")}<small>{t("updateSize", num(u.release.size / 1e6, 0))}</small></button>
          ) : (
            <button className="main" onClick={() => visit(LINKS.latest)}>{t("updatePage")}</button>
          )}
        </div>
      )}
      <Check on={!!s.updates} label={t("updateAuto")} hint={t("updateAutoText")} onChange={(updates) => void actions.settings({ ...s, updates })} />
    </section>
  );
}

export function AboutPage() {
  const { boot } = useApp();
  const [paper, setPaper] = useState<Paper | null>(null);
  if (paper) return <Reader paper={paper} back={() => setPaper(null)} />;
  return (
    <>
      <div className="hero">
        <Logo />
        <div>
          <h2>SmartNestPro</h2>
          <p>{t("versionOf", boot!.version)}</p>
          <Powered />
        </div>
      </div>
      <p>{t("aboutLead")}</p>
      <div className="contacts">
        {([["linkSite", LINKS.site, "www.ubden.com"], ["linkMail", LINKS.mail, "support@ubden.com"], ["linkProduct", LINKS.product, "SmartNestPro"], ["linkCode", LINKS.code, "github.com/ubden/smartnestpro"]] as const).map(([label, to, text]) => (
          <span key={label}><small>{t(label)}</small><Link to={to}>{text}</Link></span>
        ))}
      </div>
      {desktop && <Updates />}
      <h4>{t("licence")}</h4>
      <p>{t("licenceText")}</p>
      <p className="warned"><Icon name="warn" size={16} />{t("safety")}</p>
      <p className="papers">{(["terms", "licenceFull", "notices"] as const).map((p) => <button key={p} className="link" onClick={() => setPaper(p)}>{t(p)}</button>)}</p>
      <p className="note">{t("copyright")} {t("engines")}: {boot!.engines.join(", ")}.</p>
    </>
  );
}

/** İlk açılıştan sonra bir kez sorulur; yanıtlanana kadar internete çıkılmaz. */
export function UpdateAsk() {
  const { boot } = useApp();
  const s = boot!.settings;
  const answer = (updates: boolean) => void actions.settings({ ...s, updates }).then(() => (updates ? check(true) : undefined));
  return (
    <div className="ask-bar" role="region" aria-label={t("updates")}>
      <p>{t("updateAsk")}<small>{t("updateAutoText")}</small></p>
      <button className="quiet" onClick={() => answer(false)}>{t("updateNo")}</button>
      <button onClick={() => answer(true)}>{t("updateYes")}</button>
    </div>
  );
}

export function DemoBar() {
  const [on, setOn] = useState(true);
  if (!on) return null;
  return (
    <div className="ask-bar" role="region" aria-label={t("demo")}>
      <p><b>{t("demo")}</b><small>{t("demoText")}</small></p>
      <button onClick={() => visit(LINKS.latest)}>{t("demoGet")}</button>
      <button className="quiet" title={t("demoHide")} aria-label={t("demoHide")} onClick={() => setOn(false)}><Icon name="x" size={15} /></button>
    </div>
  );
}
