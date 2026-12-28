/** Tarayıcı demosu: çekirdek ayrı bir Web Worker'da çalışır, bu dosya onunla konuşur. */
import type { Failure } from "../types";

type Search = { start: number; module: WebAssembly.Module; request: string } | { stop: number };
type Reply = { id: number; ok?: string; bad?: string; bytes?: Uint8Array };

const brain = new Worker(new URL("./brain.ts", import.meta.url), { type: "module" });
const waiting = new Map<number, { done: (r: Reply) => void; fail: (e: Failure) => void }>();
let next = 1;

/** Aramalar. Her biri ayrı işçidir ve buradan açılır; işçi içinden işçi açmayı her tarayıcı desteklemez. */
const solvers = new Map<number, Worker>();
function stop(id: number) {
  solvers.get(id)?.terminate();
  solvers.delete(id);
}
function search(id: number, module: WebAssembly.Module, request: string) {
  const w = new Worker(new URL("./solver.ts", import.meta.url), { type: "module" });
  solvers.set(id, w);
  const line = (text: string | null) => {
    if (text === null) stop(id);
    brain.postMessage({ line: id, text });
  };
  w.onmessage = ({ data }: MessageEvent<string | null>) => line(data);
  w.onerror = () => line(null);
  w.postMessage({ module, request });
}

/** Çekirdek çöktüyse sayfa yenilenir; son iş kurtarma dosyasından geri gelir. */
function broken(detail: string) {
  const e: Failure = { message: { tr: "Demo durdu. Sayfayı yenile; işin tarayıcında saklı, geri açılır.", de: "Die Demo wurde angehalten. Laden Sie die Seite neu; Ihre Arbeit ist im Browser gespeichert und öffnet sich wieder." }[document.documentElement.lang] ?? "The demo stopped. Reload the page; your work is kept in the browser and will reopen.", detail };
  waiting.forEach((w) => w.fail(e));
  waiting.clear();
}
brain.onmessage = ({ data }: MessageEvent<Reply | Search | { broken: string }>) => {
  if ("start" in data) return search(data.start, data.module, data.request);
  if ("stop" in data) return stop(data.stop);
  if ("broken" in data) return broken(data.broken);
  const w = waiting.get(data.id);
  waiting.delete(data.id);
  if (!w) return;
  if (data.bad !== undefined) w.fail(JSON.parse(data.bad) as Failure);
  else w.done(data);
};
brain.onerror = (e) => broken(e.message);

const send = (message: Record<string, unknown>, move: Transferable[] = []) =>
  new Promise<Reply>((done, fail) => {
    const id = next++;
    waiting.set(id, { done, fail });
    brain.postMessage({ id, ...message }, move);
  });

export async function call<T>(name: string, args: Record<string, unknown>): Promise<T> {
  // Sistemin PDF programı yerine tarayıcının yazdırma penceresi açılır.
  if (args.open) {
    const { files } = await call<{ files: { data: string; ext: string }[] }>(name, { ...args, open: undefined, final: true });
    files.filter((f) => f.ext === "pdf").forEach((f) => print(f.data));
    return { opened: files.length } as T;
  }
  return JSON.parse((await send({ name, args: JSON.stringify(args) })).ok!) as T;
}

/** Seçilen projeyi çekirdeğin belleğine koyar ve oradaki adını döndürür. */
export async function put(file: File): Promise<string> {
  const path = `/proje/${file.name}`;
  const bytes = new Uint8Array(await file.arrayBuffer());
  await send({ put: path, bytes }, [bytes.buffer]);
  return path;
}

export const take = async (path: string): Promise<Uint8Array | undefined> => (await send({ take: path })).bytes;

function print(data: string) {
  const url = URL.createObjectURL(new Blob([Uint8Array.from(atob(data), (c) => c.charCodeAt(0))], { type: "application/pdf" }));
  const frame = Object.assign(document.createElement("iframe"), { src: url, title: "PDF" });
  frame.style.cssText = "position:fixed;width:1px;height:1px;opacity:0;border:0;right:0;bottom:0";
  frame.onload = () => frame.contentWindow?.print();
  document.body.append(frame);
  // Yazdırma penceresi açıkken çerçeve kalmalı.
  setTimeout(() => (frame.remove(), URL.revokeObjectURL(url)), 120_000);
}
