import { jump, KINDS, moment, play, setSim, useSim } from "../cam";
import { len, num, type Text, t, unitName } from "../i18n";
import { set, useApp } from "../store";
import type { Issue, Toolpath } from "../types";
import { Icon } from "../ui";

const RATES = [1, 5, 20, 100, 500];
/** 3725 → `1:02:05` */
export const clock = (s: number) => {
  const n = Math.round(s), h = Math.floor(n / 3600), m = Math.floor(n / 60) % 60, z = (v: number) => String(v).padStart(2, "0");
  return h ? `${h}:${z(m)}:${z(n % 60)}` : `${m}:${z(n % 60)}`;
};
export const speedText = (v: number) => `${num(v / (unitName() === "mm" ? 1 : 25.4), unitName() === "mm" ? 0 : 1)} ${unitName()}/${t("minuteShort")}`;

export function IssueText({ p, path }: { p: Issue; path?: Toolpath }) {
  const names = [...new Set(p.parts.map((i) => path?.names[i]).filter(Boolean))], size = p.size > 0.005 ? ` ${len(p.size, 2)} ${unitName()}` : "";
  return <>{t(`is_${p.issue}` as Text)}{p.count > 1 && ` × ${p.count}`}{size && <small>{size}</small>}{!!names.length && <small> {names.slice(0, 3).join(", ")}{names.length > 3 && "…"}</small>}</>;
}

/** Takım yolunun özeti, uyarıları ve benzetim. */
export function Route() {
  const { sheet, view } = useApp();
  const sim = useSim(), path = sim.path;
  if (sheet === null || view?.running) return <section className="route"><p>{t(view?.running ? "routeWait" : "routePick")}</p><Close /></section>;
  if (!path) return <section className="route"><p>{t(sim.loading ? "routeLoading" : "routeNone")}</p><Close /></section>;
  const now = moment(sim), s = path.steps[Math.min(now.step, path.steps.length - 1)], ended = now.phase === "done";
  const w = path.work, facts: [Text, string][] = [
    ["pathCut", `${num((w.cut + w.mark) / 1000, 2)} m`], ["pierceCount", String(w.pierces)], ["idleLength", `${num(w.idle / 1000, 2)} m`], ...(path.tech.kerf > 0 ? [[path.tech.process === "router" ? "toolDiameter" : "kerf", `${len(path.tech.kerf, 3)} ${unitName()}`] as [Text, string]] : []),
    ...(path.shared > 0 ? [["sharedLength", `${num(path.shared / 1000, 2)} m`] as [Text, string]] : []), ...(path.joints ? [["jointCount", String(path.joints)] as [Text, string]] : []),
  ];
  const stops = path.problems.filter((p) => p.stops), warns = path.problems.filter((p) => !p.stops);
  return (
    <section className="route" aria-label={t("camPath")}>
      <div className="sim">
        <button className="quiet" title={t("prevCut")} aria-label={t("prevCut")} onClick={() => jump(-1)}><Icon name="back" /></button>
        <button className="main" title={t(sim.playing ? "pause" : "play")} aria-label={t(sim.playing ? "pause" : "play")} onClick={() => play()}><Icon name={sim.playing ? "pause" : "play"} /></button>
        <button className="quiet" title={t("nextCut")} aria-label={t("nextCut")} onClick={() => jump(1)}><Icon name="next" /></button>
        <input type="range" min={0} max={sim.total} step="any" value={sim.at} aria-label={t("simTime")} aria-valuetext={clock(sim.at)} onChange={(e) => setSim({ at: +e.target.value, playing: false })} />
        <output>{clock(sim.at)}<small> / {clock(sim.total)}</small></output>
        <select value={sim.rate} aria-label={t("simRate")} title={t("simRate")} onChange={(e) => setSim({ rate: +e.target.value })}>{RATES.map((r) => <option key={r} value={r}>{r}×</option>)}</select>
        <Close />
      </div>
      <p className="step">
        <b>{ended ? t("cutsTotal", path.steps.length) : `${now.step + 1} / ${path.steps.length}`}</b>
        {!ended && s && <>{t(KINDS[s.kind])}{s.part !== null && path.names[s.part] && ` · ${path.names[s.part]}`} · {t(`ph_${now.phase}` as Text)}{now.phase === "cut" && ` · ${speedText(s.speed * s.rate)}`}{s.passes.length > 1 && ` · ${t("passCount", s.passes.length)}`}</>}
        {ended && facts.map(([k, v]) => <span key={k}>{t(k)} {v}</span>)}
      </p>
      {!!path.problems.length && (
        <ul>
          {[...stops, ...warns].map((p) => (
            <li key={p.issue} className={p.stops ? "stops" : ""}>
              <Icon name="warn" size={14} /><button className="link" onClick={() => setSim({ look: p.at })}><IssueText p={p} path={path} /></button>
            </li>
          ))}
        </ul>
      )}
      <footer>
        <button className="link" onClick={() => set({ dialog: { settings: "cam" } })}>{t("camSettings")}</button>
        <button className="link" disabled={!!stops.length} onClick={() => set({ dialog: "nc" })}>{t("outNc")}</button>
      </footer>
    </section>
  );
}

const Close = () => <button className="quiet" title={t("closePath")} aria-label={t("closePath")} onClick={() => set({ route: false })}><Icon name="x" size={15} /></button>;
