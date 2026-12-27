// Bir işi Deepnest ile ve SmartNestPro ile aynı bilgisayarda çözer; her iyileşmeyi zamanıyla kaydeder.
// Kullanım: node bench/deepnest.mjs --is e-swim-strip-sheet --deepnest <deepnest programı> --kiyas <kiyas örneği>
//           [--tekrar 5] [--sure 600] [--bizim 120] [--cikti dist/kiyas]
//
// Deepnest'in penceresi hata ayıklama kapısından (CDP) sürülür: parçalar doğrudan verilir, "başlat" çağrılır,
// bulunan her yerleşim okunur. Ayarları varsayılan hâlindedir; yalnız boşluk, dönüş sayısı ve kenar birleştirme
// (kapalı: yalnız yerleşim ölçülür) işe göre yazılır. İki tarafın yerleşimi de aynı denetimden ve ölçüden geçer.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const arg = (n, d) => { const i = process.argv.indexOf(`--${n}`); return i < 0 ? d : process.argv[i + 1]; };
const name = arg("is"), app = arg("deepnest"), tool = arg("kiyas"), runs = +arg("tekrar", 5), theirs = +arg("sure", 600), ours = +arg("bizim", 120), out = arg("cikti", "dist/kiyas");
const file = join(import.meta.dirname, "jobs", `${name}.json`), job = JSON.parse(readFileSync(file, "utf8")), stock = job.stocks[0];
mkdirSync(out, { recursive: true });

const turns = JSON.parse(JSON.stringify(job.parts[0].rotations.degrees));
if (job.stocks.length > 1 || stock.count !== null || job.parts.some((p) => JSON.stringify(p.rotations.degrees) !== JSON.stringify(turns))) throw new Error("bu iş iki programda aynı koşulla kurulamaz");
/** Deepnest'in birimi 1/72 inçtir. Ölçüsüz (ESICUP) işler de 3 m'lik plaka gibi verilir ki eğri payı (0,01 inç) aynı ağırlıkta olsun. */
const scale = 8500 / Math.max(stock.width, stock.height);
/** Kendi yuvarlaması yüzünden geçersiz sayılmasın diye istenen boşluğa eklenen, denetimde de düşülen pay. */
const slack = (0.05 / 3000) * Math.max(stock.width, stock.height);
const gap = job.clearance + slack, edge = job.edge_clearance - job.clearance / 2;

async function session(port) {
  for (let i = 0; i < 100; i++) {
    const pages = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json(), () => []);
    const page = pages.find((p) => p.type === "page" && p.url.includes("main/index.html"));
    if (page) {
      const ws = new WebSocket(page.webSocketDebuggerUrl), waiting = new Map();
      await new Promise((ok, bad) => { ws.onopen = ok; ws.onerror = bad; });
      let id = 0;
      ws.onmessage = (e) => { const m = JSON.parse(e.data); waiting.get(m.id)?.(m); waiting.delete(m.id); };
      return async (expression) => {
        const m = await new Promise((ok) => { waiting.set(++id, ok); ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, returnByValue: true, awaitPromise: true } })); });
        if (m.error || m.result.exceptionDetails) throw new Error(JSON.stringify(m.error ?? m.result.exceptionDetails).slice(0, 600));
        return m.result.result.value;
      };
    }
    await sleep(500);
  }
  throw new Error("Deepnest penceresi açılmadı");
}

