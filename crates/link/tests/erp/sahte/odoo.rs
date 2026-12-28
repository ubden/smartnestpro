//! Sahte Odoo 19: JSON-2 uçları. Kayıtlar bağlı alanları `[kimlik, "Ad"]` olarak tutar.
use std::{collections::BTreeMap, sync::Mutex};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};

use super::{Erp, Rep, Req, lock, num};

type Records = BTreeMap<String, BTreeMap<i64, Value>>;

#[derive(Default)]
pub struct Odoo {
    pub records: Mutex<Records>,
    clock: Mutex<u64>,
}

pub const SECRET: &str = "gizli";

fn error(status: u16, kind: &str, message: &str) -> Rep {
    Rep::json(status, &json!({ "name": kind, "message": message, "arguments": [message], "context": {}, "debug": "Traceback" }))
}

/// Noktalı alanların gittiği model.
fn target(field: &str) -> &'static str {
    match field {
        "location_id" => "stock.location",
        "warehouse_id" => "stock.warehouse",
        "company_id" => "res.company",
        "workorder_ids" => "mrp.workorder",
        "product_id" => "product.product",
        _ => panic!("bağ: {field}"),
    }
}

impl Odoo {
    pub fn put(&self, model: &str, id: i64, mut v: Value) {
        v["id"] = id.into();
        v["write_date"] = self.stamp().into();
        lock(&self.records).entry(model.into()).or_default().insert(id, v);
    }

    pub fn get(&self, model: &str, id: i64) -> Value {
        lock(&self.records).get(model).and_then(|m| m.get(&id)).cloned().unwrap_or_default()
    }

    pub fn edit(&self, model: &str, id: i64, change: impl FnOnce(&mut Value)) {
        let mut v = self.get(model, id);
        change(&mut v);
        self.put(model, id, v);
    }

    pub fn all(&self, model: &str) -> Vec<Value> {
        lock(&self.records).get(model).map(|m| m.values().cloned().collect()).unwrap_or_default()
    }

    pub fn attach(&self, model: &str, id: i64, name: &str, bytes: &[u8]) {
        let n = self.all("ir.attachment").len() as i64 + 1;
        let v = json!({ "name": name, "res_model": model, "res_id": id, "checksum": format!("c{n}"), "datas": BASE64.encode(bytes) });
        self.put("ir.attachment", 900 + n, v);
    }

    fn stamp(&self) -> String {
        let mut c = lock(&self.clock);
        *c += 1;
        format!("2026-12-29 08:{:02}:{:02}", *c / 60, *c % 60)
    }

    /// Örnek firma: kilo ile tutulan bir sac, iki ürün.
    pub fn sample() -> Self {
        let o = Self::default();
        o.put("res.users", 6, json!({ "login": "lazer@ornek.test" }));
        o.put("res.company", 1, json!({ "name": "Atölye" }));
        o.put("product.category", 10, json!({ "name": "Hammadde", "complete_name": "Hammadde", "parent": 0 }));
        o.put("product.category", 11, json!({ "name": "Sac", "complete_name": "Hammadde / Sac", "parent": 10 }));
        o.put("product.category", 12, json!({ "name": "Mamul", "complete_name": "Mamul", "parent": 0 }));
        let item = |id: i64, code: Value, name: &str, category: i64, uom: &str| {
            let v = json!({ "name": name, "display_name": format!("[{}] {name}", code.as_str().unwrap_or("?")), "default_code": code, "categ_id": [category, "K"], "uom_id": [1, uom], "standard_price": 30.0, "product_tmpl_id": [id + 100, name] });
            o.put("product.product", id, v);
        };
        item(41, json!("SAC-3"), "Sac S235 3 mm 260x150", 11, "kg");
        item(51, json!("KAPAK"), "Kapak", 12, "Units");
        item(52, json!(false), "Flanş", 12, "Units");
        o.put("stock.warehouse", 1, json!({ "name": "Ana Depo" }));
        o.put("stock.location", 8, json!({ "name": "WH/Stock", "usage": "internal", "warehouse_id": [1, "Ana Depo"] }));
        o.put("stock.location", 9, json!({ "name": "Virtual", "usage": "production", "warehouse_id": false }));
        o.put("stock.quant", 1, json!({ "product_id": [41, "SAC-3"], "location_id": [8, "WH/Stock"], "lot_id": [77, "H-771"], "quantity": 100.0 }));
        o.put("stock.quant", 2, json!({ "product_id": [41, "SAC-3"], "location_id": [9, "Virtual"], "lot_id": false, "quantity": 55.0 }));
        o.put("sale.order", 1, json!({ "name": "S00001", "partner_id": [31, "Demir A.Ş."] }));
        o
    }

