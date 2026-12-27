// Yardımcı motorları bulunulan sistem için hazırlar: vendor/{dunnock,packingsolver}/<sistem>/
// Kullanım: node tools/paket/motor.mjs [dunnock] [packingsolver]
//   dunnock        PyPI'daki resmî paketten alınır, özeti aşağıdaki değerle karşılaştırılır
//   packingsolver  sabit sürümün kaynağından derlenir (git, cmake ve C++ derleyicisi gerekir)
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const work = join(root, "target/motor");
const { platform, arch } = process;
const system = { win32: `windows-${arch}`, linux: `linux-${arch}`, darwin: "macos" }[platform];
const run = (cmd, args, cwd = root) => execFileSync(cmd, args, { cwd, stdio: "inherit" });

const VERSION = "2.0.0";
const WHEELS = {
  "windows-x64": [["win_amd64", "1f8df528296737b25cee9fe3dcd5af9f9a5455912ed6bb45e03accbe7f1f2c80"]],
  "linux-x64": [["manylinux_2_26_x86_64.manylinux_2_28_x86_64", "c1e19ecc6134ae91b376d26535f3f352e6e03f0e5653847aae1eaafefebab6f9"]],
  "linux-arm64": [["manylinux_2_26_aarch64.manylinux_2_28_aarch64", "c6f8d03f039d333280fed1d9b206aae02f0748d07d954f31886f01085ad9a473"]],
  macos: [["macosx_11_0_arm64", "05a3daf036c2ea88cc5a025e078206ce5e35124a2fe675f78b23194c670040fe"], ["macosx_11_0_x86_64", "0d0f19bbd37287e2485bcc0980f75e980b26bd1ccd1a94effecacc864eddc553"]],
};
const COMMIT = "3c25495e9712b1d2d27d1ba8488b6665abc12dec";

async function dunnock() {
  const out = join(root, "vendor/dunnock", system), inside = { win32: "dunnock.dll", linux: "libdunnock.so", darwin: "libdunnock.dylib" }[platform];
  const { urls } = await (await fetch(`https://pypi.org/pypi/dunnock/${VERSION}/json`)).json();
  const found = [];
  for (const [tag, sha256] of WHEELS[system]) {
    const name = `dunnock-${VERSION}-py3-none-${tag}.whl`, dir = join(work, tag);
    const bytes = Buffer.from(await (await fetch(urls.find((u) => u.filename === name).url)).arrayBuffer());
    const real = createHash("sha256").update(bytes).digest("hex");
    if (real !== sha256) throw new Error(`${name}: beklenen özet ${sha256}, gelen ${real}`);
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "paket.zip"), bytes);
    run(platform === "win32" ? "python" : "python3", ["-I", "-m", "zipfile", "-e", join(dir, "paket.zip"), dir]);
    found.push(join(dir, "dunnock", inside));
  }
  mkdirSync(out, { recursive: true });
  const to = join(out, inside.replace(/^lib/, ""));
  if (platform === "darwin") {
    run("lipo", ["-create", ...found, "-output", to]);
    run("codesign", ["--force", "--sign", "-", to]);
  } else copyFileSync(found[0], to);
  console.log(to);
}

function packingsolver() {
  const out = join(root, "vendor/packingsolver", system), name = platform === "win32" ? "snp-saw.exe" : "snp-saw";
  const source = join(work, "packingsolver"), build = join(work, "ps");
  // GitHub önbelleği target/ içindeki dosyaları siler, klasörleri bırakır: .git klasörünün varlığı yetmez.
  if (!existsSync(join(source, ".git/HEAD"))) {
    for (const dir of [source, build]) rmSync(dir, { recursive: true, force: true });
    run("git", ["clone", "--filter=blob:none", "--no-checkout", "https://github.com/fontanf/packingsolver", source]);
  }
  run("git", ["checkout", "--quiet", COMMIT], source);
  const own = platform === "darwin" ? ["-DCMAKE_OSX_ARCHITECTURES=arm64;x86_64", "-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0"] : platform === "linux" ? ["-DCMAKE_EXE_LINKER_FLAGS=-static-libstdc++ -static-libgcc"] : [];
  run("cmake", ["-S", join(root, "vendor/packingsolver/kaynak"), "-B", build, `-DPACKINGSOLVER=${source}`, "-DCMAKE_BUILD_TYPE=Release", ...own]);
  run("cmake", ["--build", build, "--target", "snp-saw", "--config", "Release", "--parallel", "4"]);
  mkdirSync(out, { recursive: true });
  const to = join(out, name);
  copyFileSync([join(build, "Release", name), join(build, name)].find(existsSync), to);
  if (platform !== "win32") {
    chmodSync(to, 0o755);
    run("strip", platform === "darwin" ? ["-x", to] : [to]);
  }
  if (platform === "darwin") run("codesign", ["--force", "--sign", "-", to]);
  console.log(to, createHash("sha256").update(readFileSync(to)).digest("hex"));
}

const wanted = process.argv.slice(2);
if (!wanted.length || wanted.includes("dunnock")) await dunnock();
if (!wanted.length || wanted.includes("packingsolver")) packingsolver();
