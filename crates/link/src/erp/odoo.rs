//! Odoo (JSON-2 arayüzü, sürüm 19 ve sonrası): üretim emri okur; üretilen adedi, plaka tüketimini ve
//! notu yazar. Üretim emrini kapatmak, kullanıcı seçmedikçe Odoo'da kalır.
use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};

use super::{
    Event, Hello, Intake, Known, Report, Sent, Setup, Site, Steps, What, Why, by_order,
    doc::{Customer, Cut, Drawing, Line, Material, Order, Part, Sheet, State},
    drawn, html, marker, note, rank,
    web::{Web, local_day, real, text},
};
use crate::{Error, Fault, Result};

const PAGE: usize = 500;
/// Bir okumada en çok üretim emri.
const MOST: usize = 2000;
const OPEN: [&str; 3] = ["confirmed", "progress", "to_close"];

pub struct Odoo {
    web: Web,
    setup: Setup,
}

fn said(v: &Value) -> Option<String> {
    Some(text(&v["message"])).filter(|s| !s.is_empty())
}

/// Bağlı kayıt `[42, "Ad"]` olarak gelir; boşsa `false`.
fn id(v: &Value) -> i64 {
    v.as_i64().or_else(|| v[0].as_i64()).unwrap_or(0)
}

fn name(v: &Value) -> String {
    text(&v[1])
}

impl Odoo {
    pub fn open(setup: &Setup, secret: &str) -> Result<Self> {
        let mut web = Web::new(&setup.url)?;
        web.header("Authorization", format!("bearer {}", secret.trim()));
        if !setup.database.trim().is_empty() {
            web.header("X-Odoo-Database", setup.database.trim().to_owned());
        }
        Ok(Self { web, setup: setup.clone() })
    }

    fn call(&self, model: &str, method: &str, body: &Value) -> Result<Value> {
        let a = self.web.json("POST", &format!("/json/2/{model}/{method}"), body)?;
        if a.ok() { a.value() } else { Err(a.fault(said)) }
    }

    /// Bütün sayfalar.
    fn search(&self, model: &str, domain: &Value, fields: &[&str], most: usize) -> Result<Vec<Value>> {
        let mut out: Vec<Value> = vec![];
        loop {
            let body = json!({ "domain": domain, "fields": fields, "offset": out.len(), "limit": PAGE, "order": "id desc" });
            let Value::Array(page) = self.call(model, "search_read", &body)? else { return Err(Error::new(Fault::Damaged, model)) };
            let last = page.len() < PAGE;
            out.extend(page);
            if last || out.len() >= most {
                return Ok(out);
            }
        }
    }

    fn one(&self, model: &str, id: i64, fields: &[&str]) -> Result<Value> {
        let mut v = self.call(model, "read", &json!({ "ids": [id], "fields": fields }))?;
        if v[0].is_object() { Ok(v[0].take()) } else { Err(Error::new(Fault::Missing, format!("{model} {id}"))) }
    }

    fn open_orders(&self, fields: &[&str]) -> Result<Vec<Value>> {
        let mut domain = vec![json!(["state", "in", OPEN])];
        if !self.setup.company.trim().is_empty() {
            domain.push(json!(["company_id.name", "=", self.setup.company.trim()]));
        }
        if !self.setup.operation.trim().is_empty() {
            domain.push(json!(["workorder_ids.name", "=", self.setup.operation.trim()]));
        }
        self.search("mrp.production", &domain.into(), fields, MOST)
    }

    /// Plaka kategorisindeki ürünler. Kategori adı `Hammadde / Sac` gibi tam yoluyla da yazılabilir.
    fn sheet_items(&self) -> Result<BTreeMap<i64, Value>> {
        let group = self.setup.group.trim();
        if group.is_empty() {
            return Ok(BTreeMap::new());
        }
        let found = self.search("product.category", &json!(["|", ["complete_name", "=", group], ["name", "=", group]]), &["id"], PAGE)?;
        if found.is_empty() {
            return Err(Error::new(Fault::Missing, group));
        }
        let ids: Vec<i64> = found.iter().map(|c| id(&c["id"])).collect();
        let items =
            self.search("product.product", &json!([["categ_id", "child_of", ids]]), &["display_name", "default_code", "uom_id", "standard_price"], 20_000)?;
        Ok(items.into_iter().map(|p| (id(&p["id"]), p)).collect())
    }

