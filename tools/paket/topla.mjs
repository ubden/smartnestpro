// Derlenen paketleri tek klasörde, sürümlü adlarla toplar: dist/paket/
// Kullanım: node tools/paket/topla.mjs <windows | windows-offline | store | macos | linux | cli>
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../.."), out = join(root, "dist/paket"), release = join(root, "target/release");
export const version = JSON.parse(readFileSync(join(root, "ui/package.json"), "utf8")).version;
const what = process.argv[2], win = process.platform === "win32", exe = win ? ".exe" : "";
const system = { win32: "windows-x64", darwin: "macos", linux: "linux-x64" }[process.platform];
mkdirSync(out, { recursive: true });

const move = (from, name) => (renameSync(from, join(out, name)), console.log(name));
/** Klasörü sıkıştırır; Windows'un kendi tar'ı .zip yazar. */
function pack(dir, name) {
  const tar = win ? join(process.env.SystemRoot, "System32/tar.exe") : "tar", file = name + (win ? ".zip" : ".tar.gz");
  execFileSync(tar, [win ? "-acf" : "-czf", join(out, file), "-C", dirname(dir), dir.slice(dirname(dir).length + 1)], { stdio: "inherit" });
  rmSync(dir, { recursive: true });
  console.log(file);
}
/** Program, yanındaki motorlar ve lisanslar. */
function folder(name, program, to) {
  const dir = join(root, "target/toplanan", name), lib = { win32: "dll", darwin: "dylib", linux: "so" }[process.platform];
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(join(dir, "lisanslar"), { recursive: true });
  cpSync(join(release, program), join(dir, to));
  cpSync(join(root, "vendor/dunnock", system, `dunnock.${lib}`), join(dir, `dunnock.${lib}`));
  cpSync(join(root, "vendor/packingsolver", system, `snp-saw${exe}`), join(dir, `snp-saw${exe}`));
  for (const f of ["LICENSE", "THIRD_PARTY_NOTICES.md"]) cpSync(join(root, f), join(dir, f));
  for (const f of ["LICENSE", "NOTICE", "LICENSE.clipper2"]) cpSync(join(root, "vendor/dunnock", f), join(dir, "lisanslar/dunnock", f));
  cpSync(join(root, "vendor/packingsolver/LICENSE"), join(dir, "lisanslar/packingsolver/LICENSE"));
  cpSync(join(root, "vendor/packingsolver/lisanslar"), join(dir, "lisanslar/packingsolver"), { recursive: true });
  return dir;
}

const setup = join(release, `bundle/nsis/SmartNestPro_${version}_x64-setup.exe`);
if (what === "windows") {
  move(setup, `SmartNestPro_${version}_x64-setup.exe`);
  pack(folder("SmartNestPro", "smartnestpro.exe", "SmartNestPro.exe"), `SmartNestPro_${version}_x64-portable`);
} else if (what === "windows-offline") {
  move(setup, `SmartNestPro_${version}_x64-offline-setup.exe`);
} else if (what === "store") {
  // İmzasız .msix: Microsoft Store yayımlarken kendi imzasını atar.
  const dir = folder("store", "smartnestpro.exe", "smartnestpro.exe"), msix = join(root, "apps/desktop/msix"), manifest = join(dir, "AppxManifest.xml");
  const kits = join(process.env["ProgramFiles(x86)"], "Windows Kits/10/bin");
  const kit = join(kits, readdirSync(kits).filter((d) => existsSync(join(kits, d, "x64/makeappx.exe"))).sort().at(-1), "x64");
  const values = { ...JSON.parse(readFileSync(join(msix, "kimlik.json"), "utf8")), version };
  writeFileSync(manifest, readFileSync(join(msix, "AppxManifest.xml"), "utf8").replace(/\{(\w+)\}/g, (_, k) => values[k].replaceAll("&", "&amp;").replaceAll('"', "&quot;")));
  cpSync(join(msix, "simge"), join(dir, "simge"), { recursive: true });
  const config = join(root, "target/toplanan/priconfig.xml"), quiet = { stdio: ["ignore", "ignore", "inherit"] };
  execFileSync(join(kit, "makepri.exe"), ["createconfig", "/cf", config, "/dq", "en-US", "/pv", "10.0.0", "/o"], quiet);
  // Kaynak dizini tek dosyada kalsın; ayrı dil ve ölçek paketi üretilmez.
  writeFileSync(config, readFileSync(config, "utf8").replace(/<packaging>[\s\S]*?<\/packaging>/, ""));
  execFileSync(join(kit, "makepri.exe"), ["new", "/pr", dir, "/cf", config, "/mn", manifest, "/of", join(dir, "resources.pri"), "/o"], quiet);
  const name = `SmartNestPro_${version}_x64.msix`;
  execFileSync(join(kit, "makeappx.exe"), ["pack", "/o", "/d", dir, "/p", join(out, name)], quiet);
  console.log(name);
} else if (what === "macos") {
  const dir = join(root, "target/universal-apple-darwin/release/bundle/dmg");
  move(join(dir, readdirSync(dir).find((f) => f.endsWith(".dmg"))), `SmartNestPro_${version}_universal.dmg`);
} else if (what === "linux") {
  for (const [dir, end] of [["appimage", "x86_64.AppImage"], ["deb", "amd64.deb"], ["rpm", "x86_64.rpm"]]) {
    const at = join(release, "bundle", dir);
    move(join(at, readdirSync(at).find((f) => f.endsWith(end.slice(end.lastIndexOf("."))))), `SmartNestPro_${version}_${end}`);
  }
} else if (what === "cli") {
  if (!existsSync(join(release, `snp${exe}`))) throw new Error("önce: cargo build --release -p snp-cli");
  pack(folder(`snp-${version}`, `snp${exe}`, `snp${exe}`), `snp_${version}_${system}`);
} else throw new Error("ne toplanacak?");
