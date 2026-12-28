//! ERP'den gelen: sipariş, parça, çizim ve plaka stoğu.
//!
//! ERP'nin alanları her okumada ERP'ninkiyle aynı olur; kullanıcının yerleştirdiği iş sessizce
//! değişmez, değişiklik uyarı olarak görünür.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_geom::parts::Shape;
use snp_link::erp::{
    self, Bin, Folders, Kind, Known, Message, Unit,
    doc::{Material, Order as Theirs, Part, Sheet, State},
};

use super::{Erp, Map, Trouble, bad, get, give, lang, link, linked, links, log, maps, put_map, secret, tell, theirs, unlink};
use crate::{
    App, files,
    floor::{self, clock},
    kept, lock,
    messages::{Code, fail},
    plan::density,
    project::{File, key},
    settings::{Db, Settings},
    shop::{self, Item, Line, Order, Stock},
};

/// ERP'nin parça için son söylediği.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Told {
    code: String,
    name: String,
    revision: String,
    next: String,
    material: Material,
    /// Çizimin ERP'deki damgası ve içeriğinin özeti.
    stamp: String,
    sha: String,
}

/// Satırın son hâli. `done`: ilk geldiğinde başka yerde üretilmiş adet; hep düşülür.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Row {
    part: String,
    quantity: f64,
    done: f64,
    note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Head {
    number: String,
    customer: String,
    due: String,
    note: String,
    state: State,
    stamp: String,
}

/// Okunan çizim: kütüphaneye girmeye hazır.
struct Drawn {
    file: File,
    key: String,
    shape: Shape,
    data: Vec<u8>,
}

/// Bir iletinin sonucu; günlükte ve yerel API'nin yanıtında görünür.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Got {
    pub repeated: bool,
    /// Yeni ve değişen sipariş, parça ve plaka kaydı.
    pub orders: usize,
    pub changed: usize,
    pub parts: usize,
    pub stock: usize,
    /// Okunamayan çizimler: parça ve neden.
    pub lost: Vec<(String, String)>,
    #[serde(skip)]
    pub touched: Vec<i64>,
}

/// Satır kimliği yalnız kendi siparişinde tektir.
fn row(order: &str, line: &str) -> String {
    format!("{order}\n{line}")
}

pub fn split(theirs: &str) -> (&str, &str) {
    theirs.split_once('\n').unwrap_or((theirs, ""))
}

fn exists(db: &Connection, table: &str, id: i64) -> Result<bool> {
    Ok(id != 0 && db.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)"), [id], |r| r.get(0))?)
}

/// Bağlantıya bakar: klasörde bekleyen iletiler veya API'deki değişiklikler.
pub fn look(app: &App, id: i64) -> Result<()> {
    let t = clock();
    let (site, language, zone) = {
        let db = lock(&app.0.db);
        (get(db.sql(), id)?, db.get::<Settings>("settings").language, floor::offset(db.sql())?)
    };
    if !site.on || lock(&app.0.erp.looks).get(&id).is_some_and(|l| l.next > t) {
        return Ok(());
    }
    let wait = match site.setup.kind {
        // Yerel API'ye ERP kendisi gelir.
        Kind::Rest => {
            lock(&app.0.erp.looks).entry(id).or_default().next = i64::MAX;
            return Ok(());
        }
        Kind::Folder => super::PEEK,
        _ => i64::from(site.every) * 60,
    };
    // Sıradaki okuma baştan yazılır: okuma sürerken gelen "şimdi oku" (0) sonunda ezilmez.
    lock(&app.0.erp.looks).entry(id).or_default().next = t + wait;
    let done = match site.setup.kind {
        Kind::Folder => folder(app, &site, &language),
        _ => fetch(app, &site, zone),
    };
    let fault = done.err().map(|e| match e.downcast_ref::<snp_link::Error>() {
        Some(x) => Trouble::Link(x.fault, x.detail.clone()),
        None => Trouble::Other(crate::told(&e, &language)["message"].as_str().unwrap_or_default().to_owned()),
    });
    let db = lock(&app.0.db);
    let mut looks = lock(&app.0.erp.looks);
    let l = looks.entry(id).or_default();
    if let Some(f) = fault.as_ref().filter(|f| l.fault.as_ref() != Some(f)) {
        log(db.sql(), id, true, "fault", &json!({ "text": f.text(&site.name, &language) }))?;
    }
    if fault.is_none() {
        l.at = Some(shop::now(db.sql())?);
    }
    l.fault = fault;
    if l.next != 0 {
        l.next = clock() + wait;
    }
    Ok(())
}

fn fetch(app: &App, site: &Erp, zone: i64) -> Result<()> {
    let known = known(lock(&app.0.db).sql(), site.id)?;
    let mut setup = site.setup.clone();
    setup.zone = zone;
    let key = secret(&setup)?;
    let mut there = erp::open(&setup, &key)?;
    let got = erp::fetch(there.as_mut(), &known)?;
    give::settle(lock(&app.0.db).sql(), site.id, |l| !got.drafts.contains(&l.uid))?;
    let mut out = apply(app, site, got.message, None, &|_| Err(fail(Code::NotFound, &[])))?;
    out.lost.extend(got.lost);
    report(app, site.id, &out)
}

