/** Çekirdeğin kendisi. Dosya ve post okuma yalıtılmış ikinci kopyada, arama ayrı işçidedir. */
import * as core from "./pkg/snp.js";
import * as aside from "./pkg/aside.js";
import wasm from "./pkg/snp_bg.wasm?url";
import { drop, read, write } from "./keep";

const RECOVERY = "/veri/kurtarma.snest", SETTINGS = "/veri/ayarlar.db";
const solvers = new Map<number, Worker>();
const post = (m: unknown, move: Transferable[] = []) => (self as unknown as Worker).postMessage(m, move);

let begun = false;
/** Her soru temiz bir kopyaya gider: bozuk dosya çökse de uygulama ayakta kalır. */
function ask(module: WebAssembly.Module, mode: string, input: Uint8Array): Uint8Array {
  if (begun) aside.__wbg_reset_state();
  else aside.initSync({ module });
  begun = true;
  return aside.answer(mode, input);
}

async function open() {
  const module = await WebAssembly.compile(await (await fetch(wasm)).arrayBuffer());
  core.initSync({ module });
  const [settings, recovery] = await Promise.all([read("ayarlar"), read("kurtarma")]).catch(() => []);
  if (settings) core.put(SETTINGS, settings);
  if (recovery) core.put(RECOVERY, recovery);
  core.open(
    (mode: string, input: Uint8Array) => ask(module, mode, input),
    (id: number, _mode: string, request: string) => {
      const w = new Worker(new URL("./solver.ts", import.meta.url), { type: "module" });
      solvers.set(id, w);
      const end = () => (w.terminate(), solvers.delete(id), core.line(id, undefined));
      w.onmessage = ({ data }: MessageEvent<string | null>) => (data === null ? end() : core.line(id, data));
      w.onerror = end;
      w.postMessage({ module, request });
    },
    (id: number) => (solvers.get(id)?.terminate(), void solvers.delete(id)),
  );
  return !!recovery;
}

let kept = false, saved = 0;
const ready = open().then((r) => {
  kept = r;
  saved = core.changes();
  setInterval(keep, 3000);
});

/** Ayarlar ve kurtarma dosyası tarayıcının deposunda kalır; sunucuya hiçbir şey gitmez. */
function keep() {
  const fresh = core.tick(true);
  if (core.changes() !== saved) {
    saved = core.changes();
    void write("ayarlar", core.image()).catch(() => {});
  }
  const now = core.has(RECOVERY);
  if (fresh) void write("kurtarma", core.take(RECOVERY)!).catch(() => {});
  else if (kept && !now) void drop("kurtarma").catch(() => {});
  kept = now;
}

type Ask = { id: number; name?: string; args?: string; put?: string; bytes?: Uint8Array; take?: string };
self.onmessage = async ({ data: d }: MessageEvent<Ask>) => {
  try {
    await ready;
    if (d.put) return core.put(d.put, d.bytes!), post({ id: d.id });
    if (d.take) return post({ id: d.id, bytes: core.take(d.take) });
    let ok: string;
    try {
      ok = core.call(d.name!, d.args!);
    } catch (e) {
      // Çekirdeğin kendi hatası metindir; başka her şey çöküştür.
      if (typeof e !== "string") throw e;
      return post({ id: d.id, bad: e });
    }
    post({ id: d.id, ok });
    if (d.name !== "nest.poll" && core.changes() !== saved) keep();
  } catch (e) {
    post({ broken: String(e) });
  }
};
