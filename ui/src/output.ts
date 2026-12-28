import { call, chooseTarget, desktop, download, failure } from "./api";
import { fileBlob, type OutFile } from "./dialogs/Export";
import { t, type Text } from "./i18n";
import { notify } from "./store";

const date = () => new Date().toLocaleDateString("sv-SE");

/** `list.…` çıktısını kaydeder: masaüstünde sorulan yola, tarayıcıda indirmeye. */
async function save(command: string, name: string, ext: string, args: Record<string, unknown>) {
  try {
    if (desktop) {
      const path = await chooseTarget(name, ext);
      if (!path) return;
      const { written } = await call<{ written: string[] }>(command, { ...args, date: date(), path });
      notify({ message: t("exported", written[0] ?? path), good: true });
    } else {
      const { files } = await call<{ files: OutFile[] }>(command, { ...args, date: date(), final: true });
      files.forEach((f) => download(`${name}${f.suffix}.${f.ext}`, fileBlob(f)));
      notify({ message: t("exported", `${name}.${ext}`), good: true });
    }
  } catch (e) {
    notify(failure(e));
  }
}

const NAMES = { stock: "pageStock", orders: "pageOrders", summary: "materialSummary", waste: "wasteTitle", runs: "runsTitle" } as const satisfies Record<string, Text>;
export const saveTable = (what: keyof typeof NAMES, format: "xlsx" | "csv" | "pdf") => save("list.table", t(NAMES[what]), format, { what, format });

export type RemnantFormat = "labels" | "zpl" | "pdf";
export const saveRemnants = (ids: number[], format: RemnantFormat) => save("list.remnants", t("remnants"), format === "zpl" ? "zpl" : "pdf", { ids, format });

export async function printRemnants(ids: number[]) {
  try {
    await call("list.remnants", { ids, format: "labels", date: date(), open: true });
    notify({ message: t("printing"), good: true });
  } catch (e) {
    notify(failure(e));
  }
}