    fn sheets(&self, items: &BTreeMap<i64, Value>) -> Result<Vec<Sheet>> {
        let ids: Vec<i64> = items.keys().copied().collect();
        let mut domain = vec![json!(["product_id", "in", ids]), json!(["location_id.usage", "=", "internal"]), json!(["quantity", ">", 0])];
        if !self.setup.warehouse.trim().is_empty() {
            domain.push(json!(["location_id.warehouse_id.name", "=", self.setup.warehouse.trim()]));
        }
        let quants = self.search("stock.quant", &domain.into(), &["product_id", "location_id", "lot_id", "quantity"], 20_000)?;
        Ok(quants
            .iter()
            .filter_map(|q| {
                let item = items.get(&id(&q["product_id"]))?;
                let (lot, own) = (name(&q["lot_id"]), Some(text(&item["default_code"])).filter(|c| !c.is_empty()));
                let code = own.unwrap_or_else(|| text(&item["display_name"]));
                Some(Sheet {
                    id: format!("{}|{}|{}", id(&q["product_id"]), id(&q["location_id"]), id(&q["lot_id"])),
                    code: if lot.is_empty() { code } else { format!("{code}-{lot}") },
                    material: Material { code: id(&q["product_id"]).to_string(), name: text(&item["display_name"]), ..Default::default() },
                    heat: lot,
                    count: real(&q["quantity"]),
                    unit: name(&item["uom_id"]),
                    cost: Some(real(&item["standard_price"])).filter(|c| *c > 0.0),
                    location: name(&q["location_id"]),
                    ..Default::default()
                })
            })
            .collect())
    }

    fn quantity(&self, order: i64) -> Result<f64> {
        Ok(real(&self.one("mrp.production", order, &["qty_producing"])?["qty_producing"]))
    }

    /// Üretilen adet yazılınca Odoo gereken malzemeyi reçeteden kendisi hesaplar.
    fn produce(&self, order: i64, to: f64) -> Result<()> {
        self.call("mrp.production", "write", &json!({ "ids": [order], "vals": { "qty_producing": to } }))?;
        self.call("mrp.production", "set_qty_producing", &json!({ "ids": [order] }))?;
        Ok(())
    }

    /// Emrin plaka satırı: reçetenin bu malzemeyi isteyen hareketi.
    fn supply(&self, order: i64, material: &str) -> Result<Option<Value>> {
        let Ok(product) = material.parse::<i64>() else { return Ok(None) };
        let domain = json!([["raw_material_production_id", "=", order], ["product_id", "=", product], ["state", "not in", ["done", "cancel"]]]);
        Ok(self.search("stock.move", &domain, &["quantity", "product_uom", "manual_consumption", "picked"], PAGE)?.into_iter().next())
    }

    /// Elle yazılmış tüketim; reçeteden hesaplanan miktar sayılmaz.
    fn consumed(&self, supply: i64) -> Result<f64> {
        let m = self.one("stock.move", supply, &["quantity", "manual_consumption", "picked"])?;
        Ok(if m["manual_consumption"] == true && m["picked"] == true { real(&m["quantity"]) } else { 0.0 })
    }

    fn consume(&self, supply: i64, to: f64) -> Result<()> {
        // Bu işaret, sonraki adet değişiminde Odoo'nun ölçülen tüketimi reçeteyle ezmesini önler.
        let vals = json!({ "quantity": to, "manual_consumption": true, "picked": true });
        self.call("stock.move", "write", &json!({ "ids": [supply], "vals": vals, "context": { "force_manual_consumption": true } })).map(drop)
    }

    /// Odoo onay isteyince kapatmak yerine pencere tanımı döner. Ölçülen tüketim reçeteden hemen hep farklıdır:
    /// "uyarıyla izinli" emirde uyarı onaylanır, "engelli" emir Odoo'da yetkilisine kalır.
    fn close(&self, order: i64) -> Result<bool> {
        let a = self.call("mrp.production", "button_mark_done", &json!({ "ids": [order] }))?;
        if a["res_model"] != "mrp.consumption.warning" || self.one("mrp.production", order, &["consumption"])?["consumption"] != "warning" {
            return Ok(!a.is_object());
        }
        let a = self.call("mrp.production", "button_mark_done", &json!({ "ids": [order], "context": { "skip_consumption": true } }))?;
        Ok(!a.is_object())
    }

