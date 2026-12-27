import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Geliştirmede arayüz tarayıcıda açılır; /call istekleri örnek sunucuya gider
// (crates/app/examples/sunucu.rs). Dağıtılan uygulamada sunucu yoktur.
// `--mode web`: tarayıcı demosu. Çekirdek WebAssembly olarak sayfayla gelir (npm run web).
export default defineConfig(({ mode }) => {
  const web = mode === "web";
  return {
    plugins: [react()],
    clearScreen: false,
    base: web ? "./" : "/",
    resolve: { alias: { "#page": web ? "/src/web/host.ts" : "/src/web/none.ts", env: "/src/web/env.ts" } },
    server: { host: "127.0.0.1", port: web ? 5181 : 5180, strictPort: true, fs: { allow: [".."] }, proxy: web ? undefined : { "/call": "http://127.0.0.1:5178" } },
    preview: { host: "127.0.0.1", port: 5182, strictPort: true },
    worker: { format: "es" },
    build: { target: "es2022", chunkSizeWarningLimit: 900, outDir: web ? "dist-web" : "dist", emptyOutDir: true },
  };
});
