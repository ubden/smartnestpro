//! Post'lar: referans çıktılar, geri okuma ve bozulan kodun yakalanması.
mod ortak;

use std::collections::BTreeSet;

use ortak::*;
use serde_json::{Map, Value, json};
use snp_cam::{
    Depth, Joints, Kind, Origin, Process, Program, Rules, Tech,
    post::{BUILTIN, Job, Post, Units, Written},
    read::{Reason, Wanted, compare, read},
};
use snp_export::SheetOut;
use snp_geom::{Contour, Path, Segment};

fn post(id: &str) -> Post {
    Post::load(BUILTIN.iter().find(|b| b.0 == id).unwrap().1).unwrap()
}

/// Deliği, yayı, markalaması ve ikinci parçası olan küçük plaka.
fn small_sheet() -> SheetOut<'static> {
    let mut a = rect(80.0, 50.0, vec![circle([25.0, 25.0], 8.0)]);
    a.lines = vec![Path::new(1, Contour { start: [50.0, 10.0], segments: vec![Segment::Line { to: [70.0, 10.0] }] }, false)];
    sheet([250.0, 120.0], &[(keep(a), at(20.0, 20.0, 0.0, false)), (keep(shape(round(70.0, 60.0, 15.0), vec![])), at(130.0, 25.0, 0.0, false))])
}

struct Made {
    out: Written,
    program: Program,
    tech: Tech,
    depth: Depth,
    units: Units,
}

impl Made {
    fn check(&self, code: &str) -> Result<(), Reason> {
        let list = read(code, &self.out.dialect).map_err(|f| f.reason)?;
        let w = Wanted { program: &self.program, tech: &self.tech, safe: self.depth.safe, plunge: self.depth.plunge, units: self.units };
        compare(&list, &self.out.dialect, &w).map_err(|f| f.reason)
    }
}

fn write(id: &str, s: &SheetOut, rules: &Rules, tech: &Tech, units: Units, props: Value) -> Made {
    let p = make(s, rules, tech);
    assert!(!p.stopped(), "{:?}", p.problems);
    let program = if rules.controller { p.nominal(rules) } else { p }.shifted(rules.origin);
    let props: Map<String, Value> = props.as_object().unwrap().clone();
    let job = Job {
        program: &program,
        tech,
        depth: &rules.depth,
        units,
        controller: rules.controller,
        number: 1,
        notes: vec!["SmartNestPro – örnek (deneme)".into()],
        props,
    };
    let out = post(id).write(&job).unwrap();
    let made = Made { out, program, tech: tech.clone(), depth: rules.depth.clone(), units };
    match read(&made.out.code, &made.out.dialect)
        .and_then(|l| compare(&l, &made.out.dialect, &Wanted { program: &made.program, tech, safe: rules.depth.safe, plunge: rules.depth.plunge, units }))
    {
        Ok(()) => {}
        Err(f) => panic!("{id}: {f:?}\n{}\n{}", made.out.code.lines().nth(f.line.saturating_sub(1)).unwrap_or(""), made.out.code),
    }
    made
}

fn plasma() -> Tech {
    Tech { number: 7, pierce_height: 3.8, cut_height: 1.5, amps: 45.0, volts: 105.0, ..tech(Process::Plasma, 6.0) }
}

/// Referans dosyayla karşılaştırır; `SNP_REFERANS=yaz` ile yeniden üretilir.
fn reference(name: &str, code: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/referans").join(name);
    if std::env::var("SNP_REFERANS").is_ok_and(|v| v == "yaz") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, code).unwrap();
    }
    let old = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{name} yok"));
    for (i, (a, b)) in old.lines().zip(code.lines()).enumerate() {
        assert_eq!(a, b, "{name} satır {}", i + 1);
    }
    assert_eq!(old.replace("\r\n", "\n"), code.replace("\r\n", "\n"));
}

