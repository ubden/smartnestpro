import earcut from "earcut";
import type { Slice } from "../store";
import type { Op, Plate, Shape, Style, Weave } from "../types";

/** Sahnedeki bir kopya: parça sıfırının dünya konumu (mm), açı ve ayna. */
export interface Item { shape: string; x: number; y: number; angle: number; mirror: boolean; group: number; hue: number; ref: number; copy: number; pinned?: boolean; name: string; ops: Op[]; styles: Style[]; /** Bantlı kenarlar: sol, alt, sağ, üst. */ bands?: boolean[] }
/** Plaka veya (parça görünümünde) boş yüzey. `y` yukarı bakar. */
export interface Board { /** Çubuk: parça numarası ve boyu altına yazılır. */ bar?: boolean; /** Topun kesilen bölümü; sığdırınca bomboş kalanı değil burası görünür. */ seen?: number; x: number; y: number; w: number; h: number; title: string; /** Bütün kalan dikdörtgen: x, y, en, boy. */ rest?: [number, number, number, number]; zones?: Plate["zones"]; weave?: Weave | null; cuts?: Slice[]; edge?: number; margins?: [number, number, number, number]; outline?: [number, number][]; defects?: [number, number][][]; frozen?: boolean; /** Sonuçtaki plaka kimliği; yayımlanmışta yoktur. */ sheet?: string; paper: boolean }
export interface Scene { items: Item[]; boards: Board[]; numbers: boolean }
export interface Camera { x: number; y: number; k: number }

const HEAD = `#version 300 es
precision highp float;
uniform vec4 view;   // plaka sıfırına göre kamera (mm) ve mm → ekran ölçeği
uniform vec2 px;     // bir pikselin ekran birimi
vec2 place(vec2 p, vec4 t) {
  if (t.w > 0.5) p.x = -p.x;
  float c = cos(t.z), s = sin(t.z);
  return (vec2(c * p.x - s * p.y, s * p.x + c * p.y) + t.xy - view.xy) * view.zw;
}`;
const FILL_V = `${HEAD}
layout(location=0) in vec2 p; layout(location=1) in vec4 t; layout(location=2) in vec4 c;
out vec4 col;
void main() { gl_Position = vec4(place(p, t), 0, 1); col = c; }`;
const LINE_V = `${HEAD}
uniform float width;
layout(location=0) in vec4 ab; layout(location=1) in vec4 t; layout(location=2) in vec4 c;
out vec4 col;
void main() {
  vec2 a = place(ab.xy, t), b = place(ab.zw, t);
  vec2 d = (b - a) / px; d /= max(length(d), 1e-6);
  vec2 n = vec2(-d.y, d.x);
  vec2 q = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  gl_Position = vec4(mix(a, b, q.x) + ((q.y - .5) * n + (q.x - .5) * d * .6) * width * px, 0, 1);
  col = c;
}`;
const FRAG = `#version 300 es
precision highp float; in vec4 col; out vec4 o; void main() { o = vec4(col.rgb * col.a, col.a); }`;

type Rgba = [number, number, number, number];
interface Mesh { vao: WebGLVertexArrayObject; buffer: WebGLBuffer; count: number }
interface Baked { fill: [Mesh, Mesh]; far: Mesh; cut: Mesh; marks: { style: number; mesh: Mesh }[]; radius: number }
/** Aynı plakadaki aynı şekil tek çizim çağrısıdır. */
interface Batch { shape: string; board: number; items: number[]; offset: number; ops: Op[]; styles: Style[] }

export const INK: Record<Op, string> = { cut: "--cut", mark: "--mark", bend: "--bend", ignore: "--faint" };

/** Sahneyi çizen: ekran kartıyla `Renderer`, WebGL2 yoksa `Flat`. */
export interface Drawer {
  theme(): void;
  load(scene: Scene, selected: (it: Item) => boolean, faded: boolean): void;
  lift(on: Set<number>, by: [number, number] | null): void;
  draw(cam: Camera): void;
  pace(ms: number): void;
}

export class Renderer implements Drawer {
  private gl: WebGL2RenderingContext;
  private fill: WebGLProgram;
  private line: WebGLProgram;
  private at = new Map<WebGLProgram, Record<string, WebGLUniformLocation | null>>();
  private baked = new Map<string, Baked>();
  private instance: WebGLBuffer;
  private solid: Mesh;
  private frame: Mesh;
  private batches: Batch[] = [];
  /** Sürüklenen kopyaların ekran kartındaki yeri ve o anki kayması. */
  private slots = new Map<number, number>();
  private lifted: { on: Set<number>; dx: number; dy: number } | null = null;
  private scene: Scene = { items: [], boards: [], numbers: false };
  private colors = new Map<string, Rgba>();
  private slow = 0;
  /** Yavaş ekran kartında kendiliğinden düşer: 2 tam, 1 ince çizgisiz, 0 yarım çözünürlük. */
  quality = 2;
  drawn = { calls: 0, ms: 0 };

