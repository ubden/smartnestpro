//! Atölye: sipariş, kütüphane, stok, artık, yayımlama, sabitleme, senaryo ve sürüm.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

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
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("atolye-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(App::new(Config { exe: worker(), tools: Tools::default(), data: dir.join("veri") }).unwrap(), dir)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.0.call(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn fails(&self, name: &str, args: Value) -> String {
        self.0.call(name, args).unwrap_err()["code"].as_str().unwrap_or_default().to_string()
    }

    fn view(&self) -> Value {
        self.call("project.get", json!({}))
    }

    fn rect(&self, name: &str, w: f64, h: f64, layer: &str) -> Value {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><g id="{layer}" fill="none" stroke="red"><path d="M0 0h{w}v{h}h-{w}z"/></g></svg>"#
        );
        let p = self.1.join(name);
        std::fs::write(&p, svg).unwrap();
        self.call("files.add", json!({ "paths": [p] }))["view"].clone()
    }

    fn plate(&self, w: f64, h: f64, count: Option<u32>) {
        self.call("plates.set", json!({ "plates": [{ "id": 0, "width": w, "height": h, "count": count }] }));
        self.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 10.0, "seconds": 1.5 } }));
    }

    fn wait(&self) -> Value {
        let t = Instant::now();
        loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                assert_eq!(p["search"]["failed"], Value::Null, "{}", p["search"]);
                return p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(90), "{}", p["search"]);
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn nest(&self, args: Value) -> Value {
        self.call("nest.start", args);
        self.wait()
    }

    fn stock(&self, i: usize) -> Value {
        self.call("shop.stocks", json!({}))[i].clone()
    }
}

fn placed(v: &Value) -> u64 {
    v["result"]["metrics"]["placed_parts"].as_u64().unwrap()
}

/// AY-04: ardı ardına aynı düzenleme tek adımda geri alınır, ayrı düzenlemeler birleşmez.
#[test]
fn ayni_duzenleme_tek_adim() {
    let s = Shop::new("geri");
    let id = s.rect("a.svg", 200.0, 100.0, "kes")["parts"][0]["id"].clone();
    let steps = |v: &Value| v["undo"].as_u64().unwrap();
    let first = steps(&s.call("part.set", json!({ "ids": [id], "quantity": 2 })));
    for n in 3..8 {
        assert_eq!(steps(&s.call("part.set", json!({ "ids": [id], "quantity": n }))), first);
    }
    let v = s.call("part.set", json!({ "ids": [id], "tag": { "code": "K" } }));
    assert_eq!(steps(&v), first + 1);
    std::thread::sleep(Duration::from_millis(1300));
    assert_eq!(steps(&s.call("part.set", json!({ "ids": [id], "tag": { "code": "L" } }))), first + 2);
    // Basılı tutulan tuş gibi: istekler üst üste binince de tek adım.
    std::thread::scope(|t| {
        for n in 20..32 {
            let (s, id) = (&s, &id);
            t.spawn(move || s.call("part.set", json!({ "ids": [id], "priority": n % 3 })));
        }
    });
    assert_eq!(steps(&s.call("view", json!({}))), first + 3);
    s.call("undo", json!({}));
    s.call("undo", json!({}));
    let v = s.call("undo", json!({}));
    assert_eq!((v["parts"][0]["quantity"].as_u64(), v["parts"][0]["tag"]["code"].as_str()), (Some(7), Some("")));
    let v = s.call("undo", json!({}));
    assert_eq!((v["parts"][0]["quantity"].as_u64(), steps(&v)), (Some(1), first - 1));
}

/// Müşterisiz sipariş, parça listesinden gelen müşteri adını silmez.
#[test]
fn siparis_listedeki_musteriyi_silmez() {
    let s = Shop::new("musteri");
    let id = s.rect("yan.svg", 400.0, 200.0, "kes")["parts"][0]["id"].clone();
    s.call("part.set", json!({ "ids": [id], "tag": { "customer": "Listeden" } }));
    let made = s.call("order.make", json!({ "order": {}, "parts": [id] }));
    let tag = &made["view"]["parts"][0]["tag"];
    assert_eq!((tag["customer"].as_str(), tag["order"].as_str()), (Some("Listeden"), Some("S-0001")));
    let mut order = s.call("shop.orders", json!({}))[0].clone();
    order["due"] = "2027-02-01".into();
    s.call("shop.order.set", json!({ "order": order }));
    let tag = s.call("view", json!({}))["parts"][0]["tag"].clone();
    assert_eq!((tag["customer"].as_str(), tag["due"].as_str()), (Some("Listeden"), Some("2027-02-01")));
}

