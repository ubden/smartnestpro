// Genel ISO 6983 (G-kodu): açma/kapama kodları ve yazım biçimi ayarlanır. Mach3/Mach4,
// LinuxCNC frezesi ve kendi denetleyicisi olan makineler için başlangıç noktasıdır.
post({
  id: "iso",
  name: "ISO G-code",
  version: "1.0",
  processes: ["laser", "plasma", "waterjet", "router", "knife"],
  extension: "nc",
  units: ["mm", "inch"],
  limit: 80,
  eol: "\r\n",
  kerf: ["app", "controller"],
  fullCircle: false,
  properties: [
    { id: "on", kind: "text", default: "M3", for: ["laser", "plasma", "waterjet"], label: { tr: "Kesimi aç", en: "Cut on", de: "Schneiden ein" } },
    { id: "off", kind: "text", default: "M5", for: ["laser", "plasma", "waterjet"], label: { tr: "Kesimi kapat", en: "Cut off", de: "Schneiden aus" } },
    { id: "markOn", kind: "text", default: "M9", for: ["laser", "plasma", "waterjet"], label: { tr: "Markalamayı aç", en: "Marker on", de: "Markieren ein" } },
    { id: "markOff", kind: "text", default: "M10", for: ["laser", "plasma", "waterjet"], label: { tr: "Markalamayı kapat", en: "Marker off", de: "Markieren aus" } },
    {
      id: "dwell",
      kind: "choice",
      default: "none",
      for: ["laser", "plasma", "waterjet"],
      options: [{ id: "none", label: { tr: "Yazma", en: "Do not write", de: "Nicht schreiben" } }, { id: "s", label: { tr: "G4 P (saniye)", en: "G4 P (seconds)", de: "G4 P (Sekunden)" } }, { id: "ms", label: { tr: "G4 P (milisaniye)", en: "G4 P (milliseconds)", de: "G4 P (Millisekunden)" } }],
      label: { tr: "Delme beklemesi", en: "Pierce dwell", de: "Einstechverweilzeit" },
    },
    { id: "rpm", kind: "number", default: 18000, min: 1, for: ["router"], label: { tr: "Devir (S)", en: "Spindle speed (S)", de: "Drehzahl (S)" } },
    { id: "spin", kind: "number", default: 4, min: 0, for: ["router"], label: { tr: "Devir alma beklemesi (sn)", en: "Spin-up dwell (s)", de: "Hochlaufzeit (s)" } },
    {
      id: "wait",
      kind: "choice",
      default: "s",
      for: ["router"],
      options: [{ id: "none", label: { tr: "Yazma", en: "Do not write", de: "Nicht schreiben" } }, { id: "s", label: { tr: "G4 P (saniye)", en: "G4 P (seconds)", de: "G4 P (Sekunden)" } }, { id: "ms", label: { tr: "G4 P (milisaniye)", en: "G4 P (milliseconds)", de: "G4 P (Millisekunden)" } }],
      label: { tr: "Beklemenin yazımı", en: "Dwell format", de: "Format der Verweilzeit" },
    },
    { id: "tool", kind: "number", default: 1, min: 0, for: ["router", "knife"], label: { tr: "Takım numarası (T)", en: "Tool number (T)", de: "Werkzeugnummer (T)" } },
    { id: "length", kind: "switch", default: true, for: ["router", "knife"], label: { tr: "Takım boyu telafisi (G43 H)", en: "Tool length offset (G43 H)", de: "Werkzeuglängenkorrektur (G43 H)" } },
    {
      id: "centre",
      kind: "choice",
      default: "incremental",
      options: [{ id: "incremental", label: { tr: "Artımlı", en: "Incremental", de: "Inkremental" } }, { id: "absolute", label: { tr: "Mutlak", en: "Absolute", de: "Absolut" } }],
      label: { tr: "I ve J", en: "I and J", de: "I und J" },
    },
    { id: "offset", kind: "number", default: 1, min: 0, label: { tr: "Kerf denetleyicideyse telafi numarası (D); 0 ise yazılmaz", en: "Offset number (D) when the controller applies kerf; 0 for none", de: "Korrekturnummer (D), wenn die Steuerung die Schnittfuge ausgleicht; 0 = keine" } },
    { id: "numbers", kind: "switch", default: false, label: { tr: "Satır numarası (N)", en: "Line numbers (N)", de: "Zeilennummern (N)" } },
    { id: "percent", kind: "switch", default: true, label: { tr: "% işareti ve O numarası", en: "% sign and O number", de: "%-Zeichen und O-Nummer" } },
    { id: "comments", kind: "switch", default: true, label: { tr: "Açıklama satırları", en: "Comment lines", de: "Kommentarzeilen" } },
  ],
  notes: {
    tr: ["Genel biçimdir; açma/kapama kodlarını makinenin kılavuzundan doğrula."],
    en: ["A generic format; check the on/off codes against the machine manual."],
    de: ["Allgemeines Format; prüfen Sie die Codes zum Ein- und Ausschalten im Handbuch der Maschine."],
  },
  sources: ["ISO 6983-1"],
  centre: (p) => p.centre,
  numbers: (p) => p.numbers,
  end: () => "M30",
  rpm: (p, job) => (job.tech.process === "router" ? Math.round(p.rpm) : null),
  offset: (p) => (p.offset > 0 ? Math.round(p.offset) : null),
  length: (p, job) => (spins(job) && p.length ? "tool" : null),
  dwell: (p, job) => (spins(job) || p.dwell === "none" ? null : p.dwell),

  words(p, job) {
    const own = spins(job) ? `M3 M5 M6 T${whole(p.tool)}${p.length ? " G43" : ""}` : [p.on, p.off, p.markOn, p.markOff].map((c) => ascii(c)).join(" ");
    return {
      allowed: "G0 G1 G2 G3 G4 G17 G20 G21 G40 G41 G42 G49 G80 G90 G94 M30 " + own,
      effects: spins(job) ? { M3: "spindle", M5: "off" } : { [ascii(p.markOff)]: "off", [ascii(p.markOn)]: "mark", [ascii(p.off)]: "off", [ascii(p.on)]: "cut" },
    };
  },

  open(job) {
    if (props.percent) {
      lines.push("%");
      lines.push(`O${String(job.number).padStart(4, "0")}`);
    }
    if (props.comments) job.notes.forEach(note);
    write("G17", inch() ? "G20" : "G21", "G40 G49 G80 G90 G94");
    if (!spins(job)) return;
    write(`T${whole(props.tool)} M6`);
    // Takım tablosunda boy varsa Z bunsuz takım boyu kadar aşağıda kalır.
    const h = props.length;
    write("G0", h ? "G43" : "", `Z${len(job.depth.safe)}`, h ? `H${whole(props.tool)}` : "");
    const router = job.tech.process === "router";
    write(`M3 S${router ? whole(props.rpm) : 0}`);
    if (router && props.wait !== "none" && props.spin > 0) write("G4", props.wait === "s" ? `P${num(props.spin, 1)}` : `P${whole(props.spin * 1000)}`);
  },
  on(s, z) {
    if (spins(job)) write("G1", `Z${len(z)}`, feed(job.depth.plunge));
    if (s.side !== "none") write(s.side === "left" ? "G41" : "G42", props.offset > 0 ? `D${whole(props.offset)}` : "");
    if (spins(job)) return;
    const mark = s.kind === "mark";
    write(ascii(mark ? props.markOn : props.on));
    if (!mark && props.dwell !== "none" && job.tech.pierce > 0) write("G4", props.dwell === "s" ? `P${num(job.tech.pierce, 2)}` : `P${whole(job.tech.pierce * 1000)}`);
  },
  off(s) {
    write(spins(job) ? `G0 Z${len(job.depth.safe)}` : ascii(s.kind === "mark" ? props.markOff : props.off));
    if (s.side !== "none") write("G40");
  },
  close(job) {
    if (spins(job)) write("M5");
    write("M30");
    if (props.percent) lines.push("%");
  },
});

/// Freze ve bıçakta kesen, Z'nin inmesidir.
function spins(job) {
  return job.tech.process === "router" || job.tech.process === "knife";
}
