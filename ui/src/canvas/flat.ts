import type { Op, Shape } from "../types";
import { type Board, type Camera, type Drawer, INK, type Item, type Scene, tint } from "./scene";

interface Paths { far: Path2D; near: Path2D; cut: Path2D; marks: { style: number; path: Path2D }[]; radius: number }

const trace = (p: Path2D, points: number[], closed: boolean) => {
  for (let i = 0; i < points.length; i += 2) i ? p.lineTo(points[i]!, points[i + 1]!) : p.moveTo(points[i]!, points[i + 1]!);
  if (closed) p.closePath();
};

/** WebGL2 açılmayan tarayıcı ve bilgisayarlar için aynı sahneyi 2B tuvale çizer; görünüm aynıdır, çok parçada yavaştır. */
export class Flat implements Drawer {
  private g: CanvasRenderingContext2D;
  private paths = new Map<string, Paths>();
  private scene: Scene = { items: [], boards: [], numbers: false };
  private fills: string[] = [];
  private lifted: { on: Set<number>; dx: number; dy: number } | null = null;
  private colors = new Map<string, string>();
  private slow = 0;
  private fine = true;

  constructor(private canvas: HTMLCanvasElement, private shapes: Map<string, Shape>) {
    this.g = canvas.getContext("2d", { alpha: false })!;
  }

  theme() {
    this.colors.clear();
  }

  private color(name: string): string {
    let c = this.colors.get(name);
    if (!c) this.colors.set(name, (c = getComputedStyle(document.documentElement).getPropertyValue(name).trim()));
    return c;
  }

  private path(key: string): Paths | null {
    const known = this.paths.get(key), s = this.shapes.get(key);
    if (known || !s) return known ?? null;
    const whole = (l: Shape["far"]) => {
      const p = new Path2D();
      for (const ring of [l.outer, ...l.holes]) trace(p, ring, true);
      return p;
    };
    const lines = (list: { points: number[]; closed: boolean }[]) => {
      const p = new Path2D();
      for (const l of list) trace(p, l.points, l.closed);
      return p;
    };
    const made: Paths = {
      far: whole(s.far), near: whole(s.near), cut: lines(s.strokes), radius: Math.hypot(...s.size),
      marks: [...new Set(s.lines.map((l) => l.style))].map((style) => ({ style, path: lines(s.lines.filter((l) => l.style === style)) })),
    };
    this.paths.set(key, made);
    return made;
  }

  load(scene: Scene, selected: (it: Item) => boolean, faded: boolean) {
    this.scene = scene;
    this.lifted = null;
    const dark = document.documentElement.dataset.theme === "dark";
    this.fills = scene.items.map((it) => {
      if (selected(it)) return this.color("--chosen");
      const [r, g, b] = tint(it.hue, dark, faded || !!scene.boards[it.group]!.frozen);
      return `rgb(${r * 255} ${g * 255} ${b * 255})`;
    });
  }

  lift(on: Set<number>, by: [number, number] | null) {
    this.lifted = by && { on, dx: by[0], dy: by[1] };
  }

  draw(cam: Camera) {
    const { g, canvas: cv } = this, r = Math.min(devicePixelRatio, 2);
    const W = Math.max(1, Math.round(cv.clientWidth * r)), H = Math.max(1, Math.round(cv.clientHeight * r));
    if (cv.width !== W || cv.height !== H) Object.assign(cv, { width: W, height: H });
    const k = cam.k * r, hw = W / 2 / k, hh = H / 2 / k;
    const near = (x: number, y: number, m: number) => Math.abs(x - cam.x) <= hw + m && Math.abs(y - cam.y) <= hh + m;
    /** Dünya konumu `x, y` tuvalin sıfırı olur; büyük sayılar matrise girmez. */
    const move = (x: number, y: number) => g.setTransform(k, 0, 0, -k, W / 2 + (x - cam.x) * k, H / 2 - (y - cam.y) * k);
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.fillStyle = this.color("--bench");
    g.fillRect(0, 0, W, H);
    g.lineJoin = g.lineCap = "round";
    for (const b of this.scene.boards) if (b.paper && near(b.x + b.w / 2, b.y + b.h / 2, Math.max(b.w, b.h) / 2)) this.board(b, k, r, () => move(b.x, b.y));
    this.scene.items.forEach((it, i) => {
      const p = this.path(it.shape), up = this.lifted?.on.has(i) ? this.lifted : null;
      if (!p) return;
      const x = it.x + (up?.dx ?? 0), y = it.y + (up?.dy ?? 0), big = p.radius * k;
      if (big < 0.7 || !near(x, y, p.radius)) return;
      move(x, y);
      g.rotate(it.angle);
      if (it.mirror) g.scale(-1, 1);
      g.fillStyle = this.fills[i]!;
      g.fill(big > 240 ? p.near : p.far, "evenodd");
      if (big < 14 || (!this.fine && big < 120)) return;
      g.lineWidth = ((big > 700 ? 1.5 : 1.1) * r) / k;
      g.strokeStyle = this.color("--ink");
      g.globalAlpha = big > 700 ? 1 : 0.75;
      g.stroke(big > 240 ? p.cut : p.far);
      g.globalAlpha = 1;
      if (big > 90) for (const m of p.marks) {
        g.strokeStyle = this.color(INK[(it.ops[m.style] ?? "cut") as Op]);
        g.stroke(m.path);
      }
    });
  }

  private board(b: Board, k: number, r: number, place: () => void) {
    const { g } = this;
    place();
    const ring = (points: [number, number][], fill: string, width: number) => {
      g.beginPath();
      points.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
      g.closePath();
      g.fillStyle = this.color(fill);
      g.fill();
      g.strokeStyle = this.color("--sheet-edge");
      g.lineWidth = (width * r) / k;
      g.stroke();
    };
    if (b.outline?.length) ring(b.outline, "--sheet", 1.5);
    else {
      g.fillStyle = this.color("--sheet");
      g.fillRect(0, 0, b.w, b.h);
      if (b.rest) {
        g.fillStyle = this.color("--rest");
        g.fillRect(...b.rest);
      }
      const e = b.edge ?? 0, [l, t, w, u] = b.margins ?? [0, 0, 0, 0];
      if ((e + Math.max(l, t, w, u)) * k > 3) {
        g.strokeStyle = this.color("--guide");
        g.lineWidth = r / k;
        g.strokeRect(e + l, e + t, b.w - 2 * e - l - w, b.h - 2 * e - t - u);
      }
      g.strokeStyle = this.color("--sheet-edge");
      g.lineWidth = (1.5 * r) / k;
      g.strokeRect(0, 0, b.w, b.h);
    }
    for (const d of b.defects ?? []) ring(d, "--bench", 1);
  }

  /** Kaydırma üst üste yavaşsa küçük parçaların çizgisi bırakılır. */
  pace(ms: number) {
    this.slow = ms > 60 ? this.slow + 1 : 0;
    if (this.slow > 8) this.fine = false;
  }
}
