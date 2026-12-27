//! Hazır şekil ve parça listesi: komuttan projeye.
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use snp_app::{App, Config, Tools};

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş")
}

fn app(name: &str) -> (App, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    (App::new(Config { exe: worker(), tools: Tools::default(), data: dir.join("veri") }).unwrap(), dir)
}

fn part<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["parts"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("{name} yok: {}", v["parts"]))
}

fn near(v: &Value, want: [f64; 2]) -> bool {
    (0..2).all(|i| (v[i].as_f64().unwrap() - want[i]).abs() < 1e-6)
}

#[test]
fn hazir_sekil_eklenir_degisir_geri_alinir() {
    let (app, dir) = app("sekil");
    let call = |name: &str, a: Value| app.call(name, a).unwrap();
    let flange = json!({ "kind": "flange", "outer": 200, "inner": 90, "count": 8, "hole": 14, "circle": 160 });
    let p = call("intake.shape.preview", json!({ "recipe": flange }));
    assert!(p["rings"].as_array().unwrap().len() == 10 && near(&p["size"], [200.0, 200.0]), "{p}");
    let net = std::f64::consts::PI * (100.0f64.powi(2) - 45.0f64.powi(2) - 8.0 * 49.0);
    assert!((p["area"].as_f64().unwrap() - net).abs() < 1.0);
    let bad = call("intake.shape.preview", json!({ "recipe": { "kind": "disc", "outer": 50, "inner": 60 } }));
    assert_eq!((bad["problems"][0]["field"].as_str(), bad["rings"].is_null()), (Some("inner"), true));

    let v = call("intake.shape.add", json!({ "recipe": flange, "name": "Flanş: DN80", "quantity": 12 }));
    let one = part(&v, "Flanş DN80");
    assert_eq!((one["quantity"].as_u64(), one["holes"].as_u64(), v["files"][0]["confirmed"].as_bool()), (Some(12), Some(9), Some(true)));
    let v = call("intake.shape.add", json!({ "recipe": { "kind": "rect", "width": 300, "height": 200 }, "name": "", "quantity": 1 }));
    assert_eq!(v["parts"][1]["name"], "300 x 200");

    // Ölçüsü değişen şekil adını, adedini ve kimliğini korur.
    let id = v["files"][0]["id"].clone();
    assert_eq!(call("intake.shape.get", json!({ "id": id }))["outer"], 200.0);
    let mut wider = flange.clone();
    wider["outer"] = json!(220);
    let changed = call("intake.shape.set", json!({ "id": id, "recipe": wider }));
    let two = part(&changed, "Flanş DN80");
    assert_eq!(changed["parts"][0]["name"], "Flanş DN80", "listede yeri değişmez");
    assert!(near(&two["size"], [220.0, 220.0]) && two["quantity"] == 12 && two["id"] == one["id"], "{two}");
    assert!(near(&part(&call("undo", json!({})), "Flanş DN80")["size"], [200.0, 200.0]));
    app.call("intake.shape.set", json!({ "id": id, "recipe": { "kind": "disc", "outer": 0 } })).unwrap_err();
    app.call("intake.shape.add", json!({ "recipe": flange, "name": "a", "quantity": 0 })).unwrap_err();

    // Kaydedilip açılan projede tarif durur.
    let file = dir.join("iş.snest");
    call("project.save", json!({ "path": file }));
    call("project.open", json!({ "path": file }));
    assert_eq!(call("intake.shape.get", json!({ "id": id }))["kind"], "flange");
}

const DISC: &str =
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="80mm" height="80mm" viewBox="0 0 80 80"><circle cx="40" cy="40" r="40" fill="none" stroke="red"/></svg>"#;