async function deepnest(n) {
  const home = mkdtempSync(join(tmpdir(), "deepnest-")), port = 9300 + n;
  const p = spawn(app, ["--no-sandbox", `--remote-debugging-port=${port}`, `--user-data-dir=${home}`], { stdio: "ignore", detached: true });
  try {
    const run = await session(port);
    for (let i = 0; i < 60 && !(await run("typeof DeepNest === 'object' && !!DeepNest && !!window.SvgParser && !!window.config")); i++) await sleep(500);
    await sleep(3000);
    const parts = job.parts.map((q) => ({ quantity: q.quantity, outer: q.geometry[0].outer, holes: q.geometry[0].holes ?? [] }));
    await run(`(() => {
      // Ölçümüz plakanın üstünde kalan boş şeridi sayar; Deepnest'in varsayılanı ise parçaları sola yığar.
      // Haksızlık olmasın diye ona aynı iş -90° dönük verilir: onun solu bizim altımızdır.
      const k = ${scale}, ring = (r, dy = 0) => r.map(([x, y]) => ({ x: y * k, y: (dy - x) * k }));
      const area = (r) => r.reduce((a, p, i) => { const q = r[(i + 1) % r.length]; return a + p.x * q.y - q.x * p.y; }, 0) / 2;
      const tree = (outer, holes, dy) => { const t = ring(outer, dy); if (holes.length) t.children = holes.map(ring); return t; };
      const parts = ${JSON.stringify(parts)}.map((p, i) => ({ polygontree: tree(p.outer, p.holes), quantity: p.quantity, sheet: false, filename: "p" + i, svgelements: [], area: Math.abs(area(ring(p.outer))) }));
      const [a, b, w, h] = [${edge}, ${edge}, ${stock.width - edge}, ${stock.height - edge}];
      // Deepnest deliği daraltmadığı için içindeki parçaya istenen boşluğun yalnız yarısı kalır; daraltılmış hâli verilir.
      const half = ${(gap * scale) / 2};
      for (const { polygontree: t } of parts) if (t.children) t.children = t.children.flatMap((h) => DeepNest.polygonOffset(h, -half)).filter((h) => h.length > 2 && Math.abs(area(h)) > 1);
      const sheet = { polygontree: tree([[a, b], [w, b], [w, h], [a, h]], [], ${stock.width}), quantity: ${job.parts.reduce((s, q) => s + q.quantity, 0)}, sheet: true, filename: "plaka", svgelements: [], area: (w - a) * (h - b) * k * k };
      DeepNest.imports = []; DeepNest.nests = []; DeepNest.parts = [...parts, sheet];
      DeepNest.config({ spacing: ${gap * scale}, rotations: ${turns.length}, mergeLines: false });
      window.__bulunan = []; window.__goren = new Set();
      window.__basla = performance.now();
      const look = () => { for (const n of DeepNest.nests) if (!window.__goren.has(n)) { window.__goren.add(n); window.__bulunan.push({ t: (performance.now() - window.__basla) / 1000, fitness: n.fitness, placements: n.placements }); } };
      window.__bak = look;
      DeepNest.start(() => {}, look);
      return true;
    })()`);
    console.log(name, n, "Deepnest başladı", await run("JSON.stringify({ ...DeepNest.config(), parts: DeepNest.parts.length })"));
    await sleep(theirs * 1000);
    const found = await run("(DeepNest.stop(), window.__bak(), window.__bulunan)");
    // Deepnest işi çeyrek tur dönük görür (aşağıya bak); konumlar burada geri çevrilir.
    return found.filter((f) => f.t <= theirs).map((f) => {
      const copies = job.parts.map(() => 0);
      return { t: f.t, motor: "deepnest", layout: {
        version: job.version, units: job.units, sheets: f.placements.map((_, i) => ({ id: `s${i}`, stock_id: stock.id })),
        placements: f.placements.flatMap((s, i) => s.sheetplacements.map((q) => ({
          part_id: job.parts[q.source].id, copy_index: copies[q.source]++, sheet_id: `s${i}`,
          transform: { translation: [stock.width - q.y / scale, q.x / scale], rotation_radians: (q.rotation * Math.PI) / 180, mirrored: false },
        }))),
      } };
    });
  } finally {
    try { process.kill(-p.pid, "SIGKILL"); } catch { p.kill("SIGKILL"); }
    await sleep(1500);
    rmSync(home, { recursive: true, force: true });
  }
}

const lines = (s) => s.trim().split("\n").filter(Boolean).map((l) => JSON.parse(l));
function measure(list, label, margin) {
  const raw = join(out, `${name}.${label}.jsonl`);
  writeFileSync(raw, list.map((x) => JSON.stringify(x)).join("\n") + "\n");
  return list.length ? lines(execFileSync(tool, ["olc", file, raw, String(margin)], { encoding: "utf8", maxBuffer: 1 << 28 })) : [];
}

const result = { is: name, parca: job.parts.reduce((s, q) => s + q.quantity, 0), donus: turns, sure: { deepnest: theirs, smartnestpro: ours }, islemci: process.env.ISLEMCI, tekrar: [] };
for (let n = 0; n < runs; n++) {
  const mine = lines(execFileSync(tool, ["coz", file, String(ours), String(n + 1)], { encoding: "utf8", maxBuffer: 1 << 28 }));
  const a = measure(mine, `snp.${n}`, 0), b = measure(await deepnest(n), `deepnest.${n}`, 2 * slack);
  result.tekrar.push({ smartnestpro: a, deepnest: b });
  const last = (l) => Math.min(...l.filter((x) => x.tam).map((x) => x.malzeme));
  console.log(name, n, "SmartNestPro", last(a), "Deepnest", last(b), "geçersiz", b.filter((x) => x.hata).length, "/", b.length, b.find((x) => x.hata)?.hata ?? "");
  writeFileSync(join(out, `${name}.json`), JSON.stringify(result));
}
process.exit(0);
