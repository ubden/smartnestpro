import { type PointerEvent as Pointer, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { call, failure } from "../api";
import { type Text, t } from "../i18n";
import { act, notify, set, useApp } from "../store";
import type { Failure } from "../types";
import { Check, Choice, Icon, Modal, Row, TextField } from "../ui";
import { paperName, PAPERS, printOutput, saveOutput, today } from "./Export";

type P = [number, number];
type DimKind = "top" | "bottom" | "left" | "right" | "aligned" | "diameter" | "radius" | "note";
interface Dim { id: string; kind: DimKind; a: P; b: P; offset: number; shift: number; text: string; count: number; hidden: boolean; auto: boolean }
interface Revision { zone: string; revision: string; text: string; date: string; by: string }
type Paper = "a4" | "a3" | "a2" | "a1" | "a0" | "ansi_a" | "ansi_b" | "ansi_c" | "ansi_d" | "ansi_e";
interface Sheet {
  paper: Paper; landscape: boolean; scale: number | null; title: Record<string, string>; projection: "first" | "third" | "none"; tolerance: string; quality: string; notes: string;
  revisions: Revision[]; parts_list: boolean; hole_table: boolean | null; dims: Dim[];
}
interface Shown {
  pages: { svg: string; width: number; height: number }[]; dims: Dim[]; labels: string[]; view: { scale: number; origin: P; size: P }; snaps: P[]; ratio: string; missing: string[]; withdrawn: boolean;
  auto: Record<string, string>; sheet: Sheet; saved: boolean;
}
interface Field { id: string; max: number; needed: boolean }
type Tool = null | { kind: "horizontal" | "vertical" | "aligned" | "note"; first: P | null };

const TOLERANCES = ["ISO 2768:2026-f", "ISO 2768:2026-m", "ISO 2768:2026-c", "ISO 2768:2026-v", "ISO 2768-1:1989-m", "± 0,1 mm", "± 0,5 mm"];
const QUALITIES = ["ISO 9013-331", "ISO 9013-342", "ISO 9013-442"];
const hypot = Math.hypot;

/** Ölçüyü kâğıtta `move` (mm) kadar taşır. */
function moved(d: Dim, move: P, v: Shown["view"]): Dim {
  const [dx, dy] = move, r2 = (x: number) => Math.round(x * 100) / 100;
  const snap = (x: number) => (Math.abs(x) < 1.2 ? 0 : r2(x));
  const at = (p: P): P => [v.origin[0] + p[0] * v.scale, v.origin[1] - p[1] * v.scale];
  switch (d.kind) {
    case "bottom": return { ...d, offset: r2(d.offset + dy), shift: snap(d.shift + dx) };
    case "top": return { ...d, offset: r2(d.offset - dy), shift: snap(d.shift + dx) };
    case "left": return { ...d, offset: r2(d.offset - dx), shift: snap(d.shift - dy) };
    case "right": return { ...d, offset: r2(d.offset + dx), shift: snap(d.shift - dy) };
    case "aligned": {
      let [a, b] = [at(d.a), at(d.b)];
      if (b[0] < a[0] - 1e-6 || (Math.abs(b[0] - a[0]) <= 1e-6 && b[1] > a[1])) [a, b] = [b, a];
      const l = hypot(b[0] - a[0], b[1] - a[1]) || 1, u: P = [(b[0] - a[0]) / l, (b[1] - a[1]) / l], up: P = [u[1], -u[0]];
      return { ...d, offset: r2(d.offset + dx * up[0] + dy * up[1]), shift: snap(d.shift + dx * u[0] + dy * u[1]) };
    }
    default: {
      const a = at(d.a), b = at(d.b), l = hypot(b[0] - a[0], b[1] - a[1]) || 1;
      const r = d.kind === "note" ? 0 : l;
      const knee: P = [a[0] + ((b[0] - a[0]) / l) * (r + d.offset) + dx, a[1] + ((b[1] - a[1]) / l) * (r + d.offset) + dy];
      const far = hypot(knee[0] - a[0], knee[1] - a[1]) || 1, part = hypot(d.b[0] - d.a[0], d.b[1] - d.a[1]);
      return { ...d, b: [d.a[0] + ((knee[0] - a[0]) / far) * part, d.a[1] - ((knee[1] - a[1]) / far) * part], offset: r2(far - r) };
    }
  }
}

export function DrawingDialog() {
  const { view, selection, boot } = useApp();
  const v = view!;
  const [part, setPart] = useState(() => selection[0] ?? v.parts[0]!.id);
  const [fields, setFields] = useState<Field[]>([]);
  const [scales, setScales] = useState<number[]>([]);
  const [shown, setShown] = useState<Shown | null>(null);
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  const [tool, setTool] = useState<Tool>(null);
  const [zoom, setZoom] = useState(1);
  const [error, setError] = useState<Failure | null>(null);
  const [past, setPast] = useState<Sheet[]>([]);
  const [future, setFuture] = useState<Sheet[]>([]);
  /** Bu pencerede bu parçaya ilk kayıt: projede tek geri alma adımı olur. */
  const first = useRef(true);
  const paper = useRef<HTMLDivElement>(null);
  const drag = useRef<{ from: P; dim: Dim; base: Sheet; moved: boolean } | null>(null);
  const index = v.parts.findIndex((p) => p.id === part);
  const close = () => set({ dialog: null });

  useEffect(() => void call<{ title: Field[]; scales: number[] }>("doc.meta").then((m) => (setFields(m.title), setScales(m.scales)), (e) => setError(failure(e))), []);

  // Sürüklerken istekler yığılmaz: biri dönmeden yenisi gitmez, en son durum mutlaka çizilir.
  const queue = useRef<{ busy: boolean; next: Sheet | null | undefined }>({ busy: false, next: undefined });
  const draw = useCallback(async (s: Sheet | null) => {
    const q = queue.current;
    q.next = s;
    if (q.busy) return;
    q.busy = true;
    while (q.next !== undefined) {
      const now = q.next;
      q.next = undefined;
      try {
        const r = await call<Shown>("doc.drawing", { part, sheet: now, date: today() });
        setShown(r);
        setSheet((old) => old ?? r.sheet);
        setError(null);
      } catch (e) {
        setError(failure(e));
      }
    }
    q.busy = false;
  }, [part]);

  useEffect(() => {
    first.current = true;
    queue.current = { busy: false, next: undefined };
    setSheet(null);
    setPast([]);
    setFuture([]);
    setChosen(null);
    setTool(null);
    void draw(null);
  }, [part]);
  // Firma bilgisi başka yerde değişirse antet yenilenir.
  const company = JSON.stringify(boot!.company);
  useEffect(() => void (sheet && draw(sheet)), [company]);

  // Olay içinde art arda yapılan iki değişiklikten ikincisi birincinin üstüne kurulur.
  const latest = useRef(sheet);
  latest.current = sheet;
  const store = (s: Sheet) => {
    latest.current = s;
    setSheet(s);
    void draw(s);
    void act("doc.drawing.save", { part, sheet: s, first: first.current });
    first.current = false;
  };
  const change = (p: Partial<Sheet>, base = latest.current!) => {
    setPast([...past.slice(-60), base]);
    setFuture([]);
    store({ ...base, ...p });
  };
  const back = () => past.length && (setFuture([sheet!, ...future]), setPast(past.slice(0, -1)), store(past.at(-1)!));
  const forward = () => future.length && (setPast([...past, sheet!]), setFuture(future.slice(1)), store(future[0]!));

  const withDim = (s: Sheet, d: Dim): Dim[] => (s.dims.some((x) => x.id === d.id) ? s.dims.map((x) => (x.id === d.id ? d : x)) : [...s.dims, d]);
  const setDim = (d: Dim) => change({ dims: withDim(latest.current!, d) });
  const dim = shown?.dims.find((d) => d.id === chosen) ?? null;
  const edited = !!dim && sheet?.dims.some((d) => d.id === dim.id);
  const drop = (d: Dim) => {
    if (d.auto) setDim({ ...d, hidden: true });
    else change({ dims: sheet!.dims.filter((x) => x.id !== d.id) });
    setChosen(null);
  };

  /** Ekran noktasının kâğıttaki yeri (mm). */
  const place = (e: { clientX: number; clientY: number }): P => {
    const r = paper.current!.querySelector("svg")!.getBoundingClientRect(), page = shown!.pages[0]!;
    return [((e.clientX - r.left) / r.width) * page.width, ((e.clientY - r.top) / r.height) * page.height];
  };
  const down = (e: Pointer<HTMLDivElement>) => {
    if (!shown || !sheet || tool || e.button) return;
    // Yazılmakta olan ölçü yazısı veya antet alanı, seçim değişmeden önce kaydedilir.
    if (document.activeElement instanceof HTMLInputElement || document.activeElement instanceof HTMLTextAreaElement) document.activeElement.blur();
    const at = place(e), base = latest.current!;
    // İnce çizgiyi tam tutturmak gerekmez: yazının çevresi de ölçüye aittir.
    const group = (e.target as Element).closest?.("[data-id^='dim:']") ?? [...paper.current!.querySelectorAll<SVGGElement>("[data-id^='dim:']")].find((g) => {
      const texts = g.querySelectorAll<SVGGElement>(":scope > g");
      const b = texts[texts.length - 1]?.getBoundingClientRect();
      return b && e.clientX > b.left - 6 && e.clientX < b.right + 6 && e.clientY > b.top - 6 && e.clientY < b.bottom + 6;
    });
    const d = shown.dims.find((x) => `dim:${x.id}` === group?.getAttribute("data-id"));
    setChosen(d?.id ?? null);
    if (!d) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { from: at, dim: { ...d, text: base.dims.find((x) => x.id === d.id)?.text ?? d.text }, base, moved: false };
  };
  const move = (e: Pointer<HTMLDivElement>) => {
    const g = drag.current;
    if (!g) return;
    const at = place(e), by: P = [at[0] - g.from[0], at[1] - g.from[1]];
    if (!g.moved && hypot(...by) < 0.6) return;
    g.moved = true;
    const next = { ...g.base, dims: withDim(g.base, moved(g.dim, by, shown!.view)) };
    setSheet(next);
    void draw(next);
  };
  const up = () => {
    const g = drag.current;
    drag.current = null;
    if (g?.moved) change({ dims: sheet!.dims }, g.base);
  };

  const pick = (p: P) => {
    if (!tool || !sheet || !shown) return;
    const used = new Set(shown.dims.map((d) => d.id));
    let n = 1;
    while (used.has(`u${n}`)) n++;
    const base: Dim = { id: `u${n}`, kind: "note", a: p, b: [p[0] + 1, p[1] + 1], offset: 12, shift: 0, text: "", count: 1, hidden: false, auto: false };
    if (tool.kind === "note") {
      setDim({ ...base, text: t("newNote") });
    } else {
      if (!tool.first) return setTool({ ...tool, first: p });
      const a = tool.first, [w, h] = shown.view.size, middle = (k: 0 | 1) => (a[k] + p[k]) / 2;
      if (hypot(a[0] - p[0], a[1] - p[1]) < 1e-6) return;
      const kind: DimKind = tool.kind === "aligned" ? "aligned" : tool.kind === "horizontal" ? (middle(1) > h / 2 ? "top" : "bottom") : middle(0) > w / 2 ? "right" : "left";
      // O kenardaki son ölçünün bir sıra dışına konur.
      const outer = Math.max(0, ...shown.dims.filter((d) => d.kind === kind && !d.hidden).map((d) => d.offset));
      setDim({ ...base, kind, a, b: p, offset: kind === "aligned" ? 7 : outer + (outer ? 7 : 9) });
    }
    setChosen(base.id);
    setTool(null);
  };

  const key = (e: React.KeyboardEvent) => {
    if ((e.target as Element).closest("input, textarea, select")) return;
    const ctrl = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (ctrl && k === "z") return e.preventDefault(), void (e.shiftKey ? forward() : back());
    if (ctrl && k === "y") return e.preventDefault(), void forward();
    if (e.key === "Escape" && (tool || chosen)) return e.preventDefault(), e.stopPropagation(), setTool(null), setChosen(null);
    if ((e.key === "Delete" || e.key === "Backspace") && dim) return drop(dim);
    const arrow: P | undefined = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, P>)[e.key];
    if (arrow && dim) {
      e.preventDefault();
      const s = e.shiftKey ? 5 : 1.25;
      setDim(moved(dim, [arrow[0] * s, arrow[1] * s], shown!.view));
    }
  };

  const args = { parts: [part], date: today() };
  const name = v.parts[index]?.tag.code || v.parts[index]?.name || "";
  const attempt = async (f: () => Promise<unknown>) => {
    try {
      await f();
    } catch (e) {
      notify(failure(e));
    }
  };
  const marks = useMemo(() => shown?.snaps.map((p) => ({ p, x: shown.view.origin[0] + p[0] * shown.view.scale, y: shown.view.origin[1] - p[1] * shown.view.scale })) ?? [], [shown]);
  const hidden = shown?.dims.map((d, i) => [d, shown.labels[i]!] as const).filter(([d]) => d.hidden) ?? [];
  const page = shown?.pages[0];
  const field = (f: Field) => (
    <label key={f.id} className={f.id === "title" || f.id === "owner" || f.id === "subtitle" ? "full" : ""}>
      <span>{t(`f_${f.id}` as Text)}{shown?.missing.includes(f.id) && <em>{t("required")}</em>}</span>
      <TextField keep value={sheet!.title[f.id] ?? ""} placeholder={shown?.auto[f.id]} label={t(`f_${f.id}` as Text)} onChange={(x) => change({ title: { ...sheet!.title, [f.id]: f.max ? x.slice(0, f.max) : x } })} />
    </label>
  );
  return (
    <Modal close={close} className="technical" label={t("technicalDrawing")}>
      <div className="technical-body" onKeyDown={key}>
        <aside>
          <header>
            <h2>{t("technicalDrawing")}<button className="link" onClick={() => set({ dialog: "export" })}>{t("allDrawings")}</button></h2>
            <div className="which">
              <button className="quiet" disabled={index <= 0} title={t("prevPart")} aria-label={t("prevPart")} onClick={() => setPart(v.parts[index - 1]!.id)}><Icon name="back" /></button>
              <select data-focus aria-label={t("part")} value={part} onChange={(e) => setPart(+e.target.value)}>
                {v.parts.map((p) => <option key={p.id} value={p.id}>{p.tag.code ? `${p.tag.code}  ${p.name}` : p.name}</option>)}
              </select>
              <button className="quiet" disabled={index >= v.parts.length - 1} title={t("nextPart")} aria-label={t("nextPart")} onClick={() => setPart(v.parts[index + 1]!.id)}><Icon name="next" /></button>
            </div>
          </header>
          {sheet && (
            <div className="scroll">
              <Row label={t("paper")}>
                <select aria-label={t("paper")} value={`${sheet.paper}${!["a4", "ansi_a"].includes(sheet.paper) || sheet.landscape ? " wide" : ""}`} onChange={(e) => change({ paper: e.target.value.split(" ")[0] as Paper, landscape: ["a4 wide", "ansi_a wide"].includes(e.target.value) })}>
                  {PAPERS.map((p) => <option key={p} value={p}>{paperName(p)}</option>)}
                </select>
              </Row>
              <Row label={t("scale")}>
                <select aria-label={t("scale")} value={sheet.scale ?? ""} onChange={(e) => change({ scale: e.target.value ? +e.target.value : null })}>
                  <option value="">{t("scaleAuto", sheet.scale ? "…" : shown?.ratio ?? "")}</option>
                  {scales.map((s) => <option key={s} value={s}>{s >= 1 ? `${+s.toFixed(3)}:1` : `1:${+(1 / s).toFixed(3)}`}</option>)}
                </select>
              </Row>
              <h3>{t("titleBlock")}</h3>
              <div className="form">{fields.filter((f) => f.needed).map(field)}</div>
              <details><summary>{t("moreFields")}</summary><div className="form">{fields.filter((f) => !f.needed).map(field)}</div></details>
              <h3>{t("technical")}</h3>
              <Row label={t("tolerance")}><TextFieldList id="tolerances" value={sheet.tolerance} options={TOLERANCES} label={t("tolerance")} onChange={(tolerance) => change({ tolerance })} /></Row>
              {shown?.withdrawn && <p className="problem"><Icon name="warn" size={16} />{t("withdrawn")}</p>}
              <Row label={t("quality")}><TextFieldList id="qualities" value={sheet.quality} options={QUALITIES} label={t("quality")} onChange={(quality) => change({ quality })} /></Row>
              <Row label={t("projection")}><Choice value={sheet.projection} label={t("projection")} options={[["first", t("firstAngle")], ["third", t("thirdAngle")], ["none", t("noProjection")]]} onChange={(projection) => change({ projection })} /></Row>
              <Row label={t("holeTable")}><Choice value={sheet.hole_table === null ? "auto" : sheet.hole_table ? "on" : "off"} label={t("holeTable")} options={[["auto", t("tableAuto")], ["on", t("tableAlways")], ["off", t("tableNever")]]} onChange={(x) => change({ hole_table: x === "auto" ? null : x === "on" })} /></Row>
              <Check on={sheet.parts_list} onChange={(parts_list) => change({ parts_list })} label={t("partsList")} />
              <Notes key={part} value={sheet.notes} onChange={(notes) => change({ notes })} />
              <h3>{t("revisions")}</h3>
              {sheet.revisions.map((r, i) => {
                const edit = (p: Partial<Revision>) => change({ revisions: sheet.revisions.map((x, k) => (k === i ? { ...x, ...p } : x)) });
                return (
                  <div className="revision" key={i}>
                    <TextField keep value={r.revision} placeholder={t("revNo")} label={t("revNo")} onChange={(revision) => edit({ revision })} />
                    <TextField keep value={r.zone} placeholder={t("revZone")} label={t("revZone")} onChange={(zone) => edit({ zone })} />
                    <input className="text" type="date" aria-label={t("revDate")} value={r.date} onChange={(e) => edit({ date: e.target.value })} />
                    <button className="quiet" title={t("removeRevision")} aria-label={t("removeRevision")} onClick={() => change({ revisions: sheet.revisions.filter((_, k) => k !== i) })}><Icon name="x" size={14} /></button>
                    <TextField keep value={r.text} placeholder={t("revText")} label={t("revText")} onChange={(text) => edit({ text })} />
                    <TextField keep value={r.by} placeholder={t("revBy")} label={t("revBy")} onChange={(by) => edit({ by })} />
                  </div>
                );
              })}
              <button
                className="link"
                onClick={() => {
                  const revision = String.fromCharCode(65 + (sheet.revisions.length % 26));
                  change({ revisions: [...sheet.revisions, { zone: "", revision, text: "", date: today(), by: shown?.auto.approved_by ?? "" }], title: { ...sheet.title, revision } });
                }}
              >{t("addRevision")}</button>
              {!!hidden.length && (
                <>
                  <h3>{t("hiddenDims")}</h3>
                  <ul className="hidden-dims">{hidden.map(([d, text]) => <li key={d.id}><span>{text}</span><button className="link" onClick={() => setDim({ ...d, hidden: false })}>{t("showDim")}</button></li>)}</ul>
                </>
              )}
              {shown?.saved && <button className="link" onClick={() => void act("doc.drawing.save", { part, sheet: null, first: true }).then(() => (setSheet(null), setPast([]), setFuture([]), draw(null)))} title={t("resetDrawingText")}>{t("resetDrawing")}</button>}
            </div>
          )}
          <footer>
            <span />
            <button disabled={!shown} onClick={() => void attempt(() => printOutput({ ...args, format: "drawings" }))}><Icon name="print" />{t("print")}</button>
            <button disabled={!shown} onClick={() => void attempt(() => saveOutput(name, "png", { ...args, format: "drawings_png" }))}>{t("savePng")}</button>
            <button className="main" disabled={!shown || !!shown.missing.length} title={shown?.missing.length ? t("missingTitle") : undefined} onClick={() => void attempt(() => saveOutput(name, "pdf", { ...args, format: "drawings" }))}><Icon name="save" />{t("savePdf")}</button>
          </footer>
        </aside>
        <section>
          <div className="draw-bar">
            <button className="quiet" disabled={!past.length} title={t("undo")} aria-label={t("undo")} onClick={back}><Icon name="undo" /></button>
            <button className="quiet" disabled={!future.length} title={t("redo")} aria-label={t("redo")} onClick={forward}><Icon name="redo" /></button>
            <i />
            {([["horizontal", "dimHorizontal"], ["vertical", "dimVertical"], ["aligned", "dimAligned"], ["note", "dimNote"]] as const).map(([k, label]) => (
              <button key={k} className={`quiet${tool?.kind === k ? " on" : ""}`} aria-pressed={tool?.kind === k} title={`${t("addDim")}: ${t(label)}`} onClick={() => setTool(tool?.kind === k ? null : { kind: k, first: null })}><DimIcon kind={k} />{t(label)}</button>
            ))}
            <span className="grow">{tool ? t(tool.kind === "note" ? "pickNote" : tool.first ? "pickSecond" : "pickFirst") : ""}</span>
            <button className="quiet" title={t("zoomOut")} aria-label={t("zoomOut")} disabled={zoom <= 1} onClick={() => setZoom(Math.max(1, zoom / 1.4))}><Icon name="minus" /></button>
            <button className="quiet" title={t("zoomFit")} aria-label={t("zoomFit")} onClick={() => setZoom(1)}><Icon name="fit" /></button>
            <button className="quiet" title={t("zoomIn")} aria-label={t("zoomIn")} disabled={zoom >= 8} onClick={() => setZoom(Math.min(8, zoom * 1.4))}><Icon name="plus" /></button>
            <i />
            <button className="quiet" onClick={close} title={t("close")} aria-label={t("close")}><Icon name="x" /></button>
          </div>
          <div className="desk" onWheel={(e) => (e.ctrlKey || e.metaKey) && setZoom(Math.min(8, Math.max(1, zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15))))}>
            {error && <p className="problem" role="alert"><Icon name="warn" size={16} />{error.message}</p>}
            {page && (
              <div className={`sheet${tool ? " picking" : ""}`} style={{ aspectRatio: `${page.width} / ${page.height}`, "--k": page.width / page.height, "--zoom": zoom } as React.CSSProperties}>
                <div ref={paper} tabIndex={0} className="leaf" aria-label={t("preview")} data-chosen={chosen ?? ""} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up}>
                  {chosen && <style>{`.technical [data-id="dim:${CSS.escape(chosen)}"] path { stroke: var(--accent); } .technical [data-id="dim:${CSS.escape(chosen)}"] g, .technical [data-id="dim:${CSS.escape(chosen)}"] path[fill] { fill: var(--accent); }`}</style>}
                  <div dangerouslySetInnerHTML={{ __html: page.svg }} />
                </div>
                {tool && (
                  <svg className="snaps" viewBox={`0 0 ${page.width} ${page.height}`}>
                    {marks.map(({ p, x, y }, i) => <circle key={i} cx={x} cy={y} r={page.width / 210} className={tool.first && tool.first[0] === p[0] && tool.first[1] === p[1] ? "on" : ""} onClick={() => pick(p)} />)}
                  </svg>
                )}
              </div>
            )}
            {shown?.pages.slice(1).map((p, i) => <div key={i} className="sheet" style={{ aspectRatio: `${p.width} / ${p.height}`, "--k": p.width / p.height, "--zoom": zoom } as React.CSSProperties} dangerouslySetInnerHTML={{ __html: p.svg }} />)}
          </div>
          <div className="dim-bar">
            {dim ? (
              <>
                <label>{t("dimText")}<TextField key={dim.id} keep value={dim.text} placeholder={shown!.labels[shown!.dims.indexOf(dim)]} label={t("dimText")} onChange={(text) => setDim({ ...dim, text })} /></label>
                <small>{dim.kind !== "note" && t("dimTextHint")}</small>
                {dim.auto && edited && <button onClick={() => (change({ dims: sheet!.dims.filter((d) => d.id !== dim.id) }))}>{t("resetDim")}</button>}
                <button onClick={() => drop(dim)}>{t(dim.auto ? "hideDim" : "removeDim")}</button>
              </>
            ) : <small>{t("dragHint")}</small>}
          </div>
        </section>
      </div>
    </Modal>
  );
}