/// Yalnız bir şey değiştiyse günlüğe yazılır; aynı okunamayan çizim her okumada yinelenmez. Açık
/// projedeki sipariş etiketleri de yenilenir; adet ve yerleşim değişmez.
pub fn report(app: &App, id: i64, g: &Got) -> Result<()> {
    for o in &g.touched {
        app.follow_order(*o)?;
    }
    let db = lock(&app.0.db);
    if g.orders + g.changed + g.parts + g.stock > 0 {
        log(db.sql(), id, false, "read", &serde_json::to_value(g)?)?;
    }
    for (part, why) in &g.lost {
        let detail = json!({ "name": part, "text": why });
        let same: bool = db.sql().query_row(
            "SELECT EXISTS(SELECT 1 FROM erp_log WHERE erp = ?1 AND code = 'lost' AND json = ?2)",
            params![id, detail.to_string()],
            |r| r.get(0),
        )?;
        if !same {
            log(db.sql(), id, true, "lost", &detail)?;
        }
    }
    Ok(())
}

/// ERP'nin bildikleri; değişmeyen yeniden istenmez.
fn known(db: &Connection, erp: i64) -> Result<Known> {
    let mut out = Known::default();
    for (id, _, seen) in links(db, erp, "order")? {
        let h: Head = serde_json::from_value(seen)?;
        if h.state == State::Open {
            out.orders.insert(id, h.stamp);
        }
    }
    for (id, _, _) in links(db, erp, "line")? {
        let (order, line) = split(&id);
        if out.orders.contains_key(order) {
            out.lines.entry(order.to_owned()).or_default().push(line.to_owned());
        }
    }
    for (id, ours, seen) in links(db, erp, "item")? {
        let t: Told = serde_json::from_value(seen)?;
        // Silinen parçanın çizimi yeniden istenir; okunamayan çizim ise değişene kadar istenmez.
        if !t.stamp.is_empty() && (ours == 0 || exists(db, "item", ours)?) {
            out.drawings.insert(id, t.stamp);
        }
    }
    out.materials = maps(db, erp)?.into_iter().filter(|(_, m)| m.set && !m.skip).map(|(c, _)| c).collect();
    out.drafts = give::drafts(db, erp)?;
    Ok(out)
}

fn folder(app: &App, site: &Erp, language: &str) -> Result<()> {
    let folders = Folders::open(&site.setup.folder, lang(language))?;
    // ERP okuduğu dosyayı kaldırır; duruyorsa daha işlememiştir.
    give::settle(lock(&app.0.db).sql(), site.id, |l| l.file().is_none_or(|f| !folders.at(Bin::Out).join(f).exists()))?;
    for f in folders.waiting()? {
        let bytes = folders.read(&f)?;
        let table = [".csv", ".xlsx"].iter().any(|e| f.name.to_lowercase().ends_with(e));
        let read = if table { super::list::read(&f.name, &bytes) } else { Message::read(&bytes).map_err(|b| bad(&b)) };
        let done = read.and_then(|m| {
            let drawings: Vec<String> = m.parts.iter().filter_map(|p| p.drawing.as_ref()).map(|d| d.file.clone()).filter(|f| !f.is_empty()).collect();
            let load = |file: &str| folders.drawing(file).map_err(|_| fail(Code::ErpDrawing, &[&file]));
            let out = apply(app, site, m, Some(&kept::sha(&bytes)), &load);
            out.map(|o| (o, drawings.clone())).map_err(|e| e.context(Beside(drawings)))
        });
        match done {
            Ok((got, drawings)) => {
                folders.finish(&f, &drawings, Bin::Done, None)?;
                if got.repeated {
                    log(lock(&app.0.db).sql(), site.id, false, "repeated", &json!({ "name": f.name }))?;
                }
                report(app, site.id, &got)?;
            }
            Err(e) => {
                let text = crate::told(&e, language)["message"].as_str().unwrap_or_default().to_owned();
                let drawings = e.downcast_ref::<Beside>().map(|b| b.0.clone()).unwrap_or_default();
                folders.finish(&f, &drawings, Bin::Bad, Some(&text))?;
                log(lock(&app.0.db).sql(), site.id, true, "refused", &json!({ "name": f.name, "text": text }))?;
            }
        }
    }
    Ok(())
}

/// Hatalı iletinin yanındaki çizimler; onlar da `hata` klasörüne taşınır.
#[derive(Debug)]
struct Beside(Vec<String>);

impl std::fmt::Display for Beside {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0.join(", "))
    }
}

