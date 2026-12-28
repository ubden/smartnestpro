//! ERP bağlantıları: hangi ERP, ne sıklıkta okunur, ona ne yazılır. Okuma [`take`], yazma [`give`],
//! yerel API [`api`] içindedir; ERP'lerin kendi dilleri `snp_link::erp`dedir.
//!
//! - Her bağlantı kapalı ve yazmaya kapalı gelir: önce ne yazılacağı gösterilir.
//! - Eşleşme kimlikle yapılır, adla değil.
//! - Sipariş, adet ve termin ERP'nindir; çizim, yerleşim ve ölçülen kullanım bizimdir.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
    time::Duration,
};

use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_link::{
    Error, Fault,
    erp::{self, Bad, Kind, Setup, Unit},
    vault,
};

use crate::{
    App, arg,
    floor::{self, clock},
    kept, lock,
    messages::{self, Code, fail},
    panel, send,
    settings::{Db, Settings},
    shop,
};

pub(crate) mod api;
mod give;
mod list;
mod take;

pub use give::{cancelled, cut, released, scrapped, undone};

pub const SCHEMA: &str = include_str!("schema.sql");
/// Bağlantı başına saklanan günlük satırı ve gönderilmiş ileti.
const LOG: i64 = 500;
/// Klasöre bakma sıklığı (sn).
const PEEK: i64 = 10;

/// Bir ERP bağlantısı.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Erp {
    pub id: i64,
    pub name: String,
    pub on: bool,
    /// Kapalıysa ERP'ye hiçbir şey yazılmaz, ne yazılacağı gösterilir.
    pub write: bool,
    /// Kaç dakikada bir okunur.
    pub every: u32,
    /// Bildirim gitmeden önce beklenen dakika; bu arada geri alınan kesim ERP'ye hiç gitmez.
    pub hold: u32,
    /// Yerleşim raporu (PDF) da gider.
    pub attach: bool,
    /// ERP'den gelmeyen işler de bildirilir.
    pub all: bool,
    /// Yerel API'ye ağdaki başka bilgisayarlar da ulaşır.
    pub network: bool,
    /// Yerel API anahtarının özeti; kendisi yalnız üretildiğinde bir kez gösterilir.
    pub key: String,
    pub setup: Setup,
}

impl Default for Erp {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            on: false,
            write: false,
            every: 5,
            hold: 2,
            attach: true,
            all: false,
            network: false,
            key: String::new(),
            setup: Setup::default(),
        }
    }
}

/// ERP'nin malzeme kodu bizde ne demek?
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Map {
    /// ERP'deki adı ve stok birimi.
    pub name: String,
    pub unit: String,
    pub material: String,
    pub grade: String,
    pub thickness: f64,
    /// Plakanın ölçüsü; ERP yazmıyorsa.
    pub width: f64,
    pub height: f64,
    /// Bir plaka kaç ERP birimi? 0: birim plaka, kg veya m² ise hesaplanır.
    pub per: f64,
    /// Plaka değil (vida, boya): sorulmaz, stoğa alınmaz.
    pub skip: bool,
    /// Kullanıcı eşledi veya onayladı.
    pub set: bool,
}

impl Map {
    /// Bir plakanın ERP birimindeki miktarı; hesaplanamıyorsa yok.
    fn sheet(&self, unit: &str, area: f64, thickness: f64, density: f64) -> Option<f64> {
        if self.per > 0.0 {
            return Some(self.per);
        }
        let v = match Unit::of(unit)? {
            Unit::Sheet => 1.0,
            Unit::M2 => area / 1e6,
            Unit::Kg => area * thickness * density / 1e6,
        };
        (v > 0.0).then_some(v)
    }
}

/// Son okumanın durumu; program kapanınca unutulur.
#[derive(Clone, Default)]
struct Look {
    next: i64,
    at: Option<String>,
    fault: Option<Trouble>,
}

/// Okumanın takıldığı yer; metni gösterilirken yazılır ki dil değişince o da değişsin.
#[derive(Clone, PartialEq)]
enum Trouble {
    Link(Fault, String),
    Other(String),
}