  constructor(private canvas: HTMLCanvasElement, private shapes: Map<string, Shape>) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: false, powerPreference: "high-performance" });
    if (!gl) throw new Error("WebGL2");
    this.gl = gl;
    const make = (v: string) => {
      const p = gl.createProgram();
      for (const [kind, source] of [[gl.VERTEX_SHADER, v], [gl.FRAGMENT_SHADER, FRAG]] as const) {
        const s = gl.createShader(kind)!;
        gl.shaderSource(s, source);
        gl.compileShader(s);
        gl.attachShader(p, s);
      }
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "WebGL");
      this.at.set(p, Object.fromEntries(["view", "px", "width"].map((n) => [n, gl.getUniformLocation(p, n)])));
      return p;
    };
    this.fill = make(FILL_V);
    this.line = make(LINE_V);
    this.instance = gl.createBuffer();
    this.solid = this.mesh(new Float32Array([0, 0, 1, 0, 1, 1, 0, 0, 1, 1, 0, 1]), 2, false);
    this.frame = this.mesh(new Float32Array(16), 4, true);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  private mesh(data: Float32Array, size: 2 | 4, instanced: boolean): Mesh {
    const gl = this.gl;
    const vao = gl.createVertexArray(), buffer = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, size, gl.FLOAT, false, 0, 0);
    if (instanced) gl.vertexAttribDivisor(0, 1);
    return { vao, buffer, count: data.length / size };
  }

  private bake(key: string): Baked | null {
    const known = this.baked.get(key);
    const s = this.shapes.get(key);
    if (known || !s) return known ?? null;
    const triangles = (l: Shape["far"]) => {
      const flat = l.outer.concat(...l.holes);
      let n = l.outer.length / 2;
      const starts = l.holes.map((h) => ((n += h.length / 2), n - h.length / 2));
      const out = new Float32Array(earcut(flat, starts).flatMap((i) => [flat[2 * i]!, flat[2 * i + 1]!]));
      return this.mesh(out, 2, false);
    };
    const lines = (list: { points: number[]; closed: boolean }[]) =>
      this.mesh(
        new Float32Array(
          list.flatMap(({ points: p, closed }) => {
            const n = p.length / 2, out: number[] = [];
            for (let i = 0; i < (closed ? n : n - 1); i++) {
              const j = (i + 1) % n;
              out.push(p[2 * i]!, p[2 * i + 1]!, p[2 * j]!, p[2 * j + 1]!);
            }
            return out;
          }),
        ),
        4,
        true,
      );
    const styles = [...new Set(s.lines.map((l) => l.style))];
    const b: Baked = {
      fill: [triangles(s.far), triangles(s.near)],
      far: lines([s.far.outer, ...s.far.holes].map((points) => ({ points, closed: true }))),
      cut: lines(s.strokes),
      marks: styles.map((style) => ({ style, mesh: lines(s.lines.filter((l) => l.style === style)) })),
      radius: Math.hypot(...s.size),
    };
    this.baked.set(key, b);
    return b;
  }

  /** Tema değişince renkler yeniden okunur. */
  theme() {
    this.colors.clear();
  }

  private color(name: string, alpha = 1): Rgba {
    const key = name + alpha;
    let c = this.colors.get(key);
    if (!c) {
      const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
      const n = parseInt(v.slice(1), 16);
      c = [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255, alpha];
      this.colors.set(key, c);
    }
    return c;
  }

  load(scene: Scene, selected: (it: Item) => boolean, faded: boolean) {
    this.scene = scene;
    const groups = new Map<string, Batch>();
    scene.items.forEach((it, i) => {
      const k = `${it.group}/${it.shape}/${it.ref}`;
      let b = groups.get(k);
      if (!b) groups.set(k, (b = { shape: it.shape, board: it.group, items: [], offset: 0, ops: it.ops, styles: it.styles }));
      b.items.push(i);
    });
    this.batches = [...groups.values()];
    this.slots.clear();
    this.lifted = null;
    const data = new Float32Array(scene.items.length * 8);
    const dark = document.documentElement.dataset.theme === "dark";
    let w = 0;
    for (const b of this.batches) {
      b.offset = w;
      const board = scene.boards[b.board]!;
      for (const i of b.items) {
        const it = scene.items[i]!;
        const on = selected(it);
        const c = on ? this.color("--chosen") : tint(it.hue, dark, faded || !!board.frozen);
        data.set([it.x - board.x, it.y - board.y, it.angle, it.mirror ? 1 : 0, c[0], c[1], c[2], 1], w * 8);
        this.slots.set(i, w);
        w++;
      }
    }
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.instance);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.DYNAMIC_DRAW);
  }

  /** Sürükleme sırasında kopyaları kaydırır; sahne değişmez. `null`: yerine döner. */
  lift(on: Set<number>, by: [number, number] | null) {
    const gl = this.gl;
    this.lifted = by && { on, dx: by[0], dy: by[1] };
    gl.bindBuffer(gl.ARRAY_BUFFER, this.instance);
    for (const i of on) {
      const it = this.scene.items[i]!, b = this.scene.boards[it.group]!;
      gl.bufferSubData(gl.ARRAY_BUFFER, this.slots.get(i)! * 32, new Float32Array([it.x - b.x + (by?.[0] ?? 0), it.y - b.y + (by?.[1] ?? 0)]));
    }
  }

  private use(program: WebGLProgram, cam: Camera, board: Board, W: number, H: number, width: number) {
    const gl = this.gl, u = this.at.get(program)!;
    gl.useProgram(program);
    // Fark çift duyarlıkla alınır; ekran kartına küçük sayılar gider, yakında titreme olmaz.
    gl.uniform4f(u.view!, cam.x - board.x, cam.y - board.y, (2 * cam.k) / W, (2 * cam.k) / H);
    gl.uniform2f(u.px!, 2 / W, 2 / H);
    if (u.width) gl.uniform1f(u.width, width);
  }

  private rect(cam: Camera, b: Board, r: [number, number, number, number], W: number, H: number, fill: Rgba | null, stroke: Rgba | null, width = 1) {
    const gl = this.gl;
    const [x, y, w, h] = r;
    if (fill) {
      this.use(this.fill, cam, b, W, H, 0);
      gl.bindVertexArray(this.solid.vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.solid.buffer);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([x, y, x + w, y, x + w, y + h, x, y, x + w, y + h, x, y + h]), gl.DYNAMIC_DRAW);
      gl.disableVertexAttribArray(1);
      gl.disableVertexAttribArray(2);
      gl.vertexAttrib4f(1, 0, 0, 0, 0);
      gl.vertexAttrib4f(2, ...fill);
      gl.drawArrays(gl.TRIANGLES, 0, 6);
    }
    if (stroke) {
      this.use(this.line, cam, b, W, H, width);
      gl.bindVertexArray(this.frame.vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.frame.buffer);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([x, y, x + w, y, x + w, y, x + w, y + h, x + w, y + h, x, y + h, x, y + h, x, y]), gl.DYNAMIC_DRAW);
      gl.disableVertexAttribArray(1);
      gl.disableVertexAttribArray(2);
      gl.vertexAttrib4f(1, 0, 0, 0, 0);
      gl.vertexAttrib4f(2, ...stroke);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, 4);
    }
    this.drawn.calls += 2;
  }

  /** Düzensiz artık ve kusurlu bölge; sayıları az olduğu için her karede yeniden kurulur. */
  private poly(cam: Camera, b: Board, ring: [number, number][], W: number, H: number, fill: Rgba, stroke: Rgba, width: number) {
    const gl = this.gl, flat = ring.flat();
    const put = (m: Mesh, data: number[]) => {
      gl.bindVertexArray(m.vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, m.buffer);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.DYNAMIC_DRAW);
      gl.disableVertexAttribArray(1);
      gl.disableVertexAttribArray(2);
      gl.vertexAttrib4f(1, 0, 0, 0, 0);
    };
    const triangles = earcut(flat).flatMap((i) => [flat[2 * i]!, flat[2 * i + 1]!]);
    this.use(this.fill, cam, b, W, H, 0);
    put(this.solid, triangles);
    gl.vertexAttrib4f(2, ...fill);
    gl.drawArrays(gl.TRIANGLES, 0, triangles.length / 2);
    this.use(this.line, cam, b, W, H, width);
    put(this.frame, ring.flatMap((p, i) => [...p, ...ring[(i + 1) % ring.length]!]));
    gl.vertexAttrib4f(2, ...stroke);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, ring.length);
    this.drawn.calls += 2;
  }

  draw(cam: Camera) {
    const began = performance.now();
    const gl = this.gl, cv = this.canvas;
    const ratio = Math.min(devicePixelRatio, 2) * (this.quality === 0 ? 0.6 : 1);
    const W = Math.max(1, Math.round(cv.clientWidth * ratio)), H = Math.max(1, Math.round(cv.clientHeight * ratio));
    if (cv.width !== W || cv.height !== H) Object.assign(cv, { width: W, height: H });
    const c = { ...cam, k: cam.k * ratio };
    const hw = W / 2 / c.k, hh = H / 2 / c.k;
    const seen = (b: Board, m = 0) => b.x < cam.x + hw + m && b.x + b.w > cam.x - hw - m && b.y < cam.y + hh + m && b.y + b.h > cam.y - hh - m;
    this.drawn.calls = 0;
    gl.viewport(0, 0, W, H);
    gl.clearColor(...this.color("--bench"));
    gl.clear(gl.COLOR_BUFFER_BIT);
    for (const b of this.scene.boards) {
      if (!b.paper || !seen(b)) continue;
      if (b.outline?.length) {
        this.poly(c, b, b.outline, W, H, this.color("--sheet"), this.color("--sheet-edge"), 1.5 * ratio);
        for (const d of b.defects ?? []) this.poly(c, b, d, W, H, this.color("--bench"), this.color("--sheet-edge"), ratio);
        continue;
      }
      this.rect(c, b, [0, 0, b.w, b.h], W, H, this.color("--sheet"), null);
      if (b.rest) this.rect(c, b, b.rest, W, H, this.color("--rest"), null);
      const e = b.edge ?? 0, [l, t, r, u] = b.margins ?? [0, 0, 0, 0];
      if ((e + Math.max(l, t, r, u)) * c.k > 3) this.rect(c, b, [e + l, e + t, b.w - 2 * e - l - r, b.h - 2 * e - t - u], W, H, null, this.color("--guide"), ratio);
      for (const d of b.defects ?? []) this.poly(c, b, d, W, H, this.color("--bench"), this.color("--sheet-edge"), ratio);
      this.rect(c, b, [0, 0, b.w, b.h], W, H, null, this.color("--sheet-edge"), 1.5 * ratio);
    }
    for (const batch of this.batches) {
      const board = this.scene.boards[batch.board]!;
      const m = this.bake(batch.shape);
      if (!m || !seen(board, m.radius)) continue;
      const big = m.radius * c.k;
      if (big < 0.7) continue;
      const near = big > 240;
      this.use(this.fill, c, board, W, H, 0);
      const f = m.fill[near ? 1 : 0];
      gl.bindVertexArray(f.vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.instance);
      for (const [slot, at] of [[1, 0], [2, 16]] as const) {
        gl.enableVertexAttribArray(slot);
        gl.vertexAttribPointer(slot, 4, gl.FLOAT, false, 32, batch.offset * 32 + at);
        gl.vertexAttribDivisor(slot, 1);
      }
      gl.drawArraysInstanced(gl.TRIANGLES, 0, f.count, batch.items.length);
      this.drawn.calls++;
      if (big < 14 || (this.quality < 2 && big < 120)) continue;
      this.use(this.line, c, board, W, H, (big > 700 ? 1.5 : 1.1) * ratio);
      const ink = this.color("--ink", big > 700 ? 1 : 0.75);
      const strokes: [Mesh, Rgba][] = [[big > 240 ? m.cut : m.far, ink]];
      if (big > 90) for (const k of m.marks) strokes.push([k.mesh, this.color(INK[batch.ops[k.style] ?? "cut"])]);
      for (const i of batch.items) {
        const own = this.scene.items[i]!, up = this.lifted?.on.has(i) ? this.lifted : null;
        const it = up ? { ...own, x: own.x + up.dx, y: own.y + up.dy } : own;
        if (Math.abs(it.x - cam.x) > hw + m.radius || Math.abs(it.y - cam.y) > hh + m.radius) continue;
        for (const [mesh, rgba] of strokes) {
          gl.bindVertexArray(mesh.vao);
          gl.vertexAttrib4f(1, it.x - board.x, it.y - board.y, it.angle, it.mirror ? 1 : 0);
          gl.vertexAttrib4f(2, ...rgba);
          gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, mesh.count);
          this.drawn.calls++;
        }
      }
    }
    this.drawn.ms = performance.now() - began;
  }

  /** Kaydırma sırasında ölçülen kare süresi; üst üste yavaşsa ayrıntı düşer. */
  pace(ms: number) {
    this.slow = ms > 45 && ms < 1000 ? this.slow + 1 : Math.max(0, this.slow - 1);
    if (this.slow > 12 && this.quality > 0) {
      this.quality--;
      this.slow = 0;
    }
  }
}

