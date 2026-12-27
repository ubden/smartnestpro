// Tarayıcı demosunun çekirdeğini derler: crates/web → ui/src/web/pkg/
// Gerekenler: clang (SQLite ve QuickJS'in C kaynağı için) ve wasm-bindgen 0.2.131.
//   cargo install wasm-bindgen-cli --version 0.2.131 --locked
// Kullanım: node tools/web/cekirdek.mjs [profil]   (varsayılan: release)
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, rmSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const profile = process.argv[2] ?? "release", target = "wasm32-unknown-unknown", out = join(root, "ui/src/web/pkg");
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: "inherit" });

run("cargo", ["build", "--profile", profile, "--target", target, "-p", "snp-web"]);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
run("wasm-bindgen", ["--target", "web", "--out-dir", out, "--out-name", "snp", "--no-typescript", "--remove-name-section", "--remove-producers-section", "--experimental-reset-state-function", join(root, "target", target, profile, "snp_web.wasm")]);
// Aynı bağlayıcı kodun ikinci kopyası: dosya okuyan yalıtılmış kopyanın kendi durumu olur.
copyFileSync(join(out, "snp.js"), join(out, "aside.js"));
console.log(`${(statSync(join(out, "snp_bg.wasm")).size / 1e6).toFixed(1)} MB`);
