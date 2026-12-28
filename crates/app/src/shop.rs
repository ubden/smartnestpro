//! Atölye veritabanı: müşteri, parça kütüphanesi, sipariş, stok, artık ve kesim programları.
//!
//! Kayıtlar JSON olarak tutulur; yalnız bütünlük kuralı veya sorgu isteyen alanlar sütundur.
//! Yayımlanan her plaka bir programdır ve kesilene kadar stoktan bir plakayı ayırır.
use anyhow::{Result, anyhow, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use snp_engine::remnant::Rest;
use snp_geom::{Point, parts::Shape};
use snp_import::Op;

use crate::{
    App, arg, erp,
    floor::{self, Offer, Took},
    lock,
    messages::{Code, fail},
    project::File,
};

pub const SCHEMA: &str = "BEGIN;
CREATE TABLE customer(id INTEGER PRIMARY KEY, json TEXT NOT NULL) STRICT;
CREATE TABLE item(id INTEGER PRIMARY KEY, json TEXT NOT NULL) STRICT;
CREATE TABLE item_rev(id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES item ON DELETE CASCADE, revision TEXT NOT NULL,
    at TEXT NOT NULL, file TEXT NOT NULL, shape_key TEXT NOT NULL, shape TEXT NOT NULL, data BLOB NOT NULL, UNIQUE(item, revision)) STRICT;
CREATE TABLE orders(id INTEGER PRIMARY KEY, number TEXT NOT NULL UNIQUE, json TEXT NOT NULL) STRICT;
CREATE TABLE line(id INTEGER PRIMARY KEY, orders INTEGER NOT NULL REFERENCES orders ON DELETE CASCADE, item INTEGER, json TEXT NOT NULL) STRICT;
CREATE TABLE stock(id INTEGER PRIMARY KEY, code TEXT NOT NULL UNIQUE, count INTEGER NOT NULL CHECK(count >= 0), json TEXT NOT NULL) STRICT;
CREATE TABLE program(id INTEGER PRIMARY KEY, number TEXT NOT NULL UNIQUE, project TEXT NOT NULL, state TEXT NOT NULL CHECK(state IN ('released', 'cut')),
    stock INTEGER, released TEXT NOT NULL, cut TEXT, json TEXT NOT NULL) STRICT;
CREATE TABLE program_part(program INTEGER NOT NULL REFERENCES program ON DELETE CASCADE, line INTEGER, item INTEGER, quantity INTEGER NOT NULL) STRICT;
CREATE TABLE usage(project TEXT NOT NULL, path TEXT NOT NULL, name TEXT NOT NULL, item INTEGER NOT NULL, revision TEXT NOT NULL) STRICT;
CREATE TABLE counter(name TEXT PRIMARY KEY, value INTEGER NOT NULL) STRICT;
CREATE INDEX line_order ON line(orders);
CREATE INDEX part_line ON program_part(line);
CREATE INDEX program_stock ON program(stock);
CREATE INDEX usage_item ON usage(item);
PRAGMA user_version = 2;
COMMIT;";

/// Bir müşterinin katman alışkanlığı: hangi katman hangi işlem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerRule {
    pub layer: String,
    pub color: String,
    pub op: Op,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub contact: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    pub note: String,
    pub profile: Vec<LayerRule>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: i64,
    /// Parça no
    pub code: String,
    pub name: String,
    pub customer: Option<i64>,
    pub material: String,
    pub grade: String,
    pub thickness: f64,
    pub next_op: String,
    pub note: String,
    /// Son revizyon; [`list_items`] doldurur.
    pub revision: String,
    pub revisions: usize,
    pub shape: String,
    pub size: [f64; 2],
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer: Option<i64>,
    /// `2026-12-31`
    pub due: String,
    pub created: String,
    pub note: String,
    pub closed: bool,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub id: i64,
    pub item: Option<i64>,
    pub code: String,
    pub name: String,
    pub quantity: u32,
    pub note: String,
    /// Kesilen ve yayımlanıp kesilmeyi bekleyen adet; programlardan sayılır.
    pub cut: u32,
    pub released: u32,
}

