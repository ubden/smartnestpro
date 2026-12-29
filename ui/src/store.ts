import { useSyncExternalStore } from "react";
import { addFiles, call, chooseDrawings, chooseProject, chooseTarget, deliver, desktop, failure, fromStore, isTable, putProject, startupFile, tableSource, web } from "./api";
import { openTable } from "./dialogs/Table";
import { watchErp } from "./erp";
import { watchFloor } from "./floor";
import { setLocale, t } from "./i18n";
import { getLinks, loadLinks } from "./links";
import { check, type Update } from "./update";
import type { Boot, Company, Failure, FileSettings, Finish, Nest, Plate, Rule, Search, Sector, Settings, Shape, Tag, View } from "./types";

type Added = { added: number[]; errors: { name: string; message: string }[]; view: View };
export type Dialog = null | "palette" | "export" | "settings" | "recover" | "shapes" | "table" | "drawing" | "labels" | "scenarios" | "versions" | "release" | "stock" | "library" | "order" | "samples" | "cost" | "quote" | "quote-pdf" | "nc" | "send" | "partner" | "machines" | { send: number[] } | { settings: SettingsPage; back?: boolean } | { cut: number } | { remnants: number[] } | { ask: string; text: string; actions: { label: string; main?: boolean; run: () => void }[] };

export type SettingsPage = "general" | "company" | "project" | "materials" | "machine" | "cam" | "cost" | "about";
/** Testere veya çubuk kesimi: kademe, x1, y1, x2, y2. */
export type Slice = [number, number, number, number, number];

export interface State {
  boot: Boot | null;
  sectors: Sector[];
  /** Plaka kimliği → kesimler, sırasıyla. */
  cuts: Record<string, Slice[]>;
  view: View | null;
  search: Search | null;
  /** Ölçü onayı bekleyen dosyalar; boşsa inceleme ekranı kapalı. */
  review: number[];
  /** İnceleme ekranında ayrıntısı açık dosya. */
  inspect: number | null;
  selection: number[];
  /** Yerleşimde seçili kopyalar: (parça, kopya). */
  picked: [number, number][];
  /** Yerleşimde fare ne yapar? */
  tool: "move" | "box" | "measure";
  page: "job" | "orders" | "stock" | "library" | "machines" | "floor" | "erp";
  tab: "parts" | "layout";
  /** Yerleşimde takım yolu ve benzetim görünür. */
  route: boolean;
  sheet: number | null;
  dialog: Dialog;
  busy: string | null;
  notice: (Failure & { good?: boolean }) | null;
  dropping: boolean;
  /** Sürüm denetiminin son durumu; hiç bakılmadıysa `null`. */
  update: Update | null;
  /** Microsoft Store sürümü: güncelleme sorusu ve denetimi görünmez. */
  byStore: boolean;
  /** Geometri önbelleği dolunca artar. */
  shapes: number;
}

let state: State = {
  boot: null, sectors: [], cuts: {}, view: null, search: null, review: [], inspect: null, selection: [], picked: [], tool: "move", page: "job", tab: "parts", route: false, sheet: null, dialog: null, busy: null, notice: null, dropping: false, update: null, byStore: false, shapes: 0,
};
const listeners = new Set<() => void>();
export const get = () => state;
export function set(p: Partial<State>) {
  state = { ...state, ...p };
  listeners.forEach((f) => f());
}
const subscribe = (f: () => void) => (listeners.add(f), () => void listeners.delete(f));
export const useApp = () => useSyncExternalStore(subscribe, get);

export const shapes = new Map<string, Shape>();
const wanted = new Set<string>();

async function loadShapes(v: View) {
  const keys = [...new Set([...v.parts.flatMap((p) => [p.shape, p.cut]), ...(v.result?.parts.map((p) => p.shape) ?? []), ...v.released.flatMap((r) => r.parts.map((p) => p.shape))])].filter((k) => !shapes.has(k) && !wanted.has(k));
  if (!keys.length) return;
  keys.forEach((k) => wanted.add(k));
  try {
    const got = await call<Record<string, Shape>>("shapes", { keys });
    Object.entries(got).forEach(([k, s]) => shapes.set(k, s));
    set({ shapes: state.shapes + 1 });
  } finally {
    keys.forEach((k) => wanted.delete(k));
  }
}

/** Testerenin kesim planı yerleşimle birlikte yenilenir. */
let cutsFor = -1;
async function loadCuts(v: View) {
  const sawn = [v.result?.nest, ...v.released.map((r) => r.nest)].some((n) => n?.method === "saw" || n?.method === "bar");
  if (!sawn) return Object.keys(state.cuts).length ? set({ cuts: {} }) : undefined;
  cutsFor = v.version;
  const cuts = await call<State["cuts"]>("cuts.get").catch(() => ({}));
  if (cutsFor === v.version) set({ cuts });
}

