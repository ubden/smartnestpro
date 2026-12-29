//! Atölyedeki makineler. Seçili makinenin süreci, kesim kuralları ve post'u [`Settings`]
//! içindedir; öbürlerininki kendi kaydında bekler ve seçilince yer değiştirir.
use std::collections::BTreeMap;

use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_export::{Options, frame::Lang};
use snp_link::{Link, Naming, watch::Source};

use crate::{
    App, arg,
    cam::Cam,
    floor, lock,
    messages::{Code, fail},
    project::Nest,
    sectors, send,
    settings::{Db, Parked, Process, Settings},
    watch,
};

/// Tek makineli eski ayar 1 numaralı kayıt olur; değerleri `Settings` içinde kaldığından boş açılır.
pub const SCHEMA: &str = "BEGIN;
CREATE TABLE machine(id INTEGER PRIMARY KEY, json TEXT NOT NULL) STRICT;
INSERT INTO machine VALUES (1, '{}');
CREATE TABLE target(id INTEGER PRIMARY KEY, json TEXT NOT NULL) STRICT;
CREATE TABLE blob(sha TEXT PRIMARY KEY, size INTEGER NOT NULL, data BLOB NOT NULL) STRICT;
CREATE TABLE program_file(program INTEGER NOT NULL REFERENCES program ON DELETE CASCADE, kind TEXT NOT NULL, machine INTEGER NOT NULL,
    extension TEXT NOT NULL, revision INTEGER NOT NULL, sha TEXT NOT NULL REFERENCES blob, recipe TEXT NOT NULL, at TEXT NOT NULL, PRIMARY KEY(program, kind, machine)) STRICT;
CREATE TABLE delivery(id INTEGER PRIMARY KEY, state TEXT NOT NULL CHECK(state IN ('waiting', 'sent', 'failed', 'cancelled')),
    program INTEGER, sha TEXT NOT NULL, due INTEGER NOT NULL, json TEXT NOT NULL) STRICT;
CREATE INDEX delivery_state ON delivery(state);
CREATE INDEX delivery_program ON delivery(program);
PRAGMA user_version = 3;
COMMIT;";

/// Makineye ne gönderilir?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    /// Kodu makinenin kendi programı yazar (CypCut gibi).
    #[default]
    Dxf,
    Nc,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub id: i64,
    /// Boşsa arayüz türünün adını gösterir.
    pub name: String,
    /// Model ve denetleyici, kullanıcının yazdığı gibi.
    pub note: String,
    pub output: Output,
    /// DXF makineye böyle yazılır; boşsa [`dxf`].
    pub dxf: Option<Options>,
    pub link: Link,
    pub naming: Naming,
    /// Durumun okunduğu yer ve elektriği ölçen cihaz. İkisi de yalnız okunur.
    pub watch: Source,
    pub meter: Source,
    /// Kesim, okunan durumdan kendiliğinden kaydedilsin mi?
    pub follow: bool,
    /// `laser`, `plasma`… Seçili makinede bu ve aşağıdakiler `Settings` içindedir.
    pub kind: String,
    pub nest: Nest,
    pub process: Process,
    pub cam: Cam,
    pub parked: BTreeMap<String, Parked>,
}

/// Makine türünün kullanıcının dilindeki adı.
pub fn kind_name(kind: &str, lang: Lang) -> &str {
    match kind {
        "laser" => lang.of("Lazer", "Laser", "Laser"),
        "plasma" => lang.of("Plazma", "Plasma", "Plasma"),
        "waterjet" => lang.of("Su jeti", "Waterjet", "Wasserstrahl"),
        "router" => lang.of("CNC freze", "CNC router", "CNC-Fräse"),
        "knife" => lang.of("Bıçak", "Knife", "Messer"),
        "saw" => lang.of("Panel testeresi", "Panel saw", "Plattensäge"),
        "bandsaw" => lang.of("Şerit testere", "Band saw", "Bandsäge"),
        "bridge" => lang.of("Köprü kesme", "Bridge saw", "Brückensäge"),
        "shear" => lang.of("Giyotin makas", "Shear", "Tafelschere"),
        other => other,
    }
}

