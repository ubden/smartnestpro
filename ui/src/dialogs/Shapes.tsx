import { useEffect, useRef, useState } from "react";
import { call, failure } from "../api";
import { area, len, parse, size, type Text, t, unitName } from "../i18n";
import { act, get, notify, set } from "../store";
import { Modal } from "../ui";

type Kind = "rect" | "disc" | "flange" | "l" | "u" | "t" | "triangle" | "slot" | "duct" | "transition";
type Recipe = { kind: Kind } & Record<string, number | string>;
interface Preview { problems: { field: string; low?: number; high?: number }[]; size?: [number, number]; area?: number; rings?: number[][]; folds?: number[][] }

/** Alanlar ve başlangıç ölçüleri (mm); 0 boş gösterilir ve isteğe bağlıdır. */
const FIELDS: Record<Kind, [string, number][]> = {
  rect: [["width", 200], ["height", 100], ["radius", 0], ["hole", 0], ["inset", 0]],
  disc: [["outer", 150], ["inner", 0]],
  flange: [["outer", 200], ["inner", 90], ["count", 8], ["hole", 14], ["circle", 160]],
  l: [["width", 150], ["height", 200], ["web", 50], ["flange", 50]],
  u: [["width", 200], ["height", 150], ["web", 40], ["flange", 40]],
  t: [["width", 200], ["height", 150], ["web", 50], ["flange", 40]],
  triangle: [["width", 150], ["height", 150]],
  slot: [["width", 120], ["height", 40]],
  duct: [["width", 300], ["height", 200], ["length", 500], ["seam", 10]],
  transition: [["width", 300], ["height", 200], ["diameter", 180], ["length", 250]],
};
const KINDS = Object.keys(FIELDS) as Kind[];
const ICON: Record<Kind, string> = {
  rect: "M3 6h18v12H3z", disc: "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18zM12 8a4 4 0 1 1 0 8a4 4 0 0 1 0-8z",
  flange: "M12 2a10 10 0 1 0 0 20a10 10 0 0 0 0-20zM12 9a3 3 0 1 1 0 6a3 3 0 0 1 0-6zM12 4a1.300 1.300 0 1 1 0 2.600a1.300 1.300 0 0 1 0-2.600zM12 17.400a1.300 1.300 0 1 1 0 2.600a1.300 1.300 0 0 1 0-2.600zM5.300 10.700a1.300 1.300 0 1 1 0 2.600a1.300 1.300 0 0 1 0-2.600zM18.700 10.700a1.300 1.300 0 1 1 0 2.600a1.300 1.300 0 0 1 0-2.600z",
  l: "M5 3h6v12h9v6H5z", u: "M3 4h5v11h8V4h5v16H3z", t: "M3 4h18v6h-6v11H9V10H3z", triangle: "M4 3l17 18H4z", slot: "M8 7h8a5 5 0 0 1 0 10H8A5 5 0 0 1 8 7z",
  duct: "M2 6h20v12H2zM7 6v12M12 6v12M17 6v12", transition: "M2 19L6 6q6-3 12 0l4 13q-10-5-20 0zM8 16L9 5M16 16L15 5",
};
const label = (k: Kind, f: string): Text => (f === "width" || f === "height" ? (k === "duct" || k === "transition" ? (f === "width" ? "shMouthWidth" : "shMouthHeight") : f) : (`sh_${f}` as Text));

let editing: number | null = null;
/** Projedeki hazır şeklin ölçülerini değiştirmek için pencereyi açar. */
export function editShape(file: number) {
  editing = file;
  set({ dialog: "shapes" });
}

type Texts = Record<string, string>;
const texts = (k: Kind, from?: Recipe): Texts =>
  Object.fromEntries(FIELDS[k].map(([f, v]) => {
    const n = from ? Number(from[f] ?? 0) : v;
    return [f, n === 0 ? "" : f === "count" ? String(n) : len(n, 4)];
  }));

/** Yazılanlardan tarif; okunamayan alan adları `bad` içinde. */
function read(kind: Kind, form: Texts): { recipe: Recipe; bad: string[] } {
  const recipe: Recipe = { kind }, bad: string[] = [];
  for (const [f] of FIELDS[kind]) {
    const s = form[f] ?? "";
    const v = s.trim() ? parse(s, f !== "count") : 0;
    if (v === null || (f === "count" && !Number.isInteger(v))) bad.push(f);
    recipe[f] = v ?? 0;
  }
  // Kenar mesafesi yazılmadıysa delik çapının bir buçuk katı alınır.
  if (kind === "rect" && !form.inset?.trim()) recipe.inset = Number(recipe.hole) * 1.5;
  return { recipe, bad };
}