/// SS-01…SS-05: siparişten kesime, kesimden geriye.
#[test]
fn siparisten_kesime() {
    let s = Shop::new("siparis");
    s.rect("yan.svg", 400.0, 200.0, "kes");
    let v = s.rect("kapak.svg", 300.0, 150.0, "kes");
    let ids: Vec<_> = v["parts"].as_array().unwrap().iter().map(|p| p["id"].clone()).collect();
    s.call("part.set", json!({ "ids": [ids[0]], "quantity": 6, "tag": { "code": "Y-1" } }));
    s.call("part.set", json!({ "ids": [ids[1]], "quantity": 4 }));
    s.call("project.set", json!({ "material": "Çelik S235JR", "thickness": 3.0, "density": 7.85 }));
    let customer = s.call("shop.customer.set", json!({ "customer": { "name": "Örnek Müşteri" } }))["id"].clone();
    let made = s.call("order.make", json!({ "order": { "customer": customer, "due": "2027-01-15" }, "parts": ids }));
    assert_eq!(made["number"], "S-0001");
    assert_eq!((made["view"]["parts"][0]["tag"]["code"].as_str(), made["view"]["parts"][0]["tag"]["customer"].as_str()), (Some("Y-1"), Some("Örnek Müşteri")));

    // Siparişte sonradan yapılan değişiklik açık projedeki parçalara da yazılır.
    let mut order = s.call("shop.orders", json!({}))[0].clone();
    order["due"] = "2027-02-01".into();
    s.call("shop.order.set", json!({ "order": order }));
    assert_eq!(s.call("view", json!({}))["parts"][1]["tag"]["due"], "2027-02-01");

    // Başka gün, boş proje: siparişin kalanı kütüphaneden gelir.
    s.call("project.new", json!({}));
    let order = s.call("shop.orders", json!({}))[0].clone();
    let got = s.call("order.nest", json!({ "orders": [order["id"]] }));
    assert_eq!((got["added"].as_u64(), got["missing"].as_array().unwrap().len()), (Some(2), 0));
    let v = &got["view"];
    assert_eq!((v["material"].as_str(), v["thickness"].as_f64(), v["density"].as_f64()), (Some("Çelik S235JR"), Some(3.0), Some(7.85)));
    assert_eq!((v["parts"][0]["quantity"].as_u64(), v["parts"][0]["name"].as_str()), (Some(6), Some("yan")));
    // İkinci kez almak adedi katlamaz.
    assert_eq!(s.call("order.nest", json!({ "orders": [order["id"]] }))["view"]["parts"].as_array().unwrap().len(), 2);

    // Stokta iki plaka; işe bağlanır.
    let stock = json!({ "name": "3 mm 1000×1000", "material": "Çelik S235JR", "thickness": 3.0, "width": 1000.0, "height": 1000.0, "count": 2, "cost": 1000.0, "heat": "H77" });
    let id = s.call("shop.stock.set", json!({ "stock": stock }))["id"].clone();
    assert_eq!(s.stock(0)["code"], "P-0001");
    s.call("plates.stock", json!({ "ids": [id], "replace": true }));
    s.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 10.0, "seconds": 2.0 } }));
    let v = s.nest(json!({}));
    assert_eq!((placed(&v), v["missing"].as_array().unwrap().len()), (10, 0), "{}", v["missing"]);
    s.call("project.save", json!({ "path": s.1.join("iş.snest") }));

    // Yayımla: plaka ayrılır, proje değişmeden kalır, sonuç eskimez.
    let sheets: Vec<_> = v["result"]["layout"]["sheets"].as_array().unwrap().iter().map(|x| x["id"].clone()).collect();
    let total = sheets.len() as u64;
    let v = s.call("sheet.release", json!({ "sheets": sheets }));
    assert_eq!((v["released"].as_array().unwrap().len() as u64, v["result"].is_null(), v["released"][0]["number"].as_str()), (total, true, Some("N-0001")));
    assert_eq!((s.stock(0)["reserved"].as_u64(), s.stock(0)["count"].as_u64()), (Some(total), Some(2)));
    assert_eq!(s.fails("nest.start", json!({})), "AllReleased");
    let order = s.call("shop.orders", json!({}))[0].clone();
    assert_eq!((order["lines"][0]["released"].as_u64(), order["lines"][0]["cut"].as_u64()), (Some(6), Some(0)));
    assert_eq!(s.fails("shop.stock.remove", json!({ "id": id })), "InUse");

    // Kesildi: stok düşer, artık girer, sipariş ilerler.
    let rel = v["released"].as_array().unwrap().last().unwrap()["id"].clone();
    let rest = s.call("sheet.remnants", json!({ "released": rel, "size": 100.0 }));
    assert!(rest[0]["value"].as_f64().unwrap_or_default() > 0.0, "{rest} {}", v["released"]);
    let cut = s.call("sheet.cut", json!({ "id": rel, "remnants": [{ "rest": rest[0]["rest"], "location": "Raf 3", "value": rest[0]["value"] }] }));
    let remnant = &cut["remnants"][0];
    assert_eq!(
        (remnant["code"].as_str(), remnant["parent"].as_str(), remnant["heat"].as_str(), remnant["location"].as_str()),
        (Some("A-0001"), Some("P-0001"), Some("H77"), Some("Raf 3"))
    );
    let all = s.call("shop.stocks", json!({}));
    let sheet = all.as_array().unwrap().iter().find(|x| x["code"] == "P-0001").unwrap();
    assert_eq!((sheet["count"].as_u64(), sheet["reserved"].as_u64(), all.as_array().unwrap().len()), (Some(1), Some(total - 1), 2));
    let order = s.call("shop.orders", json!({}))[0].clone();
    assert!(order["lines"].as_array().unwrap().iter().map(|l| l["cut"].as_u64().unwrap()).sum::<u64>() > 0);
    let summary = s.call("shop.summary", json!({}));
    assert!(summary["waste"][0]["area"] == 1e6 && summary["waste"][0]["remnant"].as_f64().unwrap() > 0.0, "{summary}");
    assert_eq!(s.fails("sheet.unrelease", json!({ "id": rel })), "SheetLocked");

    // Geri: artık silinir, stok eski hâline döner; sonra yayım da geri alınır.
    s.call("sheet.uncut", json!({ "id": rel }));
    assert_eq!((s.stock(0)["count"].as_u64(), s.call("shop.stocks", json!({})).as_array().unwrap().len()), (Some(2), 1));
    let mut v = s.view();
    for r in v["released"].as_array().unwrap().clone() {
        v = s.call("sheet.unrelease", json!({ "id": r["id"] }));
    }
    assert_eq!((placed(&v), v["stale"].as_bool(), s.stock(0)["reserved"].as_u64()), (10, Some(false), Some(0)));
    assert_eq!(v["missing"], json!([]));
}