/// Makineye giden DXF'te plaka kenarı bulunmaz: kesim programı onu da keserdi.
pub fn dxf() -> Options {
    Options { sheet_outline: false, ..Options::default() }
}

impl Machine {
    /// Kullanıcının verdiği ad; yoksa türünün adı.
    pub fn title(&self, lang: Lang) -> String {
        if self.name.is_empty() { kind_name(&self.kind, lang).to_owned() } else { self.name.clone() }
    }

    /// Makineye özel değerleri ayarlardakilerle değiştirir.
    fn swap(&mut self, s: &mut Settings) {
        std::mem::swap(&mut self.kind, &mut s.machine);
        std::mem::swap(&mut self.nest, &mut s.nest);
        std::mem::swap(&mut self.process, &mut s.process);
        std::mem::swap(&mut self.cam, &mut s.cam);
        std::mem::swap(&mut self.parked, &mut s.parked);
    }
}

#[derive(Serialize, Deserialize)]
struct Active(i64);

impl Default for Active {
    fn default() -> Self {
        Self(1)
    }
}

pub fn active(db: &Db) -> i64 {
    db.get::<Active>("machine").0
}

fn load(db: &Connection, id: i64) -> Result<Machine> {
    let json: Option<String> = db.query_row("SELECT json FROM machine WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    Ok(Machine { id, ..serde_json::from_str(&json.ok_or_else(|| fail(Code::NotFound, &[]))?)? })
}

fn save(db: &Connection, m: &mut Machine) -> Result<()> {
    let json = serde_json::to_string(m)?;
    if m.id == 0 {
        db.execute("INSERT INTO machine(json) VALUES (?1)", [json])?;
        m.id = db.last_insert_rowid();
    } else {
        ensure!(db.execute("UPDATE machine SET json = ?2 WHERE id = ?1", params![m.id, json])? == 1, fail(Code::NotFound, &[]));
    }
    Ok(())
}

/// Makine, değerleri nerede duruyorsa oradan tamamlanmış hâliyle.
pub fn get(db: &Db, id: i64) -> Result<Machine> {
    let mut m = load(db.sql(), id)?;
    if id == active(db) {
        m.swap(&mut db.get("settings"));
    }
    Ok(m)
}

pub fn all(db: &Db) -> Result<Vec<Machine>> {
    let ids = db.sql().prepare("SELECT id FROM machine ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
    ids.into_iter().map(|id| get(db, id)).collect()
}

/// Ayarların, verilen makine seçiliymiş gibi görünüşü. Kaydedilmez.
pub fn seen(db: &Db, id: Option<i64>) -> Result<Settings> {
    let mut s: Settings = db.get("settings");
    if let Some(id) = id.filter(|id| *id != active(db)) {
        load(db.sql(), id)?.swap(&mut s);
    }
    Ok(s)
}

/// Post'un bu makinede kullanımı onaylandı; `place` ile başlayan eski onaylar düşer.
pub fn approve(db: &Db, id: Option<i64>, place: &str, mark: String) -> Result<()> {
    let add = |cam: &mut Cam| {
        cam.approved.retain(|m| !m.starts_with(place));
        cam.approved.push(mark);
    };
    match id.filter(|id| *id != active(db)) {
        None => {
            let mut s: Settings = db.get("settings");
            add(&mut s.cam);
            db.set("settings", &s)
        }
        Some(id) => {
            let mut m = load(db.sql(), id)?;
            add(&mut m.cam);
            save(db.sql(), &mut m)
        }
    }
}

/// Seçili olmayan makinenin kendi kaydındaki değerlerini değiştirir.
pub fn change(db: &Db, id: i64, f: impl FnOnce(&mut Machine)) -> Result<()> {
    let mut m = load(db.sql(), id)?;
    f(&mut m);
    save(db.sql(), &mut m)
}

pub fn list(db: &Db) -> Result<Value> {
    let machines: Vec<_> = all(db)?
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id, "name": m.name, "note": m.note, "kind": m.kind, "output": m.output, "dxf": m.dxf.clone().unwrap_or_else(dxf),
                "link": m.link, "naming": m.naming, "watch": m.watch, "meter": m.meter, "follow": m.follow, "post": m.cam.post, "rules": m.cam.rules.is_some(),
            })
        })
        .collect();
    Ok(json!({ "active": active(db), "machines": machines }))
}

pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    // Kasa kullanıcıya soru sorabilir; o sırada veritabanı kilitli kalmasın.
    let mut link = None;
    let mut wake = None;
    if name == "machine.set" {
        let mut new: Machine = arg(a, "machine")?;
        let old = if new.id == 0 { Machine::default() } else { load(lock(&app.0.db).sql(), new.id)? };
        watch::check(&new)?;
        let forgets = [
            send::secret(&old.link, &mut new.link, a),
            watch::secret(&old.watch, &mut new.watch, a["watch_password"].as_str()),
            watch::secret(&old.meter, &mut new.meter, a["meter_password"].as_str()),
        ];
        wake = (new.id != 0 && old.link != new.link).then_some(send::Place { at: send::At::Machine, id: new.id });
        link = Some((new, forgets.contains(&true)));
    }
    let guard = lock(&app.0.db);
    let db = &*guard;
    let tx = db.sql().unchecked_transaction()?;
    let mut secrets = vec![];
    match name {
        "machine.list" => {}
        "machine.set" => {
            let new = link.as_ref().map(|l| l.0.clone()).unwrap_or_default();
            let mut m = if new.id == 0 {
                // Aynı türde bekleyen değerler varsa onlarla başlar; onaylar ve denemeler makineye özeldir.
                let mut s = sectors::start(db.get("settings"), &new.kind)?;
                (s.cam.approved, s.cam.verified) = Default::default();
                s.parked.clear();
                let mut m = Machine::default();
                m.swap(&mut s);
                m
            } else {
                load(db.sql(), new.id)?
            };
            let clean = |s: String, most: usize| s.trim().chars().take(most).collect::<String>();
            m.name = clean(new.name, 60);
            m.note = clean(new.note, 200);
            (m.output, m.dxf, m.naming) = (new.output, new.dxf, new.naming);
            (m.link, m.watch, m.meter, m.follow) = (new.link, new.watch, new.meter, new.follow);
            ensure!(m.naming.max == 0 || (snp_link::SHORTEST..=200).contains(&m.naming.max), fail(Code::BadNumber, &[&m.naming.max]));
            save(db.sql(), &mut m)?;
        }
        "machine.use" => {
            let (id, now) = (arg::<i64>(a, "id")?, active(db));
            if id != now {
                let mut s: Settings = db.get("settings");
                let (mut old, mut new) = (load(db.sql(), now)?, load(db.sql(), id)?);
                old.swap(&mut s);
                new.swap(&mut s);
                save(db.sql(), &mut old)?;
                save(db.sql(), &mut new)?;
                db.set("settings", &s)?;
                db.set("machine", &Active(id))?;
            }
        }
        "machine.remove" => {
            let id: i64 = arg(a, "id")?;
            ensure!(id != active(db), fail(Code::MachineActive, &[]));
            let m = load(db.sql(), id)?;
            let used = send::waiting(db.sql(), send::Place { at: send::At::Machine, id })?;
            ensure!(used == 0, fail(Code::InUse, &[&m.name, &used]));
            floor::leave(db.sql(), id)?;
            secrets = vec![m.link.secret, m.watch.secret, m.meter.secret];
            db.sql().execute("DELETE FROM machine WHERE id = ?1", [id])?;
        }
        _ => return Err(anyhow!("bilinmeyen komut: {name}")),
    }
    let mut out = list(db)?;
    // Seçim değişince ayarların makineye özel bölümü de değişir.
    out["settings"] = serde_json::to_value(db.get::<Settings>("settings"))?;
    // Kasa yoksa parola yalnız program açıkken hatırlanır; arayüz bunu söyler.
    out["forgets"] = link.is_some_and(|l| l.1).into();
    tx.commit()?;
    drop(guard);
    secrets.iter().for_each(|s| snp_link::vault::remove(s));
    if matches!(name, "machine.set" | "machine.remove") {
        watch::tick(app)?;
    }
    if let Some(place) = wake {
        send::wake(app, place)?;
    }
    Ok(out)
}