/// Plaka veya artık.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stock {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub remnant: bool,
    pub material: String,
    pub grade: String,
    pub thickness: f64,
    pub width: f64,
    pub height: f64,
    pub count: u32,
    pub cost: Option<f64>,
    /// adet, m², kg…
    pub unit: String,
    pub location: String,
    pub shelf: String,
    pub heat: String,
    pub supplier: String,
    pub on_order: u32,
    pub note: String,
    pub outline: Vec<Point>,
    pub defects: Vec<Vec<Point>>,
    /// Artığın çıktığı plaka ve program.
    pub parent: String,
    pub program: Option<i64>,
    pub created: String,
    /// Yayımlanmış programların ayırdığı adet.
    pub reserved: u32,
}

impl Stock {
    pub fn area(&self) -> f64 {
        let gross = if self.outline.is_empty() { self.width * self.height } else { snp_geom::area(&self.outline).abs() };
        (gross - self.defects.iter().map(|d| snp_geom::area(d).abs()).sum::<f64>()).max(0.0)
    }

    pub fn free(&self) -> u32 {
        self.count.saturating_sub(self.reserved)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Program {
    pub id: i64,
    pub number: String,
    pub project: String,
    pub state: String,
    pub stock: Option<i64>,
    pub released: String,
    pub cut: Option<String>,
    /// Keseceği makine; boşsa seçili olan. `rank`: elle verilen sırası.
    pub machine: Option<i64>,
    pub rank: Option<i64>,
    pub doc: ProgramDoc,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgramDoc {
    pub project: String,
    pub plate: String,
    pub code: String,
    pub heat: String,
    pub material: String,
    pub grade: String,
    pub thickness: f64,
    pub density: f64,
    pub width: f64,
    pub height: f64,
    /// Plaka, yerleşen parçalar ve ayrılan artıklar (mm²).
    pub area: f64,
    pub placed: f64,
    pub remnant: f64,
    pub cost: Option<f64>,
    pub parts: Vec<ProgramPart>,
    /// Kesimde oluşan artık stok kayıtları.
    pub remnants: Vec<i64>,
    /// Her makinedeki kesim süresi ve maliyeti; çıkabilecek artıklar. Yayımlarken hesaplanır.
    pub times: Vec<Took>,
    pub rests: Vec<Offer>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgramPart {
    /// Projedeki parça numarası; 1.2'den önce yayımlananlarda 0.
    pub part: u32,
    pub name: String,
    pub code: String,
    pub order: String,
    pub customer: String,
    pub line: Option<i64>,
    pub item: Option<i64>,
    pub quantity: u32,
    /// Bir parçanın alanı (mm²); 1.3'ten önce yayımlananlarda 0.
    pub area: f64,
}

pub fn now(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT strftime('%Y-%m-%d %H:%M', 'now', 'localtime')", [], |r| r.get(0))?)
}

pub fn today(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?)
}

/// Sıradaki numara: `A-0001`.
pub fn next(db: &Connection, name: &str, prefix: &str) -> Result<String> {
    let n: i64 = db.query_row("INSERT INTO counter VALUES (?1, 1) ON CONFLICT(name) DO UPDATE SET value = value + 1 RETURNING value", [name], |r| r.get(0))?;
    Ok(format!("{prefix}{n:04}"))
}

fn read<T: DeserializeOwned>(json: &str) -> Result<T> {
    Ok(serde_json::from_str(json)?)
}

pub fn rows<T>(db: &Connection, sql: &str, args: impl rusqlite::Params, f: impl Fn(&rusqlite::Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
    let mut q = db.prepare_cached(sql)?;
    let out = q.query_map(args, |r| f(r))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(out)
}

/// `id` 0 ise yeni kayıt; kaydın numarası döner.
pub(crate) fn put<T: Serialize>(db: &Connection, table: &str, id: i64, value: &T) -> Result<i64> {
    let json = serde_json::to_string(value)?;
    if id == 0 {
        db.execute(&format!("INSERT INTO {table}(json) VALUES (?1)"), [json])?;
        return Ok(db.last_insert_rowid());
    }
    ensure!(db.execute(&format!("UPDATE {table} SET json = ?2 WHERE id = ?1"), params![id, json])? == 1, fail(Code::NotFound, &[]));
    Ok(id)
}

fn text(s: &mut String) -> Result<()> {
    *s = s.trim().chars().take(200).collect();
    ensure!(!s.is_empty(), fail(Code::NameNeeded, &[]));
    Ok(())
}

pub fn customers(db: &Connection) -> Result<Vec<Customer>> {
    let list = rows(db, "SELECT id, json FROM customer", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = list.into_iter().map(|(id, j)| Ok(Customer { id, ..read(&j)? })).collect::<Result<Vec<_>>>()?;
    out.sort_by_key(|c| c.name.to_lowercase());
    Ok(out)
}

pub fn customer(db: &Connection, id: i64) -> Result<Option<Customer>> {
    let json: Option<String> = db.query_row("SELECT json FROM customer WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    json.map(|j| Ok(Customer { id, ..read(&j)? })).transpose()
}

/// Dosyadaki katman seçimlerini müşterinin alışkanlığı olarak saklar.
pub fn learn(db: &Connection, id: i64, rules: Vec<LayerRule>) -> Result<()> {
    let Some(mut c) = customer(db, id)? else { return Ok(()) };
    for r in rules {
        c.profile.retain(|o| (&o.layer, &o.color) != (&r.layer, &r.color));
        c.profile.push(r);
    }
    put(db, "customer", id, &c).map(drop)
}

pub fn stocks(db: &Connection) -> Result<Vec<Stock>> {
    let sql = "SELECT s.id, s.code, s.count, s.json, (SELECT count(*) FROM program p WHERE p.stock = s.id AND p.state = 'released') FROM stock s";
    let list = rows(db, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, u32>(2)?, r.get::<_, String>(3)?, r.get::<_, u32>(4)?)))?;
    let mut out = list.into_iter().map(|(id, code, count, j, reserved)| Ok(Stock { id, code, count, reserved, ..read(&j)? })).collect::<Result<Vec<_>>>()?;
    out.sort_by(|a, b| {
        let key = |s: &Stock| (s.material.to_lowercase(), (s.thickness * 1000.0) as i64, !s.remnant, s.code.clone());
        key(a).cmp(&key(b))
    });
    Ok(out)
}

pub fn put_stock(db: &Connection, s: &mut Stock) -> Result<()> {
    for v in [s.width, s.height] {
        ensure!(v.is_finite() && (1.0..=100_000.0).contains(&v), fail(Code::BadNumber, &[&v]));
    }
    ensure!(s.thickness.is_finite() && (0.0..=1000.0).contains(&s.thickness), fail(Code::BadNumber, &[&s.thickness]));
    ensure!(s.cost.is_none_or(|c| c.is_finite() && c >= 0.0), fail(Code::BadNumber, &[&s.cost.unwrap_or(0.0)]));
    s.code = s.code.trim().to_string();
    while s.code.is_empty() {
        let code = if s.remnant { next(db, "remnant", "A-")? } else { next(db, "sheet", "P-")? };
        let taken: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM stock WHERE code = ?1)", [&code], |r| r.get(0))?;
        s.code = if taken { String::new() } else { code };
    }
    if s.created.is_empty() {
        s.created = today(db)?;
    }
    let taken: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM stock WHERE code = ?1 AND id <> ?2)", params![s.code, s.id], |r| r.get(0))?;
    ensure!(!taken, fail(Code::Taken, &[&s.code]));
    let json = serde_json::to_string(&s)?;
    if s.id == 0 {
        db.execute("INSERT INTO stock(code, count, json) VALUES (?1, ?2, ?3)", params![s.code, s.count, json])?;
        s.id = db.last_insert_rowid();
    } else {
        let n = db.execute("UPDATE stock SET code = ?2, count = ?3, json = ?4 WHERE id = ?1", params![s.id, s.code, s.count, json])?;
        ensure!(n == 1, fail(Code::NotFound, &[]));
    }
    Ok(())
}

pub fn list_items(db: &Connection) -> Result<Vec<Item>> {
    let sql = "SELECT i.id, i.json, r.revision, r.shape_key, json_extract(r.shape, '$.size[0]'), json_extract(r.shape, '$.size[1]'),
        (SELECT count(*) FROM item_rev x WHERE x.item = i.id)
        FROM item i JOIN item_rev r ON r.id = (SELECT max(id) FROM item_rev x WHERE x.item = i.id)";
    let list = rows(db, sql, [], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            [r.get::<_, f64>(4)?, r.get::<_, f64>(5)?],
            r.get::<_, u32>(6)? as usize,
        ))
    })?;
    let mut out = list
        .into_iter()
        .map(|(id, j, revision, shape, size, revisions)| Ok(Item { id, revision, shape, size, revisions, ..read(&j)? }))
        .collect::<Result<Vec<_>>>()?;
    out.sort_by_key(|i| (i.code.to_lowercase(), i.name.to_lowercase()));
    Ok(out)
}

