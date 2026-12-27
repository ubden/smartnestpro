import { Setting } from "../hints";
import { len, t } from "../i18n";
import { actions, useApp } from "../store";
import type { Method, Nest, Saw } from "../types";
import { NumberField, Switch } from "../ui";
import { Section } from "./Section";

/** Kesim yöntemi ve yalnız ona ait ayarlar. */
export function MethodBox({ simple }: { simple: boolean }) {
  const n = useApp().view!.nest, put = (x: Partial<Nest>) => void actions.nestSettings(x);
  const saw = (x: Partial<Saw>) => put({ saw: { ...n.saw, ...x } });
  const bar = n.method === "bar", sawn = n.method === "saw";
  const gap = sawn ? "kerfLabel" : bar ? "barKerf" : "gapLabel", edge = sawn ? "trimLabel" : bar ? "barEnds" : "edgeLabel";
  const times = typeof n.repeat === "object" ? n.repeat.times : null;
  return (
    <Section title={t("cuttingCost")}>
      <Setting hint="method" label={t("method")}>
        <select value={n.method} aria-label={t("method")} onChange={(e) => put({ method: e.target.value as Method })}>
          {(["shape", "saw", "bar", "roll"] as const).map((m) => <option key={m} value={m}>{t(`me_${m}`)}</option>)}
        </select>
      </Setting>
      <Setting hint={sawn || bar ? "kerf" : "gap"} label={t(gap)}><NumberField length max={500} value={n.gap} label={t(gap)} onChange={(x) => x !== null && put({ gap: x })} /></Setting>
      <Setting hint={sawn || bar ? "trim" : "edge"} label={t(edge)}><NumberField length max={1000} value={n.edge} label={t(edge)} onChange={(x) => x !== null && put({ edge: x })} /></Setting>
      {!simple && !sawn && !bar && <Setting hint="defect" label={t("defectLabel")}><NumberField length empty max={1000} value={n.defect} placeholder={len(n.gap, 4)} label={t("defectLabel")} onChange={(defect) => put({ defect })} /></Setting>}
      {sawn && (
        <>
          <Setting hint="stages" label={t("stages")}>
            <select value={n.saw.stages} aria-label={t("stages")} onChange={(e) => saw({ stages: +e.target.value })}>
              {[2, 3, 4].map((k) => <option key={k} value={k}>{t("stagesN", k)}</option>)}
              <option value={0}>{t("stagesAny")}</option>
            </select>
          </Setting>
          <Setting hint="first" label={t("firstCut")}>
            <select value={n.saw.first} aria-label={t("firstCut")} onChange={(e) => saw({ first: e.target.value as Saw["first"] })}>
              <option value="any">{t("firstAny")}</option><option value="length">{t("firstLength")}</option><option value="width">{t("firstWidth")}</option>
            </select>
          </Setting>
          {!simple && (
            <>
              <Setting hint="strip" label={t("leastStrip")}><NumberField length max={5000} value={n.saw.strip} label={t("leastStrip")} onChange={(strip) => strip !== null && saw({ strip })} /></Setting>
              <Setting hint="few" label={t("fewCuts")}><Switch on={n.saw.few} label={t("fewCuts")} onChange={(few) => saw({ few })} /></Setting>
              <Setting hint="order" label={t("inOrder")}><Switch on={n.ordered} label={t("inOrder")} onChange={(ordered) => put({ ordered })} /></Setting>
            </>
          )}
        </>
      )}
      {(!simple || n.repeat !== "off") && (
        <Setting hint="repeat" label={t("repeat")}>
          <span className="pair">
            <select value={times ? "times" : (n.repeat as string)} aria-label={t("repeat")} onChange={(e) => put({ repeat: e.target.value === "times" ? { times: 2 } : (e.target.value as "off" | "auto") })}>
              <option value="off">{t("repeatOff")}</option><option value="auto">{t("repeatAuto")}</option><option value="times">{t("repeatTimes")}</option>
            </select>
            {times && <NumberField integer min={2} max={500} value={times} label={t("repeatTimes")} onChange={(x) => x !== null && put({ repeat: { times: x } })} />}
          </span>
        </Setting>
      )}
    </Section>
  );
}