/// SS-03: aynı plakayı iki iş alamaz.
#[test]
fn iki_is_ayni_plakayi_alamaz() {
    let s = Shop::new("ayirma");
    let id = s.call("shop.stock.set", json!({ "stock": { "name": "tek", "width": 500.0, "height": 500.0, "count": 1 } }))["id"].clone();
    let job = |file: &str| {
        s.call("project.new", json!({}));
        s.rect("a.svg", 200.0, 200.0, "kes");
        s.call("plates.stock", json!({ "ids": [id], "replace": true }));
        s.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 5.0, "seconds": 1.0 } }));
        let v = s.nest(json!({}));
        s.call("project.save", json!({ "path": s.1.join(file) }));
        v["result"]["layout"]["sheets"][0]["id"].clone()
    };
    let (_, second) = (job("1.snest"), job("2.snest"));
    s.call("sheet.release", json!({ "sheets": [second] }));
    let v = s.call("project.open", json!({ "path": s.1.join("1.snest") }));
    assert_eq!(s.fails("sheet.release", json!({ "sheets": [v["result"]["layout"]["sheets"][0]["id"]] })), "NoStock");
    // Başarısız yayım projeyi bozmaz; boşta plaka olmadığı aramada da görünür.
    assert_eq!((s.view()["released"].as_array().unwrap().len(), s.view()["result"].is_null()), (0, false));
    assert_eq!(s.fails("nest.start", json!({})), "NoPlate");
}