/// Bir iletiyi atölye kayıtlarına işler: ya tamamı girer ya hiçbiri. `sha` verilirse ileti kimliğiyle
/// izlenir; ikinci gelişi bir şey değiştirmez.
pub fn apply(app: &App, site: &Erp, m: Message, sha: Option<&str>, load: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<Got> {
    let erp = site.id;
    let _one = lock(&app.0.erp.taking);
    let told: HashMap<String, (i64, Told)> = {
        let db = lock(&app.0.db);
        if let Some(sha) = sha.filter(|_| !m.id.is_empty()) {
            let old: Option<String> = db.sql().query_row("SELECT sha FROM inbox WHERE erp = ?1 AND id = ?2", params![erp, m.id], |r| r.get(0)).optional()?;
            match old {
                Some(o) if o == sha => return Ok(Got { repeated: true, ..Default::default() }),
                Some(_) => return Err(fail(Code::ErpRepeated, &[&m.id])),
                None => {}
            }
        }
        let list = links(db.sql(), erp, "item")?.into_iter().map(|(id, ours, seen)| Ok((id, (ours, serde_json::from_value(seen)?))));
        let list: HashMap<String, (i64, Told)> = list.collect::<Result<_>>()?;
        // Satırın parçası ya bu iletidedir ya da daha önce gelmiştir.
        let here: BTreeSet<&str> = m.parts.iter().map(|p| p.id.as_str()).collect();
        for (o, l) in m.orders.iter().flat_map(|o| o.lines.iter().map(move |l| (o, l))) {
            ensure!(sha.is_none() || here.contains(l.part.as_str()) || list.contains_key(&l.part), fail(Code::ErpPart, &[&o.id, &l.id, &l.part]));
        }
        list
    };
    // Çizimler veritabanı kilitlenmeden, ayrı süreçlerde okunur; içeriği değişmeyen okunmaz.
    let mut raw = vec![];
    for (i, d) in m.parts.iter().enumerate().filter_map(|(i, p)| Some((i, p.drawing.as_ref()?))) {
        let bytes = match (&d.bytes, d.data.is_empty(), d.file.is_empty()) {
            (Some(b), ..) => b.clone(),
            (None, false, _) => {
                BASE64.decode(d.data.as_bytes()).map_err(|_| fail(Code::ErpValue, &[&format!("part {}", m.parts[i].id), &"data", &"base64"]))?
            }
            (None, true, false) => load(&d.file)?,
            _ => continue,
        };
        let sha = kept::sha(&bytes);
        if told.get(&m.parts[i].id).is_none_or(|(ours, t)| t.sha != sha || *ours == 0) {
            raw.push((i, sha, if d.name.is_empty() { d.file.clone() } else { d.name.clone() }, bytes));
        }
    }
    let made = files::parallel(&raw, |(_, _, name, bytes)| drawn(app, name, bytes));
    let mut out = Got::default();
    let mut fresh: HashMap<usize, (String, Option<Drawn>)> = HashMap::new();
    let language = super::language(app);
    for ((i, sha, _, _), d) in raw.into_iter().zip(made) {
        if let Err(e) = &d {
            let p = &m.parts[i];
            out.lost.push((
                if p.code.is_empty() { p.name.clone() } else { p.code.clone() },
                crate::told(e, &language)["message"].as_str().unwrap_or_default().into(),
            ));
        }
        fresh.insert(i, (sha, d.ok()));
    }

    let db = lock(&app.0.db);
    let sql = db.sql();
    let tx = sql.unchecked_transaction()?;
    let mut w = Taker::new(&db, erp, &site.name, maps(sql, erp)?, out)?;
    for (i, p) in m.parts.iter().enumerate() {
        w.part(p, fresh.remove(&i))?;
    }
    for o in &m.orders {
        w.order(o)?;
    }
    w.sheets(&m.stock, m.stock_complete)?;
    if let Some(sha) = sha.filter(|_| !m.id.is_empty()) {
        sql.execute("INSERT INTO inbox VALUES (?1, ?2, ?3, ?4)", params![erp, m.id, sha, clock()])?;
    }
    let out = w.out;
    tx.commit()?;
    Ok(out)
}

/// Çizimi okur; içinde tek parça olmalı.
fn drawn(app: &App, name: &str, bytes: &[u8]) -> Result<Drawn> {
    let i = files::import(&app.0.config.exe, name, bytes, None)?;
    let n = i.built.parts.len();
    let mut parts = i.built.parts;
    let shape = parts.pop().filter(|_| n == 1).ok_or_else(|| fail(Code::ErpDrawings, &[&name, &n]))?.shape;
    let file = File {
        id: 0,
        name: name.into(),
        data: key(bytes),
        settings: i.settings,
        unit: i.unit,
        styles: i.styles,
        fixes: i.built.fixes,
        warnings: i.built.warnings,
        size: i.built.size,
        confirmed: false,
        only: Some(0),
        habit: false,
    };
    Ok(Drawn { file, key: key(&serde_json::to_vec(&shape)?), shape, data: bytes.to_vec() })
}

struct Taker<'a> {
    db: &'a Connection,
    erp: i64,
    name: &'a str,
    maps: BTreeMap<String, Map>,
    settings: Settings,
    /// Kayıtların okuma başındaki hâli; bir ileti her birine en çok bir kez dokunur.
    orders: HashMap<i64, Order>,
    stocks: HashMap<i64, Stock>,
    out: Got,
}

fn code(m: &Material) -> &str {
    if m.code.is_empty() { &m.name } else { &m.code }
}

impl<'a> Taker<'a> {
    fn new(db: &'a Db, erp: i64, name: &'a str, maps: BTreeMap<String, Map>, out: Got) -> Result<Self> {
        let sql = db.sql();
        let orders = shop::orders(sql)?.into_iter().map(|o| (o.id, o)).collect();
        let stocks = shop::stocks(sql)?.into_iter().map(|s| (s.id, s)).collect();
        Ok(Self { db: sql, erp, name, maps, settings: db.get("settings"), orders, stocks, out })
    }

    /// ERP'nin malzemesi bizde ne? `false`: daha eşlenmedi, ERP'nin yazdığı ad durur.
    fn material(&mut self, m: &Material, unit: &str) -> Result<(String, String, f64, bool)> {
        if !m.material.is_empty() && m.thickness > 0.0 {
            return Ok((m.material.clone(), m.grade.clone(), m.thickness, true));
        }
        let code = code(m).to_owned();
        if code.is_empty() {
            return Ok((String::new(), String::new(), 0.0, false));
        }
        let own = self.maps.entry(code.clone()).or_default();
        let name = if m.name.is_empty() { &code } else { &m.name };
        if own.name != *name || (!unit.is_empty() && own.unit != unit) {
            own.name.clone_from(name);
            if !unit.is_empty() {
                own.unit = unit.into();
            }
            put_map(self.db, self.erp, &code, own)?;
        }
        Ok(if own.set && !own.skip { (own.material.clone(), own.grade.clone(), own.thickness, true) } else { (name.clone(), String::new(), 0.0, false) })
    }

