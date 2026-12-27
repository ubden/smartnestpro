// Kıyas işlerini üretir (Nestbolt polygon job biçimi, mm). Sabit tohum: her çalıştırmada aynı dosyalar.
// Kullanım: node bench/gen-jobs.mjs [cikti-klasoru]
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2] ?? join(import.meta.dirname, "jobs");
mkdirSync(out, { recursive: true });

// mulberry32
function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const r3 = (n) => Math.round(n * 1000) / 1000;
const pts = (a) => a.map(([x, y]) => [r3(x), r3(y)]);
const circle = (cx, cy, r, n = 32) =>
  pts(Array.from({ length: n }, (_, i) => [cx + r * Math.cos((2 * Math.PI * i) / n), cy + r * Math.sin((2 * Math.PI * i) / n)]));
const box = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];

const S = {
  rect: (w, h, holes = []) => ({ outer: box(0, 0, w, h), holes }),
  plateHoles: (w, h, d, e) => S.rect(w, h, [circle(e, e, d / 2), circle(w - e, e, d / 2), circle(w - e, h - e, d / 2), circle(e, h - e, d / 2)]),
  frame: (w, h, t) => S.rect(w, h, [box(t, t, w - 2 * t, h - 2 * t)]),
  L: (a, b, t, holes = []) => ({ outer: [[0, 0], [a, 0], [a, t], [t, t], [t, b], [0, b]], holes }),
  U: (w, h, t) => ({ outer: [[0, 0], [w, 0], [w, h], [w - t, h], [w - t, t], [t, t], [t, h], [0, h]], holes: [] }),
  T: (w, h, t) => ({ outer: pts([[(w - t) / 2, 0], [(w + t) / 2, 0], [(w + t) / 2, h - t], [w, h - t], [w, h], [0, h], [0, h - t], [(w - t) / 2, h - t]]), holes: [] }),
  gusset: (a, b, c) => ({ outer: [[0, 0], [a, 0], [a, c], [c, b], [0, b]], holes: [circle(c + 6, c + 6, 5, 16)] }),
  disc: (r) => ({ outer: circle(r, r, r, 48), holes: [] }),
  ring: (r, i) => ({ outer: circle(r, r, r, 48), holes: [circle(r, r, i, 40)] }),
  gear: (r, z) => ({
    outer: pts(Array.from({ length: z * 4 }, (_, i) => {
      const a = (2 * Math.PI * i) / (z * 4), q = i % 4 < 2 ? r : r * 0.84;
      return [r + q * Math.cos(a), r + q * Math.sin(a)];
    })),
    holes: [circle(r, r, r * 0.3, 24)],
  }),
  star: (r, k) => ({ outer: pts(Array.from({ length: 2 * k }, (_, i) => { const a = (Math.PI * i) / k, q = i % 2 ? r * 0.45 : r; return [r + q * Math.cos(a), r + q * Math.sin(a)]; })), holes: [] }),
  // Tekstil/deri kalıbı benzeri yumuşak, içbükey olabilen kapalı eğri
  blob: (rand, w, h, wob = 0.22, n = 40) => {
    const k = [2, 3, 5].map((f) => [f, (rand() * 2 - 1) * wob, rand() * 6.283]);
    return { outer: pts(Array.from({ length: n }, (_, i) => {
      const a = (2 * Math.PI * i) / n, q = 1 + k.reduce((s, [f, m, p]) => s + m * Math.cos(f * a + p), 0) * 0.6;
      return [w / 2 + (w / 2) * q * Math.cos(a), h / 2 + (h / 2) * q * Math.sin(a)];
    })), holes: [] };
  },
};
const Q = { kind: "list", degrees: [0, 90, 180, 270] }, H = { kind: "list", degrees: [0, 180] }, Z = { kind: "list", degrees: [0] }, FREE = { kind: "free" };
const stock = (id, width, height, count = null, extra = {}) => ({ id, width, height, count, margins: { left: 0, right: 0, bottom: 0, top: 0 }, outline: [], defects: [], ...extra });
const part = (id, quantity, g, rotations = Q) => ({ id, quantity, geometry: [g], rotations, allow_mirror: false, priority: 1 });
const all = [];
function job(name, clearance, edge, parts, stocks) {
  all.push(name);
  writeFileSync(join(out, `${name}.json`), JSON.stringify({ version: 1, name, units: "mm", parts, stocks, clearance, edge_clearance: edge, mode: "all" }));
}

