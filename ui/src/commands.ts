import { type Text, t } from "./i18n";
import { chooseTable, web } from "./api";
import { openTable } from "./dialogs/Table";
import { hasPath } from "./cam";
import { go } from "./shop";
import { actions, get, set } from "./store";

export interface Command { id: Text; keys?: string; run: () => void; on?: () => boolean }

const job = () => get().page === "job";
const loaded = () => job() && !!get().view?.parts.length;
const laid = () => job() && (!!get().view?.result || !!get().view?.released.length);
const picked = () => job() && get().tab === "layout" && get().picked.length > 0 && !get().view?.running;
const turn = (deg: number) => () => void actions.move([0, 0], deg);
const emit = (name: string, detail?: number) => () => void window.dispatchEvent(new CustomEvent(name, { detail }));

/** Yerleşimde bütün kopyaları, parça görünümünde bütün parçaları seçer. */
function selectAll() {
  const { view: v, tab } = get();
  if (tab === "layout" && v?.result) actions.pick(v.result.layout.placements.map((q) => [+q.part_id, q.copy_index]), false);
  else set({ selection: v!.parts.map((p) => p.id), picked: [] });
}

/** Paletin, düğmelerin ve kısayolların tek kaynağı. */
export const COMMANDS: Command[] = [
  { id: "addFiles", keys: "Ctrl+I", run: () => void actions.choose() },
  { id: "shapes", keys: "Ctrl+D", run: () => set({ dialog: "shapes" }) },
  { id: "table", keys: "Ctrl+L", run: () => void chooseTable().then(openTable) },
  { id: "nest", keys: "Ctrl+Enter", run: () => void actions.nest(), on: () => loaded() && !get().view!.running && !get().review.length },
  { id: "stop", keys: "Esc", run: () => void actions.stop(), on: () => !!get().view?.running },
  { id: "export", keys: "Ctrl+E", run: () => set({ dialog: "export" }), on: loaded },
  { id: "sendMachine", keys: "Ctrl+Shift+E", run: () => set({ dialog: "send" }), on: () => !web && laid() && !get().view!.running },
  { id: "sendPartner", run: () => set({ dialog: "partner" }), on: () => laid() && !get().view!.running },
  { id: "camPath", keys: "K", run: toggleRoute, on: () => laid() && hasPath() && !get().view!.running },
  { id: "outNc", keys: "Ctrl+G", run: () => set({ dialog: "nc" }), on: () => laid() && hasPath() },
  { id: "technicalDrawing", keys: "T", run: () => set({ dialog: "drawing" }), on: loaded },
  { id: "labels", run: () => set({ dialog: "labels" }), on: loaded },
  { id: "makeOrder", run: () => set({ dialog: "order" }), on: loaded },
  { id: "fromStock", run: () => set({ dialog: "stock" }), on: loaded },
  { id: "fromLibrary", run: () => set({ dialog: "library" }), on: job },
  { id: "release", keys: "Ctrl+R", run: () => set({ dialog: "release" }), on: () => laid() && !!get().view?.result && !get().view!.stale && !get().view!.running },
  { id: "compare", keys: "Ctrl+M", run: () => set({ dialog: "scenarios" }), on: loaded },
  { id: "addMissing", keys: "Ctrl+Shift+Enter", run: () => void actions.nest("all"), on: () => loaded() && !!get().view?.result && !get().view!.running && !get().review.length },
  { id: "versions", run: () => set({ dialog: "versions" }), on: loaded },
  { id: "pageJob", keys: "Alt+1", run: () => go("job") },
  { id: "pageOrders", keys: "Alt+2", run: () => go("orders") },
  { id: "pageStock", keys: "Alt+3", run: () => go("stock") },
  { id: "pageLibrary", keys: "Alt+4", run: () => go("library") },
  { id: "pageMachines", keys: "Alt+5", run: () => go("machines"), on: () => !web },
  { id: "pageFloor", keys: "Alt+6", run: () => go("floor"), on: () => !web },
  { id: "pageErp", keys: "Alt+7", run: () => go("erp"), on: () => !web },
  { id: "save", keys: "Ctrl+S", run: () => void actions.save(), on: () => !!get().view?.files.length },
  { id: "saveAs", keys: "Ctrl+Shift+S", run: () => void actions.save(true), on: () => !!get().view?.files.length },
  { id: "open", keys: "Ctrl+O", run: actions.open },
  { id: "newProject", keys: "Ctrl+N", run: actions.create },
  { id: "undo", keys: "Ctrl+Z", run: () => void actions.undo(), on: () => !!get().view?.undo },
  { id: "redo", keys: "Ctrl+Y", run: () => void actions.redo(), on: () => !!get().view?.redo },
  { id: "selectAll", keys: "Ctrl+A", run: selectAll, on: loaded },
  { id: "deletePart", keys: "Delete", run: () => void actions.removeParts(), on: () => job() && get().selection.length > 0 },
  { id: "showParts", keys: "1", run: () => set({ tab: "parts" }), on: loaded },
  { id: "showLayout", keys: "2", run: () => set({ tab: "layout" }), on: laid },
  { id: "pin", keys: "P", run: () => void actions.pin(), on: picked },
  { id: "turn90", keys: "R", run: turn(90), on: picked },
  { id: "turnBack", keys: "E", run: turn(-90), on: picked },
  { id: "toolMove", keys: "V", run: () => set({ tool: "move" }), on: loaded },
  { id: "toolBox", keys: "B", run: () => set({ tool: "box" }), on: loaded },
  { id: "toolMeasure", keys: "M", run: () => set({ tool: "measure" }), on: loaded },
  { id: "prevSheet", keys: "PageUp", run: () => step(-1), on: laid },
  { id: "nextSheet", keys: "PageDown", run: () => step(1), on: laid },
  { id: "closePath", keys: "Esc", run: () => set({ route: false }), on: () => job() && get().route && !get().selection.length && get().tool === "move" },
  { id: "clearPick", keys: "Esc", run: () => set({ selection: [], picked: [], tool: "move" }), on: () => job() && (get().selection.length > 0 || get().tool !== "move") },
  { id: "fit", keys: "F", run: emit("snp-fit") },
  { id: "zoomIn", keys: "+", run: emit("snp-zoom", 1.4) },
  { id: "zoomOut", keys: "-", run: emit("snp-zoom", 1 / 1.4) },
  { id: "compareMachines", run: () => set({ dialog: "machines" }), on: () => !web && laid() && !get().view!.running },
  { id: "costTitle", keys: "Ctrl+Q", run: () => set({ dialog: "cost" }), on: laid },
  { id: "samples", run: () => set({ dialog: "samples" }) },
  { id: "settings", keys: "Ctrl+,", run: () => set({ dialog: "settings" }) },
  { id: "se_about", run: () => set({ dialog: { settings: "about" } }) },
];

