import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { loadPath, onSim, simOf } from "../cam";
import { len, t, unitName } from "../i18n";
import { actions, get, set, shapes, useApp } from "../store";
import { layoutScene, partsScene, sheetsOf } from "./build";
import { Flat } from "./flat";
import { drawPath } from "./path";
import { type Board, type Camera, type Drawer, outlineOf, pick, Renderer, type Scene, snapTo, toWorld } from "./scene";

type Point = [number, number];
/** Kanvasın üstüne çizilen geçici şeyler: seçim kutusu ve ölçü. */
interface Overlay { box: [Point, Point] | null; rule: [Point, Point] | null; mark: Point | null }

export function Canvas() {
  const { view, tab, selection, picked, tool, sheet, shapes: loaded, cuts, boot, route } = useApp();
  const gl = useRef<HTMLCanvasElement>(null), over = useRef<HTMLCanvasElement>(null), box = useRef<HTMLDivElement>(null);
  const renderer = useRef<Drawer>(null);
  const cam = useRef<Camera>({ x: 0, y: 0, k: 1 });
  const pending = useRef(0);
  // Ekran kartı yoksa veya bağlantısı koparsa çizim 2B tuvale geçer.
  const [flat, setFlat] = useState(false);
  const [ratio, setRatio] = useState(1.6);
  const [hover, setHover] = useState<{ x: number; y: number; name: string | null; grab: boolean } | null>(null);
  const layout = tab === "layout" && !!view && (!!view.result || view.released.length > 0);
  const sketch = useRef<Overlay>({ box: null, rule: null, mark: null });
  const scene = useMemo<Scene>(
    () => (!view ? { boards: [], items: [], numbers: false } : layout ? layoutScene(view, view.result, shapes, ratio, cuts) : partsScene(view, shapes, ratio)),
    // `loaded` geometri gelince sahneyi yeniler.
    [view, layout, ratio, loaded, cuts, boot?.settings.language, boot?.settings.unit],
  );
  // Kopya seçiliyse yalnız o, değilse seçili parçanın bütün kopyaları boyanır.
  const chosen = useMemo(() => {
    const parts = new Set(selection), copies = new Set(picked.map((k) => k.join(":")));
    return (it: { ref: number; copy: number }) => (layout && copies.size ? copies.has(`${it.ref}:${it.copy}`) : parts.has(it.ref));
  }, [selection, picked, layout]);
  // Takım yolu tek plakanındır ve arama bitince hesaplanır.
  const traced = layout && route && sheet !== null && !view?.running ? (sheetsOf(view!)[sheet]?.key ?? null) : null;
  useEffect(() => void loadPath(traced), [traced, view, boot?.settings]);
  const live = useRef({ scene, chosen, open: false, traced, sheet });
  Object.assign(live.current, { scene, chosen, traced, sheet });

  const paint = useCallback(() => {
    pending.current = 0;
    const r = renderer.current, o = over.current;
    if (!r || !o) return;
    r.draw(cam.current);
    labels(o, live.current.scene, cam.current);
    const { traced: key, sheet: i, scene: { boards } } = live.current, sim = simOf();
    if (key && i !== null && boards[i] && sim.path?.sheet === key) drawPath(o, cam.current, boards[i], sim);
    overlay(o, cam.current, sketch.current);
  }, []);
  const redraw = useCallback(() => {
    pending.current ||= requestAnimationFrame(paint);
  }, [paint]);

  const shown = useRef(route);
  shown.current = route;
  const fit = useCallback(() => {
    const el = box.current, { boards } = live.current.scene;
    if (!el || !boards.length) return;
    const only = layout && sheet !== null && boards[sheet] ? [boards[sheet]] : boards;
    const x0 = Math.min(...only.map((b) => b.x)), x1 = Math.max(...only.map((b) => b.x + (b.seen ?? b.w)));
    const y0 = Math.min(...only.map((b) => b.y)), y1 = Math.max(...only.map((b) => b.y + b.h));
    // Soldaki araç çubuğu ve alttaki benzetim çubuğu plakanın üstüne gelmesin.
    const below = shown.current ? Math.min(112, el.clientHeight / 4) : 0;
    const W = el.clientWidth - 98, H = el.clientHeight - 100 - below, k = Math.max(Math.min(W / (x1 - x0), H / (y1 - y0)), 1e-4);
    cam.current = { x: (x0 + x1) / 2 - 16 / k, y: (y0 + y1) / 2 - below / 2 / k, k };
    free.current = false;
    redraw();
  }, [layout, sheet, redraw]);
  // Kullanıcı görünüme dokunmadıysa pencere boyutu değişince yeniden sığdırılır.
  const free = useRef(false), refit = useRef(fit);
  refit.current = fit;
  useEffect(() => void (free.current || refit.current()), [route]);

  useEffect(() => onSim(() => {
    const { look } = simOf(), { sheet: i, scene: { boards }, traced: key } = live.current, b = i === null ? null : boards[i];
    if (look && b && key) {
      cam.current = { x: b.x + look[0], y: b.y + look[1], k: Math.max(cam.current.k, 4) };
      free.current = true;
      simOf().look = null;
    }
    redraw();
  }), [redraw]);

  useLayoutEffect(() => {
    const cv = gl.current!, lost = () => setFlat(true);
    try {
      renderer.current = flat ? new Flat(cv, shapes) : new Renderer(cv, shapes);
    } catch {
      return lost();
    }
    cv.addEventListener("webglcontextlost", lost);
    const size = new ResizeObserver(() => {
      const el = box.current!;
      setRatio(Math.round((el.clientWidth / Math.max(el.clientHeight, 1)) * 5) / 5);
      if (free.current) redraw();
      else refit.current();
    });
    size.observe(box.current!);
    // Tema sınıfı değişince renkler tazelenir.
    const theme = new MutationObserver(() => {
      renderer.current?.theme();
      renderer.current?.load(live.current.scene, live.current.chosen, false);
      redraw();
    });
    theme.observe(document.documentElement, { attributeFilter: ["data-theme"] });
    return () => (cv.removeEventListener("webglcontextlost", lost), size.disconnect(), theme.disconnect());
  }, [redraw, flat]);

  useEffect(() => {
    renderer.current?.load(scene, chosen, layout && !!view?.stale);
    redraw();
  }, [scene, chosen, layout, view?.stale, redraw, flat]);

  // Görünüm yalnız sahnenin düzeni değişince yeniden sığdırılır; iyileşen sonuç kamerayı oynatmaz.
  const frame = scene.boards.map((b) => `${b.x},${b.y},${b.w},${b.h}`).join(";");
  useEffect(fit, [frame, fit]);
  useEffect(() => {
    const f = () => fit();
    const z = (e: Event) => zoom((e as CustomEvent<number>).detail);
    window.addEventListener("snp-fit", f);
    window.addEventListener("snp-zoom", z);
    return () => (window.removeEventListener("snp-fit", f), window.removeEventListener("snp-zoom", z));
  });

  const zoom = (factor: number, px?: number, py?: number) => {
    const el = box.current!, c = cam.current;
    const dx = (px ?? el.clientWidth / 2) - el.clientWidth / 2, dy = el.clientHeight / 2 - (py ?? el.clientHeight / 2);
    const k = Math.min(Math.max(c.k * factor, 1e-4), 5000);
    cam.current = { x: c.x + dx / c.k - dx / k, y: c.y + dy / c.k - dy / k, k };
    free.current = true;
    redraw();
  };
  const world = (e: { clientX: number; clientY: number }): [number, number] => {
    const r = box.current!.getBoundingClientRect(), c = cam.current;
    return [c.x + (e.clientX - r.left - r.width / 2) / c.k, c.y - (e.clientY - r.top - r.height / 2) / c.k];
  };

  type Drag = { x: number; y: number; from: Point; moved: boolean; last: number; kind: "pan" | "box" | "part"; on: Set<number>; by: Point };
  const drag = useRef<Drag | null>(null);
  const fingers = useRef(new Map<number, Point>());
  // Araç veya görünüm değişince eski ölçü kalmaz.
  useEffect(() => {
    sketch.current = { box: null, rule: null, mark: null };
    redraw();
  }, [tool, layout, redraw]);

  const boardAt = ([x, y]: Point) => scene.boards.find((q) => x >= q.x && x <= q.x + q.w && y >= q.y && y <= q.y + q.h);
  const reach = () => 9 / cam.current.k;
  const measured = sketch.current.rule;
  const [, repaint] = useState(0);

  /** Seçili kopyaları bırakır; başka plakanın üstündeyse oraya geçer. */
  const drop = (d: Drag, snap: boolean) => {
    const first = scene.items[[...d.on][0]!]!, home = scene.boards[first.group]!;
    const target = boardAt([d.from[0] + d.by[0], d.from[1] + d.by[1]]);
    const to = target?.sheet ? target : home;
    // Plakalar ekranda yan yanadır; kayma hedef plakanın kendi sıfırına çevrilir.
    const by: Point = [d.by[0] + home.x - to.x, d.by[1] + home.y - to.y];
    const back = () => {
      renderer.current?.lift(d.on, null);
      redraw();
    };
    const items = [...d.on].map((j): [number, number] => [scene.items[j]!.ref, scene.items[j]!.copy]);
    void actions.move(by, 0, to.sheet, snap ? Math.min(12 / cam.current.k, 40) : 0, items).then((ok) => (ok ? actions.pick(items, false) : back()));
  };

  return (
    <div
      ref={box}
      className={`canvas ${tool}${hover?.grab ? " grab" : ""}`}
      tabIndex={0}
      role="application"
      aria-label={t(layout ? "layout" : "parts")}
      onWheel={(e) => {
        const r = box.current!.getBoundingClientRect();
        zoom(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0015)), e.clientX - r.left, e.clientY - r.top);
      }}
      onPointerDown={(e) => {
        if (e.button > 1) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        fingers.current.set(e.pointerId, [e.clientX, e.clientY]);
        const from = world(e), i = pick(scene, shapes, ...from, 90 / cam.current.k), it = i === null ? null : scene.items[i]!;
        const boxed = e.button === 0 && (tool === "box" || e.shiftKey) && fingers.current.size === 1;
        const held = !!it && picked.some((k) => k[0] === it.ref && k[1] === it.copy);
        // Fareyle seçili olmayan parça da tutulup taşınır; parmakla önce seçilir, yoksa kaydırma zorlaşır.
        const own = !boxed && e.button === 0 && tool === "move" && layout && !!it && it.copy >= 0 && (held || e.pointerType !== "touch") && !view?.running;
        const on = new Set(!own ? [] : held ? scene.items.flatMap((x, j) => (x.copy >= 0 && chosen(x) ? [j] : [])) : [i!]);
        drag.current = { x: e.clientX, y: e.clientY, from, moved: false, last: performance.now(), kind: boxed ? "box" : own ? "part" : "pan", on, by: [0, 0] };
      }}
      onPointerMove={(e) => {
        const d = drag.current, f = fingers.current;
        if (f.size === 2 && f.has(e.pointerId)) {
          const other = [...f].find(([id]) => id !== e.pointerId)![1], old = f.get(e.pointerId)!;
          const r = box.current!.getBoundingClientRect();
          const far = (p: Point) => Math.hypot(p[0] - other[0], p[1] - other[1]) || 1;
          zoom(far([e.clientX, e.clientY]) / far(old), (e.clientX + other[0]) / 2 - r.left, (e.clientY + other[1]) / 2 - r.top);
          f.set(e.pointerId, [e.clientX, e.clientY]);
          return;
        }
        const at = world(e);
        if (d) {
          const dx = e.clientX - d.x, dy = e.clientY - d.y;
          if (!d.moved && Math.hypot(dx, dy) < 4) return;
          const now = performance.now();
          if (d.moved) renderer.current?.pace(now - d.last);
          Object.assign(d, { x: e.clientX, y: e.clientY, moved: true, last: now });
          if (d.kind === "box") sketch.current.box = [d.from, at];
          else if (d.kind === "part") {
            d.by = [at[0] - d.from[0], at[1] - d.from[1]];
            renderer.current?.lift(d.on, d.by);
          } else {
            const c = cam.current;
            cam.current = { ...c, x: c.x - dx / c.k, y: c.y + dy / c.k };
            free.current = true;
          }
          redraw();
          return;
        }
        if (tool === "measure") {
          const mark = snapTo(scene, shapes, ...at, reach()), o = sketch.current;
          o.mark = mark ?? at;
          if (o.rule && live.current.open) o.rule = [o.rule[0], o.mark];
          redraw();
        }
        const i = pick(scene, shapes, ...at, 90 / cam.current.k), it = i === null ? null : scene.items[i]!, b = boardAt(at);
        setHover({ x: at[0] - (b?.x ?? 0), y: at[1] - (b?.y ?? 0), name: it?.name ?? null, grab: tool === "move" && layout && !!it && it.copy >= 0 && !view?.running });
      }}
      onPointerUp={(e) => {
        const d = drag.current;
        fingers.current.delete(e.pointerId);
        drag.current = null;
        if (!d || e.button !== 0) return;
        const more = e.ctrlKey || e.metaKey || e.shiftKey;
        if (d.moved && d.kind === "part") return drop(d, !e.altKey);
        if (d.moved && d.kind === "box") {
          const [a, b] = sketch.current.box!, x0 = Math.min(a[0], b[0]), x1 = Math.max(a[0], b[0]), y0 = Math.min(a[1], b[1]), y1 = Math.max(a[1], b[1]);
          sketch.current.box = null;
          redraw();
          // Soldan sağa: bütünüyle içindekiler. Sağdan sola: değdiği her şey.
          const inside = ([x, y]: Point) => x >= x0 && x <= x1 && y >= y0 && y <= y1;
          const hit = scene.items.filter((it) => (a[0] <= b[0] ? outlineOf(it, shapes).every(inside) : outlineOf(it, shapes).some(inside)));
          if (layout) return actions.pick(hit.filter((it) => it.copy >= 0).map((it) => [it.ref, it.copy]), e.ctrlKey || e.metaKey);
          return set({ selection: [...new Set([...(more && !d.moved ? selection : []), ...hit.map((it) => it.ref)])], picked: [] });
        }
        if (d.moved) return;
        if (tool === "measure") {
          const p = snapTo(scene, shapes, ...world(e), reach()) ?? world(e), o = sketch.current;
          if (live.current.open && o.rule) o.rule = [o.rule[0], p];
          else o.rule = [p, p];
          live.current.open = !live.current.open;
          repaint((n) => n + 1);
          return redraw();
        }
        const i = pick(scene, shapes, ...world(e), 90 / cam.current.k), it = i === null ? null : scene.items[i]!;
        const b = boardAt(world(e));
        if (layout && b && sheet !== null && scene.boards.indexOf(b) !== sheet) set({ sheet: scene.boards.indexOf(b) });
        if (it && layout && it.copy >= 0) actions.pick([[it.ref, it.copy]], more);
        else if (it) actions.select(it.ref, more);
        else set({ selection: [], picked: [] });
      }}
      onPointerCancel={(e) => {
        fingers.current.delete(e.pointerId);
        if (drag.current?.on.size) renderer.current?.lift(drag.current.on, null);
        drag.current = null;
        redraw();
      }}
      onPointerLeave={() => setHover(null)}
      onDoubleClick={() => tool === "move" && fit()}
      onKeyDown={(e) => {
        const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
        if (!way) return;
        e.preventDefault();
        const { picked: now, view: v } = get();
        const step = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
        // Seçim varsa parçayı, yoksa görünümü kaydırır.
        if (layout && now.length && !v?.running) return void actions.move([way[0]! * step, way[1]! * step]);
        const c = cam.current;
        cam.current = { ...c, x: c.x + (way[0]! * 60) / c.k, y: c.y + (way[1]! * 60) / c.k };
        free.current = true;
        redraw();
      }}
    >
      <canvas key={flat ? "2d" : "gl"} ref={gl} />
      <canvas ref={over} />
      {(hover || measured) && (
        <output className="cursor">
          {tool === "measure" && measured ? <Length a={measured[0]} b={measured[1]} /> : tool === "measure" ? t("measureHint") : <>{hover?.name && <b>{hover.name}</b>} x {len(hover?.x ?? 0)} · y {len(hover?.y ?? 0)} {unitName()}</>}
        </output>
      )}
    </div>
  );
}

