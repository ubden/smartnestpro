//! Aynı yol gerçek bir ERP kurulumunda. Adres verilmedikçe atlanır:
//!
//! - Odoo 19: `SNP_ODOO_URL`, `SNP_ODOO_DB`, `SNP_ODOO_KEY`
//! - ERPNext: `SNP_ERPNEXT_URL`, `SNP_ERPNEXT_USER` (API Key), `SNP_ERPNEXT_SECRET`
//!
//! Testler o kurulumda ürün, reçete, stok ve üretim emri açar; yalnız deneme kurulumunda çalıştırılır.
use super::*;

struct Http(ureq::Agent, String, Vec<(&'static str, String)>);

impl Http {
    fn new(url: &str, headers: Vec<(&'static str, String)>) -> Self {
        let agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(120))).build();
        Self(agent.into(), url.trim_end_matches('/').into(), headers)
    }

    fn json(&self, method: &str, path: &str, body: &Value) -> Value {
        let mut r = ureq::http::Request::builder().method(method).uri(format!("{}{path}", self.1));
        // Frappe, sözlük olmayan bir JSON gövdesini GET isteğinde bile geri çevirir.
        let text = if body.is_null() { String::new() } else { body.to_string() };
        if !text.is_empty() {
            r = r.header("Content-Type", "application/json");
        }
        for (k, v) in &self.2 {
            r = r.header(*k, v);
        }
        let mut a = self.0.run(r.body(text).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"));
        let text = a.body_mut().read_to_string().unwrap();
        assert!(a.status().is_success(), "{method} {path}: {} {}", a.status(), text.chars().take(1500).collect::<String>());
        serde_json::from_str(&text).unwrap_or_default()
    }
}

/// Ayar yoksa test atlanır; biri eksikse hata olur, sessizce geçmez.
fn wanted<const N: usize>(names: [&str; N]) -> Option<[String; N]> {
    std::env::var(names[0]).ok().filter(|v| !v.is_empty())?;
    Some(names.map(|n| std::env::var(n).unwrap_or_else(|_| panic!("{n} yok"))))
}

/// Her koşuda ayrı kayıtlar: aynı kurulumda yinelenebilir.
fn tag() -> String {
    (SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() % 10_000_000).to_string()
}

/// Odoo kilogramı iki basamağa yuvarlar.
fn near(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 0.011)
}

#[test]
fn real_odoo() {
    let Some([url, database, key]) = wanted(["SNP_ODOO_URL", "SNP_ODOO_DB", "SNP_ODOO_KEY"]) else { return eprintln!("SNP_ODOO_URL yok, atlandı") };
    let h = Http::new(&url, vec![("Authorization", format!("bearer {key}")), ("X-Odoo-Database", database.clone())]);
    let call = |model: &str, method: &str, body: Value| h.json("POST", &format!("/json/2/{model}/{method}"), &body);
    let make = |model: &str, v: Value| call(model, "create", json!({ "vals_list": [v] }))[0].as_i64().unwrap_or_else(|| panic!("{model} açılmadı"));
    let find = |model: &str, domain: Value| call(model, "search", json!({ "domain": domain, "limit": 1 }))[0].as_i64().unwrap_or_else(|| panic!("{model} yok"));
    let read = |model: &str, id: i64, fields: &[&str]| call(model, "read", json!({ "ids": [id], "fields": fields }))[0].clone();
    let n = tag();
    let (group, kg) =
        (format!("Sac {n}"), call("uom.uom", "search_read", json!({ "domain": [["name", "in", ["kg", "KG"]]], "fields": ["id"] }))[0]["id"].clone());

    // Plaka: dökümü izlenen, kilosu sayılan ürün; 100 kg.
    let category = make("product.category", json!({ "name": group }));
    let sheet = make(
        "product.product",
        json!({ "name": "Sac S235JR 3 mm 260x150", "default_code": format!("SAC-{n}"), "type": "consu", "is_storable": true, "tracking": "lot", "uom_id": kg, "categ_id": category, "standard_price": 1.5 }),
    );
    let cover = make("product.product", json!({ "name": "Kapak", "default_code": format!("KAPAK-{n}"), "type": "consu", "is_storable": true }));
    let template = read("product.product", cover, &["product_tmpl_id"])["product_tmpl_id"][0].clone();
    make(
        "ir.attachment",
        json!({ "name": "kapak.svg", "res_model": "product.template", "res_id": template, "datas": BASE64.encode(KAPAK), "mimetype": "image/svg+xml" }),
    );
    let lot = make("stock.lot", json!({ "name": format!("H-{n}"), "product_id": sheet }));
    let place = find("stock.location", json!([["usage", "=", "internal"]]));
    let quant = make("stock.quant", json!({ "product_id": sheet, "location_id": place, "lot_id": lot, "inventory_quantity": 100.0 }));
    call("stock.quant", "action_apply_inventory", json!({ "ids": [quant] }));
    let bom = make(
        "mrp.bom",
        json!({ "product_tmpl_id": template, "product_qty": 1.0, "bom_line_ids": [[0, 0, { "product_id": sheet, "product_qty": 0.25, "product_uom_id": kg }]] }),
    );
    let order = make("mrp.production", json!({ "product_id": cover, "product_qty": 8.0, "bom_id": bom }));
    call("mrp.production", "action_confirm", json!({ "ids": [order] }));
    call("mrp.production", "action_assign", json!({ "ids": [order] }));
    let o = read("mrp.production", order, &["name", "move_raw_ids", "state"]);
    let (name, supply) = (o["name"].as_str().unwrap().to_owned(), o["move_raw_ids"][0].as_i64().unwrap());

    let s = Shop::new("gercek-odoo");
    let setup = json!({ "kind": "odoo", "url": url, "database": database, "group": group, "stock": true });
    let wrong = s.0.call("erp.test", json!({ "erp": { "name": "Odoo", "setup": setup }, "secret": "yanlis" })).unwrap_err();
    assert_eq!(wrong["message"].as_str().map(|m| m.contains("Odoo")), Some(true), "{wrong}");
    let hello = s.call("erp.test", json!({ "erp": { "name": "Odoo", "setup": setup }, "secret": key }));
    println!("Odoo: {hello}");
    assert_eq!(hello["sheets"], 1);
    // Önce deneme kipi: Odoo'da hiçbir şey değişmez.
    let id = s.connect(json!({ "name": "Odoo", "write": false, "setup": setup, "secret": key }));
    map(&s, id, &sheet.to_string(), json!({ "material": "Çelik S235JR" }));
    let x = s.stocks().into_iter().find(|x| x["heat"] == format!("H-{n}")).unwrap_or_else(|| panic!("{:?}", s.log(id)));
    assert_eq!((&x["count"], &x["thickness"]), (&json!(108), &json!(3.0)), "{x}");
    let line = s.order(&name)["lines"][0].clone();
    assert_eq!((&line["quantity"], &line["code"], line["item"].is_i64()), (&json!(8), &json!(format!("KAPAK-{n}")), true), "{:?}", s.log(id));
    s.release(&[&name], &[x["id"].clone()]);
    s.cut(0);
    let l = s.letters(id).pop().unwrap();
    assert_eq!(l["state"], "dry", "{l}");
    let state = |f: &str| read("mrp.production", order, &[f])[f].clone();
    let used = || read("stock.move", supply, &["quantity"])["quantity"].clone();
    assert_eq!(state("qty_producing"), json!(0.0));

    // Yazma açılır, bekleyen sonuç gönderilir, ikinci plaka kesilir.
    s.edit(id, |e| e["write"] = json!(true));
    s.call("erp.send", json!({ "erp": id, "ids": [l["id"]] }));
    s.rest();
    assert_eq!(state("qty_producing"), json!(4.0), "{:?}", s.letters(id));
    assert!(near(&used(), 0.919), "{}", used());
    s.cut(0);
    assert_eq!(state("qty_producing"), json!(8.0), "{:?}", s.letters(id));
    assert!(near(&used(), 1.838), "{}", used());
    let notes = call(
        "mail.message",
        "search_read",
        json!({ "domain": [["model", "=", "mrp.production"], ["res_id", "=", order], ["body", "ilike", "SmartNestPro"]], "fields": ["body", "attachment_ids"] }),
    );
    assert_eq!(notes.as_array().unwrap().len(), 2, "{notes}");
    assert!(notes.as_array().unwrap().iter().all(|m| m["attachment_ids"].as_array().is_some_and(|a| a.len() == 1)), "{notes}");

    // Son kesim geri alınır, yeniden kesilir; emir Odoo'nun kendi düğmesiyle kapanır.
    let cut = || s.call("shop.programs", json!({})).as_array().unwrap().iter().find(|p| p["state"] == "cut").unwrap()["id"].clone();
    s.call("shop.program.uncut", json!({ "id": cut() }));
    s.rest();
    assert_eq!(state("qty_producing"), json!(4.0), "{:?}", s.letters(id));
    assert!(near(&used(), 0.919), "{}", used());
    s.edit(id, |e| e["setup"]["submit"] = json!(true));
    s.cut(0);
    assert_eq!((state("state"), state("qty_produced")), (json!("done"), json!(8.0)), "{:?} {:?}", s.letters(id), s.changes());
    s.sync(id);
    assert_eq!(s.order(&name)["closed"], true);
    let left = call("stock.quant", "search_read", json!({ "domain": [["product_id", "=", sheet], ["location_id", "=", place]], "fields": ["quantity"] }));
    assert!(near(&left[0]["quantity"], 98.162), "{left}");
    // 98,162 kg: 106 tam plaka; kesilenler iki kez düşülmez.
    let x = s.stocks().into_iter().find(|x| x["heat"] == format!("H-{n}")).unwrap();
    assert_eq!(x["count"], 106, "{:?}", s.letters(id));
}

#[test]
fn real_erpnext() {
    let Some([url, user, secret]) = wanted(["SNP_ERPNEXT_URL", "SNP_ERPNEXT_USER", "SNP_ERPNEXT_SECRET"]) else {
        return eprintln!("SNP_ERPNEXT_URL yok, atlandı");
    };
    let h = Http::new(&url, vec![("Authorization", format!("token {user}:{secret}")), ("Accept", "application/json".into())]);
    let make = |kind: &str, v: Value| h.json("POST", &format!("/api/resource/{}", kind.replace(' ', "%20")), &v)["data"].clone();
    let get = |kind: &str, name: &str| {
        h.json("GET", &format!("/api/resource/{}/{}", kind.replace(' ', "%20"), name.replace(' ', "%20")), &Value::Null)["data"].clone()
    };
    let put = |kind: &str, name: &str, v: Value| {
        h.json("PUT", &format!("/api/resource/{}/{}", kind.replace(' ', "%20"), name.replace(' ', "%20")), &v)["data"].clone()
    };
    let list = |kind: &str, filters: Value, fields: Value| {
        h.json("POST", "/api/method/frappe.client.get_list", &json!({ "doctype": kind, "filters": filters, "fields": fields, "limit_page_length": 0 }))["message"].clone()
    };
    let n = tag();
    let (group, sac, cover) = (format!("Sac {n}"), format!("SAC-{n}"), format!("KAPAK-{n}"));
    let company = list("Company", json!([]), json!(["name", "abbr"]))[0].clone();
    let (name, abbr) = (company["name"].clone(), company["abbr"].as_str().unwrap().to_owned());
    let (stores, wip, goods) = (format!("Stores - {abbr}"), format!("Work In Progress - {abbr}"), format!("Finished Goods - {abbr}"));

    // Parti takibi ERPNext 16'da kapalı gelir.
    put("Stock Settings", "Stock Settings", json!({ "enable_serial_and_batch_no_for_item": 1 }));
    // Plaka: dökümü izlenen, kilosu sayılan ürün; 100 kg.
    make("Item Group", json!({ "item_group_name": group, "parent_item_group": "All Item Groups", "is_group": 0 }));
    make(
        "Item",
        json!({ "item_code": sac, "item_name": "Sac S235JR 3 mm 260x150", "item_group": group, "stock_uom": "Kg", "is_stock_item": 1, "has_batch_no": 1, "create_new_batch": 0, "valuation_rate": 1.5 }),
    );
    make("Item", json!({ "item_code": cover, "item_name": "Kapak", "item_group": "All Item Groups", "stock_uom": "Nos", "is_stock_item": 1 }));
    make(
        "File",
        json!({ "file_name": format!("kapak-{n}.svg"), "attached_to_doctype": "Item", "attached_to_name": cover, "is_private": 1, "content": BASE64.encode(KAPAK), "decode": true }),
    );
    make("Batch", json!({ "batch_id": format!("H-{n}"), "item": sac }));
    let receipt = make(
        "Stock Entry",
        json!({ "stock_entry_type": "Material Receipt", "company": name, "items": [{ "item_code": sac, "qty": 100, "t_warehouse": stores, "batch_no": format!("H-{n}"), "use_serial_batch_fields": 1, "basic_rate": 1.5 }] }),
    );
    put("Stock Entry", receipt["name"].as_str().unwrap(), json!({ "docstatus": 1 }));
    let bom = make("BOM", json!({ "item": cover, "company": name, "quantity": 1, "items": [{ "item_code": sac, "qty": 0.25, "uom": "Kg", "rate": 1.5 }] }));
    put("BOM", bom["name"].as_str().unwrap(), json!({ "docstatus": 1 }));
    let order = make(
        "Work Order",
        json!({ "production_item": cover, "bom_no": bom["name"], "qty": 8, "company": name, "wip_warehouse": wip, "fg_warehouse": goods, "source_warehouse": stores, "skip_transfer": 1, "planned_start_date": "2027-01-10 08:00:00",
            "required_items": [{ "item_code": sac, "required_qty": 2.0, "source_warehouse": stores }] }),
    );
    let order = order["name"].as_str().unwrap().to_owned();
    put("Work Order", &order, json!({ "docstatus": 1 }));

    let s = Shop::new("gercek-erpnext");
    let setup = json!({ "kind": "erpnext", "url": url, "user": user, "group": group, "stock": true });
    let wrong = s.0.call("erp.test", json!({ "erp": { "name": "ERPNext", "setup": setup }, "secret": "yanlis" })).unwrap_err();
    assert_eq!(wrong["message"].as_str().map(|m| m.contains("ERPNext")), Some(true), "{wrong}");
    let hello = s.call("erp.test", json!({ "erp": { "name": "ERPNext", "setup": setup }, "secret": secret }));
    println!("ERPNext: {hello}");
    assert_eq!(hello["sheets"], 1);
    let id = s.connect(json!({ "name": "ERPNext", "write": false, "setup": setup, "secret": secret }));
    map(&s, id, &sac, json!({ "material": "Çelik S235JR" }));
    let x = s.stocks().into_iter().find(|x| x["heat"] == format!("H-{n}")).unwrap_or_else(|| panic!("{:?}", s.log(id)));
    assert_eq!((&x["count"], &x["thickness"]), (&json!(108), &json!(3.0)), "{x}");
    let line = s.order(&order)["lines"][0].clone();
    assert_eq!((&line["quantity"], &line["code"], line["item"].is_i64()), (&json!(8), &json!(cover), true), "{:?}", s.log(id));
    s.release(&[&order], &[x["id"].clone()]);
    s.cut(1);
    let entries = || list("Stock Entry", json!([["work_order", "=", order]]), json!(["name", "docstatus", "fg_completed_qty", "process_loss_qty"]));
    let l = s.letters(id).pop().unwrap();
    assert_eq!((&l["state"], entries().as_array().map(Vec::len)), (&json!("dry"), Some(0)), "{l}");

    // Yazma açılır: taslak kayıt, gerçek tüketim ve döküm.
    s.edit(id, |e| e["write"] = json!(true));
    s.call("erp.send", json!({ "erp": id, "ids": [l["id"]] }));
    s.rest();
    let first = entries();
    assert_eq!((first.as_array().map(Vec::len), &first[0]["docstatus"]), (Some(1), &json!(0)), "{:?}", s.letters(id));
    let entry = get("Stock Entry", first[0]["name"].as_str().unwrap());
    let rows = entry["items"].as_array().unwrap();
    let (raw, made) = (rows.iter().find(|r| r["item_code"] == sac).unwrap(), rows.iter().find(|r| r["item_code"] == cover).unwrap());
    assert!(near(&raw["qty"], 0.919) && near(&made["qty"], 3.0), "{entry}");
    // ERPNext'in kendisi de bu taslağı onaylayabilmeli.
    put("Stock Entry", entry["name"].as_str().unwrap(), json!({ "docstatus": 1 }));
    s.sync(id);
    assert_eq!(s.letters(id)[0]["settled"], true);

    // İkinci plaka onaylı gider; geri alınca ERPNext'teki kayıt iptal olur.
    s.edit(id, |e| e["setup"]["submit"] = json!(true));
    s.cut(0);
    let states = || entries().as_array().unwrap().iter().map(|e| e["docstatus"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!(states().iter().filter(|d| **d == 1).count(), 2, "{:?}", s.letters(id));
    assert!(near(&get("Work Order", &order)["produced_qty"], 7.0), "{}", get("Work Order", &order));
    let last = s.call("shop.programs", json!({})).as_array().unwrap().iter().find(|p| p["state"] == "cut").unwrap()["id"].clone();
    s.call("shop.program.uncut", json!({ "id": last }));
    s.rest();
    let mut now = states();
    now.sort_unstable();
    assert_eq!(now, [1, 2], "{:?}", s.letters(id));
    // Rapor iş emrine eklendi.
    let files = list("File", json!([["attached_to_doctype", "=", "Work Order"], ["attached_to_name", "=", order]]), json!(["file_name"]));
    assert!(!files.as_array().unwrap().is_empty());
}