    fn part(&mut self, p: &Part, drawing: Option<(String, Option<Drawn>)>) -> Result<()> {
        let (ours, old): (i64, Told) = match linked(self.db, self.erp, "item", &p.id)? {
            Some((o, seen)) => (if exists(self.db, "item", o)? { o } else { 0 }, serde_json::from_value(seen)?),
            None => Default::default(),
        };
        let stamp = p.drawing.as_ref().map(|d| d.stamp.clone()).filter(|s| !s.is_empty());
        let mut now = Told {
            code: p.code.clone(),
            name: [&p.name, &p.code, &p.id].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_default(),
            revision: p.revision.clone(),
            next: p.next.clone(),
            material: p.material.clone(),
            stamp: stamp.unwrap_or_else(|| old.stamp.clone()),
            sha: old.sha.clone(),
        };
        let (material, grade, thickness, _) = self.material(&p.material, "")?;
        let mut item = if ours == 0 { Item::default() } else { shop::latest(self.db, ours)?.item };
        let was = item.revision.clone();
        (item.code, item.name, item.next_op) = (now.code.clone(), now.name.clone(), now.next.clone());
        (item.material, item.grade, item.thickness) = (material, grade, thickness);
        let mut id = ours;
        match drawing {
            Some((sha, Some(d))) => {
                now.sha = sha;
                let known: bool =
                    self.db.query_row("SELECT EXISTS(SELECT 1 FROM item_rev WHERE item = ?1 AND revision = ?2)", params![ours, p.revision], |r| r.get(0))?;
                // ERP revizyonu değiştirmeden çizimi değiştirdiyse bizde bir sonraki harf açılır.
                item.revision = if known { String::new() } else { p.revision.clone() };
                let (own, mut revision) = shop::put_item(self.db, &mut item, &d.file, &d.key, &d.shape, &d.data)?;
                id = own;
                if !known && !p.revision.is_empty() && revision != p.revision {
                    // Şekil aynı ama ERP yeni revizyonla yeni dosya verdi: resme ve etikete o yazılır.
                    self.db.execute(
                        "INSERT INTO item_rev(item, revision, at, file, shape_key, shape, data)
                         SELECT item, ?2, ?3, file, shape_key, shape, data FROM item_rev WHERE item = ?1 ORDER BY id DESC LIMIT 1",
                        params![id, p.revision, shop::now(self.db)?],
                    )?;
                    revision.clone_from(&p.revision);
                }
                if ours == 0 {
                    self.out.parts += 1;
                } else if revision != was {
                    self.out.parts += 1;
                    self.warn(ours, "revision", &json!({ "part": now.name, "from": was, "to": revision }))?;
                }
            }
            Some((sha, None)) => {
                now.sha = sha;
                if ours != 0 {
                    self.warn(ours, "undrawn", &json!({ "part": now.name, "from": old.revision, "to": now.revision }))?;
                }
            }
            None if ours != 0 => {
                if now != old {
                    item.revision = was;
                    shop::put(self.db, "item", ours, &item)?;
                    self.out.parts += 1;
                }
                if old.revision != now.revision {
                    self.warn(ours, "undrawn", &json!({ "part": now.name, "from": old.revision, "to": now.revision }))?;
                }
            }
            None => {}
        }
        if id != 0 && ours == 0 {
            attach(self.db, self.erp, &p.id, id)?;
        }
        link(self.db, self.erp, "item", &p.id, id, &now)
    }

    /// Parçanın açık siparişleri için uyarı.
    fn warn(&self, item: i64, kind: &str, detail: &Value) -> Result<()> {
        for o in self.orders.values().filter(|o| !o.closed) {
            for l in o.lines.iter().filter(|l| l.item == Some(item) && l.cut < l.quantity) {
                let mut d = detail.clone();
                (d["number"], d["cut"], d["released"]) = (o.number.clone().into(), l.cut.into(), l.released.into());
                tell(self.db, self.erp, kind, Some(o.id), Some(l.id), &d)?;
            }
        }
        Ok(())
    }

    fn customer(&self, o: &Theirs) -> Result<Option<i64>> {
        let id = if o.customer.id.is_empty() { &o.customer.name } else { &o.customer.id };
        if id.is_empty() {
            return Ok(None);
        }
        let name = if o.customer.name.is_empty() { id.clone() } else { o.customer.name.clone() };
        let old = linked(self.db, self.erp, "customer", id)?;
        if let Some((ours, seen)) = &old
            && let Some(mut c) = shop::customer(self.db, *ours)?
        {
            // Adı burada değiştirilmişse ERP'de değişene kadar öyle kalır.
            if seen != &json!(name) {
                c.name.clone_from(&name);
                shop::put(self.db, "customer", *ours, &c)?;
                link(self.db, self.erp, "customer", id, *ours, &name)?;
            }
            return Ok(Some(*ours));
        }
        let ours = shop::put(self.db, "customer", 0, &shop::Customer { name: name.clone(), ..Default::default() })?;
        link(self.db, self.erp, "customer", id, ours, &name)?;
        Ok(Some(ours))
    }

