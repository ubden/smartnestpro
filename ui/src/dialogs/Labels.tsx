import { useRef, useState } from "react";
import { t } from "../i18n";
import { useApp } from "../store";
import type { Language } from "../types";
import { Check, Choice, Icon, NumberField, Row, TextField } from "../ui";

export interface Grid { paper: [number, number]; columns: number; rows: number; margin: [number, number]; gap: [number, number] }
export interface Line { text: string; size: number; bold: boolean }
export type CodeKind = "none" | "qr" | "code128" | "datamatrix";
export interface Label {
  design: { size: [number, number]; grid: Grid | null; lines: Line[]; code: CodeKind; code_text: string; picture: boolean; border: boolean };
  each: "copy" | "part"; start: number; copies: number; dpi: number;
}
export interface LabelField { tr: string; en: string; de: string; code: boolean }
export interface Stock { size: [number, number]; grid: Grid | null }

const same = (a: Stock, b: Stock) => JSON.stringify([a.size, a.grid]) === JSON.stringify([b.size, b.grid]);

/** Yer tutucuları arayüzün diline çevirir: `{ad}` ↔ `{name}`. */
export function localized(l: Label, fields: LabelField[], language: Language): Label {
  const word = (s: string) => s.replace(/\{\s*([^{}]*?)\s*\}/g, (all, name) => {
    const f = fields.find((x) => [x.tr, x.en, x.de].includes(name));
    return f ? `{${f[language]}}` : all;
  });
  return { ...l, design: { ...l.design, code_text: word(l.design.code_text), lines: l.design.lines.map((x) => ({ ...x, text: word(x.text) })) } };
}