const Length = ({ a, b }: { a: Point; b: Point }) => (
  <><b>{len(Math.hypot(b[0] - a[0], b[1] - a[1]), 2)} {unitName()}</b> x {len(Math.abs(b[0] - a[0]), 2)} · y {len(Math.abs(b[1] - a[1]), 2)}</>
);

/** Seçim kutusu ve ölçü çizgisi. */
function overlay(cv: HTMLCanvasElement, cam: Camera, o: Overlay) {
  const g = cv.getContext("2d")!, W = cv.clientWidth, H = cv.clientHeight, css = getComputedStyle(document.documentElement);
  const at = ([x, y]: Point): Point => [W / 2 + (x - cam.x) * cam.k, H / 2 - (y - cam.y) * cam.k];
  const accent = css.getPropertyValue("--accent");
  g.strokeStyle = g.fillStyle = accent;
  g.lineWidth = 1.5;
  if (o.box) {
    const [a, b] = o.box.map(at) as [Point, Point];
    g.setLineDash(a[0] <= b[0] ? [] : [6, 4]);
    g.strokeRect(a[0], a[1], b[0] - a[0], b[1] - a[1]);
    g.globalAlpha = 0.12;
    g.fillRect(a[0], a[1], b[0] - a[0], b[1] - a[1]);
    g.globalAlpha = 1;
    g.setLineDash([]);
  }
  if (o.mark) {
    const [x, y] = at(o.mark);
    g.strokeRect(x - 4, y - 4, 8, 8);
  }
  if (!o.rule) return;
  const [a, b] = o.rule.map(at) as [Point, Point], long = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (long < 1) return;
  const [nx, ny] = [(-(b[1] - a[1]) / long) * 6, ((b[0] - a[0]) / long) * 6];
  g.beginPath();
  g.moveTo(...a);
  g.lineTo(...b);
  for (const p of [a, b]) {
    g.moveTo(p[0] - nx, p[1] - ny);
    g.lineTo(p[0] + nx, p[1] + ny);
  }
  g.stroke();
  const text = `${len(Math.hypot(o.rule[1][0] - o.rule[0][0], o.rule[1][1] - o.rule[0][1]), 2)} ${unitName()}`;
  g.font = "600 13px 'IBM Plex Sans', sans-serif";
  const w = g.measureText(text).width + 12, x = (a[0] + b[0]) / 2 - w / 2, y = (a[1] + b[1]) / 2 - 22;
  g.fillStyle = css.getPropertyValue("--raised");
  g.fillRect(x, y - 11, w, 20);
  g.fillStyle = css.getPropertyValue("--ink");
  g.fillText(text, x + 6, y + 4);
}

