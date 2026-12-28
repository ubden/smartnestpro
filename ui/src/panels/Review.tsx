import { useEffect, useMemo, useRef, useState } from "react";
import { call, failure } from "../api";
import { editShape } from "../dialogs/Shapes";
import { count, len, num, parse, size, t, unitName, warning } from "../i18n";
import { actions, get, notify, set, shapes, useApp } from "../store";
import type { Drawing, Fix, FixKind, Op, SourceFile } from "../types";
import { Choice, Icon, NumberField, Row, Thumb } from "../ui";

type Point = [number, number];
const LABEL = { duplicate: "duplicate", gap: "gap", bridge: "bridge", ask: "ask", open: "openLine", arc: "arc" } as const satisfies Record<FixKind, string>;
const UNIT = { file: "unitFile", hint: "unitHint", assumed: "unitAssumed" } as const;

/** PDF kâğıt ölçüsündedir: "mm varsayıldı" demek yanıltır. */
/** Ölçeği kullanıcı verdi: dosyanın birimi artık söz konusu değil. */
const scaled = (f: SourceFile) => Math.abs(f.settings.scale / f.unit.mm - 1) > 1e-9;
const unsure = (f: SourceFile) => f.unit.source === "assumed" && !f.confirmed && !scaled(f);
const unitText = (f: SourceFile) => t(scaled(f) ? "unitSet" : f.unit.source === "assumed" && /\.(pdf|ai)$/i.test(f.name) ? "unitPrint" : UNIT[f.unit.source]);

const rescale = (f: SourceFile, k: number) => void actions.fileSettings(f.id, { ...f.settings, scale: f.settings.scale * k, chain: { ...f.settings.chain, undo: [], accept: [] } });

/** Ölçü onayı: bütün yeni dosyalar bir arada, tek tıkla onaylanır. */
export function Review() {
  const { view, review, inspect } = useApp();
  const files = view!.files.filter((f) => review.includes(f.id));
  const one = files.find((f) => f.id === inspect);
  const ready = view!.parts.some((p) => p.quantity > 0);
  // Onaylı çizim yeniden sorulmaz, yalnız ayrıntısı gösterilir.
  const settled = files.every((f) => f.confirmed);
  return (
    <div className="review">
      <header>
        {one && files.length > 1 && <button className="quiet" onClick={() => set({ inspect: null })}><Icon name="back" />{t("back")}</button>}
        <div className="titles">
          <h1>{t(settled ? "drawing" : "checkSizes")}</h1>
          <p>{t(settled ? "drawingText" : "checkSizesText")}</p>
        </div>
        <div className="actions">
          {settled ? (
            <button className="main" onClick={() => set({ review: [], inspect: null })}>{t("ready")}</button>
          ) : (
            <>
              <button onClick={() => void actions.confirm(false)}>{t("sizesOkOnly")}</button>
              <button className="main" disabled={!ready} onClick={() => void actions.confirm(true)}>{t("sizesOk")}</button>
            </>
          )}
        </div>
      </header>
      {one ? <Detail file={one} /> : <div className="cards">{files.map((f) => <Card key={f.id} file={f} />)}</div>}
    </div>
  );
}

function Scale({ file }: { file: SourceFile }) {
  return (
    <div className="scale">
      <button onClick={() => rescale(file, 25.4)} title="inch → mm">×{num(25.4)}</button>
      <button onClick={() => rescale(file, 10)} title="cm → mm">×10</button>
      <button onClick={() => rescale(file, 1 / 25.4)} title="mm → inch">÷{num(25.4)}</button>
    </div>
  );
}

function Card({ file }: { file: SourceFile }) {
  const { view } = useApp();
  const parts = view!.parts.filter((p) => p.file === file.id);
  const biggest = [...parts].sort((a, b) => b.area - a.area)[0];
  const issues = file.warnings.length + file.fixes.filter((f) => f.kind === "ask" || f.kind === "open").length;
  return (
    <article className="card">
      <button className="shot" onClick={() => set({ inspect: file.id })} title={t("details")}><Thumb shape={biggest && shapes.get(biggest.shape)} /></button>
      <div>
        <b>{file.name}</b>
        <strong>{size(file.size)} <i>{unitName()}</i></strong>
        <small className={`unit ${scaled(file) ? "file" : file.unit.source}`}>{unitText(file)}</small>
        {unsure(file) && <button className="link set-scale" onClick={() => set({ inspect: file.id })}>{t("setScale")}</button>}
        <small>{count(parts.length, "piece")} · {count(parts.reduce((n, p) => n + p.quantity, 0), "copies")}</small>
        {issues > 0 && <button className="link warn" onClick={() => set({ inspect: file.id })}>{t("warnings")} ({issues})</button>}
      </div>
      <Scale file={file} />
    </article>
  );
}