    fn post(&self, r: &Report, order: i64, target: &str, body: &str, steps: &mut Steps) -> Result<()> {
        let file = r.report.as_ref().filter(|f| !f.bytes.is_empty());
        let shown = json!({ "note": body, "file": file.map(|f| &f.name) });
        steps.once(&format!("note:{order}"), What::Note, target, shown, |_| {
            let old = json!([["model", "=", "mrp.production"], ["res_id", "=", order], ["body", "ilike", marker(r)]]);
            if let Some(m) = self.search("mail.message", &old, &["id"], 1)?.first() {
                return Ok(m["id"].clone());
            }
            let mut files = vec![];
            if let Some(f) = file {
                let same = json!([["res_model", "=", "mrp.production"], ["res_id", "=", order], ["name", "=", f.name]]);
                match self.search("ir.attachment", &same, &["id"], 1)?.first() {
                    Some(a) => files.push(a["id"].clone()),
                    None => {
                        let vals = json!([{ "name": f.name, "datas": BASE64.encode(&f.bytes), "res_model": "mrp.production", "res_id": order, "mimetype": "application/pdf" }]);
                        files.push(self.call("ir.attachment", "create", &json!({ "vals_list": vals }))?[0].take());
                    }
                }
            }
            let args = json!({ "ids": [order], "body": html(body), "body_is_html": true, "message_type": "comment", "subtype_xmlid": "mail.mt_note", "attachment_ids": files });
            self.call("mrp.production", "message_post", &args)
        })?;
        Ok(())
    }

    fn cut(&self, r: &Report, order: &str, lines: &[&Cut], steps: &mut Steps, out: &mut Sent) -> Result<()> {
        let key: i64 = order.parse().map_err(|_| Error::new(Fault::Missing, order))?;
        let o = self.one("mrp.production", key, &["name", "state", "product_qty"])?;
        let target = text(&o["name"]);
        let closed = matches!(o["state"].as_str(), Some("done" | "cancel"));
        let good: f64 = lines.iter().map(|l| f64::from(l.good)).sum();
        if closed && !steps.done.contains_key("closed") && !steps.done.keys().any(|k| k.ends_with(&format!(":{order}"))) {
            out.by_hand(target, Why::Posted);
            return Ok(());
        }
        if good > 0.0 {
            steps.shift((&format!("qty:{order}"), What::Quantity, &target), (good, ""), || self.quantity(key), |to| self.produce(key, to))?;
        }
        let mut shares: BTreeMap<&str, f64> = BTreeMap::new();
        for l in lines.iter().filter(|l| !l.material.is_empty()) {
            *shares.entry(&l.material).or_default() += l.share;
        }
        for (material, share) in shares {
            let step = format!("material:{order}:{material}");
            if steps.done.contains_key(&step) {
                continue;
            }
            let Some(m) = self.supply(key, material)? else { continue };
            // Birim çevrilemiyorsa reçetenin miktarı kalır.
            let unit = name(&m["product_uom"]);
            let Some(used) = r.amount(&unit, share) else { continue };
            let supply = id(&m["id"]);
            let mut done = steps.shift((&step, What::Material, &target), (used, &unit), || self.consumed(supply), |to| self.consume(supply, to))?;
            if steps.dry {
                continue;
            }
            done["move"] = supply.into();
            steps.keep(&step, done);
            // Odoo dökümü kendi ayırma kuralına göre seçer; kesilenle aynı mı?
            if !r.sheet.heat.is_empty() {
                let lots = self.search("stock.move.line", &json!([["move_id", "=", supply]]), &["lot_id"], PAGE)?;
                if lots.iter().any(|l| id(&l["lot_id"]) != 0 && name(&l["lot_id"]) != r.sheet.heat) {
                    out.by_hand(target.clone(), Why::Lot);
                }
            }
        }
        self.post(r, key, &target, &note(r, lines), steps)?;
        out.draft = true;
        if self.setup.submit && !steps.dry && self.quantity(key)? + 1e-6 >= real(&o["product_qty"]) {
            out.draft = false;
            let done = steps.once(&format!("submit:{order}"), What::Submit, &target, json!({}), |_| {
                if self.one("mrp.production", key, &["state"])?["state"] == "done" {
                    return Ok(json!(true));
                }
                self.close(key).map(Value::Bool)
            })?;
            if done == false && self.one("mrp.production", key, &["state"])?["state"] != "done" {
                out.draft = true;
                out.by_hand(target.clone(), Why::Confirm);
            }
        }
        out.names.push(target);
        Ok(())
    }

