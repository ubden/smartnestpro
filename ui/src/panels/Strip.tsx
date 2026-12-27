import { useMemo } from "react";
import { filled, type Sheet, sheetsOf } from "../canvas/build";
import { tint } from "../canvas/scene";
import { len, percent, type Text, t, unitName } from "../i18n";
import { actions, set, shapes, useApp } from "../store";
import type { Missing, View } from "../types";
import { Icon } from "../ui";

/** Alt şerit: plaka küçük resimleri ve yerleşmeyenler. */
export function Strip() {
  const { view, sheet, tab, search } = useApp();
  const v = view!, sheets = useMemo(() => sheetsOf(v), [v]);
  if (tab !== "layout" || !sheets.length) return null;
  return (
    <footer className="strip" aria-label={t("sheets")}>
      <button className={`all${sheet === null ? " on" : ""}`} onClick={() => set({ sheet: null })}>{t("all")}</button>
      <div className="thumbs">
        {sheets.map((s, i) => (
          <button key={s.key} className={`${i === sheet ? "on" : ""}${s.released ? " frozen" : ""}`} onClick={() => set({ sheet: i })} aria-label={s.released ? s.released.number : `${t("sheet")} ${i + 1}`} aria-pressed={i === sheet}>
            <SheetPicture v={v} sheet={s} />
            <small>{s.released && <Icon name={s.released.cut ? "check" : "lock"} size={11} />}{s.released ? s.released.number : i + 1} · {percent(filled(s, shapes))}</small>
          </button>
        ))}
      </div>
      {!!v.missing.length && !search?.running && <Tray v={v} />}
    </footer>
  );
}

const REASON: Record<Missing["reason"], Text> = { size: "whySize", angle: "whyAngle", stock: "whyStock", time: "whyTime", space: "whySpace", manual: "whyManual" };

/** Yerleşmeyen her parça: neden ve tek tıkla öneri. */
function Tray({ v }: { v: View }) {
  const fix = (m: Missing): [string, () => void] | null => {
    const part = v.parts.find((p) => p.id === m.part)!;
    switch (m.reason) {
      case "angle": return [t("fixAngle"), () => void actions.part([m.part], { rule: { ...(part.rule ?? v.nest.rule), rotation: { kind: "free" } } })];
      case "size": return m.turned ? [t("turnPlate"), () => void actions.plates(v.plates.map((p) => (p.stock === null ? { ...p, width: p.height, height: p.width } : p)))] : [t("fromStock"), () => set({ dialog: "stock" })];
      case "stock": return v.plates.some((p) => p.stock === null && p.count !== null) ? [t("fixCount"), () => void actions.plates(v.plates.map((p) => (p.stock === null ? { ...p, count: null } : p)))] : [t("fromStock"), () => set({ dialog: "stock" })];
      case "time": return [t("fixTime"), () => void actions.nestSettings({ seconds: Math.min(300, v.nest.seconds * 2) }).then((ok) => (ok ? actions.nest("all") : undefined))];
      case "manual": return [t("fixManual"), () => void actions.nest("all")];
      case "space": return null;
    }
  };
  return (
    <div className="tray" role="region" aria-label={t("unplaced")}>
      <b>{t("unplaced")}</b>
      <ul>
        {v.missing.map((m) => {
          const f = fix(m);
          return (
            <li key={m.part}>
              <button className="link" onClick={() => actions.select(m.part, false)}>{v.parts.find((p) => p.id === m.part)?.name}</button>{m.count > 0 && ` × ${m.count}`}
              <small>{m.need && m.reason === "size" ? t("whySizeNeed", len(m.need[0]), `${len(m.need[1])} ${unitName()}`) : t(REASON[m.reason])}{f && <button className="link" onClick={f[1]}>{f[0]}</button>}</small>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function SheetPicture({ v, sheet: s, faded }: { v: View; sheet: Sheet; faded?: boolean }) {
  const { shapes: loaded } = useApp();
  const { plate } = s, dark = document.documentElement.dataset.theme === "dark";
  const paths = useMemo(() => s.placements.map((q) => {
    const part = s.parts.find((p) => String(p.id) === q.part_id);
    const i = part ? v.parts.findIndex((p) => p.id === part.id) : 0;
    const { translation: [x, y], rotation_radians: a, mirrored: m } = q.transform, c = Math.cos(a), n = Math.sin(a);
    // Küçük resimde birkaç nokta yeter.
    const ring = part ? (shapes.get(part.shape)?.far.outer ?? []) : [], step = Math.max(1, Math.floor(ring.length / 2 / 40)) * 2;
    let d = "";
    for (let k = 0; k < ring.length; k += step) {
      const px = m ? -ring[k]! : ring[k]!, py = ring[k + 1]!;
      d += `${k ? "L" : "M"}${(c * px - n * py + x).toFixed(1)} ${(plate.height - (n * px + c * py + y)).toFixed(1)}`;
    }
    return { d: d && d + "Z", fill: `rgb(${tint(Math.max(i, 0), dark, v.stale || !!s.released || !!faded).map((z) => Math.round(z * 255)).join(" ")})` };
    // `loaded` geometri gelince yeniden çizer.
  }), [v, s, plate, loaded, dark, faded]);
  const ring = (r: [number, number][]) => `M${r.map(([x, y]) => `${x} ${plate.height - y}`).join("L")}Z`;
  return (
    <svg viewBox={`0 0 ${plate.width} ${plate.height}`} aria-hidden>
      {plate.outline.length ? <path className="board" d={ring(plate.outline)} /> : <rect width={plate.width} height={plate.height} />}
      {plate.defects.map((d, i) => <path key={`d${i}`} className="hole" d={ring(d)} />)}
      {paths.map((p, i) => <path key={i} d={p.d} style={{ fill: p.fill }} />)}
    </svg>
  );
}