/// Kütüphanedeki parçanın son revizyonu: kaynak dosyası ve şekliyle.
pub struct Latest {
    pub item: Item,
    pub file: File,
    pub key: String,
    pub shape: Shape,
    pub data: Vec<u8>,
}

pub fn latest(db: &Connection, id: i64) -> Result<Latest> {
    let row = db
        .query_row(
            "SELECT i.json, r.revision, r.file, r.shape_key, r.shape, r.data FROM item i JOIN item_rev r ON r.item = i.id WHERE i.id = ?1 ORDER BY r.id DESC LIMIT 1",
            [id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, Vec<u8>>(5)?)),
        )
        .optional()?
        .ok_or_else(|| fail(Code::NotFound, &[]))?;
    let (json, revision, file, key, shape, data) = row;
    let shape: Shape = read(&shape)?;
    Ok(Latest { item: Item { id, revision, shape: key.clone(), size: shape.size, ..read(&json)? }, file: read(&file)?, key, shape, data })
}

/// Son revizyonun adı ve şekli; parça güncel mi diye bakılır.
pub fn revision(db: &Connection, id: i64) -> Result<Option<(String, String)>> {
    Ok(db
        .prepare_cached("SELECT revision, shape_key FROM item_rev WHERE item = ?1 ORDER BY id DESC LIMIT 1")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?)
}