/** Plaka başlıkları ve parça numaraları: yazı ayrı bir 2B katmanda. */
function labels(cv: HTMLCanvasElement, scene: Scene, cam: Camera) {
  const r = devicePixelRatio, W = cv.clientWidth, H = cv.clientHeight;
  if (cv.width !== Math.round(W * r) || cv.height !== Math.round(H * r)) Object.assign(cv, { width: Math.round(W * r), height: Math.round(H * r) });
  const g = cv.getContext("2d")!;
  g.setTransform(r, 0, 0, r, 0, 0);
  g.clearRect(0, 0, W, H);
  const css = getComputedStyle(document.documentElement);
  const sx = (x: number) => W / 2 + (x - cam.x) * cam.k, sy = (y: number) => H / 2 - (y - cam.y) * cam.k;
  g.fillStyle = css.getPropertyValue("--muted");
  g.font = "500 12px 'IBM Plex Sans', sans-serif";
  g.textBaseline = "alphabetic";
  for (const b of scene.boards) details(g, b, sx, sy, cam.k, css);
  bands(g, scene, sx, sy, cam.k);
  g.fillStyle = css.getPropertyValue("--muted");
  g.font = "500 12px 'IBM Plex Sans', sans-serif";
  for (const b of scene.boards) {
    const x = sx(b.x), y = sy(b.y + b.h), room = b.w * cam.k;
    if (x > W || x + room < 0 || y > H + 20 || sy(b.y) < 0 || room < 60) continue;
    g.fillText(fitText(g, b.title, Math.max(room, 90)), x, y - 7);
  }
  if (!scene.numbers) return;
  g.fillStyle = css.getPropertyValue("--ink");
  g.textAlign = "center";
  let left = 1500;
  for (const it of scene.items) {
    const s = shapes.get(it.shape);
    if (!s) continue;
    const size = Math.min(s.label[1] * cam.k * 1.1, 15), bar = scene.boards[it.group];
    if (size < 7 && !bar?.bar) continue;
    const [x, y] = toWorld(it, s.label[0]).map((v, i) => (i ? sy(v) : sx(v))) as [number, number];
    if (x < 0 || y < 0 || x > W || y > H) continue;
    if (bar?.bar) {
      const room = s.size[0] * cam.k, both = `${it.hue + 1} · ${len(s.size[0])}`;
      g.font = "500 12px 'IBM Plex Sans', sans-serif";
      if (room > 14) g.fillText(g.measureText(both).width < room - 6 ? both : String(it.hue + 1), x, sy(bar.y) + 15);
      continue;
    }
    if (!left--) break;
    g.font = `600 ${size.toFixed(1)}px 'IBM Plex Sans', sans-serif`;
    g.fillText(String(it.hue + 1), x, y + size * 0.36);
    if (it.pinned) {
      g.beginPath();
      g.arc(x, y - size * 0.95, size * 0.2, 0, 7);
      g.fill();
    }
  }
  g.textAlign = "start";
}