    fn undo(&self, r: &Report, steps: &mut Steps, out: &mut Sent) -> Result<()> {
        let mut notes: BTreeMap<i64, String> = BTreeMap::new();
        for (step, v) in steps.before.clone() {
            let mut parts = step.splitn(3, ':');
            let (Some(kind @ ("qty" | "material" | "note")), Some(order)) = (parts.next(), parts.next()) else { continue };
            let Ok(key) = order.parse::<i64>() else { continue };
            let o = self.one("mrp.production", key, &["name", "state"])?;
            let target = text(&o["name"]);
            if matches!(o["state"].as_str(), Some("done" | "cancel")) {
                if !out.manual.iter().any(|m| m.name == target) {
                    out.by_hand(target, Why::Posted);
                }
                continue;
            }
            let add = (-real(&v["add"]), v["unit"].as_str().unwrap_or_default());
            match kind {
                "qty" => drop(steps.shift((&step, What::Quantity, &target), add, || self.quantity(key), |to| self.produce(key, to))?),
                "material" => {
                    let supply = id(&v["move"]);
                    steps.shift((&step, What::Material, &target), add, || self.consumed(supply), |to| self.consume(supply, to))?;
                }
                _ => {}
            }
            notes.insert(key, target);
        }
        for (key, target) in notes {
            let body = format!("SmartNestPro {}: undone\n{}", r.program.number, marker(r));
            self.post(&Report { report: None, ..r.clone() }, key, &target, &body, steps)?;
            out.names.push(target);
        }
        out.draft = !out.names.is_empty();
        Ok(())
    }
}

/// Bir kaydın çizimi: en çok istenen türde, en yeni dosya.
fn best(files: &[Value], model: &str, record: i64) -> Option<Value> {
    let own = files.iter().filter(|f| f["res_model"] == model && id(&f["res_id"]) == record && drawn(&text(&f["name"])));
    own.max_by_key(|f| (std::cmp::Reverse(rank(&text(&f["name"]))), text(&f["write_date"]))).cloned()
}

impl Site for Odoo {
    fn hello(&mut self) -> Result<Hello> {
        let me = self.call("res.users", "context_get", &json!({}))?;
        let user = self.one("res.users", id(&me["uid"]), &["login"]).map(|u| text(&u["login"])).unwrap_or_default();
        let version =
            self.web.json("POST", "/web/webclient/version_info", &json!({})).ok().and_then(|a| a.value().ok()).map(|v| text(&v["result"]["server_version"]));
        let sheets = if self.setup.stock && !self.setup.group.trim().is_empty() { Some(self.sheets(&self.sheet_items()?)?.len()) } else { None };
        Ok(Hello { user, version: version.unwrap_or_default(), orders: self.open_orders(&["name"])?.len(), sheets })
    }