/// A, B, … Z, AA; sayı kullanan firmada 1, 2, 3.
fn following(revision: &str) -> String {
    if let Ok(n) = revision.parse::<u32>() {
        return (n + 1).to_string();
    }
    let mut chars: Vec<u8> = revision.bytes().filter(u8::is_ascii_uppercase).collect();
    for i in (0..chars.len()).rev() {
        if chars[i] < b'Z' {
            chars[i] += 1;
            return String::from_utf8_lossy(&chars).into_owned();
        }
        chars[i] = b'A';
    }
    format!("A{}", String::from_utf8_lossy(&chars))
}

/// Parçayı kütüphaneye yazar; şekli değiştiyse yeni revizyon açar. (kimlik, revizyon) döner.
pub fn put_item(db: &Connection, item: &mut Item, file: &File, key: &str, shape: &Shape, data: &[u8]) -> Result<(i64, String)> {
    text(&mut item.name)?;
    let last = if item.id == 0 { None } else { revision(db, item.id)? };
    item.id = put(db, "item", if last.is_some() { item.id } else { 0 }, item)?;
    let revision = match last {
        Some((r, k)) if k == key => return Ok((item.id, r)),
        Some((r, _)) if item.revision.is_empty() || item.revision == r => following(&r),
        _ if item.revision.is_empty() => "A".into(),
        _ => item.revision.clone(),
    };
    db.execute(
        "INSERT INTO item_rev(item, revision, at, file, shape_key, shape, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![item.id, revision, now(db)?, serde_json::to_string(file)?, key, serde_json::to_string(shape)?, data],
    )
    .map_err(|e| anyhow!(e).context(fail(Code::Taken, &[&revision])))?;
    Ok((item.id, revision))
}

pub fn orders(db: &Connection) -> Result<Vec<Order>> {
    let list = rows(db, "SELECT id, number, json FROM orders", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    let sql = "SELECT l.id, l.json,
        (SELECT total(quantity) FROM program_part x JOIN program p ON p.id = x.program WHERE x.line = l.id AND p.state = 'cut')
            - (SELECT total(quantity) FROM scrap x JOIN program p ON p.id = x.program WHERE x.line = l.id AND p.state = 'cut'),
        (SELECT total(quantity) FROM program_part x JOIN program p ON p.id = x.program WHERE x.line = l.id AND p.state = 'released')
            - (SELECT total(quantity) FROM scrap x JOIN program p ON p.id = x.program WHERE x.line = l.id AND p.state = 'released')
        FROM line l WHERE l.orders = ?1 ORDER BY l.id";
    let mut out = vec![];
    for (id, number, json) in list {
        let lines = rows(db, sql, [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, f64>(3)?)))?;
        let lines =
            lines.into_iter().map(|(id, j, cut, released)| Ok(Line { id, cut: cut as u32, released: released as u32, ..read(&j)? })).collect::<Result<_>>()?;
        out.push(Order { id, number, lines, ..read(&json)? });
    }
    // Açık olanlar önde, termini yakın olan üstte.
    out.sort_by_key(|o| (o.closed, o.due.is_empty(), o.due.clone(), o.number.clone()));
    Ok(out)
}

