// Yayın notu: CHANGELOG.md içindeki bu sürümün bölümü ve indirme tablosu.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../.."), version = JSON.parse(readFileSync(join(root, "ui/package.json"), "utf8")).version;
const log = readFileSync(join(root, "CHANGELOG.md"), "utf8").replaceAll("\r", ""), start = log.indexOf(`\n## ${version}`);
if (start < 0) throw new Error(`CHANGELOG.md içinde ${version} bölümü yok`);
const end = log.indexOf("\n## ", start + 4), body = log.slice(log.indexOf("\n", start + 1), end < 0 ? undefined : end).trim();
console.log(`${body}

| İndir / Download | |
|---|---|
| Windows 10/11 | \`SmartNestPro_${version}_x64-setup.exe\` |
| Windows, internetsiz / offline | \`SmartNestPro_${version}_x64-offline-setup.exe\` |
| Windows, kurulumsuz / portable | \`SmartNestPro_${version}_x64-portable.zip\` |
| macOS 12+ | \`SmartNestPro_${version}_universal.dmg\` |
| Linux | \`.AppImage\`, \`.deb\`, \`.rpm\` |
| Komut satırı / CLI | \`snp_${version}_*\` |

Paketler henüz imzalı değildir; özetleri \`SHA256SUMS.txt\` içindedir. Ücretsiz imza için SignPath Foundation'a başvurduk, yanıt bekliyoruz. / Packages are not code-signed yet; checksums are in \`SHA256SUMS.txt\`. We have applied to the SignPath Foundation for free code signing and are waiting for the answer.

[Code signing policy](https://github.com/ubden/smartnestpro/blob/main/CODE_SIGNING.md)`);
