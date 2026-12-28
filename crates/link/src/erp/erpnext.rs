//! ERPNext (Frappe REST, sürüm 15 ve 16): iş emri okur, üretim hareketi veya iş kartı yazar.
//!
//! Sipariş = `Work Order`. Çizim iş emrine, reçeteye veya ürüne ekli dosyadır; hangisi varsa o sırayla.
//! Kesim işlemi seçilmediyse iş emri başına bir `Stock Entry` (Manufacture), seçildiyse o işlemin
//! `Job Card`ı yazılır. Kayıt, kullanıcı aksini seçmedikçe taslak kalır.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{
    Event, Hello, Intake, Known, Report, Sent, Setup, Site, Steps, Unit, What, Why, by_order,
    doc::{Customer, Cut, Drawing, Line, Material, Order, Part, Sheet, State},
    drawn, marker, note, rank, rounded,
    web::{Web, day, leaf, moment, real, stamp, text},
};
use crate::{Error, Fault, Result, http::encode};

const PAGE: usize = 200;
/// Bir okumada en çok iş emri.
const MOST: usize = 2000;
/// Adres satırı uzamasın diye bir süzgece yazılan ad.
const NAMES: usize = 40;
const OPEN: [&str; 2] = ["Not Started", "In Process"];

pub struct Erpnext {
    web: Web,
    setup: Setup,
}

