//! Atölye ekranının ayarları, bağlanan cihazlar ve rolleri. Ağ tarafı [`crate::panel`]dedir.
//!
//! Kapalı gelir. Cihaz, bilgisayarda onaylanmadan hiçbir şey göremez; onaylı cihazın anahtarı
//! istendiği an geri alınır. Veritabanında anahtarın kendisi değil, özeti durur.
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
};

use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_export::code::{self, Matrix};
use snp_host::WEB;

use crate::{
    App, arg,
    floor::{self, Shift},
    kept, lock,
    messages::{Code, fail},
    panel, shop, watch,
};

/// Eşleştirme kodu ve onay bekleyen istek bu kadar sn geçerlidir.
const OPEN: i64 = 600;
const ASK: i64 = 300;
/// Bu kadar yanlış koddan sonra eşleştirme kapanır.
const TRIES: u32 = 10;
/// Okurken karışan harfler yoktur (Crockford).
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub on: bool,
    pub port: u16,
    /// Kullanıcının seçtiği adres; boşsa program bulur.
    pub host: String,
    /// Kesim kayıtlarının saklanma süresi; 0: hep.
    pub months: u32,
    pub shift: Option<Shift>,
}

impl Default for Board {
    fn default() -> Self {
        Self { on: false, port: 7443, host: String::new(), months: 24, shift: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Yalnız panoyu görür.
    Viewer,
    /// Kesim kaydı da girer.
    Operator,
}

impl Role {
    fn text(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Operator => "operator",
        }
    }
}

struct Open {
    code: String,
    role: Role,
    until: i64,
    tries: u32,
}

struct Ask {
    id: u32,
    /// Yalnız isteyen cihazın bildiği anahtar.
    secret: String,
    /// İki ekranda da görünür; aynıysa onaylanan cihaz eldekidir.
    number: String,
    name: String,
    role: Role,
    peer: String,
    at: i64,
    /// Bilgisayardaki yanıt.
    answer: Option<bool>,
}

#[derive(Default)]
struct Pairing {
    open: Option<Open>,
    asks: Vec<Ask>,
    last: u32,
}

/// Program açıkken bellekte duranlar.
#[derive(Default)]
pub struct Live {
    pub panel: Mutex<panel::Panel>,
    pairing: Mutex<Pairing>,
    revision: AtomicU64,
    /// Telefondan veya makineden kayıt geldi; açık proje eşitlenmeli.
    pub dirty: AtomicBool,
    cleaned: AtomicI64,
}

impl Live {
    pub fn changed(&self) {
        self.revision.fetch_add(1, Ordering::AcqRel);
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
}

/// Operatörün işlemi; bilgisayardan da telefondan da aynı yoldan geçer.
pub fn act(app: &App, what: &str, a: &Value) -> Result<Value> {
    // Makine bu programı kesmeye çoktan başlamışsa başlangıç, düğmeye basılan an değil o andır.
    let begun = if what == "start" { watch::begun(app, arg(a, "program")?, arg(a, "machine")?)? } else { None };
    let out = {
        let db = lock(&app.0.db);
        let tx = db.sql().unchecked_transaction()?;
        let out = match begun {
            Some((from, seen)) => watch::begin(&db, arg(a, "program")?, arg(a, "machine")?, from, seen)?,
            None => floor::act(&db, what, a, floor::clock())?,
        };
        tx.commit()?;
        out
    };
    app.0.board.dirty.store(true, Ordering::Release);
    app.0.board.changed();
    Ok(out)
}

/// Arka planda birkaç saniyede bir: açık projeyi eşitler, sunucuyu ayakta tutar, eskiyeni siler.
pub fn tick(app: &App) -> Result<()> {
    let (live, t) = (&app.0.board, floor::clock());
    if live.dirty.swap(false, Ordering::AcqRel) {
        app.reconcile()?;
        live.changed();
    }
    if t - live.cleaned.load(Ordering::Acquire) > 86_400 {
        live.cleaned.store(t, Ordering::Release);
        let db = lock(&app.0.db);
        floor::clean(db.sql(), db.get::<Board>("board").months, t)?;
    }
    panel::keep(app, t);
    Ok(())
}

pub fn view(app: &App) -> Result<Value> {
    let t = floor::clock();
    let mut out = watch::floor(app, t)?;
    let (own, devices) = {
        let db = lock(&app.0.db);
        (db.get::<Board>("board"), devices(db.sql())?)
    };
    let mut p = lock(&app.0.board.pairing);
    p.tidy(t);
    let asks: Vec<_> = p
        .asks
        .iter()
        .filter(|a| a.answer.is_none())
        .map(|a| json!({ "id": a.id, "number": a.number, "name": a.name, "role": a.role, "peer": a.peer }))
        .collect();
    let status = panel::status(app);
    let pair = p.open.as_ref().zip(status["link"].as_str()).map(|(o, link)| {
        let link = format!("{link}#e={}", o.code);
        json!({ "role": o.role, "code": format!("{}-{}", &o.code[..4], &o.code[4..]), "until": o.until, "link": link, "qr": code::qr(&link).ok().map(|m| drawn(&m)) })
    });
    out["revision"] = app.0.board.revision().into();
    out["board"] = json!({ "set": own, "status": status, "pair": pair, "asks": asks, "devices": devices });
    Ok(out)
}

/// Kodun koyu modülleri tek SVG yolu; kenarında okuyucunun aradığı boşluk vardır.
fn drawn(m: &Matrix) -> Value {
    use std::fmt::Write;
    let mut path = String::new();
    for (y, row) in m.dark.chunks(m.columns).enumerate() {
        for (x, _) in row.iter().enumerate().filter(|(_, d)| **d) {
            write!(path, "M{} {}h1v1h-1z", x + 4, y + 4).ok();
        }
    }
    json!({ "size": m.columns + 8, "path": path })
}

fn devices(db: &Connection) -> Result<Vec<Value>> {
    shop::rows(db, "SELECT id, name, role, created, seen FROM device ORDER BY id", [], |r| {
        Ok(
            json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "role": r.get::<_, String>(2)?, "created": r.get::<_, i64>(3)?, "seen": r.get::<_, i64>(4)? }),
        )
    })
}