/** Parça rengi: aynı parlaklıkta, birbirinden ayrılan soluk tonlar. */
export function tint(hue: number, dark: boolean, faded: boolean): [number, number, number] {
  const h = (hue * 137.508 + 205) % 360, s = faded ? 0.06 : dark ? 0.3 : 0.42, l = dark ? 0.42 : 0.8;
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return [f(0), f(8), f(4)];
}

/** Dünyadaki noktanın altındaki kopya. Boş bir deliğe basıldıysa ve delik `small`dan küçükse onu çevreleyen parça. */
export function pick(scene: Scene, shapes: Map<string, Shape>, x: number, y: number, small = 0): number | null {
  let around: number | null = null, least = Infinity;
  for (let i = scene.items.length - 1; i >= 0; i--) {
    const it = scene.items[i]!, s = shapes.get(it.shape);
    if (!s) continue;
    const dx = x - it.x, dy = y - it.y;
    if (Math.hypot(dx, dy) > Math.hypot(...s.size)) continue;
    const c = Math.cos(it.angle), n = Math.sin(it.angle);
    const px = (c * dx + n * dy) * (it.mirror ? -1 : 1), py = -n * dx + c * dy;
    const inside = (r: number[]) => {
      let odd = false;
      for (let a = 0, b = r.length - 2; a < r.length; b = a, a += 2)
        if (r[a + 1]! > py !== r[b + 1]! > py && px < ((r[b]! - r[a]!) * (py - r[a + 1]!)) / (r[b + 1]! - r[a + 1]!) + r[a]!) odd = !odd;
      return odd;
    };
    if (!inside(s.far.outer)) continue;
    const hole = s.far.holes.find(inside);
    if (!hole) return i;
    let wide = 0;
    for (let a = 0; a < hole.length; a += 2) wide = Math.max(wide, 2 * Math.hypot(hole[a]! - px, hole[a + 1]! - py));
    if (wide < small && wide < least) [around, least] = [i, wide];
  }
  return around;
}