function Detail({ file }: { file: SourceFile }) {
  const [drawing, setDrawing] = useState<Drawing | null>(null);
  const [mode, setMode] = useState<"before" | "after">("after");
  const [focus, setFocus] = useState<Fix | null>(null);
  /** İki noktadan ölçekleme: seçilen noktalar; kapalıyken `null`. */
  const [marks, setMarks] = useState<Point[] | null>(null);
  // Hazır şekilde ayar değil dosyanın kendisi değişir; parçaların şekli ikisini de yakalar.
  const key = JSON.stringify([file.settings, get().view!.parts.filter((p) => p.file === file.id).map((p) => p.shape)]);
  useEffect(() => {
    let live = true;
    call<Drawing>("file.drawing", { id: file.id }).then((d) => live && setDrawing(d), (e) => live && notify(failure(e)));
    return () => void (live = false);
  }, [file.id, key]);
  const ops = (i: number, op: Op) => void actions.fileSettings(file.id, { ...file.settings, ops: file.settings.ops.map((o, j) => (j === i ? op : o)) });
  const chain = file.settings.chain;
  const without = (list: Point[], f: Fix) => list.filter((p) => Math.hypot(p[0] - f.at[0], p[1] - f.at[1]) > 1e-3);
  const accept = (fixes: Fix[]) => void actions.fileSettings(file.id, { ...file.settings, chain: { ...chain, undo: fixes.reduce(without, chain.undo), accept: [...chain.accept, ...fixes.map((f) => f.at)] } });
  const toggle = (f: Fix) => {
    if (f.undone && f.kind === "arc") return accept([f]);
    const next = f.undone ? { undo: without(chain.undo, f) } : f.kind === "ask" ? { accept: [...chain.accept, f.at] } : { undo: [...chain.undo, f.at], accept: without(chain.accept, f) };
    void actions.fileSettings(file.id, { ...file.settings, chain: { ...chain, ...next } });
  };
  const parts = get().view!.parts.filter((p) => p.file === file.id).length;
  // Uygulanan yaylar çok olabilir ve karar istemez; ötekilerin arkasında kapalı durur.
  const arcs = file.fixes.filter((f) => f.kind === "arc" && !f.undone), others = file.fixes.filter((f) => !arcs.includes(f));
  const suggested = others.filter((f) => f.kind === "arc" && without(chain.undo, f).length === chain.undo.length);
  const row = (f: Fix, i: number) => {
    const offer = suggested.includes(f);
    return (
      <li key={i} className={offer ? "suggest" : f.undone ? "undone" : f.kind} onMouseEnter={() => setFocus(f)} onMouseLeave={() => setFocus(null)}>
        <span>{t(offer ? "arcAsk" : LABEL[f.kind])}<small>{f.kind === "arc" && `${t("radius")} `}{len(f.size, 2)} {unitName()}</small></span>
        {f.kind !== "open" && <button className="link" onClick={() => toggle(f)}>{t(offer ? "arcApply" : f.undone ? "redoFix" : f.kind === "ask" ? "closeGap" : "undoFix")}</button>}
      </li>
    );
  };
  return (
    <div className="detail">
      <div className={`drawing${marks ? " measuring" : ""}`}>
        {!drawing && <p className="center" role="status">{t("loading")}</p>}
        <DrawingView drawing={drawing} file={file} mode={mode} focus={focus} marks={marks} mark={(p) => setMarks((m) => (m && m.length < 2 ? [...m, p] : [p]))} />
        {marks && (
          <Measure marks={marks} close={() => setMarks(null)} apply={(k) => {
            setMarks(null);
            rescale(file, k);
          }} />
        )}
        <Choice value={mode} label={t("repairs")} options={[["after", t("after")], ["before", t("before")]]} onChange={setMode} />
      </div>
      <div className="facts-panel scroll">
        <section className="block">
          <h3>{file.name}</h3>
          <p className="big">{size(file.size)} <i>{unitName()}</i></p>
          <p className={`unit ${scaled(file) ? "file" : file.unit.source}`}>{unitText(file)}</p>
          {file.name.toLowerCase().endsWith(".sekil") ? <button onClick={() => editShape(file.id)}>{t("shapeEdit")}</button> : (
            <>
              <button className={unsure(file) && !marks ? "main" : ""} onClick={() => setMarks(marks ? null : [])}>{t(marks ? "measureStop" : "measure")}</button>
              <Scale file={file} />
            </>
          )}
          <Row label={t("width")}>
            <NumberField length min={0.01} max={1e6} value={file.size[0]} label={t("width")} onChange={(w) => w && file.size[0] && rescale(file, w / file.size[0])} />
          </Row>
          <p className="facts">{count(parts, "piece")}</p>
        </section>
        <section className="block">
          <h3>{t("layers")}</h3>
          {file.styles.map((s, i) => (
            <label className="layer" key={i}>
              <span className="swatch" style={{ background: s.color }} />
              <span>{s.layer}<small>{count(s.count, "object")}</small></span>
              <select value={file.settings.ops[i]} onChange={(e) => ops(i, e.target.value as Op)} aria-label={s.layer}>
                {(["cut", "mark", "bend", "ignore"] as const).map((o) => <option key={o} value={o}>{t(o)}</option>)}
              </select>
            </label>
          ))}
        </section>
        {!!file.warnings.length && (
          <section className="block">
            <h3>{t("warnings")}</h3>
            {file.warnings.map((w, i) => <p className="problem" key={i}><Icon name="warn" size={16} />{warning(w)}</p>)}
          </section>
        )}
        <section className="block">
          <h3>{t("repairs")}{!!file.fixes.length && <small>{file.fixes.length}</small>}</h3>
          {!file.fixes.length && <p className="note">{t("noRepairs")}</p>}
          {suggested.length > 1 && <button className="link repairs-all" onClick={() => accept(suggested)}>{t("arcAll")} ({suggested.length})</button>}
          <ul className="fixes">{others.slice(0, 200).map(row)}</ul>
          {!!arcs.length && (
            <details className="arcs">
              <summary>{t("arcsDone", arcs.length)}</summary>
              <ul className="fixes">{arcs.slice(0, 200).map(row)}</ul>
            </details>
          )}
        </section>
      </div>
    </div>
  );
}

