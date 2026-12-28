//! Sahte Fulcrum. Gelen her istek ve giden her yanıt, Fulcrum'un yayımladığı tanımın kullandığımız
//! bölümüyle (`fulcrum.json`) denetlenir; tanımda olmayan alan, eksik alan veya yanlış tür testi düşürür.
use std::{collections::BTreeMap, sync::Mutex};

use serde_json::{Value, json};

use super::{Erp, Rep, Req, lock, num};

pub const SECRET: &str = "gizli";

#[derive(Clone, Default)]
pub struct Job {
    pub number: u32,
    pub item: &'static str,
    pub quantity: f64,
    pub done: f64,
    pub status: &'static str,
    pub due: &'static str,
    /// Bağlı olduğu iş emri.
    pub order: Option<String>,
}

#[derive(Clone, Default)]
pub struct Book {
    pub jobs: BTreeMap<String, Job>,
    pub orders: BTreeMap<String, Value>,
    pub stock: f64,
    pub remnants: BTreeMap<String, Value>,
    pub files: Vec<Value>,
}

pub struct Fulcrum {
    api: Value,
    pub book: Mutex<Book>,
    pub drawings: Mutex<BTreeMap<String, Vec<u8>>>,
}

pub const SHEET: &str = "aaaaaaaaaaaaaaaaaaaaaa01";
const PLACE: &str = "bbbbbbbbbbbbbbbbbbbbbb01";
const LOT: &str = "cccccccccccccccccccccc01";
const OPERATION: &str = "eeeeeeeeeeeeeeeeeeeeee01";
const SHAPE: &str = "dddddddddddddddddddddd01";

/// İşin kesim adımı ve kalemi.
pub fn op(job: &str) -> (String, String) {
    (format!("op-{job:0>33}"), format!("make-{job:0>31}"))
}

pub fn job(n: u32) -> String {
    format!("{n:024}")
}

impl Fulcrum {
    pub fn sample() -> Self {
        let api = serde_json::from_str(include_str!("fulcrum.json")).unwrap();
        Self { api, book: Mutex::new(Book { stock: 9.0, ..Default::default() }), drawings: Mutex::default() }
    }

    /// Yerleşim bekleyen iş; kalemin çizimi `çizim-<kalem>`dir.
    pub fn order(&self, n: u32, item: &'static str, quantity: f64) {
        let j = Job { number: n, item, quantity, status: "scheduled", due: "2027-01-19T21:00:00Z", ..Default::default() };
        lock(&self.book).jobs.insert(job(n), j);
    }

    pub fn state(&self) -> Value {
        let b = lock(&self.book);
        let jobs: Vec<_> = b.jobs.iter().map(|(k, j)| json!([k, j.done, j.status, j.order])).collect();
        json!({ "jobs": jobs, "orders": b.orders, "stock": b.stock, "remnants": b.remnants, "files": b.files })
    }