impl Trouble {
    fn text(&self, name: &str, language: &str) -> String {
        match self {
            Self::Link(fault, detail) => explain(name, &Error { fault: *fault, detail: detail.clone(), left: false }, language),
            Self::Other(t) => t.clone(),
        }
    }
}

#[derive(Default)]
pub struct Live {
    /// Şu an çalışan bağlantılar; her birine tek iş parçacığı.
    busy: Mutex<BTreeSet<i64>>,
    /// İletiler tek tek işlenir: aynı ileti iki yoldan birden gelse de bir kez girer.
    taking: Mutex<()>,
    looks: Mutex<BTreeMap<i64, Look>>,
}

pub fn all(db: &Connection) -> Result<Vec<Erp>> {
    let rows = shop::rows(db, "SELECT id, json FROM erp ORDER BY id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    rows.into_iter().map(|(id, j)| Ok(Erp { id, ..serde_json::from_str(&j)? })).collect()
}

pub fn get(db: &Connection, id: i64) -> Result<Erp> {
    all(db)?.into_iter().find(|e| e.id == id).ok_or_else(|| fail(Code::NotFound, &[]))
}

/// Yayımlarken yerleşim raporu da saklansın mı?
pub fn wants_report(db: &Connection) -> bool {
    all(db).is_ok_and(|l| l.iter().any(|e| e.on && e.attach))
}

/// Yerel API açık mı; açıksa ağa da mı?
pub fn serves(db: &Connection) -> Option<bool> {
    let open: Vec<Erp> = all(db).ok()?.into_iter().filter(|e| e.on && e.setup.kind == Kind::Rest && !e.key.is_empty()).collect();
    (!open.is_empty()).then(|| open.iter().any(|e| e.network))
}

/// ERP kaydının bizdeki karşılığı ve ERP'nin son söylediği.
fn linked(db: &Connection, erp: i64, kind: &str, theirs: &str) -> Result<Option<(i64, Value)>> {
    let row = db
        .prepare_cached("SELECT ours, seen FROM external_id WHERE erp = ?1 AND kind = ?2 AND theirs = ?3")?
        .query_row(params![erp, kind, theirs], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .optional()?;
    row.map(|(ours, seen)| Ok((ours, serde_json::from_str(&seen)?))).transpose()
}

/// Bağlantının bir türdeki bütün eşleşmeleri: (onların, bizim, son söylenen).
fn links(db: &Connection, erp: i64, kind: &str) -> Result<Vec<(String, i64, Value)>> {
    let sql = "SELECT theirs, ours, seen FROM external_id WHERE erp = ?1 AND kind = ?2 ORDER BY theirs";
    let rows = shop::rows(db, sql, params![erp, kind], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
    rows.into_iter().map(|(t, o, s)| Ok((t, o, serde_json::from_str(&s)?))).collect()
}

fn link(db: &Connection, erp: i64, kind: &str, theirs: &str, ours: i64, seen: &impl Serialize) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO external_id VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(erp, kind, theirs) DO UPDATE SET ours = excluded.ours, seen = excluded.seen
         WHERE ours <> excluded.ours OR seen <> excluded.seen",
    )?
    .execute(params![erp, kind, theirs, ours, serde_json::to_string(seen)?])?;
    Ok(())
}

fn unlink(db: &Connection, erp: i64, kind: &str, theirs: &str) -> Result<()> {
    db.execute("DELETE FROM external_id WHERE erp = ?1 AND kind = ?2 AND theirs = ?3", params![erp, kind, theirs])?;
    Ok(())
}

/// Bizdeki kaydın bu ERP'deki kimliği.
fn theirs(db: &Connection, erp: i64, kind: &str, ours: i64) -> Result<Option<String>> {
    let sql = "SELECT theirs FROM external_id WHERE erp = ?1 AND kind = ?2 AND ours = ?3";
    Ok(db.prepare_cached(sql)?.query_row(params![erp, kind, ours], |r| r.get(0)).optional()?)
}

fn maps(db: &Connection, erp: i64) -> Result<BTreeMap<String, Map>> {
    let rows = shop::rows(db, "SELECT theirs, json FROM material_map WHERE erp = ?1", [erp], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    rows.into_iter().map(|(t, j)| Ok((t, serde_json::from_str(&j)?))).collect()
}

fn put_map(db: &Connection, erp: i64, code: &str, m: &Map) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO material_map VALUES (?1, ?2, ?3)", params![erp, code, serde_json::to_string(m)?])?;
    Ok(())
}

/// Günlük satırı. `code` arayüzde kendi dilinde okunur; hata iletisi `json.text`tedir.
fn log(db: &Connection, erp: i64, bad: bool, code: &str, detail: &Value) -> Result<()> {
    db.execute("INSERT INTO erp_log(erp, at, bad, code, json) VALUES (?1, ?2, ?3, ?4, ?5)", params![erp, shop::now(db)?, bad, code, detail.to_string()])?;
    let sql = "DELETE FROM erp_log WHERE erp = ?1 AND id <= (SELECT id FROM erp_log WHERE erp = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)";
    db.execute(sql, [erp, LOG])?;
    Ok(())
}

/// Kullanıcının görmesi gereken bir değişiklik.
fn tell(db: &Connection, erp: i64, kind: &str, order: Option<i64>, line: Option<i64>, detail: &Value) -> Result<()> {
    // Aynı alan iki kez değiştiyse ilk değer ile son değer gösterilir.
    let old: Option<(i64, String)> = db
        .query_row(
            "SELECT id, json FROM erp_change WHERE erp = ?1 AND kind = ?2 AND orders IS ?3 AND line IS ?4 LIMIT 1",
            params![erp, kind, order, line],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let mut detail = detail.clone();
    if let Some((id, json)) = old.filter(|_| order.is_some() && matches!(kind, "quantity" | "due" | "revision" | "number")) {
        db.execute("DELETE FROM erp_change WHERE id = ?1", [id])?;
        detail["from"] = serde_json::from_str::<Value>(&json)?["from"].take();
        if detail["from"] == detail["to"] {
            return Ok(());
        }
    }
    db.execute(
        "INSERT INTO erp_change(erp, at, kind, orders, line, json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![erp, shop::now(db)?, kind, order, line, detail.to_string()],
    )?;
    Ok(())
}

/// Kaydın sahibi ERP'nin adı.
fn owner(db: &Connection, kind: &str, ours: i64) -> Result<Option<String>> {
    let sql = "SELECT json_extract(e.json, '$.name') FROM external_id x JOIN erp e ON e.id = x.erp WHERE x.kind = ?1 AND x.ours = ?2 AND x.ours <> 0 LIMIT 1";
    Ok(db.query_row(sql, params![kind, ours], |r| r.get(0)).optional()?)
}

/// Siparişin numarası, müşterisi, termini ve satırları ERP'nindir; not, kapatma ve parça bağlama serbesttir.
pub fn guard_order(db: &Connection, new: &shop::Order) -> Result<()> {
    let Some(name) = owner(db, "order", new.id)? else { return Ok(()) };
    let own = |o: &shop::Order| {
        let lines: BTreeSet<_> = o.lines.iter().map(|l| (l.id, l.quantity, l.code.clone(), l.name.trim().to_owned())).collect();
        (o.number.trim().to_owned(), o.customer, o.due.clone(), lines)
    };
    let old = shop::orders(db)?.into_iter().find(|o| o.id == new.id);
    ensure!(old.is_none_or(|o| own(&o) == own(new)), fail(Code::ErpOwns, &[&name]));
    Ok(())
}

/// Plakanın kodu, sayısı, malzemesi ve ölçüsü ERP'nindir; yeri, notu ve kusurları serbesttir.
pub fn guard_stock(db: &Connection, new: &shop::Stock) -> Result<()> {
    let Some(name) = owner(db, "stock", new.id)? else { return Ok(()) };
    let own = |s: &shop::Stock| (s.code.trim().to_owned(), s.count, s.material.clone(), s.grade.clone(), s.heat.clone(), [s.thickness, s.width, s.height]);
    let old = shop::stocks(db)?.into_iter().find(|s| s.id == new.id);
    ensure!(old.is_none_or(|o| own(&o) == own(new)), fail(Code::ErpOwns, &[&name]));
    Ok(())
}

/// ERP'nin kaydı burada silinmez; bir sonraki okumada geri gelirdi.
pub fn guard_remove(db: &Connection, kind: &str, id: i64) -> Result<()> {
    owner(db, kind, id)?.map_or(Ok(()), |name| Err(fail(Code::ErpOwns, &[&name])))
}

/// ERP'nin veya ağın yanıtı kullanıcının dilinde.
fn explain(name: &str, e: &Error, language: &str) -> String {
    let code = match e.fault {
        Fault::Unreachable => Code::ErpUnreachable,
        Fault::Auth => Code::ErpAuth,
        Fault::Insecure | Fault::Untrusted => Code::ErpInsecure,
        Fault::Missing => Code::ErpMissing,
        Fault::Denied => Code::ErpDenied,
        Fault::Busy => Code::ErpBusy,
        Fault::Refused | Fault::Full | Fault::Exists => Code::ErpRefused,
        Fault::Damaged => Code::ErpDamaged,
        Fault::Address => Code::ErpAddress,
        Fault::Unsure => Code::ErpUnsure,
    };
    messages::text(code, &[&name, &if e.detail.is_empty() { "-" } else { &e.detail }], language)
}

/// Okunamayan iletinin nedeni.
fn bad(b: &Bad) -> anyhow::Error {
    match b {
        Bad::Broken(why) => fail(Code::ErpBroken, &[why]),
        Bad::Foreign(s) => fail(Code::ErpForeign, &[&if s.is_empty() { "-" } else { s }, &erp::doc::SCHEMA]),
        Bad::Newer(s) => fail(Code::ErpNewer, &[s]),
        Bad::Empty(record, field) => fail(Code::ErpEmpty, &[record, field]),
        Bad::Value(record, field, v) => fail(Code::ErpValue, &[record, field, v]),
        Bad::Twice(record) => fail(Code::ErpTwice, &[record]),
    }
}

/// Kasadaki anahtar; kasa boşaldıysa yeniden yazılması gerekir.
fn secret(s: &Setup) -> snp_link::Result<String> {
    vault::get(&s.secret).ok_or_else(|| Error::new(Fault::Auth, ""))
}

fn language(app: &App) -> String {
    lock(&app.0.db).get::<Settings>("settings").language
}

/// Arka planda birkaç saniyede bir: gidecek iletisi olan veya okunma zamanı gelen bağlantı çalıştırılır.
pub fn tick(app: &App) {
    let due: Vec<i64> = {
        let db = lock(&app.0.db);
        let looks = lock(&app.0.erp.looks);
        let t = clock();
        let list = all(db.sql()).unwrap_or_default().into_iter().filter(|e| e.on);
        list.filter(|e| looks.get(&e.id).is_none_or(|l| l.next <= t) || give::due(db.sql(), e.id, t)).map(|e| e.id).collect()
    };
    due.into_iter().for_each(|id| wake(app, id));
}

/// Bağlantıyı kendi iş parçacığında çalıştırır: önce gidecekler, sonra okuma. Stok bu sırayla doğru
/// kalır: okunan sayıda, az önce gönderilen kesim düşülmüştür.
fn wake(app: &App, id: i64) {
    if !lock(&app.0.erp.busy).insert(id) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Panik de olsa bağlantı bir daha hiç çalışmaz hâle gelmesin.
        struct Free(App, i64);
        impl Drop for Free {
            fn drop(&mut self) {
                lock(&self.0.0.erp.busy).remove(&self.1);
            }
        }
        let free = Free(app, id);
        loop {
            match give::next(&free.0, id) {
                Ok(true) => {}
                Ok(false) => break,
                Err(e) => {
                    give::stuck(&free.0, id, &e).ok();
                    break;
                }
            }
        }
        take::look(&free.0, id).ok();
    });
}