#[test]
fn referans_qtplasmac() {
    let r = Rules::of(Process::Plasma);
    reference("qtplasmac-numarali.ngc", &write("qtplasmac", &small_sheet(), &r, &plasma(), Units::Mm, json!({})).out.code);
    let own = Tech { number: 0, ..plasma() };
    reference("qtplasmac-gecici.ngc", &write("qtplasmac", &small_sheet(), &r, &own, Units::Inch, json!({})).out.code);
    let panel = write("qtplasmac", &small_sheet(), &r, &Tech { cut_height: 0.0, ..own }, Units::Mm, json!({}));
    assert!(!panel.out.code.contains("M190") && !panel.out.code.contains("(o="));
}

#[test]
fn referans_grbl() {
    let t = tech(Process::Laser, 3.0);
    reference("grbl-lazer.nc", &write("grbl", &small_sheet(), &Rules::of(Process::Laser), &t, Units::Mm, json!({"air": true})).out.code);
    let mut r = Rules::of(Process::Router);
    r.depth.step = 10.0;
    reference("grbl-freze.nc", &write("grbl", &small_sheet(), &r, &tech(Process::Router, 18.0), Units::Mm, json!({})).out.code);
}

#[test]
fn referans_edge_connect() {
    let r = Rules::of(Process::Plasma);
    reference("edge.txt", &write("edge", &small_sheet(), &r, &plasma(), Units::Mm, json!({"process": "T1"})).out.code);
    let r = Rules { controller: true, ..r };
    let made = write("edge", &small_sheet(), &r, &plasma(), Units::Inch, json!({"centre": "absolute"}));
    reference("edge-kerf-inc.txt", &made.out.code);
    // Kerf denetleyicideyken dış hat parçanın gerçek ölçüsüdür.
    let outer = made.program.steps.iter().find(|s| s.kind == Kind::Outer && s.part == Some(0)).unwrap();
    let t = snp_cam::Track::new(outer.lead.last().unwrap().to(), outer.path.clone());
    assert!((t.length() - 260.0).abs() < 1e-6, "{}", t.length());
}

#[test]
fn referans_genel_iso() {
    let r = Rules::of(Process::Laser);
    let t = tech(Process::Laser, 3.0);
    reference("iso-lazer.nc", &write("iso", &small_sheet(), &r, &t, Units::Mm, json!({"dwell": "s", "numbers": true, "on": "M07", "off": "M08"})).out.code);
    let mut r = Rules::of(Process::Router);
    r.depth.step = 10.0;
    reference("iso-freze.nc", &write("iso", &small_sheet(), &r, &tech(Process::Router, 18.0), Units::Mm, json!({"centre": "absolute"})).out.code);
}

/// Her post, işlediği her işlemde, iki birimde ve dört sıfırda geri okumadan geçer.
#[test]
fn butun_kipler_geri_okunur() {
    let mut n = 0;
    for (id, _) in BUILTIN {
        let meta = post(id).meta;
        assert_eq!(meta.id, id);
        for &p in &meta.processes {
            for units in [Units::Mm, Units::Inch] {
                for origin in [Origin::BottomLeft, Origin::BottomRight, Origin::TopLeft, Origin::TopRight] {
                    for (count, controller) in [(0, false), (2, false), (0, true)] {
                        if controller && !meta.kerf.iter().any(|k| k == "controller") || p == Process::Knife && count > 0 {
                            continue;
                        }
                        let mut r = Rules { origin, controller, lead_out: 1.0, joints: Joints { count, width: 0.0, below: 0.0 }, ..Rules::of(p) };
                        r.depth.step = 5.0;
                        let t = tech(p, if p == Process::Knife { 1.0 } else { 6.0 });
                        write(id, &small_sheet(), &r, &t, units, json!({"dwell": "ms"}));
                        n += 1;
                    }
                }
            }
        }
    }
    assert!(n > 150, "{n}");
}