/// YR-09/10: sabit parça ve yayımlanmış plaka kıpırdamaz, kalan yeniden yerleşir.
#[test]
fn sabit_ve_yayimlanmis_kalir() {
    let s = Shop::new("sabit");
    let v = s.rect("a.svg", 220.0, 140.0, "kes");
    let part = v["parts"][0]["id"].clone();
    s.call("part.set", json!({ "ids": [part], "quantity": 18 }));
    s.plate(1000.0, 500.0, None);
    let v = s.nest(json!({}));
    assert!(v["result"]["layout"]["sheets"].as_array().unwrap().len() >= 2);
    let first = v["result"]["layout"]["sheets"][0]["id"].clone();
    let before = s.call("sheet.release", json!({ "sheets": [first] }));
    let frozen = before["released"][0]["placements"].clone();
    assert_eq!(before["stale"], false);
    let left = 18 - frozen.as_array().unwrap().len() as u64;
    assert_eq!((placed(&before), before["parts"][0]["released"].as_u64()), (left, Some(18 - left)));

    // Kalandan birini çevirip boş yere sürükle, sonra gerisini yeniden yerleştir.
    let q = before["result"]["layout"]["placements"][0].clone();
    let key = json!([part, q["copy_index"]]);
    let t = &q["transform"]["translation"];
    let moved =
        s.call("layout.move", json!({ "items": [key], "by": [700.0 - t[0].as_f64().unwrap(), 300.0 - t[1].as_f64().unwrap()], "turn": 90.0, "snap": 5.0 }));
    assert_eq!((moved["result"]["manual"].as_bool(), moved["result"]["pinned"].clone(), moved["stale"].as_bool()), (Some(true), json!([key]), Some(false)));
    let find = |v: &Value| v["result"]["layout"]["placements"].as_array().unwrap().iter().find(|p| p["copy_index"] == key[1]).unwrap().clone();
    let at = find(&moved)["transform"].clone();
    s.call("part.set", json!({ "ids": [part], "quantity": 21 }));
    let v = s.nest(json!({}));
    let now = find(&v)["transform"].clone();
    for i in 0..2 {
        assert!((now["translation"][i].as_f64().unwrap() - at["translation"][i].as_f64().unwrap()).abs() < 1e-3);
    }
    assert_eq!((now["rotation_radians"].clone(), v["released"][0]["placements"].clone(), placed(&v)), (at["rotation_radians"].clone(), frozen, left + 3));

    // "Buradan devam et": eldekilerin hiçbiri oynamaz, yalnız eksik eklenir.
    s.call("part.set", json!({ "ids": [part], "quantity": 22 }));
    let old = v["result"]["layout"]["placements"].as_array().unwrap().clone();
    let v = s.nest(json!({ "keep": "all" }));
    let new = v["result"]["layout"]["placements"].as_array().unwrap();
    assert!(old.iter().all(|p| new.iter().any(|q| q["transform"] == p["transform"] && q["copy_index"] == p["copy_index"])) && new.len() == old.len() + 1);

    // Dolu yere bırakılamaz; geri alma çalışır.
    assert_eq!(s.fails("layout.move", json!({ "items": [key], "by": [90000.0, 0.0] })), "NoRoom");
    s.call("layout.pin", json!({ "items": [key], "on": false }));
    assert_eq!(s.view()["result"]["pinned"], json!([]));
    assert_eq!(s.call("undo", json!({}))["result"]["pinned"], json!([key]));
}

