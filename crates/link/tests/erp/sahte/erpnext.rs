//! Sahte ERPNext: Frappe'nin kayıt uçları ve kullandığımız yöntemler; denetimleri gerçeğiyle aynı yerde.
use std::{collections::BTreeMap, sync::Mutex};

use serde_json::{Value, json};

use super::{Erp, Rep, Req, lock, num};

type Docs = BTreeMap<String, BTreeMap<String, Value>>;

#[derive(Default)]
pub struct Erpnext {
    pub docs: Mutex<Docs>,
    pub files: Mutex<BTreeMap<String, Vec<u8>>>,
    clock: Mutex<u64>,
}

pub const KEY: &str = "anahtar";
pub const SECRET: &str = "gizli";

fn error(status: u16, kind: &str, message: &str) -> Rep {
    let inner = json!([json!({ "message": message, "title": "Message" }).to_string()]).to_string();
    Rep::json(status, &json!({ "exc_type": kind, "exception": format!("frappe.exceptions.{kind}: {message}"), "_server_messages": inner }))
}

fn holds(doc: &Value, f: &Value) -> bool {
    let (own, op, v) = (&doc[f[0].as_str().unwrap()], f[1].as_str().unwrap(), &f[2]);
    let s = |v: &Value| v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, str::to_owned);
    match op {
        "=" if v.is_number() => (num(own) - num(v)).abs() < 1e-9,
        "=" => s(own) == s(v),
        "in" => v.as_array().unwrap().iter().any(|x| s(x) == s(own)),
        "like" => {
            let (own, v) = (s(own).to_lowercase(), s(v).to_lowercase());
            match (v.starts_with('%'), v.ends_with('%')) {
                (true, true) => own.contains(v.trim_matches('%')),
                (false, true) => own.starts_with(v.trim_matches('%')),
                _ => panic!("like: {v}"),
            }
        }
        ">" => num(own) > num(v),
        ">=" => num(own) >= num(v),
        "<" => num(own) < num(v),
        "<=" => num(own) <= num(v),
        _ => panic!("süzgeç: {f}"),
    }
}

impl Erpnext {
    pub fn put(&self, doctype: &str, name: &str, mut doc: Value) {
        doc["name"] = name.into();
        doc["modified"] = self.stamp().into();
        if doc["docstatus"].is_null() {
            doc["docstatus"] = 0.into();
        }
        lock(&self.docs).entry(doctype.into()).or_default().insert(name.into(), doc);
    }

    pub fn get(&self, doctype: &str, name: &str) -> Value {
        lock(&self.docs).get(doctype).and_then(|d| d.get(name)).cloned().unwrap_or_default()
    }

    pub fn edit(&self, doctype: &str, name: &str, change: impl FnOnce(&mut Value)) {
        let mut d = self.get(doctype, name);
        change(&mut d);
        self.put(doctype, name, d);
    }

    pub fn all(&self, doctype: &str) -> Vec<Value> {
        lock(&self.docs).get(doctype).map(|d| d.values().cloned().collect()).unwrap_or_default()
    }

    pub fn attach(&self, kind: &str, name: &str, file: &str, bytes: &[u8]) {
        let n = self.all("File").len() + 1;
        let url = format!("/private/files/{n}-{file}");
        lock(&self.files).insert(url.clone(), bytes.to_vec());
        let doc = json!({ "file_name": file, "file_url": url, "content_hash": format!("h{n}-{}", bytes.len()), "attached_to_doctype": kind, "attached_to_name": name });
        self.put("File", &format!("f{n:04}"), doc);
    }

    /// Bir ürünün üretim emri: adet başına bir malzeme miktarı.
    pub fn order(&self, name: &str, item: &str, qty: f64, sheet: &str, each: f64) {
        let uom = self.get("Item", sheet)["stock_uom"].clone();
        self.put(
            "Work Order",
            name,
            json!({ "docstatus": 1, "status": "Not Started", "company": "Atölye", "production_item": item, "item_name": self.get("Item", item)["item_name"], "qty": qty,
                "produced_qty": 0.0, "process_loss_qty": 0.0, "bom_no": format!("BOM-{item}-001"), "sales_order": "SAL-ORD-0001", "expected_delivery_date": null, "planned_end_date": "2027-01-20 00:00:00",
                "operations": [{ "operation": "Lazer" }, { "operation": "Büküm" }],
                "required_items": [{ "item_code": sheet, "required_qty": qty * each, "stock_uom": uom }] }),
        );
        let card = json!({ "work_order": name, "operation": "Lazer", "for_quantity": qty, "total_completed_qty": 0.0, "process_loss_qty": 0.0, "time_logs": [], "remarks": null });
        self.put("Job Card", &format!("PO-JOB-{name}"), card);
    }

