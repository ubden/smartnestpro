//! Biçimler arası karşılaştırma: aynı çizim DXF ve DWG olarak yazılıp okunur; PDF ve LightBurn
//! dosyaları elle kurulur.
use std::io::Cursor;

use acadrust::{
    CadDocument, DwgWriter, DxfVersion, DxfWriter, EntityType,
    entities::{Arc, Circle, LwPolyline, Spline},
    types::{Vector2, Vector3},
};
use snp_import::{Op, Raw, Settings, UnitSource, build, guess, read};

fn length(r: &Raw) -> f64 {
    r.paths.iter().map(|p| p.length()).sum()
}

fn codes(r: &Raw) -> Vec<&str> {
    r.warnings.iter().map(|w| w.code.as_str()).collect()
}

fn parts(r: &Raw, mm: f64) -> usize {
    build(r, &Settings { scale: mm, ops: guess(r, mm), chain: Default::default() }).parts.len()
}

fn sample(version: DxfVersion) -> CadDocument {
    let v = |x: f64, y: f64| Vector3 { x, y, z: 0.0 };
    let mut d = CadDocument::new();
    d.version = version;
    let mut plate = LwPolyline::from_points([[0.0, 0.0], [120.0, 0.0], [120.0, 80.0], [0.0, 80.0]].map(|[x, y]| Vector2 { x, y }).to_vec());
    plate.is_closed = true;
    plate.vertices[1].bulge = 0.25;
    d.add_entity(EntityType::LwPolyline(plate)).unwrap();
    d.add_entity(EntityType::Circle(Circle::from_coords(30.0, 40.0, 0.0, 12.5))).unwrap();
    d.add_entity(EntityType::Arc(Arc::from_center_radius_angles(v(80.0, 40.0), 10.0, 0.3, 2.9))).unwrap();
    // Yalnız geçiş noktası olan eğri (IA-18).
    d.add_entity(EntityType::Spline(Spline::from_fit_points([[10.0, 10.0], [25.0, 22.0], [45.0, 8.0], [60.0, 20.0]].map(|[x, y]| v(x, y)).to_vec()))).unwrap();
    d
}

#[test]
fn dwg_ve_dxf_ayni_cizimi_verir() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let doc = sample(version);
        let mut dwg = Cursor::new(Vec::new());
        DwgWriter::write_to_writer(&mut dwg, &doc).unwrap();
        let dwg = read("a.dwg", &dwg.into_inner()).unwrap();
        let dxf = read("a.dxf", &DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
        assert_eq!((dwg.paths.len(), dxf.paths.len()), (4, 4), "{version:?}");
        for (a, b) in dwg.paths.iter().zip(&dxf.paths) {
            let (a, b) = (a.flatten(1e-3), b.flatten(1e-3));
            assert_eq!(a.len(), b.len(), "{version:?}");
            assert!(a.iter().zip(&b).all(|(p, q)| snp_geom::dist(*p, *q) < 1e-6), "{version:?}");
        }
        assert!(codes(&dwg).contains(&"dwg_beta") && !codes(&dwg).contains(&"dwg_skipped"), "{:?}", codes(&dwg));
        assert_eq!(parts(&dwg, 1.0), 1);
    }
}

#[test]
fn bozuk_dwg_anlasilir_hata_verir() {
    for bytes in [&b"AC1032 bozuk"[..], b"AC1032", b"rastgele"] {
        let e = format!("{:#}", read("a.dwg", bytes).expect_err("hata beklenir"));
        assert!(e.contains("DXF"), "{e}");
    }
}

/// Çapraz başvurusu doğru, sıkıştırmasız en küçük PDF.
fn pdf(pages: &[&str], more: &str) -> Vec<u8> {
    let mut objects = vec!["<</Type/Catalog/Pages 2 0 R/OCProperties<</OCGs[3 0 R]/D<</Order[3 0 R]>>>>>>".to_owned()];
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 5 + 2 * i)).collect();
    objects.push(format!("<</Type/Pages/Count {}/Kids[{}]>>", pages.len(), kids.join(" ")));
    objects.push("<</Type/OCG/Name(KESIM)>>".into());
    objects.push("<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into());
    for (i, body) in pages.iter().enumerate() {
        objects.push(format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 300]{more}/Contents {} 0 R/Resources<</Properties<</K 3 0 R>>/Font<</F 4 0 R>>>>>>",
            6 + 2 * i
        ));
        objects.push(format!("<</Length {}>>stream\n{body}\nendstream", body.len()));
    }
    let mut out = b"%PDF-1.6\n".to_vec();
    let mut at = vec![];
    for (i, o) in objects.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj{o}endobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    at.iter().for_each(|a| out.extend(format!("{a:010} 00000 n \n").bytes()));
    out.extend(format!("trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF", objects.len() + 1).bytes());
    out
}