fn clean(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    name.trim().chars().take(40).collect()
}

impl Pairing {
    fn tidy(&mut self, t: i64) {
        if self.open.as_ref().is_some_and(|o| o.until < t || o.tries >= TRIES) {
            self.open = None;
        }
        self.asks.retain(|a| a.at + ASK >= t);
    }
}

/// Telefonun gönderdiği kod. Doğruysa onay beklenir; kod ikinci kez kullanılamaz.
pub fn ask(app: &App, typed: &str, name: &str, peer: String) -> Option<Value> {
    let typed: String = typed
        .to_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| {
            if c == 'O' {
                '0'
            } else if "IL".contains(c) {
                '1'
            } else {
                c
            }
        })
        .collect();
    let mut p = lock(&app.0.board.pairing);
    p.tidy(floor::clock());
    let open = p.open.as_mut()?;
    // Karşılaştırma özet üzerinden: süre kodun ne kadarının tuttuğunu göstermez.
    if kept::sha(typed.as_bytes()) != kept::sha(open.code.as_bytes()) {
        open.tries += 1;
        return None;
    }
    let role = open.role;
    p.open = None;
    p.last += 1;
    let number = format!("{:04}", u16::from_le_bytes(panel::random()) % 10_000);
    let a = Ask { id: p.last, secret: hex(&panel::random::<16>()), number, name: clean(name), role, peer, at: floor::clock(), answer: None };
    let out = json!({ "ask": a.secret, "number": a.number });
    p.asks.push(a);
    drop(p);
    app.0.board.changed();
    Some(out)
}