let noticeTimer = 0;
export function notify(n: State["notice"]) {
  clearTimeout(noticeTimer);
  set({ notice: n });
  if (n?.good) noticeTimer = window.setTimeout(() => set({ notice: null }), 5000);
}

export function show(view: View) {
  if (state.view && view.version < state.view.version) return;
  const ids = new Set(view.parts.map((p) => p.id));
  const files = new Set(view.files.map((f) => f.id));
  const on = new Set(view.result?.layout.placements.map((q) => `${q.part_id}:${q.copy_index}`));
  const laid = !!view.result || view.released.length > 0;
  const sheets = (view.result?.layout.sheets.length ?? 0) + view.released.length;
  set({
    view,
    selection: state.selection.filter((i) => ids.has(i)),
    picked: state.picked.filter((k) => on.has(k.join(":"))),
    review: state.review.filter((i) => files.has(i)),
    inspect: state.inspect !== null && files.has(state.inspect) ? state.inspect : null,
    tab: laid ? state.tab : "parts",
    sheet: state.sheet !== null && state.sheet < sheets ? state.sheet : null,
  });
  void loadShapes(view);
  void loadCuts(view);
}

/** Komutu çalıştırır, görünümü yeniler; hata bildirim olarak gösterilir. */
export async function act(name: string, args: Record<string, unknown> = {}): Promise<boolean> {
  try {
    show(await call<View>(name, args));
    return true;
  } catch (e) {
    notify(failure(e));
    return false;
  }
}

export function added(r: Added | null) {
  if (!r) return;
  show(r.view);
  if (r.added.length) set({ review: [...new Set([...state.review, ...r.added])], inspect: r.added.length === 1 && !state.review.length ? r.added[0]! : null, tab: "parts" });
  if (r.errors.length) notify({ message: t("unread"), detail: r.errors.map((e) => `${e.name}: ${e.message}`).join("\n") });
}

async function busy(text: string, f: () => Promise<void>) {
  set({ busy: text });
  try {
    await f();
  } catch (e) {
    notify(failure(e));
  } finally {
    set({ busy: null });
  }
}

/** Kaydedilmemiş değişiklik varsa önce sorar. */
function guarded(run: () => void) {
  if (!state.view?.dirty || !state.view.files.length) return run();
  const close = () => set({ dialog: null });
  set({
    dialog: {
      ask: t("unsavedTitle"), text: t("unsavedText"),
      actions: [
        { label: t("save"), main: true, run: () => void actions.save().then((ok) => ok && (close(), run())) },
        { label: t("dontSave"), run: () => (close(), run()) },
        { label: t("cancel"), run: close },
      ],
    },
  });
}

let queue: Promise<boolean> = Promise.resolve(true);
/** Düzenlemeler sırayla ve en güncel projenin üstüne kaydedilir; art arda değişen iki alan birbirini ezmez. */
const inTurn = (name: string, args: (v: View) => Record<string, unknown>): Promise<boolean> => (queue = queue.then(() => !!state.view && act(name, args(state.view))));
const cleared: Partial<State> = { review: [], inspect: null, selection: [], picked: [], tab: "parts", sheet: null, search: null, page: "job" };

/** Sektörün ilk örneği; demoda hep çok şekilli iş. */
export const firstSample = (sector: string) => (web ? undefined : state.sectors.find((s) => s.id === sector)?.samples[0]) ?? "mixed";