/// Frappe'nin iletisi: `_server_messages` içinde JSON içinde JSON, yoksa `exception`.
fn said(v: &Value) -> Option<String> {
    let list: Vec<String> = v["_server_messages"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    let own: Vec<String> = list.iter().filter_map(|m| serde_json::from_str::<Value>(m).ok()).map(|m| text(&m["message"])).filter(|m| !m.is_empty()).collect();
    if own.is_empty() { ["exception", "message", "exc_type"].iter().map(|k| text(&v[*k])).find(|s| !s.is_empty()) } else { Some(own.join(" ")) }
}

impl Erpnext {
    pub fn open(setup: &Setup, secret: &str) -> Result<Self> {
        let mut web = Web::new(&setup.url)?;
        web.header("Authorization", format!("token {}:{}", setup.user.trim(), secret.trim()));
        Ok(Self { web, setup: setup.clone() })
    }

    fn ask(&self, method: &str, path: &str, body: &Value) -> Result<Value> {
        let a = self.web.json(method, path, body)?;
        if a.ok() { a.value() } else { Err(a.fault(said)) }
    }

    /// Bütün sayfalar; `filters` boş değilse hepsi birden sağlanmalı.
    fn list(&self, doctype: &str, fields: &[&str], filters: &Value, most: usize) -> Result<Vec<Value>> {
        let mut out = vec![];
        loop {
            let path = format!(
                "/api/resource/{}?fields={}&filters={}&order_by={}&limit_start={}&limit_page_length={PAGE}",
                encode(doctype),
                encode(&json!(fields).to_string()),
                encode(&filters.to_string()),
                encode("creation desc, name desc"),
                out.len()
            );
            let v = self.ask("GET", &path, &Value::Null)?;
            let page = v["data"].as_array().ok_or_else(|| Error::new(Fault::Damaged, doctype))?;
            out.extend(page.iter().cloned());
            if page.len() < PAGE || out.len() >= most {
                return Ok(out);
            }
        }
    }

    /// `field` şu adlardan biri olan kayıtlar; adlar parça parça sorulur.
    fn among(&self, doctype: &str, fields: &[&str], field: &str, names: &BTreeSet<String>, more: &[Value]) -> Result<Vec<Value>> {
        let names: Vec<&String> = names.iter().filter(|n| !n.is_empty()).collect();
        let mut out = vec![];
        for part in names.chunks(NAMES) {
            let mut filters = vec![json!([field, "in", part])];
            filters.extend_from_slice(more);
            out.extend(self.list(doctype, fields, &filters.into(), 20_000)?);
        }
        Ok(out)
    }

    fn get(&self, doctype: &str, name: &str) -> Result<Value> {
        Ok(self.ask("GET", &format!("/api/resource/{}/{}", encode(doctype), encode(name)), &Value::Null)?["data"].take())
    }

    fn put(&self, doctype: &str, name: &str, body: &Value) -> Result<Value> {
        Ok(self.ask("PUT", &format!("/api/resource/{}/{}", encode(doctype), encode(name)), body)?["data"].take())
    }

    fn open_orders(&self) -> Result<Vec<Value>> {
        let mut filters = vec![json!(["docstatus", "=", 1]), json!(["status", "in", OPEN])];
        if !self.setup.company.trim().is_empty() {
            filters.push(json!(["company", "=", self.setup.company.trim()]));
        }
        self.list("Work Order", &["name", "modified"], &filters.into(), MOST)
    }

    /// Grubun kendisi ve altındakiler.
    fn groups(&self) -> Result<BTreeSet<String>> {
        let name = self.setup.group.trim();
        if name.is_empty() {
            return Ok(BTreeSet::new());
        }
        let own = self.get("Item Group", name)?;
        let under = json!([["lft", ">=", own["lft"]], ["rgt", "<=", own["rgt"]]]);
        Ok(self.list("Item Group", &["name"], &under, 5000)?.iter().map(|g| text(&g["name"])).chain([name.to_owned()]).collect())
    }

    fn sheets(&self, groups: &BTreeSet<String>) -> Result<Vec<Sheet>> {
        let items = self.among("Item", &["name", "item_name", "stock_uom", "has_batch_no"], "item_group", groups, &[json!(["disabled", "=", 0])])?;
        let by: BTreeMap<String, &Value> = items.iter().map(|i| (text(&i["name"]), i)).collect();
        let mut more = vec![json!(["actual_qty", ">", 0])];
        if !self.setup.warehouse.trim().is_empty() {
            more.push(json!(["warehouse", "=", self.setup.warehouse.trim()]));
        }
        let bins = self.among("Bin", &["item_code", "warehouse", "actual_qty", "valuation_rate"], "item_code", &by.keys().cloned().collect(), &more)?;
        let mut out = vec![];
        for b in bins {
            let (code, warehouse) = (text(&b["item_code"]), text(&b["warehouse"]));
            let Some(item) = by.get(&code) else { continue };
            let whole = Sheet {
                id: format!("{code}|{warehouse}|"),
                code: code.clone(),
                material: Material { code: code.clone(), name: text(&item["item_name"]), ..Default::default() },
                count: real(&b["actual_qty"]),
                unit: text(&item["stock_uom"]),
                cost: Some(real(&b["valuation_rate"])).filter(|c| *c > 0.0),
                location: warehouse.clone(),
                ..Default::default()
            };
            if real(&item["has_batch_no"]) != 1.0 {
                out.push(whole);
                continue;
            }
            let path = "/api/method/erpnext.stock.doctype.batch.batch.get_batch_qty";
            let batches = self.ask("POST", path, &json!({ "item_code": code, "warehouse": warehouse }))?;
            for x in batches["message"].as_array().into_iter().flatten().filter(|x| real(&x["qty"]) > 0.0) {
                let heat = text(&x["batch_no"]);
                out.push(Sheet { id: format!("{code}|{warehouse}|{heat}"), code: format!("{code}-{heat}"), heat, count: real(&x["qty"]), ..whole.clone() });
            }
        }
        Ok(out)
    }

    /// Dosyanın içeriği. ERPNext başka sunucudaki dosyaya da bağ tutabilir; oraya gidilmez.
    fn file(&self, url: &str) -> Result<Vec<u8>> {
        if !url.starts_with("/files/") && !url.starts_with("/private/files/") {
            return Err(Error::new(Fault::Address, url));
        }
        let a = self.web.ask("GET", &format!("/api/method/download_file?file_url={}", encode(url)), "", &[])?;
        if a.ok() { Ok(a.body) } else { Err(a.fault(said)) }
    }

    /// İşaretimizi taşıyan üretim hareketi: önceki deneme yanıtı alamadan kesilmiş olabilir.
    fn ours(&self, order: &str, mark: &str) -> Result<Option<String>> {
        let filters = json!([["work_order", "=", order], ["docstatus", "<", 2], ["remarks", "like", format!("%{mark}%")]]);
        Ok(self.list("Stock Entry", &["name"], &filters, PAGE)?.first().map(|x| text(&x["name"])))
    }

    /// Birimde kesirli miktar yazılabiliyor mu? "Adet" gibi birimlerde ERPNext geri çevirir.
    fn fractional(&self, uom: &str) -> bool {
        self.get("UOM", uom).is_ok_and(|u| real(&u["must_be_whole_number"]) != 1.0)
    }

    /// Üretim hareketinin taslağı: reçeteye göre ERPNext hazırlar, plaka tüketimi ölçülenle değişir.
    fn entry(&self, r: &Report, order: &str, lines: &[&Cut], largest: bool) -> Result<Value> {
        let (good, scrap) = lines.iter().fold((0, 0), |s, l| (s.0 + l.good, s.1 + l.scrap));
        let path = "/api/method/erpnext.manufacturing.doctype.work_order.work_order.make_stock_entry";
        let mut e = self.ask("POST", path, &json!({ "work_order_id": order, "purpose": "Manufacture", "qty": good + scrap }))?["message"].take();
        let Some(doc) = e.as_object_mut() else { return Err(Error::new(Fault::Damaged, "make_stock_entry")) };
        doc.retain(|k, v| {
            !v.is_null() && !["name", "owner", "creation", "modified", "modified_by", "__islocal", "__unsaved", "docstatus"].contains(&k.as_str())
        });
        doc.insert("remarks".into(), note(r, lines).into());
        doc.insert("process_loss_qty".into(), scrap.into());
        let mut shares: BTreeMap<&str, f64> = BTreeMap::new();
        for l in lines.iter().filter(|l| !l.material.is_empty()) {
            *shares.entry(l.material.as_str()).or_default() += l.share;
        }
        let mut rows = std::mem::take(&mut doc["items"]);
        if let Some(rows) = rows.as_array_mut() {
            for row in rows.iter_mut() {
                let Some(m) = row.as_object_mut() else { continue };
                m.retain(|k, v| {
                    !v.is_null() && !["name", "parent", "owner", "creation", "modified", "modified_by", "__islocal", "docstatus"].contains(&k.as_str())
                });
                if real(row.get("is_finished_item").unwrap_or(&Value::Null)) == 1.0 {
                    set(row, f64::from(good));
                } else if let Some(share) = shares.get(text(&row["item_code"]).as_str()) {
                    let uom = text(&row["stock_uom"]);
                    // Birim çevrilemiyorsa reçetenin miktarı kalır; yanlış stok düşülmesin.
                    match r.amount(&uom, *share) {
                        Some(v) if Unit::of(&uom) != Some(Unit::Sheet) || self.fractional(&uom) => set(row, rounded(v)),
                        // Yarım plaka yazılamayan birimde plakanın tamamı en çok parçası olan emre düşer.
                        Some(_) => set(row, if largest { r.sheet.sheets.ceil() } else { 0.0 }),
                        None => {}
                    }
                    let batch = r.sheet.id.rsplit('|').next().unwrap_or_default();
                    if r.sheet.id.contains('|') && !batch.is_empty() && r.sheet.id.starts_with(&format!("{}|", text(&row["item_code"]))) {
                        row["batch_no"] = batch.into();
                        row["use_serial_batch_fields"] = 1.into();
                    }
                }
            }
            rows.retain(|row| real(&row["qty"]) > 0.0);
        }
        doc["items"] = rows;
        Ok(e)
    }

    fn manufacture(&self, r: &Report, order: &str, lines: &[&Cut], largest: bool, steps: &mut Steps, out: &mut Sent) -> Result<()> {
        let key = format!("entry:{order}");
        let body = if steps.done.contains_key(&key) { Value::Null } else { self.entry(r, order, lines, largest)? };
        let made = steps.once(&key, What::Entry, order, body, |body| {
            if let Some(name) = self.ours(order, &marker(r))? {
                return Ok(name.into());
            }
            Ok(self.ask("POST", "/api/resource/Stock%20Entry", body)?["data"]["name"].take())
        })?;
        let name = text(&made);
        if self.setup.submit {
            steps.once(&format!("submit:{order}"), What::Submit, &name, json!({ "docstatus": 1 }), |body| {
                // Yanıtı alınamayan önceki deneme kaydı kesinleştirmiş olabilir.
                if real(&self.get("Stock Entry", &name)?["docstatus"]) != 1.0 {
                    self.put("Stock Entry", &name, body)?;
                }
                Ok(name.clone().into())
            })?;
        }
        out.draft |= !self.setup.submit;
        out.names.extend(Some(name).filter(|n| !n.is_empty()));
        Ok(())
    }

    /// Kesim işleminin açık iş kartı.
    fn card(&self, order: &str, mark: &str) -> Result<Value> {
        let filters = json!([["work_order", "=", order], ["operation", "=", self.setup.operation.trim()], ["docstatus", "=", 0]]);
        let cards = self.list("Job Card", &["name", "for_quantity", "total_completed_qty", "process_loss_qty", "remarks"], &filters, PAGE)?;
        let left = |c: &Value| real(&c["for_quantity"]) - real(&c["total_completed_qty"]) - real(&c["process_loss_qty"]);
        let own = cards.iter().find(|c| text(&c["remarks"]).contains(mark)).or_else(|| cards.iter().rev().find(|c| left(c) > 0.0));
        own.cloned().ok_or_else(|| Error::new(Fault::Missing, format!("Job Card: {order} / {}", self.setup.operation.trim())))
    }

    fn job(&self, r: &Report, order: &str, lines: &[&Cut], (from, share): (f64, f64), steps: &mut Steps, out: &mut Sent) -> Result<()> {
        let mark = marker(r);
        let key = format!("card:{order}");
        let (good, scrap) = lines.iter().fold((0, 0), |s, l| (s.0 + l.good, s.1 + l.scrap));
        let card = if steps.done.contains_key(&key) { Value::Null } else { self.card(order, &mark)? };
        let name = text(&card["name"]);
        let mut log = json!({ "completed_qty": good });
        // Aynı tezgâhın iki kaydı ERPNext'te çakışamaz: ölçülen süre siparişler arasında art arda bölünür.
        // Saatler ERP'nin saat diliminde yazılır.
        if let (Some(a), Some(b)) = (moment(&r.program.started), moment(&r.program.ended))
            && b > a
        {
            let at = |part: f64| stamp(a + self.setup.zone + ((b - a) as f64 * part) as i64);
            (log["from_time"], log["to_time"]) = (at(from).into(), at(from + share).into());
        }
        let body = json!({ "add": log, "process_loss_qty": scrap, "remarks": note(r, lines) });
        let done = steps.once(&key, What::JobCard, &name, body, |_| {
            let now = self.get("Job Card", &name)?;
            let remarks = text(&now["remarks"]);
            let mut rows: Vec<Value> = now["time_logs"].as_array().cloned().unwrap_or_default();
            if remarks.contains(&mark) {
                return Ok(json!({ "card": name, "row": rows.last().map(|x| x["name"].clone()), "scrap": scrap }));
            }
            rows.push(log.clone());
            let text = [remarks, note(r, lines)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n");
            let body = json!({
                "time_logs": rows, "process_loss_qty": real(&now["process_loss_qty"]) + f64::from(scrap),
                "remarks": text,
            });
            let after = self.put("Job Card", &name, &body)?;
            Ok(json!({ "card": name, "row": after["time_logs"].as_array().and_then(|l| l.last()).map(|x| x["name"].clone()), "scrap": scrap }))
        })?;
        let name = if name.is_empty() { text(&done["card"]) } else { name };
        if self.setup.submit && !steps.dry {
            // Kart ancak emrin bütün adedi yazılınca kesinleşebilir; o güne kadar taslak durur.
            let now = self.get("Job Card", &name)?;
            let full = real(&now["total_completed_qty"]) + real(&now["process_loss_qty"]) >= real(&now["for_quantity"]);
            if full && real(&now["docstatus"]) == 0.0 {
                steps.once(&format!("submit:{order}"), What::Submit, &name, json!({ "docstatus": 1 }), |body| {
                    Ok(self.put("Job Card", &name, body)?["name"].take())
                })?;
            }
        }
        out.draft |= !self.setup.submit;
        out.names.extend(Some(name).filter(|n| !n.is_empty()));
        Ok(())
    }

    fn attach(&self, r: &Report, order: &str, steps: &mut Steps) -> Result<()> {
        let Some(f) = r.report.as_ref().filter(|f| !f.bytes.is_empty()) else { return Ok(()) };
        steps.once(&format!("file:{order}"), What::Attach, order, json!({ "file": f.name }), |_| {
            // Frappe aynı adda dosyaya ek koyar: `N-0012-1a2b.pdf`.
            let stem = f.name.rsplit_once('.').map_or(f.name.as_str(), |x| x.0);
            let filters = json!([["attached_to_doctype", "=", "Work Order"], ["attached_to_name", "=", order], ["file_name", "like", format!("{stem}%")]]);
            if let Some(old) = self.list("File", &["name"], &filters, PAGE)?.first() {
                return Ok(old["name"].clone());
            }
            let fields = [("is_private", "1"), ("doctype", "Work Order"), ("docname", order)];
            let a = self.web.upload("/api/method/upload_file", &fields, ("file", &f.name, "application/pdf", &f.bytes))?;
            if a.ok() { Ok(a.value()?["message"]["name"].take()) } else { Err(a.fault(said)) }
        })?;
        Ok(())
    }

    /// Geri alma: taslağımız silinir, kesinleşmiş kayıt ya iptal edilir ya da elle düzeltilmek üzere bildirilir.
    fn undo(&self, r: &Report, steps: &mut Steps, out: &mut Sent) -> Result<()> {
        let of = format!("SNP:{}", r.of);
        for (key, v) in steps.before.clone() {
            let Some((kind, order)) = key.split_once(':') else { continue };
            match kind {
                "entry" => {
                    let name = text(&v);
                    let now = match self.get("Stock Entry", &name) {
                        Ok(d) => d,
                        // ERP'de zaten silinmiş; belki yanıtı kaybolan önceki denememizde.
                        Err(e) if e.fault == Fault::Missing => {
                            out.names.push(name);
                            continue;
                        }
                        Err(e) => return Err(e),
                    };
                    let state = real(&now["docstatus"]);
                    if !text(&now["remarks"]).contains(&of) || (state == 1.0 && !self.setup.submit) {
                        out.by_hand(name, Why::Posted);
                    } else if state == 1.0 {
                        steps.once(&format!("undo:{order}"), What::Revoke, &name, json!({ "docstatus": 2 }), |b| {
                            Ok(self.put("Stock Entry", &name, b)?["name"].take())
                        })?;
                        out.names.push(name);
                    } else if state == 0.0 {
                        let path = format!("/api/resource/Stock%20Entry/{}", encode(&name));
                        steps.once(&format!("undo:{order}"), What::EntryDelete, &name, Value::Null, |_| {
                            self.ask("DELETE", &path, &Value::Null).map(|_| json!(name))
                        })?;
                        out.names.push(name);
                    } else {
                        // İptal edilmiş.
                        out.names.push(name);
                    }
                }
                "card" => {
                    let (name, row) = (text(&v["card"]), text(&v["row"]));
                    let now = self.get("Job Card", &name)?;
                    if real(&now["docstatus"]) != 0.0 {
                        out.by_hand(name, Why::Posted);
                        continue;
                    }
                    steps.once(&format!("undo:{order}"), What::JobCard, &name, json!({ "remove": row }), |_| {
                        let remarks = text(&now["remarks"]);
                        if !remarks.contains(&of) {
                            return Ok(json!(name));
                        }
                        let rows: Vec<Value> = now["time_logs"].as_array().into_iter().flatten().filter(|x| text(&x["name"]) != row).cloned().collect();
                        let kept: Vec<&str> = remarks.split("\n\n").filter(|p| !p.contains(&of)).collect();
                        let loss = (real(&now["process_loss_qty"]) - real(&v["scrap"])).max(0.0);
                        self.put("Job Card", &name, &json!({ "time_logs": rows, "process_loss_qty": loss, "remarks": kept.join("\n\n") })).map(|_| json!(name))
                    })?;
                    out.names.push(name);
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Satırın miktarı değişince ona bağlı alanlar da değişir.
fn set(row: &mut Value, qty: f64) {
    let factor = Some(real(&row["conversion_factor"])).filter(|f| *f > 0.0).unwrap_or(1.0);
    row["qty"] = json!(rounded(qty / factor));
    row["transfer_qty"] = json!(qty);
}

/// Bir ürünün çizimi: en çok istenen kayda ekli, en yeni dosya.
struct Files(BTreeMap<(String, String), Value>);

impl Files {
    fn of(list: Vec<Value>) -> Self {
        let mut out: BTreeMap<(String, String), Value> = BTreeMap::new();
        for f in list.into_iter().filter(|f| drawn(&text(&f["file_name"])) || drawn(&text(&f["file_url"]))) {
            let key = (text(&f["attached_to_doctype"]), text(&f["attached_to_name"]));
            let order = |f: &Value| (std::cmp::Reverse(rank(&text(&f["file_name"]))), text(&f["modified"]));
            if out.get(&key).is_none_or(|o| order(o) < order(&f)) {
                out.insert(key, f);
            }
        }
        Self(out)
    }

    fn find(&self, at: &str, name: &str) -> Option<&Value> {
        self.0.get(&(at.to_owned(), name.to_owned()))
    }
}

impl Site for Erpnext {
    fn hello(&mut self) -> Result<Hello> {
        let user = text(&self.ask("GET", "/api/method/frappe.auth.get_logged_user", &Value::Null)?["message"]);
        let versions = self.ask("GET", "/api/method/frappe.utils.change_log.get_versions", &Value::Null).unwrap_or_default();
        let sheets = if !self.setup.stock || self.setup.group.trim().is_empty() { None } else { Some(self.sheets(&self.groups()?)?.len()) };
        Ok(Hello { user, version: text(&versions["message"]["erpnext"]["version"]), orders: self.open_orders()?.len(), sheets })
    }

    fn fetch(&mut self, known: &Known) -> Result<Intake> {
        let mut out = Intake::default();
        let groups = self.groups()?;
        let open: BTreeMap<String, String> = self.open_orders()?.iter().map(|o| (text(&o["name"]), text(&o["modified"]))).collect();
        // Listeden düşen emrin ne olduğu ayrıca sorulur; silinmişse vazgeçilmiştir.
        let gone: BTreeSet<String> = known.orders.keys().filter(|k| !open.contains_key(*k)).cloned().collect();
        let ended = self.among("Work Order", &["name", "status", "docstatus", "modified"], "name", &gone, &[])?;
        for id in gone {
            let now = ended.iter().find(|o| text(&o["name"]) == id);
            let status = now.map(|o| text(&o["status"])).unwrap_or_default();
            let state = if matches!(status.as_str(), "Completed" | "Closed") { State::Closed } else { State::Cancelled };
            out.message.orders.push(Order { stamp: now.map(|o| text(&o["modified"])).unwrap_or_default(), id, state, ..Default::default() });
        }

        let mut docs = vec![];
        for (name, stamp) in &open {
            if known.orders.get(name) != Some(stamp) {
                docs.push(self.get("Work Order", name)?);
            }
        }
        let operation = self.setup.operation.trim();
        let ops = |d: &Value| d["operations"].as_array().map(|l| l.iter().map(|o| text(&o["operation"])).collect::<Vec<_>>()).unwrap_or_default();
        docs.retain(|d| operation.is_empty() || ops(d).iter().any(|o| o == operation));
        let needs = |d: &Value| d["required_items"].as_array().map(|l| l.iter().map(|i| text(&i["item_code"])).collect::<Vec<_>>()).unwrap_or_default();
        let codes: BTreeSet<String> = docs.iter().flat_map(|d| needs(d).into_iter().chain([text(&d["production_item"])])).collect();
        let items = self.among("Item", &["name", "item_name", "item_group"], "name", &codes, &[])?;
        let item = |code: &str| items.iter().find(|i| text(&i["name"]) == code);
        let sales: BTreeSet<String> = docs.iter().map(|d| text(&d["sales_order"])).collect();
        // Satış siparişini görme izni olmayan kullanıcıda müşteri boş kalır.
        let sales = self.among("Sales Order", &["name", "customer", "customer_name"], "name", &sales, &[]).unwrap_or_default();

        // Plaka malzemesi hangi gereken ürün? Grup, sonra eşleme tablosu, sonra tek ürün.
        let sheet = |d: &Value| -> Option<String> {
            let list = needs(d);
            let grouped = |c: &&String| item(c).is_some_and(|i| groups.contains(&text(&i["item_group"])));
            let known = |c: &&String| known.materials.contains(*c);
            list.iter().find(grouped).or_else(|| list.iter().find(known)).or_else(|| list.first().filter(|_| list.len() == 1 && groups.is_empty())).cloned()
        };
        // Grup seçildiyse plakası olmayan emir kesim işi değildir.
        docs.retain(|d| groups.is_empty() || sheet(d).is_some());

        let mut files = vec![];
        for (kind, field) in [("Work Order", "name"), ("BOM", "bom_no"), ("Item", "production_item")] {
            let names = docs.iter().map(|d| text(&d[field])).collect();
            let more = [json!(["attached_to_doctype", "=", kind])];
            files.extend(self.among(
                "File",
                &["file_name", "file_url", "content_hash", "modified", "attached_to_doctype", "attached_to_name"],
                "attached_to_name",
                &names,
                &more,
            )?);
        }
        let files = Files::of(files);

        for d in &docs {
            let (id, code) = (text(&d["name"]), text(&d["production_item"]));
            // Yalnız bu emre ekli çizim ürünün çizimi değildir; parça ayrı sayılır.
            let (part, file) = match files.find("Work Order", &id) {
                Some(f) => (format!("{code}@{id}"), Some(f)),
                None => (code.clone(), files.find("BOM", &text(&d["bom_no"])).or_else(|| files.find("Item", &code))),
            };
            let order = sales.iter().find(|s| s["name"] == d["sales_order"] && !text(&s["name"]).is_empty());
            let ops = ops(d);
            let next = ops.iter().position(|o| !operation.is_empty() && o == operation).and_then(|i| ops.get(i + 1)).cloned().unwrap_or_default();
            out.message.orders.push(Order {
                id: id.clone(),
                number: id.clone(),
                customer: order.map(|s| Customer { id: text(&s["customer"]), name: text(&s["customer_name"]) }).unwrap_or_default(),
                due: [&d["expected_delivery_date"], &d["planned_end_date"]].into_iter().map(day).find(|s| !s.is_empty()).unwrap_or_default(),
                note: text(&d["sales_order"]),
                state: State::Open,
                lines: vec![Line { id: "1".into(), part: part.clone(), quantity: real(&d["qty"]), done: real(&d["produced_qty"]), note: String::new() }],
                stamp: text(&d["modified"]),
            });
            if out.message.parts.iter().any(|p| p.id == part) {
                continue;
            }
            let material = sheet(d).unwrap_or_default();
            let mut drawing = file.map(|f| {
                let stamp =
                    Some(text(&f["content_hash"])).filter(|h| !h.is_empty()).unwrap_or_else(|| format!("{} {}", text(&f["file_url"]), text(&f["modified"])));
                Drawing { name: leaf(&text(&f["file_name"])), stamp, ..Default::default() }
            });
            if let (Some(own), Some(f)) = (&mut drawing, file)
                && known.drawings.get(&part) != Some(&own.stamp)
            {
                match self.file(&text(&f["file_url"])) {
                    Ok(bytes) => own.bytes = Some(bytes),
                    Err(e) => out.lost.push((code.clone(), format!("{}: {}", own.name, e.detail))),
                }
            }
            out.message.parts.push(Part {
                id: part,
                name: text(&d["item_name"]),
                next,
                material: Material { name: item(&material).map(|i| text(&i["item_name"])).unwrap_or_default(), code: material, ..Default::default() },
                drawing,
                code,
                ..Default::default()
            });
        }

        if self.setup.stock && !groups.is_empty() {
            out.message.stock = self.sheets(&groups)?;
            out.message.stock_complete = true;
        }
        // Taslaklarımızdan hangileri daha onaylanmadı?
        let entries: BTreeSet<String> = known.drafts.values().flat_map(|d| d.iter().filter(|(k, _)| k.starts_with("entry:")).map(|(_, v)| text(v))).collect();
        let waiting: BTreeSet<String> =
            self.among("Stock Entry", &["name"], "name", &entries, &[json!(["docstatus", "=", 0])])?.iter().map(|e| text(&e["name"])).collect();
        out.drafts = known
            .drafts
            .iter()
            .filter(|(_, d)| d.iter().any(|(k, v)| k.starts_with("entry:") && waiting.contains(&text(v))))
            .map(|(id, _)| id.clone())
            .collect();
        Ok(out)
    }

    fn send(&mut self, r: &Report, steps: &mut Steps) -> Result<Sent> {
        let mut out = Sent::default();
        match r.kind {
            Event::Undone => self.undo(r, steps, &mut out)?,
            Event::Cut => {
                let orders = by_order(r);
                let share = |l: &[&Cut]| l.iter().map(|c| c.share).sum::<f64>();
                let whole: f64 = orders.values().map(|l| share(l)).sum();
                let first = orders.iter().max_by(|a, b| share(a.1).total_cmp(&share(b.1))).map(|x| *x.0);
                let mut from = 0.0;
                for (order, lines) in &orders {
                    let own = if whole > 0.0 { share(lines) / whole } else { 1.0 };
                    if !self.setup.operation.trim().is_empty() {
                        self.job(r, order, lines, (from, own), steps, &mut out)?;
                    } else if lines.iter().any(|l| l.good > 0) {
                        self.manufacture(r, order, lines, first == Some(order), steps, &mut out)?;
                    } else {
                        // Sağlam parça çıkmadıysa üretim hareketi yazılamaz.
                        out.by_hand(*order, Why::NoGood);
                    }
                    from += own;
                    self.attach(r, order, steps)?;
                }
            }
            Event::Released | Event::Cancelled => {}
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_messages() {
        let v = json!({ "exc_type": "ValidationError", "_server_messages": "[\"{\\\"message\\\": \\\"<b>Row 1</b>: Qty\\\"}\"]" });
        assert_eq!(said(&v).unwrap(), "<b>Row 1</b>: Qty");
        assert_eq!(said(&json!({ "exception": "frappe.PermissionError" })).unwrap(), "frappe.PermissionError");
    }
}
