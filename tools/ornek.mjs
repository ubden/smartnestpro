// "Çok şekilli" örnek işin çizimlerini üretir: node tools/ornek.mjs
// Şekillerin hepsi burada hesaplanır; dışarıdan alınmış çizim yoktur. Ölçüler mm, y ekseni aşağı bakar.
import { mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const T = 2 * Math.PI;
const at = (r, a, [x, y] = [0, 0]) => [x + r * Math.cos(a), y + r * Math.sin(a)];
const rad = (d) => (d * Math.PI) / 180;

// Bir yol, komut dizisidir: ["M", p] ["L", p] ["C", p, p, p] ["A", yarıçap, büyük, yön, p] ["Z"]
const M = (p) => ["M", p], L = (p) => ["L", p], C = (a, b, p) => ["C", a, b, p], A = (r, big, turn, p) => ["A", r, big, turn, p], Z = ["Z"];
const poly = (points) => [M(points[0]), ...points.slice(1).map(L), Z];
const circle = (r, [x, y] = [0, 0]) => [M([x - r, y]), A(r, 0, 1, [x + r, y]), A(r, 0, 1, [x - r, y]), Z];
/** Noktaları taşır; `flip` aynalamada yay yönünü çevirir. */
const map = (path, f, flip = false) => path.map(([c, ...v]) => (c === "A" ? [c, v[0], v[1], flip ? 1 - v[2] : v[2], f(v[3])] : [c, ...v.map(f)]));
const spin = (path, a, [x, y] = [0, 0]) => map(path, ([u, v]) => [x + u * Math.cos(a) - v * Math.sin(a), y + u * Math.sin(a) + v * Math.cos(a)]);
const mirror = (path) => map(path, ([x, y]) => [-x, y], true);
/** Açık yolu ters yönde verir; başlangıcı `M` olarak kalır. */
function back(path) {
  const ends = path.map((c) => c.at(-1)), out = [M(ends.at(-1))];
  for (let i = path.length - 1; i > 0; i--) {
    const [c, ...v] = path[i], to = ends[i - 1];
    out.push(c === "C" ? C(v[1], v[0], to) : c === "A" ? A(v[0], v[1], 1 - v[2], to) : L(to));
  }
  return out;
}
const join = (...paths) => [...paths[0], ...paths.slice(1).flatMap((p) => p.slice(1)), Z];
/** Köşeleri yuvarlatılmış çokgen; köşe `[x, y, r]`. */
function round(points) {
  const out = [];
  points.forEach((p, i) => {
    const a = points.at(i - 1), b = points[(i + 1) % points.length], r = p[2] ?? 0;
    if (!r) return out.push(i ? L([p[0], p[1]]) : M([p[0], p[1]]));
    const u = [a[0] - p[0], a[1] - p[1]], v = [b[0] - p[0], b[1] - p[1]], lu = Math.hypot(...u), lv = Math.hypot(...v);
    const half = Math.acos((u[0] * v[0] + u[1] * v[1]) / lu / lv) / 2, d = r / Math.tan(half);
    const s = [p[0] + (u[0] / lu) * d, p[1] + (u[1] / lu) * d], e = [p[0] + (v[0] / lv) * d, p[1] + (v[1] / lv) * d];
    out.push(i ? L(s) : M(s), A(r, 0, u[0] * v[1] - u[1] * v[0] < 0 ? 1 : 0, e));
  });
  return [...out, Z];
}
/** Yuvarlatılmış halka dilimi: göbek pencereleri. */
function sector(r1, r2, a1, a2, c) {
  const i = c / r1, o = c / r2;
  return [M(at(r1, a1 + i)), A(r1, 0, 1, at(r1, a2 - i)), C(at(r1, a2), at(r1, a2), at(r1 + c, a2)), L(at(r2 - c, a2)), C(at(r2, a2), at(r2, a2), at(r2, a2 - o)),
    A(r2, 0, 0, at(r2, a1 + o)), C(at(r2, a1), at(r2, a1), at(r2 - c, a1)), L(at(r1 + c, a1)), C(at(r1, a1), at(r1, a1), at(r1, a1 + i)), Z];
}
/** `n` kez dönen açık dilimlerden kapalı çevre. */
const wheel = (n, part, turn = T / n) => join(...Array.from({ length: n }, (_, i) => { const p = spin(part, i * turn); return i ? [p[0], L(p[0][1]), ...p.slice(1)] : p; }));

function gear(n, tip, root, taper = 0.24) {
  const s = T / n;
  return wheel(n, [M(at(root, 0)), A(root, 0, 1, at(root, s * 0.42)), L(at(tip, s * (0.42 + taper / 2 + 0.03))), A(tip, 0, 1, at(tip, s * (1 - taper / 2 - 0.03)))]);
}

const shapes = {
  disli: () => [gear(28, 150, 133), ...Array.from({ length: 5 }, (_, i) => sector(56, 114, (i * T) / 5 + 0.13, ((i + 1) * T) / 5 - 0.13, 12)),
    [M(at(24, rad(-104))), A(24, 1, 0, at(24, rad(-76))), L([24 * Math.cos(rad(-76)), -31]), L([24 * Math.cos(rad(-104)), -31]), Z]],
  ic_disli: () => [round(Array.from({ length: 8 }, (_, i) => [...at(281, ((i + 0.5) * T) / 8), 26])), gear(44, 214, 230, 0.24), ...Array.from({ length: 8 }, (_, i) => circle(6.5, at(255, ((i + 0.5) * T) / 8)))],
  zincir_disli: () => {
    const n = 17, s = T / n;
    return [wheel(n, [M(at(98, s * 0.05)), C(at(82, s * 0.16), at(80, s * 0.34), at(80, s * 0.5)), C(at(80, s * 0.66), at(82, s * 0.84), at(98, s * 0.95))]),
      ...Array.from({ length: 6 }, (_, i) => circle(13, at(52, (i * T) / 6))), circle(17)];
  },
  fan: () => {
    const n = 7, s = T / n;
    return [wheel(n, [M(at(50, 0)), C(at(78, -0.05), at(120, 0.1), at(168, 0.62)), C(at(176, 0.72), at(170, 0.86), at(156, 0.88)), C(at(118, 0.9), at(80, s * 0.98), at(50, s * 0.86))]),
      circle(20), ...Array.from({ length: n }, (_, i) => circle(4.5, at(35, (i + 0.4) * s)))];
  },
  kelebek: () => {
    const half = [M([0, -52]), C([4, -58], [9, -70], [20, -96]), L([25, -94]), C([15, -70], [11, -56], [10, -46]), C([40, -110], [110, -150], [158, -132]), C([186, -120], [160, -52], [118, -22]),
      C([104, -12], [92, -8], [80, -4]), C([120, 2], [140, 36], [124, 70]), C([112, 98], [84, 112], [72, 96]), C([60, 122], [40, 118], [30, 84]), C([22, 58], [14, 40], [10, 26]), C([9, 50], [5, 66], [0, 74])];
    const drop = (x, y, a, l, w) => spin([M([0, 0]), C([l * 0.3, -w], [l, -w], [l, 0]), C([l, w], [l * 0.3, w], [0, 0]), Z], rad(a), [x, y]);
    const holes = [drop(30, -46, -46, 88, 20), drop(50, -36, -26, 96, 15), drop(52, -20, -6, 56, 9), drop(34, 8, 16, 66, 13), drop(30, 18, 46, 72, 14), drop(24, 32, 72, 58, 9)];
    return [join(half, back(mirror(half))), ...holes, ...holes.map(mirror)];
  },
  yaprak: () => {
    const side = [[24, -124, 4], [58, -140], [50, -72, 5], [92, -106], [102, -78, 3], [146, -86], [128, -42, 4], [154, -20], [88, 32, 5], [98, 60], [14, 46, 4], [18, 136, 3]];
    return [round([[0, -178], ...side, ...side.map(([x, ...r]) => [-x, ...r]).reverse()])];
  },
  balik: () => [[M([-150, 0]), C([-118, -52], [-52, -74], [10, -58]), C([22, -84], [52, -92], [70, -84]), C([62, -72], [58, -56], [62, -42]), C([84, -34], [100, -20], [112, -10]), C([128, -34], [150, -52], [176, -56]),
    C([160, -22], [160, 22], [176, 56]), C([150, 52], [128, 34], [112, 10]), C([92, 26], [70, 40], [44, 48]), C([42, 60], [34, 72], [18, 78]), C([18, 68], [14, 60], [6, 56]), C([-56, 66], [-120, 44], [-150, 0]), Z],
    circle(9, [-104, -12]), [M([-74, -34]), C([-56, -14], [-56, 14], [-74, 34]), C([-46, 18], [-46, -18], [-74, -34]), Z],
    ...[[-22, -26], [-22, 0], [-22, 26], [14, -13], [14, 13], [48, 0]].map(([x, y]) => [M([x - 14, y]), C([x - 4, y - 12], [x + 8, y - 10], [x + 14, y]), C([x + 8, y + 10], [x - 4, y + 12], [x - 14, y]), Z])],
  kanca: () => [[M([-30, -170]), A(30, 1, 1, [16, -142]), C([4, -128], [6, -110], [30, -84]), C([74, -36], [92, 6], [84, 48]), C([74, 104], [24, 134], [-28, 124]), C([-78, 114], [-104, 70], [-96, 24]),
    C([-94, 8], [-84, 2], [-74, 10]), C([-60, 22], [-62, 34], [-56, 48]), C([-46, 74], [-16, 84], [12, 72]), C([42, 58], [46, 24], [30, -4]), C([12, -36], [-22, -62], [-26, -104]), C([-28, -124], [-22, -136], [-20, -142]),
    A(30, 0, 1, [-30, -170]), Z], circle(14, [0, -167])],
  anahtar: () => {
    const h = 15;
    return [[M([-140, -h]), L([118, -h]), C([134, -h], [140, -26], [152, -32]), C([166, -40], [186, -40], [200, -30]), L([184, -12]), L([172, 2]), L([184, 16]), L([210, 6]), C([212, 24], [200, 42], [180, 45]), C([160, 48], [142, 34], [134, h]), L([-140, h]),
      C([-152, h], [-156, 24], [-168, 29]), A(33, 1, 1, [-168, -29]), C([-156, -24], [-152, -h], [-140, -h]), Z],
      poly(Array.from({ length: 12 }, (_, i) => at(i % 2 ? 17.5 : 20.5, (i * T) / 12, [-184, 0]))), [M([-112, -6]), L([92, -6]), A(6, 0, 1, [92, 6]), L([-112, 6]), A(6, 0, 1, [-112, -6]), Z]];
  },
  kar: () => {
    const arm = [[40, 76], [40, 100], [66, 126], [40, 126], [40, 150], [0, 180]];
    const side = arm.map(([u, v]) => [u, -v]);
    const one = [...side.map(([x, y]) => [-x, y]), ...side.slice(0, -1).reverse()];
    return [poly(Array.from({ length: 6 }, (_, i) => spin(one.map(L), (i * T) / 6).map((c) => c[1])).flat()), poly(Array.from({ length: 6 }, (_, i) => at(24, (i * T) / 6)))];
  },
  gunes: () => {
    const rays = Array.from({ length: 32 }, (_, i) => (i % 2 ? at(108, (i * T) / 32) : at(i % 4 ? 146 : 176, (i * T) / 32)));
    const swirl = Array.from({ length: 6 }, (_, i) => spin([M(at(30, 0)), C(at(46, 0.05), at(62, 0.2), at(78, 0.62)), C(at(70, 0.82), at(50, 0.86), at(30, 0.6)), Z], (i * T) / 6));
    return [poly(rays), ...swirl, circle(15)];
  },
  simsek: () => [round([[26, -150], [-72, 22, 4], [-8, 22, 4], [-36, 150], [82, -38, 4], [16, -38, 4], [66, -150]])],
  yapboz: () => [[M([-82, -82]), L([-16, -82]), A(28, 1, 1, [16, -82]), L([82, -82]), L([82, -16]), A(28, 1, 1, [82, 16]), L([82, 82]), L([17, 82]), A(30, 1, 0, [-17, 82]), L([-82, 82]), L([-82, 17]), A(30, 1, 0, [-82, -17]), Z]],
  hilal: () => [[M([44, -118]), A(126, 1, 0, [44, 118]), A(120, 0, 1, [44, -118]), Z]],
  yildiz: () => [round(Array.from({ length: 10 }, (_, i) => [...at(i % 2 ? 27 : 64, (i * T) / 10 - T / 4), i % 2 ? 0 : 3]))],
  kalp: () => [[M([0, 78]), C([-30, 48], [-84, 14], [-84, -30]), C([-84, -84], [-18, -92], [0, -44]), C([18, -92], [84, -84], [84, -30]), C([84, 14], [30, 48], [0, 78]), Z],
    [M([0, 22]), C([-10, 12], [-28, 0], [-28, -15]), C([-28, -31], [-8, -31], [0, -8]), C([8, -31], [28, -31], [28, -15]), C([28, 0], [10, 12], [0, 22]), Z]],
  gitar: () => {
    const side = [M([0, -330]), L([20, -334]), C([28, -318], [26, -290], [15, -262]), L([15, -92]), C([24, -104], [40, -112], [56, -108]), C([94, -98], [96, -50], [78, -22]), C([66, -2], [70, 14], [90, 34]), C([124, 72], [108, 146], [40, 156]), C([24, 158], [10, 158], [0, 158])];
    return [join(side, back(mirror(side))), circle(27, [0, 4]), [M([-36, 84]), L([36, 84]), A(5, 0, 1, [36, 94]), L([-36, 94]), A(5, 0, 1, [-36, 84]), Z],
      ...[-310, -294, -278].flatMap((y) => [circle(3, [-13, y]), circle(3, [13, y])])];
  },
  petek: () => {
    const cell = 34, w = cell * Math.sqrt(3), cells = [];
    for (let q = -2; q <= 2; q++) for (let r = -2; r <= 2; r++) if (Math.abs(q + r) <= 2) cells.push([w * (q + r / 2), cell * 1.5 * r]);
    const edges = new Map(), key = (p) => p.map((v) => v.toFixed(2)).join();
    for (const c of cells) for (let i = 0; i < 6; i++) {
      const a = at(cell, (i * T) / 6 - T / 12, c), b = at(cell, ((i + 1) * T) / 6 - T / 12, c);
      if (!edges.delete(key(b) + "|" + key(a))) edges.set(key(a) + "|" + key(b), [a, b]);
    }
    const next = new Map([...edges.values()].map(([a, b]) => [key(a), b])), out = [[...edges.values()][0][0]];
    for (let p = next.get(key(out[0])); key(p) !== key(out[0]); p = next.get(key(p))) out.push(p);
    return [poly(out), ...cells.map((c) => poly(Array.from({ length: 6 }, (_, i) => at(cell - 9, (i * T) / 6 - T / 12, c))))];
  },
  kirlangic: () => [[M([0, -44]), C([10, -44], [15, -34], [17, -22]), C([60, -52], [120, -60], [176, -30]), C([130, -32], [96, -16], [70, 4]), C([52, 18], [34, 24], [20, 26]), C([20, 44], [30, 78], [50, 112]), C([26, 94], [8, 76], [0, 58]),
    C([-8, 76], [-26, 94], [-50, 112]), C([-30, 78], [-20, 44], [-20, 26]), C([-34, 24], [-52, 18], [-70, 4]), C([-96, -16], [-130, -32], [-176, -30]), C([-120, -60], [-60, -52], [-17, -22]), C([-15, -34], [-10, -44], [0, -44]), Z]],
  capa: () => {
    const side = [M([0, 146]), C([44, 138], [92, 108], [112, 54]), L([134, 66]), L([124, -2]), L([72, 34]), L([90, 42]), C([76, 76], [44, 98], [14, 106]), L([14, -56]), L([60, -56]), A(11, 0, 0, [60, -78]), L([14, -78]), L([14, -94]), A(32, 0, 0, [0, -154])];
    return [join(side, back(mirror(side))), circle(17, [0, -124])];
  },
  damla: () => [[M([0, -58]), C([10, -34], [30, -14], [30, 12]), A(30, 1, 1, [-30, 12]), C([-30, -14], [-10, -34], [0, -58]), Z], circle(9, [0, 12])],
};

const n = (v) => String(+v.toFixed(2));
const text = (path, dx, dy) => map(path, ([x, y]) => [x + dx, y + dy]).map(([c, ...v]) =>
  c === "Z" ? "z" : c === "A" ? `A${n(v[0])} ${n(v[0])} 0 ${v[1]} ${v[2]} ${v[3].map(n).join(" ")}` : c + v.map((p) => p.map(n).join(" ")).join(" ")).join("");
/** Çevreyi eğriler boyunca örnekleyip gerçek kutuyu bulur. */
function box(path) {
  let x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9, p = null;
  const see = ([x, y]) => { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); };
  for (const [c, ...v] of path) {
    if (c === "Z") continue;
    const to = v.at(-1);
    if (c === "C") for (let k = 0; k <= 200; k++) { const t = k / 200, u = 1 - t; see([0, 1].map((i) => u ** 3 * p[i] + 3 * u * u * t * v[0][i] + 3 * u * t * t * v[1][i] + t ** 3 * to[i])); }
    else if (c === "A") {
      const [r, big, turn] = v, d = [to[0] - p[0], to[1] - p[1]], l = Math.hypot(...d), h = Math.sqrt(Math.max(0, r * r - (l * l) / 4)) * (big === turn ? -1 : 1);
      const o = [(p[0] + to[0]) / 2 - (d[1] / l) * h, (p[1] + to[1]) / 2 + (d[0] / l) * h], a = Math.atan2(p[1] - o[1], p[0] - o[0]);
      let w = Math.atan2(to[1] - o[1], to[0] - o[0]) - a;
      if (turn && w < 0) w += T; if (!turn && w > 0) w -= T;
      const k0 = Math.min(r, 1e9);
      for (let k = 0; k <= 200; k++) see(at(k0, a + (w * k) / 200, o));
    } else see(to);
    p = to;
  }
  return [x0, y0, x1, y1];
}
export const drawings = Object.fromEntries(Object.entries(shapes).map(([id, make]) => {
  const paths = make(), [x0, y0, x1, y1] = box(paths[0]), w = n(x1 - x0), h = n(y1 - y0);
  return [id, `<svg xmlns="http://www.w3.org/2000/svg" width="${w}mm" height="${h}mm" viewBox="0 0 ${w} ${h}"><path fill="none" stroke="#f00" d="${paths.map((p) => text(p, -x0, -y0)).join("")}"/></svg>\n`];
}));
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const to = process.argv[2] ?? fileURLToPath(new URL("../crates/app/src/ornek/", import.meta.url));
  mkdirSync(to, { recursive: true });
  for (const [id, svg] of Object.entries(drawings)) writeFileSync(`${to}/${id}.svg`, svg);
}
