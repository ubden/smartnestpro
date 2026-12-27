// Post'ların ortak sürücüsü. Post dosyası `post({...})` çağırır; burada olmayan hiçbir
// şeye (dosya, ağ, saat) erişemez. Üretilen kod Rust tarafında ayrıca okunup karşılaştırılır.
"use strict";
let spec = null;
let job = null;
let props = {};
let lines = [];
let at = null;
let last = {};

function post(o) {
  spec = o;
}

/// Sondaki sıfırlar atılır ama nokta kalır: bazı denetleyiciler "X10"u 0,010 okur.
function num(v, d) {
  let s = v.toFixed(d);
  if (Number(s) === 0) s = (0).toFixed(d);
  if (!s.includes(".")) return s + ".0";
  s = s.replace(/0+$/, "");
  return s.endsWith(".") ? s + "0" : s;
}

const inch = () => job.units === "inch";
const digits = () => (inch() ? (spec.decimals?.inch ?? 5) : (spec.decimals?.mm ?? 3));
/// mm değerini program biriminde yazar.
const len = (v) => num(inch() ? v / 25.4 : v, digits());
const round = (v) => Number(num(inch() ? v / 25.4 : v, digits()));
/// Devir, güç gibi tam sayılar.
const whole = (v) => String(Math.round(v));

/// Denetleyiciler ASCII ister; ayraç iç içe geçemez.
function ascii(s) {
  const map = { ç: "c", Ç: "C", ğ: "g", Ğ: "G", ı: "i", İ: "I", ö: "o", Ö: "O", ş: "s", Ş: "S", ü: "u", Ü: "U", "×": "x", "–": "-", "—": "-", "°": " deg", "²": "2" };
  return String(s)
    .replace(/[^\x20-\x7e]/g, (c) => map[c] ?? "")
    .replace(/[()%;$]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

/// Bir satır; boş sözcükler atlanır.
function write(...words) {
  const s = words.filter((w) => w !== "" && w !== null && w !== undefined).join(" ");
  if (!s) return;
  const n = spec.numbers?.(props) ? `N${(last.n = (last.n ?? 0) + 10)} ` : "";
  lines.push(n + s);
}

/// Açıklama satırı; uzun metin sözcüklerden bölünür.
function note(text) {
  const most = Math.min(spec.limit ?? 80, 80) - 8;
  let row = "";
  for (const w of ascii(text).split(" ")) {
    if (row && row.length + w.length + 1 > most) {
      lines.push(`(${row})`);
      row = "";
    }
    row = row ? `${row} ${w}` : w.slice(0, most);
  }
  if (row) lines.push(`(${row})`);
}

/// Hedef nokta; konum yuvarlanmış hâliyle tutulur ki yay merkezi ona göre yazılsın.
function xy(p) {
  at = [round(p[0]), round(p[1])];
  return `X${len(p[0])} Y${len(p[1])}`;
}

/// Yay: merkez, yuvarlanmış başlangıca göre veya mutlak.
function ij(from, c) {
  const abs = spec.centre?.(props) === "absolute";
  const v = [0, 1].map((k) => num((inch() ? c[k] / 25.4 : c[k]) - (abs ? 0 : from[k]), digits()));
  return `I${v[0]} J${v[1]}`;
}

/// İlerleme yalnız değişince yazılır.
function feed(speed) {
  const v = inch() ? num(speed / 25.4, 1) : num(speed, 1);
  if (last.feed === v) return "";
  last.feed = v;
  return `F${v}`;
}

const basic = {
  // Boş yoldan önce: takım değişecekse burada değişir.
  before: () => {},
  rapid: (p) => write("G0", xy(p)),
  line: (p, s, speed) => write("G1", xy(p), feed(speed)),
  arc: (p, c, ccw, s, speed) => {
    const from = at;
    write(ccw ? "G3" : "G2", xy(p), ij(from, c), feed(speed));
  },
  slow: () => {},
  idle: () => {},
  resume: () => {},
};

const call = (name, ...a) => (spec[name] ?? basic[name]).call(spec, ...a);
const same = (p) => at !== null && round(p[0]) === at[0] && round(p[1]) === at[1];

function moves(list, s, speed) {
  for (const m of list) {
    if (m.center) {
      const full = Math.abs(m.sweep) > Math.PI * 2 - 1e-6;
      if (full && !spec.fullCircle) {
        // Tam daire iki yarımdır: bitişi başlangıcına eşit yay bazı denetleyicilerde boş sayılır.
        const from = inch() ? [at[0] * 25.4, at[1] * 25.4] : at;
        const half = [2 * m.center[0] - from[0], 2 * m.center[1] - from[1]];
        call("arc", half, m.center, m.sweep > 0, s, speed);
        call("arc", m.to, m.center, m.sweep > 0, s, speed);
      } else if (full || !same(m.to)) {
        call("arc", m.to, m.center, m.sweep > 0, s, speed);
      }
    } else if (!same(m.to)) {
      call("line", m.to, s, speed);
    }
  }
}

function meta() {
  if (!spec) throw new Error("post({...}) çağrılmadı");
  const { id, name, version, processes, extension, units, limit, kerf, properties, notes, sources } = spec;
  return JSON.stringify({ id, name, version, processes, extension, units, limit, kerf, properties, notes, sources });
}

function run(text) {
  job = JSON.parse(text);
  props = job.props;
  lines = [];
  at = null;
  last = {};
  call("open", job);
  for (const s of job.steps) {
    const passes = s.passes.length ? s.passes : [null];
    call("before", s);
    passes.forEach((z, k) => {
      for (const p of k === 0 ? [...s.via, s.start] : [s.start]) if (!same(p)) call("rapid", p, s);
      call("on", s, z);
      moves(s.lead, s, s.speed);
      const slow = Math.abs(s.rate - 1) > 1e-9;
      if (slow) call("slow", s.rate, s);
      const speed = s.speed * (spec.rate ? 1 : s.rate);
      moves(s.path, s, speed);
      moves(s.out, s, speed);
      if (s.over.length && spec.over) {
        call("idle", s);
        moves(s.over, s, speed);
        call("resume", s);
      }
      if (slow) call("slow", 1, s);
      call("off", s, z);
    });
  }
  call("close", job);
  const words = spec.words(props, job);
  const dialect = {
    allowed: words.allowed.split(" "),
    effects: words.effects,
    centre: spec.centre?.(props) ?? "incremental",
    over: !!spec.over,
    limit: spec.limit ?? 0,
    dwell: spec.dwell?.(props, job) ?? null,
    power: spec.power?.(props, job) ?? null,
    rpm: spec.rpm?.(props, job) ?? null,
    kerf: !!spec.kerfValue,
    offset: spec.offset?.(props) ?? null,
    length: spec.length?.(props, job) ?? null,
    end: spec.end?.(props) ?? "M2",
  };
  return JSON.stringify({ code: lines.join(spec.eol ?? "\n") + (spec.eol ?? "\n"), dialect });
}