export const actions = {
  choose: () => busy(t("reading"), async () => added(await chooseDrawings<Added>())),
  dropFiles: (files: File[]) => files.length && busy(t("reading"), async () => {
    const project = web && files.length === 1 && files[0]!.name.toLowerCase().endsWith(".snest") ? await putProject(files[0]!) : null;
    if (project) return actions.openPath(project);
    const list = files.find((f) => isTable(f.name)), drawings = files.filter((f) => !isTable(f.name));
    if (drawings.length) added(await addFiles<Added>(drawings));
    openTable(list ? await tableSource(list) : null);
  }),
  dropPaths: (paths: string[]) => {
    const project = paths.length === 1 && paths[0]!.toLowerCase().endsWith(".snest");
    if (project) return actions.openPath(paths[0]!);
    const list = paths.find(isTable), drawings = paths.filter((p) => !isTable(p));
    void busy(t("reading"), async () => {
      if (drawings.length) added(await call<Added>("files.add", { paths: drawings }));
      openTable(list ? { path: list } : null);
    });
  },
  /** Hazır örnek işi açar; açık projenin yerine geçer. */
  sample: (id: string, nest = false) => guarded(() => void act("sample.open", { sample: id }).then((ok) => {
    if (!ok) return;
    set({ ...cleared, dialog: null });
    if (nest) void actions.nest();
  })),
  confirm: async (nest: boolean) => {
    const ids = state.review;
    if (!(await act("file.confirm", { ids }))) return;
    set({ review: [], inspect: null });
    if (nest) await actions.nest();
  },
  fileSettings: (id: number, settings: FileSettings) => busy(t("reading"), async () => show(await call<View>("file.set", { id, settings }))),
  removeFiles: (ids: number[]) => act("file.remove", { ids }),
  part: (ids: number[], patch: { quantity?: number; name?: string; rule?: Rule | null; priority?: number; filler?: boolean; most?: boolean; tag?: Partial<Tag>; finish?: Partial<Finish> }) => act("part.set", { ids, ...patch }),
  /** Seçili her parçanın kendi işlemini değiştirir; değişmeyen değerleri birbirine benzetmez. */
  finish: (ids: number[], change: (f: Finish) => Partial<Finish>) => inTurn("part.set", (v) => ({ ids, finish: ids.map((id) => change(v.parts.find((p) => p.id === id)!.finish)) })),
  // Yerleşimde seçili kopya varsa yalnız o kopya plakadan kalkar, parça projede kalır.
  removeParts: () => state.picked.length ? act("layout.remove", { items: state.picked }) : state.selection.length && act("part.remove", { ids: state.selection }),
  pin: () => {
    const has = new Set(state.view?.result?.pinned.map((k) => k.join(":")));
    return state.picked.length && act("layout.pin", { items: state.picked, on: !state.picked.every((k) => has.has(k.join(":"))) });
  },
  move: async (by: [number, number], turn = 0, sheet?: string, snap = 0, items = state.picked) => !!items.length && act("layout.move", { items, by, turn, sheet, snap }),
  plates: (to: Plate[] | ((now: Plate[]) => Plate[])) => inTurn("plates.set", (v) => ({ plates: typeof to === "function" ? to(v.plates) : to })),
  nestSettings: (n: Partial<Nest>) => inTurn("nest.set", (v) => ({ nest: { ...v.nest, ...n } })),
  undo: () => act("undo"),
  redo: () => act("redo"),
  nest: async (keep: "pinned" | "all" = "pinned") => {
    // Ölçüsü onaylanmamış dosya sessizce yerleştirilmez.
    const ids = state.view!.files.filter((f) => !f.confirmed).map((f) => f.id);
    if (ids.length) return set({ review: ids, inspect: null });
    if (!(await act("nest.start", { keep }))) return;
    set({ tab: "layout", page: "job" });
    void poll();
  },
  stop: () => act("nest.stop"),
  save: async (as = false): Promise<boolean> => {
    const v = state.view!;
    const path = v.path && !as ? v.path : await chooseTarget(v.name || t("untitled"), "snest");
    if (!path) return false;
    const ok = await act("project.save", { path });
    if (ok) {
      await deliver(path);
      notify({ message: t("saved"), good: true });
    }
    return ok;
  },
  create: () => guarded(() => void act("project.new").then(() => set(cleared))),
  open: () => guarded(() => void chooseProject().then((p) => p && actions.openPath(p, true))),
  openPath: (path: string, sure = false) => {
    const go = () => void act("project.open", { path }).then((ok) => ok && set({ ...cleared, tab: state.view?.result || state.view?.released.length ? "layout" : "parts" }));
    if (sure) go();
    else guarded(go);
  },
  recover: async () => {
    if (await act("project.recover")) {
      set({ dialog: null, tab: state.view?.result || state.view?.released.length ? "layout" : "parts" });
      openPending();
    }
  },
  discard: async () => {
    await act("project.discard");
    set({ dialog: null });
    openPending();
  },
  settings: async (s: Settings) => {
    setLocale(s);
    applyTheme(s.theme);
    set({ boot: { ...state.boot!, settings: s } });
    await act("settings.set", { settings: s });
  },
  company: async (company: Company) => {
    set({ boot: { ...state.boot!, company } });
    await act("company.set", { company });
  },
  compare: async (ids: number[], seconds: number) => {
    if (await act("scenario.run", { ids, seconds })) void poll();
  },
  pick: (keys: [number, number][], more: boolean) => {
    const known = new Set(state.picked.map((k) => k.join(":")));
    const all = keys.length > 0 && keys.every((k) => known.has(k.join(":")));
    const drop = new Set(keys.map((k) => k.join(":")));
    const picked = !more ? keys : all ? state.picked.filter((k) => !drop.has(k.join(":"))) : [...state.picked, ...keys.filter((k) => !known.has(k.join(":")))];
    set({ picked, selection: [...new Set(picked.map((k) => k[0]))] });
  },
  select: (id: number, more: boolean) =>
    set({ picked: [], selection: more ? (state.selection.includes(id) ? state.selection.filter((x) => x !== id) : [...state.selection, id]) : [id] }),
  close: (go: () => void) => guarded(() => {
    const n = getLinks().waiting;
    if (!n) return go();
    const stay = () => set({ dialog: null });
    set({ dialog: { ask: t("waitingTitle"), text: t("waitingText", n), actions: [{ label: t("closeAnyway"), run: () => (stay(), go()) }, { label: t("cancel"), main: true, run: stay }] } });
  }),
};