    /// Üretim emri: adet başına `each` kg sac.
    pub fn order(&self, id: i64, product: i64, qty: f64, each: f64) {
        let name = format!("WH/MO/{id:05}");
        let own = self.get("product.product", product);
        self.put("stock.move", id * 10, json!({ "raw_material_production_id": [id, name], "product_id": [41, "[SAC-3] Sac S235 3 mm 260x150"], "product_uom": [1, "kg"], "state": "confirmed",
            "each": each, "quantity": 0.0, "manual_consumption": false, "picked": false }));
        self.put("stock.move.line", id * 10, json!({ "move_id": [id * 10, ""], "lot_id": [77, "H-771"] }));
        self.put("mrp.workorder", id * 10, json!({ "name": "Lazer", "production_id": [id, name], "sequence": 1 }));
        self.put("mrp.workorder", id * 10 + 1, json!({ "name": "Büküm", "production_id": [id, name], "sequence": 2 }));
        self.put("mrp.production", id, json!({ "name": name, "state": "confirmed", "company_id": [1, "Atölye"], "product_id": [product, own["display_name"]], "product_qty": qty, "qty_produced": 0.0, "qty_producing": 0.0,
            "date_deadline": "2027-01-19 21:00:00", "date_finished": false, "origin": "S00001", "consumption": "warning", "bom_id": [product + 200, "BOM"], "move_raw_ids": [id * 10], "workorder_ids": [id * 10, id * 10 + 1] }));
    }

    /// Karşılaştırma için: değişme zamanı dışında her şey.
    pub fn state(&self) -> Value {
        let mut v = serde_json::to_value(&*lock(&self.records)).unwrap();
        for doc in v.as_object_mut().unwrap().values_mut().flat_map(|d| d.as_object_mut().unwrap().values_mut()) {
            doc.as_object_mut().unwrap().remove("write_date");
        }
        v
    }

    /// Alanın bir kayıttaki değerleri; `a.b` yolu bağlı kayda gider.
    fn values(&self, rec: &Value, path: &str) -> Vec<Value> {
        let (first, rest) = path.split_once('.').map_or((path, None), |(a, b)| (a, Some(b)));
        let own = &rec[first];
        let Some(rest) = rest else {
            // Bağlı alan kimliğiyle karşılaştırılır.
            return vec![if own.is_array() && own[1].is_string() { own[0].clone() } else { own.clone() }];
        };
        let ids: Vec<i64> =
            if own[1].is_string() { own[0].as_i64().into_iter().collect() } else { own.as_array().into_iter().flatten().filter_map(Value::as_i64).collect() };
        ids.iter().flat_map(|id| self.values(&self.get(target(first), *id), rest)).collect()
    }

    fn holds(&self, rec: &Value, leaf: &Value) -> bool {
        let (path, op, v) = (leaf[0].as_str().unwrap(), leaf[1].as_str().unwrap(), &leaf[2]);
        let own = self.values(rec, path);
        let same = |a: &Value, b: &Value| if a.is_number() && b.is_number() { (num(a) - num(b)).abs() < 1e-9 } else { a == b };
        match op {
            "=" => own.iter().any(|x| same(x, v)),
            "in" => own.iter().any(|x| v.as_array().unwrap().iter().any(|y| same(x, y))),
            "not in" => own.iter().all(|x| v.as_array().unwrap().iter().all(|y| !same(x, y))),
            ">" => own.iter().any(|x| num(x) > num(v)),
            "ilike" => own.iter().any(|x| x.as_str().is_some_and(|x| x.to_lowercase().contains(&v.as_str().unwrap().to_lowercase()))),
            "child_of" => own.iter().any(|x| {
                let mut at = x.as_i64().unwrap_or(0);
                while at != 0 {
                    if v.as_array().unwrap().iter().any(|y| y.as_i64() == Some(at)) {
                        return true;
                    }
                    at = self.get("product.category", at)["parent"].as_i64().unwrap_or(0);
                }
                false
            }),
            _ => panic!("koşul: {leaf}"),
        }
    }

    /// Lehçe gösterimi: `|` iki koşulu birleştirir, ötekiler ve ile bağlıdır.
    fn matches(&self, rec: &Value, domain: &[Value]) -> bool {
        let mut at = 0;
        let mut all = true;
        fn one(o: &Odoo, rec: &Value, d: &[Value], at: &mut usize) -> bool {
            *at += 1;
            match d[*at - 1].as_str() {
                Some("|") => {
                    let a = one(o, rec, d, at);
                    one(o, rec, d, at) || a
                }
                Some(x) => panic!("işleç: {x}"),
                None => o.holds(rec, &d[*at - 1]),
            }
        }
        while at < domain.len() {
            all &= one(self, rec, domain, &mut at);
        }
        all
    }

    fn read(rec: &Value, fields: &Value) -> Value {
        let mut out = json!({ "id": rec["id"] });
        for f in fields.as_array().unwrap() {
            let f = f.as_str().unwrap();
            assert!(!rec[f].is_null(), "alan yok: {f} {rec}");
            out[f] = rec[f].clone();
        }
        out
    }

    fn produce(&self, id: i64) {
        let to = num(&self.get("mrp.production", id)["qty_producing"]);
        for m in self.all("stock.move").into_iter().filter(|m| m["raw_material_production_id"][0] == id) {
            // Elle yazılmış ve işaretlenmiş tüketime dokunulmaz.
            if m["manual_consumption"] == true && m["picked"] == true {
                continue;
            }
            self.edit("stock.move", m["id"].as_i64().unwrap(), |m| {
                m["quantity"] = json!((num(&m["each"]) * to * 100.0).round() / 100.0);
                m["picked"] = json!(to > 0.0);
            });
        }
        if to > 0.0 {
            self.edit("mrp.production", id, |o| o["state"] = "progress".into());
        }
    }

