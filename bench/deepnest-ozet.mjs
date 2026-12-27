// Kıyas sonuçlarını tabloya döker. Kullanım: node bench/deepnest-ozet.mjs <klasör> > bench/sonuc-deepnest.md
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const dir = process.argv[2], all = readdirSync(dir).filter((f) => f.endsWith(".json")).sort().map((f) => JSON.parse(readFileSync(join(dir, f), "utf8")));
const middle = (l) => { const s = [...l].sort((a, b) => a - b); return s.length % 2 ? s[s.length >> 1] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2; };
/** `t` anına kadarki en iyi malzeme; bütün parçalar yerleşmediyse sonsuz. */
const at = (run, t) => Math.min(...run.filter((x) => x.tam && x.t <= t).map((x) => x.malzeme));
const reach = (run, goal) => run.find((x) => x.tam && x.malzeme <= goal + 1e-4)?.t ?? Infinity;
const n = (v, d = 4) => (Number.isFinite(v) ? v.toFixed(d) : "–"), sec = (v) => (Number.isFinite(v) ? (v < 10 ? v.toFixed(1) : v.toFixed(0)) + " sn" : "ulaşamadı");

const rows = all.map((r) => {
  const { deepnest: T, smartnestpro: S } = r.sure, mine = r.tekrar.map((x) => x.smartnestpro), theirs = r.tekrar.map((x) => x.deepnest);
  const goal = middle(theirs.map((x) => at(x, T))), ends = theirs.map((x) => at(x, T));
  const when = middle(mine.map((x) => reach(x, goal))), own = middle(theirs.map((x) => reach(x, goal)));
  return { r, T, S, goal, ends, at10: middle(mine.map((x) => at(x, 10))), end: middle(mine.map((x) => at(x, S))), when, own, ratio: own / when, bad: theirs.flat().filter((x) => x.hata).length, total: theirs.flat().length };
});
const T = rows[0].T, S = rows[0].S, runs = all[0].tekrar.length;
console.log(`| İş | Parça | Deepnest, ${T} sn (en iyi–en kötü) | SmartNestPro, 10 sn | SmartNestPro, ${S} sn | Fark, ${S} sn | Deepnest'in sonucuna ulaşma |\n|---|---|---|---|---|---|---|`);
for (const x of rows) console.log(`| ${x.r.is} | ${x.r.parca} | ${n(x.goal)} (${n(Math.min(...x.ends))}–${n(Math.max(...x.ends))}) | ${n(x.at10)} | ${n(x.end)} | ${Number.isFinite(x.end) ? ((x.end / x.goal - 1) * 100).toFixed(1).replace("-", "−") + "%" : "–"} | ${sec(x.when)}${Number.isFinite(x.own) ? ` (Deepnest: ${sec(x.own)})` : ""} |`);
const hit = rows.filter((x) => x.when <= S), fives = rows.filter((x) => x.when * 5 <= x.own), diffs = rows.map((x) => (x.end / x.goal - 1) * 100).filter(Number.isFinite);
console.log(`
- ${runs} tekrarın ortancası. Malzeme: kullanılan plaka alanı / bir plakanın alanı; küçük daha iyi.
- Deepnest'in ${T} saniyedeki sonucuna ${S} saniye içinde ulaşılan iş: **${hit.length} / ${rows.length}**.
- Aynı sonuca Deepnest'ten en az 5 kat önce ulaşılan iş: **${fives.length} / ${rows.length}**.
- ${S} saniyede malzeme farkının ortancası: ${middle(diffs).toFixed(1)}% (${Math.min(...diffs).toFixed(1)}% ile ${Math.max(...diffs).toFixed(1)}% arası).
- Denetimden geçmeyip sayılmayan Deepnest yerleşimi: ${rows.reduce((a, x) => a + x.bad, 0)} / ${rows.reduce((a, x) => a + x.total, 0)}.
- İşlemci: ${[...new Set(all.map((r) => r.islemci))].join("; ")}.`);
