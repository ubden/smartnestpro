//! Teknik resim, föy, liste ve etiketler. `SNP_CIKTI` verilirse örnek belgeler oraya yazılır.
use std::{collections::BTreeMap, path::Path as FsPath, sync::Arc};

use snp_export::{
    Item, SheetOut,
    code::{CodeKind, encode},
    dims::{Dim, DimKind, overlap},
    drawing::{Drawing, Revision, Sheet, Subject, best_scale, draw, ratio, withdrawn},
    frame::{BLOCK, Brand, FIELDS, Lang, Paper, Title},
    label::{self, Design, Label, Line},
    page::{Image, Mark, Page, pdf},
    report::{self, Job, RemnantInfo, Row},
    table::{Cell, Column, Kind, Table, xlsx},
    time::Pace,
};
use snp_geom::{RigidTransform, parts::Shape};
use snp_import::{Built, Op, Settings, Style, build, guess, read};

fn save(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("SNP_CIKTI") {
        std::fs::write(FsPath::new(&dir).join(name), bytes).unwrap();
    }
}

struct Part {
    shape: Shape,
    styles: Vec<Style>,
    ops: Vec<Op>,
}

fn load(name: &str, bytes: &[u8]) -> Vec<Part> {
    let raw = read(name, bytes).unwrap();
    let ops: Vec<Op> = guess(&raw, raw.unit.mm).into_iter().zip(&raw.styles).map(|(o, s)| if s.color == "#00ff00" { Op::Bend } else { o }).collect();
    let built: Built = build(&raw, &Settings { scale: raw.unit.mm, ops: ops.clone(), chain: Default::default() });
    built.parts.into_iter().map(|p| Part { shape: p.shape, styles: raw.styles.clone(), ops: ops.clone() }).collect()
}

fn svg(body: &str) -> Part {
    let text = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="2000mm" height="2000mm" viewBox="0 0 2000 2000"><g fill="none" stroke="red">{body}</g></svg>"#
    );
    load("a.svg", text.as_bytes()).remove(0)
}

fn circles(all: &[(f64, f64, f64)]) -> String {
    all.iter().map(|(x, y, r)| format!(r#"<circle cx="{x}" cy="{y}" r="{r}"/>"#)).collect()
}

/// Atölyede sık görülen biçimler: braket, flanş, delikli levha, L parça, küçük pul, uzun lama.
fn shapes() -> Vec<(&'static str, Part)> {
    let bracket = format!(
        r#"<path d="M10 0h180a10 10 0 0 1 10 10v100a10 10 0 0 1 -10 10h-180a10 10 0 0 1 -10 -10v-100a10 10 0 0 1 10 -10z"/>{}<path d="M80 50h40a10 10 0 0 1 0 20h-40a10 10 0 0 1 0 -20z"/><path stroke="lime" d="M60 0v120"/><path stroke="lime" d="M140 0v120"/>"#,
        circles(&[(20.0, 20.0, 5.5), (180.0, 20.0, 5.5), (20.0, 100.0, 5.5), (180.0, 100.0, 5.5)])
    );
    let bolts: Vec<_> = (0..8)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 8.0;
            (150.0 + 105.0 * a.cos(), 150.0 + 105.0 * a.sin(), 9.0)
        })
        .collect();
    let flange = circles(&[(150.0, 150.0, 140.0), (150.0, 150.0, 60.0)]) + &circles(&bolts);
    let mut many = vec![];
    for i in 0..7 {
        for j in 0..5 {
            many.push((30.0 + 40.0 * f64::from(i), 25.0 + 37.5 * f64::from(j), if (i + j) % 3 == 0 { 6.0 } else { 4.0 }));
        }
    }
    let panel = r#"<rect width="300" height="200"/>"#.to_owned() + &circles(&many);
    let angle = r#"<path d="M0 0h80v150h170v70h-250z"/>"#.to_owned() + &circles(&[(40.0, 30.0, 6.0), (40.0, 190.0, 6.0), (220.0, 185.0, 9.0)]);
    let strip = r#"<rect width="1800" height="60"/>"#.to_owned() + &circles(&[(30.0, 30.0, 7.0), (900.0, 30.0, 7.0), (1770.0, 30.0, 7.0)]);
    vec![
        ("braket", svg(&bracket)),
        ("flans", svg(&flange)),
        ("panel", svg(&panel)),
        ("l-parca", svg(&angle)),
        ("pul", svg(&circles(&[(10.0, 10.0, 9.0), (10.0, 10.0, 4.25)]))),
        ("lama", svg(&strip)),
    ]
}

fn subject<'a>(p: &'a Part, name: &'a str) -> Subject<'a> {
    Subject { shape: &p.shape, ops: &p.ops, name, code: "BR-2026-014", quantity: 12, material: "Çelik", grade: "S235JR", thickness: 3.0, density: 7.85 }
}

