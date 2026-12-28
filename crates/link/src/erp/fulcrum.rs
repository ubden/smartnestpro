//! Fulcrum (yayımlanmış REST tanımı): yerleşim bekleyen işleri ve çizimlerini okur; iş emri, yerleşim,
//! kesilen adet, kullanılan plaka ve artık yazar. Gerçek hesapla denenmedi.
//!
//! Sipariş = iş (job), satır = işin kesim adımı: `{itemToMakeId}/{jobOperationId}`.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    Event, Hello, Intake, Known, Report, Seen, Sent, Setup, Site, Steps, What, Why,
    doc::{Customer, Cut, Drawing, Line, Material, Order, Part, Sheet, State, whole},
    drawn, rank, rounded,
    web::{Web, local_day, real, text},
};
use crate::{Error, Fault, Result, http::encode};

const PAGE: usize = 500;
const MOST: usize = 5000;
/// Yerleştirilebilen malzeme biçimleri.
const FORMS: [&str; 3] = ["sheet", "plate", "treadPlate"];

pub struct Fulcrum {
    web: Web,
    setup: Setup,
}

/// Bir birimin milimetresi: `Inch`, `inches`, `Millimeter`…
fn mm(unit: &str) -> Option<f64> {
    let u = unit.trim().to_lowercase();
    Some(match u.as_str() {
        "in" | "\"" => 25.4,
        "mm" => 1.0,
        "cm" => 10.0,
        "m" => 1000.0,
        "ft" | "foot" | "feet" => 304.8,
        "yd" => 914.4,
        u if u.starts_with("inch") => 25.4,
        u if u.starts_with("milli") => 1.0,
        u if u.starts_with("centi") => 10.0,
        u if u.starts_with("met") => 1000.0,
        u if u.starts_with("yard") => 914.4,
        _ => return None,
    })
}

/// Hata iletisi: `title`, `detail` veya alan alan `errors`.
fn said(v: &Value) -> Option<String> {
    let fields = v["errors"].as_object().map(|e| e.values().flat_map(|l| l.as_array().into_iter().flatten()).map(text).collect::<Vec<_>>().join(" "));
    fields.into_iter().chain(["detail", "message", "title", "error"].iter().map(|k| text(&v[*k]))).find(|s| !s.is_empty())
}

/// Artığın kimliği iletiden türetilir: yeniden gönderilince aynı artık güncellenir, ikincisi açılmaz.
fn guid(seed: &str) -> String {
    let h: String = Sha256::digest(seed.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-4{}-a{}-{}", &h[..8], &h[8..12], &h[13..16], &h[17..20], &h[20..32])
}

/// İşin bir kesim adımı.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Op<'a> {
    job: &'a str,
    item: &'a str,
    id: &'a str,
}

impl<'a> Op<'a> {
    fn of(c: &'a Cut) -> Option<Self> {
        let (item, id) = c.line.split_once('/')?;
        Some(Self { job: &c.order, item, id })
    }

    fn path(self) -> String {
        format!("/api/jobs/{}/items-to-make/{}/operations/{}", encode(self.job), encode(self.item), encode(self.id))
    }
}

/// Kesim adımının bağlı olduğu iş emri ve iş emrindeki adım.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    order: String,
    step: String,
}

impl Place {
    fn path(&self, end: &str) -> String {
        format!("/api/work-orders/{}/operations/{}/{end}", encode(&self.order), encode(&self.step))
    }
}

impl Fulcrum {
    pub fn open(setup: &Setup, secret: &str) -> Result<Self> {
        let mut web = Web::new(if setup.url.trim().is_empty() { "https://api.fulcrumpro.com" } else { &setup.url })?;
        web.header("Authorization", format!("Bearer {}", secret.trim()));
        Ok(Self { web, setup: setup.clone() })
    }

    fn ask(&self, method: &str, path: &str, body: &Value) -> Result<Value> {
        let a = self.web.json(method, path, body)?;
        if !a.ok() {
            return Err(a.fault(said));
        }
        // Bazı yazma istekleri boş yanıt verir.
        if a.body.is_empty() { Ok(Value::Null) } else { a.value() }
    }