export function ShapesDialog() {
  const [file] = useState(() => editing);
  const [kind, setKind] = useState<Kind>("rect");
  const [forms, setForms] = useState<Record<string, Texts>>(() => Object.fromEntries(KINDS.map((k) => [k, texts(k)])));
  const [name, setName] = useState("");
  const [count, setCount] = useState("1");
  const [shown, setShown] = useState<Preview | null>(null);
  const [ready, setReady] = useState(file === null);
  const form = forms[kind]!;
  const { recipe, bad } = read(kind, form);
  const key = JSON.stringify(recipe);
  const turn = useRef(0);
  const close = () => {
    editing = null;
    set({ dialog: null });
  };
  useEffect(() => {
    if (file === null) return;
    call<Recipe>("intake.shape.get", { id: file }).then((r) => {
      setForms((all) => ({ ...all, [r.kind]: texts(r.kind, r) }));
      setKind(r.kind);
      setReady(true);
    }, (e) => (notify(failure(e)), close()));
  }, []);
  useEffect(() => {
    if (!ready || bad.length) return;
    const own = ++turn.current;
    call<Preview>("intake.shape.preview", { recipe }).then((p) => {
      // Ölçü hatalıyken son geçerli çizim soluk kalır.
      if (own === turn.current) setShown((old) => (p.problems.length ? { ...old, problems: p.problems } : p));
    }, (e) => notify(failure(e)));
  }, [key, ready, bad.length]);
  const problems = shown?.problems ?? [];
  const message = (f: string) => {
    if (bad.includes(f)) return t("badNumber");
    const p = problems.find((x) => x.field === f);
    const value = (v: number) => (f === "count" ? String(v) : `${len(v, 2)} ${unitName()}`);
    return p && (p.low !== undefined ? t("shLow", value(p.low)) : t("shHigh", value(p.high ?? 0)));
  };
  const n = Number(count), countBad = !Number.isInteger(n) || n < 1 || n > 10_000;
  // Ad yazılmadıysa ölçüsü ad olur; arayüzün ondalık işaretiyle.
  const usual = shown?.size && !problems.length ? size(shown.size).replace("×", "x") : "";
  const ok = ready && !bad.length && !problems.length && !!shown?.rings && (file !== null || !countBad);
  const submit = async (more: boolean) => {
    if (!ok) return;
    const before = new Set(get().view!.parts.map((p) => p.id));
    if (!(await act(file === null ? "intake.shape.add" : "intake.shape.set", file === null ? { recipe, name: name.trim() || usual, quantity: n } : { id: file, recipe }))) return;
    if (file === null) set({ selection: get().view!.parts.filter((p) => !before.has(p.id)).map((p) => p.id), tab: "parts" });
    if (more) setName("");
    else close();
  };
  return (
    <Modal className="shapes" close={close} label={t("shapes")}>
      <form onSubmit={(e) => (e.preventDefault(), void submit(false))}>
        <div className="shape-form">
          <h2>{t(file === null ? "shapes" : "shapeEdit")}</h2>
          {file === null && (
            <div className="kinds" role="radiogroup" aria-label={t("shapes")}>
              {KINDS.map((k) => (
                <label key={k} className={k === kind ? "on" : ""} title={t(`shape_${k}`)}>
                  <input type="radio" name="kind" checked={k === kind} onChange={() => setKind(k)} />
                  <svg viewBox="0 0 24 24" aria-hidden><path d={ICON[k]} fillRule="evenodd" /></svg>
                  <span>{t(`shape_${k}`)}</span>
                </label>
              ))}
            </div>
          )}
          <div className="measures">
            {FIELDS[kind].filter(([f]) => f !== "inset" || Number(recipe.hole) > 0).map(([f], i) => {
              const error = message(f);
              return (
                <label key={`${kind} ${f}`}>
                  <span>{t(label(kind, f))}</span>
                  <span className={`number${error ? " bad" : ""}`}>
                    <input
                      value={form[f]} inputMode="decimal" data-focus={i === 0 || undefined} aria-invalid={!!error} onFocus={(e) => e.target.select()}
                      placeholder={f === "inset" ? len(Number(recipe.inset), 2) : "0"}
                      onChange={(e) => setForms({ ...forms, [kind]: { ...form, [f]: e.target.value } })}
                    />
                    {f !== "count" && <i>{unitName()}</i>}
                  </span>
                  {error && <small className="bad">{error}</small>}
                </label>
              );
            })}
          </div>
          {file === null && (
            <div className="measures named">
              <label><span>{t("name")}</span><input className="text" value={name} placeholder={usual} onChange={(e) => setName(e.target.value)} /></label>
              <label><span>{t("quantity")}</span><span className={`number${countBad ? " bad" : ""}`}><input value={count} inputMode="numeric" onFocus={(e) => e.target.select()} onChange={(e) => setCount(e.target.value)} /></span></label>
            </div>
          )}
          <footer>
            <button type="button" onClick={close}>{t("cancel")}</button>
            {file === null && <button type="button" disabled={!ok} onClick={() => void submit(true)}>{t("shapeMore")}</button>}
            <button className="main" disabled={!ok}>{t(file === null ? "shapeAdd" : "ready")}</button>
          </footer>
        </div>
        <Picture shape={shown} stale={!!bad.length || !!problems.length} />
      </form>
    </Modal>
  );
}

function Picture({ shape, stale }: { shape: Preview | null; stale: boolean }) {
  if (!shape?.rings || !shape.size) return <figure className="picture" />;
  const [w, h] = shape.size, pad = Math.max(w, h) * 0.03;
  const line = (r: number[]) => r.reduce((d, v, i) => (i % 2 ? `${d}${(h - v).toFixed(3)}` : `${d}${i ? "L" : "M"}${v.toFixed(3)} `), "");
  return (
    <figure className={`picture${stale ? " stale" : ""}`}>
      <svg viewBox={`${-pad} ${-pad} ${w + 2 * pad} ${h + 2 * pad}`} aria-hidden>
        <path d={shape.rings.map((r) => `${line(r)}Z`).join("")} fillRule="evenodd" vectorEffect="non-scaling-stroke" />
        <path className="fold" d={(shape.folds ?? []).map(line).join("")} vectorEffect="non-scaling-stroke" />
      </svg>
      <figcaption>{size(shape.size)} {unitName()}<small>{area(shape.area ?? 0)}{!!shape.folds?.length && ` · ${t("shapeFolds")}`}</small></figcaption>
    </figure>
  );
}