fn title() -> Title {
    Title {
        owner: "Çağdaş Şase İğne Üretim Ltd. Şti.".into(),
        number: "BR-2026-014".into(),
        date: "2026-12-26".into(),
        sheet: "1".into(),
        title: "Bağlantı braketi".into(),
        approved_by: "Ğ. Şükrü İnce".into(),
        drawn_by: "Işıl Öztürk".into(),
        kind: "Parça resmi".into(),
        revision: "B".into(),
        language: "tr".into(),
        ..Default::default()
    }
}

fn brand() -> Brand {
    // 60 × 40 noktalık iki renkli deneme logosu.
    let mut p = Page::new(60.0, 40.0);
    p.circle([20.0, 20.0], 18.0, Some([20, 90, 160]), None);
    p.rect(30.0, 6.0, 26.0, 28.0, Some([230, 120, 20]), None);
    let logo = Image::png(&p.png(2.0).unwrap()).unwrap();
    Brand {
        company: title().owner,
        contact: "Org. San. Böl. 3. Cad. No: 12, Nilüfer / Bursa · 0224 000 00 00 · bilgi@ornek.test".into(),
        legal: "Vergi Nilüfer 1234567890 · MERSİS 0123456789012345".into(),
        logo: Some(Arc::new(logo)),
        accent: Some([20, 90, 160]),
        extra: Some(("Proje kodu".into(), "K-77".into())),
    }
}

fn job(paper: Paper, portrait: bool) -> Job {
    Job {
        project: "Ağır yük rafı – İlk seri".into(),
        number: "P-0042".into(),
        material: "Çelik".into(),
        grade: "S235JR".into(),
        thickness: 3.0,
        density: 7.85,
        machine: "Lazer".into(),
        pace: Some(Pace { cut: 3000.0, mark: 6000.0, rapid: 30_000.0, pierce: 0.8, ..Default::default() }),
        date: "2026-12-26".into(),
        drawn_by: "Işıl Öztürk".into(),
        approved_by: "Ğ. Şükrü İnce".into(),
        brand: brand(),
        paper,
        portrait,
        lang: Lang::Tr,
        sawn: false,
        roll: false,
    }
}

/// Ölçü yazıları, etiketler ve sayfadaki öbür yazılar birbirine binmez.
fn no_overlap(name: &str, d: &Drawing) {
    for page in &d.pages {
        let boxes: Vec<_> = page.texts().map(|t| (t.bounds(), &t.text)).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(a.0[0] >= 0.0 && a.0[1] >= 0.0 && a.0[2] <= page.width && a.0[3] <= page.height, "{name}: '{}' sayfadan taşıyor", a.1);
            for b in &boxes[i + 1..] {
                assert!(!overlap(&a.0, &b.0, -0.05), "{name}: '{}' ile '{}' üst üste: {:?} {:?}", a.1, b.1, a.0, b.0);
            }
        }
    }
}

#[test]
fn olculer_ust_uste_binmez() {
    for (name, part) in shapes() {
        for paper in Paper::ALL {
            let sheet = Sheet {
                paper,
                tolerance: "ISO 2768:2026-m".into(),
                quality: "ISO 9013-342".into(),
                notes: "Keskin kenarlar kırılacak.\nYüzey: ham.".into(),
                revisions: vec![
                    Revision { zone: "B3".into(), revision: "A".into(), text: "İlk yayın".into(), date: "2026-11-02".into(), by: "Ş. İnce".into() },
                    Revision {
                        zone: "C2".into(), revision: "B".into(), text: "Delik çapı 10 → 11".into(), date: "2026-12-26".into(), by: "Ş. İnce".into()
                    },
                ],
                ..Default::default()
            };
            let d = draw(&subject(&part, name), &sheet, &title(), &brand(), Lang::Tr);
            no_overlap(&format!("{name} {paper:?}"), &d);
            if paper.compact() {
                save(&format!("resim-{name}-{paper:?}.pdf"), &pdf(&d.pages, name, Lang::Tr).unwrap());
            }
        }
    }
}

/// Kullanıcının dosyaları depoda değildir; varsa denenir.
#[test]
fn ornek_dosyalarin_resmi() {
    let dir = FsPath::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for (f, e) in std::fs::read_dir(dir).into_iter().flatten().flatten().enumerate() {
        let parts = load(&e.file_name().to_string_lossy(), &std::fs::read(e.path()).unwrap());
        for (i, p) in parts.iter().enumerate().take(6) {
            let d = draw(&subject(p, "örnek"), &Sheet { paper: Paper::A3, ..Default::default() }, &title(), &brand(), Lang::Tr);
            no_overlap(&format!("örnek {f}/{i}"), &d);
            save(&format!("ornek-{f}-{i}.pdf"), &pdf(&d.pages, "örnek", Lang::Tr).unwrap());
        }
    }
}