    /// Numara başka bir siparişteyse ERP'nin adı eklenir; iki kayıt karışmaz.
    fn number(&self, wanted: &str, own: i64) -> Result<String> {
        let named = format!("{wanted} ({})", self.name);
        let more = (2..).map(|n| format!("{named} {n}"));
        for n in [wanted.to_owned(), named.clone()].into_iter().chain(more) {
            let taken: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM orders WHERE number = ?1 AND id <> ?2)", params![n, own], |r| r.get(0))?;
            if !taken {
                return Ok(n);
            }
        }
        unreachable!("sayılar bitmez")
    }

    fn order(&mut self, o: &Theirs) -> Result<()> {
        let (ours, old): (i64, Option<Head>) = match linked(self.db, self.erp, "order", &o.id)? {
            Some((id, seen)) => (id, Some(serde_json::from_value(seen)?)),
            None => (0, None),
        };
        let own = self.orders.get(&ours).cloned();
        if o.state != State::Open {
            // Hiç görmediğimiz kapalı sipariş bizi ilgilendirmez.
            let Some(h) = old else { return Ok(()) };
            if let Some(mut own) = own.filter(|_| h.state != o.state) {
                let left = own.lines.iter().any(|l| l.cut < l.quantity);
                if !own.closed && (left || o.state == State::Cancelled) {
                    let (cut, released) = (own.lines.iter().map(|l| l.cut).sum::<u32>(), own.lines.iter().map(|l| l.released).sum::<u32>());
                    let kind = if o.state == State::Cancelled { "cancelled" } else { "closed" };
                    tell(self.db, self.erp, kind, Some(ours), None, &json!({ "number": own.number, "cut": cut, "released": released }))?;
                }
                own.closed = true;
                shop::put_order(self.db, &mut own)?;
                self.out.changed += 1;
            }
            return link(self.db, self.erp, "order", &o.id, ours, &Head { state: o.state, stamp: o.stamp.clone(), ..h });
        }
        let number = if o.number.is_empty() { o.id.clone() } else { o.number.clone() };
        let customer = self.customer(o)?;
        let head = Head { number, customer: o.customer.name.clone(), due: o.due.clone(), note: o.note.clone(), state: State::Open, stamp: o.stamp.clone() };
        let new = own.is_none();
        let was = old.unwrap_or_default();
        let mut own = own.unwrap_or_default();
        let before = serde_json::to_value(&own)?;
        if new || was.number != head.number {
            let number = self.number(&head.number, own.id)?;
            if !new {
                tell(self.db, self.erp, "number", Some(own.id), None, &json!({ "number": number, "from": own.number, "to": number }))?;
            }
            own.number = number;
        }
        if !new && own.due != head.due {
            tell(self.db, self.erp, "due", Some(own.id), None, &json!({ "number": own.number, "from": own.due, "to": head.due }))?;
        }
        if !new && was.state != State::Open {
            tell(self.db, self.erp, "reopened", Some(own.id), None, &json!({ "number": own.number }))?;
            own.closed = false;
        }
        (own.customer, own.due) = (customer, head.due.clone());
        // Not iki tarafta da yazılabilir; ERP'deki değişmedikçe buradaki kalır.
        if new || was.note != head.note {
            own.note.clone_from(&head.note);
        }

        // Satırlar: gelenler, sonra listeden düşenler.
        let mut keep = vec![];
        let mut seen = vec![];
        for l in &o.lines {
            let at = row(&o.id, &l.id);
            let old: Option<(i64, Row)> =
                linked(self.db, self.erp, "line", &at)?.map(|(id, v)| Ok::<_, anyhow::Error>((id, serde_json::from_value(v)?))).transpose()?;
            let line = old.as_ref().and_then(|(id, _)| own.lines.iter().find(|x| x.id == *id)).cloned();
            let done = old.as_ref().filter(|_| line.is_some()).map_or(l.done, |x| x.1.done);
            let now = Row { part: l.part.clone(), quantity: l.quantity, done, note: l.note.clone() };
            let quantity = (l.quantity - done).clamp(0.0, 1e6) as u32;
            let (item, t) = match linked(self.db, self.erp, "item", &l.part)? {
                Some((id, v)) => (Some(id).filter(|id| *id != 0), serde_json::from_value::<Told>(v)?),
                None => (None, Told { name: l.part.clone(), ..Default::default() }),
            };
            match line {
                None if quantity == 0 => {}
                None => {
                    if !new {
                        tell(self.db, self.erp, "added", Some(own.id), None, &json!({ "number": own.number, "part": t.name, "to": quantity }))?;
                    }
                    keep.push(Line { item, code: t.code, name: t.name, quantity, note: l.note.clone(), ..Default::default() });
                    seen.push((at, now));
                }
                Some(mut line) => {
                    let was = old.map(|x| x.1).unwrap_or_default();
                    let detail = |from: Value, to: Value| json!({ "number": own.number, "part": t.name, "from": from, "to": to, "cut": line.cut, "released": line.released });
                    if was.part != l.part {
                        tell(self.db, self.erp, "part", Some(own.id), Some(line.id), &detail(line.name.clone().into(), t.name.clone().into()))?;
                        line.item = item;
                    }
                    // Başka yerde üretilenle dolan satır silinmez; kesilecek adedi kalmaz.
                    let quantity = if quantity == 0 { (line.cut + line.released).max(1) } else { quantity };
                    if line.quantity != quantity {
                        tell(self.db, self.erp, "quantity", Some(own.id), Some(line.id), &detail(line.quantity.into(), quantity.into()))?;
                    }
                    if was.note != l.note {
                        line.note.clone_from(&l.note);
                    }
                    line.item = line.item.or(item);
                    (line.quantity, line.code, line.name) = (quantity, t.code, t.name);
                    keep.push(line);
                    seen.push((at, now));
                }
            }
        }
        for mut l in own.lines.drain(..).filter(|l| keep.iter().all(|k| k.id != l.id)).collect::<Vec<_>>() {
            // Daha önce ERP'den düşmüş ama burada kesilmiş satır.
            let Some(at) = theirs(self.db, self.erp, "line", l.id)? else {
                keep.push(l);
                continue;
            };
            tell(
                self.db,
                self.erp,
                "removed",
                Some(own.id),
                None,
                &json!({ "number": own.number, "part": l.name, "from": l.quantity, "cut": l.cut, "released": l.released }),
            )?;
            unlink(self.db, self.erp, "line", &at)?;
            let used: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM program_part WHERE line = ?1)", [l.id], |r| r.get(0))?;
            if used {
                // Kesilmiş veya yayımlanmış satır silinemez; yeniden kesilecek adedi kalmaz.
                l.quantity = (l.cut + l.released).max(1);
                keep.push(l);
            }
        }
        own.lines = keep;
        if new && own.lines.is_empty() {
            return link(self.db, self.erp, "order", &o.id, 0, &head);
        }
        if new || serde_json::to_value(&own)? != before {
            shop::put_order(self.db, &mut own)?;
            *(if new { &mut self.out.orders } else { &mut self.out.changed }) += 1;
            self.out.touched.push(own.id);
        }
        for ((at, now), l) in seen.iter().zip(&own.lines) {
            link(self.db, self.erp, "line", at, l.id, now)?;
        }
        link(self.db, self.erp, "order", &o.id, own.id, &head)
    }

    fn sheets(&mut self, list: &[Sheet], complete: bool) -> Result<()> {
        let pending = give::pending(self.db, self.erp)?;
        for s in list {
            self.sheet(s, &pending)?;
        }
        if complete {
            let here: BTreeSet<&str> = list.iter().map(|s| s.id.as_str()).collect();
            for (id, _, seen) in links(self.db, self.erp, "stock")? {
                let mut s: Sheet = serde_json::from_value(seen)?;
                if !here.contains(id.as_str()) && s.count > 0.0 {
                    s.count = 0.0;
                    self.sheet(&s, &pending)?;
                }
            }
        }
        Ok(())
    }

    /// Plaka kaydı ERP'dekiyle aynı olur; kesilip ERP'nin daha işlemediği plakalar düşülür.
    fn sheet(&mut self, s: &Sheet, pending: &BTreeMap<i64, i64>) -> Result<()> {
        let old = linked(self.db, self.erp, "stock", &s.id)?.map_or(0, |x| x.0);
        let (material, grade, thickness, known) = self.material(&s.material, &s.unit)?;
        let map = self.maps.get(code(&s.material)).cloned().unwrap_or_default();
        let ((width, height), per) = one(&self.settings, &map, s, (&material, &grade, thickness));
        let mut own = self.stocks.get(&old).cloned();
        let ready = known && !map.skip && thickness > 0.0 && width >= 1.0 && height >= 1.0;
        let (Some(per), true) = (per, ready) else {
            // Eşlemesi kaldırılan plaka yeni işlere önerilmez; ayrılmış olan kesilebilir.
            if let Some(x) = own.as_mut().filter(|x| x.count != x.reserved) {
                x.count = x.reserved;
                shop::put_stock(self.db, x)?;
            }
            return link(self.db, self.erp, "stock", &s.id, old, s);
        };
        let there = (s.count / per + 0.05).floor().clamp(0.0, 1e6) as i64;
        let reserved = own.as_ref().map_or(0, |x| x.reserved);
        let count = (there - pending.get(&old).copied().unwrap_or(0)).clamp(i64::from(reserved), 1_000_000) as u32;
        if own.is_none() && count == 0 {
            return link(self.db, self.erp, "stock", &s.id, 0, s);
        }
        let mut x = own.unwrap_or_default();
        let before = serde_json::to_value(&x)?;
        if x.id == 0 {
            x.code = self.sheet_code(s)?;
            x.name = if s.material.name.is_empty() { s.code.clone() } else { s.material.name.clone() };
        }
        (x.material, x.grade, x.thickness, x.width, x.height, x.count) = (material, grade, thickness, width, height, count);
        x.heat.clone_from(&s.heat);
        x.cost = s.cost.map(|c| (c * per * 100.0).round() / 100.0).or(x.cost);
        if !s.location.is_empty() {
            x.location.clone_from(&s.location);
        }
        if serde_json::to_value(&x)? != before {
            shop::put_stock(self.db, &mut x)?;
            self.out.stock += 1;
        }
        link(self.db, self.erp, "stock", &s.id, x.id, s)
    }

    /// Aynı malzemenin her dökümü ayrı kayıttır; kod stokta tek olmalı.
    fn sheet_code(&self, s: &Sheet) -> Result<String> {
        let first = if s.code.is_empty() { &s.id } else { &s.code };
        let heat = if s.heat.is_empty() { first.clone() } else { format!("{first} / {}", s.heat) };
        for n in [first.clone(), heat.clone()].into_iter().chain((2..).map(|n| format!("{heat} ({n})"))) {
            let taken: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM stock WHERE code = ?1)", [&n], |r| r.get(0))?;
            if !taken {
                return Ok(n);
            }
        }
        unreachable!("sayılar bitmez")
    }
}

