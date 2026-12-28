import { useEffect, useRef, useState } from "react";
import { blob, call, chooseTarget, desktop, download, failure, web } from "../api";
import { camMeta, hasPath } from "../cam";
import { paperOf, type Text, t } from "../i18n";
import { printers, printLabels, useLinks } from "../links";
import { act, actions, notify, set, useApp } from "../store";
import { clock, IssueText } from "../panels/Route";
import type { CamMeta, Company, Failure, Issue } from "../types";
import { Check, Choice, Icon, Modal, Row, TextField } from "../ui";
import { Status } from "./Cam";
import { type Label, type LabelField, LabelOptions, type Stock, localized } from "./Labels";

type What = "nc" | "dxf" | "svg" | "report" | "list" | "labels" | "drawings" | "full_size" | "png" | "quote";
const GROUPS: [Text, [What, Text | null, Text][]][] = [
  ["outMachine", [["nc", "outNc", "outNcHint"], ["dxf", null, "dxfHint"], ["svg", null, "svgHint"], ["full_size", "outFull", "outFullHint"]]],
  ["outShop", [["report", "outReport", "outReportHint"], ["list", "outList", "outListHint"], ["labels", "outLabels", "outLabelsHint"], ["png", "outImage", "outImageHint"]]],
  ["outParts", [["drawings", "outDrawings", "outDrawingsHint"]]],
  ["outCustomer", [["quote", "outQuote", "outQuoteHint"]]],
];
/** Aynı plakaları tek programda toplayabilen çıktılar. */
const MERGED: What[] = ["nc", "dxf", "svg", "full_size", "report"];
const KINDS = { list: ["pdf", "xlsx", "csv"], drawings: ["pdf", "png", "dxf"], labels: ["pdf", "png", "zpl"] } as const;
/** Plaka isteyen çıktılar; diğerleri yerleşim olmadan da alınır. */
const PLATES: What[] = ["nc", "dxf", "svg", "full_size", "report", "png"];
export const PAPERS = ["a4 wide", "a4", "a3 wide", "a2 wide", "a1 wide", "a0 wide", "ansi_a wide", "ansi_a", "ansi_b wide", "ansi_c wide", "ansi_d wide", "ansi_e wide"];
export const today = () => new Date().toLocaleDateString("sv-SE");
/** `a4 wide` → "A4 yatay"; büyük kâğıtlar hep yataydır. */
export const paperName = (p: string) => {
  const [size = "", wide] = p.split(" ");
  return size === "a4" || size === "ansi_a" ? t(wide ? "a4Wide" : "a4Tall").replace("A4", paperOf(size)) : paperOf(size);
};

export interface OutFile { suffix: string; ext: string; data: string }
/** Yazılan kodun plaka başına özeti. */
interface CodeInfo { post: string; sheets: { sheet: string; problems: Issue[]; lines: number; seconds: number }[] }
const TYPES: Record<string, string> = { pdf: "application/pdf", png: "image/png", svg: "image/svg+xml", csv: "text/csv", xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" };
export const fileBlob = (f: OutFile) => blob(f.data, TYPES[f.ext] ?? "text/plain");
/** Kesim dosyasındaki kıl çizgi büyük plakada ekranda kaybolur; yalnız önizlemede her çizgi bir piksel. */
async function previewBlob(f: OutFile) {
  if (f.ext !== "svg") return fileBlob(f);
  const text = (await fileBlob(f).text())
    .replace(/viewBox="([^"]+)"/, (_, box: string) => {
      const [x = 0, y = 0, w = 0, h = 0] = box.split(" ").map(Number), m = Math.max(w, h) / 200;
      return `viewBox="${x - m} ${y - m} ${w + 2 * m} ${h + 2 * m}"`;
    })
    .replace(/<svg[^>]*>/, "$&<style>*{vector-effect:non-scaling-stroke;stroke-width:1.2px}</style>");
  return new Blob([text], { type: TYPES.svg });
}

/** Dosyayı sorar ve yazar. Vazgeçilirse `false`. */
export async function saveOutput(name: string, ext: string, args: Record<string, unknown>): Promise<boolean> {
  if (desktop) {
    const path = await chooseTarget(name, ext);
    if (!path) return false;
    const { written } = await call<{ written: string[] }>("export", { ...args, path });
    notify({ message: written.length > 1 ? t("wroteFiles", written.length, written[0]!) : t("exported", written[0] ?? path), good: true });
  } else {
    const { files } = await call<{ files: OutFile[] }>("export", { ...args, final: true });
    files.forEach((f) => download(`${name}${f.suffix}.${f.ext}`, fileBlob(f)));
    notify({ message: files.length > 1 ? t("wroteFiles", files.length, `${name}${files[0]!.suffix}.${ext}`) : t("exported", `${name}.${ext}`), good: true });
  }
  return true;
}