/// Bağlantı düzeltildi veya kullanıcı istedi: beklemeden okunur ve gönderilir.
fn hurry(app: &App, id: i64) {
    lock(&app.0.erp.looks).entry(id).or_default().next = 0;
    wake(app, id);
}

fn put(db: &Connection, e: &mut Erp) -> Result<()> {
    let json = serde_json::to_string(e)?;
    if e.id == 0 {
        db.execute("INSERT INTO erp(json) VALUES (?1)", [json])?;
        e.id = db.last_insert_rowid();
    } else {
        ensure!(db.execute("UPDATE erp SET json = ?2 WHERE id = ?1", params![e.id, json])? == 1, fail(Code::NotFound, &[]));
    }
    Ok(())
}

/// Yazılan bağlantıyı düzeltir ve denetler; anahtarı kasaya koyar. `true`: kasa yok, program kapanınca unutulur.
fn ready(app: &App, e: &mut Erp, a: &Value) -> Result<bool> {
    let trim = |s: &mut String, most: usize| *s = s.trim().chars().take(most).collect();
    let s = &mut e.setup;
    [&mut e.name, &mut s.user, &mut s.database, &mut s.company, &mut s.group, &mut s.operation, &mut s.warehouse].into_iter().for_each(|v| trim(v, 200));
    trim(&mut s.url, 500);
    trim(&mut s.folder, 500);
    ensure!(!e.name.is_empty(), fail(Code::NameNeeded, &[]));
    ensure!((1..=1440).contains(&e.every), fail(Code::BadNumber, &[&e.every]));
    ensure!(e.hold <= 1440, fail(Code::BadNumber, &[&e.hold]));
    let old = if e.id == 0 { Erp::default() } else { get(lock(&app.0.db).sql(), e.id)? };
    // Kimlikler o ERP'nin kimlikleridir; türü değişen bağlantı başka bir bağlantıdır.
    ensure!(e.id == 0 || e.setup.kind == old.setup.kind, fail(Code::ErpKind, &[&old.name]));
    e.key = old.key.clone();
    // Adres veya kullanıcı değiştiyse eski anahtar yeni adrese gönderilmez; yeniden yazılır.
    let moved = (&old.setup.url, &old.setup.user, &old.setup.database) != (&e.setup.url, &e.setup.user, &e.setup.database);
    let (name, forgets) = send::hide(&old.setup.secret, a.get("secret").and_then(Value::as_str).or(moved.then_some("")));
    e.setup.secret = name;
    Ok(forgets)
}