/// Kodda yapılan her tek bozma yakalanır.
#[test]
fn bozulan_kod_yakalanir() {
    let r = Rules::of(Process::Plasma);
    let made = write("qtplasmac", &small_sheet(), &r, &plasma(), Units::Mm, json!({}));
    let code = &made.out.code;
    assert_eq!(made.check(code), Ok(()));
    let swap = |a: &str, b: &str| {
        assert!(code.contains(a), "{a}\n{code}");
        made.check(&code.replacen(a, b, 1))
    };
    // Çizici yerine torç: markalama çizgisi kesilir.
    assert_eq!(swap("M3 $1 S1", "M3 $0 S1"), Err(Reason::Tool));
    assert_eq!(swap("G21", "G20"), Err(Reason::Path));
    assert_eq!(swap("M5 $0", "M9"), Err(Reason::Word));
    assert!(swap("\nM5 $0\n", "\n").is_err());
    assert!(swap("\nM3 $0 S1\n", "\n").is_err());
    assert_eq!(swap("M190 P7", "M190 P8"), Err(Reason::Material));
    assert_eq!(swap("M67 E3 Q60", "M67 E3 Q70"), Err(Reason::Speed));
    assert_eq!(swap("M2\n", ""), Err(Reason::End));
    assert_eq!(swap("M62 P3\n", ""), Err(Reason::Tool));
    assert_eq!(swap("G3 ", "G2 "), Err(Reason::Path));
    assert_eq!(swap("F#<_hal[plasmac.cut-feed-rate]>", "F#<_hal[baska]>"), Err(Reason::Word));
    // Takım gittikten sonra değişirse torç, çizicinin kaydırması kadar yanda delerdi.
    let torch = "T0 M6\nG43 H0\nF#<_hal[plasmac.cut-feed-rate]>\n";
    let from = code.find(torch).unwrap();
    let next = code[from + torch.len()..].lines().next().unwrap();
    assert!(next.starts_with("G0 X"), "{next}");
    assert_eq!(swap(&format!("{torch}{next}\n"), &format!("{next}\n{torch}")), Err(Reason::Tool));
    assert_eq!(swap("G43 H0\n", ""), Err(Reason::Tool));
    assert_eq!(swap("T1 M6", "T0 M6"), Err(Reason::Tool));
    // Seçilmeyen veya yüklenmesi beklenmeyen malzeme.
    assert_eq!(swap("M66 P3 L3 Q1\n", ""), Err(Reason::Material));
    assert_eq!(swap("M190 P7\nM66 P3 L3 Q1\n", ""), Err(Reason::Material));
    // Tek bir koordinatın 0,1 mm kayması.
    let lines: Vec<&str> = code.lines().collect();
    let mut tried = 0;
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.starts_with("G1 X") || l.starts_with("G0 X") || l.starts_with("G2 X") || l.starts_with("G3 X")) {
        let w: Vec<&str> = l.split(' ').collect();
        for k in 1..w.len() {
            let v: f64 = w[k][1..].parse().unwrap();
            let mut bad: Vec<String> = w.iter().map(|x| x.to_string()).collect();
            bad[k] = format!("{}{:.3}", &w[k][..1], v + 0.1);
            let mut all: Vec<String> = lines.iter().map(|x| x.to_string()).collect();
            all[i] = bad.join(" ");
            assert!(made.check(&all.join("\n")).is_err(), "satır {}: {} → {}", i + 1, l, all[i]);
            tried += 1;
        }
        // Satırın silinmesi ve iki kez yazılması.
        let mut less = lines.clone();
        less.remove(i);
        assert!(made.check(&less.join("\n")).is_err(), "silinen {l}");
        tried += 1;
    }
    assert!(tried > 60, "{tried}");

    let t = tech(Process::Laser, 3.0);
    let g = write("grbl", &small_sheet(), &Rules::of(Process::Laser), &t, Units::Mm, json!({}));
    let bad = |a: &str, b: &str| {
        assert!(g.out.code.contains(a), "{a}\n{}", g.out.code);
        g.check(&g.out.code.replacen(a, b, 1))
    };
    assert_eq!(bad("M4 S1000", "M4 S200"), Err(Reason::Power));
    assert_eq!(bad("F3000.0", "F300.0"), Err(Reason::Speed));
    assert_eq!(bad("F3000.0", "F3000.0 G41"), Err(Reason::Word));
    let long = format!("({})", "a".repeat(90));
    assert_eq!(g.check(&g.out.code.replacen("(SmartNestPro", &format!("{long}\n(SmartNestPro"), 1)), Err(Reason::TooLong));

    let mut r = Rules::of(Process::Router);
    r.depth.step = 10.0;
    let f = write("grbl", &small_sheet(), &r, &tech(Process::Router, 18.0), Units::Mm, json!({}));
    let bad = |a: &str, b: &str| {
        assert!(f.out.code.contains(a), "{a}\n{}", f.out.code);
        f.check(&f.out.code.replacen(a, b, 1))
    };
    assert_eq!(bad("G1 Z-9.1", "G0 Z-9.1"), Err(Reason::Depth));
    assert_eq!(bad("Z-9.1", "Z-19.1"), Err(Reason::Depth));
    assert_eq!(bad("M3 S18000\n", ""), Err(Reason::Depth));
    assert_eq!(bad("M3 S18000", "M3 S0"), Err(Reason::Power));
    assert_eq!(bad("M3 S18000", "M3 S1800"), Err(Reason::Power));
    let plunge = format!("Z-9.1 F{:.1}", f.depth.plunge);
    assert_eq!(bad(&plunge, "Z-9.1 F9000.0"), Err(Reason::Speed));
    // Son kaldırma unutulursa takım malzemenin içinde sıfıra döner.
    let end = "G0 Z15.0\nM5\nG0 X0.0 Y0.0\n";
    assert!(f.out.code.contains(end), "{}", f.out.code);
    assert_eq!(bad(end, "M5\nG0 X0.0 Y0.0\n"), Err(Reason::Depth));
    assert_eq!(bad(end, "G0 X0.0 Y0.0\nG0 Z15.0\nM5\n"), Err(Reason::Depth));
}

