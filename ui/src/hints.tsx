import { type ReactNode, useId, useState } from "react";
import { type Text, t } from "./i18n";

const P = "M14 14h34v32H14z", Q = "M62 14h44v18H80v14H62z";
/** Her ayarın ne yaptığını gösteren küçük resim ve tek cümle. `a` vurgulu, `d` kesikli çizgidir. */
const HINTS = {
  gap: ["hintGap", <><path d={P} /><path d={Q} /><path className="a" d="M48 40h14M48 36v8M62 36v8" /></>],
  edge: ["hintEdge", <><path className="s" d="M4 4h112v52H4z" /><path className="d" d="M14 14h92v32H14z" /><path d="M14 14h30v32H14z" /><path className="a" d="M4 30h10M4 26v8M14 26v8" /></>],
  defect: ["hintDefect", <><path className="x" d="M52 18l12-6 10 8-4 14-14 2z" /><path className="d" d="M46 14l18-10 18 13-6 24-26 3z" /><path d="M8 14h26v32H8z" /><path className="a" d="M34 30h14M34 26v8M48 26v8" /></>],
  margins: ["hintMargins", <><path className="s" d="M4 4h112v52H4z" /><path className="x" d="M4 4h16v52H4z" /><path d="M28 12h34v36H28zM70 12h38v20H70z" /><path className="a" d="M8 20l8 8M8 34l8 8" /></>],
  rotation: ["hintRotation", <><path d="M14 16h34v28H34V30H14z" /><path className="d" d="M76 10l24 24-10 10-14-14-10 10-10-10z" /><path className="a" d="M48 12a30 30 0 0 1 16 0M60 8l5 4-5 4" /></>],
  mirror: ["hintMirror", <><path d="M12 12h36v14H26v22H12z" /><path className="d" d="M108 12H72v14h22v22h14z" /><path className="a" d="M60 6v48" /></>],
  seconds: ["hintSeconds", <><path className="s" d="M8 6v46h104" /><path className="a" d="M8 12h12v14h16v9h26v5h46" /></>],
  repeatable: ["hintRepeatable", <><path d="M8 14h20v32H8zM32 14h16v14H32z" /><path d="M70 14h20v32H70zM94 14h16v14H94z" /><path className="a" d="M55 26h8M55 34h8" /></>],
  target: ["hintTarget", <><path className="s" d="M8 6v46h104" /><path className="d" d="M8 34h104" /><path className="a" d="M8 12h14v10h16v12h14" /><circle className="a" cx="52" cy="34" r="4" /></>],
  remnants: ["hintRemnants", <><path className="s" d="M6 10h44v22H34v20H6z" /><path d="M11 15h16v14H11zM11 33h16v14H11z" /><path className="d" d="M66 6h48v48H66z" /><path className="a" d="M20 4v3M16 4l4 4 4-4" /></>],
  group: ["hintGroup", <><path className="s" d="M4 6h52v48H4zM64 6h52v48H64z" /><path d="M9 11h20v18H9zM33 11h18v30H33z" /><path className="a f" d="M69 11h20v18H69zM93 11h18v30H93z" /></>],
  priority: ["hintPriority", <><path className="s" d="M4 6h52v48H4zM64 6h52v48H64z" /><path className="a f" d="M9 11h24v38H9z" /><path d="M69 11h20v18H69zM93 11h18v30H93z" /></>],
  filler: ["hintFiller", <><path className="s" d="M4 4h112v52H4z" /><path d="M10 10h44v40H40V24H10zM62 10h48v14H62zM78 30h32v20H78z" /><path className="a f" d="M12 28h10v8H12zM26 28h10v8H26zM12 41h10v8H12zM26 41h10v8H26zM62 30h10v8H62zM62 41h10v8H62z" /></>],
  most: ["hintMost", <><path className="s" d="M4 4h112v52H4z" />{[8, 30, 52, 74, 96].map((x) => [8, 32].map((y) => <path key={`${x}${y}`} d={`M${x} ${y}h18v20h-18z`} />))}</>],
  stock: ["hintCount", <><path className="s" d="M22 16h84v38H22z" /><path className="s" d="M14 10h84v38H14z" /><path className="s" d="M6 4h84v38H6z" /><path className="a" d="M42 23h12M48 17v12" /></>],
  plate: ["hintPlate", <><path className="s" d="M20 6h80v40H20z" /><path className="a" d="M20 53h80M20 50v6M100 50v6M12 6v40M9 6h6M9 46h6" /></>],
  due: ["hintDue", <><path className="s" d="M36 10h48v44H36zM36 22h48M48 5v10M72 5v10" /><path className="a f" d="M64 38h12v10H64z" /></>],
  method: ["hintMethod", <><path className="s" d="M4 4h52v52H4z" /><path d="M10 10h28v14H24v24H10z" /><path className="s" d="M64 4h52v52H64z" /><path d="M64 4h24v52H64zM92 4h24v24H92z" /><path className="a" d="M90 4v52M90 30h26" /></>],
  kerf: ["hintKerf", <><path d="M6 10h48v40H6zM64 10h50v40H64z" /><path className="a" d="M54 30h10M54 25v10M64 25v10M59 4v52" /></>],
  trim: ["hintTrim", <><path className="x" d="M4 4h112v52H4z" /><path className="s" d="M12 12h96v36H12z" /><path className="a" d="M12 4v52M108 4v52M4 12h112M4 48h112" /></>],
  stages: ["hintStages", <><path className="s" d="M4 4h112v52H4z" /><path d="M7 7h30v20H7zM41 7h30v20H41zM75 7h24v20H75zM7 34h46v14H7zM57 34h30v14H57z" /><path className="a" d="M4 30.500h112" /><path className="d" d="M39 4v26M73 4v26M55 31v25" /></>],
  first: ["hintFirst", <><path className="s" d="M4 8h50v44H4zM66 8h50v44H66z" /><path className="a" d="M4 22h50M4 38h50M82 8v44M100 8v44" /></>],
  strip: ["hintStrip", <><path className="s" d="M4 4h112v52H4z" /><path d="M4 4h70v52H4z" /><path className="x" d="M74 4h42v52H74z" /><path className="a" d="M74 30h42M78 26l-4 4 4 4M112 26l4 4-4 4" /></>],
  few: ["hintFew", <><path className="s" d="M4 8h50v44H4zM66 8h50v44H66z" /><path className="d" d="M20 8v44M36 8v44M4 20h16M20 32h16M36 24h18M4 40h16" /><path className="a" d="M82 8v44M99 8v44M66 30h50" /></>],
  order: ["hintOrder", <><path d="M8 8h28v12H8zM8 24h28v12H8zM8 40h28v12H8z" /><path className="a" d="M44 30h18M56 24l6 6-6 6" /><path d="M72 42h38v10H72zM72 30h38v10H72zM72 18h38v10H72z" /></>],
  repeat: ["hintRepeat", <><path className="s" d="M24 16h84v38H24z" /><path className="s" d="M15 10h84v38H15z" /><path className="s" d="M6 4h84v38H6z" /><path d="M11 9h26v28H11zM41 9h22v12H41zM41 25h22v12H41z" /><path className="a" d="M70 23h12M78 19l4 4-4 4" /></>],
  weave: ["hintWeave", <><path className="s" d="M4 4h112v52H4z" /><path className="d" d="M20 4v52M44 4v52M68 4v52M92 4v52M4 18h112M4 42h112" /><path d="M32 10h24v40H32z" opacity="0.7" /><path className="a" d="M44 60V54M68 60V54M44 57h24" /><circle className="a" cx="44" cy="42" r="3" /></>],
  deduct: ["hintDeduct", <><path d="M14 10h76v40H14z" /><path className="a f" d="M90 10h7v40h-7z" /><path className="a" d="M14 56h76M14 53v6M90 53v6" /></>],
  allow: ["hintAllow", <><path className="d" d="M10 6h100v48H10z" /><path d="M20 14h80v32H20z" /><path className="a" d="M10 30h10M100 30h10M60 6v8M60 46v8" /></>],
  seam: ["hintSeam", <><path className="d" d="M30 4h60l14 52H16z" /><path d="M36 11h48l11 38H25z" /><path className="a" d="M60 4v7M56 4h8M56 11h8" /></>],
  fold: ["hintFold", <><path d="M8 8h28v44H8z" /><path className="a" d="M8 4v52M46 30h12M54 26l4 4-4 4" /><path d="M66 8h48v44H66z" /><path className="d" d="M90 4v52" /></>],
  grade: ["hintGrade", <><path className="s" d="M18 6l30 4 24-6 34 8 8 22-14 22-40-4-34 6-20-22z" /><path className="x" d="M74 14l28 2 6 18-22 8z" /><path d="M28 16h30v28H28z" /><path className="a" d="M66 30h6" /></>],
  point: ["hintPoint", <><path className="d" d="M4 20h112M4 44h112" /><path d="M14 8h38v44H14zM66 8h38v44H66z" /><circle className="a" cx="33" cy="20" r="3.500" /><circle className="a" cx="85" cy="20" r="3.500" /></>],
  grainTurn: ["hintTurn", <><path className="d" d="M4 14h112M4 30h112M4 46h112" /><path d="M16 36l30-26 10 12-30 26z" /><path className="a" d="M58 18a14 14 0 0 1 8 12M62 28l4 3 3-4" /><path d="M72 22h40v16H72z" /></>],
  waste: ["hintWaste", <><path className="s" d="M4 4h112v52H4z" /><path d="M9 9h42v42H9zM56 9h28v18H56z" /><path className="x" d="M56 31h56v21H56zM88 9h24v18H88z" /><path className="a" d="M68 41H40M44 37l-4 4 4 4M98 18H76M80 14l-4 4 4 4" /></>],
} satisfies Record<string, [Text, ReactNode]>;
export type Hint = keyof typeof HINTS;

/** Etiketi, isteyene resimli açıklaması ve alanı olan ayar satırı. */
export function Setting({ hint, label, children }: { hint: Hint; label: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const [text, picture] = HINTS[hint];
  // Soru işareti tek başına alt satıra düşmesin diye son kelimeye yapışıktır.
  const last = label.lastIndexOf(" ") + 1;
  return (
    <>
      <div className="row">
        <span>
          {label.slice(0, last)}
          <span className="glue">{label.slice(last)}<button className="info" aria-expanded={open} aria-controls={id} aria-label={t("explain", label)} onClick={() => setOpen(!open)}>?</button></span>
        </span>
        {children}
      </div>
      {open && (
        <figure className="hint" id={id}>
          <svg viewBox="0 0 120 60" aria-hidden>{picture}</svg>
          <figcaption>{t(text)}</figcaption>
        </figure>
      )}
    </>
  );
}