/// `erp.test`: kaydetmeden dener. Yalnız okur.
fn test(app: &App, a: &Value) -> Result<Value> {
    let mut e: Erp = arg(a, "erp")?;
    let old = if e.id == 0 { Erp::default() } else { get(lock(&app.0.db).sql(), e.id)? };
    let (language, zone) = {
        let db = lock(&app.0.db);
        (db.get::<Settings>("settings").language, floor::offset(db.sql())?)
    };
    e.setup.zone = zone;
    let name = if e.name.trim().is_empty() { old.name.clone() } else { e.name.clone() };
    let told = |x: Error| anyhow!(explain(&name, &x, &language));
    match e.setup.kind {
        Kind::Folder => {
            let f = erp::Folders::open(&e.setup.folder, lang(&language)).map_err(told)?;
            let waiting = f.waiting().map_err(told)?.len();
            let at = |b| f.at(b).display().to_string();
            Ok(json!({ "waiting": waiting, "in": at(erp::Bin::In), "out": at(erp::Bin::Out) }))
        }
        Kind::Rest => Ok(json!({})),
        _ => {
            let same = (&old.setup.url, &old.setup.user, &old.setup.database) == (&e.setup.url, &e.setup.user, &e.setup.database);
            let typed = a.get("secret").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
            let key = match typed {
                Some(k) => k,
                None if same => secret(&old.setup).map_err(told)?,
                None => return Err(told(Error::new(Fault::Auth, ""))),
            };
            let hello = erp::open(&e.setup, &key).and_then(|mut s| s.hello()).map_err(told)?;
            Ok(serde_json::to_value(hello)?)
        }
    }
}

