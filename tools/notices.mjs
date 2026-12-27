// THIRD_PARTY_NOTICES.md üretir: dağıtılan programa giren her bileşen, lisansı ve lisans metni.
// Kullanım: node tools/notices.mjs   (cargo ve ui/node_modules hazır olmalı)
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const texts = new Map(); // metin → [bileşen]
const missing = [];
const texted = /^(licen[cs]e|copying|copyright|notice|ofl|unlicense|third_party)/i;

function add(name, dir, license) {
  const files = existsSync(dir) ? readdirSync(dir).filter((f) => texted.test(f) && /^[^.]*$|\.(txt|md)$|^LICENSE[-.]/i.test(f)) : [];
  let found = 0;
  for (const f of files) {
    let body;
    try {
      body = readFileSync(join(dir, f), "utf8").replace(/\r/g, "").trim();
    } catch {
      continue; // klasör
    }
    if (!body) continue;
    found++;
    texts.set(body, [...(texts.get(body) ?? []), name]);
  }
  if (!found) missing.push(`${name} (${license})`);
}

// Rust: yalnız programa bağlanan (derleme ve test dışı) bağımlılıklar; paketi çıkan bütün sistemler ve tarayıcı.
const targets = ["x86_64-pc-windows-msvc", "x86_64-apple-darwin", "aarch64-apple-darwin", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "wasm32-unknown-unknown"];
const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", ...targets.flatMap((t) => ["--filter-platform", t])], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 }));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const used = new Set();
const walk = (id) => {
  if (used.has(id)) return;
  used.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) walk(d.pkg);
};
for (const root of ["smartnestpro", "snp-cli", "snp-web"]) walk(meta.packages.find((p) => p.name === root).id);
const rows = [];
for (const p of [...used].map((id) => packages.get(id)).sort((a, b) => a.name.localeCompare(b.name))) {
  if (p.name === "smartnestpro" || p.name.startsWith("snp-")) continue;
  const license = p.license ?? "?";
  rows.push(`| ${p.name} | ${p.version} | ${license} | ${p.repository ?? ""} |`);
  let dir = dirname(p.manifest_path);
  if (p.name.startsWith("nestbolt")) dir = join(root, "vendor/nestbolt");
  add(`${p.name} ${p.version}`, dir, license);
  // QuickJS'in C kaynağı bu paketin içinde, kendi lisansıyla gelir.
  if (p.name === "rquickjs-sys") add("QuickJS (quickjs-ng 0.18)", join(dir, "quickjs"), "MIT");
}

// Arayüz: yalnız çalışma zamanı paketleri.
const ui = JSON.parse(readFileSync(join(root, "ui/package.json"), "utf8"));
const queue = Object.keys(ui.dependencies), seen = new Set();
while (queue.length) {
  const name = queue.shift();
  if (seen.has(name)) continue;
  seen.add(name);
  const dir = join(root, "ui/node_modules", name), p = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  rows.push(`| ${name} | ${p.version} | ${p.license} | ${typeof p.repository === "string" ? p.repository : (p.repository?.url ?? "")} |`);
  add(`${name} ${p.version}`, dir, p.license);
  queue.push(...Object.keys(p.dependencies ?? {}));
}
add("Dunnock 2.0.0 ve Clipper2", join(root, "vendor/dunnock"), "Apache-2.0");
add("PackingSolver 3c25495e", join(root, "vendor/packingsolver"), "MIT");
for (const f of readdirSync(join(root, "vendor/packingsolver/lisanslar"))) {
  const body = readFileSync(join(root, "vendor/packingsolver/lisanslar", f), "utf8").replace(/\r/g, "").trim();
  texts.set(body, [...(texts.get(body) ?? []), `${f.replace(/^[A-Z]+\./, "")} (PackingSolver ile)`]);
}
add("IBM Plex Sans, IBM Plex Mono", join(root, "ui/public/fonts"), "OFL-1.1");

const bad = rows.filter((r) => /\|\s*(\?|GPL-2\.0-only|AGPL|SSPL|BUSL)/i.test(r));
if (bad.length) throw new Error(`GPL-3.0 ile uyumsuz veya belirsiz lisans:\n${bad.join("\n")}`);

const out = `# Üçüncü taraf bildirimleri

SmartNestPro GPL-3.0 lisanslıdır. Aşağıdaki bileşenleri içerir; her biri kendi lisansıyla kalır.
Bu dosya \`node tools/notices.mjs\` ile üretilir, elle değiştirilmez.

## Kaynağı depoda tutulanlar

- **Nestbolt 0.5.0** (MIT): yerleştirme motoru ve bağımsız denetleyici. \`vendor/nestbolt\`, değiştirilmeden.
  SVG yay dönüşümü (\`crates/import\`) Nestbolt'tan uyarlanmıştır.
- **Dunnock 2.0.0** (Apache-2.0): ikinci yerleştirme motoru, hazır kitaplık (masaüstü). İçinde **Clipper2** (BSL-1.0)
  vardır. Kaynak ve özet: \`vendor/dunnock/KAYNAK.md\`.
- **PackingSolver** (MIT, \`3c25495e\`): panel testeresi için giyotin çözücü, ayrı program (masaüstü). İçinde **HiGHS** (MIT),
  **Boost** (BSL-1.0), **nlohmann/json** (MIT) ve aynı yazarın yardımcı kitaplıkları (MIT) vardır. Kaynak, sürümler ve özet:
  \`vendor/packingsolver/KAYNAK.md\`.
- **IBM Plex Sans / Mono** (SIL OFL 1.1): arayüz ve PDF yazı tipi.
- **SQLite** (kamu malı): \`libsqlite3-sys\` içinde.
- **QuickJS** (MIT, quickjs-ng 0.18): post'ları çalıştıran JavaScript yorumlayıcısı, \`rquickjs-sys\` içinde.
- **LinuxCNC / QtPlasmaC** (GPL-2.0-veya-sonrası, GPL-3.0 ile dağıtılır): kesim tablosu içe almadaki alan eşlemesi
  (\`crates/cam/src/table.rs\`) \`qtplasmac-materials.py\` dosyasından; plazma post'undaki komut sırası ve küçük delik kuralları
  belgelerinden uyarlanmıştır. <https://github.com/LinuxCNC/linuxcnc>

## Bileşenler

| Ad | Sürüm | Lisans | Kaynak |
|---|---|---|---|
${rows.join("\n")}
${missing.length ? `\nPaketinde ayrı lisans metni bulunmayanlar (lisansı yukarıda, metni aşağıdaki aynı lisanslarla birdir): ${missing.join(", ")}.\n` : ""}
## Lisans metinleri

${[...texts].map(([body, names]) => `### ${[...new Set(names)].join(", ")}\n\n\`\`\`\n${body.replaceAll("```", "'''")}\n\`\`\``).join("\n\n")}
`;
writeFileSync(join(root, "THIRD_PARTY_NOTICES.md"), out);
console.log(`${rows.length} bileşen, ${texts.size} lisans metni, ${missing.length} metinsiz, ${(out.length / 1024).toFixed(0)} KB`);
console.log(missing.join("\n"));