/** Yazdırma: tarayıcıda önizlemenin kendisi, masaüstünde kullanıcının PDF programı. */
export async function printOutput(args: Record<string, unknown>, frame?: HTMLIFrameElement | null) {
  if (!desktop && frame?.contentWindow) return frame.contentWindow.print();
  await call("export", { ...args, open: true });
  notify({ message: t("printing"), good: true });
}

const NEEDED: [keyof Company, Text][] = [["name", "f_owner"], ["drawn_by", "f_drawn_by"], ["approved_by", "f_approved_by"]];

/** Antetin firmadan gelen zorunlu alanlarından boş olanlar; açılınca yazılırken kaybolmaz. */
function Missing({ quote }: { quote: boolean }) {
  const company = useApp().boot!.company;
  const [asked] = useState(() => NEEDED.filter(([k]) => !company[k] && (k === "name" || !quote)));
  if (!asked.length) return null;
  const done = asked.every(([k]) => company[k]);
  return (
    <section className={`missing${done ? " done" : ""}`}>
      <p><Icon name={done ? "check" : "warn"} size={16} /><b>{t("missingTitle")}</b></p>
      <p className="note">{t("missingText")}</p>
      {asked.map(([k, label]) => <Row key={k} label={t(label)}><TextField keep value={company[k]} label={t(label)} onChange={(x) => void actions.company({ ...company, [k]: x })} /></Row>)}
    </section>
  );
}

/** Kodun satır sayısı, süresi ve uyarıları. */
function CodeFacts({ info }: { info: CodeInfo["sheets"][number] }) {
  return (
    <>
      <p className="facts">{t("ncLines", info.lines, clock(info.seconds))}</p>
      {info.problems.map((p) => <p className="problem" key={p.issue}><Icon name="warn" size={14} /><span><IssueText p={p} /></span></p>)}
    </>
  );
}

interface Meta { label_fields: LabelField[]; stocks: Stock[]; label: Label; label_default: Label; options: Options | null }
interface Options { original_layers: boolean; sheet_outline: boolean; polyline: number | null; r12: boolean; layers: Record<"cut" | "mark" | "bend" | "ignore" | "sheet" | "defect", string> }
const LAYERS = { cut: "CUT", mark: "MARK", bend: "BEND", ignore: "IGNORE", sheet: "SHEET", defect: "DEFECT" };
const LAYER_NAMES: [keyof typeof LAYERS, Text][] = [["cut", "layCut"], ["mark", "layMark"], ["bend", "layBend"], ["ignore", "layIgnore"], ["sheet", "laySheet"], ["defect", "layDefect"]];
const FIRST = 10;
export type DxfOptions = Options;

/** DXF ve SVG'nin yazılışı. SVG'de polyline ve R12 yoktur. */
export function DxfRows({ value: o, onChange, outline = true, svg }: { value: Options; onChange: (o: Options) => void; outline?: boolean; svg?: boolean }) {
  const put = (p: Partial<Options>) => onChange({ ...o, ...p });
  return (
    <>
      <Row label={t("layers")}><Choice value={o.original_layers ? "original" : "standard"} label={t("layers")} options={[["standard", t("layersStandard")], ["original", t("layersOwn")]]} onChange={(x) => put({ original_layers: x === "original" })} /></Row>
      {outline && <Check on={o.sheet_outline} onChange={(sheet_outline) => put({ sheet_outline })} label={t("outline")} />}
      {!svg && (
        <>
          <Check on={o.polyline !== null} onChange={(on) => put({ polyline: on ? 0.01 : null })} label={t("polyline")} hint={t("polylineText")} />
          <Check on={o.r12} onChange={(r12) => put({ r12 })} label={t("r12")} hint={t("r12Text")} />
        </>
      )}
      {!o.original_layers && (
        <details>
          <summary>{t("layerNames")}</summary>
          {LAYER_NAMES.map(([k, name]) => <Row key={k} label={t(name)}><TextField value={o.layers[k]} label={t(name)} onChange={(x) => put({ layers: { ...o.layers, [k]: x } })} /></Row>)}
        </details>
      )}
    </>
  );
}