/// Cihaz yanıtı bekliyor; onaylandıysa anahtarı bir kez verilir.
pub fn wait(app: &App, secret: &str) -> Result<(&'static str, Option<String>)> {
    let t = floor::clock();
    let mut p = lock(&app.0.board.pairing);
    p.tidy(t);
    let Some(i) = p.asks.iter().position(|a| a.secret == secret) else { return Ok(("gone", None)) };
    let Some(yes) = p.asks[i].answer else { return Ok(("wait", None)) };
    let a = p.asks.remove(i);
    drop(p);
    if !yes {
        return Ok(("no", None));
    }
    let token = hex(&panel::random::<32>());
    let db = lock(&app.0.db);
    db.sql().execute(
        "INSERT INTO device(key, name, role, created, seen) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![kept::sha(token.as_bytes()), a.name, a.role.text(), t],
    )?;
    drop(db);
    app.0.board.changed();
    Ok(("yes", Some(token)))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Anahtarın sahibi: kimliği, adı ve operatör olup olmadığı. Geri alınmışsa yok.
pub fn device(db: &Connection, token: &str) -> Result<Option<(i64, String, bool)>> {
    let sql = "SELECT id, name, role = 'operator', seen FROM device WHERE key = ?1";
    let found: Option<(i64, String, bool, i64)> =
        db.query_row(sql, [kept::sha(token.as_bytes())], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
    let t = floor::clock();
    if let Some((id, .., seen)) = &found
        && (t - seen).abs() >= 60
    {
        db.execute("UPDATE device SET seen = ?2 WHERE id = ?1", [*id, t])?;
    }
    Ok(found.map(|(id, name, operator, _)| (id, name, operator)))
}

pub fn remove(db: &Connection, id: i64) -> Result<()> {
    db.execute("DELETE FROM device WHERE id = ?1", [id])?;
    Ok(())
}

/// `board.…` komutları: sunucuyu açma, eşleştirme ve cihazlar. Yalnız bilgisayardan.
pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    ensure!(!WEB, fail(Code::DesktopOnly, &[]));
    let live = &app.0.board;
    match name {
        "board.poll" => {
            let asks = lock(&live.pairing).asks.iter().filter(|a| a.answer.is_none()).count();
            return Ok(json!({ "revision": live.revision(), "asks": asks }));
        }
        "board.set" => {
            let mut new: Board = arg(a, "board")?;
            new.host = new.host.trim().to_lowercase();
            ensure!(new.port > 0, fail(Code::BadNumber, &[&new.port]));
            ensure!(new.host.len() <= 253 && new.host.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)), fail(Code::BoardHost, &[&new.host]));
            ensure!(new.months <= 1200, fail(Code::BadNumber, &[&new.months]));
            ensure!(new.shift.as_ref().is_none_or(Shift::good), fail(Code::BoardShift, &[]));
            let old: Board = lock(&app.0.db).get("board");
            if (new.on, new.port, &new.host) != (old.on, old.port, &old.host) {
                *lock(&live.pairing) = Pairing::default();
                panel::stop(app);
                if let Err(e) = panel::start(app, &new) {
                    // Eski ayar çalışıyorduysa geri gelir.
                    panel::start(app, &old).ok();
                    return Err(e);
                }
            }
            lock(&app.0.db).set("board", &new)?;
        }
        "board.pair" => {
            let role = arg(a, "role")?;
            let code = panel::random::<8>().iter().map(|b| LETTERS[usize::from(b & 31)] as char).collect();
            lock(&live.pairing).open = Some(Open { code, role, until: floor::clock() + OPEN, tries: 0 });
        }
        "board.unpair" => lock(&live.pairing).open = None,
        "board.answer" => {
            let (id, yes): (u32, bool) = (arg(a, "ask")?, arg(a, "yes")?);
            let mut p = lock(&live.pairing);
            p.tidy(floor::clock());
            let ask = p.asks.iter_mut().find(|x| x.id == id).ok_or_else(|| fail(Code::PairGone, &[]))?;
            if let Some(role) = a.get("role").filter(|r| !r.is_null()) {
                ask.role = serde_json::from_value(role.clone())?;
            }
            if let Some(name) = a["name"].as_str() {
                ask.name = clean(name);
            }
            ask.answer = Some(yes);
        }
        "board.device" => {
            let (id, name, role): (i64, String, Role) = (arg(a, "id")?, arg(a, "name")?, arg(a, "role")?);
            lock(&app.0.db).sql().execute("UPDATE device SET name = ?2, role = ?3 WHERE id = ?1", params![id, clean(&name), role.text()])?;
        }
        "board.remove" => remove(lock(&app.0.db).sql(), arg(a, "id")?)?,
        // Windows Güvenlik Duvarı bağlantıyı engelliyor mu? Kurallar okunur, değiştirilmez.
        "board.wall" => return Ok(json!({ "blocked": panel::walled() })),
        "board.get" => {}
        _ => return Err(anyhow::anyhow!("bilinmeyen komut: {name}")),
    }
    live.changed();
    view(app)
}