/// Klasör adlarının dili.
fn lang(language: &str) -> usize {
    match language {
        "tr" => 0,
        "de" => 2,
        _ => 1,
    }
}

/// Bağlantılar, bekleyen işler ve görülmemiş değişiklikler.
fn view(app: &App) -> Result<Value> {
    // Dil önce okunur: `looks` tutulurken veritabanı kilitlenmez, okuma işi ikisini ters sırayla alır.
    let language = language(app);
    let (busy, looks) = (lock(&app.0.erp.busy).clone(), lock(&app.0.erp.looks).clone());
    let served = panel::rest(app);
    let db = lock(&app.0.db);
    let sql = db.sql();
    let mut out = vec![];
    for e in all(sql)? {
        let states =
            shop::rows(sql, "SELECT state, count(*) FROM outbox WHERE erp = ?1 GROUP BY state", [e.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let states: BTreeMap<_, _> = states.into_iter().collect();
        let map = maps(sql, e.id)?;
        let look = looks.get(&e.id).cloned().unwrap_or_default();
        let count = |kind: &str| -> Result<i64> {
            Ok(sql.query_row("SELECT count(*) FROM external_id WHERE erp = ?1 AND kind = ?2 AND ours <> 0", params![e.id, kind], |r| r.get(0))?)
        };
        let bare: i64 = sql.query_row(
            "SELECT count(*) FROM external_id x JOIN line l ON l.id = x.ours JOIN orders o ON o.id = l.orders WHERE x.erp = ?1 AND x.kind = 'line' AND l.item IS NULL
             AND NOT json_extract(o.json, '$.closed')",
            [e.id],
            |r| r.get(0),
        )?;
        let mut v = serde_json::to_value(&e)?;
        let has = !e.setup.secret.is_empty() && vault::get(&e.setup.secret).is_some();
        let own = v["setup"].as_object_mut().ok_or_else(|| anyhow!("setup"))?;
        own.remove("secret");
        v.as_object_mut().ok_or_else(|| anyhow!("erp"))?.remove("key");
        v["status"] = json!({
            "has_secret": has, "has_key": !e.key.is_empty(), "busy": busy.contains(&e.id), "at": look.at, "fault": look.fault.map(|f| f.text(&e.name, &language)), "states": states, "orders": count("order")?, "stock": count("stock")?,
            "unmapped": map.values().filter(|m| !m.set).count(), "bare": bare,
        });
        out.push(v);
    }
    let changes = shop::rows(sql, "SELECT id, erp, at, kind, orders, line, json FROM erp_change ORDER BY id DESC LIMIT 200", [], |r| {
        Ok((
            json!({ "id": r.get::<_, i64>(0)?, "erp": r.get::<_, i64>(1)?, "at": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?,
                "order": r.get::<_, Option<i64>>(4)?, "line": r.get::<_, Option<i64>>(5)? }),
            r.get::<_, String>(6)?,
        ))
    })?;
    let changes: Vec<Value> = changes
        .into_iter()
        .map(|(mut v, j)| {
            v["detail"] = serde_json::from_str(&j).unwrap_or_default();
            v
        })
        .collect();
    Ok(json!({ "list": out, "changes": changes, "rest": served }))
}

/// Sipariş ve stok sayfaları için: hangi kayıt hangi ERP'den.
fn owners(db: &Connection) -> Result<Value> {
    let rows = shop::rows(
        db,
        "SELECT x.kind, x.ours, json_extract(e.json, '$.name'), x.erp FROM external_id x JOIN erp e ON e.id = x.erp WHERE x.ours <> 0",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)),
    )?;
    let mut out = json!({ "order": {}, "line": {}, "stock": {}, "item": {}, "customer": {} });
    for (kind, ours, name, erp) in rows {
        out[kind][ours.to_string()] = json!({ "erp": erp, "name": name });
    }
    Ok(out)
}