    /// Örnek firma: bir sac, iki parça.
    pub fn sample() -> Self {
        let e = Self::default();
        e.put("UOM", "Kg", json!({ "must_be_whole_number": 0 }));
        e.put("UOM", "Nos", json!({ "must_be_whole_number": 1 }));
        e.put("Item Group", "Sac", json!({ "lft": 1, "rgt": 4 }));
        e.put("Item Group", "Sac S235", json!({ "lft": 2, "rgt": 3 }));
        e.put("Item Group", "Ürün", json!({ "lft": 5, "rgt": 6 }));
        let item = |name: &str, title: &str, group: &str, uom: &str, batch: u8| {
            e.put("Item", name, json!({ "item_name": title, "item_group": group, "stock_uom": uom, "has_batch_no": batch, "disabled": 0 }));
        };
        item("SAC-3", "Sac S235 3 mm 260x150", "Sac S235", "Kg", 1);
        item("SAC-AD", "Sac S235 3 mm 260x150 adet", "Sac S235", "Nos", 0);
        item("KAPAK", "Kapak", "Ürün", "Nos", 0);
        item("FLANS", "Flanş", "Ürün", "Nos", 0);
        e.put("Sales Order", "SAL-ORD-0001", json!({ "customer": "CUST-1", "customer_name": "Demir A.Ş." }));
        e.put("Bin", "b1", json!({ "item_code": "SAC-3", "warehouse": "Depo - A", "actual_qty": 100.0, "valuation_rate": 30.0 }));
        e.put("Bin", "b2", json!({ "item_code": "SAC-AD", "warehouse": "Depo - A", "actual_qty": 7.0, "valuation_rate": 27.0 }));
        e
    }

    fn stamp(&self) -> String {
        let mut c = lock(&self.clock);
        *c += 1;
        format!("2026-12-29 08:{:02}:{:02}.000000", *c / 60, *c % 60)
    }

    /// Karşılaştırma için: değişme zamanı dışında her şey.
    pub fn state(&self) -> Value {
        let mut v = serde_json::to_value(&*lock(&self.docs)).unwrap();
        for doc in v.as_object_mut().unwrap().values_mut().flat_map(|d| d.as_object_mut().unwrap().values_mut()) {
            doc.as_object_mut().unwrap().remove("modified");
        }
        v
    }

    fn list(&self, doctype: &str, r: &Req) -> Rep {
        let fields: Vec<String> = serde_json::from_str(r.arg("fields")).unwrap();
        let filters: Vec<Value> = serde_json::from_str(r.arg("filters")).unwrap();
        let (from, most): (usize, usize) = (r.arg("limit_start").parse().unwrap(), r.arg("limit_page_length").parse().unwrap());
        let mut rows: Vec<Value> = self.all(doctype).into_iter().filter(|d| filters.iter().all(|f| holds(d, f))).collect();
        rows.reverse();
        let rows = rows.iter().skip(from).take(most).map(|d| fields.iter().map(|f| (f.clone(), d[f].clone())).collect::<serde_json::Map<_, _>>());
        Rep::ok(&json!({ "data": rows.collect::<Vec<_>>() }))
    }

    /// Kesinleşen üretim hareketi emre ve stoğa işlenir; iptalinde geri alınır.
    fn post(&self, e: &Value, sign: f64) {
        for row in e["items"].as_array().unwrap() {
            if num(&row["is_finished_item"]) == 1.0 {
                self.edit("Work Order", e["work_order"].as_str().unwrap(), |o| {
                    o["produced_qty"] = json!(num(&o["produced_qty"]) + sign * num(&row["qty"]));
                    o["process_loss_qty"] = json!(num(&o["process_loss_qty"]) + sign * num(&e["process_loss_qty"]));
                    let full = num(&o["produced_qty"]) + num(&o["process_loss_qty"]) >= num(&o["qty"]);
                    o["status"] = if full { "Completed" } else { "In Process" }.into();
                });
            } else {
                let bin = self.all("Bin").into_iter().find(|b| b["item_code"] == row["item_code"]).unwrap();
                self.edit("Bin", bin["name"].as_str().unwrap(), |b| {
                    b["actual_qty"] = json!(((num(&b["actual_qty"]) - sign * num(&row["qty"])) * 1e6).round() / 1e6)
                });
            }
        }
    }

