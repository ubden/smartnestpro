import type { Failure } from "./types";

/** Masaüstü uygulamasında mı, geliştirme için tarayıcıda mı çalışıyoruz? */
export const desktop = "__TAURI_INTERNALS__" in window;
/** Tarayıcı demosu mu? Çekirdek sunucuda değil, sayfanın içinde çalışır. */
export const web = import.meta.env.MODE === "web";
const page = web ? import("#page") : null;

export async function call<T = unknown>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  if (desktop) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>("call", { name, args });
  }
  if (page) return (await page).call<T>(name, args);
  const r = await fetch("/call", { method: "POST", headers: { "X-Snp": "1" }, body: JSON.stringify({ name, args }) });
  if (!r.ok && r.status !== 422) throw { message: `HTTP ${r.status}` } satisfies Failure;
  const body = await r.json();
  if (!r.ok) throw body as Failure;
  return body as T;
}

/** Uygulama bir `.snest` dosyasıyla başlatıldıysa yolu (bir kez verilir). */
export const startupFile = async () => (await import("@tauri-apps/api/core")).invoke<string | null>("startup");

/** Microsoft Store'dan mı kuruldu? Öyleyse güncellemeyi Store yapar. */
export const fromStore = async () => desktop && (await import("@tauri-apps/api/core")).invoke<boolean>("from_store");

export function failure(e: unknown): Failure {
  if (e && typeof e === "object" && "message" in e) return e as Failure;
  return { message: String(e) };
}

const DRAWINGS = [{ name: "DXF, DWG, SVG, PDF, AI, LightBurn", extensions: ["dxf", "dwg", "svg", "pdf", "ai", "lbrn2", "lbrn", "sekil"] }];
const TABLES = [{ name: "Excel, CSV", extensions: ["xlsx", "xls", "xlsb", "ods", "csv", "tsv", "txt"] }];
const accept = (f: { extensions: string[] }[]) => f.flatMap((x) => x.extensions).map((e) => `.${e}`).join(",");
const PROJECT = [{ name: "SmartNestPro", extensions: ["snest"] }];

function pick(accept: string): Promise<File[]> {
  return new Promise((done) => {
    const i = Object.assign(document.createElement("input"), { type: "file", multiple: true, accept });
    i.onchange = () => done([...(i.files ?? [])]);
    i.oncancel = () => done([]);
    i.click();
  });
}

const base64 = (f: File) =>
  new Promise<string>((done, fail) => {
    const r = new FileReader();
    r.onload = () => done(String(r.result).split(",")[1] ?? "");
    r.onerror = () => fail(r.error);
    r.readAsDataURL(f);
  });

export const addFiles = async <T>(files: File[]) =>
  call<T>("files.data", { files: await Promise.all(files.map(async (f) => ({ name: f.name, data: await base64(f) }))) });

/** Dosya seçtirir; hiçbir şey seçilmezse `null`. */
export async function chooseDrawings<T>(): Promise<T | null> {
  if (desktop) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const paths = await open({ multiple: true, filters: DRAWINGS });
    return paths?.length ? call<T>("files.add", { paths }) : null;
  }
  const files = await pick(accept(DRAWINGS));
  return files.length ? addFiles<T>(files) : null;
}

/** Parça listesi: masaüstünde yol, tarayıcıda içerik. `intake.table.*` komutlarına olduğu gibi verilir. */
export type TableSource = { path: string } | { name: string; data: string };
export const isTable = (name: string) => TABLES[0]!.extensions.some((e) => name.toLowerCase().endsWith(`.${e}`));
export const tableSource = async (f: File): Promise<TableSource> => ({ name: f.name, data: await base64(f) });

export async function chooseTable(): Promise<TableSource | null> {
  if (desktop) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ multiple: false, filters: TABLES });
    return path ? { path } : null;
  }
  const [file] = await pick(accept(TABLES));
  return file ? tableSource(file) : null;
}

const CUTS = [{ name: "SheetCam, Fusion, QtPlasmaC", extensions: ["tools", "json", "cfg", "txt"] }];
/** Başka programın kesim tablosu. */
export async function chooseCuts(): Promise<TableSource | null> {
  if (desktop) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ multiple: false, filters: CUTS });
    return path ? { path } : null;
  }
  const [file] = await pick(accept(CUTS));
  return file ? tableSource(file) : null;
}

/** Klasör seçtirir; ağdaki klasör de seçilebilir. */
export async function chooseFolder(): Promise<string | null> {
  if (web) return null;
  if (!desktop) return window.prompt("C:\\, \\\\nas\\");
  const { open } = await import("@tauri-apps/plugin-dialog");
  return open({ directory: true });
}

/** Seçilen küçük metin dosyasının içeriği. */
export async function chooseText(extension: string): Promise<string | null> {
  const [file] = await pick(`.${extension}`);
  return file ? file.text() : null;
}

export async function chooseProject(): Promise<string | null> {
  if (page) {
    const [file] = await pick(".snest");
    return file ? (await page).put(file) : null;
  }
  if (!desktop) return window.prompt("snest");
  const { open } = await import("@tauri-apps/plugin-dialog");
  return open({ multiple: false, filters: PROJECT });
}

export async function chooseTarget(name: string, extension: string): Promise<string | null> {
  if (web) return `/proje/${name.replace(/[<>:"/\\|?*]/g, "-")}.${extension}`;
  if (!desktop) return window.prompt(extension, `${name}.${extension}`);
  const { save } = await import("@tauri-apps/plugin-dialog");
  return save({ defaultPath: `${name}.${extension}`, filters: extension === "snest" ? PROJECT : [{ name: extension.toUpperCase(), extensions: [extension] }] });
}

/** Demoda sayfaya bırakılan proje dosyası çekirdeğin belleğine konur. */
export const putProject = async (f: File) => (page ? (await page).put(f) : null);
/** Demoda "Kaydet", dosyayı indirmektir. */
export async function deliver(path: string) {
  const bytes = page && (await (await page).take(path));
  if (bytes) download(path.split("/").pop()!, new Blob([bytes as BlobPart]));
}

export function blob(data: string, type: string): Blob {
  return new Blob([Uint8Array.from(atob(data), (c) => c.charCodeAt(0))], { type });
}

export function download(name: string, b: Blob) {
  const url = URL.createObjectURL(b);
  Object.assign(document.createElement("a"), { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}