/// YR-08: yerleşmeyen her parçada neden yazar.
#[test]
fn yerlesmeyenin_nedeni_yazar() {
    let s = Shop::new("neden");
    s.rect("uzun.svg", 900.0, 100.0, "kes");
    s.rect("dev.svg", 2000.0, 1000.0, "kes");
    let v = s.rect("cok.svg", 200.0, 200.0, "kes");
    let id = |i: usize| v["parts"][i]["id"].clone();
    s.call("part.set", json!({ "ids": [id(2)], "quantity": 40 }));
    s.call("part.set", json!({ "ids": [id(0)], "rule": { "rotation": { "kind": "fixed" }, "mirror": false } }));
    s.plate(500.0, 1000.0, Some(1));
    let v = s.nest(json!({}));
    let reason = |part: Value| {
        v["missing"].as_array().unwrap().iter().find(|m| m["part"] == part).map(|m| (m["reason"].as_str().unwrap().to_string(), m["count"].as_u64().unwrap()))
    };
    assert_eq!(reason(id(0)), Some(("angle".into(), 1)));
    assert_eq!(reason(id(1)), Some(("size".into(), 1)));
    // Ölçeği değişen dosyanın parçası listede yerini korur.
    let mut settings = v["files"][0]["settings"].clone();
    settings["scale"] = json!(settings["scale"].as_f64().unwrap() * 2.0);
    let after = s.call("file.set", json!({ "id": v["files"][0]["id"], "settings": settings }));
    let ids = |v: &Value| v["parts"].as_array().unwrap().iter().map(|p| p["id"].clone()).collect::<Vec<_>>();
    assert_eq!(ids(&after), ids(&v));
    s.call("undo", json!({}));
    // Önerilen plaka ölçüsü kenar payını da içerir.
    let (need, edge) = (&v["missing"].as_array().unwrap().iter().find(|m| m["part"] == id(1)).unwrap()["need"], v["nest"]["edge"].as_f64().unwrap());
    assert!(
        edge > 0.0 && (need[0].as_f64().unwrap() - 2000.0 - 2.0 * edge).abs() < 0.01 && (need[1].as_f64().unwrap() - 1000.0 - 2.0 * edge).abs() < 0.01,
        "{need} {edge}"
    );
    let (why, count) = reason(id(2)).unwrap();
    assert_eq!((why.as_str(), count + placed(&v)), ("stock", 40));
    // Elle taşımak nedeni değiştirmez; elle çıkarmak yalnız çıkarılanı "elle" yapar.
    let one = |v: &Value| {
        let p = &v["result"]["layout"]["placements"][0];
        json!([p["part_id"].as_str().unwrap().parse::<u32>().unwrap(), p["copy_index"]])
    };
    let why = |v: &Value, part: Value| v["missing"].as_array().unwrap().iter().find(|m| m["part"] == part).map(|m| m["reason"].as_str().unwrap().to_string());
    let v = s.call("layout.pin", json!({ "items": [one(&v)], "on": true }));
    let v = s.call("layout.remove", json!({ "items": [one(&v)] }));
    assert_eq!(why(&v, id(2)), Some("stock".into()));
    s.call("part.set", json!({ "ids": [id(2)], "quantity": 2 }));
    s.nest(json!({}));
    let v = s.view();
    assert_eq!(why(&v, id(2)), None);
    let v = s.call("layout.remove", json!({ "items": [one(&v)] }));
    assert_eq!(why(&v, id(2)), Some("manual".into()));
}