/// `erp.…`: değiştiren her komut listeyi yeniden döndürür.
pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    let sites = |f: &dyn Fn(&Db) -> Result<Value>| f(&lock(&app.0.db));
    let mut made = Value::Null;
    match name {
        "erp.list" => {}
        "erp.owners" => return sites(&|db| owners(db.sql())),
        "erp.test" => return test(app, a),
        "erp.set" => {
            let mut e: Erp = arg(a, "erp")?;
            let old = if e.id == 0 { None } else { Some(get(lock(&app.0.db).sql(), e.id)?) };
            let forgets = ready(app, &mut e, a)?;
            {
                let db = lock(&app.0.db);
                put(db.sql(), &mut e)?;
                // Ayar düzeltildi: ona takılan iletiler beklemeden yeniden denenir.
                if old.is_some_and(|o| o.setup != e.setup || o.on != e.on) {
                    give::again(db.sql(), e.id)?;
                }
            }
            panel::refresh(app)?;
            if e.on {
                hurry(app, e.id);
            }
            made = json!({ "id": e.id, "forgets": forgets });
        }
        "erp.remove" => {
            let id = arg(a, "id")?;
            let e = {
                let db = lock(&app.0.db);
                let e = get(db.sql(), id)?;
                // Siparişler ve stok kalır; sahipleri artık bu bilgisayardır.
                db.sql().execute("DELETE FROM erp WHERE id = ?1", [id])?;
                e
            };
            vault::remove(&e.setup.secret);
            lock(&app.0.erp.looks).remove(&id);
            panel::refresh(app)?;
        }
        // Yerel API'nin anahtarı: yalnız bu yanıtta görünür.
        "erp.key" => {
            let key = format!("snp_{}", hex(&panel::random::<32>()));
            {
                let db = lock(&app.0.db);
                let mut e = get(db.sql(), arg(a, "id")?)?;
                ensure!(e.setup.kind == Kind::Rest, fail(Code::NotFound, &[]));
                e.key = kept::sha(key.as_bytes());
                put(db.sql(), &mut e)?;
            }
            panel::refresh(app)?;
            made = key.into();
        }
        "erp.sync" => hurry(app, arg(a, "id")?),
        "erp.seen" => {
            let ids: Vec<i64> = arg(a, "ids")?;
            let db = lock(&app.0.db);
            for id in ids {
                db.sql().execute("DELETE FROM erp_change WHERE id = ?1", [id])?;
            }
        }
        "erp.letters" => return give::list(app, a),
        "erp.letter" => return give::one(app, arg(a, "id")?),
        "erp.send" | "erp.hand" => {
            let ids: Vec<i64> = arg(a, "ids")?;
            let woken = give::decide(app, &ids, name == "erp.send")?;
            woken.into_iter().for_each(|id| wake(app, id));
            return give::list(app, a);
        }
        "erp.log" => {
            let id: i64 = arg(a, "id")?;
            return sites(&|db| {
                let sql = "SELECT at, bad, code, json FROM erp_log WHERE erp = ?1 ORDER BY id DESC";
                let rows =
                    shop::rows(db.sql(), sql, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
                Ok(rows
                    .into_iter()
                    .map(|(at, bad, code, j)| json!({ "at": at, "bad": bad, "code": code, "detail": serde_json::from_str::<Value>(&j).unwrap_or_default() }))
                    .collect())
            });
        }
        "erp.map" => {
            let id: i64 = arg(a, "id")?;
            return sites(&|db| take::table(db, id));
        }
        "erp.map.set" => {
            let (id, code, map): (i64, String, Map) = (arg(a, "id")?, arg(a, "code")?, arg(a, "map")?);
            return sites(&|db| {
                let tx = db.sql().unchecked_transaction()?;
                take::remap(db, id, &code, map.clone())?;
                tx.commit()?;
                take::table(db, id)
            });
        }
        // Çizimi ERP'den gelmeyen satıra kütüphaneden parça bağlanır; o parça bir daha sorulmaz.
        "erp.item" => {
            let (line, item): (i64, i64) = (arg(a, "line")?, arg(a, "item")?);
            return sites(&|db| {
                let tx = db.sql().unchecked_transaction()?;
                take::tie(db.sql(), line, item)?;
                tx.commit()?;
                Ok(serde_json::to_value(shop::orders(db.sql())?)?)
            });
        }
        "erp.idle" => {
            // Testler: bekleyen iş bitene kadar en çok bu kadar beklenir.
            let end = std::time::Instant::now() + Duration::from_millis(arg(a, "wait")?);
            let resting = || {
                let t = clock();
                let db = lock(&app.0.db);
                let asked = |id: i64| lock(&app.0.erp.looks).get(&id).is_some_and(|l| l.next == 0);
                lock(&app.0.erp.busy).is_empty() && !all(db.sql()).unwrap_or_default().iter().any(|e| e.on && (asked(e.id) || give::due(db.sql(), e.id, t)))
            };
            while std::time::Instant::now() < end && !resting() {
                tick(app);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        _ => return Err(anyhow!("bilinmeyen komut: {name}")),
    }
    let mut out = view(app)?;
    out["made"] = made;
    Ok(out)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
