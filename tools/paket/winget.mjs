// winget-pkgs deposuna gönderilecek bildirimleri üretir: dist/winget/manifests/u/Ubden/SmartNestPro/<sürüm>/
// Kullanım: node tools/paket/winget.mjs   (dist/paket içinde Windows kurulumu olmalı)
// Göndermek ayrı ve elle yapılan bir adımdır; bkz. docs/YAYIN.md.
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const version = JSON.parse(readFileSync(join(root, "ui/package.json"), "utf8")).version, name = `SmartNestPro_${version}_x64-setup.exe`;
const sha = createHash("sha256").update(readFileSync(join(root, "dist/paket", name))).digest("hex").toUpperCase();
const id = "Ubden.SmartNestPro", schema = "1.12.0", repo = "https://github.com/ubden/smartnestpro", day = new Date().toISOString().slice(0, 10);
const out = join(root, "dist/winget/manifests/u/Ubden/SmartNestPro", version);
const text = (type, body) => `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${type.toLowerCase()}.${schema}.schema.json\n\nPackageIdentifier: ${id}\nPackageVersion: ${version}\n${body.trim()}\nManifestType: ${type}\nManifestVersion: ${schema}\n`;
const common = (o) => `
PackageLocale: ${o.locale}
Publisher: Ubden
PublisherUrl: https://www.ubden.com
PublisherSupportUrl: ${repo}/issues
PrivacyUrl: ${repo}/blob/main/docs/${o.terms}
Author: Ubden
PackageName: SmartNestPro
PackageUrl: https://www.ubden.com/services/software-development/products/smartnestpro
License: GPL-3.0-only
LicenseUrl: ${repo}/blob/main/LICENSE
Copyright: © 2026 Ubden
ShortDescription: ${o.short}
Description: ${o.long}
Tags:
${o.tags.map((t) => `- ${t}`).join("\n")}
ReleaseNotesUrl: ${repo}/releases/tag/v${version}`;

mkdirSync(out, { recursive: true });
writeFileSync(join(out, `${id}.yaml`), text("version", "DefaultLocale: en-US"));
writeFileSync(join(out, `${id}.installer.yaml`), text("installer", `
InstallerLocale: en-US
Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.17763.0
InstallerType: nullsoft
Scope: user
InstallModes:
- interactive
- silent
- silentWithProgress
InstallerSwitches:
  Silent: /S
  SilentWithProgress: /P
UpgradeBehavior: install
FileExtensions:
- snest
ReleaseDate: ${day}
Installers:
- Architecture: x64
  InstallerUrl: ${repo}/releases/download/v${version}/${name}
  InstallerSha256: ${sha}`));
writeFileSync(join(out, `${id}.locale.en-US.yaml`), text("defaultLocale", `${common({ locale: "en-US", terms: "TERMS.md", short: "Open source nesting for sheet metal, panels, fabric, leather and signs.", long: "SmartNestPro nests DXF, DWG, SVG, PDF and LightBurn parts on sheets, panels, rolls, hides and bars. It includes orders, stock and remnants, technical drawings, labels, quotes, toolpaths and G-code. Everything runs on your own computer.", tags: ["cad", "cam", "cnc", "cutting", "dxf", "laser", "nesting", "plasma"] })}\nMoniker: smartnestpro`));
writeFileSync(join(out, `${id}.locale.tr-TR.yaml`), text("locale", common({ locale: "tr-TR", terms: "KULLANIM-KOSULLARI.md", short: "Sac, panel, kumaş, deri ve tabela için açık kaynak kesim yerleşimi.", long: "SmartNestPro; DXF, DWG, SVG, PDF ve LightBurn parçalarını sac, panel, top, deri ve çubuklara yerleştirir. Sipariş, stok ve artık takibi, teknik resim, etiket, teklif, takım yolu ve G-code içerir. Her şey kendi bilgisayarında çalışır.", tags: ["cad", "cam", "cnc", "dxf", "kesim", "lazer", "nesting", "plazma"] })));
console.log(out);