// ---- Sac metal
job("m01-delikli-braket", 3, 5, [part("levha", 24, S.plateHoles(320, 180, 18, 25)), part("L", 40, S.L(220, 160, 60, [circle(30, 30, 9)])), part("berkitme", 60, S.gusset(120, 120, 25))], [stock("2500x1250", 1250, 2500)]);
job("m02-cerceve-icine-parca", 4, 6, [part("cerceve", 10, S.frame(600, 400, 50)), part("disk", 30, S.disc(60)), part("lama", 40, S.rect(180, 60)), part("T", 20, S.T(150, 140, 45))], [stock("3000x1500", 1500, 3000)]);
job("m03-flans-pul", 4, 6, [part("flans", 18, S.ring(180, 105)), part("ic-flans", 18, S.ring(90, 45)), part("pul", 80, S.ring(35, 12)), part("disli", 12, S.gear(70, 18))], [stock("2000x1000", 1000, 2000)]);
job("m04-karisik-stok", 3, 5, [part("panel", 14, S.plateHoles(700, 420, 20, 35)), part("U", 24, S.U(260, 180, 50)), part("lama", 50, S.rect(400, 45))], [stock("3000x1500", 1500, 3000, 1), stock("2500x1250", 1250, 2500, 2), stock("2000x1000", 1000, 2000)]);
job("m05-tekrar-L", 2, 5, [part("L", 220, S.L(140, 140, 45))], [stock("2500x1250", 1250, 2500)]);
job("m06-tekrar-ucgen", 2, 5, [part("ucgen", 260, { outer: [[0, 0], [170, 0], [0, 130]], holes: [] })], [stock("2500x1250", 1250, 2500)]);
job("m07-plazma-kalin", 15, 15, [part("taban", 12, S.plateHoles(450, 450, 36, 60)), part("berkitme", 48, S.gusset(220, 260, 40)), part("mafsal", 16, S.ring(110, 45))], [stock("3000x1500", 1500, 3000)]);
job("m08-cok-cesit-serbest", 3, 5, (() => { const r = rng(8); return Array.from({ length: 24 }, (_, i) => { const w = 60 + r() * 260, h = 50 + r() * 220, k = i % 4; return part(`p${i}`, 2 + Math.floor(r() * 4), k === 0 ? S.L(w + 60, h + 60, 45) : k === 1 ? S.T(w + 60, h + 60, 40) : k === 2 ? S.U(w + 80, h + 40, 38) : S.gusset(w + 40, h + 40, 25), FREE); }); })(), [stock("2500x1250", 1250, 2500)]);
job("m09-500-parca", 2, 5, [part("a", 200, S.rect(90, 60, [circle(45, 30, 12, 20)])), part("b", 150, S.L(80, 70, 25)), part("c", 150, S.disc(28))], [stock("2000x1000", 1000, 2000)]);

// ---- Ahşap / panel (damar yönü: yalnız 0/180)
job("w01-mutfak-dolap", 6, 10, [part("yan", 16, S.rect(560, 720), H), part("raf", 24, S.rect(530, 540), H), part("kapak", 16, S.rect(397, 716), H), part("arka", 8, S.rect(780, 700), H), part("baza", 12, S.rect(760, 100), H)], [stock("2800x2070", 2070, 2800)]);
job("w02-cnc-kavisli", 8, 12, (() => { const r = rng(22); return [part("sandalye-yan", 16, S.blob(r, 420, 760, 0.3), H), part("oturak", 8, S.blob(r, 440, 420, 0.08), H), part("kayit", 32, S.rect(380, 70), H)]; })(), [stock("2440x1220", 1220, 2440)]);
job("w03-kasa-parca", 6, 10, [part("cerceve", 8, S.frame(700, 500, 70), H), part("ic-panel", 8, S.rect(300, 220), H), part("dilme", 40, S.rect(60, 640), H)], [stock("2440x1220", 1220, 2440)]);
job("w04-iki-olcu", 6, 10, [part("tabla", 6, S.rect(1200, 700), Q), part("ayak", 24, S.rect(90, 700), Q), part("cekmece", 30, S.rect(420, 160), Q)], [stock("2800x2070", 2070, 2800, 2), stock("2440x1220", 1220, 2440)]);

