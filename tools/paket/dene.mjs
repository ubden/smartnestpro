// Hazır paketi gerçekten kurar ve açar: motorlar yerleşim yapıyor mu, pencere geliyor mu?
// Kullanım (yalnız derleme makinesinde): node tools/paket/dene.mjs <windows | macos | linux>
import { execFileSync, spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { DatabaseSync } from "node:sqlite";

const root = join(dirname(fileURLToPath(import.meta.url)), "../.."), out = join(root, "dist/deneme"), packages = join(root, "dist/paket");
const version = JSON.parse(readFileSync(join(root, "ui/package.json"), "utf8")).version;
const what = process.argv[2], exe = what === "windows" ? ".exe" : "", lib = { windows: "dll", macos: "dylib", linux: "so" }[what];
if (!process.env.CI) throw new Error("bu betik program kurar; yalnız derleme makinesinde çalışır");
mkdirSync(out, { recursive: true });
const run = (cmd, args, o = {}) => execFileSync(cmd, args, { stdio: "inherit", ...o });
const file = (end) => join(packages, readdirSync(packages).find((f) => f.endsWith(end)));

const SHAPE = (w, h) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}mm" height="${h}mm" viewBox="0 0 ${w} ${h}"><path fill="none" stroke="red" d="M0 0h${w}v${h / 3}h-${w / 2}v${(2 * h) / 3}h-${w / 2}z"/></svg>`;

/** Kurulan paketin içindeki motorları komut satırıyla dener. */
function engines(resources) {
  const dir = join(out, "motor");
  mkdirSync(dir, { recursive: true });
  for (const f of [`dunnock.${lib}`, `snp-saw${exe}`]) cpSync(join(resources, f), join(dir, f));
  if (!exe && !(statSync(join(resources, "snp-saw")).mode & 0o111)) throw new Error("snp-saw çalıştırılabilir değil");
  cpSync(join(root, "target/release", `snp${exe}`), join(dir, `snp${exe}`));
  writeFileSync(join(dir, "a.svg"), SHAPE(120, 90));
  writeFileSync(join(dir, "b.svg"), SHAPE(60, 150));
  const said = execFileSync(join(dir, `snp${exe}`), [join(dir, "a.svg"), join(dir, "b.svg"), "--plaka", "600x400", "--sure", "4", "--cikti", join(out, "sonuc.dxf"), "--cikti", join(out, "sonuc.pdf")], { encoding: "utf8" });
  console.log(said);
  const { engines, placed_parts, requested_parts } = JSON.parse(said);
  if (placed_parts !== requested_parts || engines.length !== 3) throw new Error(`eksik: ${engines}`);
}

/** Uygulama 20 saniye açık kalmalı, veri klasörünü kurmalı ve ekranda bir şey göstermeli. */
async function open(cmd, args, data, name, shot) {
  const app = spawn(cmd, args, { stdio: "inherit" }), image = join(out, `${name}.png`);
  let ended = null;
  app.on("exit", (code) => (ended = code));
  await sleep(20_000);
  shot(image);
  if (ended !== null) throw new Error(`uygulama kapandı: ${ended}`);
  if (!existsSync(join(data, "ayarlar.db"))) throw new Error(`veri klasörü kurulmadı: ${data}`);
  // Boş ekranın PNG'si birkaç yüz bayttır.
  if (statSync(image).size < 10_000) throw new Error(`ekran boş: ${image}`);
  app.kill();
  if (what === "linux") try { run("pkill", ["-x", "smartnestpro"]); } catch {}
  await sleep(3000);
}
/** İlk açılış sihirbazı, sonra yerleşimli bir proje: çizim ekranı (WebGL) da sınanır. */
async function twice(cmd, args, data, name, shot) {
  await open(cmd, args, data, name, shot);
  const db = new DatabaseSync(join(data, "ayarlar.db"));
  const old = db.prepare("SELECT json FROM setting WHERE key = 'settings'").get();
  db.prepare("INSERT OR REPLACE INTO setting VALUES ('settings', ?)").run(JSON.stringify({ ...JSON.parse(old?.json ?? "{}"), ready: true, language: "en" }));
  db.close();
  await open(cmd, [...args, join(root, "tools/paket/ornek.snest")], data, `${name}-proje`, shot);
}