/** Çift tıklanarak açılan proje; kurtarma sorusu varsa önce o yanıtlanır. */
let pending: string | null = null;
function openPending() {
  const path = pending;
  pending = null;
  if (path) actions.openPath(path);
}

let polling = false;
async function poll() {
  if (polling) return;
  polling = true;
  try {
    for (;;) {
      const r = await call<{ search: Search; view: View | null }>("nest.poll", { since: state.view?.version ?? 0 });
      if (r.view) show(r.view);
      set({ search: r.search });
      if (!r.search.running) {
        if (r.search.failed) notify({ message: r.search.failed });
        return;
      }
      await new Promise((f) => setTimeout(f, 120));
    }
  } catch (e) {
    notify(failure(e));
  } finally {
    polling = false;
  }
}

export function applyTheme(theme: Settings["theme"]) {
  document.documentElement.dataset.theme = theme === "system" ? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light") : theme;
}

/** Demonun ilk ayarları: karşılama adımları sorulmaz, dil ve para birimi tarayıcıdan gelir. */
async function demoSettings(old: Settings): Promise<Settings> {
  const [language = "", region = ""] = navigator.language.split("-");
  const own = {
    language: ["tr", "de"].includes(language) ? language : "en",
    currency: language === "tr" ? "TRY" : region === "US" ? "USD" : region === "GB" ? "GBP" : "EUR",
  };
  const settings = { ...(await call<Settings>("sector.apply", { settings: { ...old, ...own }, sector: "metal", machine: "laser" })), ready: true };
  await call("settings.set", { settings });
  return settings;
}

/** Demo her açılışta çok şekilli işi yerleştirir. Ziyaretçinin kendi çizimi olan yarım iş ise geri gelir. */
async function openDemo(recovery: boolean) {
  if (recovery) {
    await actions.recover();
    const { name, files, parts } = state.view!;
    // Hazır örneklerin adı böyle başlar ve her parçasının kodu vardır; yüklenen çizimin kodu yoktur.
    const sample = /^(Örnek|Sample|Beispiel): /.test(name) && parts.every((p) => p.tag.code);
    if (files.length && !sample) return;
  }
  if (await act("sample.open", { sample: "mixed" })) await actions.nest();
}

export async function start() {
  const boot = await call<Boot>("boot");
  if (web && !boot.settings.ready) boot.settings = await demoSettings(boot.settings);
  setLocale(boot.settings);
  applyTheme(boot.settings.theme);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => state.boot && applyTheme(state.boot.settings.theme));
  const own = { byStore: await fromStore(), sectors: await call<Sector[]>("sector.list") };
  show(await call<View>("project.get"));
  // Ekran, demonun işi hazır olunca açılır; önceki ziyaretin örneği bir an bile görünmez.
  if (web) await openDemo(boot.recovery);
  set({ boot, ...own, dialog: boot.recovery && !web ? "recover" : null });
  if (state.view?.result || state.view?.released.length) set({ tab: "layout" });
  if (state.view?.running) void poll();
  void loadLinks();
  watchFloor();
  watchErp();
  if (!desktop) return;
  if (boot.settings.updates && !state.byStore) setTimeout(() => void check(true), 4000);
  const [{ getCurrentWebview }, { getCurrentWindow }] = await Promise.all([import("@tauri-apps/api/webview"), import("@tauri-apps/api/window")]);
  void getCurrentWebview().onDragDropEvent(({ payload: p }) => {
    if (p.type === "drop") actions.dropPaths(p.paths);
    set({ dropping: p.type === "enter" || p.type === "over" });
  });
  const win = getCurrentWindow();
  pending = await startupFile();
  if (!boot.recovery) openPending();
  void win.onCloseRequested((e) => {
    e.preventDefault();
    actions.close(() => void call("close").finally(() => win.destroy()));
  });
  // İkinci kez açılan .snest dosyası bu pencereye gelir.
  void win.listen<string>("open-file", (e) => actions.openPath(e.payload));
}