pub fn put_order(db: &Connection, o: &mut Order) -> Result<()> {
    o.number = o.number.trim().to_string();
    while o.number.is_empty() {
        let n = next(db, "order", "S-")?;
        let taken: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM orders WHERE number = ?1)", [&n], |r| r.get(0))?;
        o.number = if taken { String::new() } else { n };
    }
    if o.created.is_empty() {
        o.created = today(db)?;
    }
    let taken: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM orders WHERE number = ?1 AND id <> ?2)", params![o.number, o.id], |r| r.get(0))?;
    ensure!(!taken, fail(Code::Taken, &[&o.number]));
    let json = serde_json::to_string(&Order { lines: vec![], ..o.clone() })?;
    if o.id == 0 {
        db.execute("INSERT INTO orders(number, json) VALUES (?1, ?2)", [&o.number, &json])?;
        o.id = db.last_insert_rowid();
    } else {
        ensure!(db.execute("UPDATE orders SET number = ?2, json = ?3 WHERE id = ?1", params![o.id, o.number, json])? == 1, fail(Code::NotFound, &[]));
    }
    let keep: Vec<i64> = o.lines.iter().map(|l| l.id).filter(|id| *id != 0).collect();
    for old in rows(db, "SELECT id FROM line WHERE orders = ?1", [o.id], |r| r.get::<_, i64>(0))? {
        if !keep.contains(&old) {
            let used: i64 = db.query_row("SELECT count(*) FROM program_part WHERE line = ?1", [old], |r| r.get(0))?;
            ensure!(used == 0, fail(Code::InUse, &[&o.number, &used]));
            db.execute("DELETE FROM line WHERE id = ?1", [old])?;
        }
    }
    for l in &mut o.lines {
        text(&mut l.name)?;
        ensure!((1..=1_000_000).contains(&l.quantity), fail(Code::BadNumber, &[&l.quantity]));
        let json = serde_json::to_string(&l)?;
        if l.id == 0 {
            db.execute("INSERT INTO line(orders, item, json) VALUES (?1, ?2, ?3)", params![o.id, l.item, json])?;
            l.id = db.last_insert_rowid();
        } else {
            db.execute("UPDATE line SET item = ?2, json = ?3 WHERE id = ?1 AND orders = ?4", params![l.id, l.item, json, o.id])?;
        }
    }
    Ok(())
}

pub fn programs(db: &Connection) -> Result<Vec<Program>> {
    pick(db, "ORDER BY id DESC", [])
}

pub fn pick(db: &Connection, rest: &str, args: impl rusqlite::Params) -> Result<Vec<Program>> {
    let sql = format!("SELECT id, number, project, state, stock, released, cut, machine, rank, json FROM program {rest}");
    let list = rows(db, &sql, args, |r| {
        let p = Program {
            id: r.get(0)?,
            number: r.get(1)?,
            project: r.get(2)?,
            state: r.get(3)?,
            stock: r.get(4)?,
            released: r.get(5)?,
            cut: r.get(6)?,
            machine: r.get(7)?,
            rank: r.get(8)?,
            ..Default::default()
        };
        Ok((p, r.get::<_, String>(9)?))
    })?;
    list.into_iter().map(|(p, j)| Ok(Program { doc: read(&j)?, ..p })).collect()
}