    fn checked(&self, doc: &Value) -> Result<(), String> {
        let (mut made, mut used) = (0.0, 0);
        for row in doc["items"].as_array().ok_or("items")? {
            let qty = num(&row["qty"]);
            if qty <= 0.0 {
                return Err("Row 1: Qty is mandatory".into());
            }
            if num(&self.get("UOM", row["uom"].as_str().unwrap_or("Nos"))["must_be_whole_number"]) == 1.0 && qty.fract() != 0.0 {
                return Err(format!("Quantity ({qty}) cannot be a fraction in row 1. To allow this, disable 'Must be Whole Number' in UOM Nos."));
            }
            if num(&row["is_finished_item"]) == 1.0 {
                made += qty;
            } else {
                used += 1;
                let item = self.get("Item", row["item_code"].as_str().unwrap());
                if num(&item["has_batch_no"]) == 1.0 && row["batch_no"].is_null() {
                    return Err("Batch No is mandatory".into());
                }
            }
        }
        if (made + num(&doc["process_loss_qty"]) - num(&doc["fg_completed_qty"])).abs() > 1e-6 {
            return Err(format!("Finished {made} + loss != {}", doc["fg_completed_qty"]));
        }
        if used == 0 { Err("At least one raw material".into()) } else { Ok(()) }
    }

    fn write(&self, doctype: &str, name: &str, body: &Value) -> Rep {
        let mut doc = self.get(doctype, name);
        if doc.is_null() {
            return error(404, "DoesNotExistError", &format!("{doctype} {name} not found"));
        }
        let (from, to) = (num(&doc["docstatus"]) as i64, body["docstatus"].as_i64());
        for (k, v) in body.as_object().unwrap() {
            doc[k] = v.clone();
        }
        match (from, to) {
            (0, None | Some(0 | 1)) => {}
            (1, Some(2)) => {}
            _ => return error(417, "UpdateAfterSubmitError", "Not allowed to change after submission"),
        }
        match doctype {
            "Stock Entry" => match to {
                Some(1) => self.post(&doc, 1.0),
                Some(2) => self.post(&doc, -1.0),
                _ => {}
            },
            "Job Card" => {
                let mut busy: Vec<(String, String)> = vec![];
                for (i, row) in doc["time_logs"].as_array_mut().unwrap().iter_mut().enumerate() {
                    if row["name"].is_null() {
                        row["name"] = format!("log-{name}-{i}").into();
                    }
                    if let (Some(a), Some(b)) = (row["from_time"].as_str(), row["to_time"].as_str()) {
                        assert!(a < b, "{a} {b}");
                        if busy.iter().any(|(x, y)| a < y.as_str() && b > x.as_str()) {
                            return error(417, "OverlapError", "Row 2: From Time and To Time is overlapping");
                        }
                        busy.push((a.into(), b.into()));
                    }
                }
                let total: f64 = doc["time_logs"].as_array().unwrap().iter().map(|l| num(&l["completed_qty"])).sum();
                doc["total_completed_qty"] = json!(total);
                let (all, wanted) = (total + num(&doc["process_loss_qty"]), num(&doc["for_quantity"]));
                if all > wanted || (to == Some(1) && all < wanted) {
                    return error(417, "ValidationError", "The Total Completed Qty must be equal to Qty to Manufacture");
                }
            }
            _ => panic!("yazılmaması gereken kayıt: {doctype}"),
        }
        self.put(doctype, name, doc);
        Rep::ok(&json!({ "data": self.get(doctype, name) }))
    }

    fn create(&self, body: &Value) -> Rep {
        if let Err(why) = self.checked(body) {
            return error(417, "ValidationError", &why);
        }
        let name = format!("MAT-STE-2026-{:05}", self.all("Stock Entry").len() + 1);
        self.put("Stock Entry", &name, body.clone());
        Rep::ok(&json!({ "data": self.get("Stock Entry", &name) }))
    }

