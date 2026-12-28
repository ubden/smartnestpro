// Hypertherm EDGE Connect (Phoenix). Kaynak: Hypertherm Phoenix 8.0 kullanıcı kılavuzu,
// desteklenen EIA RS-274D kodları. Listede olmayan kod denetleyicide çeviri hatasıdır.
post({
  id: "edge",
  name: "Hypertherm EDGE Connect (Phoenix)",
  version: "1.0",
  processes: ["plasma"],
  extension: "txt",
  units: ["mm", "inch"],
  decimals: { mm: 3, inch: 4 },
  limit: 80,
  eol: "\r\n",
  kerf: ["app", "controller"],
  // G43 X ile kerf değeri de yazılır.
  kerfValue: true,
  fullCircle: true,
  properties: [
    {
      id: "centre",
      kind: "choice",
      default: "incremental",
      options: [{ id: "incremental", label: { tr: "Artımlı", en: "Incremental", de: "Inkremental" } }, { id: "absolute", label: { tr: "Mutlak", en: "Absolute", de: "Absolut" } }],
      label: { tr: "I ve J (denetleyicideki “EIA I & J Codes” ile aynı olmalı)", en: "I and J (must match “EIA I & J Codes” in the CNC setup)", de: "I und J (muss mit „EIA I & J Codes“ in der Steuerung übereinstimmen)" },
    },
    {
      id: "process",
      kind: "choice",
      default: "none",
      options: [{ id: "none", label: { tr: "Yazma", en: "Do not write", de: "Nicht schreiben" } }, { id: "T1", label: { tr: "Plazma 1 (M36 T1)", en: "Plasma 1 (M36 T1)", de: "Plasma 1 (M36 T1)" } }, { id: "T2", label: { tr: "Plazma 2 (M36 T2)", en: "Plasma 2 (M36 T2)", de: "Plasma 2 (M36 T2)" } }],
      label: { tr: "İşlem seçimi", en: "Process selection", de: "Prozesswahl" },
    },
  ],
  notes: {
    tr: ["Delme süresi, torç yüksekliği ve ark gerilimi denetleyicideki kesim tablosundan gelir. Torç kapalı fazla kesim yazılmaz."],
    en: ["Pierce time, torch height and arc voltage come from the cut chart in the CNC. Torch-off over-cut is not written."],
    de: ["Einstechzeit, Brennerhöhe und Lichtbogenspannung kommen aus der Schneidtabelle der Steuerung. Ein Überschnitt mit ausgeschaltetem Brenner wird nicht geschrieben."],
  },
  sources: ["Hypertherm Phoenix 8.0 Operator Manual"],
  centre: (p) => p.centre,
  end: () => "M02",

  words: () => ({
    allowed: "G00 G01 G02 G03 G20 G21 G40 G41 G42 G43 G90 M02 M07 M08 M09 M10 M36 T1 T2",
    effects: { M07: "cut", M08: "off", M09: "mark", M10: "off" },
  }),

  open(job) {
    job.notes.forEach(note);
    note(`I and J are ${props.centre}. Check EIA I & J Codes in the CNC setup.`);
    write(inch() ? "G20" : "G21");
    write("G90");
    write("G40");
    if (props.process !== "none") write("M36", props.process);
    if (job.controller) write(`G43 X${len(job.tech.kerf)}`);
  },
  rapid: (p) => write("G00", xy(p)),
  line: (p, s, speed) => write("G01", xy(p), feed(speed)),
  arc: (p, c, ccw, s, speed) => {
    const from = at;
    write(ccw ? "G03" : "G02", xy(p), ij(from, c), feed(speed));
  },
  on(s) {
    if (s.side !== "none") write(s.side === "left" ? "G41" : "G42");
    write(s.kind === "mark" ? "M09" : "M07");
  },
  off(s) {
    write(s.kind === "mark" ? "M10" : "M08");
    if (s.side !== "none") write("G40");
  },
  close: () => write("M02"),
});