// ---- Tekstil / deri
job("t01-gomlek", 0, 5, (() => { const r = rng(31); return [part("arka", 6, S.blob(r, 520, 740, 0.12), H), part("on", 12, S.blob(r, 290, 740, 0.16), H), part("kol", 12, S.blob(r, 460, 560, 0.18), H), part("manset", 24, S.rect(250, 70), H), part("yaka", 12, S.blob(r, 420, 90, 0.05), H)]; })(), [stock("top-1500", 1500, 6000)]);
job("t02-ayakkabi", 1, 3, (() => { const r = rng(32); return [part("yuz", 24, S.blob(r, 230, 170, 0.3), FREE), part("dil", 24, S.blob(r, 90, 130, 0.12), FREE), part("topuk", 48, S.blob(r, 80, 60, 0.2), FREE)]; })(), [stock("tabaka", 1000, 1400)]);

// ---- Reklam / tabela
job("r01-harf-kutu", 3, 5, [part("O", 12, S.ring(110, 62), Q), part("L", 14, S.L(140, 210, 45), Q), part("T", 14, S.T(170, 210, 45), Q), part("U", 12, S.U(160, 210, 42), Q), part("yildiz", 20, S.star(60, 5), FREE)], [stock("pleksi-2050x1250", 1250, 2050)]);
job("r02-anahtarlik", 1.5, 4, [part("kalp", 90, S.blob(rng(41), 48, 44, 0.25), FREE), part("yildiz", 90, S.star(24, 6), FREE), part("halka", 60, S.ring(20, 9), Q)], [stock("600x400", 400, 600)]);

// ---- Artık sac ve kusur: Dunnock desteklemez
const Lsac = { outer: [[0, 0], [1250, 0], [1250, 900], [620, 900], [620, 2000], [0, 2000]], holes: [] };
const oyuk = { outer: [[0, 0], [1000, 0], [1000, 1500], [0, 1500]], holes: [circle(520, 700, 260, 40)] };
const deri = { outer: S.blob(rng(55), 1900, 2300, 0.14, 60).outer.map(([x, y]) => [r3(x + 150), r3(y + 150)]), holes: [] };
job("a01-L-artik-once", 3, 5, [part("levha", 14, S.plateHoles(320, 180, 18, 25)), part("L", 24, S.L(220, 160, 60))], [stock("artik-L", 1250, 2000, 1, { outline: [Lsac] }), stock("2500x1250", 1250, 2500)]);
job("a02-delikli-artik", 3, 5, [part("lama", 30, S.rect(240, 70)), part("disk", 20, S.disc(55)), part("L", 12, S.L(160, 160, 50))], [stock("artik-oyuk", 1000, 1500, 1, { outline: [oyuk] }), stock("2000x1000", 1000, 2000)]);
job("a03-deri-kusurlu", 2, 4, (() => { const r = rng(56); return [part("panel", 6, S.blob(r, 420, 520, 0.18), FREE), part("kenar", 12, S.blob(r, 200, 420, 0.22), FREE), part("kucuk", 24, S.blob(r, 120, 110, 0.2), FREE)]; })(), [stock("deri-1", 2300, 2700, 1, { outline: [deri], defects: [{ outer: circle(900, 1100, 70, 24), holes: [] }, { outer: circle(1350, 1700, 45, 24), holes: [] }] }), stock("deri-yedek", 2300, 2700)]);
job("a04-kusurlu-plaka", 3, 5, [part("levha", 20, S.plateHoles(320, 180, 18, 25)), part("U", 20, S.U(260, 180, 50))], [stock("2500x1250", 1250, 2500, null, { defects: [{ outer: box(500, 900, 180, 120), holes: [] }] })]);
console.log(`${all.length} is yazildi: ${out}`);