    /// Sayfalar: liste ya doğrudan ya da `data` içinde gelir.
    fn list(&self, path: &str, body: &Value) -> Result<Vec<Value>> {
        let mut out: Vec<Value> = vec![];
        loop {
            let v = self.ask("POST", &format!("{path}?Skip={}&Take={PAGE}", out.len()), body)?;
            let page = v.as_array().or_else(|| v["data"].as_array()).ok_or_else(|| Error::new(Fault::Damaged, path))?;
            out.extend(page.iter().cloned());
            let more = v["hasNextPage"].as_bool().unwrap_or(page.len() == PAGE);
            if !more || page.is_empty() || out.len() >= MOST {
                return Ok(out);
            }
        }
    }

    /// Yerleşim bekleyen işlerin kesim adımları: (iş, adım, üretilecek kalem).
    fn waiting(&self) -> Result<BTreeSet<(String, String, String)>> {
        let groups = self.list("/api/nesting/nestable-jobs/list", &json!({ "needNesting": true, "materialForms": FORMS }))?;
        let operation = self.setup.operation.trim();
        let mut out = BTreeSet::new();
        for g in groups.iter().filter(|g| operation.is_empty() || text(&g["operation"]["name"]) == operation) {
            for j in g["jobOperations"].as_array().into_iter().flatten() {
                out.insert((text(&j["job"]["id"]), text(&j["jobOperationId"]), text(&j["itemToMakeId"])));
            }
        }
        Ok(out)
    }

    /// Sac ve levha kalemleri: kimlik → kalem.
    fn sheet_items(&self) -> Result<BTreeMap<String, Value>> {
        let shapes = self.list("/api/materials/list", &json!({ "forms": FORMS }))?;
        let ids: Vec<String> = shapes.iter().map(|m| text(&m["id"])).collect();
        let grades: BTreeMap<String, String> = shapes.iter().map(|m| (text(&m["id"]), text(&m["grade"]))).collect();
        let mut out = BTreeMap::new();
        for part in ids.chunks(100) {
            for mut i in self.list("/api/items/list/v2", &json!({ "materialIds": part, "isArchived": false }))? {
                let grade = grades.get(&text(&i["materialDetails"]["materialId"])).cloned().unwrap_or_default();
                i["materialDetails"]["grade"] = grade.into();
                out.insert(text(&i["id"]), i);
            }
        }
        Ok(out)
    }

    fn sheets(&self) -> Result<Vec<Sheet>> {
        let items = self.sheet_items()?;
        let ids: Vec<&String> = items.keys().collect();
        let mut out = vec![];
        for part in ids.chunks(100) {
            for s in self.list("/api/inventory/list", &json!({ "itemIds": part }))? {
                let Some(item) = items.get(&text(&s["itemId"])) else { continue };
                let d = &item["materialDetails"];
                let Some(scale) = mm(&text(&d["unit"])) else { continue };
                let (width, height) = (real(&d["materialLength"]) * scale, real(&d["materialWidth"]) * scale);
                // Ölçüsü yazılmamış kalem plaka olarak kullanılamaz.
                if width <= 0.0 || height <= 0.0 || real(&s["onHandQuantity"]) <= 0.0 {
                    continue;
                }
                let lot = text(&s["lotId"]);
                out.push(Sheet {
                    id: format!("{}|{}|{lot}", text(&s["itemId"]), text(&s["locationId"])),
                    code: if lot.is_empty() { text(&s["itemNumber"]) } else { format!("{}-{lot}", text(&s["itemNumber"])) },
                    material: Material {
                        code: text(&d["materialId"]),
                        name: text(&d["materialName"]),
                        material: text(&d["materialName"]),
                        grade: text(&d["grade"]),
                        thickness: rounded(real(&d["materialThickness"]) * scale),
                    },
                    heat: lot,
                    count: real(&s["onHandQuantity"]),
                    width: rounded(width),
                    height: rounded(height),
                    location: text(&s["locationId"]),
                    ..Default::default()
                });
            }
        }
        Ok(out)
    }