export function LabelOptions({ value, onChange, fields, stocks, zpl, reset }: { value: Label; onChange: (l: Label) => void; fields: LabelField[]; stocks: Stock[]; zpl: boolean; reset: () => void }) {
  const { boot } = useApp();
  const language = boot!.settings.language;
  const d = value.design;
  const design = (p: Partial<Label["design"]>) => onChange({ ...value, design: { ...d, ...p } });
  const line = (i: number, p: Partial<Line>) => design({ lines: d.lines.map((x, k) => (k === i ? { ...x, ...p } : x)) });
  const known = stocks.findIndex((s) => same(s, d));
  const [custom, setCustom] = useState(known < 0);
  const grid = (p: Partial<Grid>) => d.grid && design({ grid: { ...d.grid, ...p } });
  const at = useRef(0);
  const mm = (v: number, set: (v: number) => void, label: string, min = 0) => <NumberField value={v} min={min} max={1300} suffix="mm" digits={2} label={label} onChange={(x) => x !== null && set(x)} />;
  return (
    <>
      <Row label={t("labelSize")}>
        <select
          aria-label={t("labelSize")}
          value={custom ? "x" : known}
          onChange={(e) => {
            const s = stocks[+e.target.value];
            setCustom(!s);
            if (!s) return;
            // Yazılar yeni ölçüyle birlikte büyür veya küçülür.
            const k = Math.sqrt((s.size[0] * s.size[1]) / (d.size[0] * d.size[1]));
            design({ size: s.size, grid: s.grid, lines: d.lines.map((x) => ({ ...x, size: Math.max(1.5, Math.round(x.size * k * 10) / 10) })) });
          }}
        >
          {stocks.map((s, i) => (
            <option key={i} value={i}>{s.grid ? t("labelSheet", s.size[0], s.size[1], s.grid.columns, s.grid.rows) : t("labelRoll", s.size[0], s.size[1])}</option>
          ))}
          <option value="x">{t("labelCustom")}</option>
        </select>
      </Row>
      {custom && (
        <div className="pairs">
          <label>{t("labelWidth")}{mm(d.size[0], (x) => design({ size: [x, d.size[1]] }), t("labelWidth"), 10)}</label>
          <label>{t("labelHeight")}{mm(d.size[1], (x) => design({ size: [d.size[0], x] }), t("labelHeight"), 10)}</label>
          <Check on={!!d.grid} onChange={(on) => design({ grid: on ? { paper: [210, 297], columns: Math.max(1, Math.floor(210 / d.size[0])), rows: Math.max(1, Math.floor(297 / d.size[1])), margin: [0, 0], gap: [0, 0] } : null })} label={t("labelOnSheet")} />
          {d.grid && (
            <>
              <label>{t("labelColumns")}<NumberField integer min={1} max={30} value={d.grid.columns} label={t("labelColumns")} onChange={(x) => x && grid({ columns: x })} /></label>
              <label>{t("labelRowsCount")}<NumberField integer min={1} max={30} value={d.grid.rows} label={t("labelRowsCount")} onChange={(x) => x && grid({ rows: x })} /></label>
              <label>{t("labelLeft")}{mm(d.grid.margin[0], (x) => grid({ margin: [x, d.grid!.margin[1]] }), t("labelLeft"))}</label>
              <label>{t("labelTop")}{mm(d.grid.margin[1], (x) => grid({ margin: [d.grid!.margin[0], x] }), t("labelTop"))}</label>
              <label>{t("labelGapX")}{mm(d.grid.gap[0], (x) => grid({ gap: [x, d.grid!.gap[1]] }), t("labelGapX"))}</label>
              <label>{t("labelGapY")}{mm(d.grid.gap[1], (x) => grid({ gap: [d.grid!.gap[0], x] }), t("labelGapY"))}</label>
            </>
          )}
        </div>
      )}
      {d.grid && <Row label={t("labelStart")}><NumberField integer min={1} max={d.grid.columns * d.grid.rows} value={value.start} label={t("labelStart")} onChange={(x) => x && onChange({ ...value, start: x })} /></Row>}
      <Row label={t("labelEach")}><Choice value={value.each} label={t("labelEach")} options={[["copy", t("eachCopy")], ["part", t("eachPart")]]} onChange={(each) => onChange({ ...value, each })} /></Row>
      <Row label={t("labelCopies")}><NumberField integer min={1} max={100} value={value.copies} label={t("labelCopies")} onChange={(x) => x && onChange({ ...value, copies: x })} /></Row>
      {zpl && <Row label={t("printerDots")}><Choice value={String(value.dpi)} label={t("printerDots")} options={[["203", "203 dpi"], ["300", "300 dpi"]]} onChange={(x) => onChange({ ...value, dpi: +x })} /></Row>}
      <h3>{t("labelLines")}</h3>
      <ul className="lines">
        {d.lines.map((l, i) => (
          <li key={i} onFocus={() => (at.current = i)}>
            <TextField keep value={l.text} label={t("lineText", i + 1)} onChange={(text) => line(i, { text })} />
            <NumberField value={l.size} min={1} max={60} digits={1} label={t("lineSize")} suffix="mm" onChange={(size) => size && line(i, { size })} />
            <button className={`quiet${l.bold ? " on" : ""}`} aria-pressed={l.bold} title={t("bold")} onClick={() => line(i, { bold: !l.bold })}><b>B</b></button>
            <button className="quiet" title={t("removeLine")} aria-label={t("removeLine")} onClick={() => design({ lines: d.lines.filter((_, k) => k !== i) })}><Icon name="x" size={14} /></button>
          </li>
        ))}
      </ul>
      <div className="tools">
        <button className="link" onClick={() => design({ lines: [...d.lines, { text: "", size: 3.2, bold: false }] })}>{t("addLine")}</button>
        <select
          aria-label={t("addField")}
          value=""
          onChange={(e) => {
            const i = Math.min(at.current, d.lines.length - 1), l = d.lines[i];
            const text = `{${e.target.value}}`;
            if (l) line(i, { text: `${l.text} ${text}`.trim() });
            else design({ lines: [{ text, size: 3.2, bold: false }] });
          }}
        >
          <option value="" disabled>{t("addField")}</option>
          {fields.map((f) => <option key={f.tr} value={f[language]}>{`{${f[language]}}`}</option>)}
        </select>
      </div>
      <h3>{t("labelCode")}</h3>
      <Choice value={d.code} label={t("labelCode")} options={[["qr", "QR"], ["code128", "Code 128"], ["datamatrix", "DataMatrix"], ["none", t("codeNone")]]} onChange={(code) => design({ code })} />
      {d.code !== "none" && <Row label={t("codeText")}><TextField value={d.code_text} label={t("codeText")} onChange={(code_text) => design({ code_text })} /></Row>}
      {d.code !== "none" && <p className="note">{t("codeHint")}</p>}
      <Check on={d.picture} onChange={(picture) => design({ picture })} label={t("picture")} />
      <Check on={d.border} onChange={(border) => design({ border })} label={t("border")} />
      <button className="link" onClick={reset}>{t("resetLabel")}</button>
    </>
  );
}