/// Plakayı ayırır ve programı açar; boşta plaka yoksa hata.
pub fn release(db: &Connection, project: &str, stock: Option<i64>, doc: &ProgramDoc) -> Result<(i64, String)> {
    if let Some(id) = stock {
        let free: i64 = db
            .query_row("SELECT count - (SELECT count(*) FROM program WHERE stock = ?1 AND state = 'released') FROM stock WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        ensure!(free > 0, fail(Code::NoStock, &[&if doc.code.is_empty() { &doc.plate } else { &doc.code }]));
    }
    let number = next(db, "program", "N-")?;
    db.execute(
        "INSERT INTO program(number, project, state, stock, released, json) VALUES (?1, ?2, 'released', ?3, ?4, ?5)",
        params![number, project, stock, now(db)?, serde_json::to_string(doc)?],
    )?;
    let id = db.last_insert_rowid();
    for p in &doc.parts {
        db.execute("INSERT INTO program_part VALUES (?1, ?2, ?3, ?4)", params![id, p.line, p.item, p.quantity])?;
    }
    erp::released(db, id)?;
    Ok((id, number))
}

pub fn program(db: &Connection, id: i64) -> Result<Option<Program>> {
    Ok(pick(db, "WHERE id = ?1", [id])?.pop())
}

/// Programın bilgilerini yeniler; durumu değişmez.
pub fn redoc(db: &Connection, id: i64, doc: &ProgramDoc) -> Result<()> {
    db.execute("UPDATE program SET json = ?2 WHERE id = ?1", params![id, serde_json::to_string(doc)?])?;
    Ok(())
}

/// Kesilen plakadan ayrılan artığın stok kaydı.
pub fn remnant(doc: &ProgramDoc, rest: Rest) -> Stock {
    // Dış hattın iç boşlukları kusur sayılır.
    let (outline, defects) = rest.outline.into_iter().next().map_or((vec![], vec![]), |g| (g.outer, g.holes));
    Stock {
        name: format!("{:.0} × {:.0}", rest.width, rest.height),
        material: doc.material.clone(),
        grade: doc.grade.clone(),
        thickness: doc.thickness,
        width: rest.width,
        height: rest.height,
        outline,
        defects,
        ..Default::default()
    }
}

/// "Kesildi": stok düşer, artıklar stoğa girer. Kaydedilen artıklar döner.
pub fn cut(db: &Connection, id: i64, remnants: Vec<Stock>) -> Result<Vec<Stock>> {
    let p = program(db, id)?.filter(|p| p.state == "released").ok_or_else(|| fail(Code::NotFound, &[]))?;
    if let Some(stock) = p.stock {
        ensure!(db.execute("UPDATE stock SET count = count - 1 WHERE id = ?1 AND count > 0", [stock])? == 1, fail(Code::NoStock, &[&p.doc.code]));
    }
    let mut doc = p.doc;
    let mut out = vec![];
    for r in remnants {
        let mut r = Stock { id: 0, remnant: true, count: 1, program: Some(id), parent: doc.code.clone(), heat: doc.heat.clone(), ..r };
        put_stock(db, &mut r)?;
        doc.remnants.push(r.id);
        doc.remnant += r.area();
        out.push(r);
    }
    db.execute("UPDATE program SET state = 'cut', cut = ?2, json = ?3 WHERE id = ?1", params![id, now(db)?, serde_json::to_string(&doc)?])?;
    floor::close(db, id)?;
    erp::cut(db, id)?;
    Ok(out)
}

/// Kesimi geri alır; oluşan artıklar kullanılmadıysa silinir, plaka stoğa döner.
pub fn uncut(db: &Connection, id: i64) -> Result<()> {
    let p = program(db, id)?.filter(|p| p.state == "cut").ok_or_else(|| fail(Code::NotFound, &[]))?;
    erp::undone(db, id)?;
    let mut doc = p.doc;
    let all = stocks(db)?;
    for r in std::mem::take(&mut doc.remnants) {
        let used: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM program WHERE stock = ?1)", [r], |x| x.get(0))?;
        let own = all.iter().find(|s| s.id == r);
        ensure!(own.is_some_and(|s| s.count == 1) && !used, fail(Code::RemnantUsed, &[&own.map_or("?", |s| s.code.as_str())]));
        db.execute("DELETE FROM stock WHERE id = ?1", [r])?;
    }
    doc.remnant = 0.0;
    if let Some(stock) = p.stock {
        db.execute("UPDATE stock SET count = count + 1 WHERE id = ?1", [stock])?;
    }
    db.execute("UPDATE program SET state = 'released', cut = NULL, json = ?2 WHERE id = ?1", params![id, serde_json::to_string(&doc)?])?;
    floor::forget(db, id)
}

/// Yayımı geri alır: ayrılan plaka boşa çıkar.
pub fn cancel(db: &Connection, id: i64) -> Result<()> {
    floor::free(db, id)?;
    erp::cancelled(db, id)?;
    ensure!(db.execute("DELETE FROM program WHERE id = ?1 AND state = 'released'", [id])? == 1, fail(Code::SheetLocked, &[]));
    // Bırakılan programın bekleyen gönderimi de düşer.
    db.execute("UPDATE delivery SET state = 'cancelled' WHERE program = ?1 AND state IN ('waiting', 'failed')", [id])?;
    crate::kept::sweep(db)
}