#[test]
fn olcu_listesi_dogru() {
    let all: BTreeMap<_, _> = shapes().into_iter().collect();
    let dims = |name: &str| -> Vec<String> {
        let d = draw(&subject(&all[name], name), &Sheet::default(), &title(), &Brand::default(), Lang::Tr);
        d.dims.iter().map(|d| d.label(Lang::Tr)).collect()
    };
    let b = dims("braket");
    for want in ["200", "120", "20", "180", "100", "60", "140", "4× Ø11", "4× R10", "60 × 20"] {
        assert!(b.iter().any(|x| x == want), "{want} yok: {b:?}");
    }
    let f = dims("flans");
    assert_eq!(f.len(), 4, "{f:?}");
    for want in ["Ø280", "Ø120", "8× Ø18", "Ø210"] {
        assert!(f.iter().any(|x| x == want), "{want} yok: {f:?}");
    }
    let l = dims("l-parca");
    for want in ["250", "220", "80", "70", "2× Ø12", "Ø18"] {
        assert!(l.iter().any(|x| x == want), "{want} yok: {l:?}");
    }
    // Çok delikte konumlar tabloya geçer; her delik bir satırdır.
    let d = draw(&subject(&all["panel"], "panel"), &Sheet { paper: Paper::A3, ..Default::default() }, &title(), &Brand::default(), Lang::Tr);
    let tags = |t: &str| d.pages.iter().flat_map(Page::texts).filter(|x| x.text == t).count();
    assert_eq!((tags("A1"), tags("B12"), tags("B13")), (2, 2, 0), "etiket hem resimde hem tabloda");
}

#[test]
fn elle_degisen_olcu_korunur() {
    let part = &shapes()[0].1;
    let s = subject(part, "braket");
    let base = draw(&s, &Sheet::default(), &title(), &Brand::default(), Lang::Tr);
    let width = base.dims.iter().find(|d| d.id == "w").unwrap().clone();
    let edits = vec![
        Dim { offset: 40.0, text: "<> ±0,1".into(), ..width.clone() },
        Dim { hidden: true, ..base.dims.iter().find(|d| d.id == "h").unwrap().clone() },
        Dim { id: "u1".into(), kind: DimKind::Aligned, a: [20.0, 20.0], b: [180.0, 100.0], offset: 6.0, ..Default::default() },
        // Karşılığı kalmamış eski düzenleme görünmez.
        Dim { id: "x999.00".into(), auto: true, ..width },
    ];
    let d = draw(&s, &Sheet { dims: edits, ..Default::default() }, &title(), &Brand::default(), Lang::Tr);
    let texts: Vec<_> = d.pages[0].texts().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"200 ±0,1") && texts.contains(&"178,89") && !texts.contains(&"120"), "{texts:?}");
    assert_eq!(d.dims.len(), base.dims.len() + 1);
    // Önizlemede her ölçü kendi grubundadır.
    let svg = d.pages[0].svg();
    assert!(svg.contains("data-id=\"dim:u1\"") && !svg.contains("data-id=\"dim:h\""));
}

#[test]
fn olcek_ve_tolerans() {
    assert_eq!(ratio(best_scale([3000.0, 1500.0], [390.0, 225.0])), "1:10");
    assert_eq!((ratio(2.0), ratio(1.0), ratio(0.05)), ("2:1".into(), "1:1".into(), "1:20".into()));
    assert!(withdrawn("ISO 2768-mK") && withdrawn("ISO 2768-1:1989 m") && !withdrawn("ISO 2768:2026-m") && !withdrawn("±0,1"));
    // 3000 × 1500 plaka A3'te 1:10 olur.
    let plate = svg(r#"<path d="M0 0h1500v750h-1500z" transform="scale(1)"/>"#);
    let d = draw(&subject(&plate, "levha"), &Sheet { paper: Paper::A3, ..Default::default() }, &title(), &Brand::default(), Lang::Tr);
    assert_eq!(ratio(d.scale), "1:5");
}

/// PDF'teki çizgiler: (kalınlık, x0, y0, x1, y1) milimetre, y aşağı.
fn pdf_lines(bytes: &[u8]) -> Vec<[f64; 5]> {
    use std::io::Read;
    let find = |from: usize, what: &[u8]| bytes[from..].windows(what.len()).position(|w| w == what).map(|i| i + from);
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = find(at, b"stream\n") {
        let end = find(start, b"\nendstream").unwrap();
        at = end + 10;
        let mut text = Vec::new();
        if flate2::read::ZlibDecoder::new(&bytes[start + 7..end]).read_to_end(&mut text).is_err() {
            continue;
        }
        let Ok(text) = String::from_utf8(text) else { continue };
        let (mut m, mut stack, mut width) = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], vec![], 1.0);
        let mut args: Vec<f64> = vec![];
        let mut path: Vec<[f64; 2]> = vec![];
        for word in text.split_whitespace() {
            if let Ok(v) = word.parse::<f64>() {
                args.push(v);
                continue;
            }
            let to = |m: &[f64; 6], x: f64, y: f64| [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
            match (word, args.as_slice()) {
                ("q", _) => stack.push((m, width)),
                ("Q", _) => (m, width) = stack.pop().unwrap(),
                ("cm", &[a, b, c, d, e, f]) => {
                    m = [
                        a * m[0] + b * m[2],
                        a * m[1] + b * m[3],
                        c * m[0] + d * m[2],
                        c * m[1] + d * m[3],
                        e * m[0] + f * m[2] + m[4],
                        e * m[1] + f * m[3] + m[5],
                    ];
                }
                ("w", &[w]) => width = w,
                ("m" | "l", &[x, y]) => path.push(to(&m, x, y)),
                ("h", _) => path.extend(path.first().copied()),
                ("re", &[x, y, w, h]) => path.extend([[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]].map(|q| to(&m, q[0], q[1]))),
                ("S" | "s" | "B" | "B*" | "b" | "b*", _) => {
                    let k = 25.4 / 72.0;
                    let scale = m[0].hypot(m[1]) * k;
                    let high = 0.0;
                    out.extend(path.windows(2).map(|p| [width * scale, p[0][0] * k, high - p[0][1] * k, p[1][0] * k, high - p[1][1] * k]));
                    path.clear();
                }
                ("n" | "f" | "f*", _) => path.clear(),
                _ => {}
            }
            args.clear();
        }
    }
    out
}