/** Dosya özelliklerindeki ürün adı ve sürüm; imza için hepsinde aynı olmalı. */
function labelled(path) {
  const said = execFileSync("powershell", ["-NoProfile", "-Command", `$v=(Get-Item -LiteralPath '${path}').VersionInfo; "$($v.ProductName) $($v.ProductVersion)"`], { encoding: "utf8" }).trim();
  if (said !== `SmartNestPro ${version}`) throw new Error(`${path}: ürün bilgisi "${said}"`);
}

if (what === "windows") {
  const at = join(process.env.LOCALAPPDATA, "SmartNestPro"), setup = file(`${version}_x64-setup.exe`);
  run(setup, ["/S"]);
  for (const f of [setup, join(at, "smartnestpro.exe"), join(at, "snp-saw.exe"), join(root, "target/release/snp.exe")]) labelled(f);
  engines(at);
  await twice(join(at, "smartnestpro.exe"), [], join(process.env.LOCALAPPDATA, "org.smartnestpro.app"), "windows", (shot) =>
    run("powershell", ["-NoProfile", "-Command", `Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $i=New-Object Drawing.Bitmap $b.Width,$b.Height; [Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size); $i.Save('${shot}')`]));
  // winget'in kullandığı komut: kayıt defterinden okunur, pencere açmadan bitmeli.
  const said = execFileSync("reg", ["query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SmartNestPro", "/v", "QuietUninstallString"], { encoding: "utf8" });
  const [, program, args] = /REG_SZ\s+"([^"]+)" (.+?)\s*$/.exec(said);
  run(program, args.split(" "));
  await sleep(8000);
  if (existsSync(join(at, "smartnestpro.exe"))) throw new Error("kaldırma eksik kaldı");
} else if (what === "macos") {
  run("hdiutil", ["attach", "-nobrowse", "-mountpoint", "/tmp/snp", file(".dmg")]);
  run("cp", ["-R", "/tmp/snp/SmartNestPro.app", "/Applications/"]);
  run("codesign", ["--verify", "--deep", "--strict", "--verbose=2", "/Applications/SmartNestPro.app"]);
  run("lipo", ["-info", "/Applications/SmartNestPro.app/Contents/MacOS/smartnestpro"]);
  engines("/Applications/SmartNestPro.app/Contents/Resources");
  await twice("/Applications/SmartNestPro.app/Contents/MacOS/smartnestpro", [], join(homedir(), "Library/Application Support/org.smartnestpro.app"), "macos", (shot) => run("screencapture", ["-x", shot]));
} else {
  const display = { ...process.env, DISPLAY: ":77", WEBKIT_DISABLE_DMABUF_RENDERER: "1" }, data = join(homedir(), ".local/share/org.smartnestpro.app");
  const screen = spawn("Xvfb", [":77", "-screen", "0", "1400x900x24"], { stdio: "ignore" });
  Object.assign(process.env, display);
  run("sudo", ["apt-get", "install", "-y", "-qq", file(".deb")]);
  run("ldd", ["/usr/lib/SmartNestPro/dunnock.so"]);
  // Önizleme PDF gösterir: sistemin WebKitGTK kopyasında görüntüleyici olmalı.
  run("bash", ["-c", "lib=$(ldconfig -p | grep -o '/.*libwebkit2gtk-4.1.so.0' | head -1); echo \"$lib pdfjs: $(strings -a $lib | grep -c pdfjs)\""]);
  engines("/usr/lib/SmartNestPro");
  // Makinenin kendi oturum veri yolunda masaüstü hizmetleri açılamaz ve GTK 25 saniye bekler.
  const session = "dbus-run-session", shot = (image) => run("import", ["-window", "root", image]);
  await twice(session, ["--", "/usr/bin/smartnestpro"], data, "linux-deb", shot);
  run("chmod", ["+x", file(".AppImage")]);
  Object.assign(process.env, { APPIMAGE_EXTRACT_AND_RUN: "1" });
  await open(session, ["--", file(".AppImage"), join(root, "tools/paket/ornek.snest")], data, "linux-appimage", shot);
  screen.kill();
}
writeFileSync(join(out, "tamam.txt"), `${what} ${version}\n`);
process.exit(0);
