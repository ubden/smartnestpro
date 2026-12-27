//! Uçtan uca: dosya → parça → yerleşim → çıktı → kayıt.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use snp_app::{App, Config, Tools, project};

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş")
}

fn app(name: &str) -> (App, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    (App::new(Config { exe: worker(), tools: Tools::vendor(), data: dir.join("veri") }).unwrap(), dir)
}

const PLATE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="100mm" viewBox="0 0 200 100"><g fill="none" stroke="red">
<path d="M0 0h200v60h-100v40h-100z"/><circle cx="50" cy="50" r="20"/></g></svg>"#;

fn write(dir: &Path, name: &str, text: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn wait(app: &App) -> Value {
    let t = Instant::now();
    loop {
        let p = app.call("nest.poll", json!({ "since": 0 })).unwrap();
        if p["search"]["running"] == false {
            assert_eq!(p["search"]["failed"], Value::Null, "{}", p["search"]);
            return p["view"].clone();
        }
        assert!(t.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn setup(name: &str, quantity: u32) -> (App, PathBuf, Value) {
    let (app, dir) = app(name);
    let file = write(&dir, "köşe (3 adet).svg", PLATE);
    let added = app.call("files.add", json!({ "paths": [file] })).unwrap();
    assert_eq!(added["errors"], json!([]));
    let v = &added["view"];
    assert_eq!((v["parts"][0]["name"].as_str(), v["parts"][0]["quantity"].as_u64(), v["parts"][0]["holes"].as_u64()), (Some("köşe"), Some(3), Some(1)));
    app.call("part.set", json!({ "ids": [v["parts"][0]["id"]], "quantity": quantity })).unwrap();
    app.call("plates.set", json!({ "plates": [{ "id": 0, "name": "", "width": 1000.0, "height": 500.0, "count": null }] })).unwrap();
    let v = app.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 8.0, "seconds": 2.0 } })).unwrap();
    (app, dir, v)
}

#[test]
fn dosyadan_ciktiya_ve_kayda() {
    let (app, dir, _) = setup("akis", 30);
    app.call("nest.start", json!({})).unwrap();
    let v = wait(&app);
    let r = &v["result"];
    assert_eq!((r["metrics"]["placed_parts"].as_u64(), v["stale"].as_bool()), (Some(30), Some(false)));
    let out = dir.join("çıktı.dxf");
    app.call("export", json!({ "format": "dxf", "path": out })).unwrap();
    let raw = snp_import::read("a.dxf", &std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(raw.paths.iter().filter(|p| raw.styles[p.style].layer == "CUT").count(), 60);
    let pdf = app.call("export", json!({ "format": "report", "date": "2026-12-26" })).unwrap();
    assert!(pdf["files"][0]["data"].as_str().unwrap().starts_with("JVBERi"));

    // Kaydet, değiştir, geri al, yeniden aç: aynı proje.
    let file = dir.join("iş.snest");
    let saved = app.call("project.save", json!({ "path": file })).unwrap();
    assert_eq!(saved["dirty"], false);
    let changed = app.call("nest.set", json!({ "nest": { "gap": 6.0, "edge": 8.0, "seconds": 2.0 } })).unwrap();
    assert_eq!((changed["stale"].as_bool(), changed["dirty"].as_bool()), (Some(true), Some(true)));
    let e = app.call("export", json!({ "format": "dxf", "path": out })).unwrap_err();
    assert_eq!(e["code"], "Stale");
    assert_eq!(app.call("undo", json!({})).unwrap()["stale"], false);
    let opened = app.call("project.open", json!({ "path": file })).unwrap();
    for k in ["name", "files", "parts", "plates", "result", "stale"] {
        assert_eq!(opened[k], saved[k], "{k}");
    }
}

#[test]
fn iptal_hizli_ve_devam_sonucu_kotulestirmez() {
    let (app, _dir, _) = setup("iptal", 40);
    app.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 8.0, "seconds": 60.0 } })).unwrap();
    app.call("nest.start", json!({})).unwrap();
    while app.call("project.get", json!({})).unwrap()["result"].is_null() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let t = Instant::now();
    app.call("nest.stop", json!({})).unwrap();
    let v = wait(&app);
    assert!(t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
    let before = v["result"]["metrics"]["material_area"].as_f64().unwrap();
    app.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 8.0, "seconds": 1.0 } })).unwrap();
    app.call("nest.start", json!({})).unwrap();
    assert!(wait(&app)["result"]["metrics"]["material_area"].as_f64().unwrap() <= before);
}