/// Projenin kullandığı kütüphane parçaları; revizyon değişince etkilenen projeler buradan bulunur.
pub fn track(db: &Connection, project: &str, path: &str, name: &str, items: &[(i64, String)]) -> Result<()> {
    db.execute("DELETE FROM usage WHERE project = ?1 OR path = ?2", [project, path])?;
    for (item, revision) in items {
        db.execute("INSERT INTO usage VALUES (?1, ?2, ?3, ?4, ?5)", params![project, path, name, item, revision])?;
    }
    Ok(())
}

/// Malzeme, fire ve sipariş özetleri; sayılar mm², adet ve para birimidir.
pub fn summary(db: &Connection) -> Result<Value> {
    let mut stock: Vec<Value> = vec![];
    let mut groups: std::collections::BTreeMap<(String, String, i64), [f64; 6]> = Default::default();
    for s in stocks(db)? {
        let g = groups.entry((s.material.clone(), s.grade.clone(), (s.thickness * 1000.0).round() as i64)).or_default();
        let n = f64::from(s.count);
        g[if s.remnant { 1 } else { 0 }] += n;
        g[if s.remnant { 3 } else { 2 }] += n * s.area();
        g[4] += n * s.cost.unwrap_or(0.0);
        g[5] += f64::from(s.reserved);
    }
    for ((material, grade, t), g) in groups {
        stock.push(json!({ "material": material, "grade": grade, "thickness": t as f64 / 1000.0, "sheets": g[0], "remnants": g[1], "sheet_area": g[2], "remnant_area": g[3], "value": g[4], "reserved": g[5] }));
    }
    let mut waste: std::collections::BTreeMap<(String, String, i64), [f64; 6]> = Default::default();
    for p in programs(db)?.into_iter().filter(|p| p.state == "cut") {
        let month = p.cut.unwrap_or_default().chars().take(7).collect();
        let w = waste.entry((month, p.doc.material, (p.doc.thickness * 1000.0).round() as i64)).or_default();
        let scrap = (p.doc.area - p.doc.placed - p.doc.remnant).max(0.0);
        for (a, b) in w.iter_mut().zip([1.0, p.doc.area, p.doc.placed, p.doc.remnant, scrap, scrap * p.doc.thickness * p.doc.density / 1e6]) {
            *a += b;
        }
    }
    let waste: Vec<_> = waste
        .into_iter()
        .rev()
        .map(|((month, material, t), w)| json!({ "month": month, "material": material, "thickness": t as f64 / 1000.0, "sheets": w[0], "area": w[1], "placed": w[2], "remnant": w[3], "scrap": w[4], "scrap_kg": w[5] }))
        .collect();
    Ok(json!({ "stock": stock, "waste": waste }))
}

