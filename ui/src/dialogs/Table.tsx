import { useEffect, useState } from "react";
import { call, failure, type TableSource } from "../api";
import { type Text, t } from "../i18n";
import { added, notify, set } from "../store";
import type { View } from "../types";
import { Modal, Row } from "../ui";

const FIELDS = ["name", "code", "quantity", "width", "height", "material", "thickness", "file", "grain", "customer", "order", "due", "note"] as const;
type Field = (typeof FIELDS)[number];
interface Data { name: string; sheets: string[]; sheet: number; header: number | null; known: boolean; map: (Field | null)[]; rows: string[][]; total: number; cut: boolean }
interface Summary {
  rows: number; update: number; load: number; create: number; pieces: number; missing: { line: number; name: string }[]; bad: { line: number; field: Field }[]; groups: [string, number][];
}
type Applied = Summary & { added: number[]; errors: { name: string; message: string }[]; view: View };

const title = (f: Field): Text => (f === "width" || f === "height" || f === "name" || f === "quantity" || f === "material" ? f : `tb_${f}`);

let source: TableSource | null = null;
/** Eşleme penceresini açar; vazgeçilen dosya seçimi bir şey yapmaz. */
export function openTable(from: TableSource | null) {
  if (!from) return;
  source = from;
  set({ dialog: "table" });
}

export function TableDialog() {
  const [from] = useState(() => source);
  const [data, setData] = useState<Data | null>(null);
  const [map, setMap] = useState<(Field | null)[]>([]);
  const [group, setGroup] = useState<string | null>(null);
  const [sum, setSum] = useState<Summary | null>(null);
  const [working, setWorking] = useState(false);
  const close = () => {
    source = null;
    set({ dialog: null });
  };
  const load = (more: { sheet?: number; header?: number | null } = {}) =>
    call<Data>("intake.table.read", { ...from, ...more }).then((d) => {
      setData(d);
      setMap(d.map);
      setGroup(null);
    }, (e) => {
      notify(failure(e));
      if (!data) close();
    });
  useEffect(() => void load(), []);
  const choice = { ...from, sheet: data?.sheet, header: data?.header ?? null, map, group };
  const key = JSON.stringify([data?.sheet, data?.header, map, group]);
  useEffect(() => {
    if (!data) return;
    let live = true;
    call<Summary>("intake.table.apply", { ...choice, dry: true }).then((s) => live && setSum(s), (e) => live && notify(failure(e)));
    return () => void (live = false);
  }, [key]);
  if (!data) return null;
  const columns = Math.max(map.length, 1);
  const choose = (c: number, f: Field | null) => setMap(map.map((x, i) => (i === c ? f : x === f ? null : x)));
  const useful = sum ? sum.update + sum.load + sum.create : 0;
  const apply = async () => {
    setWorking(true);
    try {
      const r = await call<Applied>("intake.table.apply", choice);
      close();
      added(r);
      if (!r.errors.length) notify({ message: t("tbDone", r.update + r.load + r.create), good: true });
    } catch (e) {
      notify(failure(e));
    } finally {
      setWorking(false);
    }
  };
  const start = data.header ?? 0;
  const lines = data.rows.map((r, i) => [i, r] as const).filter(([i, r]) => i >= start && r.some((c) => c.trim())).slice(0, 14);
  return (
    <Modal className="table" close={close} title={t("tbTitle")} side={<small className="of" title={data.name}>{data.name}</small>}>
      <p className="note">{t(data.known ? "tbKnown" : "tbText")}</p>
      <div className="table-tools">
        {data.sheets.length > 1 && (
          <Row label={t("tbSheet")}>
            <select value={data.sheet} onChange={(e) => void load({ sheet: +e.target.value })}>{data.sheets.map((s, i) => <option key={i} value={i}>{s}</option>)}</select>
          </Row>
        )}
        <Row label={t("tbHeader")}>
          <select value={data.header ?? ""} onChange={(e) => void load({ sheet: data.sheet, header: e.target.value === "" ? null : +e.target.value })}>
            <option value="">{t("tbNoHeader")}</option>
            {data.rows.slice(0, 30).map((r, i) => r.some((c) => c.trim()) && <option key={i} value={i}>{i + 1}: {r.filter((c) => c.trim()).slice(0, 3).join(", ").slice(0, 40)}</option>)}
          </select>
        </Row>
        {!!sum && sum.groups.length > 1 && (
          <Row label={t("material")}>
            <select value={group ?? ""} onChange={(e) => setGroup(e.target.value || null)}>
              <option value="">{t("all")}</option>
              {sum.groups.map(([g, n]) => <option key={g} value={g}>{g} ({n})</option>)}
            </select>
          </Row>
        )}
      </div>
      {!!sum && sum.groups.length > 1 && !group && <p className="problem">{t("tbMixed")}</p>}
      <div className="sheet-view scroll">
        <table>
          <thead>
            <tr>
              <th />
              {Array.from({ length: columns }, (_, c) => (
                <th key={c} className={map[c] ? "on" : ""}>
                  <select value={map[c] ?? ""} aria-label={t("tbColumn", c + 1)} onChange={(e) => choose(c, (e.target.value || null) as Field | null)}>
                    <option value="">{t("tbSkip")}</option>
                    {FIELDS.map((f) => <option key={f} value={f}>{t(title(f))}</option>)}
                  </select>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {lines.map(([i, r]) => (
              <tr key={i} className={i === data.header ? "head" : ""}>
                <th>{i + 1}</th>
                {Array.from({ length: columns }, (_, c) => <td key={c} className={map[c] ? "" : "off"}>{r[c]}</td>)}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {sum && (
        <div className="summary" aria-live="polite">
          <p><b>{t("tbRows", sum.rows)}</b>{data.cut && <span className="problem">{t("tbCut", data.total)}</span>}</p>
          <ul>
            {!!sum.create && <li>{t("tbCreate", sum.create)}</li>}
            {!!sum.load && <li>{t("tbLoad", sum.load)}</li>}
            {!!sum.update && <li>{t("tbUpdate", sum.update)}</li>}
            {!!sum.missing.length && <li className="bad" title={sum.missing.map((m) => `${m.line}: ${m.name}`).join("\n")}>{t("tbMissing", sum.missing.length)} <small>{names(sum.missing)}</small></li>}
            {!!sum.bad.length && <li className="bad">{t("tbBad", sum.bad.length)} <small>{sum.bad.slice(0, 4).map((b) => t("tbCell", b.line, t(title(b.field)))).join(", ")}{sum.bad.length > 4 && "…"}</small></li>}
          </ul>
        </div>
      )}
      <footer>
        <button onClick={close}>{t("cancel")}</button>
        <button className="main" data-focus disabled={!useful || working} onClick={() => void apply()}>{t("tbApply", sum?.pieces ?? 0)}</button>
      </footer>
    </Modal>
  );
}

const names = (m: Summary["missing"]) => m.slice(0, 4).map((x) => `${x.line}: ${x.name || "?"}`).join(", ") + (m.length > 4 ? "…" : "");
