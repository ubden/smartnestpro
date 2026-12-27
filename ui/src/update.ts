/** Sürüm denetimi: istek yalnız kullanıcı izin verdiyse veya düğmeye bastıysa yapılır. */
import { desktop } from "./api";
import { t, type Text } from "./i18n";
import { actions, get, set } from "./store";

export interface Release { version: string; newer: boolean; notes: string; size: number | null }
export type Update = { state: "busy" } | { state: "none" } | { state: "latest" } | { state: "new"; release: Release; progress?: number } | { state: "failed"; text: string };

const invoke = async <T>(name: string) => (await import("@tauri-apps/api/core")).invoke<T>(name);
const reason = (e: unknown) => {
  const code = e && typeof e === "object" && "code" in e ? String(e.code) : "offline";
  return t((["offline", "unreadable", "damaged", "disk"].includes(code) ? `up_${code}` : "up_offline") as Text);
};

/** `quiet`: açılıştaki denetim; yalnız yeni sürüm varsa görünür. */
export async function check(quiet = false) {
  if (!desktop) return;
  if (!quiet) set({ update: { state: "busy" } });
  try {
    const r = await invoke<Release | null>("update_check");
    if (r?.newer) set({ update: { state: "new", release: r } });
    else if (!quiet) set({ update: { state: r ? "latest" : "none" } });
  } catch (e) {
    if (!quiet) set({ update: { state: "failed", text: reason(e) } });
  }
}

/** Kaydedilmemiş iş önce sorulur; indirme bitince uygulama kapanır, kurulum yeniden açar. */
export function install() {
  actions.close(async () => {
    const now = get().update;
    if (now?.state !== "new" || now.progress !== undefined) return;
    const { listen } = await import("@tauri-apps/api/event");
    const show = (progress: number) => set({ update: { ...now, progress } });
    show(0);
    const stop = await listen<number>("update-progress", (e) => show(e.payload));
    try {
      await invoke("update_install");
    } catch (e) {
      set({ update: { state: "failed", text: reason(e) } });
    } finally {
      stop();
    }
  });
}

/** Dış bağlantı: masaüstünde sistemin tarayıcısında, demoda yeni sekmede. */
export const LINKS = {
  site: "https://www.ubden.com", product: "https://www.ubden.com/services/software-development/products/smartnestpro", mail: "mailto:support@ubden.com",
  code: "https://github.com/ubden/smartnestpro", issue: "https://github.com/ubden/smartnestpro/issues", latest: "https://github.com/ubden/smartnestpro/releases/latest",
};
export function visit(url: string) {
  if (desktop) void import("@tauri-apps/api/core").then(({ invoke }) => invoke("link", { url }));
  else window.open(url, "_blank", "noopener");
}