/// `shop.…` komutları. Değiştiren her komut ilgili listeyi yeniden döndürür.
pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    let guard = lock(&app.0.db);
    let db = guard.sql();
    let removed = |table: &str, id: i64| -> Result<()> {
        ensure!(db.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])? == 1, fail(Code::NotFound, &[]));
        Ok(())
    };
    let count = |sql: &str, id: i64| -> Result<i64> { Ok(db.query_row(sql, [id], |r| r.get(0))?) };
    let tx = db.unchecked_transaction()?;
    let list = |what: &str| -> Result<Value> {
        Ok(match what {
            "customer" => serde_json::to_value(customers(db)?)?,
            "item" => {
                let uses = rows(db, "SELECT item, path, name, revision FROM usage", [], |r| {
                    Ok(
                        json!({ "item": r.get::<_, i64>(0)?, "path": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "revision": r.get::<_, String>(3)? }),
                    )
                })?;
                json!({ "items": list_items(db)?, "uses": uses })
            }
            "order" => serde_json::to_value(orders(db)?)?,
            "program" => serde_json::to_value(programs(db)?)?,
            _ => serde_json::to_value(stocks(db)?)?,
        })
    };
    let out = match name {
        "shop.customers" => list("customer")?,
        "shop.customer.set" => {
            let mut c: Customer = arg(a, "customer")?;
            text(&mut c.name)?;
            let id = put(db, "customer", c.id, &c)?;
            json!({ "id": id, "list": list("customer")? })
        }
        "shop.customer.remove" => {
            let id = arg(a, "id")?;
            let used = count("SELECT count(*) FROM orders WHERE json_extract(json, '$.customer') = ?1", id)?;
            ensure!(used == 0, fail(Code::InUse, &[&customer(db, id)?.unwrap_or_default().name, &used]));
            removed("customer", id)?;
            list("customer")?
        }
        "shop.items" => list("item")?,
        "shop.item.set" => {
            let mut i: Item = arg(a, "item")?;
            text(&mut i.name)?;
            ensure!(i.id != 0, fail(Code::NotFound, &[]));
            put(db, "item", i.id, &i)?;
            list("item")?
        }
        "shop.item.revisions" => {
            let id: i64 = arg(a, "id")?;
            let list = rows(db, "SELECT revision, at, shape_key, json_extract(file, '$.name') FROM item_rev WHERE item = ?1 ORDER BY id DESC", [id], |r| {
                Ok(json!({ "revision": r.get::<_, String>(0)?, "at": r.get::<_, String>(1)?, "shape": r.get::<_, String>(2)?, "file": r.get::<_, String>(3)? }))
            })?;
            Value::from(list)
        }
        "shop.item.remove" => {
            let id = arg(a, "id")?;
            let used = count("SELECT count(*) FROM line WHERE item = ?1", id)?;
            ensure!(used == 0, fail(Code::InUse, &[&latest(db, id)?.item.name, &used]));
            removed("item", id)?;
            list("item")?
        }
        // Çizim listesi projedeki gibi: anahtar → çokgenler.
        "shop.shapes" => {
            let keys: Vec<String> = arg(a, "keys")?;
            let mut out = serde_json::Map::new();
            for k in keys {
                let json: Option<String> = db.query_row("SELECT shape FROM item_rev WHERE shape_key = ?1 LIMIT 1", [&k], |r| r.get(0)).optional()?;
                if let Some(j) = json {
                    out.insert(k, crate::drawing(&read(&j)?));
                }
            }
            out.into()
        }
        "shop.orders" => list("order")?,
        "shop.order.set" => {
            let mut o: Order = arg(a, "order")?;
            erp::guard_order(db, &o)?;
            put_order(db, &mut o)?;
            json!({ "id": o.id, "list": list("order")? })
        }
        "shop.order.remove" => {
            let id = arg(a, "id")?;
            erp::guard_remove(db, "order", id)?;
            let used = count("SELECT count(*) FROM program_part WHERE line IN (SELECT id FROM line WHERE orders = ?1)", id)?;
            ensure!(used == 0, fail(Code::InUse, &[&orders(db)?.into_iter().find(|o| o.id == id).unwrap_or_default().number, &used]));
            removed("orders", id)?;
            list("order")?
        }
        "shop.stocks" => list("stock")?,
        "shop.stock.set" => {
            let mut s: Stock = arg(a, "stock")?;
            erp::guard_stock(db, &s)?;
            put_stock(db, &mut s)?;
            json!({ "id": s.id, "list": list("stock")? })
        }
        "shop.stock.remove" => {
            let id = arg(a, "id")?;
            erp::guard_remove(db, "stock", id)?;
            let used = count("SELECT count(*) FROM program WHERE stock = ?1 AND state = 'released'", id)?;
            ensure!(used == 0, fail(Code::InUse, &[&stocks(db)?.into_iter().find(|s| s.id == id).unwrap_or_default().code, &used]));
            removed("stock", id)?;
            list("stock")?
        }
        "shop.programs" => list("program")?,
        "shop.program.cancel" => {
            cancel(db, arg(a, "id")?)?;
            list("program")?
        }
        // Proje kapalıyken de kesildi denebilir; artık, projeyi açıp kesince seçilir.
        "shop.program.cut" => {
            cut(db, arg(a, "id")?, vec![])?;
            list("program")?
        }
        "shop.program.uncut" => {
            uncut(db, arg(a, "id")?)?;
            list("program")?
        }
        // Yayımlandığı günkü çizim veya resim; proje kapalıyken de verilir.
        "shop.program.file" => {
            let bytes = crate::kept::plain(db, arg(a, "id")?, &arg::<String>(a, "kind")?)?.ok_or_else(|| fail(Code::NotFound, &[]))?;
            json!({ "data": BASE64.encode(bytes) })
        }
        "shop.program.files" => crate::kept::list(db, arg(a, "id")?)?,
        "shop.summary" => summary(db)?,
        _ => return Err(anyhow!("bilinmeyen komut: {name}")),
    };
    tx.commit()?;
    Ok(out)
}