    fn fetch(&mut self, known: &Known) -> Result<Intake> {
        let mut out = Intake::default();
        let sheet_items = self.sheet_items()?;
        let fields = [
            "name",
            "product_id",
            "product_qty",
            "qty_produced",
            "qty_producing",
            "date_deadline",
            "date_finished",
            "origin",
            "write_date",
            "bom_id",
            "move_raw_ids",
            "workorder_ids",
        ];
        let list = self.open_orders(&fields)?;
        let open: BTreeSet<String> = list.iter().map(|o| id(&o["id"]).to_string()).collect();
        // Listeden düşen emrin ne olduğu ayrıca sorulur; silinmişse vazgeçilmiştir.
        let gone: Vec<i64> = known.orders.keys().filter(|k| !open.contains(*k)).filter_map(|k| k.parse().ok()).collect();
        let ended = if gone.is_empty() { vec![] } else { self.search("mrp.production", &json!([["id", "in", gone]]), &["state", "write_date"], 20_000)? };
        for key in gone {
            let now = ended.iter().find(|o| id(&o["id"]) == key);
            let state = match now.and_then(|o| o["state"].as_str()) {
                Some("done") => State::Closed,
                // Hâlâ açık ama süzgeçten çıkmış (şirket, işlem değişmiş): dokunulmaz.
                Some(s) if OPEN.contains(&s) => continue,
                _ => State::Cancelled,
            };
            out.message.orders.push(Order { id: key.to_string(), stamp: now.map(|o| text(&o["write_date"])).unwrap_or_default(), state, ..Default::default() });
        }

        let fresh: Vec<&Value> = list.iter().filter(|o| known.orders.get(&id(&o["id"]).to_string()) != Some(&text(&o["write_date"]))).collect();
        let moves: Vec<i64> = fresh.iter().flat_map(|o| o["move_raw_ids"].as_array().into_iter().flatten().map(id)).collect();
        let moves = if moves.is_empty() {
            vec![]
        } else {
            self.search("stock.move", &json!([["id", "in", moves]]), &["product_id", "raw_material_production_id"], 20_000)?
        };
        let needs =
            |o: &Value| -> Vec<&Value> { moves.iter().filter(|m| id(&m["raw_material_production_id"]) == id(&o["id"])).map(|m| &m["product_id"]).collect() };
        let sheet = |o: &Value| -> Option<&Value> {
            let list = needs(o);
            let known = |p: &&&Value| known.materials.contains(&id(p).to_string());
            list.iter()
                .find(|p| sheet_items.contains_key(&id(p)))
                .or_else(|| list.iter().find(known))
                .or_else(|| list.first().filter(|_| list.len() == 1 && sheet_items.is_empty()))
                .copied()
        };
        // Kategori seçildiyse plakası olmayan emir kesim işi değildir.
        let fresh: Vec<&Value> = fresh.into_iter().filter(|o| self.setup.group.trim().is_empty() || sheet(o).is_some()).collect();
        let products: BTreeSet<i64> = fresh.iter().map(|o| id(&o["product_id"])).collect();
        let products = if products.is_empty() {
            vec![]
        } else {
            self.search("product.product", &json!([["id", "in", products]]), &["name", "default_code", "product_tmpl_id"], 20_000)?
        };
        let product = |o: &Value| products.iter().find(|p| p["id"] == o["product_id"][0]);
        let of = |f: &str| -> Vec<i64> { fresh.iter().map(|o| id(&o[f])).filter(|i| *i != 0).collect() };
        let templates: Vec<i64> = products.iter().map(|p| id(&p["product_tmpl_id"])).collect();
        let mut files = vec![];
        for (model, ids) in [("mrp.production", of("id")), ("mrp.bom", of("bom_id")), ("product.product", of("product_id")), ("product.template", templates)] {
            if !ids.is_empty() {
                files.extend(self.search(
                    "ir.attachment",
                    &json!([["res_model", "=", model], ["res_id", "in", ids]]),
                    &["name", "res_model", "res_id", "checksum", "write_date"],
                    20_000,
                )?);
            }
        }
        // Satış uygulaması kurulu olmayabilir veya izin verilmemiş olabilir; müşteri o zaman boş kalır.
        let origins: BTreeSet<String> = fresh.iter().map(|o| text(&o["origin"])).filter(|s| !s.is_empty()).collect();
        let sales = if origins.is_empty() {
            vec![]
        } else {
            self.search("sale.order", &json!([["name", "in", origins]]), &["name", "partner_id"], 20_000).unwrap_or_default()
        };
        let works: Vec<i64> = fresh.iter().flat_map(|o| o["workorder_ids"].as_array().into_iter().flatten().map(id)).collect();
        let works = if works.is_empty() || self.setup.operation.trim().is_empty() {
            vec![]
        } else {
            self.search("mrp.workorder", &json!([["id", "in", works]]), &["name", "production_id", "sequence"], 20_000).unwrap_or_default()
        };

        for o in fresh {
            let (key, item) = (id(&o["id"]), id(&o["product_id"]));
            let info = product(o);
            let (part, file) = match best(&files, "mrp.production", key) {
                // Yalnız bu emre ekli çizim ürünün çizimi değildir; parça ayrı sayılır.
                Some(f) => (format!("{item}@{key}"), Some(f)),
                None => {
                    let template = info.map_or(0, |p| id(&p["product_tmpl_id"]));
                    let places = [("mrp.bom", id(&o["bom_id"])), ("product.product", item), ("product.template", template)];
                    (item.to_string(), places.iter().find_map(|(m, i)| best(&files, m, *i)))
                }
            };
            let partner = sales.iter().find(|s| s["name"] == o["origin"]).map(|s| &s["partner_id"]);
            let mut ops: Vec<&Value> = works.iter().filter(|w| id(&w["production_id"]) == key).collect();
            ops.sort_by_key(|w| (w["sequence"].as_i64(), id(&w["id"])));
            let next = ops.iter().position(|w| text(&w["name"]) == self.setup.operation.trim()).and_then(|i| ops.get(i + 1)).map(|w| text(&w["name"]));
            out.message.orders.push(Order {
                id: key.to_string(),
                number: text(&o["name"]),
                customer: partner.map(|p| Customer { id: id(p).to_string(), name: name(p) }).unwrap_or_default(),
                due: [&o["date_deadline"], &o["date_finished"]].into_iter().map(|d| local_day(d, self.setup.zone)).find(|d| !d.is_empty()).unwrap_or_default(),
                note: text(&o["origin"]),
                state: State::Open,
                lines: vec![Line {
                    id: "1".into(),
                    part: part.clone(),
                    quantity: real(&o["product_qty"]),
                    done: real(&o["qty_produced"]) + real(&o["qty_producing"]),
                    note: String::new(),
                }],
                stamp: text(&o["write_date"]),
            });
            if out.message.parts.iter().any(|p| p.id == part) {
                continue;
            }
            let title = info.map_or_else(|| name(&o["product_id"]), |p| text(&p["name"]));
            let code = info.map(|p| text(&p["default_code"])).filter(|c| !c.is_empty()).unwrap_or_else(|| title.clone());
            let mut drawing = file.as_ref().map(|f| Drawing { name: text(&f["name"]), stamp: text(&f["checksum"]), ..Default::default() });
            if let (Some(own), Some(f)) = (&mut drawing, &file)
                && known.drawings.get(&part) != Some(&own.stamp)
            {
                let got = self.one("ir.attachment", id(&f["id"]), &["datas"]).and_then(|a| {
                    let raw = text(&a["datas"]);
                    BASE64.decode(raw).map_err(|e| Error::new(Fault::Damaged, e))
                });
                match got {
                    Ok(bytes) => own.bytes = Some(bytes),
                    Err(e) => out.lost.push((code.clone(), format!("{}: {}", own.name, e.detail))),
                }
            }
            let material = sheet(o).map(|p| Material { code: id(p).to_string(), name: name(p), ..Default::default() }).unwrap_or_default();
            out.message.parts.push(Part { id: part, code, name: title, next: next.unwrap_or_default(), material, drawing, ..Default::default() });
        }

        if self.setup.stock && !self.setup.group.trim().is_empty() {
            out.message.stock = self.sheets(&sheet_items)?;
            out.message.stock_complete = true;
        }
        // Üretim emri kapanana kadar yazdığımız tüketim stoktan düşmez.
        let of = |d: &BTreeMap<String, Value>| -> Vec<i64> { d.keys().filter_map(|k| k.strip_prefix("note:")?.parse().ok()).collect() };
        let waiting: Vec<i64> = known.drafts.values().flat_map(&of).collect::<BTreeSet<_>>().into_iter().collect();
        if !waiting.is_empty() {
            let still: BTreeSet<i64> =
                self.search("mrp.production", &json!([["id", "in", waiting], ["state", "in", OPEN]]), &["id"], 20_000)?.iter().map(|o| id(&o["id"])).collect();
            out.drafts = known.drafts.iter().filter(|(_, d)| of(d).iter().any(|o| still.contains(o))).map(|(k, _)| k.clone()).collect();
        }
        Ok(out)
    }

    fn send(&mut self, r: &Report, steps: &mut Steps) -> Result<Sent> {
        let mut out = Sent::default();
        match r.kind {
            Event::Undone => self.undo(r, steps, &mut out)?,
            Event::Cut => {
                for (order, lines) in &by_order(r) {
                    self.cut(r, order, lines, steps, &mut out)?;
                }
            }
            Event::Released | Event::Cancelled => {}
        }
        Ok(out)
    }
}