/// Plakanın ölçüsü ve bir plakanın ERP birimindeki miktarı. Yoğunluğu bilinmeyen malzemenin kilosu hesaplanamaz.
fn one(settings: &Settings, map: &Map, s: &Sheet, (material, grade, thickness): (&str, &str, f64)) -> ((f64, f64), Option<f64>) {
    let (width, height) = if s.width > 0.0 && s.height > 0.0 { (s.width, s.height) } else { (map.width, map.height) };
    let own = density(settings, material).max(density(settings, &format!("{material} {grade}")));
    ((width, height), map.sheet(&s.unit, width * height, thickness, own))
}

/// Parçanın bekleyen satırları kütüphanedeki kayda bağlanır.
fn attach(db: &Connection, erp: i64, part: &str, item: i64) -> Result<()> {
    for (_, line, seen) in links(db, erp, "line")? {
        if seen["part"] == part {
            db.execute("UPDATE line SET item = ?2, json = json_set(json, '$.item', ?2) WHERE id = ?1 AND item IS NULL", [line, item])?;
        }
    }
    Ok(())
}

/// Kullanıcı satıra kütüphaneden parça seçti; aynı ERP parçasının öbür satırları da bağlanır.
pub fn tie(db: &Connection, line: i64, item: i64) -> Result<()> {
    ensure!(exists(db, "item", item)? && exists(db, "line", line)?, fail(Code::NotFound, &[]));
    db.execute("UPDATE line SET item = ?2, json = json_set(json, '$.item', ?2) WHERE id = ?1", [line, item])?;
    let own =
        shop::rows(db, "SELECT erp, seen FROM external_id WHERE kind = 'line' AND ours = ?1", [line], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for (erp, seen) in own {
        let r: Row = serde_json::from_str(&seen)?;
        if let Some((0, told)) = linked(db, erp, "item", &r.part)? {
            link(db, erp, "item", &r.part, item, &told)?;
            attach(db, erp, &r.part, item)?;
        }
    }
    Ok(())
}

/// Eşleme tablosu değişti: o malzemenin parçaları ve plakaları yeni karşılığıyla yazılır.
pub fn remap(db: &Db, erp: i64, theirs: &str, mut map: Map) -> Result<()> {
    let sql = db.sql();
    let site = get(sql, erp)?;
    for v in [map.thickness, map.width, map.height, map.per] {
        ensure!(v.is_finite() && (0.0..=1e6).contains(&v), fail(Code::BadNumber, &[&v]));
    }
    for s in [&mut map.material, &mut map.grade] {
        *s = s.trim().chars().take(200).collect();
    }
    ensure!(!map.set || map.skip || (!map.material.is_empty() && map.thickness > 0.0 && map.thickness <= 1000.0), fail(Code::ErpMap, &[&theirs]));
    let mut all = maps(sql, erp)?;
    let old = all.get(theirs).ok_or_else(|| fail(Code::NotFound, &[]))?;
    (map.name, map.unit) = (old.name.clone(), old.unit.clone());
    put_map(sql, erp, theirs, &map)?;
    all.insert(theirs.into(), map);
    let mut w = Taker::new(db, erp, &site.name, all, Got::default())?;
    for (_, ours, seen) in links(sql, erp, "item")? {
        let t: Told = serde_json::from_value(seen)?;
        if code(&t.material) == theirs && exists(sql, "item", ours)? {
            let mut item = shop::latest(sql, ours)?.item;
            (item.material, item.grade, item.thickness, _) = w.material(&t.material, "")?;
            shop::put(sql, "item", ours, &item)?;
        }
    }
    let pending = give::pending(sql, erp)?;
    for (_, _, seen) in links(sql, erp, "stock")? {
        let s: Sheet = serde_json::from_value(seen)?;
        if code(&s.material) == theirs {
            w.sheet(&s, &pending)?;
        }
    }
    Ok(())
}

/// Eşleme tablosu; eşlenmemiş olanlar başta ve ERP'deki addan çıkarılan öneriyle.
pub fn table(db: &Db, erp: i64) -> Result<Value> {
    let sql = db.sql();
    let settings: Settings = db.get("settings");
    let (mut parts, mut sheets): (BTreeMap<String, usize>, BTreeMap<String, (usize, Sheet)>) = Default::default();
    for (_, _, seen) in links(sql, erp, "item")? {
        *parts.entry(code(&serde_json::from_value::<Told>(seen)?.material).to_owned()).or_default() += 1;
    }
    for (_, _, seen) in links(sql, erp, "stock")? {
        let s: Sheet = serde_json::from_value(seen)?;
        sheets.entry(code(&s.material).to_owned()).or_insert((0, s)).0 += 1;
    }
    let mut rows: Vec<_> = maps(sql, erp)?.into_iter().collect();
    rows.sort_by_key(|(c, m)| (m.set, c.to_lowercase()));
    let rows = rows.into_iter().map(|(c, m)| {
        let guess = (!m.set).then(|| guess(&settings, &format!("{} {c}", m.name)));
        let stock = sheets.get(&c);
        // Eşlendi ama plakaya çevrilemiyorsa stok boş kalır; tablo bunu söyler.
        let one = stock.filter(|_| m.set && !m.skip).and_then(|(_, s)| one(&settings, &m, s, (&m.material, &m.grade, m.thickness)).1);
        json!({ "code": c, "map": m, "guess": guess, "parts": parts.get(&c), "sheets": stock.map(|s| s.0), "known_unit": Unit::of(&m.unit).is_some(), "one": one })
    });
    Ok(rows.collect())
}

/// `Sac S235 3 mm 1500x3000` gibi bir addan malzeme, kalınlık ve ölçü. Kaydedilmez, kullanıcıya önerilir.
fn guess(s: &Settings, name: &str) -> Map {
    let low = name.to_lowercase().replace(',', ".");
    // Sayılar, aralarındaki `x` ile: 3x1500x3000 → [3, 1500, 3000].
    let mut runs: Vec<(Vec<f64>, bool)> = vec![];
    let chars: Vec<char> = low.chars().collect();
    let (mut i, mut joined) = (0, false);
    while i < chars.len() {
        let word = i > 0 && chars[i - 1].is_alphanumeric() && !joined;
        if chars[i].is_ascii_digit() && !word {
            let from = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || (chars[i] == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit))) {
                i += 1;
            }
            let v = chars[from..i].iter().collect::<String>().parse().unwrap_or(0.0);
            let rest: String = chars[i..].iter().collect::<String>().trim_start().into();
            let mm = rest.starts_with("mm");
            let next = rest.trim_start_matches("mm").trim_start();
            match runs.last_mut().filter(|_| joined) {
                Some(r) => {
                    r.0.push(v);
                    r.1 |= mm;
                }
                None => runs.push((vec![v], mm)),
            }
            joined = next.starts_with(['x', '×', '*']);
            if joined {
                i = chars.len() - next.chars().count() + 1;
                while chars.get(i).is_some_and(|c| c.is_whitespace()) {
                    i += 1;
                }
            }
            continue;
        }
        joined = false;
        i += 1;
    }
    let mut out = Map::default();
    for (r, mm) in &runs {
        let (thin, wide): (Vec<f64>, Vec<f64>) = r.iter().partition(|v| **v < 100.0);
        if let [a, b] = wide[..] {
            (out.width, out.height) = (a.max(b), a.min(b));
        }
        if let [t] = thin[..]
            && (*mm || r.len() == 3)
            && t > 0.0
            && out.thickness == 0.0
        {
            out.thickness = t;
        }
    }
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1 && !COMMON.contains(w)).collect();
    // "Sac" her sacın adında geçer, malzemeyi söylemez.
    const COMMON: [&str; 12] = ["sac", "sacı", "levha", "plaka", "sheet", "plate", "metal", "blech", "platte", "tafel", "lam", "mm"];
    // En çok sözcüğü tutan malzeme; kalınlık yazmıyorsa ve malzemenin tek kalınlığı varsa o.
    let best = s.materials.iter().map(|m| {
        let own = m.name.to_lowercase();
        // "S235" ile "S235JR" de tutar, ama birebir tutan öne geçer.
        let fits =
            |w: &str| words.iter().map(|x| if *x == w { 2 } else { usize::from(x.len().min(w.len()) > 2 && (x.starts_with(w) || w.starts_with(x))) }).max();
        (own.split(|c: char| !c.is_alphanumeric()).filter_map(fits).sum::<usize>(), m)
    });
    if let Some((_, m)) = best.filter(|b| b.0 > 0).max_by_key(|b| b.0) {
        out.material.clone_from(&m.name);
        if let ([t], true) = (&m.thicknesses[..], out.thickness == 0.0) {
            out.thickness = *t;
        }
    }
    out
}