/** Her ağ yazıcısı için bir düğme; yazıcı eklenmediyse görünmez. */
export function PrinterButtons({ disabled, command, args, name }: { disabled?: boolean; command: string; args: Record<string, unknown>; name: string }) {
  useLinks();
  const list = printers();
  return <>{list.map((x) => <button key={x.id} disabled={disabled} title={t("toPrinterName", x.name)} onClick={() => void printLabels(x, command, args, name)}><Icon name="send" size={16} />{list.length > 1 ? x.name : t("toPrinter")}</button>)}</>;
}

export function ExportDialog({ start }: { start?: What }) {
  const { view, boot, selection, sheet: strip } = useApp();
  const v = view!, language = boot!.settings.language;
  const plates = v.released.length + (v.result?.layout.sheets.length ?? 0);
  const [what, setWhat] = useState<What>(start ?? (plates ? "dxf" : "drawings"));
  const [kinds, setKinds] = useState<{ list: string; drawings: string; labels: string }>({ list: "pdf", drawings: "pdf", labels: "pdf" });
  const [options, setOptions] = useState<Options>({ original_layers: false, sheet_outline: true, polyline: null, r12: false, layers: LAYERS });
  const [paper, setPaper] = useState(`${boot!.settings.paper} wide`);
  const [separate, setSeparate] = useState(false);
  const [merge, setMerge] = useState(true);
  const [sheet, setSheet] = useState("");
  const [chosen, setChosen] = useState(selection.length > 1);
  // Şeritte önce yerleşim, sonra yayımlanmış plakalar durur; belgelerde yayımlanmışlar öndedir.
  const fresh = plates - v.released.length, current = strip === null ? null : strip < fresh ? strip + v.released.length : strip - fresh;
  const [onSheet, setOnSheet] = useState(current !== null);
  const plateName = (i: number) => v.released[i]?.number ?? String(i + 1 - v.released.length);
  const [number, setNumber] = useState("");
  const [meta, setMeta] = useState<Meta | null>(null);
  const [label, setLabel] = useState<Label | null>(null);
  const [accepted, setAccepted] = useState(false);
  const [shown, setShown] = useState<{ files: { url: string; ext: string; text: string }[]; cam?: CodeInfo } | null>(null);
  const [cam, setCam] = useState<CamMeta | null>(null);
  const [warned, setWarned] = useState(false);
  const [at, setAt] = useState(0);
  const [error, setError] = useState<Failure | null>(null);
  const [working, setWorking] = useState(false);
  const frame = useRef<HTMLIFrameElement>(null);
  const close = () => set({ dialog: null });

  useEffect(() => {
    void call<Meta>("doc.meta").then((m) => {
      setMeta(m);
      setLabel(localized(m.label, m.label_fields, language));
      if (m.options) setOptions(m.options);
    }, (e) => setError(failure(e)));
  }, []);

  // Testere işinde kesim yolu, dolayısıyla kod yoktur.
  const routes = hasPath(), post = cam?.posts.find((p) => p.key === cam.post);
  useEffect(() => void (what === "nc" && routes && camMeta().then(setCam, (e) => setError(failure(e)))), [what, routes, boot!.settings.cam]);

  const kind = what === "list" || what === "drawings" || what === "labels" ? kinds[what] : null;
  const ext = what === "nc" ? (post?.meta.extension ?? "nc") : kind ?? (what === "report" || what === "full_size" || what === "quote" ? "pdf" : what);
  const format = what === "list" ? `list_${kind}` : what === "drawings" ? { pdf: "drawings", png: "drawings_png", dxf: "part_dxf" }[kind!] : what === "labels" ? { pdf: "labels", png: "labels_png", zpl: "zpl" }[kind!] : what;
  const onPlate = PLATES.includes(what), ofParts = what === "drawings" || what === "labels";
  const stale = v.stale && !!v.result && what !== "drawings";
  const allowed = accepted || !stale || what === "quote" && !v.result;
  const possible = ((!onPlate && what !== "quote") || plates > 0) && (what !== "nc" || routes);
  // Yinelenen plakalar: program sayısı plaka sayısından azsa toplanabilir.
  const fewer = !!v.programs && v.programs.length < fresh && !sheet && MERGED.includes(what);
  const cut = what === "labels" && onSheet && current !== null ? current : null;
  const parts = ofParts && cut === null && chosen && selection.length ? selection : [];
  const [size, wide] = paper.split(" ");
  const several = what === "drawings" ? (parts.length || v.parts.length) > 1 : onPlate && plates > 1 && !sheet;
  const ready = possible && allowed && !(what === "labels" && !label) && (what !== "nc" || !!post);
  const first = what === "nc" && !!post && !post.approved;
  const args = {
    format, number, date: today(), stale_ok: stale && allowed, options, paper: size, portrait: !wide, separate: several && separate, parts, merge: fewer && merge,
    ...(onPlate && sheet ? { sheets: [+sheet] } : cut !== null ? { sheets: [cut] } : {}), ...(what === "labels" && label ? { label } : {}), ...(what === "nc" ? { post: cam?.post, accept: warned } : {}),
  };

  // Önizleme çıktının kendisidir; yalnız DXF, Excel ve ZPL yerine aynı içeriğin görünür hâli gelir.
  const preview = { ...args, separate: false, format: what === "dxf" ? "svg" : what === "list" ? "list_pdf" : what === "drawings" ? "drawings" : what === "labels" ? "labels" : format };
  if (what === "drawings") preview.parts = (parts.length ? parts : v.parts.map((p) => p.id)).slice(0, FIRST);
  const wanted = JSON.stringify([{ ...preview, accept: 0 }, ready, v.version, boot!.company, what === "nc" && boot!.settings.cam]);
  useEffect(() => {
    setError(null);
    if (!ready) return setShown(null);
    let live = true;
    const urls: string[] = [];
    const timer = setTimeout(() => {
      call<{ files: OutFile[]; cam?: CodeInfo }>("export", { ...preview, ...(what === "labels" ? { preview: 200 } : {}) }).then(async (r) => {
        const blobs = await Promise.all(r.files.map(previewBlob));
        if (!live) return;
        const texts = await Promise.all(blobs.map((b) => (r.cam ? b.text() : "")));
        const files = r.files.map((f, i) => ({ url: URL.createObjectURL(blobs[i]!), ext: f.ext, text: texts[i]! }));
        urls.push(...files.map((f) => f.url));
        setShown({ files, cam: r.cam });
        setAt((i) => Math.min(i, files.length - 1));
      }, (e) => live && (setShown(null), setError(failure(e))));
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
      // Yeni önizleme gelene kadar eskisi ekranda kalır.
      setTimeout(() => urls.forEach((u) => URL.revokeObjectURL(u)), 3000);
    };
  }, [wanted]);

  const attempt = async (f: () => Promise<unknown>) => {
    setWorking(true);
    try {
      return await f();
    } catch (e) {
      setError(failure(e));
    } finally {
      setWorking(false);
    }
  };
  // Belgenin türü ada girer; föy, liste ve etiket aynı klasörde birbirinin üstüne yazılmasın.
  const title = GROUPS.flatMap(([, items]) => items).find(([w]) => w === what)?.[1];
  const save = () => attempt(async () => {
    if (await saveOutput([v.name || t("untitled"), title && t(title).replace(" PDF", "").replace(/ \(.*/, "").replace(":", "-")].filter(Boolean).join(" - "), ext, args)) {
      // Onay arka uçta saklandı; ekrandaki ayar da onu bilsin.
      if (first && cam) set({ boot: { ...boot!, settings: { ...boot!.settings, cam: { ...boot!.settings.cam, approved: [...boot!.settings.cam.approved, post!.mark] } } } });
      close();
    }
  });
  // Gönderme pencereleri buradan açılır.
  const pick = (w: string) => (w === "send" || w === "partner" ? set({ dialog: w }) : (setWhat(w as What), setAt(0)));

  if (!allowed && possible)
    return (
      <Modal close={close} className="ask" title={t("staleTitle")}>
        <p>{t("staleExport")}</p>
        <footer>
          <button onClick={() => setAccepted(true)}>{t("exportAnyway")}</button>
          <button className="main" data-focus onClick={close}>{t("cancel")}</button>
        </footer>
      </Modal>
    );
  const file = shown?.files[at];
  const cad = what === "dxf" || what === "svg" || (what === "drawings" && kind === "dxf");
  return (
    <Modal close={close} className="output" title={t("output")}>
      <div className="output-body">
        <nav aria-label={t("output")}>
          {plates > 0 && (
            <div>
              <h3>{t("outSend")}</h3>
              {!web && <button onClick={() => pick("send")}><b>{t("sendMachine")}</b><small>{t("sendMachineHint")}</small></button>}
              <button onClick={() => pick("partner")}><b>{t("sendPartner")}</b><small>{t("sendPartnerHint")}</small></button>
            </div>
          )}
          {GROUPS.map(([group, items]) => (
            <div key={group}>
              <h3>{t(group)}</h3>
              {items.filter(([w]) => w !== "nc" || routes).map(([w, name, hint]) => (
                <button key={w} className={w === what ? "on" : ""} aria-pressed={w === what} data-focus={w === what || undefined} onClick={() => pick(w)}>
                  <b>{name ? t(name) : w.toUpperCase()}</b><small>{t(hint)}</small>
                </button>
              ))}
            </div>
          ))}
        </nav>
        <div className="options">
          <select className="narrow-pick" aria-label={t("output")} value={what} onChange={(e) => pick(e.target.value)}>
            {plates > 0 && <optgroup label={t("outSend")}>{!web && <option value="send">{t("sendMachine")}</option>}<option value="partner">{t("sendPartner")}</option></optgroup>}
            {GROUPS.map(([group, items]) => <optgroup key={group} label={t(group)}>{items.filter(([w]) => w !== "nc" || routes).map(([w, name]) => <option key={w} value={w}>{name ? t(name) : w.toUpperCase()}</option>)}</optgroup>)}
          </select>
          <div className="scroll">
            {kind && <Row label={t("fileKind")}><Choice value={kind} label={t("fileKind")} options={KINDS[what as keyof typeof KINDS].map((k) => [k, { xlsx: "Excel", zpl: "ZPL" }[k as string] ?? k.toUpperCase()] as const)} onChange={(k) => setKinds({ ...kinds, [what]: k })} /></Row>}
            {onPlate && plates > 1 && (
              <Row label={t("whichSheets")}>
                <select aria-label={t("whichSheets")} value={sheet} onChange={(e) => (setSheet(e.target.value), setAt(0))}>
                  <option value="">{t("allSheets", plates)}</option>
                  {Array.from({ length: plates }, (_, i) => <option key={i} value={i}>{v.released[i] ? plateName(i) : t("oneSheet", plateName(i))}</option>)}
                </select>
              </Row>
            )}
            {fewer && <Check on={merge} onChange={setMerge} label={t("merge")} hint={t("mergeText", fresh, v.programs!.length)} />}
            {what === "nc" && cam && post && (
              <>
                <Row label={t("post")}>
                  <select value={cam.post} aria-label={t("post")} onChange={(e) => void actions.settings({ ...boot!.settings, cam: { ...boot!.settings.cam, post: e.target.value } })}>{cam.posts.filter((p) => p.meta.processes.includes(cam.process)).map((p) => <option key={p.key} value={p.key}>{p.meta.name}{p.own ? ` (${p.key.slice(6)})` : ""}</option>)}</select>
                </Row>
                <p className="facts"><Status post={post} /></p>
                {shown?.cam?.sheets[at] && <CodeFacts info={shown.cam.sheets[at]} />}
                {first && (
                  <section className="missing">
                    <p><Icon name="warn" size={16} /><b>{t("firstTitle")}</b></p>
                    <p className="note">{t("firstText")}</p>
                    <ol>{t(["router", "knife"].includes(boot?.settings.machine ?? "") ? "firstTool" : "firstList").split("\n").map((x) => <li key={x}>{x}</li>)}</ol>
                    <Check on={warned} label={t("firstAccept")} onChange={setWarned} />
                  </section>
                )}
                <button className="link end" onClick={() => set({ dialog: { settings: "cam" } })}>{t("camSettings")}</button>
              </>
            )}
            {what === "quote" && (
              <>
                <Row label={t("q_number")}><span>{v.quote?.number || "–"}</span></Row>
                <button className="link end" onClick={() => set({ dialog: "quote" })}>{t("quoteEdit")}</button>
              </>
            )}
            {what === "labels" && current !== null && (
              <Row label={t("whichParts")}>
                <select aria-label={t("whichParts")} value={cut !== null ? "sheet" : parts.length ? "some" : "all"} onChange={(e) => (setOnSheet(e.target.value === "sheet"), setChosen(e.target.value === "some"))}>
                  <option value="sheet">{t("thisSheet", plateName(current))}</option>
                  {selection.length > 0 && <option value="some">{t("chosenParts", selection.length)}</option>}
                  <option value="all">{t("allParts", v.parts.length)}</option>
                </select>
              </Row>
            )}
            {ofParts && !(what === "labels" && current !== null) && selection.length > 0 && <Row label={t("whichParts")}><Choice value={chosen ? "some" : "all"} label={t("whichParts")} options={[["some", t("chosenParts", selection.length)], ["all", t("allParts", v.parts.length)]]} onChange={(x) => setChosen(x === "some")} /></Row>}
            {several && ext !== "svg" && ext !== "png" && what !== "nc" && <Check on={separate} onChange={setSeparate} label={t(what === "drawings" ? "separateParts" : "separateSheets")} />}
            {cad && <DxfRows value={options} onChange={setOptions} outline={what !== "drawings"} svg={what === "svg"} />}
            {(what === "report" || what === "list") && (
              <>
                <Row label={t("paper")}>
                  <select aria-label={t("paper")} value={paper} onChange={(e) => setPaper(e.target.value)}>
                    {PAPERS.map((p) => <option key={p} value={p}>{paperName(p)}</option>)}
                  </select>
                </Row>
                <Row label={t("project")}><TextField value={v.name} label={t("project")} onChange={(name) => void act("project.set", { name })} /></Row>
                <Row label={t("material")}><TextField keep value={v.material} label={t("material")} onChange={(material) => void act("project.set", { material })} /></Row>
                <Row label={t("number")}><TextField keep value={number} label={t("number")} onChange={setNumber} /></Row>
                {!number && <button className="link end" onClick={() => void attempt(async () => setNumber(await call<string>("doc.number", { date: today() })))}>{t("nextNumber")}</button>}
              </>
            )}
            {(what === "report" || what === "list" || what === "quote" || (what === "drawings" && kind !== "dxf")) && <Missing key={String(what === "quote")} quote={what === "quote"} />}
            {what === "drawings" && (parts.length || v.parts.length) > FIRST && <p className="note">{t("previewFirst", FIRST)}</p>}
            {what === "labels" && meta && label && (
              <LabelOptions value={label} onChange={setLabel} fields={meta.label_fields} stocks={meta.stocks} zpl={kind === "zpl"} reset={() => setLabel(localized(meta.label_default, meta.label_fields, language))} />
            )}
          </div>
          {!possible && <p className="problem"><Icon name="warn" size={16} />{t("noNesting")}</p>}
          {error && <p className="problem" role="alert"><Icon name="warn" size={16} />{error.message}</p>}
        </div>
        <div className="preview">
          {!file ? <p className="center">{ready && !error ? `${t("preview")}…` : ""}</p>
            : shown?.cam ? <textarea className="code" readOnly spellCheck={false} aria-label={t("preview")} value={file.text} />
            : file.ext !== "pdf" ? <img src={file.url} alt={t("preview")} />
            : navigator.pdfViewerEnabled === false ? <p className="center">{t("previewNone")}</p>
            : <iframe ref={frame} src={`${file.url}#navpanes=0&view=FitH`} title={t("preview")} />}
          {(shown?.files.length ?? 0) > 1 && (
            <div className="pager">
              <button className="quiet" disabled={!at} aria-label={t("prevPage")} onClick={() => setAt(at - 1)}><Icon name="back" /></button>
              {t("pageOf", at + 1, shown!.files.length)}
              <button className="quiet" disabled={at + 1 >= shown!.files.length} aria-label={t("nextPage")} onClick={() => setAt(at + 1)}><Icon name="next" /></button>
            </div>
          )}
        </div>
      </div>
      <footer>
        <button onClick={close}>{t("cancel")}</button>
        {what === "labels" && <PrinterButtons disabled={!ready || working} command="export" args={{ ...args, format: "zpl", separate: false }} name={v.name || t("untitled")} />}
        {ext === "pdf" && <button disabled={!ready || working} onClick={() => void attempt(() => printOutput(args, preview.parts.length === (parts.length || (what === "drawings" ? v.parts.length : 0)) && what !== "labels" ? frame.current : null))}><Icon name="print" />{t("print")}</button>}
        <button className="main" disabled={!ready || working || (first && !warned) || (what === "nc" && !!error)} onClick={() => void save()}><Icon name="save" />{t("save")}</button>
      </footer>
    </Modal>
  );
}