    fn close(&self, id: i64, agreed: bool) -> Value {
        let o = self.get("mrp.production", id);
        let differs = |m: &Value| m["raw_material_production_id"][0] == id && (num(&m["quantity"]) - num(&m["each"]) * num(&o["qty_producing"])).abs() > 0.005;
        if o["consumption"] != "flexible" && !agreed && self.all("stock.move").iter().any(differs) {
            return json!({ "type": "ir.actions.act_window", "res_model": "mrp.consumption.warning" });
        }
        if num(&o["qty_producing"]) < num(&o["product_qty"]) {
            return json!({ "type": "ir.actions.act_window", "res_model": "mrp.production.backorder" });
        }
        self.edit("mrp.production", id, |o| {
            o["qty_produced"] = o["qty_producing"].clone();
            o["state"] = "done".into();
        });
        for m in self.all("stock.move").into_iter().filter(|m| m["raw_material_production_id"][0] == id) {
            self.edit("stock.move", m["id"].as_i64().unwrap(), |m| m["state"] = "done".into());
            self.edit("stock.quant", 1, |q| q["quantity"] = json!(num(&q["quantity"]) - num(&m["quantity"])));
        }
        json!(true)
    }

    fn call(&self, model: &str, method: &str, b: &Value) -> Result<Value, Rep> {
        let ids: Vec<i64> = b["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        Ok(match (model, method) {
            ("res.users", "context_get") => json!({ "lang": "tr_TR", "tz": "Europe/Istanbul", "uid": 6 }),
            (_, "search_read") => {
                let domain = b["domain"].as_array().unwrap();
                assert_eq!(b["order"], "id desc");
                let mut rows: Vec<Value> = self.all(model).into_iter().filter(|r| self.matches(r, domain)).collect();
                rows.reverse();
                let (from, most) = (num(&b["offset"]) as usize, num(&b["limit"]) as usize);
                rows.iter().skip(from).take(most).map(|r| Self::read(r, &b["fields"])).collect()
            }
            (_, "read") => {
                let list: Vec<Value> = ids.iter().map(|i| self.get(model, *i)).collect();
                if list.iter().any(Value::is_null) {
                    return Err(error(404, "odoo.exceptions.MissingError", "Record does not exist or has been deleted."));
                }
                list.iter().map(|r| Self::read(r, &b["fields"])).collect()
            }
            ("mrp.production" | "stock.move", "write") => {
                if model == "stock.move" {
                    assert_eq!(b["context"]["force_manual_consumption"], true);
                }
                for id in ids {
                    self.edit(model, id, |r| {
                        for (k, v) in b["vals"].as_object().unwrap() {
                            assert!(!r[k].is_null(), "{k}");
                            r[k] = v.clone();
                        }
                    });
                }
                json!(true)
            }
            ("mrp.production", "set_qty_producing") => {
                ids.iter().for_each(|i| self.produce(*i));
                Value::Null
            }
            ("mrp.production", "button_mark_done") => self.close(ids[0], b["context"]["skip_consumption"] == true),
            ("mrp.production", "message_post") => {
                assert_eq!((&b["message_type"], &b["subtype_xmlid"], &b["body_is_html"]), (&json!("comment"), &json!("mail.mt_note"), &json!(true)));
                let id = 500 + self.all("mail.message").len() as i64;
                self.put("mail.message", id, json!({ "model": model, "res_id": ids[0], "body": b["body"], "attachment_ids": b["attachment_ids"] }));
                json!([id])
            }
            ("ir.attachment", "create") => {
                let mut out = vec![];
                for v in b["vals_list"].as_array().unwrap() {
                    let bytes = BASE64.decode(v["datas"].as_str().unwrap()).unwrap();
                    self.attach(v["res_model"].as_str().unwrap(), v["res_id"].as_i64().unwrap(), v["name"].as_str().unwrap(), &bytes);
                    out.push(self.all("ir.attachment").last().unwrap()["id"].clone());
                }
                out.into()
            }
            _ => panic!("beklenmeyen: {model} {method}"),
        })
    }
}

impl Erp for Odoo {
    fn answer(&self, r: &Req) -> Rep {
        assert_eq!(r.method, "POST");
        if r.path == "/web/webclient/version_info" {
            return Rep::ok(&json!({ "jsonrpc": "2.0", "id": null, "result": { "server_version": "19.0" } }));
        }
        if r.header("authorization") != format!("bearer {SECRET}") {
            return error(401, "werkzeug.exceptions.Unauthorized", "Invalid apikey");
        }
        let mut p = r.path.strip_prefix("/json/2/").unwrap_or_else(|| panic!("yol: {}", r.path)).split('/');
        let (model, method) = (p.next().unwrap(), p.next().unwrap());
        self.call(model, method, &r.json()).map_or_else(|e| e, |v| Rep::ok(&v))
    }
}