#[test]
fn liste_gunceller_okur_ekler() {
    let (app, dir) = app("liste");
    let call = |name: &str, a: Value| app.call(name, a).unwrap();
    std::fs::write(dir.join("kapak.svg"), DISC).unwrap();
    std::fs::write(dir.join("taban.svg"), DISC).unwrap();
    call("files.add", json!({ "paths": [dir.join("kapak.svg")] }));
    let list = dir.join("liste.csv");
    let text = "Kod;Parça Adı;Adet;En;Boy;Malzeme;Kalınlık;Dosya;Müşteri;Sipariş No;Termin\n\
                K-1;Kapak;4;;;DKP;2;kapak.svg;Örnek A;S-10;31.12.2026\n\
                K-1;Kapak;3;;;DKP;2;kapak.svg;Örnek B;S-11;15.01.2027\n\
                T-1;Taban;2;;;DKP;2;taban;Örnek A;S-10;\n\
                R-1;Raf;6;400,5;250;DKP;2;;;;\n\
                Y-1;Yok;1;;;DKP;2;yok.dxf;;;\n";
    std::fs::write(&list, text).unwrap();
    let t = call("intake.table.read", json!({ "path": list }));
    assert_eq!((t["header"].as_u64(), t["known"].as_bool(), t["map"][0].as_str(), t["map"][9].as_str()), (Some(0), Some(false), Some("code"), Some("order")));
    let choice = json!({ "path": list, "header": 0, "map": t["map"] });
    let mut dry = choice.clone();
    dry["dry"] = json!(true);
    let s = call("intake.table.apply", dry);
    assert_eq!([&s["update"], &s["load"], &s["create"], &s["pieces"]].map(|v| v.as_u64().unwrap()), [2, 1, 1, 15], "{s}");
    assert_eq!(s["missing"], json!([{ "line": 6, "name": "Yok" }]));
    assert_eq!(call("project.get", json!({}))["parts"].as_array().unwrap().len(), 1);

    let r = call("intake.table.apply", choice.clone());
    assert_eq!((r["errors"].as_array().unwrap().len(), r["added"].as_array().unwrap().len()), (0, 1), "{r}");
    let v = &r["view"];
    let cover = part(v, "kapak");
    assert_eq!(
        (cover["quantity"].as_u64(), cover["tag"]["customer"].as_str(), cover["tag"]["order"].as_str()),
        (Some(7), Some("Örnek A, Örnek B"), Some("S-10, S-11"))
    );
    assert_eq!((cover["tag"]["due"].as_str(), cover["tag"]["code"].as_str()), (Some("2026-12-31"), Some("K-1")));
    assert_eq!(part(v, "Taban")["quantity"], 2);
    assert!(near(&part(v, "Raf")["size"], [400.5, 250.0]) && part(v, "Raf")["quantity"] == 6);
    assert_eq!((v["material"].as_str(), v["thickness"].as_f64()), (Some("DKP"), Some(2.0)));

    // Yeniden alınan liste adedi yeniler, toplamaz; hepsi tek geri alma adımıdır.
    let again = call("intake.table.apply", choice);
    assert_eq!((part(&again["view"], "kapak")["quantity"].as_u64(), again["view"]["parts"].as_array().unwrap().len()), (Some(7), 3));
    call("undo", json!({}));
    let back = call("undo", json!({}));
    assert_eq!((back["parts"].as_array().unwrap().len(), part(&back, "kapak")["quantity"].as_u64()), (1, Some(1)));
}

#[test]
fn duzeltilen_esleme_hatirlanir_malzeme_secilir() {
    use base64::Engine as _;
    let (app, _) = app("esleme");
    let call = |name: &str, a: Value| app.call(name, a).unwrap();
    let data = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    let text = "Alan 1;Adet;En;Boy;Malzeme;Kalınlık\nA;1;100;50;DKP;2\nB;2;100;60;DKP;3\nC;1;100;70;DKP;2\n";
    let list = json!({ "name": "liste.csv", "data": data(text) });
    let t = call("intake.table.read", list.clone());
    assert_eq!(t["map"][0], Value::Null);
    let mut a = list;
    a["header"] = json!(0);
    a["map"] = json!(["name", "quantity", "width", "height", "material", "thickness"]);
    a["group"] = json!("DKP 2 mm");
    let r = call("intake.table.apply", a);
    assert_eq!((r["groups"].clone(), r["create"].as_u64()), (json!([["DKP 2 mm", 2], ["DKP 3 mm", 1]]), Some(2)));
    assert_eq!(r["view"]["thickness"], 2.0);
    let t = call("intake.table.read", json!({ "name": "yeni.csv", "data": data(&text.replace("A;1", "Z;9")) }));
    assert_eq!((t["known"].as_bool(), t["map"][0].as_str()), (Some(true), Some("name")));
    for bad in ["", "PK\u{3}\u{4}bozuk"] {
        app.call("intake.table.read", json!({ "name": "a.xlsx", "data": data(bad) })).unwrap_err();
    }
}
