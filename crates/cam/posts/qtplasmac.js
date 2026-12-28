// LinuxCNC + QtPlasmaC. Kaynak: LinuxCNC belgeleri, QtPlasmaC bölümü (GPL-2.0-veya-sonrası);
// komut sırası ve küçük delik örneği oradan alındı.
post({
  id: "qtplasmac",
  name: "LinuxCNC / QtPlasmaC",
  version: "1.0",
  processes: ["plasma"],
  extension: "ngc",
  units: ["mm", "inch"],
  limit: 255,
  kerf: ["app"],
  fullCircle: true,
  // Hız ilerlemeyle değil, M67 E3 ile düşürülür.
  rate: true,
  over: true,
  properties: [],
  length: () => "loaded",
  notes: {
    tr: ["Kesim hızı denetleyicideki malzemeden gelir. Tabloda malzeme numarası varsa M190 yazılır; yoksa delme ve kesme yüksekliği girilmişse geçici malzeme, o da yoksa panelde seçili malzeme kullanılır.", "Markalama çiziciyle (T1, $1) yapılır; çizicin yoksa kurallardan markalamayı kapat."],
    en: ["Cut speed comes from the material in the controller. With a material number in the table M190 is written; otherwise a temporary material if pierce and cut heights are set, else the material selected on the panel.", "Marking uses the scribe (T1, $1); without one, turn marking off in the rules."],
    de: ["Die Schnittgeschwindigkeit kommt aus dem Material der Steuerung. Steht in der Tabelle eine Materialnummer, wird M190 geschrieben; sonst ein temporäres Material, wenn Einstech- und Schnitthöhe eingetragen sind, andernfalls gilt das am Bedienfeld gewählte Material.","Markiert wird mit dem Ritzwerkzeug (T1, $1); ohne ein solches schalten Sie das Markieren in den Regeln aus."],
  },
  sources: ["https://linuxcnc.org/docs/html/plasma/qtplasmac.html"],

  words: () => ({
    allowed: "G0 G1 G2 G3 G20 G21 G40 G43 G49 G64 G80 G90 G91.1 G92.1 G94 G97 M2 M3 M5 M6 M52 M62 M63 M66 M67 M68 M190 T0 T1",
    effects: { "M3 $0": "cut", "M5 $0": "off", "M3 $1": "mark", "M5 $1": "off", "M62 P3": "idle", "M63 P3": "resume" },
  }),

  open(job) {
    job.notes.forEach(note);
    const t = job.tech;
    if (t.number > 0) note(`material ${t.number}: ${t.material} ${t.thickness} mm`);
    else if (!this.temporary(t)) note("Uses the material selected on the QtPlasmaC panel");
    write(inch() ? "G20" : "G21", "G40 G49", inch() ? "G64 P0.004" : "G64 P0.1", "G80 G90 G92.1 G94 G97");
    write("G91.1");
    write("M52 P1");
    write("M68 E3 Q0");
    // Malzeme sırası belgedeki gibi: seç, bekle, ilerlemeyi oku, sonra ateşle.
    if (t.number > 0) {
      write(`M190 P${t.number}`);
      write("M66 P3 L3 Q1");
    } else if (this.temporary(t)) {
      const o = [`o=0`, `kw=${len(t.kerf)}`, `ph=${len(t.pierce_height)}`, `pd=${num(t.pierce, 2)}`, `ch=${len(t.cut_height)}`, `fr=${num(inch() ? t.speed / 25.4 : t.speed, 1)}`];
      if (t.amps > 0) o.push(`ca=${whole(t.amps)}`);
      if (t.volts > 0) o.push(`cv=${whole(t.volts)}`);
      write(`(${o.join(", ")})`);
    }
    write("F#<_hal[plasmac.cut-feed-rate]>");
    this.tool = 0;
  },
  temporary: (t) => t.pierce_height > 0 && t.cut_height > 0 && t.speed > 0,

  // Takımın kaydırması hareket ettirmez, sonraki hedefi kaydırır: önce değişir, sonra gidilir.
  before(s) {
    const mark = s.kind === "mark";
    if (mark !== (this.tool === 1)) this.change(mark ? 1 : 0, s);
  },
  on: (s) => write(s.kind === "mark" ? "M3 $1 S1" : "M3 $0 S1"),
  change(tool, s) {
    this.tool = tool;
    write(`T${tool} M6`);
    write("G43 H0");
    at = null;
    write(tool === 1 ? `F${num(inch() ? s.speed / 25.4 : s.speed, 1)}` : "F#<_hal[plasmac.cut-feed-rate]>");
  },
  line: (p) => write("G1", xy(p)),
  arc: (p, c, ccw) => {
    const from = at;
    write(ccw ? "G3" : "G2", xy(p), ij(from, c));
  },
  slow: (rate) => write(`M67 E3 Q${rate === 1 ? 0 : whole(rate * 100)}`),
  idle: () => write("M62 P3"),
  resume: () => write("M63 P3"),
  off() {
    write(this.tool === 1 ? "M5 $1" : "M5 $0");
  },
  close() {
    if (this.tool === 1) this.change(0);
    write("M68 E3 Q0");
    write("M2");
  },
});