    /// Değer şemaya uyuyor mu? Uymuyorsa nerede.
    fn fits(&self, v: &Value, s: &Value, at: &str) -> Result<(), String> {
        if let Some(name) = s["$ref"].as_str() {
            return self.fits(v, &self.api["schemas"][name], at);
        }
        let no = |why: &str| Err(format!("{at}: {why}: {v} {}", s.to_string().chars().take(200).collect::<String>()));
        if v.is_null() {
            return if s["nullable"] == true { Ok(()) } else { no("boş olamaz") };
        }
        if let Some(list) = s["enum"].as_array() {
            return if list.contains(v) { Ok(()) } else { no("listede yok") };
        }
        if num(v) < s["minimum"].as_f64().unwrap_or(f64::MIN) || num(v) > s["maximum"].as_f64().unwrap_or(f64::MAX) {
            return no("sınır dışı");
        }
        let size = v.as_str().map(|s| s.chars().count()).or(v.as_array().map(Vec::len));
        let limit = |k: &str| s[k].as_u64().map(|n| n as usize);
        let (low, high) = (limit("minLength").or(limit("minItems")), limit("maxLength").or(limit("maxItems")));
        if size.is_some_and(|n| low.is_some_and(|l| n < l) || high.is_some_and(|h| n > h)) {
            return no("uzunluk");
        }
        match s["type"].as_str() {
            Some("object") => {
                let Some(own) = v.as_object() else { return no("nesne değil") };
                for r in s["required"].as_array().into_iter().flatten() {
                    if !own.contains_key(r.as_str().unwrap()) {
                        return no(&format!("eksik {r}"));
                    }
                }
                for (k, x) in own {
                    match &s["properties"][k] {
                        Value::Null if s["additionalProperties"] == false => return no(&format!("bilinmeyen {k}")),
                        Value::Null => {}
                        p => self.fits(x, p, &format!("{at}.{k}"))?,
                    }
                }
                Ok(())
            }
            Some("array") => match v.as_array() {
                Some(l) => l.iter().enumerate().try_for_each(|(i, x)| self.fits(x, &s["items"], &format!("{at}[{i}]"))),
                None => no("liste değil"),
            },
            Some("integer") if !v.is_i64() && !v.is_u64() => no("tam sayı değil"),
            Some("number") if !v.is_number() => no("sayı değil"),
            Some("boolean") if !v.is_boolean() => no("evet/hayır değil"),
            Some("string") => match (v.as_str(), s["format"].as_str()) {
                (None, _) => no("metin değil"),
                (Some(t), Some("uuid")) if t.len() != 36 => no("uuid değil"),
                (Some(t), Some("date-time")) if t.as_bytes().get(10) != Some(&b'T') => no("zaman değil"),
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// İstenen yol tanımda hangisi? Yoldaki değişken parçalarla birlikte.
    fn route<'a>(&self, method: &str, path: &'a str) -> Option<(String, Vec<&'a str>)> {
        let own: Vec<&str> = path.split('/').collect();
        self.api["paths"].as_object().unwrap().keys().find_map(|k| {
            let (m, p) = k.split_once(' ').unwrap();
            let p: Vec<&str> = p.split('/').collect();
            let same = m == method && p.len() == own.len() && p.iter().zip(&own).all(|(a, b)| a.starts_with('{') || a == b);
            same.then(|| (k.clone(), p.iter().zip(&own).filter(|x| x.0.starts_with('{')).map(|x| *x.1).collect()))
        })
    }

    fn page(list: Vec<Value>) -> Value {
        json!({ "totalCount": list.len(), "data": list, "page": 1, "pageSize": 500, "totalPages": 1, "hasPreviousPage": false, "hasNextPage": false })
    }

    fn operation(id: &str, j: &Job) -> Value {
        let status = if j.done >= j.quantity { "complete" } else { "ready" };
        json!({ "id": op(id).0, "status": status, "order": 1, "systemOperationId": OPERATION, "isOutsideProcessing": false, "name": "Lazer",
            "workOrderId": j.order, "quantityToMake": j.quantity, "quantityCompleted": j.done, "quantityMade": j.done })
    }

    fn work(o: &Value) -> Value {
        json!({ "workOrderId": o["id"], "operation": { "id": o["step"], "order": 1, "status": o["status"], "isNested": !o["nest"].is_null(), "jobOperations": o["jobs"] } })
    }

    fn handle(&self, route: &str, args: &[&str], r: &Req) -> Result<Value, Rep> {
        let body = r.json();
        let mut b = lock(&self.book);
        let missing = || Rep::json(404, &json!({ "title": "Not Found", "status": 404, "detail": "Kayıt yok" }));
        let refused = |why: &str| Rep::json(400, &json!({ "title": "Bad Request", "status": 400, "errors": { "": [why] } }));
        let has = |v: &Value, id: &str| v.as_array().is_none_or(|l| l.iter().any(|x| x == id));
        Ok(match route {
            "POST /api/nesting/nestable-jobs/list" => {
                assert_eq!(body["needNesting"], true);
                let ops: Vec<Value> = b
                    .jobs
                    .iter()
                    .filter(|(_, j)| j.status == "scheduled" && j.order.as_ref().is_none_or(|o| b.orders[o]["nest"].is_null()))
                    .map(|(id, j)| json!({ "jobOperationId": op(id).0, "job": { "id": id, "name": format!("Job {}", j.number) }, "itemToMakeId": op(id).1, "quantityToMake": j.quantity, "isRework": false, "hasMultipleMaterials": false }))
                    .collect();
                let one = json!({ "material": { "id": SHAPE, "name": "S235 3 mm" }, "operation": { "id": OPERATION, "name": "Lazer" }, "jobOperations": ops, "workOrderOperations": [] });
                Self::page(vec![one])
            }
            "POST /api/nesting/work-package-manifest" => {
                let mut parts = vec![];
                for o in body["jobOperations"].as_array().unwrap() {
                    let id = o["jobId"].as_str().unwrap();
                    let j = b.jobs.get(id).ok_or_else(missing)?;
                    parts.push(json!({ "jobOperationId": o["jobOperationId"], "job": { "id": id, "name": format!("Job {}", j.number) }, "customerName": "Demir A.Ş.", "productionDueDateUtc": j.due,
                        "item": { "id": format!("{:0>24}", j.item.to_lowercase()), "name": j.item }, "itemNumber": j.item, "itemRevision": "A", "itemToMakeId": op(id).1, "quantityToMake": j.quantity,
                        "operation": { "id": OPERATION, "name": "Lazer" }, "isRework": false, "hasMultipleMaterials": false,
                        "material": { "materialShapeId": SHAPE, "name": "S235 3 mm", "form": "sheet", "materialName": "S235", "grade": "JR", "thickness": 3.0, "dimensionUnits": "millimeter" },
                        "drawings": [{ "attachmentId": format!("cizim-{}", j.item), "fileName": format!("{}.svg", j.item), "ownerType": "item", "isOperationSpecific": false }] }));
                }
                json!({ "parts": parts, "skipped": [] })
            }
            "POST /api/materials/list" => {
                json!([{ "id": SHAPE, "name": "S235 3 mm", "form": "sheet", "materialReferenceId": "m1", "materialReferenceName": "S235", "grade": "JR", "vendors": [] }])
            }
            "POST /api/items/list/v2" => {
                let mine = has(&body["itemIds"], SHEET) && has(&body["materialIds"], SHAPE);
                let details = json!({ "materialWidth": 150.0, "materialLength": 260.0, "materialThickness": 3.0, "form": "sheet", "unit": "millimeter", "materialId": SHAPE, "materialName": "S235" });
                let mut item = json!({ "id": SHEET, "number": "SAC-3", "materialDetails": details });
                // Tanımın istediği öbür alanlar bizi ilgilendirmiyor; boş hâlleriyle doldurulur.
                let schema = &self.api["schemas"]["ItemListDto"];
                for k in schema["required"].as_array().unwrap().iter().map(|k| k.as_str().unwrap()) {
                    if item[k].is_null() {
                        item[k] = self.blank(&schema["properties"][k]);
                    }
                }
                if mine { json!([item]) } else { json!([]) }
            }
            "POST /api/inventory/list" if !has(&body["itemIds"], SHEET) => json!([]),
            "POST /api/inventory/list" => {
                json!([{ "id": "ffffffffffffffffffffff01", "lotId": LOT, "locationId": PLACE, "quantity": b.stock, "onHandQuantity": b.stock, "itemId": SHEET, "itemNumber": "SAC-3" }])
            }
            "GET /api/jobs/{jobId}" => {
                let j = b.jobs.get(args[0]).ok_or_else(missing)?;
                json!({ "id": args[0], "number": j.number, "name": format!("Job {}", j.number), "parentItemId": SHEET, "quantityToMake": j.quantity, "modifiedUtc": "2026-12-29T08:00:00Z", "workOrderIds": [], "workOrders": [],
                    "status": j.status, "priority": "moderate", "deleted": false })
            }
            "GET /api/jobs/{jobId}/items-to-make/{itemToMakeId}/operations/{operationId}" => Self::operation(args[0], b.jobs.get(args[0]).ok_or_else(missing)?),
            "POST /api/jobs/{jobId}/items-to-make/{itemToMakeId}/operations/{operationId}/add-quantity-completed" => {
                let j = b.jobs.get_mut(args[0]).ok_or_else(missing)?;
                let (old, add) = (j.done, num(&body["additionalQuantity"]));
                if add <= 0.0 {
                    return Err(refused("Additional quantity must be greater than zero."));
                }
                j.done += add;
                json!({ "jobId": args[0], "itemToMakeId": args[1], "operationId": args[2], "previousQuantityCompleted": old, "additionalQuantityAdded": add, "newTotalQuantityCompleted": old + add,
                    "quantityRequired": j.quantity, "operationStatus": "running" })
            }
            "POST /api/work-orders" => {
                let id = format!("{:024}", 7000 + b.orders.len());
                let mut jobs = vec![];
                for o in body["operations"][0]["jobOperations"].as_array().unwrap() {
                    let own = o["jobId"].as_str().unwrap();
                    let j = b.jobs.get_mut(own).ok_or_else(missing)?;
                    if j.order.is_some() {
                        return Err(refused("Job operation is already on a work order."));
                    }
                    j.order = Some(id.clone());
                    jobs.push(json!({ "jobId": own, "jobNumber": j.number, "itemToMakeId": op(own).1, "jobOperationId": o["jobOperationId"] }));
                }
                let v = json!({ "id": id, "name": body["name"], "step": format!("0000000000000000step{:04}", b.orders.len()), "status": "ready", "jobs": jobs, "nest": null });
                b.orders.insert(id.clone(), v);
                json!({ "id": id })
            }
            "POST /api/attachments/list" => b.files.iter().filter(|f| f["owner"] == body["owner"]).cloned().collect(),
            "POST /api/work-orders/operations/list" => {
                Self::page(b.orders.values().filter(|o| has(&body["workOrderIds"], o["id"].as_str().unwrap())).map(Self::work).collect())
            }
            _ => {
                if route == "POST /api/attachments" {
                    let (fields, (field, name, bytes)) = r.form();
                    assert_eq!(field, "File");
                    let mut form: serde_json::Map<String, Value> = fields.into_iter().map(|(k, v)| (k, v.into())).collect();
                    form.insert("File".into(), "…".into());
                    form["Detail.IsNoteAttachment"] = json!(form["Detail.IsNoteAttachment"] == "true");
                    let of = form["Detail.Owner.Id"].clone();
                    let form = Value::Object(form);
                    self.fits(&form, &self.api["paths"][route]["body"], "form").unwrap();
                    let id = format!("{:024}", 9000 + b.files.len());
                    b.files.push(json!({ "id": id, "owner": { "type": form["Detail.Owner.Type"], "id": of }, "name": name, "description": form["Detail.Description"], "size": bytes.len(), "fileId": id }));
                    return Ok(json!({ "id": id }));
                }
                let end = route.rsplit('/').next().unwrap();
                let o = b.orders.get_mut(args[0]).filter(|o| o["step"] == args[1]).ok_or_else(missing)?;
                match end {
                    "nesting-setup" => {
                        o["nest"] = body;
                        json!({ "nestingSetup": { "workOrderId": args[0], "workOrderOperationId": args[1], "isNested": true, "machineTimeSeconds": 0.0, "parts": [], "plates": [], "unplacedParts": [] }, "validationIssues": [] })
                    }
                    "pick" => {
                        assert_eq!((&body["itemId"], &body["locationId"], &body["lotId"]), (&json!(SHEET), &json!(PLACE), &json!(LOT)));
                        b.stock -= num(&body["quantity"]);
                        Value::Null
                    }
                    "remnants" => {
                        for x in body["remnants"].as_array().unwrap() {
                            b.remnants.insert(x["id"].as_str().unwrap().into(), x.clone());
                        }
                        json!({ "itemId": SHEET, "remnants": [] })
                    }
                    "complete" => {
                        o["status"] = "complete".into();
                        json!({ "workOrderId": args[0], "workOrderOperationId": args[1], "workOrderOperationStatus": "complete", "workOrderStatus": "complete", "jobOperations": [] })
                    }
                    _ => panic!("beklenmeyen: {route}"),
                }
            }
        })
    }

    /// Şemanın kabul ettiği en boş değer.
    fn blank(&self, s: &Value) -> Value {
        let s = s["$ref"].as_str().map_or(s, |n| &self.api["schemas"][n]);
        if let Some(l) = s["enum"].as_array() {
            return l[0].clone();
        }
        match s["type"].as_str() {
            _ if s["nullable"] == true => Value::Null,
            Some("array") => json!([]),
            Some("integer") => json!(0),
            Some("number") => json!(0.0),
            Some("boolean") => json!(false),
            Some("string") if s["format"] == "date-time" => json!("2026-12-29T08:00:00Z"),
            Some("string") => json!("x".repeat(s["minLength"].as_u64().unwrap_or(1) as usize)),
            _ => s["required"].as_array().into_iter().flatten().map(|k| k.as_str().unwrap()).map(|k| (k.to_owned(), self.blank(&s["properties"][k]))).collect(),
        }
    }
}

impl Erp for Fulcrum {
    fn answer(&self, r: &Req) -> Rep {
        if r.header("authorization") != format!("Bearer {SECRET}") {
            return Rep::json(401, &json!({ "title": "Unauthorized", "status": 401 }));
        }
        let (route, args) = self.route(&r.method, &r.path).unwrap_or_else(|| panic!("tanımda olmayan yol: {} {}", r.method, r.path));
        let own = &self.api["paths"][&route];
        for (k, _) in &r.query {
            assert!(own["query"].as_array().unwrap().iter().any(|q| q.as_str().unwrap().eq_ignore_ascii_case(k)), "bilinmeyen parametre {k}");
        }
        if route.ends_with("/download") {
            let file = lock(&self.drawings).get(args[0]).cloned();
            return file.map_or_else(|| Rep::json(404, &json!({ "title": "Not Found" })), |b| Rep(200, "application/octet-stream", b));
        }
        if own["body"].is_object() && !route.ends_with("attachments") && !(r.body.is_empty() && own["required"] == false) {
            self.fits(&r.json(), &own["body"], "istek").unwrap_or_else(|e| panic!("{e}"));
        }
        match self.handle(&route, &args, r) {
            Ok(v) => {
                if own["answer"].is_object() {
                    self.fits(&v, &own["answer"], "yanıt").unwrap_or_else(|e| panic!("{e}"));
                }
                if v.is_null() { Rep(200, "application/json", vec![]) } else { Rep::ok(&v) }
            }
            Err(e) => e,
        }
    }
}