/** Parça noktasını dünyaya taşır (numara için). */
export function toWorld(it: Item, [px, py]: readonly [number, number]): [number, number] {
  const x = it.mirror ? -px : px, c = Math.cos(it.angle), s = Math.sin(it.angle);
  return [c * x - s * py + it.x, s * x + c * py + it.y];
}

/** Kopyanın dış hattı, dünya koordinatında. */
export function outlineOf(it: Item, shapes: Map<string, Shape>): [number, number][] {
  const o = shapes.get(it.shape)?.near.outer ?? [], out: [number, number][] = [];
  for (let i = 0; i < o.length; i += 2) out.push(toWorld(it, [o[i]!, o[i + 1]!]));
  return out;
}

/** Ölçerken yapışılan nokta: önce köşe, yoksa kenarın en yakın noktası. */
export function snapTo(scene: Scene, shapes: Map<string, Shape>, x: number, y: number, reach: number): [number, number] | null {
  let corner: [number, number] | null = null, best = reach, edge: [number, number] | null = null, near = reach;
  const visit = (r: [number, number][]) => {
    for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
      const a = r[j]!, b = r[i]!, d = Math.hypot(b[0] - x, b[1] - y);
      if (d < best) [best, corner] = [d, b];
      const [ux, uy] = [b[0] - a[0], b[1] - a[1]], n = ux * ux + uy * uy;
      const k = n ? Math.min(1, Math.max(0, ((x - a[0]) * ux + (y - a[1]) * uy) / n)) : 0;
      const q: [number, number] = [a[0] + k * ux, a[1] + k * uy], e = Math.hypot(q[0] - x, q[1] - y);
      if (e < near) [near, edge] = [e, q];
    }
  };
  for (const b of scene.boards) if (b.paper) visit([[b.x, b.y], [b.x + b.w, b.y], [b.x + b.w, b.y + b.h], [b.x, b.y + b.h]]);
  for (const it of scene.items) {
    const s = shapes.get(it.shape);
    if (!s || Math.hypot(it.x - x, it.y - y) > Math.hypot(...s.size) + reach) continue;
    for (const r of [s.near.outer, ...s.near.holes]) {
      const points: [number, number][] = [];
      for (let i = 0; i < r.length; i += 2) points.push(toWorld(it, [r[i]!, r[i + 1]!]));
      visit(points);
    }
  }
  return corner ?? edge;
}