#[test]
fn sigmayan_parca_ve_bozuk_dosya_digerlerini_durdurmaz() {
    let (app, dir, _) = setup("sigmaz", 2);
    let long = r#"<svg xmlns="http://www.w3.org/2000/svg" width="600mm" height="495mm" viewBox="0 0 600 495"><path stroke="red" fill="none" d="M0 0h400v900h-400z"/></svg>"#;
    let files = [write(&dir, "uzun.svg", long), write(&dir, "bozuk.dxf", "bu bir dxf değil"), dir.join("yok.dxf").to_string_lossy().into_owned()];
    let added = app.call("files.add", json!({ "paths": files })).unwrap();
    assert_eq!((added["added"].as_array().unwrap().len(), added["errors"].as_array().unwrap().len()), (1, 2), "{added}");
    // 400 × 900 parça 1000 × 500 plakaya döndürülünce sığar, sabitken plaka çevrilirse sığar.
    let id = added["view"]["parts"][1]["id"].clone();
    assert_eq!(added["view"]["blocked"], json!([]));
    let v = app.call("part.set", json!({ "ids": [id], "rule": { "rotation": { "kind": "fixed" }, "mirror": false } })).unwrap();
    assert_eq!((v["blocked"][0]["part"].clone(), v["blocked"][0]["turned"].as_bool()), (id, Some(true)));
    app.call("nest.start", json!({})).unwrap();
    assert_eq!(wait(&app)["result"]["metrics"]["placed_parts"], 2);
}

#[test]
fn olcek_onarim_ve_ayar_sinirlari() {
    let (app, _dir, v) = setup("olcek", 5);
    let mut s = v["files"][0]["settings"].clone();
    s["scale"] = json!(s["scale"].as_f64().unwrap() * 25.4);
    let v = app.call("file.set", json!({ "id": v["files"][0]["id"], "settings": s })).unwrap();
    assert!((v["files"][0]["size"][0].as_f64().unwrap() - 5080.0).abs() < 0.01);
    // Adet elle girilmişti; ölçek değişince kaybolmaz.
    assert_eq!(v["parts"][0]["quantity"], 5);
    assert_eq!(app.call("nest.start", json!({})).unwrap_err()["code"], "NothingFits");
    for bad in [json!(-1.0), json!(null), json!("5")] {
        assert!(app.call("nest.set", json!({ "nest": { "gap": bad } })).is_err());
    }
    let e = app.call("project.open", json!({ "path": "yok.snest" })).unwrap_err();
    assert_eq!(e["code"], "OpenFailed");
}

#[test]
fn kurtarma_dosyasi_zorla_kapatmadan_sonra_acilir() {
    let (first, dir, v) = setup("kurtarma", 7);
    let t = Instant::now();
    let file = dir.join("veri/kurtarma.snest");
    while project::open(&file).ok().is_none_or(|p| p.nest.gap != 4.0) {
        assert!(t.elapsed() < Duration::from_secs(5), "5 saniyede kaydedilmedi");
        std::thread::sleep(Duration::from_millis(50));
    }
    // Kapatma çağrılmadan yeni oturum: çökme sonrası gibi.
    let again = App::new(Config { exe: worker(), tools: Tools::default(), data: dir.join("veri") }).unwrap();
    assert_eq!(again.call("boot", json!({})).unwrap()["recovery"], true);
    let r = again.call("project.recover", json!({})).unwrap();
    assert_eq!((&r["parts"], r["dirty"].as_bool()), (&v["parts"], Some(true)));
    first.close();
    assert!(!file.exists());
}

#[test]
fn cizim_ayrintisi_ve_oturum_ici_yenileme() {
    let (app, dir, v) = setup("ayrinti", 2);
    let d = app.call("file.drawing", json!({ "id": v["files"][0]["id"] })).unwrap();
    assert_eq!((d["raw"].as_array().unwrap().len(), d["parts"].as_array().unwrap().len()), (2, 1));
    assert_eq!(d["parts"][0].as_array().unwrap().len(), 2, "dış çizgi ve delik");
    // Kurtarma dosyası yazılmış olsa da aynı oturumda pencere yenilenince sorulmaz.
    let file = dir.join("veri/kurtarma.snest");
    while !file.is_file() {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(app.call("boot", json!({})).unwrap()["recovery"], false);
    app.call("close", json!({})).unwrap();
    assert!(!file.exists());
}

/// Dip dibe duran yuvarlak parçalar: son denetim sonucu geciktirmemeli.
#[test]
fn yuvarlak_parcalarda_ilk_sonuc_gecikmez() {
    let (app, dir) = app("yuvarlak");
    let ring = r#"<svg xmlns="http://www.w3.org/2000/svg" width="260mm" height="260mm" viewBox="0 0 260 260"><g fill="none" stroke="red"><circle cx="130" cy="130" r="130"/><circle cx="130" cy="130" r="60"/><circle cx="130" cy="30" r="10"/><circle cx="130" cy="230" r="10"/></g></svg>"#;
    let file = write(&dir, "flanş x150.svg", ring);
    app.call("files.add", json!({ "paths": [file] })).unwrap();
    app.call("nest.set", json!({ "nest": { "gap": 5.0, "edge": 10.0, "seconds": 20.0 } })).unwrap();
    app.call("nest.start", json!({})).unwrap();
    let t = Instant::now();
    while app.call("project.get", json!({})).unwrap()["result"].is_null() {
        assert!(t.elapsed() < Duration::from_secs(8), "ilk sonuç gecikti");
        std::thread::sleep(Duration::from_millis(30));
    }
    println!("ilk sonuç {:?}", t.elapsed());
    app.call("nest.stop", json!({})).unwrap();
}