type To = (v: number) => number;

/** Kumaş deseni, kalite bölgeleri ve testere kesimleri. */
function details(g: CanvasRenderingContext2D, b: Board, sx: To, sy: To, k: number, css: CSSStyleDeclaration) {
  const line = (x1: number, y1: number, x2: number, y2: number) => {
    g.beginPath();
    g.moveTo(sx(b.x + x1), sy(b.y + y1));
    g.lineTo(sx(b.x + x2), sy(b.y + y2));
    g.stroke();
  };
  g.save();
  if (b.weave) {
    const { step, offset } = b.weave;
    g.strokeStyle = css.getPropertyValue("--mark");
    g.globalAlpha = 0.35;
    for (const a of [0, 1] as const) {
      // Çok uzaktan bakınca desen çizgileri tek renge dönüşmesin.
      if (!step[a] || step[a] * k < 5) continue;
      for (let at = offset[a] % step[a]; at <= (a ? b.h : b.w); at += step[a]) a ? line(0, at, b.w, at) : line(at, 0, at, b.h);
    }
    g.globalAlpha = 1;
  }
  g.textAlign = "center";
  if (b.zones?.length && b.outline?.length) {
    // Postun dışına taşan bölge çizilmez.
    g.beginPath();
    b.outline.forEach(([x, y], i) => (i ? g.lineTo(sx(b.x + x), sy(b.y + y)) : g.moveTo(sx(b.x + x), sy(b.y + y))));
    g.clip();
  }
  for (const z of b.zones ?? []) {
    const p = z.shape.map(([x, y]) => [sx(b.x + x), sy(b.y + y)] as const);
    g.beginPath();
    p.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
    g.closePath();
    g.fillStyle = g.strokeStyle = css.getPropertyValue("--warn");
    g.globalAlpha = 0.13;
    g.fill();
    g.globalAlpha = 1;
    g.setLineDash([5, 4]);
    g.stroke();
    g.setLineDash([]);
    const xs = p.map((q) => q[0]), ys = p.map((q) => q[1]), left = Math.min(...xs), right = Math.max(...xs), top = Math.min(...ys);
    if (right - left < 26) continue;
    g.font = "600 12px 'IBM Plex Sans', sans-serif";
    // Numara, bölgenin post içinde kalan ucuna yazılır.
    const inner = left < sx(b.x + b.w * 0.02) ? right - 9 : left + 9;
    g.fillText(String(z.grade), inner, b.outline?.length && Math.max(...ys) - top > b.h * k * 0.8 ? (top + Math.max(...ys)) / 2 : top + 15);
  }
  const color = css.getPropertyValue("--mark"), taken: [number, number][] = [];
  g.strokeStyle = color;
  g.font = "600 10px 'IBM Plex Sans', sans-serif";
  // Küçük görünen plakada yalnız ilk kesimlerin numarası okunur.
  const small = Math.max(b.w, b.h) * k < 420;
  let n = 0;
  for (const [stage, x1, y1, x2, y2] of b.cuts ?? []) {
    g.lineWidth = stage <= 1 ? 1.8 : 1;
    g.setLineDash(stage ? [7, 3] : [2, 3]);
    line(x1, y1, x2, y2);
    // Kenar tıraşının numarası kesim listesindedir.
    if (!stage || !++n) continue;
    const long = Math.hypot(x2 - x1, y2 - y1) * k;
    const [x, y] = [sx(b.x + x1 + (x2 - x1) * (9 / Math.max(long, 1))), sy(b.y + y1 + (y2 - y1) * (9 / Math.max(long, 1)))];
    if (long < 34 || (small && stage > 1) || taken.some((q) => Math.hypot(q[0] - x, q[1] - y) < 17)) continue;
    taken.push([x, y]);
    g.setLineDash([]);
    g.fillStyle = css.getPropertyValue("--raised");
    g.beginPath();
    g.arc(x, y, 8, 0, 7);
    g.fill();
    g.lineWidth = 1;
    g.stroke();
    g.fillStyle = color;
    g.fillText(String(n), x, y + 3.5);
  }
  g.restore();
}

