export type Language = "tr" | "en" | "de";
export type Op = "cut" | "mark" | "bend" | "ignore";
export type Rotation =
  | { kind: "free" }
  | { kind: "quarter" }
  | { kind: "grain" }
  | { kind: "fixed" }
  | { kind: "list"; degrees: number[] };
export interface Rule { rotation: Rotation; mirror: boolean }
export interface Style { layer: string; color: string; aci: number | null; hidden: boolean; count: number }
export type FixKind = "duplicate" | "gap" | "bridge" | "ask" | "open" | "arc";
export interface Fix { kind: FixKind; at: [number, number]; size: number; style: number; undone: boolean }
export interface FileSettings { scale: number; ops: Op[]; chain: { close: number; bridge: number; undo: [number, number][]; accept: [number, number][] } }
export interface SourceFile {
  id: number; name: string; settings: FileSettings; unit: { mm: number; source: "file" | "hint" | "assumed" };
  styles: Style[]; fixes: Fix[]; warnings: { code: string; detail: string }[]; size: [number, number]; confirmed: boolean; habit: boolean;
}
/** Parçanın iş bilgileri; yerleşimi etkilemez. */
export interface Tag { code: string; revision: string; customer: string; order: string; due: string; next_op: string; note: string; item: number | null; line: number | null }
/** Kenar bandı; `deduct`: kalınlığı kesim ölçüsünden düşülür. */
export interface Band { name: string; thickness: number; width: number; deduct: boolean }
export interface Extra { name: string; count: number; price: number }
/** Net parçaya yapılan işler. Kenar sırası: sol, alt, sağ, üst. */
export interface Finish {
  bands: [Band | null, Band | null, Band | null, Band | null]; allow: [number, number]; seam: number; turn: number; fold: number | null; flip: boolean;
  grade: number | null; point: [number, number] | null; faces: [string, string]; extras: Extra[];
}
export interface Part {
  id: number; file: number; name: string; quantity: number; shape: string; rule: Rule | null; priority: number; filler: boolean; most: boolean; tag: Tag; released: number; outdated: string | null;
  size: [number, number]; area: number; holes: number; lines: number; bridges: number; finish: Finish; cut: string; cut_size: [number, number] | null;
}
export interface Plate {
  id: number; name: string; width: number; height: number; count: number | null;
  stock: number | null; remnant: boolean; code: string; heat: string; cost: number | null; margins: [number, number, number, number];
  outline: [number, number][]; defects: [number, number][][];
  /** Kalitesi düşük bölgeler ve kumaş deseni; yoksa alan gelmez. */
  zones?: { grade: number; shape: [number, number][] }[]; weave?: Weave | null;
}
export interface Weave { step: [number, number]; offset: [number, number] }
/** Yayımlanmış plaka: değişmez. */
export interface Released { id: number; number: string; date: string; /** Atölye kaydındaki program. */ program: number | null; plate: Plate; parts: Used[]; placements: Placement[]; cut: number | null; nest?: Nest | null }
export type Method = "shape" | "saw" | "bar" | "roll";
export interface Saw { stages: number; first: "any" | "length" | "width"; strip: number; few: boolean }
export type Repeat = "off" | "auto" | { times: number };
export type Grouping = "none" | "order" | "customer";
export interface Nest {
  gap: number; edge: number; seconds: number; seed: number; repeatable: boolean; rule: Rule;
  defect: number | null; remnants_first: boolean; target: number | null; group: Grouping;
  method: Method; saw: Saw; ordered: boolean; repeat: Repeat;
}
export type Reason = "size" | "angle" | "stock" | "time" | "space" | "manual";
export interface Missing { part: number; count: number; reason: Reason; need: [number, number] | null; turned: boolean }
export interface Stats {
  sheets: number; placed: number; wanted: number; share: number; utilization: number; cut: number; pierces: number; seconds: number;
  remnant: number; remnant_value: number | null; cost: number | null;
}
export interface Scenario { id: number; name: string; nest: Nest; plates: Plate[]; stats: Stats | null; ready: boolean; stale: boolean }
/** Plakadan çıkarılabilecek artık; `outline` boşsa dikdörtgen. */
export interface Rest { at: [number, number]; width: number; height: number; outline: { outer: [number, number][]; holes: [number, number][][] }[]; area: number }
export interface Metrics {
  sheets_used: number; placed_parts: number; requested_parts: number; placed_area: number; full_stock_area: number;
  material_area: number; normalized_material: number; utilization: number; last_sheet_used_height: number; last_sheet: number; rest: [number, number, number, number] | null;
}
export interface Placement {
  part_id: string; copy_index: number; sheet_id: string;
  transform: { translation: [number, number]; rotation_radians: number; mirrored: boolean };
}
export interface Used { id: number; name: string; quantity: number; shape: string; styles: Style[]; ops: Op[]; tag: Tag }
export interface Blocked { part: number; need: [number, number]; turned: boolean }
export interface Outcome {
  engine: string; proof?: { proven: boolean; bound: number } | null; seconds: number; metrics: Metrics; parts: Used[]; plates: Plate[]; blocked: Blocked[]; pinned: [number, number][]; manual: boolean;
  /** Hesaplandığı andaki ayarlar. */
  nest?: Nest | null;
  layout: { sheets: { id: string; stock_id: string }[]; placements: Placement[] };
}
export interface View {
  version: number; name: string; material: string; grade: string; thickness: number; density: number; released: Released[]; path: string | null; dirty: boolean; files: SourceFile[]; parts: Part[];
  plates: Plate[]; nest: Nest; result: Outcome | null; stale: boolean; blocked: Blocked[]; missing: Missing[]; scenarios: Scenario[]; versions: { id: number; name: string; date: string }[]; customer: number | null; undo: number; redo: number; running: boolean;
  /** Aynı kesilen plakaların kümeleri. */
  programs: number[][] | null; quote: Quote | null;
}
export interface Search {
  running: boolean; seconds: number; limit: number; history: [number, number, number][]; errors: [string, string][]; failed: string | null;
  advice: { idle: number; gain: number | null } | null; scenario: number | null; waiting: number[];
}
export interface Settings {
  ready: boolean; language: Language; unit: "mm" | "inch"; machine: string; sector: string; currency: string;
  theme: "system" | "light" | "dark"; nest: Nest; plates: Plate[]; paper: "a4" | "a3" | "ansi_a" | "ansi_b";
  simple: boolean; updates: boolean | null; materials: Material[]; process: Process; quote: Quote; cam: Cam;
}
export type Kind = "sheet" | "solid" | "profile" | "band" | "veneer" | "hardware" | "fabric" | "leather";
export type Per = "kg" | "m2" | "m" | "m3" | "piece" | "dm2" | "lb" | "ft2" | "ft" | "ft3";
export interface Price { value: number; per: Per; thickness: number | null; size: [number, number] | null }
export interface Material { name: string; kind: Kind; density: number; grain: boolean; thicknesses: number[]; sizes: [number, number][]; prices: Price[]; scrap: number; spare: [number, number, number] }
export interface Cutting {
  material: string; thickness: number; speed: number; pierce: number; gas: number; factor: number;
  kerf: number; lead: number; number: number; pierce_height: number; cut_height: number; volts: number; amps: number; power: number;
}
export type Machining = "laser" | "plasma" | "waterjet" | "router" | "knife";
/** Takım yolunun kuralları; makineye aittir. */
export interface Rules {
  lead: "none" | "line" | "arc" | "hook"; begin: "corner" | "edge"; angle: number; lead_in: number; lead_out: number; overlap: number; reverse: boolean;
  small: { on: boolean; diameter: number; speed: number; over: number }; joints: { count: number; width: number; below: number };
  marks: boolean; spread: number; avoid: boolean; common: boolean; skeleton: { on: boolean; x: number; y: number }; offcut: boolean;
  area: [number, number]; origin: "bottom_left" | "bottom_right" | "top_left" | "top_right"; controller: boolean;
  depth: { safe: number; step: number; through: number; mark: number; plunge: number };
}
export interface Verified { mark: string; post: string; model: string; date: string; person: string }
export interface Cam {
  rules: Rules | null; post: string; props: Record<string, Record<string, string | number | boolean>>; kerf: number | null; mark_power: number; approved: string[]; verified: Verified[];
}
/** Kullanıcının kendi post'unda Almanca olmayabilir; o zaman İngilizcesi görünür. */
export interface Local { tr: string; en: string; de?: string }
export interface PostProperty { id: string; kind: "number" | "switch" | "text" | "choice"; default: string | number | boolean; label: Local; options: { id: string; label: Local }[]; min?: number; for: Machining[] }
export interface Post {
  key: string; own: boolean; status: "community" | "simulated" | "verified"; verified: Verified | null; mark: string; approved: boolean;
  meta: { id: string; name: string; version: string; processes: Machining[]; extension: string; units: ("mm" | "inch")[]; kerf: string[]; properties: PostProperty[]; notes: { tr: string[]; en: string[]; de?: string[] }; sources: string[] };
}
export interface Tech {
  process: Machining; material: string; thickness: number; kerf: number; lead: number; speed: number; mark: number; pierce: number; number: number;
  pierce_height: number; cut_height: number; power: number; mark_power: number; volts: number; amps: number;
}
export type From = "table" | "setting" | "suggested";
export interface CamMeta {
  process: Machining; rules: Rules; defaults: Rules; tech: Tech; advice: { kerf: number; range: [number, number]; lead: number; joint: number; source: string };
  from: { kerf: From; lead: From; speed: From; pierce: From }; post: string; posts: Post[]; props: Record<string, Record<string, string | number | boolean>>; broken: { key: string; error: string }[]; folder: string;
}
export interface Issue { issue: string; stops: boolean; count: number; at: [number, number]; size: number; parts: number[] }
/** Bir delmeyle başlayan kesim; çizgiler x, y, x, y… */
export interface Step {
  kind: "mark" | "inner" | "outer" | "common" | "offcut" | "skeleton"; part: number | null; start: [number, number]; via: [number, number][];
  /** Boşta, delme, kesme (sn). */
  time: [number, number, number]; speed: number; rate: number; passes: number[]; lead: number[]; path: number[]; out: number[]; over: number[];
}
export interface Toolpath {
  sheet: string; steps: Step[]; problems: Issue[]; stopped: boolean; shared: number; joints: number; controller: boolean; origin: Rules["origin"]; factor: number; seconds: number;
  work: { cut: number; mark: number; idle: number; pierces: number }; names: string[]; tech: Tech;
}
export interface ImportedCut { number: number; name: string; thickness: number; kerf: number; speed: number; pierce: number; pierce_height: number; cut_height: number; amps: number; volts: number }
/** Süre ve maliyet değerleri. */
export interface Process {
  speed: number; mark: number; pierce: number; rapid: number; hourly: number; credit: number; remnant: number; accel: number; head: number; load: number; factor: number;
  operator: number; gas: number; wear: number; power: number; energy: number; per_metre: number; per_pierce: number; setup: number; band_spare: number; table: Cutting[];
}
export interface Quote {
  number: string; date: string; valid: number; currency: string; overhead: number; profit: number; discount: number; vat: number; waste: "net" | "box" | "weight" | "job";
  items: { name: string; count: number; price: number }[]; contact: string; delivery: string; payment: string; conditions: string;
}
export interface Sum { id: string; name: string; amount: number; how: string }
export interface Costing {
  cost: {
    lines: Sum[]; total: number; time: { id: string; name: string; seconds: number; how: string }[]; seconds: number; raw_seconds: number; cut: number; mark: number; pierces: number; sheets: number;
    parts: { id: number; name: string; code: string; count: number; material: number; cutting: number; extra: number; total: number; seconds: number; how: [string, string, string] }[];
    gross: number; net: number; kept: number; waste: number; missing: string[];
  };
  quoted: { rows: { part: number | null; name: string; code: string; count: number; price: number; amount: number; how: string }[]; steps: Sum[]; subtotal: number; discount: number; net: number; vat: number; total: number; currency: string };
  quote: Quote; own: boolean; left: number; row: Cutting | null;
}
export interface Sector { id: string; machines: string[]; samples: string[] }
export interface Company {
  name: string; address: string; phone: string; email: string; tax_office: string; tax_no: string; drawn_by: string; approved_by: string;
  mersis: string; registry: string; logo: string; accent: string; extra_name: string; extra_value: string; number_pattern: string;
}
export interface Boot {
  version: string; settings: Settings; company: Company; recent: { path: string; name: string }[]; recovery: boolean; engines: string[];
}
export interface Stroke { style: number; closed: boolean; points: number[] }
interface Level { outer: number[]; holes: number[][] }
/** Kanvasta çizilen çokgenler. Ölçü ve dışa aktarma bunlardan yapılmaz. */
export interface Shape { size: [number, number]; label: [[number, number], number]; far: Level; near: Level; strokes: Stroke[]; lines: Stroke[] }
export interface Drawing { bounds: [number, number, number, number]; raw: Stroke[]; parts: number[][][] }
export interface Failure { message: string; detail?: string; code?: string | null }
export const NEW_PLATE: Plate = { id: 0, name: "", width: 3000, height: 1500, count: null, stock: null, remnant: false, code: "", heat: "", cost: null, margins: [0, 0, 0, 0], outline: [], defects: [] };