/** Plakalar arasında dolaşır; başta ve sonda bütün plakalar gösterilir. */
function step(by: number) {
  const { view: v, sheet } = get();
  const n = (v?.result?.layout.sheets.length ?? 0) + (v?.released.length ?? 0);
  const next = (sheet ?? (by > 0 ? -1 : n)) + by;
  set({ tab: "layout", sheet: next < 0 || next >= n ? null : next });
}

/** Yol tek plakada gösterilir; seçili plaka yoksa ilki açılır. */
function toggleRoute() {
  const { route, tab, sheet } = get(), on = !(route && tab === "layout");
  set({ route: on, ...(on && { tab: "layout" as const, sheet: sheet ?? 0, tool: "move" as const }) });
}

const mac = /Mac/.test(navigator.platform);
export const shortcut = (keys: string) => (mac ? keys.replace("Ctrl", "⌘").replace("Shift", "⇧").replaceAll("+", keys === "+" ? "+" : "") : keys);
export const command = (id: Text) => COMMANDS.find((c) => c.id === id)!;
export const tip = (id: Text) => `${t(id)}${command(id).keys ? `  ${shortcut(command(id).keys!)}` : ""}`;

export function onKey(e: KeyboardEvent) {
  const field = (e.target as HTMLElement).closest?.("input, textarea, select, [contenteditable]");
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl && e.key.toLowerCase() === "k") {
    e.preventDefault();
    return set({ dialog: get().dialog === "palette" ? null : "palette" });
  }
  if (get().dialog || !get().boot?.settings.ready) return;
  // Yazı alanında tek tuşlu kısayol ve metin düzenleme tuşları alana aittir.
  // Seçim düğmeleri yazı almaz: sekmeye tıkladıktan sonra da Alt+sayı sayfa değiştirir.
  const typing = field && !(e.altKey && field.matches("select, [type=radio], [type=checkbox]"));
  if (typing && (!ctrl || ["a", "z", "y"].includes(e.key.toLowerCase()))) return;
  const pressed = [ctrl && "Ctrl", e.altKey && /^Digit/.test(e.code) && "Alt", e.shiftKey && ctrl && "Shift", e.key === "Escape" ? "Esc" : e.key === "Backspace" ? "Delete" : e.altKey && e.code.startsWith("Digit") ? e.code.slice(5) : e.key].filter(Boolean).join("+").toLowerCase();
  // Aynı tuşu paylaşan komutlardan o an çalışabilen ilki seçilir (Esc: önce durdur, sonra seçimi bırak).
  const c = COMMANDS.find((x) => (x.keys?.toLowerCase() === pressed || (pressed === "ctrl+shift+z" && x.id === "redo")) && x.on?.() !== false);
  if (!c) return;
  e.preventDefault();
  c.run();
}