#[test]
fn pdf_yollari_katman_ve_renkle_okunur() {
    let first = "1 1 1 rg 0 0 400 300 re f \
        /OC /K BDC 1 0 0 RG 72 72 144 72 re S EMC \
        0 0 1 rg 0 0 1 RG 100 90 m 120 90 l 120 110 l h B \
        q 10 10 50 50 re W n 0 0 0 RG 20 20 m 200 200 l S Q \
        BT /F 12 Tf 80 80 Td (KAPAK x4) Tj ET";
    let r = read("a.pdf", &pdf(&[first, "0 0 0 RG 72 72 m 144 72 l S"], "")).unwrap();
    let style = |i: usize| &r.styles[r.paths[i].style];
    assert_eq!(r.paths.len(), 4, "{:?}", r.skipped);
    assert_eq!((style(0).layer.as_str(), style(0).color.as_str(), r.paths[0].closed), ("KESIM", "#ff0000", true));
    assert_eq!((style(1).layer.as_str(), style(1).color.as_str(), r.paths[1].closed), ("PDF", "#0000ff", true));
    // 72 pt = 25,4 mm; y yukarı; ikinci sayfa sağda.
    let b = r.paths[0].bounds();
    assert!(r.unit.source == UnitSource::Assumed && ((b[2] - b[0]) * r.unit.mm - 50.8).abs() < 1e-9 && (b[1] - 72.0).abs() < 1e-6, "{b:?}");
    assert!((r.paths[3].bounds()[0] - (400.0 + 36.0 + 72.0)).abs() < 1e-6);
    assert_eq!((r.skipped.get("TEXT"), r.skipped.get("BACKGROUND")), (Some(&1), Some(&1)));
    assert!(r.texts.iter().any(|t| t.value == "KAPAK x4" && (t.at[0] - 80.0).abs() < 1.0 && (t.at[1] - 80.0).abs() < 1.0), "{:?}", r.texts);
    assert_eq!(codes(&r), ["pdf_pages"]);
}

#[test]
fn donuk_sayfa_ve_kullanici_birimi() {
    let r = read("a.pdf", &pdf(&["0 0 0 RG 72 72 144 36 re S"], "/Rotate 90/UserUnit 2")).unwrap();
    let b = r.paths[0].bounds();
    assert!((b[2] - b[0] - 72.0).abs() < 1e-6 && (b[3] - b[1] - 288.0).abs() < 1e-6, "{b:?}");
}

#[test]
fn cizgisiz_pdf_ve_eps_anlasilir_hata_verir() {
    let e = |name: &str, b: &[u8]| read(name, b).expect_err("hata beklenir").to_string();
    assert_eq!(e("a.pdf", &pdf(&["BT /F 12 Tf 80 80 Td (yazi) Tj ET"], "")), "pdf_no_vector");
    assert_eq!(e("a.ai", b"%!PS-Adobe-3.0 EPSF-3.0\n%%Creator: Adobe Illustrator"), "ai_not_pdf");
    assert_eq!(read("a.ai", &pdf(&["0 0 0 RG 72 72 m 144 72 l S"], "")).unwrap().paths.len(), 1);
}