/** Kenar bandı: bantlı kenarın iç tarafında kalın çizgi; kâğıttaki simgenin aynısı. */
function bands(g: CanvasRenderingContext2D, scene: Scene, sx: To, sy: To, k: number) {
  g.save();
  g.strokeStyle = "#d67a00";
  g.lineWidth = Math.min(4, Math.max(1.5, 14 * k));
  const d = g.lineWidth / 2 / k;
  g.beginPath();
  for (const it of scene.items) {
    const s = it.bands && shapes.get(it.shape);
    if (!s || Math.min(...s.size) * k < 8) continue;
    const [w, h] = s.size, sides: [Point, Point][] = [[[d, 0], [d, h]], [[0, d], [w, d]], [[w - d, 0], [w - d, h]], [[0, h - d], [w, h - d]]];
    sides.forEach((q, i) => {
      if (!it.bands![i]) return;
      const [a, b] = q.map((p) => toWorld(it, p)) as [Point, Point];
      g.moveTo(sx(a[0]), sy(a[1]));
      g.lineTo(sx(b[0]), sy(b[1]));
    });
  }
  g.stroke();
  g.restore();
}

function fitText(g: CanvasRenderingContext2D, text: string, room: number): string {
  if (g.measureText(text).width <= room) return text;
  let s = text;
  while (s.length > 1 && g.measureText(s + "…").width > room) s = s.slice(0, -1);
  return s.trimEnd() + "…";
}