/** Seçilen iki noktanın gerçek uzunluğu yazılınca çizimin tamamı ölçeklenir. */
function Measure({ marks, close, apply }: { marks: Point[]; close: () => void; apply: (k: number) => void }) {
  const [text, setText] = useState("");
  const [a, b] = marks;
  const now = a && b ? Math.hypot(b[0] - a[0], b[1] - a[1]) : 0;
  const real = parse(text);
  const ok = now > 1e-9 && real !== null && real > 0;
  return (
    <form className="measure-box" onSubmit={(e) => (e.preventDefault(), ok && apply(real / now))}>
      <b>{b ? t("measured", `${len(now, 2)} ${unitName()}`) : t(a ? "measureSecond" : "measureFirst")}</b>
      {!b ? <p>{t("measureText")}</p> : (
        <label>
          {t("realLength")}
          <span className={`number${text && !ok ? " bad" : ""}`}><input autoFocus inputMode="decimal" value={text} onChange={(e) => setText(e.target.value)} /><i>{unitName()}</i></span>
        </label>
      )}
      <footer>
        <button type="button" onClick={close}>{t("cancel")}</button>
        {b && <button className="main" disabled={!ok}>{t("apply")}</button>}
      </footer>
    </form>
  );
}

const DOT: Record<FixKind, string> = { arc: "--good", duplicate: "--muted", gap: "--mark", bridge: "--accent", ask: "--warn", open: "--cut" };

