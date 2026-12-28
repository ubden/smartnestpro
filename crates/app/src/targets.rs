//! Makine olmayan hedefler: ortak, ofis klasörü ve etiket yazıcısı.
use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_host::WEB;
use snp_link::{Link, vault};

use crate::{
    App, arg, lock,
    messages::{Code, fail},
    package::Contents,
    send::{self, At, Place},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Use {
    /// Üretim paketi alır: ortak, fasoncu, ofis klasörü.
    #[default]
    Partner,
    /// ZPL etiket yazıcısı.
    Printer,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub id: i64,
    pub name: String,
    #[serde(rename = "use")]
    pub kind: Use,
    pub link: Link,
    /// E-posta taslağının alıcısı.
    pub mail: String,
    pub contents: Contents,
    /// ZIP parolasının kasadaki adı.
    pub lock: String,
    /// Paket firmanın anahtarıyla imzalanır.
    pub sign: bool,
}

pub fn get(db: &Connection, id: i64) -> Result<Target> {
    let json: Option<String> = db.query_row("SELECT json FROM target WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    Ok(Target { id, ..serde_json::from_str(&json.ok_or_else(|| fail(Code::NotFound, &[]))?)? })
}

fn all(db: &Connection) -> Result<Vec<Target>> {
    let ids = db.prepare("SELECT id FROM target ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
    ids.into_iter().map(|id| get(db, id)).collect()
}

/// `target.…`: her komut listeyi yeniden döndürür.
pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    ensure!(!WEB, fail(Code::DesktopOnly, &[]));
    let mut forgets = false;
    let mut saved = None;
    let mut wake = false;
    match name {
        "target.list" => {}
        "target.set" => {
            let mut t: Target = arg(a, "target")?;
            t.name = t.name.trim().chars().take(60).collect();
            t.mail = t.mail.trim().chars().take(200).collect();
            ensure!(!t.name.is_empty(), fail(Code::NameNeeded, &[]));
            let old = if t.id == 0 { Target::default() } else { get(lock(&app.0.db).sql(), t.id)? };
            // Kasa kullanıcıya soru sorabilir; veritabanı o sırada kilitli değildir.
            let link = send::secret(&old.link, &mut t.link, a);
            let (key, zip) = send::hide(&old.lock, a.get("zip_password").and_then(Value::as_str));
            (t.lock, forgets) = (key, link || zip);
            let db = lock(&app.0.db);
            let json = serde_json::to_string(&t)?;
            if t.id == 0 {
                db.sql().execute("INSERT INTO target(json) VALUES (?1)", [json])?;
                t.id = db.sql().last_insert_rowid();
            } else {
                db.sql().execute("UPDATE target SET json = ?2 WHERE id = ?1", params![t.id, json])?;
            }
            saved = Some(t.id);
            wake = old.id != 0 && old.link != t.link;
        }
        "target.remove" => {
            let id = arg(a, "id")?;
            let t = {
                let db = lock(&app.0.db);
                let t = get(db.sql(), id)?;
                let used = send::waiting(db.sql(), Place { at: At::Target, id })?;
                ensure!(used == 0, fail(Code::InUse, &[&t.name, &used]));
                db.sql().execute("DELETE FROM target WHERE id = ?1", [id])?;
                t
            };
            vault::remove(&t.link.secret);
            vault::remove(&t.lock);
        }
        _ => return Err(anyhow!("bilinmeyen komut: {name}")),
    }
    if let Some(id) = saved.filter(|_| wake) {
        send::wake(app, Place { at: At::Target, id })?;
    }
    Ok(json!({ "targets": all(lock(&app.0.db).sql())?, "forgets": forgets, "id": saved }))
}