    /// Adımın iş emri; daha yoksa `None`.
    fn place(&self, op: Op) -> Result<Option<Place>> {
        let order = text(&self.ask("GET", &op.path(), &Value::Null)?["workOrderId"]);
        if order.is_empty() {
            return Ok(None);
        }
        let rows = self.list("/api/work-orders/operations/list", &json!({ "workOrderIds": [order] }))?;
        let mine = rows.iter().map(|r| &r["operation"]).find(|o| o["jobOperations"].as_array().is_some_and(|l| l.iter().any(|j| j["jobOperationId"] == op.id)));
        Ok(mine.map(|o| Place { step: text(&o["id"]), order }))
    }

    /// Bu plakadaki adımların iş emirleri; iş emri olmayan adımlar için bir tane açılır.
    fn places<'a>(&self, r: &'a Report, steps: &mut Steps) -> Result<BTreeMap<Op<'a>, Place>> {
        let ops: BTreeSet<Op> = r.parts.iter().filter_map(Op::of).collect();
        let mut out = BTreeMap::new();
        let mut free = vec![];
        for op in ops {
            match self.place(op)? {
                Some(p) => drop(out.insert(op, p)),
                None => free.push(op),
            }
        }
        if free.is_empty() {
            return Ok(out);
        }
        let list: Vec<Value> = free.iter().map(|o| json!({ "jobId": o.job, "jobOperationId": o.id })).collect();
        let body = json!({ "name": format!("SmartNestPro {}", r.program.number), "status": "approved", "operations": [{ "jobOperations": list }] });
        // Bir adım ancak bir iş emrinde olabilir: yanıtı kaybolan istek yukarıdaki sorguda görünür.
        steps.once("order", What::WorkOrder, &r.program.number, body, |b| Ok(self.ask("POST", "/api/work-orders", b)?["id"].take()))?;
        if !steps.dry {
            for op in free {
                let p = self.place(op)?.ok_or_else(|| Error::new(Fault::Missing, op.id))?;
                out.insert(op, p);
            }
        }
        Ok(out)
    }

    /// Bir iş emri adımının bütün yerleşimi. `sheets` o adıma ait plakalardır; Fulcrum öncekinin yerine koyar.
    fn nest(&self, sheets: &[&Report], own: &dyn Fn(&Cut) -> bool) -> Value {
        // Ölçüler malzeme kaleminin birimindedir; okunamazsa milimetre kalır.
        let mut parts: BTreeMap<String, Value> = BTreeMap::new();
        let mut plates = vec![];
        for (page, s) in sheets.iter().enumerate() {
            let mut placed: BTreeMap<String, u32> = BTreeMap::new();
            for c in s.parts.iter().filter(|c| own(c)) {
                let count = c.good + c.scrap;
                *placed.entry(c.code.clone()).or_default() += count;
                let p = parts.entry(c.code.clone()).or_insert_with(
                    || json!({ "partNumber": c.code, "quantity": 0, "surfaceArea": rounded(c.area), "itemId": c.part, "jobOperationQuantities": [] }),
                );
                p["quantity"] = (p["quantity"].as_u64().unwrap_or(0) + u64::from(count)).into();
                let Some(list) = p["jobOperationQuantities"].as_array_mut() else { continue };
                let id = c.line.split_once('/').map_or("", |x| x.1);
                match list.iter_mut().find(|j| j["jobOperationId"] == id) {
                    Some(j) => j["quantity"] = (j["quantity"].as_u64().unwrap_or(0) + u64::from(count)).into(),
                    None => list.push(json!({ "jobOperationId": id, "quantity": count })),
                }
            }
            let item = s.sheet.id.split('|').next().unwrap_or_default();
            plates.push(json!({
                "dimensionX": s.sheet.width, "dimensionY": s.sheet.height, "runtimeSeconds": s.program.estimated.unwrap_or(0.0).round(), "count": 1, "pageNumber": page + 1,
                "itemId": if item.is_empty() { Value::Null } else { item.into() }, "sheetName": s.program.number,
                "parts": placed.iter().map(|(n, q)| json!({ "partNumber": n, "quantity": q })).collect::<Vec<_>>(),
            }));
        }
        let machine = sheets.iter().map(|s| s.program.machine.as_str()).find(|m| !m.is_empty());
        // Fulcrum'un program listesinde SmartNestPro yok.
        json!({ "nestingSoftware": "unknown", "machineName": machine, "parts": parts.into_values().collect::<Vec<_>>(), "plates": plates, "unplacedParts": [] })
    }

    /// Yayımlanan bütün plakalar iş emrine yazılır; `r` geri alınansa onsuz.
    fn plan(&self, r: &Report, steps: &mut Steps, out: &mut Sent) -> Result<()> {
        let places = self.places(r, steps)?;
        if steps.dry && places.is_empty() {
            let all: Vec<&Report> = if r.nest.is_empty() { vec![r] } else { r.nest.iter().collect() };
            steps.once("nest", What::Nest, &r.program.number, self.nest(&all, &|c| !c.line.is_empty()), |_| Ok(Value::Null))?;
            return Ok(());
        }
        let targets: BTreeSet<&Place> = places.values().collect();
        // Plakayı en çok yer tutan iş emri üstlenir; ötekiler elle tamamlanır.
        let main = |s: &Report| -> Option<Place> {
            let mut share: BTreeMap<&Place, f64> = BTreeMap::new();
            for c in &s.parts {
                if let Some(p) = Op::of(c).and_then(|o| places.get(&o)) {
                    *share.entry(p).or_default() += c.share;
                }
            }
            share.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0.clone())
        };
        for p in &targets {
            let sheets: Vec<&Report> = r.nest.iter().filter(|s| main(s).as_ref() == Some(p)).collect();
            if sheets.is_empty() && main(r).as_ref() != Some(p) {
                out.by_hand(r.program.number.clone(), Why::Split);
                continue;
            }
            let own = |c: &Cut| Op::of(c).and_then(|o| places.get(&o)) == Some(p);
            let body = self.nest(&sheets, &own);
            // Yerleşimin tamamı her seferinde yeniden yazılır; yinelenmesi bir şey değiştirmez.
            let sent =
                steps.once(&format!("nest:{}", p.step), What::Nest, &p.order, body, |b| self.ask("PUT", &p.path("nesting-setup"), b).map(|_| json!(p.order)));
            match sent {
                // Kesimi başlamış yerleşim değiştirilemez.
                Err(e) if e.fault == Fault::Refused => out.by_hand(p.order.clone(), Why::Nest),
                Err(e) => return Err(e),
                Ok(_) => out.names.push(p.order.clone()),
            }
        }
        Ok(())
    }

    fn cut(&self, r: &Report, steps: &mut Steps, out: &mut Sent) -> Result<()> {
        let mut places: BTreeMap<Op, Option<Place>> = BTreeMap::new();
        for c in &r.parts {
            let Some(op) = Op::of(c) else { continue };
            if let std::collections::btree_map::Entry::Vacant(e) = places.entry(op) {
                e.insert(self.place(op)?);
            }
        }
        let mut good: BTreeMap<Op, u32> = BTreeMap::new();
        r.parts.iter().filter_map(|c| Some((Op::of(c)?, c.good))).for_each(|(o, n)| *good.entry(o).or_default() += n);
        for (op, n) in good.iter().filter(|x| *x.1 > 0) {
            let made = || Ok(real(&self.ask("GET", &op.path(), &Value::Null)?["quantityCompleted"]));
            let add = f64::from(*n);
            let check = |old: &Value| {
                Ok(match made()? - real(old) {
                    d if d.abs() < 1e-6 => Seen::Same,
                    d if (d - add).abs() < 1e-6 => Seen::Done(json!(add)),
                    _ => Seen::Other,
                })
            };
            let target = r.parts.iter().find(|c| Op::of(c) == Some(*op)).map_or(op.job, |c| c.number.as_str()).to_owned();
            steps.risky(
                (&format!("qty:{}/{}/{}", op.job, op.item, op.id), What::Quantity, &target),
                json!({ "additionalQuantity": add }),
                || made().map(Value::from),
                check,
                |b| self.ask("POST", &format!("{}/add-quantity-completed", op.path()), b).map(|_| json!(add)),
            )?;
            out.names.push(target);
        }
        // Plakayı en çok yer tutan iş emri öder.
        let mut share: BTreeMap<&Place, f64> = BTreeMap::new();
        for c in &r.parts {
            if let Some(Some(p)) = Op::of(c).and_then(|o| places.get(&o)) {
                *share.entry(p).or_default() += c.share;
            }
        }
        let Some(p) = share.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0.clone()) else { return Ok(()) };
        self.material(r, &p, steps)?;
        if let Some(f) = r.report.as_ref().filter(|f| !f.bytes.is_empty()) {
            steps.once("file", What::Attach, &p.order, json!({ "file": f.name }), |_| {
                // Yanıtı kaybolan önceki deneme raporu eklemiş olabilir.
                let owner = json!({ "owner": { "type": "workOrderOperation", "id": p.step } });
                if let Some(old) = self.list("/api/attachments/list", &owner)?.iter().find(|a| a["description"] == f.name.as_str()) {
                    return Ok(old["id"].clone());
                }
                let fields = [
                    ("Detail.Owner.Type", "workOrderOperation"),
                    ("Detail.Owner.Id", p.step.as_str()),
                    ("Detail.Description", f.name.as_str()),
                    ("Detail.IsNoteAttachment", "false"),
                ];
                let a = self.web.upload("/api/attachments", &fields, ("File", &f.name, "application/pdf", &f.bytes))?;
                if a.ok() { Ok(a.value()?["id"].take()) } else { Err(a.fault(said)) }
            })?;
        }
        if self.setup.submit && !steps.dry {
            let mut full = true;
            for (op, at) in &places {
                if at.as_ref() == Some(&p) {
                    let o = self.ask("GET", &op.path(), &Value::Null)?;
                    full &= real(&o["quantityCompleted"]) + 1e-6 >= real(&o["quantityToMake"]);
                }
            }
            let rows = self.list("/api/work-orders/operations/list", &json!({ "workOrderIds": [p.order] }))?;
            let row = rows.iter().map(|x| &x["operation"]).find(|o| o["id"] == p.step.as_str());
            // Bu plakada olmayan kesim adımı da varsa iş emri daha bitmemiştir.
            full &= row.is_some_and(|o| {
                o["status"] != "complete"
                    && o["jobOperations"].as_array().is_some_and(|l| l.len() == places.values().filter(|x| x.as_ref() == Some(&p)).count())
            });
            if full {
                steps.once("complete", What::Complete, &p.order, json!({}), |b| self.ask("POST", &p.path("complete"), b).map(|_| json!(true)))?;
            }
        }
        Ok(())
    }

    /// Kullanılan plaka ve saklanan artıklar. Fulcrum sacı tam sayı olarak düşer.
    fn material(&self, r: &Report, p: &Place, steps: &mut Steps) -> Result<()> {
        let mut at = r.sheet.id.splitn(3, '|');
        let (item, location, lot) = (at.next().unwrap_or_default(), at.next().unwrap_or_default(), at.next().unwrap_or_default());
        if item.is_empty() {
            return Ok(());
        }
        let some = |s: &str| if s.is_empty() { Value::Null } else { s.into() };
        let stock = || {
            let list = self.list("/api/inventory/list", &json!({ "itemIds": [item] }))?;
            let mine = |s: &&Value| text(&s["locationId"]) == location && text(&s["lotId"]) == lot;
            Ok(list.iter().filter(mine).map(|s| real(&s["onHandQuantity"])).sum::<f64>())
        };
        let check = |old: &Value| {
            Ok(match real(old) - stock()? {
                d if d.abs() < 1e-6 => Seen::Same,
                d if (d - 1.0).abs() < 1e-6 => Seen::Done(json!(1)),
                _ => Seen::Other,
            })
        };
        let body = json!({ "itemId": item, "quantity": 1, "locationId": some(location), "useDefaultLocation": location.is_empty(), "lotId": some(lot) });
        steps.risky(("pick", What::Pick, &p.order), body, || stock().map(Value::from), check, |b| self.ask("POST", &p.path("pick"), b).map(|_| json!(1)))?;
        if r.remnants.is_empty() {
            return Ok(());
        }
        let items = self.list("/api/items/list/v2", &json!({ "itemIds": [item] }))?;
        let d = items.first().map(|i| &i["materialDetails"]).ok_or_else(|| Error::new(Fault::Missing, item))?;
        let scale = mm(&text(&d["unit"])).ok_or_else(|| Error::new(Fault::Refused, text(&d["unit"])))?;
        let (length, width) = (real(&d["materialLength"]), real(&d["materialWidth"]));
        let list: Vec<Value> = r
            .remnants
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let (a, b) = ((x.width / scale).min(length), (x.height / scale).min(width));
                json!({ "id": guid(&format!("{}:{i}", r.id)), "quantity": 1, "length": rounded(a), "width": rounded(b), "lotNumber": some(lot), "locationId": some(location) })
            })
            .collect();
        steps.once("remnants", What::Remnants, &p.order, json!({ "itemId": item, "remnants": list, "removeIds": [] }), |b| {
            self.ask("PUT", &p.path("remnants"), b).map(|_| json!(true))
        })?;
        Ok(())
    }
}