/** Çizimin dosyadaki hâli (katman renkleri) veya onarılmış parçalar; onarım yerleri işaretli. */
function DrawingView({ drawing, file, mode, focus, marks, mark }: {
  drawing: Drawing | null; file: SourceFile; mode: "before" | "after"; focus: Fix | null; marks: Point[] | null; mark: (p: Point) => void;
}) {
  const [near, setNear] = useState<Point | null>(null);
  const ref = useRef<HTMLCanvasElement>(null);
  /** `own`: görünümü kullanıcı kaydırdı veya yaklaştırdı; o zamana kadar çizim alana sığdırılır. */
  const cam = useRef({ x: 0, y: 0, k: 0, own: false });
  const [, tick] = useState(0);
  const paths = useMemo(() => {
    if (!drawing) return null;
    const line = (p: Path2D, r: number[], closed: boolean) => {
      for (let i = 0; i < r.length; i += 2) i ? p.lineTo(r[i]!, r[i + 1]!) : p.moveTo(r[0]!, r[1]!);
      if (closed) p.closePath();
    };
    const styles = file.styles.map(() => new Path2D());
    drawing.raw.forEach((s) => line(styles[s.style]!, s.points, s.closed));
    const solid = new Path2D();
    drawing.parts.forEach((rings) => rings.forEach((r) => line(solid, r, true)));
    return { styles, solid };
  }, [drawing, file.styles]);
  useEffect(() => void (cam.current.own = false), [drawing?.bounds.join()]);

  useEffect(() => {
    const cv = ref.current!;
    const draw = () => {
      const r = devicePixelRatio, W = cv.clientWidth, H = cv.clientHeight, g = cv.getContext("2d")!;
      Object.assign(cv, { width: W * r, height: H * r });
      if (!drawing || !paths || !W || !H) return;
      const [x0, y0, x1, y1] = drawing.bounds, c = cam.current;
      if (!c.own) Object.assign(c, { x: (x0 + x1) / 2, y: (y0 + y1) / 2, k: Math.min((W - Math.min(60, W / 5)) / (x1 - x0 || 1), (H - Math.min(60, H / 5)) / (y1 - y0 || 1)) });
      const css = getComputedStyle(document.documentElement), color = (n: string) => css.getPropertyValue(n);
      const world = () => g.setTransform(c.k * r, 0, 0, -c.k * r, (W / 2 - c.x * c.k) * r, (H / 2 + c.y * c.k) * r);
      world();
      g.lineWidth = 1.2 / c.k;
      if (mode === "after") {
        g.fillStyle = color("--part");
        g.fill(paths.solid, "evenodd");
      }
      paths.styles.forEach((p, i) => {
        const op = file.settings.ops[i]!;
        const own = file.styles[i]!.color;
        g.globalAlpha = mode === "after" && op === "ignore" ? 0.25 : 1;
        g.strokeStyle = mode === "before" ? (own === "#000000" ? color("--ink") : own) : color({ cut: "--ink", mark: "--mark", bend: "--bend", ignore: "--muted" }[op]);
        g.stroke(p);
      });
      g.globalAlpha = 1;
      g.setTransform(r, 0, 0, r, 0, 0);
      for (const f of file.fixes) {
        const x = W / 2 + (f.at[0] - c.x) * c.k, y = H / 2 - (f.at[1] - c.y) * c.k;
        const on = focus === f;
        g.beginPath();
        g.arc(x, y, on ? 11 : 4.5, 0, 7);
        g.lineWidth = on ? 3 : 1.5;
        g.strokeStyle = color(DOT[f.kind]);
        if (f.undone) g.setLineDash([2, 2]);
        g.stroke();
        g.setLineDash([]);
      }
      if (!marks) return;
      const at = (p: Point) => [W / 2 + (p[0] - c.x) * c.k, H / 2 - (p[1] - c.y) * c.k] as const;
      const shown = marks.length < 2 && near ? [...marks, near] : marks;
      g.strokeStyle = g.fillStyle = color("--accent");
      g.lineWidth = 2;
      g.beginPath();
      shown.forEach((p, i) => (i ? g.lineTo(...at(p)) : g.moveTo(...at(p))));
      g.stroke();
      shown.forEach((p) => {
        g.beginPath();
        g.arc(...at(p), 5, 0, 7);
        g.fill();
      });
    };
    draw();
    const o = new ResizeObserver(draw);
    o.observe(cv);
    return () => o.disconnect();
  });
  const drag = useRef<[number, number] | null>(null);
  const moved = useRef(0);
  /** İmlecin altındaki nokta; 14 piksel yakındaki en yakın köşeye yapışır. */
  const snap = (e: { clientX: number; clientY: number }): Point => {
    const c = cam.current, b = ref.current!.getBoundingClientRect();
    const x = c.x + (e.clientX - b.left - b.width / 2) / c.k, y = c.y + (b.height / 2 - (e.clientY - b.top)) / c.k;
    let best: Point = [x, y], far = 14 / c.k;
    for (const { points: p } of drawing?.raw ?? [])
      for (let i = 0; i < p.length; i += 2) {
        const d = Math.hypot(p[i]! - x, p[i + 1]! - y);
        if (d < far) [best, far] = [[p[i]!, p[i + 1]!], d];
      }
    return best;
  };
  return (
    <canvas
      ref={ref}
      onWheel={(e) => {
        const c = cam.current, b = ref.current!.getBoundingClientRect(), k = c.k * Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0015));
        const dx = e.clientX - b.left - b.width / 2, dy = b.height / 2 - (e.clientY - b.top);
        Object.assign(c, { x: c.x + dx / c.k - dx / k, y: c.y + dy / c.k - dy / k, k, own: true });
        tick((n) => n + 1);
      }}
      onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), (drag.current = [e.clientX, e.clientY]), (moved.current = 0))}
      onPointerMove={(e) => {
        const d = drag.current, c = cam.current;
        if (marks && !d) setNear(snap(e));
        if (!d) return;
        moved.current += Math.abs(e.clientX - d[0]) + Math.abs(e.clientY - d[1]);
        Object.assign(c, { x: c.x - (e.clientX - d[0]) / c.k, y: c.y + (e.clientY - d[1]) / c.k, own: c.own || moved.current >= 4 });
        drag.current = [e.clientX, e.clientY];
        tick((n) => n + 1);
      }}
      onPointerUp={(e) => {
        drag.current = null;
        // Sürükleme görünümü kaydırır, tıklama nokta seçer.
        if (marks && drawing && moved.current < 4) mark(snap(e));
      }}
      onDoubleClick={() => ((cam.current.own = false), tick((n) => n + 1))}
    />
  );
}