/// YR-11, AY-04: senaryolar yan yana, uygulanır ve geri alınır; sürüm geri yüklenir.
#[test]
fn senaryo_ve_surum() {
    let s = Shop::new("senaryo");
    let v = s.rect("a.svg", 320.0, 180.0, "kes");
    s.call("part.set", json!({ "ids": [v["parts"][0]["id"]], "quantity": 12 }));
    s.call("plates.set", json!({ "plates": [{ "id": 0, "width": 1000.0, "height": 500.0, "count": null, "cost": 400.0 }] }));
    s.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 10.0, "seconds": 1.0 } }));
    s.nest(json!({}));
    s.call("scenario.add", json!({ "name": "Şimdiki" }));
    s.call("scenario.add", json!({ "name": "Damar", "nest": { "gap": 4.0, "edge": 10.0, "rule": { "rotation": { "kind": "grain" }, "mirror": false } } }));
    let big = json!([{ "id": 0, "width": 1500.0, "height": 1000.0, "count": null, "cost": 1100.0 }]);
    let v = s.call("scenario.add", json!({ "name": "Büyük plaka", "plates": big }));
    let ids: Vec<_> = v["scenarios"].as_array().unwrap().iter().map(|x| x["id"].clone()).collect();
    assert_eq!((v["scenarios"][0]["ready"].as_bool(), v["scenarios"][2]["ready"].as_bool()), (Some(true), Some(false)));
    s.call("version.save", json!({ "name": "Müşteriye giden" }));
    s.call("scenario.run", json!({ "ids": ids, "seconds": 1.0 }));
    let v = s.wait();
    for x in v["scenarios"].as_array().unwrap() {
        let st = &x["stats"];
        assert_eq!((st["placed"].as_u64(), st["pierces"].as_u64(), x["stale"].as_bool()), (Some(12), Some(12), Some(false)), "{x}");
        // Takımın gittiği yol: çevre, kerf'in büyüttüğü dört köşe ve 2 mm giriş.
        assert!(
            (st["cut"].as_f64().unwrap() - 12.0 * (1000.0 + 8.0 * 0.075 + 2.0)).abs() < 0.01
                && st["seconds"].as_f64().unwrap() > 240.0
                && st["cost"].as_f64().unwrap() > 0.0,
            "{x}"
        );
    }
    assert_eq!(v["plates"][0]["width"], 1000.0);
    let v = s.call("scenario.apply", json!({ "id": ids[2] }));
    assert_eq!((v["plates"][0]["width"].as_f64(), v["stale"].as_bool(), placed(&v)), (Some(1500.0), Some(false), 12));
    assert_eq!(s.call("undo", json!({}))["plates"][0]["width"], 1000.0);

    s.call("project.set", json!({ "material": "Bakır" }));
    let id = s.view()["versions"][0]["id"].clone();
    assert_eq!(s.call("version.restore", json!({ "id": id }))["material"], "");
    assert_eq!(s.call("undo", json!({}))["material"], "Bakır");
    // Kayıttan sonra senaryo ve sürüm yerindedir.
    let file = s.1.join("s.snest");
    s.call("project.save", json!({ "path": file }));
    let v = s.call("project.open", json!({ "path": file }));
    assert_eq!((v["scenarios"].as_array().unwrap().len(), v["versions"].as_array().unwrap().len()), (3, 1));
    assert_eq!(placed(&s.call("scenario.apply", json!({ "id": ids[1] }))), 12);
}

/// SS-01: yeni revizyon etkilenen projede görünür; IA-12: müşterinin katman alışkanlığı.
#[test]
fn revizyon_ve_musteri_aliskanligi() {
    let s = Shop::new("revizyon");
    let customer = s.call("shop.customer.set", json!({ "customer": { "name": "M" } }))["id"].clone();
    s.call("project.set", json!({ "customer": customer }));
    let v = s.rect("a.svg", 100.0, 50.0, "gravur");
    let part = v["parts"][0]["id"].clone();
    let v = s.call("item.keep", json!({ "parts": [part] }))["view"].clone();
    assert_eq!((v["parts"][0]["tag"]["revision"].as_str(), v["parts"][0]["outdated"].is_null()), (Some("A"), true));
    let file = s.1.join("eski.snest");
    s.call("project.save", json!({ "path": file }));

    // Aynı parça başka ölçüyle: B revizyonu.
    let f = &v["files"][0];
    let mut settings = f["settings"].clone();
    settings["scale"] = json!(settings["scale"].as_f64().unwrap() * 2.0);
    s.call("file.set", json!({ "id": f["id"], "settings": settings }));
    let v = s.call("item.keep", json!({ "parts": [part] }))["view"].clone();
    assert_eq!(v["parts"][0]["tag"]["revision"], "B");
    let v = s.call("project.open", json!({ "path": file }));
    assert_eq!((v["parts"][0]["outdated"].as_str(), v["parts"][0]["size"][0].as_f64()), (Some("B"), Some(100.0)));
    let items = s.call("shop.items", json!({}));
    assert_eq!((items["items"][0]["revision"].as_str(), items["uses"][0]["revision"].as_str()), (Some("B"), Some("A")));
    let v = s.call("item.refresh", json!({ "parts": [part] }));
    assert_eq!(
        (v["parts"][0]["outdated"].is_null(), v["parts"][0]["size"][0].as_f64(), v["parts"][0]["tag"]["revision"].as_str()),
        (true, Some(200.0), Some("B"))
    );

    // Bu müşteride "gravur" katmanı markalama; sonraki dosyada kendiliğinden önerilir.
    let f = &v["files"][0];
    let mut settings = f["settings"].clone();
    settings["ops"][0] = json!("mark");
    s.call("file.set", json!({ "id": f["id"], "settings": settings }));
    let v = s.rect("b.svg", 60.0, 30.0, "gravur");
    let new = v["files"].as_array().unwrap().last().unwrap();
    assert_eq!((new["settings"]["ops"][0].as_str(), new["habit"].as_bool()), (Some("mark"), Some(true)));
    // Başka müşteride önerilmez.
    s.call("project.new", json!({}));
    let v = s.rect("c.svg", 60.0, 30.0, "gravur");
    assert_eq!((v["files"][0]["settings"]["ops"][0].as_str(), v["files"][0]["habit"].as_bool()), (Some("cut"), Some(false)));
}

