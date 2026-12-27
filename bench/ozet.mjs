// Birkaç tohumun sonucunu tek tabloda birleştirir: node bench/ozet.mjs <klasor1> <klasor2> ...
// Malzeme: en büyük stok plakası = 1. Hücrede ortanca (en iyi–en kötü).
import { readFileSync } from "node:fs";
import { join } from "node:path";
const runs = process.argv.slice(2).map((d) => JSON.parse(readFileSync(join(d, "sonuc.json"))));
const med = (a) => { const s = [...a].sort((x, y) => x - y); return s.length ? (s[(s.length - 1) >> 1] + s[s.length >> 1]) / 2 : NaN; };
const f = (x) => x.toFixed(4);
const cell = (rs) => {
  if (rs.some((r) => r.unsupported)) return { t: "desteklemiyor" };
  const ok = rs.filter((r) => r.valid), v = ok.map((r) => r.norm);
  if (!ok.length) return { t: `geçerli sonuç yok (${rs[0].why || "?"}, ${rs[0].placed ?? "?"}/${rs[0].asked ?? "?"})` };
  const spread = Math.max(...v) - Math.min(...v) > 5e-5 ? ` (${f(Math.min(...v))}–${f(Math.max(...v))})` : "";
  return { m: med(v), n: ok.length, t: `${med(ok.map((r) => r.sheets))} pl. ${f(med(v))}${spread}, ${med(ok.map((r) => r.s)).toFixed(1)} sn${ok.length < rs.length ? `, ${ok.length}/${rs.length} geçerli` : ""}` };
};
const g = { az: 0, cok: 0, esit: 0 }, diffs = []; let nbOk = 0, dkOk = 0, dkNo = 0; const total = runs.length * Object.keys(runs[0].rows).length;
console.log("| İş | Nestbolt | Dunnock | Nestbolt'un malzeme farkı |\n|---|---|---|---|");
for (const n of Object.keys(runs[0].rows)) {
  const a = runs.map((r) => r.rows[n].nb), b = runs.map((r) => r.rows[n].dk), A = cell(a), B = cell(b); let d = "";
  nbOk += a.filter((r) => r.valid).length; dkOk += b.filter((r) => r.valid).length; dkNo += b.filter((r) => r.unsupported).length;
  if (A.m && B.m) { const x = (A.m / B.m - 1) * 100; diffs.push(x); d = `${x > 0 ? "+" : ""}${x.toFixed(2)}%`; g[x < -0.05 ? "az" : x > 0.05 ? "cok" : "esit"]++; }
  console.log(`| ${n} | ${A.t} | ${B.t} | ${d} |`);
}
console.log(`\nGeçerli yerleşim: Nestbolt ${nbOk}/${total}, Dunnock ${dkOk}/${total - dkNo} (desteklenmeyen ${dkNo}). Ortak ${diffs.length} iş: Nestbolt ${g.az} işte daha az, ${g.cok} işte daha çok, ${g.esit} işte aynı malzeme; ortanca fark ${med(diffs).toFixed(2)}%.`);
const first = runs.flatMap((r) => Object.values(r.rows).map((x) => x.nb.first)).filter((x) => x != null);
if (first.length) console.log(`Nestbolt ilk sonuç: ortanca ${med(first).toFixed(2)} sn, en geç ${Math.max(...first).toFixed(2)} sn.`);