/// Çerçeve ve antet PDF'in kendisinden ölçülür.
#[test]
fn cerceve_ve_antet_olculeri() {
    let part = &shapes()[0].1;
    for paper in Paper::ALL {
        let d = draw(&subject(part, "braket"), &Sheet { paper, ..Default::default() }, &title(), &brand(), Lang::Tr);
        let lines = pdf_lines(&pdf(&d.pages, "ölçü", Lang::Tr).unwrap());
        let [long, short] = paper.size();
        let (w, h) = if paper.small() { (short, long) } else { (long, short) };
        assert_eq!((d.pages[0].width, d.pages[0].height), (w, h));
        // PDF'te y yukarı bakar; sayfa boyu eklenince üst kenar sıfır olur.
        let has = |a: [f64; 2], b: [f64; 2], width: f64| {
            lines.iter().any(|l| {
                let near = |x: f64, y: f64| (x - y).abs() <= 0.05;
                let same = |p: [f64; 2], q: [f64; 2]| near(l[1], p[0]) && near(l[2] + h, p[1]) && near(l[3], q[0]) && near(l[4] + h, q[1]);
                near(l[0], width) && (same(a, b) || same(b, a))
            })
        };
        // ISO: solda 20, diğer kenarlarda 10 mm. ANSI: dört kenarda yarım inç.
        let (left, edge) = if paper.ansi() { (12.7, 12.7) } else { (20.0, 10.0) };
        let (x0, y0, x1, y1) = (left, edge, w - edge, h - edge);
        assert!(
            has([x0, y0], [x1, y0], 0.7) && has([x1, y0], [x1, y1], 0.7) && has([x0, y1], [x1, y1], 0.7) && has([x0, y0], [x0, y1], 0.7),
            "{paper:?} çerçeve"
        );
        assert!(has([x1 - 180.0, y1 - BLOCK[1]], [x1, y1 - BLOCK[1]], 0.7), "{paper:?} antet 180 mm değil");
        assert!(has([w / 2.0, edge - 5.0], [w / 2.0, edge + 5.0], 0.7), "{paper:?} merkez işareti");
        // Bölge çizgileri merkezden 50 mm aralıklı.
        assert!(has([w / 2.0 + 50.0, edge - 5.0], [w / 2.0 + 50.0, edge], 0.35), "{paper:?} bölge");
        let labels: Vec<_> = d.pages[0].texts().map(|t| t.text.clone()).collect();
        assert!(labels.contains(&format!("{paper:?}").replace("Ansi", "ANSI ")));
    }
}

/// Bölge sayıları ISO 5457 tablosundaki gibi; I ve O kullanılmaz.
#[test]
fn bolge_izgarasi() {
    let part = &shapes()[4].1;
    for (paper, long, last) in [(Paper::A0, 24, "R"), (Paper::A1, 16, "M"), (Paper::A2, 12, "H"), (Paper::A3, 8, "F")] {
        let d = draw(&subject(part, "pul"), &Sheet { paper, parts_list: false, ..Default::default() }, &Title::default(), &Brand::default(), Lang::Tr);
        let border: Vec<_> = d.pages[0].texts().filter(|t| t.size == 3.5 && (t.at[1] < 10.0 || t.at[0] < 20.0)).map(|t| t.text.as_str()).collect();
        assert!(border.contains(&long.to_string().as_str()) && !border.contains(&(long + 1).to_string().as_str()), "{paper:?} {border:?}");
        assert!(border.contains(&last) && !border.contains(&"I") && !border.contains(&"O"), "{paper:?} {border:?}");
    }
}

#[test]
fn zorunlu_antet_alanlari() {
    assert_eq!(title().missing(), Vec::<&str>::new());
    let t = Title { approved_by: " ".into(), number: String::new(), revision: String::new(), ..title() };
    assert_eq!(t.missing(), ["number", "approved_by"]);
    assert_eq!(FIELDS.iter().filter(|f| f.2).count(), 8);
}