/// Denetleyiciye bırakılan değerler de karşılaştırılır: geçici malzeme, kerf, telafi numarası, takım boyu.
#[test]
fn denetleyiciye_birakilan_degerler_denetlenir() {
    let swap = |m: &Made, a: &str, b: &str| {
        assert!(m.out.code.contains(a), "{a}\n{}", m.out.code);
        m.check(&m.out.code.replacen(a, b, 1))
    };
    let r = Rules::of(Process::Plasma);
    // 3,8 mm delme yüksekliği inç programda 0,1496 olmalı; 3.8 yazılırsa torç 96 mm yukarıda kalır.
    let own = write("qtplasmac", &small_sheet(), &r, &Tech { number: 0, ..plasma() }, Units::Inch, json!({}));
    assert_eq!(swap(&own, "ph=0.14961", "ph=3.8"), Err(Reason::Material));
    assert_eq!(swap(&own, "pd=0.5", "pd=5.0"), Err(Reason::Material));
    let row = own.out.code.lines().find(|l| l.starts_with("(o=")).unwrap().to_owned();
    assert_eq!(swap(&own, &row, ""), Err(Reason::Material));

    let c = Rules { controller: true, ..r };
    let edge = write("edge", &small_sheet(), &c, &plasma(), Units::Inch, json!({}));
    let kerf = edge.out.code.lines().find(|l| l.starts_with("G43 X")).unwrap().to_owned();
    assert_eq!(swap(&edge, &format!("{kerf}\r\n"), ""), Err(Reason::Kerf));
    assert_eq!(swap(&edge, &kerf, "G43 X1.5"), Err(Reason::Kerf));
    let iso = write("iso", &small_sheet(), &c, &plasma(), Units::Mm, json!({"offset": 3}));
    assert_eq!(swap(&iso, "D3", "D1"), Err(Reason::Kerf));
    assert_eq!(swap(&iso, " D3", ""), Err(Reason::Kerf));

    let mut f = Rules::of(Process::Router);
    f.depth.step = 10.0;
    let tool = write("iso", &small_sheet(), &f, &tech(Process::Router, 18.0), Units::Mm, json!({"tool": 4}));
    assert!(tool.out.code.contains("T4 M6\r\nG0 G43 Z15.0 H4\r\nM3 S18000\r\nG4 P4.0\r\n"), "{}", tool.out.code);
    assert_eq!(swap(&tool, "G43 Z15.0 H4", "Z15.0"), Err(Reason::Depth));
    assert_eq!(swap(&tool, "H4", "H1"), Err(Reason::Tool));
    // Sıfır devir ayarı kabul edilmez, varsayılan geçer.
    let zero = write("grbl", &small_sheet(), &f, &tech(Process::Router, 18.0), Units::Mm, json!({"rpm": 0}));
    assert!(zero.out.code.contains("M3 S18000"));
}

