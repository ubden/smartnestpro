//! Faz 4 kapısı: gerçek motorun yerleşimi takım yoluna, oradan makine koduna gider; kod geri okunur.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};
use snp_app::{App, Config, Tools};

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş")
}

struct Shop(App, PathBuf);

impl Shop {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cam-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let tools = Tools { saw: None, ..Tools::vendor() };
        Self(App::new(Config { exe: worker(), tools, data: dir.join("veri") }).unwrap(), dir)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.0.call(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    /// Hatanın kodu.
    fn refused(&self, name: &str, args: Value) -> String {
        let e = self.0.call(name, args).expect_err("hata bekleniyordu");
        e["code"].as_str().unwrap_or_else(|| panic!("beklenmeyen hata: {e}")).to_owned()
    }

    fn settings(&self, change: impl FnOnce(&mut Value)) {
        let mut s = self.call("boot", json!({}))["settings"].clone();
        change(&mut s);
        self.call("settings.set", json!({ "settings": s }));
    }

    fn sector(&self, sector: &str, machine: &str) {
        let s = self.call("boot", json!({}))["settings"].clone();
        let s = self.call("sector.apply", json!({ "settings": s, "sector": sector, "machine": machine }));
        self.call("settings.set", json!({ "settings": s }));
    }

    fn nest(&self, change: impl FnOnce(&mut Value)) {
        let mut n = self.call("project.get", json!({}))["nest"].clone();
        change(&mut n);
        self.call("nest.set", json!({ "nest": n }));
    }

    fn solve(&self) -> Value {
        self.call("nest.start", json!({}));
        let t = Instant::now();
        loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                assert_eq!(p["search"]["failed"], Value::Null, "{}", p["search"]);
                return p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(120), "{}", p["search"]);
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// Yerleşimin bütün plakaları.
    fn paths(&self, view: &Value) -> Vec<Value> {
        let sheets = view["result"]["layout"]["sheets"].as_array().unwrap();
        sheets.iter().map(|s| self.call("cam.path", json!({ "sheet": s["id"] }))).collect()
    }

    /// `SNP_CAM` klasörüne yolu, kodları ve DXF'i yazar: `tools/denetim/gkod.py` bunları bizim kodumuz olmadan karşılaştırır.
    fn keep(&self, view: &Value, paths: &[Value], codes: &[(String, Vec<String>)]) {
        let Some(dir) = std::env::var_os("SNP_CAM") else { return };
        let dir = Path::new(&dir).join(self.1.file_name().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("yol.json"), json!({ "view": view, "paths": paths }).to_string()).unwrap();
        self.call("export", json!({ "format": "dxf", "path": dir.join("plaka.dxf"), "separate": true }));
        for (post, list) in codes {
            for (i, code) in list.iter().enumerate() {
                std::fs::write(dir.join(format!("{post}-{}.nc", i + 1)), code).unwrap();
            }
        }
    }

    /// Önizleme: dosya yazmadan kod.
    fn code(&self, post: &str) -> Vec<String> {
        let r = self.call("export", json!({ "format": "nc", "post": post, "date": "2026-12-26" }));
        let text = |f: &Value| String::from_utf8(BASE64.decode(f["data"].as_str().unwrap()).unwrap()).unwrap();
        r["files"].as_array().unwrap().iter().map(text).collect()
    }
}

fn sum(v: &Value, i: usize) -> f64 {
    v["steps"].as_array().unwrap().iter().map(|s| s["time"][i].as_f64().unwrap()).sum()
}

/// Bir sektörün örneği: yol çıkar, dosyayı durduran sorun yoktur, uygun her post'un kodu geri okunur.
fn whole(shop: &Shop, sector: &str, machine: &str, sample: &str, change: impl FnOnce(&mut Value)) -> Value {
    shop.sector(sector, machine);
    shop.call("sample.open", json!({ "sample": sample }));
    shop.nest(|n| {
        n["seconds"] = 4.into();
        change(n);
    });
    let v = shop.solve();
    let t = Instant::now();
    let paths = shop.paths(&v);
    let took = t.elapsed();
    for p in &paths {
        let all: Vec<String> =
            p["problems"].as_array().unwrap().iter().map(|x| format!("{} ×{} ({:.2})", x["issue"], x["count"], x["size"].as_f64().unwrap())).collect();
        println!(
            "{sector}/{machine}/{sample} plaka {}: {} kesim, {:.1} dk, {all:?}",
            p["sheet"],
            p["steps"].as_array().unwrap().len(),
            p["seconds"].as_f64().unwrap() / 60.0
        );
        assert_eq!(p["stopped"], false, "{}", p["problems"]);
    }
    println!("  yol {took:?}");
    let meta = shop.call("cam.meta", json!({}));
    assert_eq!(meta["broken"], json!([]));
    let process = meta["process"].clone();
    let fit: Vec<String> = meta["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["meta"]["processes"].as_array().unwrap().contains(&process))
        .map(|p| p["key"].as_str().unwrap().to_owned())
        .collect();
    assert!(!fit.is_empty() && fit.contains(&meta["post"].as_str().unwrap().to_owned()), "{fit:?}");
    let mut codes = vec![];
    for post in &fit {
        let code = shop.code(post);
        println!("  {post}: {} dosya, {} satır", code.len(), code.iter().map(|c| c.lines().count()).sum::<usize>());
        assert_eq!(code.len(), paths.len());
        assert!(code.iter().all(|c| c.is_ascii() && c.contains("SmartNestPro") && c.contains("DIKKAT")), "{}", &code[0][..600.min(code[0].len())]);
        codes.push((post.clone(), code));
    }
    shop.keep(&v, &paths, &codes);
    // Maliyetteki süre, yolun süresidir.
    let c = shop.call("cost.get", json!({}));
    let cut: f64 = paths.iter().map(|p| p["work"]["cut"].as_f64().unwrap()).sum();
    let pierces: u64 = paths.iter().map(|p| p["work"]["pierces"].as_u64().unwrap()).sum();
    assert!((c["cost"]["cut"].as_f64().unwrap() - cut).abs() < 0.01, "{} {cut}", c["cost"]["cut"]);
    assert_eq!(c["cost"]["pierces"], pierces);
    let time: f64 = paths.iter().map(|p| p["seconds"].as_f64().unwrap()).sum();
    let load = c["cost"]["time"].as_array().unwrap().iter().find(|l| l["id"] == "load").map_or(0.0, |l| l["seconds"].as_f64().unwrap());
    assert!((c["cost"]["seconds"].as_f64().unwrap() - load - time).abs() < 0.01);
    assert!((time - (0..3).map(|i| paths.iter().map(|p| sum(p, i)).sum::<f64>()).sum::<f64>()).abs() < 0.01);
    v
}

#[test]
fn lazer_ornegi_koda_gider_ve_ilk_kullanim_onay_ister() {
    let s = Shop::new("lazer");
    whole(&s, "metal", "laser", "metal", |_| {});
    let path = s.1.join("is.nc");
    let ask = |more: Value| {
        let mut a = json!({ "format": "nc", "post": "iso", "path": path, "date": "2026-12-26" });
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        a
    };
    assert_eq!(s.refused("export", ask(json!({}))), "CamFirst");
    assert_eq!(std::fs::read_dir(&s.1).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("is")).count(), 0);
    let r = s.call("export", ask(json!({ "accept": true })));
    let written = r["written"].as_array().unwrap();
    assert!(!written.is_empty() && written.iter().all(|f| Path::new(f.as_str().unwrap()).is_file()));
    assert_eq!(r["cam"]["sheets"].as_array().unwrap().len(), written.len());
    // Onay bu makine ve post içindir; başka post yine sorar.
    s.call("export", ask(json!({})));
    assert_eq!(s.refused("export", ask(json!({ "post": "grbl" }))), "CamFirst");
    assert_eq!(s.refused("export", ask(json!({ "post": "edge" }))), "PostUnfit");
    assert_eq!(s.refused("export", ask(json!({ "post": "yok" }))), "PostMissing");
    // Makinede deneme kaydı uyarının yerine geçer ve durumu değiştirir.
    let post = |key: &str| s.call("cam.meta", json!({}))["posts"].as_array().unwrap().iter().find(|p| p["key"] == key).unwrap().clone();
    let mark = post("iso")["mark"].clone();
    s.settings(|v| v["cam"]["verified"] = json!([{ "mark": mark, "post": "iso", "model": "Deneme makinesi", "date": "2026-12-26", "person": "Usta" }]));
    let code = &s.code("iso")[0];
    assert!(code.contains("Deneme makinesi") && !code.contains("DIKKAT"), "{}", &code[..400]);
    let state = |key: &str| s.call("cam.meta", json!({}))["posts"].as_array().unwrap().iter().find(|p| p["key"] == key).unwrap()["status"].clone();
    assert_eq!((state("iso"), state("grbl")), (json!("verified"), json!("simulated")));
    // Lazerde denenmiş olmak frezede denenmiş olmak değildir.
    s.settings(|v| v["machine"] = "router".into());
    assert_eq!((state("iso"), post("iso")["approved"].clone()), (json!("simulated"), json!(false)));
}

#[test]
fn plazma_ornegi_koda_gider() {
    let s = Shop::new("plazma");
    whole(&s, "metal", "plasma", "machine", |_| {});
    let code = &s.code("qtplasmac")[0];
    assert!(code.contains("M3 $0 S1") && code.contains("M5 $0"));
}

#[test]
fn freze_ornegi_koda_gider_ve_dar_aralik_durdurur() {
    let s = Shop::new("freze");
    whole(&s, "sign", "router", "sign", |n| n["gap"] = 10.into());
    // 6 mm takım 3 mm aralığa sığmaz: yol komşu parçaya girer, dosya verilmez.
    s.nest(|n| n["gap"] = 3.into());
    let v = s.solve();
    assert!(s.paths(&v).iter().any(|p| p["stopped"] == true));
    assert_eq!(s.refused("export", json!({ "format": "nc" })), "CamGouge");
    // Aynı aralık 3 mm takımla kesilir.
    s.settings(|v| v["cam"]["kerf"] = json!(2.9));
    assert!(s.paths(&v).iter().all(|p| p["stopped"] == false), "{:?}", s.paths(&v).iter().map(|p| p["problems"].clone()).collect::<Vec<_>>());
    assert!(!s.code("grbl").is_empty());
}

#[test]
fn bicak_ornegi_koda_gider_testerenin_yolu_yoktur() {
    let s = Shop::new("bicak");
    whole(&s, "textile", "knife", "textile", |_| {});
    s.sector("wood", "saw");
    assert_eq!(s.call("cam.meta", json!({})), Value::Null);
    assert_eq!(s.refused("export", json!({ "format": "nc" })), "CamNone");
}

#[test]
fn degistirilmis_post_yanlis_yazarsa_dosya_verilmez() {
    let s = Shop::new("post");
    s.sector("metal", "laser");
    let r = s.call("cam.post.copy", json!({ "post": "grbl" }));
    let (key, file) = (r["key"].as_str().unwrap().to_owned(), PathBuf::from(r["path"].as_str().unwrap()));
    s.call("sample.open", json!({ "sample": "metal" }));
    s.nest(|n| n["seconds"] = 1.into());
    s.solve();
    assert!(!s.code(&key).is_empty());
    let state = |key: &str| s.call("cam.meta", json!({}))["posts"].as_array().unwrap().iter().find(|p| p["key"] == key).map(|p| p["status"].clone());
    assert_eq!(state(&key), Some(json!("community")));
    let text = std::fs::read_to_string(&file).unwrap();
    // Onay post'un içeriğine bağlıdır: değiştirilen post yeniden sorar.
    let save = |more: Value| {
        let mut a = json!({ "format": "nc", "post": key, "path": s.1.join("is.nc"), "date": "2026-12-26" });
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        a
    };
    s.call("export", save(json!({ "accept": true })));
    s.call("export", save(json!({})));
    std::fs::write(&file, format!("{text}\n// değişti\n")).unwrap();
    assert_eq!(s.refused("export", save(json!({}))), "CamFirst");
    // Kesim noktasını kaydıran, yayı ters döndüren veya ışını açık bırakan post çalışır ama kodu yolla aynı değildir.
    let faults = [
        "spec.line = (p, s, v) => basic.line([p[0] + 0.2, p[1]], s, v)",
        "spec.arc = (p, c, ccw, s, v) => basic.arc(p, c, !ccw, s, v)",
        "spec.off = () => {}",
        "spec.line = (p, s, v) => basic.line(p, s, v * 2)",
    ];
    for fault in faults {
        std::fs::write(&file, format!("{text}\n{fault};\n")).unwrap();
        assert_eq!(s.refused("export", json!({ "format": "nc", "post": key })), "CamFault", "{fault}");
    }
    std::fs::write(&file, "bu javascript değil {").unwrap();
    assert_eq!(state(&key), None);
    assert_eq!(s.call("cam.meta", json!({}))["broken"][0]["key"], key.as_str());
    assert_eq!(s.refused("export", json!({ "format": "nc", "post": key })), "PostFailed");
    // Motorun süre denetimine uğramayan yerleşik işlev bile uygulamayı bekletmez: süreç kapatılır.
    std::fs::write(&file, "[].join.call({ length: 2 ** 53 - 1 }, '');").unwrap();
    let t = Instant::now();
    assert_eq!(state(&key), None);
    assert!(t.elapsed() < Duration::from_secs(12), "{:?}", t.elapsed());
    assert_eq!(state("grbl"), Some(json!("simulated")));
    // Dosya ve ağ erişimi yoktur.
    for call in ["require('fs')", "fetch('http://localhost')", "std.open('a')", "os.remove('a')", "import('fs')"] {
        std::fs::write(&file, format!("{text}\n;(() => {{ const q = {call}; if (q) throw 0 }})();")).unwrap();
        assert_eq!(state(&key), None, "{call}");
    }
}

#[test]
fn kesim_tablosu_genel_ayardan_once_gelir_ve_sinirlar_denetlenir() {
    let s = Shop::new("tablo");
    s.sector("metal", "plasma");
    s.call("sample.open", json!({ "sample": "metal" }));
    let meta = || s.call("cam.meta", json!({}));
    assert_eq!((meta()["from"]["kerf"].clone(), meta()["tech"]["kerf"].clone()), (json!("suggested"), meta()["advice"]["kerf"].clone()));
    s.settings(|v| v["cam"]["kerf"] = json!(1.9));
    assert_eq!((meta()["from"]["kerf"].clone(), meta()["tech"]["kerf"].clone()), (json!("setting"), json!(1.9)));
    let view = s.call("project.get", json!({}));
    s.settings(|v| {
        v["process"]["table"] = json!([{ "material": view["material"], "thickness": view["thickness"], "kerf": 1.4, "speed": 4100, "number": 7, "pierce_height": 3.8, "cut_height": 1.5 }]);
    });
    let m = meta();
    assert_eq!((&m["from"]["kerf"], &m["tech"]["kerf"], &m["tech"]["speed"], &m["tech"]["number"]), (&json!("table"), &json!(1.4), &json!(4100.0), &json!(7)));
    // Eski kayıttaki satırın yeni alanları boş gelir.
    assert_eq!(m["tech"]["volts"], 0.0);
    s.nest(|n| n["seconds"] = 1.into());
    s.solve();
    assert!(s.code("qtplasmac")[0].contains("M190 P7"));
    // Makine alanı plakadan küçükse dosya yok.
    let mut rules = m["rules"].clone();
    rules["area"] = json!([1000, 1000]);
    s.settings(|v| v["cam"]["rules"] = rules.clone());
    assert_eq!(s.refused("export", json!({ "format": "nc" })), "CamMachine");
    // Geçersiz sayı kaydedilmez; makine türü değişince kurallar yeni makineye döner.
    let mut bad = s.call("boot", json!({}))["settings"].clone();
    bad["cam"]["rules"]["angle"] = json!(500);
    assert_eq!(s.refused("settings.set", json!({ "settings": bad })), "BadNumber");
    s.sector("metal", "laser");
    assert_eq!(meta()["rules"], meta()["defaults"]);
    assert_eq!(s.refused("cam.import", json!({ "data": BASE64.encode("bu bir tablo değil") })), "CutTable");
}

/// Kullanıcının üç gerçek çizimi: çok sayıda eğri ve delik.
#[test]
fn kesim_tablosu_makine_turune_ozeldir() {
    let s = Shop::new("tur");
    s.sector("metal", "plasma");
    s.settings(|x| {
        x["process"]["table"] = json!([{ "material": "Çelik S235JR", "thickness": 3.0, "speed": 3800.0, "kerf": 1.4 }]);
        x["cam"]["kerf"] = json!(1.6);
    });
    let kept = s.call("boot", json!({}))["settings"].clone();
    s.sector("sign", "router");
    let x = s.call("boot", json!({}))["settings"].clone();
    assert_eq!((x["process"]["table"].as_array().unwrap().len(), x["cam"]["kerf"].is_null()), (0, true));
    // Plazmaya dönünce tablo ve kerf yerinde.
    s.sector("metal", "plasma");
    let x = s.call("boot", json!({}))["settings"].clone();
    assert_eq!((&x["process"]["table"], &x["cam"]["kerf"]), (&kept["process"]["table"], &kept["cam"]["kerf"]));
}

#[test]
fn gercek_cizimler_koda_gider() {
    let s = Shop::new("gercek");
    s.sector("metal", "laser");
    s.call("project.new", json!({}));
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let files: Vec<PathBuf> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "dxf")).collect();
    if files.is_empty() {
        println!("examples/ boş, atlandı");
        return;
    }
    s.call("files.add", json!({ "paths": files }));
    let view = s.call("project.get", json!({}));
    for f in view["files"].as_array().unwrap() {
        s.call("file.confirm", json!({ "ids": [f["id"]] }));
    }
    s.nest(|n| n["seconds"] = 4.into());
    let v = s.solve();
    let t = Instant::now();
    let paths = s.paths(&v);
    for p in &paths {
        println!("{}: {} kesim, {}, {:?}", p["sheet"], p["steps"].as_array().unwrap().len(), p["problems"], t.elapsed());
        assert_eq!(p["stopped"], false, "{}", p["problems"]);
    }
    let codes: Vec<_> = ["grbl", "iso"].map(|post| (post.to_owned(), s.code(post))).into();
    s.keep(&v, &paths, &codes);
}