/// Sayfadaki en küçük yazı, mm.
fn smallest(page: &Page) -> f64 {
    page.texts().map(|t| t.size).fold(f64::MAX, f64::min)
}

fn nested(parts: &[(&'static str, Part)]) -> (Vec<(usize, RigidTransform)>, f64) {
    let mut out = vec![];
    let (mut x, mut y, mut high) = (10.0, 10.0, 0.0f64);
    for i in 0..60 {
        let row = [0, 1, 3, 4][i % 4];
        let s = parts[row].1.shape.size;
        if x + s[0] > 2990.0 {
            (x, y, high) = (10.0, y + high + 6.0, 0.0);
        }
        if y + s[1] > 1490.0 {
            break;
        }
        out.push((row, RigidTransform { translation: [x, y], rotation_radians: 0.0, mirrored: false }));
        x += s[0] + 6.0;
        high = high.max(s[1]);
    }
    (out, 3000.0)
}

#[test]
fn foyler_ve_listeler() {
    let parts = shapes();
    let (places, width) = nested(&parts);
    let item = |(row, at): &(usize, RigidTransform)| {
        let p = &parts[*row].1;
        Item { name: parts[*row].0, shape: &p.shape, styles: &p.styles, ops: &p.ops, at: *at, row: *row, bands: [false; 4] }
    };
    let full = SheetOut {
        name: "1".into(),
        width,
        height: 1500.0,
        items: places.iter().map(item).collect(),
        number: "P-0042/1".into(),
        code: "PL-118".into(),
        heat: "H 45812".into(),
        ..Default::default()
    };
    let rest = SheetOut {
        name: "2".into(),
        width: 1400.0,
        height: 900.0,
        items: places.iter().take(4).map(item).collect(),
        outline: vec![[0.0, 0.0], [1400.0, 0.0], [1400.0, 500.0], [900.0, 900.0], [0.0, 900.0]],
        defects: vec![vec![[1000.0, 550.0], [1100.0, 550.0], [1100.0, 640.0], [1000.0, 640.0]]],
        code: "A-0007".into(),
        remnant: true,
        ..Default::default()
    };
    let sheets = [full, rest];
    let rows: Vec<Row> = parts
        .iter()
        .enumerate()
        .map(|(i, (name, p))| Row {
            shape: &p.shape,
            ops: &p.ops,
            name,
            code: ["BR-2026-014", "FL-280", "", "L-250", "P-9", "LM-1800"][i],
            revision: "A",
            customer: "Güneş İnşaat ve Mühendislik Sanayi A.Ş.",
            order: "SİP-1093",
            due: "2027-01-15",
            next_op: if i % 2 == 0 { "Büküm" } else { "" },
            wanted: 20,
            placed: places.iter().filter(|x| x.0 == i).count(),
            net: None,
            bands: [""; 4],
            faces: [""; 2],
        })
        .collect();
    for (name, paper, portrait) in [("a4", Paper::A4, false), ("a4-dik", Paper::A4, true), ("a3", Paper::A3, false)] {
        let j = job(paper, portrait);
        let pages = report::nest(&sheets, &rows, &j);
        assert_eq!(pages.len(), 2);
        save(&format!("foy-{name}.pdf"), &pdf(&pages, "Föy", Lang::Tr).unwrap());
        let list = report::cut_list(&rows, &j);
        assert_eq!(list.len(), 1);
        assert!(smallest(&list[0]) >= 7.0 * 25.4 / 72.0, "{name}: {}", smallest(&list[0]));
        save(&format!("liste-{name}.pdf"), &pdf(&list, "Liste", Lang::Tr).unwrap());
        let remnant = report::remnant(
            &RemnantInfo {
                code: "A-0007".into(),
                parent: "PL-118".into(),
                material: "Çelik".into(),
                grade: "S235JR".into(),
                thickness: 3.0,
                heat: "H 45812".into(),
                outline: sheets[1].outline.clone(),
                width: 1400.0,
                height: 900.0,
                area: 1_160_000.0,
                usable: [900.0, 900.0],
                weight: Some(27.3),
                value: "1.240,50 TRY".into(),
                location: "Raf 3-B".into(),
                date: "2026-12-26".into(),
            },
            &j,
        );
        save(&format!("artik-{name}.pdf"), &pdf(&[remnant], "Artık", Lang::Tr).unwrap());
    }
    // 200 satır: sayfalara bölünür, her satır bir kez yazılır.
    let long: Vec<Row> = (0..200).map(|i| rows[i % rows.len()].clone()).collect();
    let pages = report::cut_list(&long, &job(Paper::A4, false));
    let numbers: usize = (1..=200).filter(|n| pages.iter().flat_map(Page::texts).any(|t| t.text == n.to_string())).count();
    assert!(pages.len() > 10 && numbers == 200);
    save("liste-uzun.pdf", &pdf(&pages, "Liste", Lang::Tr).unwrap());
    save("plaka.png", &report::image(&sheets[1]).png(8.0).unwrap());
    save("kesim.xlsx", &xlsx(&[report::cut_table(&rows, &job(Paper::A4, false))], "Çağdaş Şase", Lang::Tr).unwrap());
    save("kesim.csv", &report::cut_table(&rows, &job(Paper::A4, false)).csv(Lang::Tr));
}

#[test]
fn foyde_sure_tekrar_ve_islem() {
    let parts = shapes();
    let (places, width) = nested(&parts);
    let sheet = |n: usize| SheetOut {
        width,
        height: 1500.0,
        items: places
            .iter()
            .take(n)
            .map(|(row, at)| {
                let p = &parts[*row].1;
                Item { name: "", shape: &p.shape, styles: &p.styles, ops: &p.ops, at: *at, row: *row, bands: [false; 4] }
            })
            .collect(),
        ..Default::default()
    };
    let rows: Vec<Row> = parts
        .iter()
        .map(|(name, p)| Row {
            shape: &p.shape,
            ops: &p.ops,
            name,
            code: "",
            revision: "",
            customer: "",
            order: "",
            due: "",
            next_op: "",
            wanted: 1,
            placed: 1,
            net: None,
            bands: [""; 4],
            faces: [""; 2],
        })
        .collect();
    let sheets = [sheet(3), sheet(4), sheet(3)];
    for portrait in [false, true] {
        let mut job = job(Paper::A4, portrait);
        let all = |job: &Job| -> Vec<Vec<String>> { report::nest(&sheets, &rows, job).iter().map(|p| p.texts().map(|t| t.text.clone()).collect()).collect() };
        let has = |page: &[String], s: &str| page.iter().any(|t| t.contains(s));
        let pages = all(&job);
        // Birinci ile üçüncü plaka aynı programla kesilir.
        assert_eq!(pages.iter().map(|p| has(p, "2×")).collect::<Vec<_>>(), [true, false, true]);
        assert!(pages.iter().all(|p| has(p, "Tahmini süre, 3 m/dk") && has(p, "Lazer · kesme")), "{:?}", pages[0]);
        job.pace = None;
        assert!(!has(&all(&job)[0], "Tahmini"));
    }
}

#[test]
fn csv_turkce_excel_bicimi() {
    let t = Table {
        title: "Stok".into(),
        columns: vec![
            Column::new("Ad", Kind::Text),
            Column::new("Ağırlık", Kind::Number(2)).sum(),
            Column::new("Tarih", Kind::Date),
            Column::new("Boş", Kind::Text),
        ],
        rows: vec![
            vec!["İğne; \"ş\"".into(), 1234.5.into(), "2026-12-31".into(), Cell::Empty],
            vec!["=cmd|' /C calc'!A0".into(), 0.25.into(), "yarın".into(), Cell::Empty],
            vec!["+90 224 000".into(), f64::NAN.into(), "".into(), Cell::Empty],
        ],
    }
    .without_empty();
    let text = String::from_utf8(t.csv(Lang::Tr)).unwrap();
    assert_eq!(text, "\u{feff}Ad;Ağırlık;Tarih\r\n\"İğne; \"\"ş\"\"\";1234,5;31.12.2026\r\n'=cmd|' /C calc'!A0;0,25;yarın\r\n+90 224 000;;\r\n");
    assert_eq!(t.total(1), Some(1234.75));
    assert!(String::from_utf8(t.csv(Lang::En)).unwrap().contains(",1234.5,2026-12-31\r\n"));
    let book = xlsx(&[t.clone(), t], "x", Lang::Tr).unwrap();
    assert!(book.starts_with(b"PK"));
}

fn design(size: [f64; 2], code: CodeKind) -> Design {
    let line = |text: &str, size: f64, bold: bool| Line { text: text.into(), size, bold };
    Design {
        size,
        code,
        lines: vec![
            line("{no} {rev}", 6.0, true),
            line("{ad}", 4.0, false),
            line("{malzeme} · {kalinlik}", 3.4, false),
            line("{en} × {boy} mm", 3.4, false),
            line("Müşteri: {musteri}", 3.0, false),
            line("Sipariş: {siparis}  Plaka: {plaka}", 3.0, false),
            line("Sonraki: {sonraki}", 3.0, false),
            line("{firma} · {n}/{toplam}", 2.6, false),
        ],
        ..Default::default()
    }
}

fn labels<'a>(parts: &'a [(&'static str, Part)]) -> Vec<Label<'a>> {
    parts
        .iter()
        .enumerate()
        .map(|(i, (name, p))| {
            let v = |k: &'static str, v: &str| (k, v.to_owned());
            let values = [
                v("ad", &format!("Bağlantı {name} ığüşöç İĞÜŞÖÇ")),
                v("no", ["BR-2026-014", "FL-280", "90001234567", "L-250", "P-9", "LM1800"][i]),
                v("rev", "A"),
                v("kimlik", &format!("P-0042/1-{i:06}")),
                v("n", &(i + 1).to_string()),
                v("toplam", "6"),
                v("malzeme", "Çelik S235JR"),
                v("kalinlik", "3 mm"),
                v("en", "200"),
                v("boy", "120"),
                v("musteri", if i % 2 == 0 { "Güneş İnşaat A.Ş." } else { "" }),
                v("siparis", "SİP-1093"),
                v("plaka", "P-0042/1"),
                v("sonraki", "Büküm"),
                v("firma", "Çağdaş Şase"),
            ];
            Label { values: values.into(), shape: Some((&p.shape, &p.ops)), outline: vec![], bands: [false; 4] }
        })
        .collect()
}

#[test]
fn etiketler() {
    let parts = shapes();
    let all = labels(&parts);
    for (i, (size, grid)) in label::stocks().into_iter().enumerate() {
        for (code, name, text) in [(CodeKind::Qr, "qr", "{kimlik}"), (CodeKind::Code128, "c128", "{no}"), (CodeKind::DataMatrix, "dm", "{kimlik}")] {
            let d = Design { grid, code_text: text.into(), border: grid.is_none(), ..design(size, code) };
            let pages = label::pages(&all, &d, 3).unwrap();
            // Yazılar etiketten taşmaz ve birbirine binmez.
            for page in &pages {
                let boxes: Vec<_> = page.texts().map(|t| t.bounds()).collect();
                for (i, a) in boxes.iter().enumerate() {
                    assert!(a[0] >= 0.0 && a[2] <= page.width + 0.01 && a[3] <= page.height + 0.01);
                    assert!(boxes[i + 1..].iter().all(|b| !overlap(a, b, -0.35)), "{size:?} {name}");
                }
            }
            save(&format!("etiket-{i}-{name}.pdf"), &pdf(&pages, "Etiket", Lang::Tr).unwrap());
            if grid.is_none() {
                save(&format!("etiket-{i}-{name}.png"), &pages[0].png(12.0).unwrap());
                for dots in [8, 12] {
                    save(&format!("etiket-{i}-{name}-{dots}.zpl"), label::zpl(&all[..2], &d, dots).unwrap().as_bytes());
                }
            }
        }
    }
    // Üçüncü etiketten başlayınca ilk iki yer boş kalır.
    let (size, grid) = label::stocks()[4];
    let d = Design { grid, ..design(size, CodeKind::Qr) };
    let pages = label::pages(&all, &d, 3).unwrap();
    let first = pages[0].marks.iter().find_map(|m| if let Mark::Text(t) = m { Some(t.at) } else { None }).unwrap();
    assert!(first[0] > 140.0 && first[1] < 37.0, "{first:?}");
    assert_eq!(label::pages(&all, &d, 24).unwrap().len(), 2);
}

#[test]
fn etiket_alanlari_denetlenir() {
    assert_eq!(label::unknown("{ad} {no} {code}", false), None);
    assert_eq!(label::unknown("{ad} {adet}", false), Some("{adet}".into()));
    assert_eq!(label::unknown("{ad", false), Some("{ad".into()));
    // Kod müşteri adı taşıyamaz.
    assert_eq!(label::unknown("{no}-{musteri}", true), Some("{musteri}".into()));
    assert_eq!(label::unknown("{kimlik}", true), None);
}

#[test]
fn numarasiz_parca_etikette_adiyla_anilir() {
    let line = |text: &str| label::Line { text: text.into(), size: 4.0, bold: true };
    let design = Design { lines: vec![line("{no} {rev}"), line("{ad}"), line("{musteri} · {siparis}")], picture: false, ..Default::default() };
    let words = |no: &str| {
        let values = [("ad", "Köşe sacı"), ("no", no), ("rev", "A"), ("siparis", "S-1"), ("kimlik", "X-1")].map(|(k, v)| (k, v.to_owned()));
        let p = label::single(&Label { values: values.into(), shape: None, outline: vec![], bands: [false; 4] }, &design).unwrap();
        p.texts().map(|t| t.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(words("K-7"), ["K-7 A", "Köşe sacı", "S-1"]);
    assert_eq!(words(""), ["Köşe sacı A", "S-1"]);
}

#[test]
fn svg_onizlemede_dikdortgen_kapanir() {
    let mut p = Page::new(50.0, 40.0);
    p.rect(5.0, 6.0, 20.0, 10.0, None, Some(snp_export::page::pen(0.7)));
    assert!(p.svg().contains("M5 6L25 6L25 16L5 16L5 6Z"), "{}", p.svg());
}

#[test]
fn uzun_sozcuk_eksilmeden_bolunur() {
    use snp_export::page::{width, wrap};
    let lines = wrap("Kod BR-2026-014/ŞĞ Uzunbirsözcüktür", 3.0, false, 11.0);
    assert_eq!(lines.concat(), "KodBR-2026-014/ŞĞUzunbirsözcüktür");
    assert!(lines.contains(&"BR-".to_owned()) || lines.contains(&"BR-2026-".to_owned()), "{lines:?}");
    assert!(lines.iter().all(|l| width(l, 3.0, false) <= 11.0), "{lines:?}");
    // Tek harflik yer de olmasa döngü biter.
    assert_eq!(wrap("abc", 3.0, false, 0.1), ["a", "b", "c"]);
}

#[test]
fn liste_sayfaya_yayilir_ve_toplam_adetle_carpilir() {
    let parts = shapes();
    let rows: Vec<Row> = parts
        .iter()
        .zip([(20, 15), (7, 7)])
        .map(|((_, p), (wanted, placed))| Row {
            shape: &p.shape,
            ops: &p.ops,
            name: "Bağlantı braketi",
            code: "BR-14",
            revision: "A",
            customer: "Güneş İnşaat",
            order: "SİP-1",
            due: "2027-01-15",
            next_op: "Büküm",
            wanted,
            placed,
            net: None,
            bands: [""; 4],
            faces: [""; 2],
        })
        .collect();
    let job = job(Paper::A4, false);
    let t = report::cut_table(&rows, &job);
    let column = |name: &str| t.columns.iter().position(|c| c.name == name).unwrap();
    let cell = |r: usize, c: usize| if let Cell::Number(v) = t.rows[r][c] { v } else { 0.0 };
    // 3 m/dk ve delme 0,8 sn ile elle hesap.
    let minutes = cell(0, column("Kesim (m)")) / 3.0 + cell(0, column("Delme")) * 0.8 / 60.0;
    assert!((cell(0, column("Tahmini süre (dk)")) - minutes).abs() < 1e-5, "{minutes}");
    for name in ["Ağırlık (kg)", "Kesim (m)", "Delme", "Tahmini süre (dk)"] {
        let c = column(name);
        assert!((t.total(c).unwrap() - 20.0 * cell(0, c) - 7.0 * cell(1, c)).abs() < 1e-9, "{name}");
    }
    let page = &report::cut_list(&rows, &job)[0];
    assert!(smallest(page) >= 7.0 * 25.4 / 72.0, "7 puntodan küçük yazı: {}", smallest(page));
    // Tablonun çizgileri 15 mm'den 287 mm'ye uzanır: kullanılabilir genişliğin tamamı.
    let lines = pdf_lines(&pdf(std::slice::from_ref(page), "Liste", Lang::Tr).unwrap());
    assert!(lines.iter().filter(|l| (l[1].min(l[3]) - 15.0).abs() < 0.05 && (l[1].max(l[3]) - 287.0).abs() < 0.05).count() >= 4, "{lines:?}");
}

#[test]
fn kodlar() {
    let bars = |t: &str| encode(CodeKind::Code128, t).unwrap().unwrap();
    // Her simge 11 modül, bitiş 13.
    assert_eq!(bars("A1").columns, 11 * 4 + 13);
    assert_eq!(bars("123456").columns, 11 * 5 + 13);
    assert!(encode(CodeKind::Code128, "ş").is_err() && encode(CodeKind::Code128, "").is_err());
    // Bütün ASCII karakterler ve rakam dizileri; çözücü denetimi için dosyaya da yazılır.
    let texts = [
        (32u8..127).map(char::from).take(48).collect::<String>(),
        (32u8..127).map(char::from).skip(48).collect(),
        "00010203040506070809101112131415161718192021222324252627282930".into(),
        "3132333435363738394041424344454647484950515253545556575859606162".into(),
        "6364656667686970717273747576777879808182838485868788899091929394".into(),
        "9596979899AB12345C6789012".into(),
    ];
    for (i, t) in texts.iter().enumerate() {
        let m = bars(t);
        let mut p = Page::new(m.columns as f64 * 0.3 + 20.0, 30.0);
        m.draw(&mut p, 10.0, 5.0, [m.columns as f64 * 0.3, 20.0]);
        save(&format!("kod-{i}.png"), &p.png(20.0).unwrap());
        save(&format!("kod-{i}.txt"), t.as_bytes());
    }
}

/// Almanca: ondalık virgül, gün önce tarih, `;` ayraç ve sonda yüzde.
#[test]
fn german_numbers_dates_and_label_fields() {
    use snp_export::table::{date, number};
    assert_eq!((Lang::new("de"), Lang::De.code()), (Lang::De, "de"));
    assert_eq!((number(1234.5, 2, Lang::De), date("2026-12-31", Lang::De)), ("1234,5".into(), "31.12.2026".into()));
    assert_eq!([Lang::Tr, Lang::En, Lang::De].map(|l| l.percent("65")), ["%65", "65%", "65 %"]);
    let names = |of: fn(&(&'static str, &'static str, &'static str, bool)) -> &'static str| snp_export::label::FIELDS.iter().map(of).collect::<Vec<_>>();
    // Bir ad iki alanı birden gösterirse etiket yanlış dolar.
    let (tr, en, de) = (names(|f| f.0), names(|f| f.1), names(|f| f.2));
    for (i, n) in de.iter().enumerate() {
        assert!(n.is_ascii() && de.iter().filter(|x| x == &n).count() == 1, "{n}");
        assert!(tr.iter().chain(&en).enumerate().all(|(k, x)| x != n || k % tr.len() == i), "{n}");
    }
}