#[test]
fn lightburn_katman_renk_ve_kip() {
    let source = r#"<?xml version="1.0"?><LightBurnProject FormatVersion="1" MirrorX="False" MirrorY="False">
        <CutSetting type="Cut"><index Value="0"/><name Value="C00"/></CutSetting>
        <CutSetting type="Scan"><index Value="2"/><name Value="Logo"/></CutSetting>
        <CutSetting type="Tool"><index Value="30"/></CutSetting>
        <Shape Type="Rect" CutIndex="0" W="100" H="60" Cr="10"><XForm>1 0 0 1 50 30</XForm></Shape>
        <Shape Type="Ellipse" CutIndex="0" Rx="8" Ry="8"><XForm>1 0 0 1 50 30</XForm></Shape>
        <Shape Type="Rect" CutIndex="2" W="10" H="5"><XForm>1 0 0 1 20 20</XForm></Shape>
        <Shape Type="Rect" CutIndex="30" W="400" H="300"/></LightBurnProject>"#;
    let r = read("a.lbrn2", source.as_bytes()).unwrap();
    let named: Vec<_> = r.styles.iter().map(|s| (s.layer.as_str(), s.color.as_str(), s.op)).collect();
    assert_eq!(named[0], ("C00", "#000000", Some(Op::Cut)));
    assert_eq!(named[1], ("C02 Logo", "#ff0000", Some(Op::Mark)));
    assert!(r.styles[2].hidden && r.styles[2].layer == "T1");
    assert_eq!((r.unit.mm, r.unit.source), (1.0, UnitSource::File));
    // Köşesi 10 mm yuvarlak 100×60 dikdörtgen ve 16 mm delik.
    let cut: f64 = r.paths.iter().filter(|p| p.style == 0).map(|p| p.length()).sum();
    let exact = 2.0 * (80.0 + 40.0) + std::f64::consts::TAU * 18.0;
    assert!((cut - exact).abs() < 0.05, "{cut} {exact}");
    assert_eq!(parts(&r, r.unit.mm), 1);
    assert!(length(&r) > cut);
}

/// Nestbolt'un kendi örnekleri; biri bile çökertmemeli.
#[test]
fn lightburn_ornekleri() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/nestbolt/crates/core/tests/fixtures");
    for name in ["lead-group.lbrn2", "mixed-fixed.lbrn2", "open-lines.lbrn2", "roundtrip.lbrn2", "legacy.lbrn"] {
        let r = read(name, &std::fs::read(dir.join(name)).unwrap()).unwrap();
        assert!(!r.paths.is_empty() && codes(&r).contains(&"lbrn_beta"), "{name}");
    }
}

/// Üstünde firma satırı, gerçek tarih ve ondalıklı sayı hücreleri olan, ilk sayfası gizli kitap.
#[test]
fn excel_kitabi() {
    use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
    let mut book = Workbook::new();
    book.add_worksheet().set_name("Gizli").unwrap().set_hidden(true).write(0, 0, "x").unwrap();
    let s = book.add_worksheet().set_name("Parçalar").unwrap();
    s.set_active(true);
    s.write(0, 0, "ÖRNEK FİRMA").unwrap();
    for (c, h) in ["Resim No", "PARÇA ADI", "MİKTAR", "En (cm)", "Boy (cm)", "Teslim Tarihi", "Hadde Yönü"].into_iter().enumerate() {
        s.write(3, c as u16, h).unwrap();
    }
    s.write(4, 0, "R-7").unwrap();
    s.write(4, 1, "Yan sac").unwrap();
    s.write(4, 2, 12).unwrap();
    s.write(4, 3, 40.05).unwrap();
    s.write(4, 4, "12,5").unwrap();
    s.write_with_format(4, 5, ExcelDateTime::from_ymd(2027, 1, 15).unwrap(), &Format::new().set_num_format("dd.mm.yyyy")).unwrap();
    s.write(4, 6, "Boyuna").unwrap();
    let t = snp_import::table::read("liste.xlsx", &book.save_to_buffer().unwrap(), None).unwrap();
    assert_eq!((t.sheets.len(), t.sheet, t.header), (2, 1, Some(3)));
    let r = &t.read_rows(t.header, &t.map)[0];
    assert_eq!((r.line, r.code.as_str(), r.name.as_str(), r.quantity, r.due.as_str()), (5, "R-7", "Yan sac", Some(12), "2027-01-15"));
    assert!((r.width.unwrap() - 400.5).abs() < 1e-9 && (r.height.unwrap() - 125.0).abs() < 1e-9 && r.bad.is_empty(), "{r:?}");
    assert_eq!(r.turn, Some(snp_import::table::Turn::Grain));
    assert!(snp_import::table::read("a.xlsx", b"PK\x03\x04 bozuk", None).is_err());
}