    fn method(&self, name: &str, r: &Req) -> Rep {
        let body = r.json();
        let made = match name {
            "frappe.auth.get_logged_user" => json!("lazer@ornek.test"),
            "frappe.utils.change_log.get_versions" => json!({ "erpnext": { "version": "16.4.0" }, "frappe": { "version": "16.6.0" } }),
            "erpnext.stock.doctype.batch.batch.get_batch_qty" => {
                let bin = self.all("Bin").into_iter().find(|b| b["item_code"] == body["item_code"]).unwrap();
                json!([{ "batch_no": "H-771", "warehouse": body["warehouse"], "qty": bin["actual_qty"] }])
            }
            "erpnext.manufacturing.doctype.work_order.work_order.make_stock_entry" => {
                let (o, qty) = (self.get("Work Order", body["work_order_id"].as_str().unwrap()), num(&body["qty"]));
                if num(&o["produced_qty"]) + qty > num(&o["qty"]) {
                    return error(417, "StockOverProductionError", "Quantity to Manufacture can not be greater");
                }
                let mut items: Vec<Value> = o["required_items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|i| json!({ "name": "new-1", "item_code": i["item_code"], "s_warehouse": "Depo - A", "qty": num(&i["required_qty"]) / num(&o["qty"]) * qty, "transfer_qty": 0.0,
                        "conversion_factor": 1.0, "uom": i["stock_uom"], "stock_uom": i["stock_uom"], "is_finished_item": 0, "batch_no": null }))
                    .collect();
                items.push(json!({ "item_code": o["production_item"], "t_warehouse": "Mamul - A", "qty": qty, "conversion_factor": 1.0, "uom": "Nos", "stock_uom": "Nos", "is_finished_item": 1 }));
                json!({ "doctype": "Stock Entry", "docstatus": 0, "__islocal": 1, "name": null, "purpose": body["purpose"], "stock_entry_type": "Manufacture", "work_order": o["name"],
                    "fg_completed_qty": qty, "company": o["company"], "from_bom": 1, "bom_no": o["bom_no"], "items": items })
            }
            "upload_file" => {
                let (fields, (field, file, bytes)) = r.form();
                assert_eq!(field, "file");
                let of = |k: &str| fields.iter().find(|f| f.0 == k).unwrap().1.clone();
                assert_eq!(of("is_private"), "1");
                // Frappe aynı addaki dosyaya ek koyar.
                let (stem, end) = file.rsplit_once('.').unwrap();
                self.attach(&of("doctype"), &of("docname"), &format!("{stem}7f2c.{end}"), &bytes);
                json!({ "name": self.all("File").last().unwrap()["name"] })
            }
            _ => return error(417, "ValidationError", &format!("Failed to get method for command {name}")),
        };
        Rep::ok(&json!({ "message": made }))
    }
}

impl Erp for Erpnext {
    fn answer(&self, r: &Req) -> Rep {
        if r.header("authorization") != format!("token {KEY}:{SECRET}") {
            return error(401, "AuthenticationError", "Invalid login");
        }
        if let Some(m) = r.path.strip_prefix("/api/method/") {
            if m == "download_file" {
                let file = lock(&self.files).get(r.arg("file_url")).cloned();
                return file.map_or_else(|| error(404, "DoesNotExistError", "File not found"), |b| Rep(200, "application/octet-stream", b));
            }
            return self.method(m, r);
        }
        let rest = r.path.strip_prefix("/api/resource/").unwrap_or_else(|| panic!("yol: {}", r.path));
        let (doctype, name) = rest.split_once('/').unwrap_or((rest, ""));
        match (r.method.as_str(), name) {
            ("GET", "") => self.list(doctype, r),
            ("GET", n) => match self.get(doctype, n) {
                Value::Null => error(404, "DoesNotExistError", &format!("{doctype} {n} not found")),
                d => Rep::ok(&json!({ "data": d })),
            },
            ("POST", "") if doctype == "Stock Entry" => self.create(&r.json()),
            ("PUT", n) => self.write(doctype, n, &r.json()),
            ("DELETE", n) if doctype == "Stock Entry" => {
                if num(&self.get(doctype, n)["docstatus"]) == 1.0 {
                    return error(417, "ValidationError", "Submitted Record cannot be deleted");
                }
                match lock(&self.docs).get_mut(doctype).and_then(|d| d.remove(n)) {
                    Some(_) => Rep::json(202, &json!({ "message": "ok" })),
                    None => error(404, "DoesNotExistError", "not found"),
                }
            }
            (m, _) => panic!("beklenmeyen: {m} {doctype}"),
        }
    }
}
