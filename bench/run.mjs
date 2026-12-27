// İki motoru aynı işlerde çalıştırır, her yerleşimi bağımsız doğrulayıcıdan geçirir, sonucu tabloya döker.
// Kullanım:
//   node bench/run.mjs --nestbolt <nestbolt.exe> --python <python.exe> --out <klasor>
//        [--seconds 10] [--preset fast] [--seed 0] [--parallel 2] [--only m0,a0] [--engine nb|dk]
// --engine verilirse yalnız o motor çalışır, diğerinin sonucu <klasor>/sonuc.json içinden alınır.
import { execFile } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const arg = (n, d) => { const i = process.argv.indexOf(`--${n}`); return i < 0 ? d : process.argv[i + 1]; };
const NB = arg("nestbolt"), PY = arg("python"), OUT = arg("out");
const SEC = Number(arg("seconds", 10)), PRESET = arg("preset", "fast"), SEED = arg("seed", "0"), PAR = Number(arg("parallel", 2));
const only = arg("only")?.split(","), engine = arg("engine");
const jobsDir = join(import.meta.dirname, "jobs");
mkdirSync(OUT, { recursive: true });

// Araç başına tek çekirdek: karşılaştırma eşit olsun.
const env = { ...process.env, RAYON_NUM_THREADS: "1", OMP_NUM_THREADS: "1" };
const run = (cmd, args, timeout) => new Promise((ok) => {
  const t = performance.now();
  execFile(cmd, args, { env, timeout, maxBuffer: 64 << 20 }, (err, stdout, stderr) =>
    ok({ err, stdout, stderr, s: (performance.now() - t) / 1000 }));
});
const lastLine = (s) => s.trim().split("\n").at(-1)?.slice(0, 200) ?? "";
const findKey = (o, k) => { if (!o || typeof o !== "object") return; if (k in o) return o[k]; for (const v of Object.values(o)) { const r = findKey(v, k); if (r !== undefined) return r; } };

async function check(job, layout) {
  const r = await run(NB, ["validate", "--job", job, "--layout", layout], 120000);
  let rep; try { rep = JSON.parse(r.stdout); } catch { return { valid: false, why: lastLine(r.stderr || r.stdout) }; }
  const m = findKey(rep, "metrics") ?? {};
  return { valid: findKey(rep, "valid") === true, why: (findKey(rep, "violations") ?? []).slice(0, 2).map((v) => v.code).join(","),
    sheets: m.sheets_used, placed: m.placed_parts, asked: m.requested_parts, material: m.material_area, norm: m.normalized_material };
}

async function nestbolt(name) {
  const job = join(jobsDir, `${name}.json`), res = join(OUT, `${name}.nb.result.json`), lay = join(OUT, `${name}.nb.json`);
  const r = await run(NB, ["sheets", "--job", job, "--output", res, "--seed", SEED, "--seconds", String(SEC)], (SEC * 6 + 60) * 1000);
  if (!existsSync(res)) return { s: r.s, valid: false, why: lastLine(r.stderr) };
  const j = JSON.parse(readFileSync(res));
  writeFileSync(lay, JSON.stringify(findKey(j, "layout") ?? j));
  const first = findKey(j, "history")?.[0]?.elapsed_seconds;
  return { s: r.s, first, ...(await check(job, lay)) };
}
async function dunnock(name) {
  const job = join(jobsDir, `${name}.json`), lay = join(OUT, `${name}.dk.json`);
  const r = await run(PY, [join(import.meta.dirname, "run_dunnock.py"), job, lay, PRESET, SEED], 240000);
  let i = {}; try { i = JSON.parse(lastLine(r.stdout)); } catch { return { s: r.s, valid: false, why: lastLine(r.stderr) }; }
  if (i.unsupported) return { unsupported: i.unsupported };
  return { ...(await check(job, lay)), s: i.elapsed };
}

const names = readdirSync(jobsDir).filter((f) => f.endsWith(".json")).map((f) => f.slice(0, -5)).filter((n) => !only || only.some((o) => n.startsWith(o)));
const tasks = names.flatMap((n) => [[n, "nb", nestbolt], [n, "dk", dunnock]]).filter((t) => !engine || t[1] === engine);
const old = engine ? JSON.parse(readFileSync(join(OUT, "sonuc.json"))).rows : {};
const rows = Object.fromEntries(names.map((n) => [n, { ...old[n] }]));
await Promise.all(Array.from({ length: PAR }, async () => {
  for (let t; (t = tasks.shift()); ) { rows[t[0]][t[1]] = await t[2](t[0]); process.stderr.write("."); }
}));
writeFileSync(join(OUT, "sonuc.json"), JSON.stringify({ seconds: SEC, preset: PRESET, seed: SEED, rows }, null, 1));

const cell = (r) => r.unsupported ? "desteklemiyor" : r.valid ? `${r.sheets} plaka / ${r.norm?.toFixed(4) ?? "?"} / ${r.s.toFixed(1)} sn` : `GECERSIZ (${r.why || "?"}) ${r.placed ?? "?"}/${r.asked ?? "?"}`;
console.log("\n| İş | Nestbolt (plaka / malzeme / süre) | Dunnock | Dunnock'a göre malzeme farkı |\n|---|---|---|---|");
let win = 0, lose = 0, tie = 0; const diffs = [];
for (const n of names) {
  const { nb, dk } = rows[n]; let d = "";
  if (nb.valid && dk.valid && nb.norm && dk.norm) { const x = (nb.norm / dk.norm - 1) * 100; diffs.push(x); d = `${x > 0 ? "+" : ""}${x.toFixed(2)}%`; x < -0.05 ? win++ : x > 0.05 ? lose++ : tie++; }
  console.log(`| ${n} | ${cell(nb)} | ${cell(dk)} | ${d} |`);
}
diffs.sort((a, b) => a - b);
console.log(`\nNestbolt daha az malzeme: ${win}, Dunnock daha az: ${lose}, eşit: ${tie}, ortanca fark: ${diffs.length ? diffs[diffs.length >> 1].toFixed(2) : "-"}%`);