/// Kerf'ten dar yarığın kenarları denetleyiciye bırakılmaz: telafi parçaya girer veya alarm verirdi.
#[test]
fn dar_yarik_denetleyici_telafisine_verilmez() {
    let slot = |w: f64| {
        keep(shape(poly(&[[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [50.0 + w, 60.0], [50.0 + w, 20.0], [50.0, 20.0], [50.0, 60.0], [0.0, 60.0]]), vec![]))
    };
    let r = Rules { controller: true, ..Rules::of(Process::Plasma) };
    let sides = |w: f64| {
        let s = sheet([200.0, 120.0], &[(slot(w), at(30.0, 30.0, 0.0, false))]);
        let m = write("edge", &s, &r, &plasma(), Units::Mm, json!({}));
        (m.out.code.contains("G41"), snp_cam::Track::new([0.0; 2], m.program.steps[0].path.clone()).moves.len())
    };
    assert!(sides(8.0).0, "geniş yarık telafiyle yazılır");
    assert!(!sides(1.0).0, "dar yarık hesaplanmış yoldan gider");
}

/// Post betiği dosyaya, ağa ve saate erişemez; sonsuz döngüsü ve bellek taşkını durdurulur.
/// Hazır post'ların her ayarı ve notu üç dilde yazılıdır.
#[test]
fn postlar_uc_dilli() {
    for id in ["qtplasmac", "grbl", "edge", "iso"] {
        let m = post(id).meta;
        for t in m.properties.iter().flat_map(|p| p.options.iter().map(|o| &o.label).chain([&p.label])) {
            assert!(t.de.as_deref().is_some_and(|d| !d.is_empty()), "{id}: {}", t.en);
        }
        assert_eq!(m.notes.de.unwrap().len(), m.notes.en.len(), "{id}");
    }
}

#[test]
fn betik_korumali_alanda() {
    for name in ["std", "os", "require", "fetch", "process", "Deno", "XMLHttpRequest", "WebSocket", "setTimeout", "print", "console"] {
        let source = format!("post({{ id: typeof {name}, name: 'x', version: '1', processes: ['laser'], extension: 'nc', units: ['mm'] }});");
        assert_eq!(Post::load(&source).unwrap().meta.id, "undefined", "{name}");
    }
    assert!(Post::load("import('fs')").is_err());
    let big = Post::load("let a = []; while (true) a.push(new Array(100000).fill(1));");
    assert!(big.is_err());
    assert!(Post::load("post({ id: 'x' });").is_err());
    assert!(Post::load("post({ id: 'x', name: 'x', version: '1', processes: ['laser'], extension: '../a', units: ['mm'] });").is_err());
}

/// Aynı girdi aynı kodu verir; post'ların belgesinde olmayan kod kullanılmaz.
#[test]
fn kod_yinelenebilir_ve_yalniz_bilinen_sozcukler() {
    let r = Rules::of(Process::Plasma);
    let a = write("edge", &small_sheet(), &r, &plasma(), Units::Mm, json!({}));
    let b = write("edge", &small_sheet(), &r, &plasma(), Units::Mm, json!({}));
    assert_eq!(a.out.code, b.out.code);
    let used: BTreeSet<&str> = a.out.code.lines().filter(|l| !l.starts_with('(')).flat_map(|l| l.split(' ')).filter(|w| w.starts_with(['G', 'M'])).collect();
    assert_eq!(used.into_iter().collect::<Vec<_>>(), ["G00", "G01", "G02", "G03", "G21", "G40", "G90", "M02", "M07", "M08", "M09", "M10"]);
}
