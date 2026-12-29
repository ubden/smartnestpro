//! ERP bağlantıları programın içinden: sipariş gelir, kesilir, sonucu döner. ERP'ler sahte
//! sunuculardır (`crates/link/tests/erp/sahte`); klasör ve yerel API gerçektir.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};
use snp_app::{App, Config, Tools};

#[path = "../../link/tests/erp/sahte/mod.rs"]
mod sahte;
use sahte::{Server, erpnext::Erpnext, fulcrum::Fulcrum, odoo::Odoo};
#[path = "erp/gercek.rs"]
mod gercek;

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş")
}

struct Shop(App, PathBuf);

/// 100 × 60 kapak.
const KAPAK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60"><g id="kes" fill="none" stroke="red"><path d="M0 0h100v60h-100z"/></g></svg>"#;
/// 80 × 60 flanş.
const FLANS: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80mm" height="60mm" viewBox="0 0 80 60"><g id="kes" fill="none" stroke="red"><path d="M0 0h80v60h-80z"/></g></svg>"#;

impl Shop {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("erp-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("alisveris")).unwrap();
        Self(App::new(Config { exe: worker(), tools: Tools::default(), data: dir.join("veri") }).unwrap(), dir)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.0.call(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn fails(&self, name: &str, args: Value) -> String {
        self.0.call(name, args).expect_err(name)["code"].as_str().unwrap_or_default().to_string()
    }

    /// Bağlantıyı kaydeder ve işini bitirmesini bekler.
    fn connect(&self, mut e: Value) -> i64 {
        let secret = e["secret"].take();
        e.as_object_mut().unwrap().remove("secret");
        for (k, v) in [("on", json!(true)), ("write", json!(true)), ("hold", json!(0))] {
            if e[k].is_null() {
                e[k] = v;
            }
        }
        let made = self.call("erp.set", json!({ "erp": e, "secret": secret }))["made"]["id"].as_i64().unwrap();
        self.rest();
        made
    }

    fn rest(&self) -> Value {
        self.call("erp.idle", json!({ "wait": 30_000 }))
    }

    fn sync(&self, id: i64) -> Value {
        self.call("erp.sync", json!({ "id": id }));
        self.rest()
    }

    fn site(&self, id: i64) -> Value {
        let all = self.call("erp.list", json!({}));
        all["list"].as_array().unwrap().iter().find(|e| e["id"] == id).unwrap().clone()
    }

    fn edit(&self, id: i64, change: impl FnOnce(&mut Value)) {
        let mut e = self.site(id);
        e.as_object_mut().unwrap().remove("status");
        change(&mut e);
        self.call("erp.set", json!({ "erp": e }));
        self.rest();
    }

    fn orders(&self) -> Vec<Value> {
        self.call("shop.orders", json!({})).as_array().unwrap().clone()
    }

    fn order(&self, number: &str) -> Value {
        self.orders().into_iter().find(|o| o["number"] == number).unwrap_or_else(|| panic!("{number}: {:?}", self.orders()))
    }

    fn stocks(&self) -> Vec<Value> {
        self.call("shop.stocks", json!({})).as_array().unwrap().clone()
    }

    fn letters(&self, id: i64) -> Vec<Value> {
        let mut l = self.call("erp.letters", json!({ "erp": id })).as_array().unwrap().clone();
        l.sort_by_key(|x| x["id"].as_i64());
        l
    }

    fn changes(&self) -> Vec<(String, Value)> {
        let v = self.call("erp.list", json!({}));
        v["changes"].as_array().unwrap().iter().rev().map(|c| (c["kind"].as_str().unwrap().to_owned(), c["detail"].clone())).collect()
    }

    fn log(&self, id: i64) -> Vec<(String, String)> {
        let v = self.call("erp.log", json!({ "id": id }));
        v.as_array().unwrap().iter().rev().map(|c| (c["code"].as_str().unwrap().to_owned(), c["detail"].to_string())).collect()
    }

    /// Siparişleri projeye alır, `stock` plakalarına yerleştirir ve hepsini yayımlar.
    fn release(&self, orders: &[&str], stock: &[Value]) -> Value {
        self.call("project.new", json!({}));
        let first = self.stocks().into_iter().find(|s| stock.contains(&s["id"]));
        let (material, thickness) = first.map_or((json!("S235"), json!(3.0)), |s| (s["material"].clone(), s["thickness"].clone()));
        self.call("project.set", json!({ "material": material, "thickness": thickness, "density": 7.85 }));
        let ids: Vec<Value> = orders.iter().map(|n| self.order(n)["id"].clone()).collect();
        let got = self.call("order.nest", json!({ "orders": ids }));
        assert_eq!((&got["missing"], &got["other"]), (&json!([]), &json!([])));
        if stock.is_empty() {
            self.call("plates.set", json!({ "plates": [{ "id": 0, "width": 260, "height": 150, "count": null, "cost": 100 }] }));
        } else {
            self.call("plates.stock", json!({ "ids": stock, "replace": true }));
        }
        self.call("nest.set", json!({ "nest": { "gap": 5.0, "edge": 5.0, "seconds": 1.0 } }));
        self.call("nest.start", json!({}));
        let t = Instant::now();
        let view = loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                assert_eq!(p["search"]["failed"], Value::Null);
                break p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
        };
        let ids: Vec<_> = view["result"]["layout"]["sheets"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
        self.call("sheet.release", json!({ "sheets": ids }))
    }

    fn queue(&self) -> Vec<Value> {
        self.call("floor.get", json!({}))["machines"][0]["queue"].as_array().unwrap().clone()
    }

    /// Sıradaki plakayı keser; `scrap` bozuk adettir.
    fn cut(&self, scrap: u32) -> Value {
        let p = self.queue()[0]["program"].clone();
        self.call("floor.start", json!({ "program": p, "machine": 1 }));
        if scrap > 0 {
            self.call("floor.scrap", json!({ "program": p, "part": 0, "quantity": scrap, "reason": "quality" }));
        }
        self.call("floor.done", json!({ "program": p, "remnants": [], "counted": true }));
        self.rest();
        p
    }

    fn folder(&self) -> PathBuf {
        self.1.join("alisveris")
    }

    /// ERP'nin yazdığı dosya; yazımı biraz önce bitmiş.
    fn drop(&self, name: &str, bytes: &[u8]) {
        let p = self.folder().join("gelen").join(name);
        std::fs::write(&p, bytes).unwrap();
        let f = std::fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(10)).unwrap();
    }

    fn names(&self, dir: &str) -> Vec<String> {
        let mut n: Vec<_> = std::fs::read_dir(self.folder().join(dir)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        n.sort();
        n
    }

    /// `giden`deki iletiler, yazılış sırasıyla.
    fn out(&self) -> Vec<Value> {
        let names = self.names("giden");
        let mut v: Vec<Value> = names
            .iter()
            .filter(|n| n.ends_with(".json"))
            .map(|n| serde_json::from_slice(&std::fs::read(self.folder().join("giden").join(n)).unwrap()).unwrap())
            .collect();
        v.sort_by_key(|r| (r["program"]["number"].to_string(), r["created"].to_string(), r["kind"] == "cut"));
        v
    }

    fn exchange(&self, name: &str) -> i64 {
        self.connect(json!({ "name": name, "setup": { "kind": "folder", "folder": self.folder() } }))
    }
}

/// 10 kapak ve 4 flanş isteyen sipariş; plakalar 260 × 150.
fn message(id: &str, kapak: u32, due: &str) -> Value {
    json!({
        "schema": "smartnestpro.exchange/1", "id": id,
        "orders": [{ "id": "1001", "number": "IE-1001", "customer": { "id": "C7", "name": "Demir A.Ş." }, "due": due, "note": "acele",
            "lines": [{ "id": "10", "part": "p1", "quantity": kapak }, { "id": 20, "part": "p2", "quantity": 4 }] }],
        "parts": [
            { "id": "p1", "code": "KAPAK", "name": "Kapak", "revision": "B", "material": { "material": "S235", "thickness": 3 }, "drawing": { "file": "kapak.svg" } },
            { "id": "p2", "code": "FLANS", "name": "Flanş", "material": { "material": "S235", "thickness": 3 }, "drawing": { "name": "flans.svg", "data": BASE64.encode(FLANS) } },
        ],
        "stock": [{ "id": "s1", "code": "SAC-3", "material": { "material": "S235", "thickness": 3 }, "heat": "H-771", "count": 9, "width": 260, "height": 150, "cost": 27.5, "location": "Raf 2" }],
        "stock_complete": true,
    })
}

#[test]
fn an_order_travels_through_the_folder() {
    let s = Shop::new("klasor");
    let id = s.exchange("Ofis");
    assert_eq!(s.names("."), ["bitti", "gelen", "giden", "hata"]);
    s.drop("kapak.svg", KAPAK.as_bytes());
    s.drop("is-1.json", message("m1", 10, "2027-01-20").to_string().as_bytes());
    s.sync(id);
    assert_eq!((s.names("gelen"), s.names("bitti")), (vec![], vec!["is-1.json".into(), "kapak.svg".to_string()]), "{:?}", s.log(id));
    let o = s.order("IE-1001");
    assert_eq!(
        (&o["due"], &o["note"], &o["lines"][0]["quantity"], &o["lines"][0]["code"]),
        (&json!("2027-01-20"), &json!("acele"), &json!(10), &json!("KAPAK"))
    );
    assert!(o["lines"].as_array().unwrap().iter().all(|l| l["item"].is_i64()));
    let x = &s.stocks()[0];
    assert_eq!((&x["code"], &x["count"], &x["heat"], &x["location"]), (&json!("SAC-3"), &json!(9), &json!("H-771"), &json!("Raf 2")));
    let owners = s.call("erp.owners", json!({}));
    assert_eq!(owners["order"][o["id"].to_string()]["name"], "Ofis");
    assert_eq!(s.call("shop.items", json!({}))["items"].as_array().unwrap().len(), 2);

    // Aynı ileti ikinci kez gelir: hiçbir şey değişmez.
    s.drop("is-1 kopya.json", message("m1", 10, "2027-01-20").to_string().as_bytes());
    s.sync(id);
    assert_eq!((s.orders().len(), s.names("hata").len(), s.log(id).last().unwrap().0.as_str()), (1, 0, "repeated"));
    // Aynı kimlikle başka içerik gelirse geri çevrilir ve nedeni yanına yazılır.
    s.drop("is-1.json", message("m1", 99, "2027-01-20").to_string().as_bytes());
    s.sync(id);
    assert_eq!(s.names("hata"), ["is-1.json", "is-1.json.txt"]);
    let why = std::fs::read_to_string(s.folder().join("hata/is-1.json.txt")).unwrap();
    assert!(why.contains("m1"), "{why}");
    assert_eq!(s.order("IE-1001")["lines"][0]["quantity"], 10);

    // Yayım: ERP'ye yerleşim bildirilir.
    let view = s.release(&["IE-1001"], &[x["id"].clone()]);
    s.rest();
    let sheets = view["released"].as_array().unwrap().len();
    let out = s.out();
    assert_eq!((out.len(), &out[0]["kind"], &out[0]["schema"]), (sheets, &json!("released"), &json!("smartnestpro.exchange/1")));
    let pdfs = s.names("giden").iter().filter(|n| n.ends_with(".pdf")).count();
    assert_eq!(pdfs, sheets, "{:?}", s.names("giden"));
    let pdf = s.names("giden").into_iter().find(|n| n.ends_with(".pdf")).unwrap();
    assert!(std::fs::read(s.folder().join("giden").join(pdf)).unwrap().starts_with(b"%PDF-"));

    // Kesim: bir parça bozuk.
    s.cut(1);
    let cut = s.out().into_iter().find(|r| r["kind"] == "cut").unwrap();
    let total = |k: &str| cut["parts"].as_array().unwrap().iter().map(|p| p[k].as_f64().unwrap()).sum::<f64>();
    assert_eq!((total("scrap"), (total("share") * 1e6).round()), (1.0, 1e6), "{cut}");
    let p = &cut["parts"][0];
    assert_eq!((&p["order"], &p["reason"], &p["number"]), (&json!("1001"), &json!("quality"), &json!("IE-1001")));
    assert!(["10", "20"].contains(&p["line"].as_str().unwrap()));
    let u = &cut["sheet"];
    assert_eq!((&u["id"], &u["heat"], &u["sheets"], &u["m2"], &u["kg"]), (&json!("s1"), &json!("H-771"), &json!(1.0), &json!(0.039), &json!(0.9185)));
    assert!(cut["program"]["started"].as_str().unwrap().ends_with('Z') && cut["program"]["seconds"].is_number(), "{cut}");

    // ERP dosyaları almadan önce gelen eski stok sayısı, az önceki kesimi geri getirmez.
    assert_eq!(s.stocks()[0]["count"], 8);
    let mut m = message("m2", 10, "2027-01-20");
    m.as_object_mut().unwrap().remove("parts");
    s.drop("stok.json", m.to_string().as_bytes());
    s.sync(id);
    assert_eq!(s.stocks()[0]["count"], 8, "{:?}", s.log(id));
    // ERP aldı ve kendi sayısını düştü.
    s.names("giden").iter().for_each(|n| std::fs::remove_file(s.folder().join("giden").join(n)).unwrap());
    (m["id"], m["stock"][0]["count"]) = (json!("m3"), json!(8));
    s.drop("stok.json", m.to_string().as_bytes());
    s.sync(id);
    assert_eq!(s.stocks()[0]["count"], 8);
    assert!(s.letters(id).iter().all(|l| l["state"] == "sent" && l["settled"] == true));
}

#[test]
fn a_changed_order_warns_and_never_moves_the_nest() {
    let s = Shop::new("degisen");
    let id = s.exchange("Ofis");
    s.drop("kapak.svg", KAPAK.as_bytes());
    s.drop("1.json", message("m1", 4, "2027-01-20").to_string().as_bytes());
    s.sync(id);
    assert!(s.changes().is_empty());
    let stock = s.stocks()[0]["id"].clone();
    s.release(&["IE-1001"], &[stock]);
    let before = s.call("project.get", json!({}));

    let mut m = message("m2", 6, "2027-01-15");
    m.as_object_mut().unwrap().remove("parts");
    s.drop("2.json", m.to_string().as_bytes());
    s.sync(id);
    let c = s.changes();
    assert_eq!(c.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["due", "quantity"]);
    assert_eq!((&c[1].1["from"], &c[1].1["to"], &c[1].1["released"]), (&json!(4), &json!(6), &json!(4)));
    let after = s.call("project.get", json!({}));
    assert_eq!((&after["released"], &after["parts"][0]["quantity"]), (&before["released"], &before["parts"][0]["quantity"]));
    assert_eq!(after["parts"][0]["tag"]["due"], "2027-01-15");

    // Adet eski değerine dönerse uyarı kendiliğinden kalkar; yeniden değişirse ilk değer görünür.
    (m["id"], m["orders"][0]["lines"][0]["quantity"]) = (json!("m3"), json!(4));
    s.drop("3.json", m.to_string().as_bytes());
    s.sync(id);
    assert_eq!(s.changes().iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["due"]);
    let ids: Vec<Value> = s.call("erp.list", json!({}))["changes"].as_array().unwrap().iter().map(|c| c["id"].clone()).collect();
    assert_eq!(s.call("erp.seen", json!({ "ids": ids }))["changes"], json!([]));

    // ERP'nin alanları burada değiştirilemez, kaydı silinemez; not ve kapatma serbesttir.
    let mut o = s.order("IE-1001");
    o["lines"][0]["quantity"] = json!(50);
    assert_eq!(s.fails("shop.order.set", json!({ "order": o })), "ErpOwns");
    let mut o = s.order("IE-1001");
    o["note"] = json!("ustaya sor");
    s.call("shop.order.set", json!({ "order": o }));
    assert_eq!(s.fails("shop.order.remove", json!({ "id": o["id"] })), "ErpOwns");
    let mut x = s.stocks()[0].clone();
    x["count"] = json!(100);
    assert_eq!(s.fails("shop.stock.set", json!({ "stock": x })), "ErpOwns");
    assert_eq!(s.fails("shop.stock.remove", json!({ "id": x["id"] })), "ErpOwns");

    // Yayımlanmış satır ERP'de silinirse burada kalır, yenisi kesilmez; vazgeçilen sipariş kapanır.
    let lines = m["orders"][0]["lines"].as_array().unwrap().clone();
    (m["id"], m["orders"][0]["lines"]) = (json!("m4"), json!([lines[1]]));
    s.drop("4.json", m.to_string().as_bytes());
    s.sync(id);
    let o = s.order("IE-1001");
    assert_eq!((o["lines"].as_array().unwrap().len(), &o["note"]), (2, &json!("ustaya sor")));
    let (n, c) = s.changes().pop().unwrap();
    assert_eq!((n.as_str(), &c["part"], &c["released"]), ("removed", &json!("Kapak"), &json!(4)));
    (m["id"], m["orders"][0]["state"]) = (json!("m5"), json!("cancelled"));
    s.drop("5.json", m.to_string().as_bytes());
    s.sync(id);
    assert_eq!((&s.order("IE-1001")["closed"], s.changes().pop().unwrap().0.as_str()), (&json!(true), "cancelled"));

    // Bağlantı silinince siparişler ve stok kalır, düzenlenebilir olur.
    s.call("erp.remove", json!({ "id": id }));
    let mut x = s.stocks()[0].clone();
    x["count"] = json!(100);
    s.call("shop.stock.set", json!({ "stock": x }));
    assert_eq!(s.call("erp.owners", json!({}))["order"], json!({}));
}

/// Yayım bildirimi yolda takılır, plaka bu arada kesilir: geç giden bildirim yine planı söyler.
#[test]
fn a_late_release_still_tells_the_plan() {
    let s = Shop::new("gec");
    let id = s.exchange("Ofis");
    s.drop("kapak.svg", KAPAK.as_bytes());
    s.drop("1.json", message("m1", 4, "2027-01-20").to_string().as_bytes());
    s.sync(id);
    let out = s.folder().join("giden");
    std::fs::remove_dir(&out).unwrap();
    std::fs::write(&out, "").unwrap();
    let stock = s.stocks()[0]["id"].clone();
    s.release(&["IE-1001"], &[stock]);
    s.rest();
    s.cut(1);
    assert!(s.letters(id).iter().all(|l| l["state"] != "sent"), "{:?}", s.letters(id));
    std::fs::remove_file(&out).unwrap();
    std::fs::create_dir(&out).unwrap();
    let ids: Vec<Value> = s.letters(id).iter().map(|l| l["id"].clone()).collect();
    s.call("erp.send", json!({ "erp": id, "ids": ids }));
    s.rest();
    let of = |kind: &str| s.out().into_iter().find(|r| r["kind"] == kind).unwrap_or_else(|| panic!("{kind}: {:?}", s.letters(id)));
    let sum = |r: &Value, k: &str| r["parts"].as_array().unwrap().iter().map(|p| p[k].as_u64().unwrap()).sum::<u64>();
    let (plan, cut) = (of("released"), of("cut"));
    assert_eq!((sum(&plan, "scrap"), sum(&cut, "scrap"), sum(&plan, "good")), (0, 1, sum(&cut, "good") + 1));
    assert!(plan["program"]["ended"].as_str().unwrap_or_default().is_empty() && plan["program"]["seconds"].is_null(), "{plan}");
}

#[test]
fn undo_takes_the_message_back() {
    let s = Shop::new("geri");
    let id = s.exchange("Ofis");
    s.drop("kapak.svg", KAPAK.as_bytes());
    s.drop("1.json", message("m1", 4, "2027-01-20").to_string().as_bytes());
    s.sync(id);
    let stock = s.stocks()[0]["id"].clone();
    s.release(&["IE-1001"], &[stock]);
    let program = s.cut(0);
    let clean = |s: &Shop| s.names("giden").iter().for_each(|n| std::fs::remove_file(s.folder().join("giden").join(n)).unwrap());
    assert!(s.names("giden").iter().any(|n| n.starts_with("cut-")));
    // ERP daha almadı: dosya geri çekilir, ERP hiçbir şey görmez.
    s.call("shop.program.uncut", json!({ "id": program }));
    s.rest();
    assert!(s.names("giden").iter().all(|n| n.starts_with("released-")), "{:?}", s.names("giden"));
    assert_eq!(s.stocks()[0]["count"], 9);
    // ERP aldıktan sonra geri alınırsa bildirilir.
    s.call("shop.program.cut", json!({ "id": program }));
    s.rest();
    let first = s.out().into_iter().find(|r| r["kind"] == "cut").unwrap();
    clean(&s);
    s.call("shop.program.uncut", json!({ "id": program }));
    s.rest();
    let undo = s.out().into_iter().find(|r| r["kind"] == "undone").unwrap();
    assert_eq!((&undo["of"], &undo["parts"], undo["id"] != first["id"]), (&first["id"], &first["parts"], true));

    // Kesimden sonra eklenen bozuk parça: gitmiş ileti geri alınır, yenisi gider.
    s.call("shop.program.cut", json!({ "id": program }));
    s.rest();
    clean(&s);
    s.call("floor.scrap", json!({ "program": program, "part": 0, "quantity": 1, "reason": "quality" }));
    s.rest();
    let kinds: Vec<_> = s.out().iter().map(|r| (r["kind"].as_str().unwrap().to_owned(), r["parts"][0]["scrap"].clone())).collect();
    assert_eq!(kinds, [("undone".into(), json!(0)), ("cut".to_owned(), json!(1))]);

    // Bekleme süresi içinde geri alınan kesim hiç gitmez.
    s.call("shop.program.uncut", json!({ "id": program }));
    s.rest();
    clean(&s);
    s.edit(id, |e| e["hold"] = json!(5));
    s.call("shop.program.cut", json!({ "id": program }));
    s.rest();
    assert_eq!(s.letters(id).last().unwrap()["state"], "waiting");
    s.call("shop.program.uncut", json!({ "id": program }));
    s.rest();
    assert_eq!((s.letters(id).last().unwrap()["state"].as_str(), s.out().len()), (Some("cancelled"), 0));
}

#[test]
fn a_trial_writes_nothing_until_asked() {
    let s = Shop::new("deneme");
    let id = s.connect(json!({ "name": "Ofis", "write": false, "setup": { "kind": "folder", "folder": s.folder() } }));
    s.drop("kapak.svg", KAPAK.as_bytes());
    s.drop("1.json", message("m1", 4, "2027-01-20").to_string().as_bytes());
    s.sync(id);
    let stock = s.stocks()[0]["id"].clone();
    s.release(&["IE-1001"], &[stock]);
    s.cut(0);
    assert!(s.names("giden").is_empty());
    let l = s.letters(id);
    assert!(l.iter().all(|l| l["state"] == "dry"));
    let own = s.call("erp.letter", json!({ "id": l.last().unwrap()["id"] }));
    assert_eq!((&own["steps"][0]["what"], &own["steps"][0]["body"]["report"]["kind"]), (&json!("file"), &json!("cut")));
    // Kullanıcı bakıp gönderir; biri "elle işledim" der.
    s.call("erp.send", json!({ "erp": id, "ids": [l.last().unwrap()["id"]] }));
    s.rest();
    assert_eq!(s.out().iter().map(|r| r["kind"].clone()).collect::<Vec<_>>(), ["cut"]);
    s.call("erp.hand", json!({ "erp": id, "ids": [l[0]["id"]] }));
    assert_eq!(s.letters(id).iter().map(|l| l["state"].clone()).filter(|s| s == "hand").count(), 1);
    assert_eq!(s.fails("erp.send", json!({ "erp": id, "ids": [l.last().unwrap()["id"]] })), "ErpSent");
}

#[test]
fn tables_and_broken_files() {
    let s = Shop::new("tablo");
    let id = s.exchange("Ofis");
    let csv = "Sipariş No;Kalem;Müşteri;Termin;Parça Kodu;Parça adı;Adet;Malzeme;Kalınlık (mm);Çizim\nA-7;1;Yıldız Ltd;20.01.2027;KAPAK;Kapak;12;S235;3;kapak.svg\nA-7;2;Yıldız Ltd;20.01.2027;YOK;Çizimsiz;3;SAC-9;;\n";
    s.drop("kapak.svg", KAPAK.as_bytes());
    s.drop("siparis.csv", csv.as_bytes());
    s.drop("bozuk.json", b"{ \"schema\": ");
    s.drop("yabanci.json", b"{ \"orders\": [] }");
    s.drop("eksik.csv", "Sipariş No;Adet\nA-8;1\n".as_bytes());
    let mut m = message("yol", 1, "2027-01-20");
    m["parts"][0]["drawing"]["file"] = json!("..\\..\\veri\\ayarlar.db");
    s.drop("yol.json", m.to_string().as_bytes());
    s.drop("not.txt", b"okunmaz");
    s.sync(id);
    let o = s.order("A-7");
    assert_eq!(
        (&o["due"], &o["lines"][0]["quantity"], o["lines"][0]["item"].is_i64(), &o["lines"][1]["item"]),
        (&json!("2027-01-20"), &json!(12), true, &Value::Null),
        "{:?}",
        s.log(id)
    );
    assert_eq!(s.orders().len(), 1);
    let bad: Vec<_> = s.names("hata").into_iter().filter(|n| !n.ends_with(".txt")).collect();
    assert_eq!(bad, ["bozuk.json", "eksik.csv", "yabanci.json", "yol.json"]);
    assert_eq!((s.names("gelen"), s.site(id)["status"]["bare"].clone()), (vec!["not.txt".to_owned()], json!(1)));
    assert!(s.1.join("veri/ayarlar.db").is_file());

    // Çizimsiz satıra kütüphaneden parça bağlanır; malzeme kodu eşleme bekler.
    let item = o["lines"][0]["item"].clone();
    let after = s.call("erp.item", json!({ "line": o["lines"][1]["id"], "item": item }));
    assert_eq!(after[0]["lines"][1]["item"], item);
    let t = s.call("erp.map", json!({ "id": id }));
    assert_eq!((&t[0]["code"], &t[0]["map"]["set"]), (&json!("SAC-9"), &json!(false)));
}

// ---------------------------------------------------------------- yerel API

struct Got {
    status: u16,
    body: Value,
}

fn plain(port: u16, text: &str, body: &[u8]) -> Got {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    s.write_all(text.as_bytes()).unwrap();
    // Sunucu büyük gövdeyi okumadan yanıtlayıp kapatabilir.
    s.write_all(body).ok();
    let mut all = vec![];
    s.read_to_end(&mut all).ok();
    let at = all.windows(4).position(|w| w == b"\r\n\r\n").map_or(all.len(), |i| i + 4);
    let status = String::from_utf8_lossy(&all[..at]).split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    Got { status, body: serde_json::from_slice(&all[at..]).unwrap_or(Value::Null) }
}

fn ask(port: u16, key: &str, method: &str, path: &str, body: &[u8]) -> Got {
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {key}\r\nAccept-Language: tr\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    plain(port, &head, body)
}

/// Atölye ekranı ve yerel API aynı kapıyı kullanır; testlerde boş bir kapı seçilir.
fn port(s: &Shop) -> u16 {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut set = s.call("floor.get", json!({}))["board"]["set"].clone();
    set["port"] = json!(port);
    s.call("board.set", json!({ "board": set }));
    port
}

#[test]
fn an_erp_calls_the_local_api() {
    let s = Shop::new("api");
    let port = port(&s);
    let id = s.connect(json!({ "name": "Betik", "setup": { "kind": "rest" } }));
    // Anahtar üretilmeden kapı açılmaz.
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    let made = s.call("erp.key", json!({ "id": id }));
    let key = made["made"].as_str().unwrap().to_owned();
    assert!(key.starts_with("snp_") && key.len() == 68);
    assert_eq!((&made["rest"]["running"], &made["rest"]["links"][0]), (&json!(true), &json!(format!("http://127.0.0.1:{port}/erp/v1/"))));
    assert!(!s.call("erp.list", json!({})).to_string().contains(&key));

    assert_eq!(ask(port, "yanlış", "GET", "/erp/v1/", b"").status, 401);
    // Anahtarı olmayanın büyük gövdesi okunmaz.
    assert_eq!(ask(port, "yanlış", "POST", "/erp/v1/messages", &vec![b' '; 200_000]).status, 401);
    // Atölye ekranı kapalıdır; açık olsaydı da şifresiz bağlantıya yanıt vermezdi.
    assert_eq!(ask(port, &key, "GET", "/", b"").status, 404);
    assert_eq!(ask(port, &key, "GET", "/api/state", b"").status, 404);
    let hello = ask(port, &key, "GET", "/erp/v1/", b"");
    assert_eq!((hello.status, &hello.body["schema"], &hello.body["connection"]), (200, &json!("smartnestpro.exchange/1"), &json!("Betik")));

    let mut m = message("m1", 4, "2027-01-20");
    m["parts"][0]["drawing"] = json!({ "name": "kapak.svg", "data": BASE64.encode(KAPAK), "stamp": " ".repeat(100_000) });
    let got = ask(port, &key, "POST", "/erp/v1/messages", m.to_string().as_bytes());
    assert_eq!((got.status, &got.body["orders"], &got.body["parts"], &got.body["stock"]), (200, &json!(1), &json!(2), &json!(1)), "{}", got.body);
    assert_eq!(ask(port, &key, "POST", "/erp/v1/messages", m.to_string().as_bytes()).body["repeated"], true);
    m["orders"][0]["note"] = json!("başka");
    let twice = ask(port, &key, "POST", "/erp/v1/messages", m.to_string().as_bytes());
    assert_eq!((twice.status, &twice.body["code"]), (409, &json!("ErpRepeated")));
    let bad = ask(port, &key, "POST", "/erp/v1/messages", b"<x/>");
    assert_eq!(bad.status, 422);
    assert!(bad.body["message"].as_str().unwrap().chars().count() > 10);
    assert_eq!((ask(port, &key, "PUT", "/erp/v1/orders", b"").status, ask(port, &key, "GET", "/erp/v1/x", b"").status), (405, 404));

    let stock = s.stocks()[0]["id"].clone();
    s.release(&["IE-1001"], &[stock]);
    let program = s.cut(1);
    let list = ask(port, &key, "GET", "/erp/v1/messages", b"").body;
    let own = list["messages"].as_array().unwrap();
    let cut = own.iter().find(|r| r["kind"] == "cut").unwrap();
    assert_eq!((cut["program"]["number"].is_string(), &cut["parts"][0]["scrap"]), (true, &json!(1)));
    assert!(BASE64.decode(cut["report"]["data"].as_str().unwrap()).unwrap().starts_with(b"%PDF-"));
    // Onaylanana kadar yeniden verilir; onay iki kez gelebilir.
    assert_eq!(ask(port, &key, "GET", "/erp/v1/messages", b"").body["messages"].as_array().unwrap().len(), own.len());
    let uid = cut["id"].as_str().unwrap();
    for _ in 0..2 {
        assert_eq!(ask(port, &key, "POST", &format!("/erp/v1/messages/{uid}/done"), b"").status, 200);
    }
    assert_eq!(ask(port, &key, "POST", "/erp/v1/messages/yok/done", b"").status, 404);
    let left = ask(port, &key, "GET", "/erp/v1/messages", b"").body;
    assert_eq!(left["messages"].as_array().unwrap().len(), own.len() - 1);
    let orders = ask(port, &key, "GET", "/erp/v1/orders", b"").body;
    let lines = orders["orders"][0]["lines"].as_array().unwrap();
    assert_eq!((&orders["orders"][0]["id"], lines.iter().map(|l| l["cut"].as_u64().unwrap()).sum::<u64>() > 0), (&json!("1001"), true));
    s.call("shop.program.uncut", json!({ "id": program }));
    s.rest();
    let list = ask(port, &key, "GET", "/erp/v1/messages", b"").body;
    assert!(list["messages"].as_array().unwrap().iter().any(|r| r["kind"] == "undone" && r["of"] == uid), "{list}");

    // Yenilenen anahtar eskisini geçersiz kılar; kapatılan bağlantı kapıyı kapatır.
    let new = s.call("erp.key", json!({ "id": id }))["made"].as_str().unwrap().to_owned();
    assert_eq!((ask(port, &key, "GET", "/erp/v1/", b"").status, ask(port, &new, "GET", "/erp/v1/", b"").status), (401, 200));
    s.edit(id, |e| e["on"] = json!(false));
    // Linux'ta aynı anda başlatılan bir alt süreç kapıyı kısa bir an açık tutabilir.
    let t = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_ok() {
        assert!(t.elapsed() < Duration::from_secs(5), "kapı açık kaldı");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---------------------------------------------------------------- ERPNext, Odoo, Fulcrum

/// Eşleme tablosundaki ilk satırı onaylar.
fn map(s: &Shop, id: i64, code: &str, more: Value) {
    let t = s.call("erp.map", json!({ "id": id }));
    let row = t.as_array().unwrap().iter().find(|r| r["code"] == code).unwrap_or_else(|| panic!("{t}"));
    let mut m = row["map"].clone();
    for from in [&row["guess"], &more] {
        for (k, v) in from
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, v)| !["name", "unit", "set", "skip"].contains(&k.as_str()) && **v != json!("") && **v != json!(0.0))
        {
            m[k] = v.clone();
        }
    }
    m["set"] = json!(true);
    s.call("erp.map.set", json!({ "id": id, "code": code, "map": m }));
}

#[test]
fn erpnext_from_work_order_to_stock_entry() {
    let server = Server::start(Erpnext::sample());
    let e = &server.erp;
    e.order("MFG-WO-1", "KAPAK", 8.0, "SAC-3", 0.25);
    e.attach("Item", "KAPAK", "kapak.svg", KAPAK.as_bytes());
    let s = Shop::new("erpnext");
    let setup = json!({ "kind": "erpnext", "url": server.url, "user": sahte::erpnext::KEY, "group": "Sac", "stock": true });
    // Denemek kaydetmez; yanlış anahtar anlaşılır bir hatadır.
    let hello = s.call("erp.test", json!({ "erp": { "name": "ERPNext", "setup": setup }, "secret": "gizli" }));
    assert_eq!((&hello["orders"], &hello["sheets"], &hello["version"]), (&json!(1), &json!(2), &json!("16.4.0")));
    let wrong = s.0.call("erp.test", json!({ "erp": { "name": "ERPNext", "setup": setup }, "secret": "x" })).unwrap_err();
    assert!(wrong["message"].as_str().unwrap().contains("ERPNext"), "{wrong}");
    let id = s.connect(json!({ "name": "ERPNext", "setup": setup, "secret": "gizli" }));
    let shown = s.call("erp.list", json!({})).to_string();
    assert!(!shown.contains("gizli") && s.site(id)["status"]["has_secret"] == true);

    // Sac daha eşlenmedi: stokta yok, parça malzemesini ERP'deki adıyla taşır.
    let o = s.order("MFG-WO-1");
    assert_eq!((&o["due"], &o["lines"][0]["quantity"], s.stocks().len()), (&json!("2027-01-20"), &json!(8), 0), "{:?}", s.log(id));
    assert_eq!(s.site(id)["status"]["unmapped"], 2);
    let t = s.call("erp.map", json!({ "id": id }));
    assert_eq!(
        (&t[0]["code"], &t[0]["guess"]["thickness"], &t[0]["guess"]["width"], &t[0]["known_unit"]),
        (&json!("SAC-3"), &json!(3.0), &json!(260.0), &json!(true))
    );
    // Yoğunluğu bilinmeyen malzemede kilo plakaya çevrilemez; tablo bunu söyler.
    map(&s, id, "SAC-3", json!({ "material": "Bilinmeyen" }));
    let row = |s: &Shop| s.call("erp.map", json!({ "id": id })).as_array().unwrap().iter().find(|r| r["code"] == "SAC-3").unwrap().clone();
    assert_eq!((&row(&s)["one"], s.stocks().len()), (&Value::Null, 0));
    map(&s, id, "SAC-3", json!({ "material": "Çelik S235JR" }));
    assert!((row(&s)["one"].as_f64().unwrap() - 0.918_45).abs() < 1e-9);
    // 100 kg, plakası 0,9185 kg: 108 tam plaka.
    let x = &s.stocks()[0];
    assert_eq!((&x["count"], &x["material"], &x["thickness"], &x["heat"]), (&json!(108), &json!("Çelik S235JR"), &json!(3.0), &json!("H-771")), "{x}");

    s.release(&["MFG-WO-1"], &[x["id"].clone()]);
    assert!(s.letters(id).is_empty(), "ERPNext yayımı ayrı kayıt olarak tutmaz");
    s.cut(1);
    let entries = e.all("Stock Entry");
    assert_eq!(entries.len(), 1, "{:?}", s.log(id));
    let row = &entries[0]["items"][0];
    assert_eq!(
        (&row["qty"], &row["batch_no"], &entries[0]["items"][1]["qty"], &entries[0]["process_loss_qty"]),
        (&json!(0.919), &json!("H-771"), &json!(3.0), &json!(1))
    );
    let l = s.letters(id).pop().unwrap();
    assert_eq!((&l["state"], &l["draft"], &l["names"][0]), (&json!("sent"), &json!(true), &entries[0]["name"]));

    // Taslak ERP stoğunu değiştirmez: buradaki sayı kesimi düşmüş kalır. Onaylanınca iki taraf eşitlenir.
    s.sync(id);
    assert_eq!(s.stocks()[0]["count"], 107);
    let name = entries[0]["name"].as_str().unwrap().to_owned();
    e.edit("Stock Entry", &name, |d| d["docstatus"] = json!(1));
    e.edit("Bin", "b1", |b| b["actual_qty"] = json!(99.081));
    s.sync(id);
    assert_eq!((&s.stocks()[0]["count"], &s.letters(id)[0]["settled"]), (&json!(107), &json!(true)));

    // İkinci plaka: yanıt yolda kaybolur; program kapanıp açılsa da kayıt bir kez yazılır.
    let n = server.log().iter().filter(|l| l.starts_with("POST /api/resource")).count();
    assert_eq!(n, 1);
    server.cut(1, true);
    s.cut(0);
    assert!(server.was_cut());
    let l = s.letters(id).pop().unwrap();
    assert_eq!((&l["state"], l["message"].is_string()), (&json!("waiting"), true), "{l}");
    s.call("erp.send", json!({ "erp": id, "ids": [l["id"]] }));
    s.rest();
    assert_eq!((e.all("Stock Entry").len(), &s.letters(id).pop().unwrap()["state"]), (2, &json!("sent")));
    // ERP'nin kendi dosyası yanında rapor da var, emir başına plaka sayısı kadar.
    assert_eq!(e.all("File").iter().filter(|f| f["attached_to_doctype"] == "Work Order").count(), 2);

    // Emir ERP'de büyür: uyarı çıkar, damga değişmeyince ikinci kez çıkmaz.
    e.edit("Work Order", "MFG-WO-1", |o| o["qty"] = json!(12.0));
    s.sync(id);
    s.sync(id);
    let c = s.changes();
    assert_eq!((c.len(), c[0].0.as_str(), &c[0].1["from"], &c[0].1["to"]), (1, "quantity", &json!(8), &json!(12)));

    // Adres değişince eski anahtar yeni adrese gitmez.
    s.edit(id, |x| x["setup"]["url"] = json!("http://127.0.0.1:9"));
    let v = s.site(id);
    assert_eq!((&v["status"]["has_secret"], v["status"]["fault"].is_string()), (&json!(false), true));
}

#[test]
fn odoo_from_order_to_consumption() {
    let server = Server::start(Odoo::sample());
    let o = &server.erp;
    o.order(3, 51, 8.0, 0.25);
    o.attach("product.template", 151, "kapak.svg", KAPAK.as_bytes());
    let s = Shop::new("odoo");
    let setup = json!({ "kind": "odoo", "url": server.url, "group": "Sac", "stock": true });
    let id = s.connect(json!({ "name": "Odoo", "setup": setup, "secret": "gizli" }));
    map(&s, id, "41", json!({}));
    let x = s.stocks()[0].clone();
    assert_eq!((&x["count"], &x["code"]), (&json!(108), &json!("SAC-3-H-771")));
    s.release(&["WH/MO/00003"], &[x["id"].clone()]);
    s.cut(0);
    s.cut(0);
    let (mo, mv) = (o.get("mrp.production", 3), o.get("stock.move", 30));
    assert_eq!((&mo["qty_producing"], &mv["quantity"]), (&json!(8.0), &json!(1.838)), "{:?}", s.log(id));
    assert_eq!(o.all("mail.message").len(), 2);
    // Emir kapanana kadar tüketim Odoo'nun stoğundan düşmez.
    s.sync(id);
    assert_eq!((&s.stocks()[0]["count"], &s.letters(id)[0]["settled"]), (&json!(106), &json!(false)));
    let p = s.call("shop.programs", json!({}))[0]["id"].clone();
    s.call("shop.program.uncut", json!({ "id": p }));
    s.rest();
    assert_eq!((o.get("mrp.production", 3)["qty_producing"].clone(), o.get("stock.move", 30)["quantity"].clone()), (json!(4.0), json!(0.919)));
    o.edit("mrp.production", 3, |m| m["state"] = json!("done"));
    o.edit("stock.quant", 1, |q| q["quantity"] = json!(99.081));
    s.sync(id);
    assert_eq!((&s.stocks()[0]["count"], &s.order("WH/MO/00003")["closed"], s.changes().pop().unwrap().0.as_str()), (&json!(107), &json!(true), "closed"));
}

#[test]
fn fulcrum_from_job_to_remnants() {
    let server = Server::start(Fulcrum::sample());
    let f = &server.erp;
    f.order(1, "KAPAK", 8.0);
    sahte::lock(&f.drawings).insert("cizim-KAPAK".into(), KAPAK.as_bytes().to_vec());
    let s = Shop::new("fulcrum");
    let setup = json!({ "kind": "fulcrum", "url": server.url, "stock": true });
    let id = s.connect(json!({ "name": "Fulcrum", "setup": setup, "secret": "gizli" }));
    let x = s.stocks()[0].clone();
    assert_eq!((&x["material"], &x["grade"], &x["thickness"], &x["count"]), (&json!("S235"), &json!("JR"), &json!(3.0), &json!(9)), "{:?}", s.log(id));
    s.release(&["Job 1"], &[x["id"].clone()]);
    s.rest();
    let state = f.state();
    let order = state["orders"].as_object().unwrap().values().next().unwrap_or_else(|| panic!("{:?}", s.log(id))).clone();
    // İki plakanın yerleşimi tek iş emrinde.
    assert_eq!((state["orders"].as_object().unwrap().len(), order["nest"]["plates"].as_array().unwrap().len()), (1, 2));
    s.cut(0);
    let state = f.state();
    assert_eq!((&state["jobs"][0][1], &state["stock"], state["files"].as_array().unwrap().len()), (&json!(4.0), &json!(8.0), 1), "{:?}", s.log(id));
    // Fulcrum stoğu hemen düşer; bizde ikinci kez düşülmez.
    s.sync(id);
    assert_eq!((&s.stocks()[0]["count"], &s.letters(id).last().unwrap()["settled"]), (&json!(8), &json!(true)));
    // Geri alma Fulcrum'da elle yapılır: uyarı çıkar.
    let p = s.call("shop.programs", json!({})).as_array().unwrap().iter().find(|p| p["state"] == "cut").unwrap()["id"].clone();
    s.call("shop.program.uncut", json!({ "id": p }));
    s.rest();
    let (kind, d) = s.changes().pop().unwrap();
    assert_eq!((kind.as_str(), &d["why"]), ("manual", &json!("undo")));
    server.log();
}
