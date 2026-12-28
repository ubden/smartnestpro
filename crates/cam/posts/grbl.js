// GRBL 1.1: lazer kipi ve freze. Kaynak: gnea/grbl deposunun "Commands", "Laser Mode" ve
// "Interface" belgeleri (GPL-3.0).
post({
  id: "grbl",
  name: "GRBL 1.1",
  version: "1.0",
  processes: ["laser", "router", "knife"],
  extension: "nc",
  units: ["mm", "inch"],
  limit: 80,
  kerf: ["app"],
  fullCircle: false,
  properties: [
    { id: "max", kind: "number", default: 1000, min: 1, for: ["laser"], label: { tr: "%100 güçte S değeri ($30)", en: "S value at 100 % power ($30)", de: "S-Wert bei 100 % Leistung ($30)" } },
    { id: "mode", kind: "choice", default: "M4", for: ["laser"], options: [{ id: "M4", label: { tr: "Hıza bağlı güç (M4)", en: "Dynamic power (M4)", de: "Dynamische Leistung (M4)" } }, { id: "M3", label: { tr: "Sabit güç (M3)", en: "Constant power (M3)", de: "Konstante Leistung (M3)" } }], label: { tr: "Lazer kipi", en: "Laser mode", de: "Lasermodus" } },
    { id: "air", kind: "switch", default: false, for: ["laser"], label: { tr: "Hava desteği (M8/M9)", en: "Air assist (M8/M9)", de: "Luftunterstützung (M8/M9)" } },
    { id: "rpm", kind: "number", default: 18000, min: 1, for: ["router"], label: { tr: "Devir (S)", en: "Spindle speed (S)", de: "Drehzahl (S)" } },
    { id: "spin", kind: "number", default: 4, min: 0, for: ["router"], label: { tr: "Devir alma beklemesi (sn)", en: "Spin-up dwell (s)", de: "Hochlaufzeit (s)" } },
    { id: "home", kind: "switch", default: true, for: ["router", "knife"], label: { tr: "Bitince sıfıra dön", en: "Return to zero at the end", de: "Am Ende zum Nullpunkt fahren" } },
    { id: "park", kind: "switch", default: false, for: ["laser"], label: { tr: "Bitince sıfıra dön (kesilmiş parçaların üstünden)", en: "Return to zero at the end (over the finished parts)", de: "Am Ende zum Nullpunkt fahren (über die fertigen Teile)" } },
  ],
  notes: {
    tr: ["Lazer için GRBL'de $32=1 olmalı. Delme beklemesi yazılmaz: M4 kipinde makine dururken ışın kapalıdır."],
    en: ["Laser needs $32=1 in GRBL. No pierce dwell is written: in M4 mode the beam is off while the machine stands still."],
    de: ["Für Laser muss in GRBL $32=1 gesetzt sein. Eine Einstechverweilzeit wird nicht geschrieben: Im Modus M4 ist der Strahl aus, solange die Maschine steht."],
  },
  sources: ["https://github.com/gnea/grbl/wiki/Grbl-v1.1-Laser-Mode", "https://github.com/gnea/grbl/wiki/Grbl-v1.1-Commands"],

  words(p, job) {
    const laser = job.tech.process === "laser";
    return {
      allowed: "G0 G1 G2 G3 G4 G17 G20 G21 G54 G90 G94 M2 M3 M4 M5 M8 M9",
      effects: laser ? { M3: "beam", M4: "beam", M5: "off" } : { M3: "spindle", M5: "off" },
    };
  },
  power: (p, job) => (job.tech.process === "laser" ? p.max : null),
  rpm: (p, job) => (job.tech.process === "router" ? Math.round(p.rpm) : null),

  open(job) {
    job.notes.forEach(note);
    this.process = job.tech.process;
    write("G17", inch() ? "G20" : "G21", "G90 G94 G54");
    write("M5");
    if (this.process === "laser") {
      if (props.air) write("M8");
      return;
    }
    write("G0", `Z${len(job.depth.safe)}`);
    // Bıçakta mil dönmez; kesen, Z'nin levhaya inmesidir.
    write(`M3 S${this.process === "router" ? whole(props.rpm) : 0}`);
    if (this.process === "router" && props.spin > 0) write(`G4 P${num(props.spin, 1)}`);
  },
  on(s, z) {
    if (this.process === "laser") {
      const t = job.tech;
      return write(`${props.mode} S${whole(((s.kind === "mark" ? t.mark_power : t.power) / 100) * props.max)}`);
    }
    write("G1", `Z${len(z)}`, feed(job.depth.plunge));
  },
  off() {
    if (this.process === "laser") return write("M5");
    write("G0", `Z${len(job.depth.safe)}`);
  },
  close() {
    write("M5");
    if (props.air && this.process === "laser") write("M9");
    if (this.process === "laser" ? props.park : props.home) write("G0 X0.0 Y0.0");
    write("M2");
  },
});