impl Site for Fulcrum {
    fn hello(&mut self) -> Result<Hello> {
        let jobs: BTreeSet<String> = self.waiting()?.into_iter().map(|w| w.0).collect();
        Ok(Hello { orders: jobs.len(), sheets: if self.setup.stock { Some(self.sheets()?.len()) } else { None }, ..Default::default() })
    }

    fn fetch(&mut self, known: &Known) -> Result<Intake> {
        let mut out = Intake::default();
        let mut ops = self.waiting()?;
        let listed: BTreeSet<String> = ops.iter().map(|o| o.0.clone()).collect();
        // Yerleştirilen iş listeden düşer; açık olduğu sürece adedi ve termini yine izlenir.
        for order in known.orders.keys() {
            let job = if listed.contains(order) { None } else { Some(self.ask("GET", &format!("/api/jobs/{}", encode(order)), &Value::Null)) };
            let state = match &job {
                None => State::Open,
                Some(Err(e)) if e.fault == Fault::Missing => State::Cancelled,
                Some(Err(e)) => return Err(e.clone()),
                Some(Ok(j)) if j["deleted"] == true || j["status"] == "cancelled" => State::Cancelled,
                Some(Ok(j)) if j["status"] == "complete" => State::Closed,
                Some(Ok(_)) => State::Open,
            };
            if state == State::Open {
                let lines = known.lines.get(order).into_iter().flatten().filter_map(|l| l.split_once('/'));
                ops.extend(lines.map(|(item, op)| (order.clone(), op.to_owned(), item.to_owned())));
            } else {
                out.message.orders.push(Order { id: order.clone(), state, ..Default::default() });
            }
        }
        let ops: Vec<Value> = ops
            .into_iter()
            .map(|(job, op, item)| json!({ "jobId": job, "jobOperationId": op, "itemToMakeId": if item.is_empty() { Value::Null } else { item.into() } }))
            .collect();
        let mut orders: BTreeMap<String, Order> = BTreeMap::new();
        let mut parts: BTreeMap<String, Part> = BTreeMap::new();
        for some in ops.chunks(PAGE) {
            let v = self.ask("POST", "/api/nesting/work-package-manifest", &json!({ "jobOperations": some }))?;
            for p in v["parts"].as_array().ok_or_else(|| Error::new(Fault::Damaged, "work-package-manifest"))? {
                let (job, item) = (text(&p["job"]["id"]), text(&p["item"]["id"]));
                let code = Some(text(&p["itemNumber"])).filter(|c| !c.is_empty()).unwrap_or_else(|| text(&p["item"]["name"]));
                // İşe ekli çizim yalnız o işindir; parça ayrı sayılır.
                let drawing = p["drawings"].as_array().into_iter().flatten().filter(|d| drawn(&text(&d["fileName"])));
                let drawing = drawing.min_by_key(|d| (d["ownerType"] != "job", d["isOperationSpecific"] != true, rank(&text(&d["fileName"]))));
                let part = if drawing.is_some_and(|d| d["ownerType"] == "job") { format!("{item}@{job}") } else { item };
                let order = orders.entry(job.clone()).or_insert_with(|| Order {
                    id: job.clone(),
                    number: text(&p["job"]["name"]),
                    customer: Customer { id: String::new(), name: text(&p["customerName"]) },
                    due: local_day(&p["productionDueDateUtc"], self.setup.zone),
                    ..Default::default()
                });
                order.lines.push(Line {
                    id: format!("{}/{}", text(&p["itemToMakeId"]), text(&p["jobOperationId"])),
                    part: part.clone(),
                    quantity: Some(real(&p["quantityToMake"])).filter(|q| whole(*q)).unwrap_or(0.0),
                    note: if p["isRework"] == true { "Rework".into() } else { String::new() },
                    ..Default::default()
                });
                if parts.contains_key(&part) {
                    continue;
                }
                let m = &p["material"];
                let mut own = drawing.map(|d| Drawing { name: text(&d["fileName"]), stamp: text(&d["attachmentId"]), ..Default::default() });
                if let Some(d) = own.as_mut().filter(|d| known.drawings.get(&part) != Some(&d.stamp)) {
                    let a = self.web.ask("GET", &format!("/api/attachments/{}/download", encode(&d.stamp)), "", &[])?;
                    if a.ok() {
                        d.bytes = Some(a.body);
                    } else {
                        out.lost.push((code.clone(), format!("{}: {}", d.name, a.fault(said).detail)));
                    }
                }
                parts.insert(
                    part.clone(),
                    Part {
                        id: part,
                        code,
                        name: text(&p["item"]["name"]),
                        revision: text(&p["itemRevision"]),
                        material: Material {
                            code: text(&m["materialShapeId"]),
                            name: text(&m["name"]),
                            material: Some(text(&m["materialName"])).filter(|s| !s.is_empty()).unwrap_or_else(|| text(&m["name"])),
                            grade: text(&m["grade"]),
                            thickness: mm(&text(&m["dimensionUnits"])).map_or(0.0, |s| rounded(real(&m["thickness"]) * s)),
                        },
                        drawing: own,
                        ..Default::default()
                    },
                );
            }
        }
        for mut o in orders.into_values() {
            // Fulcrum listede değişiklik damgası vermez; damga içerikten çıkar.
            o.stamp = guid(&serde_json::to_string(&o).unwrap_or_default());
            out.message.orders.push(o);
        }
        out.message.parts = parts.into_values().collect();
        if self.setup.stock {
            out.message.stock = self.sheets()?;
            out.message.stock_complete = true;
        }
        Ok(out)
    }

    fn send(&mut self, r: &Report, steps: &mut Steps) -> Result<Sent> {
        let mut out = Sent::default();
        match r.kind {
            Event::Released | Event::Cancelled => self.plan(r, steps, &mut out)?,
            Event::Cut => self.cut(r, steps, &mut out)?,
            // Arayüzde üretilen adedi ve çekilen malzemeyi eksilten bir istek yok.
            Event::Undone => {
                let names: BTreeSet<&str> = r.parts.iter().filter(|c| !c.order.is_empty()).map(|c| c.number.as_str()).collect();
                names.into_iter().for_each(|n| out.by_hand(n, Why::Undo));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_and_ids() {
        assert_eq!((mm("Inch"), mm("Millimeter"), mm("meters"), mm("Foot"), mm("?")), (Some(25.4), Some(1.0), Some(1000.0), Some(304.8), None));
        let g = guid("a:0");
        assert_eq!((g.len(), g == guid("a:0"), g == guid("a:1")), (36, true, false));
        assert_eq!(said(&json!({ "title": "Bad", "errors": { "x": ["Quantity"] } })).unwrap(), "Quantity");
    }
}