/// Yerel API'nin okuduğu durum: ERP'nin siparişleri ve kesilen adetler.
pub fn state(db: &Connection, erp: i64) -> Result<Value> {
    let orders: HashMap<i64, Order> = shop::orders(db)?.into_iter().map(|o| (o.id, o)).collect();
    let lines: HashMap<i64, String> = links(db, erp, "line")?.into_iter().map(|(t, id, _)| (id, t)).collect();
    let list = links(db, erp, "order")?.into_iter().filter_map(|(id, ours, _)| {
        let o = orders.get(&ours)?;
        let rows = o.lines.iter().filter_map(|l| {
            let own = lines.get(&l.id)?;
            Some(json!({ "id": split(own).1, "quantity": l.quantity, "cut": l.cut, "released": l.released }))
        });
        Some(json!({ "id": id, "number": o.number, "closed": o.closed, "lines": rows.collect::<Vec<_>>() }))
    });
    Ok(json!({ "schema": erp::doc::SCHEMA, "orders": list.collect::<Vec<_>>() }))
}

/// Satırın ERP'deki parça kimliği ve malzeme kodu; satır ERP'den gelmediyse boş.
pub fn part_of(db: &Connection, erp: i64, line: &str) -> Result<(String, String)> {
    let Some((_, seen)) = linked(db, erp, "line", line)? else { return Ok(Default::default()) };
    let part = serde_json::from_value::<Row>(seen)?.part;
    let material = linked(db, erp, "item", &part)?.map(|(_, v)| serde_json::from_value::<Told>(v)).transpose()?.map(|t| t.material.code);
    Ok((part, material.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_materials() {
        let materials = ["Çelik S235JR", "Alüminyum 5754", "MDF", "Galvaniz sac"]
            .iter()
            .map(|n| crate::settings::Material { name: (*n).into(), ..Default::default() })
            .collect();
        let mut s = Settings { materials, ..Settings::default() };
        s.materials[2].thicknesses = vec![18.0];
        let of = |n: &str| {
            let m = guess(&s, n);
            (m.material, m.thickness, m.width, m.height)
        };
        assert_eq!(of("Sac S235 3 mm 1500x3000"), ("Çelik S235JR".into(), 3.0, 3000.0, 1500.0));
        assert_eq!(of("Sac S355 6 mm 3000x1500"), (String::new(), 6.0, 3000.0, 1500.0));
        assert_eq!(of("GALVANİZ SAC 1 mm").0, "Galvaniz sac");
        assert_eq!(of("S235JR 1,5x1250x2500"), ("Çelik S235JR".into(), 1.5, 2500.0, 1250.0));
        assert_eq!(of("Alüminyum 5754 2mm x 1000 x 2000"), ("Alüminyum 5754".into(), 2.0, 2000.0, 1000.0));
        assert_eq!(of("MDF LAM BEYAZ 2800*2070"), ("MDF".into(), 18.0, 2800.0, 2070.0));
        assert_eq!(of("Vida M8"), (String::new(), 0.0, 0.0, 0.0));
    }
}
