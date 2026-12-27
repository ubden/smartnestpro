//! Belgeler uçtan uca: her çıktı biçimi, teknik resim düzenleme, etiket, eksik antet.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};
use snp_app::{App, Config, Tools};

struct Shop {
    app: App,
    dir: PathBuf,
}

const BRACKET: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="120mm" viewBox="0 0 200 120"><g fill="none" stroke="red">
<path d="M0 0h200v120h-200z"/><circle cx="20" cy="20" r="5"/><circle cx="180" cy="20" r="5"/><circle cx="20" cy="100" r="5"/><circle cx="180" cy="100" r="5"/></g></svg>"#;

impl Shop {
    /// 12 braket; plaka 1000 × 500.
    fn new(name: &str) -> Self {
        let me = std::env::current_exe().unwrap();
        let exe = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
        let exe = me.ancestors().map(|d| d.join("examples").join(&exe)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş");
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("belge-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let s = Self { app: App::new(Config { exe, tools: Tools::default(), data: dir.join("veri") }).unwrap(), dir };
        let file = s.dir.join("Bağlantı braketi.svg");
        std::fs::write(&file, BRACKET).unwrap();
        let added = s.call("files.add", json!({ "paths": [file] }));
        let id = added["view"]["parts"][0]["id"].clone();
        let tag = json!({ "code": "BR/14", "revision": "A", "customer": "Güneş İnşaat", "order": "SİP-1", "next_op": "Büküm" });
        s.call("part.set", json!({ "ids": [id], "quantity": 12, "tag": tag }));
        s.call("project.set", json!({ "name": "Ağır raf", "material": "Çelik", "grade": "S235JR", "thickness": 3.0 }));
        s.call("plates.set", json!({ "plates": [{ "id": 0, "name": "", "width": 1000.0, "height": 500.0, "count": null }] }));
        s.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 8.0, "seconds": 1.0 } }));
        s
    }

    fn call(&self, name: &str, a: Value) -> Value {
        self.app.call(name, a).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn fails(&self, name: &str, a: Value) -> String {
        self.app.call(name, a).expect_err(name)["code"].as_str().unwrap_or_default().to_owned()
    }

    fn nest(&self) -> Value {
        self.call("nest.start", json!({}));
        let t = Instant::now();
        loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                assert_eq!(p["search"]["failed"], Value::Null);
                return p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn part(&self) -> Value {
        self.call("project.get", json!({}))["parts"][0]["id"].clone()
    }

    /// (dosya adı eki, uzantı, içerik)
    fn files(&self, a: Value) -> Vec<(String, String, Vec<u8>)> {
        let out = self.call("export", a);
        let text = |v: &Value| v.as_str().unwrap().to_owned();
        out["files"].as_array().unwrap().iter().map(|f| (text(&f["suffix"]), text(&f["ext"]), BASE64.decode(text(&f["data"])).unwrap())).collect()
    }

    fn sign(&self) {
        self.call("company.set", json!({ "company": { "name": "Çağdaş Şase", "drawn_by": "Işıl", "approved_by": "Ğ. İnce" } }));
    }
}

#[test]
fn her_bicim_yazilir() {
    let s = Shop::new("bicim");
    // Yerleşim olmadan yalnız plakaya bağlı olmayan belgeler çıkar.
    assert_eq!(s.fails("export", json!({ "format": "report" })), "NoResult");
    for format in ["list_pdf", "labels", "drawings", "part_dxf"] {
        assert_eq!(s.files(json!({ "format": format })).len(), 1, "{format}");
    }
    let v = s.nest();
    assert_eq!(v["result"]["layout"]["sheets"].as_array().unwrap().len(), 1);
    for (format, ext, head) in [
        ("dxf", "dxf", &b"0"[..]),
        ("svg", "svg", b"<?xml"),
        ("png", "png", b"\x89PNG"),
        ("report", "pdf", b"%PDF"),
        ("full_size", "pdf", b"%PDF"),
        ("list_pdf", "pdf", b"%PDF"),
        ("list_xlsx", "xlsx", b"PK"),
        ("list_csv", "csv", b"\xef\xbb\xbf"),
        ("drawings", "pdf", b"%PDF"),
        ("drawings_png", "png", b"\x89PNG"),
        ("part_dxf", "dxf", b"0"),
        ("labels", "pdf", b"%PDF"),
        ("zpl", "zpl", b"^XA"),
    ] {
        let out = s.files(json!({ "format": format, "date": "2026-12-26" }));
        assert_eq!((out.len(), out[0].0.as_str(), out[0].1.as_str()), (1, "", ext), "{format}");
        assert!(out[0].2.trim_ascii_start().starts_with(head), "{format}: {:?}", String::from_utf8_lossy(&out[0].2[..20]));
    }
    assert_eq!(s.files(json!({ "format": "labels_png" })).len(), 12, "her parçaya bir etiket");
    let csv = String::from_utf8(s.files(json!({ "format": "list_csv" }))[0].2.clone()).unwrap();
    assert!(csv.contains("Güneş İnşaat") && csv.contains(";12;12;"), "{csv}");
}

#[test]
fn teknik_resim_projeye_kaydedilir() {
    let s = Shop::new("resim");
    let part = s.part();
    let draw = |a: Value| s.call("doc.drawing", a);
    let d = draw(json!({ "part": part, "date": "2026-12-26" }));
    assert_eq!((d["saved"].as_bool(), d["auto"]["number"].as_str(), d["auto"]["title"].as_str()), (Some(false), Some("BR/14"), Some("Bağlantı braketi")));
    assert!(d["labels"].as_array().unwrap().iter().any(|l| l == "4× Ø10"), "{}", d["labels"]);
    assert_eq!(d["missing"], json!(["owner", "approved_by", "drawn_by"]));
    // Yoğunluk malzeme listesinden: 200 × 120 × 3 mm çelik, dört Ø10 delik.
    let list = String::from_utf8(s.files(json!({ "format": "list_csv" }))[0].2.clone()).unwrap();
    assert!(list.contains(";0,558;"), "{list}");

    // Genel boy ölçüsü gizlenir, kâğıt değişir; ikinci kayıt aynı geri alma adımındadır.
    let mut sheet = d["sheet"].clone();
    let mut dim = d["dims"].as_array().unwrap().iter().find(|x| x["id"] == "h").unwrap().clone();
    (dim["hidden"], sheet["paper"]) = (json!(true), json!("a3"));
    sheet["dims"] = json!([dim]);
    let steps = s.call("project.get", json!({}))["undo"].as_u64().unwrap();
    s.call("doc.drawing.save", json!({ "part": part, "sheet": sheet, "first": true }));
    sheet["title"]["department"] = json!("Üretim");
    let v = s.call("doc.drawing.save", json!({ "part": part, "sheet": sheet, "first": false }));
    assert_eq!((v["undo"].as_u64(), v["dirty"].as_bool()), (Some(steps + 1), Some(true)));
    let file = s.dir.join("iş.snest");
    s.call("project.save", json!({ "path": file }));
    s.call("project.new", json!({}));
    s.call("project.open", json!({ "path": file }));
    let d = draw(json!({ "part": part, "date": "2026-12-26" }));
    let h = d["dims"].as_array().unwrap().iter().find(|x| x["id"] == "h").unwrap();
    assert_eq!((d["saved"].as_bool(), h["hidden"].as_bool(), d["pages"][0]["width"].as_f64()), (Some(true), Some(true), Some(420.0)));
    assert_eq!(d["sheet"]["title"]["department"], "Üretim");
    s.call("doc.drawing.save", json!({ "part": part, "sheet": null }));
    let d = draw(json!({ "part": part, "date": "2026-12-26" }));
    assert_eq!((d["saved"].as_bool(), d["sheet"]["paper"].as_str()), (Some(false), Some("a3")), "son kâğıt yeni resmin başlangıcı");
    assert_eq!(s.fails("doc.drawing", json!({ "part": 999, "date": "" })), "NotFound");
    assert_eq!(s.fails("doc.drawing.save", json!({ "part": 999, "sheet": null })), "NotFound");
}

/// Kesim listesindeki süre ayardaki hızla ve delme süresiyle hesaplanır, senaryonunkiyle tutar.
#[test]
fn sure_ayardaki_hizla_hesaplanir() {
    let s = Shop::new("sure");
    s.nest();
    let minutes = || {
        let csv = String::from_utf8(s.files(json!({ "format": "list_csv", "date": "2026-12-26" }))[0].2.clone()).unwrap();
        let rows: Vec<Vec<&str>> = csv.trim_start_matches('\u{feff}').lines().map(|l| l.split(';').collect()).collect();
        let c = rows[0].iter().position(|h| h.contains("Tahmini süre")).unwrap_or_else(|| panic!("{csv}"));
        rows[1][c].replace(',', ".").parse::<f64>().unwrap()
    };
    let slow = minutes();
    // Braketin kesimi 640 mm çevre ve dört ø10 delik: 8 kesintisiz bölüm, 5 delme. Her bölümde
    // ivme payı v/a; ivme 2000 mm/s², kafanın kalkıp inmesi 0,3 sn.
    let hand = |speed: f64, pierce: f64| {
        let v = speed / 60.0;
        ((640.0 + 40.0 * std::f64::consts::PI) / v + 8.0 * v / 2000.0 + 5.0 * (pierce + 0.3)) / 60.0
    };
    assert!((slow - hand(3000.0, 0.8)).abs() < 0.006, "{slow} yerine {}", hand(3000.0, 0.8));
    let mut settings = s.call("boot", json!({}))["settings"].clone();
    settings["process"]["speed"] = json!(6000.0);
    settings["process"]["pierce"] = json!(0.4);
    s.call("settings.set", json!({ "settings": settings }));
    assert!((minutes() - hand(6000.0, 0.4)).abs() < 0.006, "{} yerine {}", minutes(), hand(6000.0, 0.4));
}

#[test]
fn eksik_antetle_resim_yazilmaz() {
    let s = Shop::new("antet");
    let out = s.dir.join("resim.pdf");
    let a = json!({ "format": "drawings", "date": "2026-12-26", "path": out });
    assert!(s.files(json!({ "format": "drawings", "date": "2026-12-26" }))[0].2.starts_with(b"%PDF"), "önizleme eksikle de görünür");
    assert_eq!(s.fails("export", a.clone()), "TitleFields");
    assert!(!out.exists());
    s.sign();
    s.call("export", a);
    assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF"));
}

#[test]
fn etiket_hatalari_ve_ayarlari() {
    let s = Shop::new("etiket");
    let mut label = s.call("doc.meta", json!({}))["label"].clone();
    let zpl = |label: &Value| s.files(json!({ "format": "zpl", "label": label, "date": "2026-12-26" }));
    label["each"] = json!("part");
    label["copies"] = json!(3);
    let text = String::from_utf8(zpl(&label)[0].2.clone()).unwrap();
    assert_eq!(text.matches("^XA").count(), 3);
    // Kod yalnız kimlik taşır.
    assert!(text.contains("^BQ") && !text.contains("Güneş") && !text.contains("SİP"));
    label["design"]["lines"][0]["text"] = json!("{no} {fiyat}");
    assert_eq!(s.fails("export", json!({ "format": "labels", "label": label })), "LabelField");
    label["design"]["lines"][0]["text"] = json!("{no}");
    label["design"]["size"] = json!([2.0, 5.0]);
    assert_eq!(s.fails("export", json!({ "format": "labels", "label": label })), "BadNumber");
    label["design"]["size"] = json!([70.0, 40.0]);
    // Önizleme ayarı değiştirmez, gerçek çıktı saklar.
    s.files(json!({ "format": "labels", "label": label }));
    assert_eq!(s.call("doc.meta", json!({}))["label"]["copies"], 1);
    s.files(json!({ "format": "labels", "label": label, "final": true }));
    assert_eq!(s.call("doc.meta", json!({}))["label"], label);
    label["design"]["code"] = json!("code128");
    label["design"]["code_text"] = json!("{no}");
    assert_eq!(s.files(json!({ "format": "labels", "label": label })).len(), 1);
    s.call("part.set", json!({ "ids": [s.part()], "tag": { "code": "ŞB-1" } }));
    assert_eq!(s.fails("export", json!({ "format": "labels", "label": label })), "LabelCode", "Code 128 Türkçe harf taşımaz");
    label["design"]["code_text"] = json!("{musteri}");
    assert_eq!(s.fails("export", json!({ "format": "labels", "label": label })), "LabelField", "kod müşteri adı taşımaz");
}

#[test]
fn yayimlanmis_plaka_foyde_once_gelir() {
    let s = Shop::new("yayin");
    s.call("part.set", json!({ "ids": [s.part()], "quantity": 20 }));
    let v = s.nest();
    let sheets = v["result"]["layout"]["sheets"].as_array().unwrap().clone();
    assert_eq!(sheets.len(), 2);
    let v = s.call("sheet.release", json!({ "sheets": [sheets[0]["id"]], "date": "2026-12-26" }));
    let number = v["released"][0]["number"].as_str().unwrap().to_owned();
    let out = s.files(json!({ "format": "dxf", "separate": true }));
    assert_eq!(out.iter().map(|f| f.0.clone()).collect::<Vec<_>>(), [format!("-{number}"), "-1".to_owned()]);
    assert_eq!(s.files(json!({ "format": "report", "separate": true })).len(), 2);
    assert_eq!(s.files(json!({ "format": "dxf", "separate": true, "sheets": [1] })).len(), 1);
    assert_eq!(s.fails("export", json!({ "format": "dxf", "sheets": [7] })), "NotFound");
    let csv = String::from_utf8(s.files(json!({ "format": "list_csv" }))[0].2.clone()).unwrap();
    assert!(csv.contains(";20;20;"), "istenen ve yerleşen, yayımlananla birlikte: {csv}");
    // Yalnız ikinci plakanın etiketleri; sayaç işin bütününe göre sürer.
    let mut label = s.call("doc.meta", json!({}))["label"].clone();
    let zpl = |label: &Value, sheets: Value| String::from_utf8(s.files(json!({ "format": "zpl", "label": label, "sheets": sheets }))[0].2.clone()).unwrap();
    let first = v["released"][0]["placements"].as_array().unwrap().len();
    let count = |z: &str| z.matches("^XA").count();
    let (one, two) = (zpl(&label, json!([0])), zpl(&label, json!([1])));
    assert_eq!((count(&one), count(&two), count(&zpl(&label, json!([])))), (first, 20 - first, 20));
    let last = |z: &str| z.contains("-20^FS");
    assert_eq!((last(&one), last(&two)), (false, true), "{two}");
    label["each"] = json!("part");
    assert_eq!((count(&zpl(&label, json!([1]))), s.fails("export", json!({ "format": "labels", "sheets": [5] })).as_str()), (1, "NotFound"));
    // Hepsi yayımlanınca yerleşim boşalır, belgeler yine çıkar.
    s.call("sheet.release", json!({ "sheets": [sheets[1]["id"]], "date": "2026-12-26" }));
    assert_eq!(s.files(json!({ "format": "svg" })).len(), 2);
}

#[test]
fn program_numarasi_kaliptan_uretilir() {
    let s = Shop::new("numara");
    s.call("company.set", json!({ "company": { "name": "Ş", "number_pattern": "TR-{yil}-{0000}" } }));
    let next = |date: &str| s.call("doc.number", json!({ "date": date }));
    assert_eq!([next("2026-12-26"), next("2026-12-31"), next("2027-01-02")], [json!("TR-2026-0001"), json!("TR-2026-0002"), json!("TR-2027-0001")]);
}