const DIM_ICONS = { horizontal: "M4 7v11M20 7v11M4 12h16M7 9l-3 3 3 3M17 9l3 3-3 3", vertical: "M6 4h12M6 20h12M12 4v16M9 7l3-3 3 3M9 17l3 3 3-3", aligned: "M4 15l5 5M15 4l5 5M6.500 17.500l11-11M7 13v4.500h4.500M13 7h4.500V11.500", note: "M5 19L12 9h8M5 19l1-4.500M5 19l4-2" };
const DimIcon = ({ kind }: { kind: keyof typeof DIM_ICONS }) => (
  <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d={DIM_ICONS[kind]} /></svg>
);

function TextFieldList({ id, value, options, label, onChange }: { id: string; value: string; options: string[]; label: string; onChange: (v: string) => void }) {
  const [text, setText] = useState<string | null>(null);
  const commit = (v: string) => {
    if (v.trim() !== value) onChange(v.trim());
    setText(null);
  };
  return (
    <>
      <input
        className="text" list={id} aria-label={label} value={text ?? value} onBlur={() => text !== null && commit(text)} onKeyDown={(e) => e.key === "Enter" && commit(text ?? value)}
        onChange={(e) => (options.includes(e.target.value) ? commit(e.target.value) : setText(e.target.value))}
      />
      <datalist id={id}>{options.map((o) => <option key={o} value={o} />)}</datalist>
    </>
  );
}

function Notes({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [text, setText] = useState<string | null>(null);
  return (
    <label className="notes">
      {t("notes")}
      <textarea rows={3} value={text ?? value} onChange={(e) => setText(e.target.value)} onBlur={() => (text !== null && text !== value && onChange(text), setText(null))} />
    </label>
  );
}