/// YR-22: sığdığı kadar; YR-12: hedef verimde durur.
#[test]
fn sigdigi_kadar_ve_hedef() {
    let s = Shop::new("dolu");
    let v = s.rect("a.svg", 230.0, 110.0, "kes");
    s.call("part.set", json!({ "ids": [v["parts"][0]["id"]], "most": true }));
    s.plate(1000.0, 500.0, None);
    let v = s.nest(json!({}));
    assert!(v["result"]["layout"]["sheets"].as_array().unwrap().len() == 1 && placed(&v) >= 16, "{}", placed(&v));
    assert_eq!((v["result"]["parts"][0]["quantity"].as_u64(), v["missing"].clone()), (Some(placed(&v)), json!([])));

    s.call("part.set", json!({ "ids": [v["parts"][0]["id"]], "most": false, "quantity": 30 }));
    s.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 10.0, "seconds": 30.0, "target": 50.0 } }));
    let t = Instant::now();
    s.nest(json!({}));
    assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
}

/// 1000 × 500 gibi bir plakada tek duran 200 × 100 parçanın çevresinde kalan en değerli dikdörtgenin alanı.
fn around(v: &Value, [w, h]: [f64; 2], gap: f64) -> f64 {
    let at = &v["result"]["layout"]["placements"][0]["transform"];
    let n = |v: &Value| v.as_f64().unwrap();
    let ((sin, cos), flip) = (n(&at["rotation_radians"]).sin_cos(), if at["mirrored"] == true { -1.0 } else { 1.0 });
    let corners = [[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]]
        .map(|[x, y]| [x * flip * cos - y * sin + n(&at["translation"][0]), x * flip * sin + y * cos + n(&at["translation"][1])]);
    let side = |k: usize| (corners.iter().map(|c| c[k]).fold(f64::MAX, f64::min) - gap, corners.iter().map(|c| c[k]).fold(f64::MIN, f64::max) + gap);
    let ((x0, x1), (y0, y1)) = (side(0), side(1));
    let strips = [[x0, h], [w - x1, h], [w, y0], [w, h - y1]];
    let worth = |s: &[f64; 2]| snp_engine::remnant::worth(s[0].max(0.0), s[1].max(0.0));
    let best = strips.iter().max_by(|a, b| worth(a).total_cmp(&worth(b))).unwrap();
    best[0] * best[1]
}

/// Maliyetin pahalı bölümleri saklanır: girdisi değişen her hesap yenilenir, değişmeyen aynı kalır.
#[test]
fn maliyet_girdisi_degisince_yenilenir() {
    let s = Shop::new("maliyet");
    let set = |change: &dyn Fn(&mut Value)| {
        let mut v = s.call("boot", json!({}))["settings"].clone();
        change(&mut v);
        s.call("settings.set", json!({ "settings": v }));
    };
    let laser = s.call("sector.apply", json!({ "settings": s.call("boot", json!({}))["settings"], "sector": "metal", "machine": "laser" }));
    s.call("settings.set", json!({ "settings": laser }));
    set(&|v| {
        (v["process"]["hourly"], v["process"]["credit"], v["process"]["remnant"]) = (json!(1000.0), json!(0.5), json!(50.0));
        v["cam"]["kerf"] = json!(0.2);
    });
    let id = s.rect("a.svg", 200.0, 100.0, "kes")["parts"][0]["id"].clone();
    let plate = |w: f64, h: f64, cost: f64| {
        s.call("plates.set", json!({ "plates": [{ "id": 7, "width": w, "height": h, "count": null, "cost": cost }] }));
    };
    plate(1000.0, 500.0, 800.0);
    s.call("nest.set", json!({ "nest": { "gap": 4.0, "edge": 10.0, "seconds": 1.0 } }));
    let cost = || s.call("cost.get", json!({}));
    let n = |v: &Value, k: &str| v["cost"][k].as_f64().unwrap_or_else(|| panic!("{k}: {v}"));
    let line =
        |v: &Value, id: &str| v["cost"]["lines"].as_array().unwrap().iter().filter(|l| l["id"] == id).map(|l| l["amount"].as_f64().unwrap()).sum::<f64>();
    // Artığın kenarı en çok boşluğun yuvarlama payı kadar (yüzde bir milimetre) içeridedir.
    let kept = |c: &Value, v: &Value, size: [f64; 2]| {
        let want = around(v, size, 4.0);
        assert!((n(c, "kept") - want).abs() < 0.02 * size[0], "{} ≠ {want}", n(c, "kept"));
    };

    let v = s.nest(json!({}));
    let first = cost();
    kept(&first, &v, [1000.0, 500.0]);
    assert_eq!(cost(), first);

    // Yerleşim: parça plakanın ortasına taşınınca artık küçülür, geri alınca eski hesap döner.
    let at = &v["result"]["layout"]["placements"][0]["transform"]["translation"];
    let by = [450.0 - at[0].as_f64().unwrap(), 220.0 - at[1].as_f64().unwrap()];
    let moved = s.call("layout.move", json!({ "items": [[id, 0]], "by": by }));
    let c = cost();
    kept(&c, &moved, [1000.0, 500.0]);
    assert!(n(&c, "kept") < n(&first, "kept") - 1000.0 && line(&c, "credit") > line(&first, "credit"), "{c}");
    s.call("undo", json!({}));
    assert_eq!(cost(), first);

    // Fiyat: yalnız tutarlar değişir.
    set(&|v| v["process"]["hourly"] = json!(2000.0));
    let c = cost();
    assert!((line(&c, "machine") - 2.0 * line(&first, "machine")).abs() < 0.011 && line(&first, "machine") > 0.0, "{c}");
    assert_eq!((c["cost"]["seconds"].clone(), c["cost"]["kept"].clone()), (first["cost"]["seconds"].clone(), first["cost"]["kept"].clone()));
    set(&|v| v["process"]["hourly"] = json!(1000.0));
    assert_eq!(cost(), first);

    // Ayar: en küçük artık, kesim hızı ve kerf.
    set(&|v| v["process"]["remnant"] = json!(600.0));
    assert_eq!((n(&cost(), "kept"), line(&cost(), "credit")), (0.0, 0.0));
    set(&|v| (v["process"]["remnant"], v["cam"]["kerf"]) = (json!(50.0), json!(1.2)));
    // Yol her yandan yarım kerf dışarıdadır: dikdörtgende dört kenar da kerf farkı kadar uzar.
    assert!((n(&cost(), "cut") - n(&first, "cut") - 4.0).abs() < 0.5, "{} {}", n(&cost(), "cut"), n(&first, "cut"));
    set(&|v| v["cam"]["kerf"] = json!(0.2));
    assert_eq!(cost(), first);

    // Plaka: yeni yerleşime kadar hesap yoktur, sonra yeni ölçü ve fiyatla çıkar.
    plate(1200.0, 600.0, 900.0);
    assert_eq!(s.view()["stale"], true);
    assert_eq!(cost(), Value::Null);
    let v = s.nest(json!({}));
    let c = cost();
    kept(&c, &v, [1200.0, 600.0]);
    assert_eq!((n(&c, "gross"), line(&c, "plate")), (720_000.0, 900.0));

    // Parça: adet ikiye çıkınca kesim de ikiye katlanır.
    s.call("part.set", json!({ "ids": [id], "quantity": 2 }));
    assert_eq!(cost(), Value::Null);
    s.nest(json!({}));
    let two = cost();
    assert_eq!((two["cost"]["parts"][0]["count"].as_u64(), n(&two, "net")), (Some(2), 40_000.0));
    assert!((n(&two, "cut") - 2.0 * n(&c, "cut")).abs() < 0.5 && n(&two, "kept") < n(&c, "kept"), "{two}");
}
