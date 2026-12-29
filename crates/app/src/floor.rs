//! Atölye kayıtları: hangi plaka hangi makinede ne zaman kesildi, niye durdu, ne bozuldu; ve
//! bunlardan çizilen canlı pano.
//!
//! Kayıtları operatör girer veya makinenin okunan durumu ([`crate::watch`]) açar; buradaki hiçbir
//! işlem makineyi başlatmaz veya durdurmaz. İzleme makine başınadır: kaydı kimin girdiği tutulmaz.
use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_engine::remnant::Rest;
use snp_host::{SystemTime, UNIX_EPOCH};

use crate::{
    App, arg,
    board::{self, Board},
    cost, erp, files, kept, lock,
    machines::{self, Machine},
    messages::{Code, fail},
    project::Project,
    report,
    settings::{Db, Settings},
    shop::{self, Order, Program, ProgramDoc, Stock},
};

/// Bir plaka bir kez kesilir, bir makinede aynı anda bir plaka kesilir.
pub const SCHEMA: &str = "BEGIN;
ALTER TABLE program ADD COLUMN machine INTEGER;
ALTER TABLE program ADD COLUMN rank INTEGER;
CREATE TABLE sheet_run(id INTEGER PRIMARY KEY, program INTEGER NOT NULL UNIQUE REFERENCES program ON DELETE CASCADE, machine INTEGER NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('running', 'paused', 'done')), started INTEGER NOT NULL, ended INTEGER,
    raw REAL NOT NULL, estimated REAL NOT NULL, counted INTEGER NOT NULL DEFAULT 1) STRICT;
CREATE UNIQUE INDEX run_live ON sheet_run(machine) WHERE state <> 'done';
CREATE INDEX run_ended ON sheet_run(ended);
CREATE TABLE stop(id INTEGER PRIMARY KEY, run INTEGER NOT NULL REFERENCES sheet_run ON DELETE CASCADE, reason TEXT NOT NULL, note TEXT NOT NULL,
    started INTEGER NOT NULL, ended INTEGER) STRICT;
CREATE INDEX stop_run ON stop(run);
CREATE TABLE scrap(program INTEGER NOT NULL REFERENCES program ON DELETE CASCADE, part INTEGER NOT NULL, line INTEGER,
    quantity INTEGER NOT NULL CHECK(quantity > 0), reason TEXT NOT NULL, PRIMARY KEY(program, part)) STRICT;
CREATE INDEX scrap_line ON scrap(line);
CREATE TABLE device(id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, name TEXT NOT NULL, role TEXT NOT NULL CHECK(role IN ('viewer', 'operator')),
    created INTEGER NOT NULL, seen INTEGER NOT NULL) STRICT;
PRAGMA user_version = 4;
COMMIT;";

/// Duruş ve bozulma nedenleri; adlarını ekran kendi dilinde yazar.
const STOPS: [&str; 9] = ["material", "load", "wear", "gas", "collision", "program", "fault", "break", "other"];
const SCRAPS: [&str; 5] = ["quality", "collision", "size", "material", "other"];
/// Ekrana gönderilen sıranın en çok bu kadarı; ötesi yalnız sayıdır.
const SHOWN: usize = 40;

pub fn clock() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Plakanın bir makinedeki kesim süresi (sn, düzeltme katsayısından önce) ve maliyeti.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Took {
    pub machine: i64,
    pub raw: f64,
    pub cost: f64,
}

/// Kesimden sonra ayrılabilecek artık ve değeri.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Offer {
    pub rest: Rest,
    pub value: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Stop {
    pub reason: String,
    pub note: String,
    pub started: i64,
}

#[derive(Clone, Debug)]
pub struct Run {
    pub id: i64,
    pub program: i64,
    pub machine: i64,
    pub state: String,
    pub started: i64,
    pub ended: Option<i64>,
    pub raw: f64,
    pub estimated: f64,
    /// Süresi güvenilir mi? Bilgisayardan "kesildi" denen veya operatörün elediği kesim ölçü sayılmaz.
    pub counted: bool,
    /// Bitmiş duruşların toplamı (sn).
    pub stopped: i64,
    pub stop: Option<Stop>,
    pub seen: Seen,
    /// Makine bu anda boşa geçti; plakanın bitip bitmediğini operatör söyleyecek.
    pub halted: Option<i64>,
    /// Boşa geçerken program sonuna kadar gitmişti.
    pub finished: bool,
    /// Kayıt sürerken ölçülen elektrik (Wh) ve ölçümün kapsadığı süre (sn).
    pub energy: f64,
    pub metered: f64,
}

/// Kesimin başladığını kim gördü?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seen {
    /// Operatör söyledi.
    #[default]
    Told = 0,
    /// Makinenin durumundan okundu.
    Whole = 1,
    /// Okuma kesimin ortasında başladı veya bir ucunda koptu; süresi ölçü sayılmaz.
    Part = 2,
}

impl Run {
    /// Duruşlar dışında geçen süre (sn).
    pub fn work(&self, t: i64) -> i64 {
        let still = [self.halted, self.stop.as_ref().map(|s| s.started)].into_iter().flatten().min();
        let end = self.ended.or(still).unwrap_or(t);
        (end - self.started - self.stopped).max(0)
    }

    fn live(&self) -> bool {
        self.state != "done"
    }

    /// Bitti denmesi unutulmuş olabilir.
    fn unsure(&self, t: i64) -> bool {
        self.live() && t - self.started > 1800.max((self.estimated * 3.0) as i64) + self.stopped
    }
}

pub fn runs(db: &Connection, rest: &str, args: impl rusqlite::Params) -> Result<Vec<Run>> {
    let sql = "SELECT r.id, r.program, r.machine, r.state, r.started, r.ended, r.raw, r.estimated, r.counted,
        CAST((SELECT total(ended - started) FROM stop WHERE run = r.id AND ended IS NOT NULL) AS INTEGER), s.reason, s.note, s.started,
        r.seen, r.halted, r.finished, r.energy, r.metered FROM sheet_run r LEFT JOIN stop s ON s.run = r.id AND s.ended IS NULL";
    shop::rows(db, &format!("{sql} {rest}"), args, |r| {
        let reason: Option<String> = r.get(10)?;
        Ok(Run {
            id: r.get(0)?,
            program: r.get(1)?,
            machine: r.get(2)?,
            state: r.get(3)?,
            started: r.get(4)?,
            ended: r.get(5)?,
            raw: r.get(6)?,
            estimated: r.get(7)?,
            counted: r.get(8)?,
            stopped: r.get(9)?,
            stop: reason.map(|reason| Ok::<_, rusqlite::Error>(Stop { reason, note: r.get(11)?, started: r.get(12)? })).transpose()?,
            seen: match r.get(13)? {
                0 => Seen::Told,
                1 => Seen::Whole,
                _ => Seen::Part,
            },
            halted: r.get(14)?,
            finished: r.get(15)?,
            energy: r.get(16)?,
            metered: r.get(17)?,
        })
    })
}

fn live(db: &Connection, program: i64) -> Result<Option<Run>> {
    Ok(runs(db, "WHERE r.program = ?1 AND r.state <> 'done'", [program])?.pop())
}

fn number(db: &Connection, program: i64) -> Result<String> {
    Ok(shop::program(db, program)?.map_or_else(|| "?".into(), |p| p.number))
}

fn title(db: &Db, machine: i64) -> String {
    machines::get(db, machine).map_or_else(|_| "?".into(), |m| m.title(db.get::<Settings>("settings").lang()))
}

/// Kesilmekte olan program bırakılamaz.
pub fn free(db: &Connection, program: i64) -> Result<()> {
    ensure!(live(db, program)?.is_none(), fail(Code::RunLive, &[&number(db, program)?]));
    Ok(())
}

/// Makinede süren kesim varsa makine silinemez; silinince sıradaki işleri seçili makineye kalır.
pub fn leave(db: &Connection, machine: i64) -> Result<()> {
    if let Some(r) = runs(db, "WHERE r.machine = ?1 AND r.state <> 'done'", [machine])?.pop() {
        return Err(fail(Code::RunLive, &[&number(db, r.program)?]));
    }
    db.execute("UPDATE program SET machine = NULL WHERE machine = ?1", [machine])?;
    Ok(())
}

/// Program bu makineye gönderildi veya verildi.
pub fn assign(db: &Connection, program: i64, machine: i64) -> Result<()> {
    if live(db, program)?.is_none() {
        db.execute("UPDATE program SET machine = ?2, rank = CASE WHEN machine IS ?2 THEN rank END WHERE id = ?1", params![program, machine])?;
    }
    Ok(())
}

/// Bilgisayardan "kesildi" dendi: süren kayıt kapanır, süresi ölçü sayılmaz.
pub fn close(db: &Connection, program: i64) -> Result<()> {
    if let Some(r) = live(db, program)? {
        end(db, &r, false, r.halted.unwrap_or_else(clock))?;
    }
    Ok(())
}

/// Kesim geri alındı; kaydı da düşer.
pub fn forget(db: &Connection, program: i64) -> Result<()> {
    db.execute("DELETE FROM sheet_run WHERE program = ?1", [program])?;
    db.execute("DELETE FROM scrap WHERE program = ?1", [program])?;
    Ok(())
}

fn end(db: &Connection, r: &Run, counted: bool, t: i64) -> Result<()> {
    // Bilgisayarın saati geri alınmış olabilir.
    let t = t.max(r.started);
    db.execute("UPDATE stop SET ended = max(?2, started) WHERE run = ?1 AND ended IS NULL", [r.id, t])?;
    db.execute("UPDATE sheet_run SET state = 'done', ended = ?2, counted = ?3, halted = NULL WHERE id = ?1", params![r.id, t, counted])?;
    Ok(())
}

/// Kesim durdu; duruş açıksa yalnız nedeni değişir. Makine daha önce boşa geçtiyse duruş o anda başlamıştır.
pub fn halt(db: &Connection, r: &Run, reason: &str, note: &str, t: i64) -> Result<()> {
    if r.stop.is_some() {
        db.execute("UPDATE stop SET reason = ?2, note = ?3 WHERE run = ?1 AND ended IS NULL", params![r.id, reason, note])?;
    } else {
        let from = r.halted.unwrap_or(t).max(r.started);
        db.execute("INSERT INTO stop(run, reason, note, started) VALUES (?1, ?2, ?3, ?4)", params![r.id, reason, note, from])?;
    }
    db.execute("UPDATE sheet_run SET state = 'paused', halted = NULL, finished = 0 WHERE id = ?1", [r.id])?;
    Ok(())
}

/// Kesim sürüyor. Makinenin boşta geçirdiği ara, nedeni yazılmamış duruştur.
pub fn carry(db: &Connection, r: &Run, t: i64) -> Result<()> {
    if r.stop.is_some() {
        db.execute("UPDATE stop SET ended = max(?2, started) WHERE run = ?1 AND ended IS NULL", [r.id, t])?;
    } else if let Some(from) = r.halted {
        let from = from.max(r.started);
        db.execute("INSERT INTO stop(run, reason, note, started, ended) VALUES (?1, 'signal', '', ?2, ?3)", [r.id, from, t.max(from)])?;
    }
    db.execute("UPDATE sheet_run SET state = 'running', halted = NULL, finished = 0 WHERE id = ?1", [r.id])?;
    Ok(())
}

/// Plakanın bu makinede kesim süresi: ham ve düzeltilmiş (sn). Yayımlarken hesaplanamadıysa yok.
/// Plaka yüklemek içinde değildir: operatör "başladı"yı kesim başlayınca der.
pub(crate) fn expected(m: &Machine, doc: &ProgramDoc) -> Option<(f64, f64)> {
    let raw = doc.times.iter().find(|x| x.machine == m.id).map(|x| x.raw).filter(|v| *v > 0.0)?;
    Some((raw, raw * m.process.pace(&doc.material, doc.thickness).factor))
}

/// Operatörün yaptığı işlem. Aynı istek iki kez gelirse ikincisi bir şey değiştirmez.
pub fn act(db: &Db, name: &str, a: &Value, t: i64) -> Result<Value> {
    let sql = db.sql();
    let id: i64 = arg(a, "program")?;
    let program = shop::program(sql, id)?.ok_or_else(|| fail(Code::RunGone, &[]))?;
    let run = live(sql, id)?;
    let going = || run.clone().ok_or_else(|| fail(Code::RunGone, &[]));
    let reason = |list: &[&str]| -> Result<String> {
        let r: String = arg(a, "reason")?;
        ensure!(list.contains(&r.as_str()), fail(Code::BadNumber, &[&"reason"]));
        Ok(r)
    };
    match name {
        "start" => {
            let machine: i64 = arg(a, "machine")?;
            let m = machines::get(db, machine)?;
            if run.as_ref().is_some_and(|r| r.machine == machine) {
                return Ok(Value::Null);
            }
            ensure!(program.state == "released" && run.is_none(), fail(if run.is_some() { Code::RunLive } else { Code::RunGone }, &[&program.number]));
            if let Some(other) = runs(sql, "WHERE r.machine = ?1 AND r.state <> 'done'", [machine])?.pop() {
                return Err(fail(Code::RunBusy, &[&title(db, machine), &number(sql, other.program)?]));
            }
            let (raw, seconds) = expected(&m, &program.doc).unwrap_or_default();
            sql.execute(
                "INSERT INTO sheet_run(program, machine, state, started, raw, estimated) VALUES (?1, ?2, 'running', ?3, ?4, ?5)",
                params![id, machine, t, raw, seconds],
            )?;
            sql.execute("UPDATE program SET machine = ?2 WHERE id = ?1", [id, machine])?;
        }
        "stop" => {
            let (r, reason) = (going()?, reason(&STOPS)?);
            let note: String = a["note"].as_str().unwrap_or_default().trim().chars().take(200).collect();
            halt(sql, &r, &reason, &note, t)?;
        }
        "resume" => carry(sql, &going()?, t)?,
        // Yanlış plakaya "başladım" dendi.
        "drop" => {
            if run.is_some() {
                forget(sql, id)?;
            }
        }
        // Adet toplamdır, eklenen değil: yinelenen istek iki kez saymaz.
        "scrap" => {
            let (part, quantity): (u32, u32) = (arg(a, "part")?, arg(a, "quantity")?);
            ensure!(run.is_some() || program.state == "cut", fail(Code::RunGone, &[]));
            let p = program.doc.parts.get(part as usize).ok_or_else(|| fail(Code::NotFound, &[]))?;
            ensure!(quantity <= p.quantity, fail(Code::BadNumber, &[&quantity]));
            if quantity == 0 {
                sql.execute("DELETE FROM scrap WHERE program = ?1 AND part = ?2", params![id, part])?;
            } else {
                sql.execute("INSERT OR REPLACE INTO scrap VALUES (?1, ?2, ?3, ?4, ?5)", params![id, part, p.line, quantity, reason(&SCRAPS)?])?;
            }
            erp::scrapped(sql, id)?;
        }
        "done" => {
            // İlk isteğin yanıtı yolda kaybolmuş olabilir.
            if program.state == "cut" {
                return Ok(json!({ "remnants": [] }));
            }
            let r = going()?;
            #[derive(Deserialize)]
            struct Keep {
                index: usize,
                #[serde(default)]
                location: String,
                #[serde(default)]
                shelf: String,
            }
            let clean = |s: String| s.trim().chars().take(60).collect::<String>();
            let mut keep: BTreeMap<usize, Stock> = BTreeMap::new();
            for k in arg::<Vec<Keep>>(a, "remnants")? {
                let o = program.doc.rests.get(k.index).ok_or_else(|| fail(Code::NotFound, &[]))?;
                keep.insert(
                    k.index,
                    Stock { location: clean(k.location), shelf: clean(k.shelf), cost: o.value, ..shop::remnant(&program.doc, o.rest.clone()) },
                );
            }
            // Makinenin boşa geçtiği an biliniyorsa kesim o zaman bitmiştir, düğmeye basılınca değil.
            end(sql, &r, a["counted"].as_bool().unwrap_or(r.seen != Seen::Part), r.halted.unwrap_or(t))?;
            let made = shop::cut(sql, id, keep.into_values().collect())?;
            return Ok(
                json!({ "remnants": made.iter().map(|s| json!({ "id": s.id, "code": s.code, "name": s.name, "location": s.location, "shelf": s.shelf })).collect::<Vec<_>>() }),
            );
        }
        _ => return Err(anyhow!("bilinmeyen komut: {name}")),
    }
    Ok(Value::Null)
}

// ---------------------------------------------------------------- vardiya

const DAY: i64 = 86_400;

/// Çalışma saatleri; `end` `start`tan küçükse vardiya gece yarısını geçer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shift {
    /// Gece yarısından dakika.
    pub start: i64,
    pub end: i64,
    /// Vardiya içindeki molaların toplamı (dk).
    pub rest: i64,
    /// Pazartesiden başlar; vardiyanın başladığı gün.
    pub days: [bool; 7],
}

impl Default for Shift {
    fn default() -> Self {
        Self { start: 480, end: 1080, rest: 60, days: [true, true, true, true, true, false, false] }
    }
}

impl Shift {
    pub fn good(&self) -> bool {
        let minutes = 0..1440;
        minutes.contains(&self.start) && minutes.contains(&self.end) && self.rest >= 0 && self.rest * 60 < self.length() && self.days.contains(&true)
    }

    fn length(&self) -> i64 {
        let n = self.end - self.start;
        (if n <= 0 { n + 1440 } else { n }) * 60
    }

    /// Molaların vardiyaya yayılmış payı: bir saatin ne kadarı iştir?
    fn share(&self) -> f64 {
        1.0 - (self.rest * 60) as f64 / self.length() as f64
    }

    /// `day` gününde başlayan vardiya; yerel saniye.
    fn span(&self, day: i64) -> Option<(i64, i64)> {
        // 1 Ocak 1970 perşembedir.
        let from = day * DAY + self.start * 60;
        self.days[(day + 3).rem_euclid(7) as usize].then_some((from, from + self.length()))
    }

    /// `t` anında başlayan `need` saniyelik iş ne zaman biter?
    fn after(&self, t: i64, need: f64) -> i64 {
        let (mut left, mut day) = (need / self.share(), t.div_euclid(DAY) - 1);
        // İki yılı aşan tahminin anlamı yok; döngü de bitmeli.
        for _ in 0..800 {
            if let Some((from, to)) = self.span(day) {
                let from = from.max(t);
                if to > from {
                    let room = (to - from) as f64;
                    if left <= room {
                        return from + left.ceil() as i64;
                    }
                    left -= room;
                }
            }
            day += 1;
        }
        t + need as i64 + 800 * DAY
    }

    /// `[a, b)` aralığındaki çalışma süresi (sn), molalar düşülmüş.
    pub fn within(&self, a: i64, b: i64) -> f64 {
        let days = a.div_euclid(DAY) - 1..=b.div_euclid(DAY);
        let sum: i64 = days.filter_map(|d| self.span(d)).map(|(from, to)| (to.min(b) - from.max(a)).max(0)).sum();
        sum as f64 * self.share()
    }
}

/// Yerel saatin UTC'den farkı (sn).
pub fn offset(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT CAST(strftime('%s', 'now', 'localtime') AS INTEGER) - CAST(strftime('%s', 'now') AS INTEGER)", [], |r| r.get(0))?)
}

/// `2026-12-31` → 1970'ten beri kaçıncı gün.
fn day(date: &str) -> Option<i64> {
    let mut it = date.get(..10)?.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Yıl martta başlatılınca artık gün sona düşer.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let era = y.div_euclid(400);
    let y = y - era * 400;
    Some(era * 146_097 + y * 365 + y / 4 - y / 100 + (153 * m + 2) / 5 + d - 1 - 719_468)
}

// ---------------------------------------------------------------- pano

/// Bekleyen program ve siparişinin en yakın termini.
type Waiting = (Program, Option<String>);

/// Programın kaçıncı sırada olduğu: önce elle dizilenler, sonra termini yakın olan.
fn sorted(list: &mut [Waiting]) {
    list.sort_by_key(|(p, due)| (p.rank.is_none(), p.rank, due.is_none(), due.clone(), p.id));
}

/// Kesilmeyi bekleyen programlar, makinelerine göre ve sırasıyla.
fn queues(db: &Db, orders: &[Order]) -> Result<BTreeMap<i64, Vec<Waiting>>> {
    let due: HashMap<i64, &str> =
        orders.iter().filter(|o| !o.closed && !o.due.is_empty()).flat_map(|o| o.lines.iter().map(|l| (l.id, o.due.as_str()))).collect();
    let known: Vec<i64> = shop::rows(db.sql(), "SELECT id FROM machine", [], |r| r.get(0))?;
    let active = machines::active(db);
    let mut out: BTreeMap<i64, Vec<_>> = known.iter().map(|m| (*m, vec![])).collect();
    for p in shop::pick(db.sql(), "WHERE state = 'released' AND id NOT IN (SELECT program FROM sheet_run) ORDER BY id", [])? {
        let first = p.doc.parts.iter().filter_map(|x| due.get(&x.line?)).min().map(|d| (*d).to_owned());
        out.entry(p.machine.filter(|m| known.contains(m)).unwrap_or(active)).or_default().push((p, first));
    }
    out.values_mut().for_each(|q| sorted(q));
    Ok(out)
}

/// Bir plakanın ekranda görünen bilgisi. Fiyat ve müşteri adı yoktur.
fn job(db: &Connection, all: &[Machine], p: &Program, due: Option<&str>, seconds: Option<f64>) -> Result<Value> {
    let scraps: BTreeMap<u32, (u32, String)> =
        shop::rows(db, "SELECT part, quantity, reason FROM scrap WHERE program = ?1", [p.id], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .into_iter()
            .collect();
    let d = &p.doc;
    let parts: Vec<_> = d
        .parts
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let bad = scraps.get(&(i as u32));
            json!({ "name": x.name, "code": x.code, "order": x.order, "quantity": x.quantity, "scrap": bad.map_or(0, |b| b.0), "reason": bad.map(|b| &b.1) })
        })
        .collect();
    let times: Vec<_> = all.iter().filter_map(|m| Some((m.id, expected(m, d)?.1))).collect();
    let rests: Vec<_> = d.rests.iter().map(|o| json!({ "width": o.rest.width, "height": o.rest.height, "shaped": !o.rest.outline.is_empty() })).collect();
    let picture: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM program_file WHERE program = ?1 AND kind = 'svg')", [p.id], |r| r.get(0))?;
    Ok(json!({
        "program": p.id, "number": p.number, "project": d.project, "plate": if d.code.is_empty() { &d.plate } else { &d.code }, "material": d.material, "grade": d.grade,
        "thickness": d.thickness, "width": d.width, "height": d.height, "seconds": seconds, "due": due, "parts": parts, "rests": rests, "times": times, "picture": picture,
    }))
}

/// Bütün makinelerin şu anki durumu, sıradaki işler ve termini riske giren siparişler.
pub fn view(db: &Db, t: i64) -> Result<Value> {
    let sql = db.sql();
    let (settings, own) = (db.get::<Settings>("settings"), db.get::<Board>("board"));
    let (offset, orders) = (offset(sql)?, shop::orders(sql)?);
    let mut queues = queues(db, &orders)?;
    let midnight = (t + offset).div_euclid(DAY) * DAY - offset;
    let later = |t: i64, need: f64| own.shift.as_ref().map_or(t + need.ceil() as i64, |s| s.after(t + offset, need) - offset);
    // Program → tahmini bitiş; süresi bilinmeyen işten sonrası da bilinmez.
    let mut ends: BTreeMap<i64, Option<i64>> = BTreeMap::new();
    let (all, mut machines) = (machines::all(db)?, vec![]);
    for m in &all {
        let mut free = Some(t);
        let mut now = Value::Null;
        if let Some(r) = runs(sql, "WHERE r.machine = ?1 AND r.state <> 'done'", [m.id])?.pop() {
            let p = shop::program(sql, r.program)?.ok_or_else(|| fail(Code::RunGone, &[]))?;
            let seconds = (r.estimated > 0.0).then_some(r.estimated);
            free = seconds.map(|s| later(t, (s - r.work(t) as f64).max(0.0)));
            ends.insert(p.id, free);
            now = job(sql, &all, &p, None, seconds)?;
            now["run"] = json!({
                "state": if r.halted.is_some() { "paused" } else { &r.state }, "started": r.started, "work": r.work(t),
                "end": free.filter(|_| r.state == "running" && r.halted.is_none()), "unsure": r.unsure(t), "partial": r.seen == Seen::Part,
                "halted": r.halted.map(|at| json!({ "at": at, "finished": r.finished })), "energy": (r.metered > 0.0).then_some(r.energy),
                "stop": r.stop.as_ref().map(|s| json!({ "reason": s.reason, "note": s.note, "started": s.started })),
            });
        }
        let queue = queues.remove(&m.id).unwrap_or_default();
        let (mut rows, mut total, mut unknown) = (vec![], 0.0, 0);
        for (i, (p, due)) in queue.iter().enumerate() {
            let seconds = expected(m, &p.doc).map(|x| x.1);
            free = free.zip(seconds).map(|(f, s)| later(f, s + m.process.load));
            ends.insert(p.id, free);
            total += seconds.map_or(0.0, |s| s + m.process.load);
            unknown += usize::from(seconds.is_none());
            if i < SHOWN {
                rows.push(job(sql, &all, p, due.as_deref(), seconds)?);
            }
        }
        let last = runs(sql, "WHERE r.machine = ?1 AND r.state = 'done' AND r.ended >= ?2 ORDER BY r.ended DESC", [m.id, midnight])?;
        let mut recent = vec![];
        for r in last.iter().take(3) {
            let Some(p) = shop::program(sql, r.program)? else { continue };
            let mut j = job(sql, &all, &p, None, None)?;
            j["ended"] = r.ended.into();
            j["work"] = r.work(t).into();
            recent.push(j);
        }
        machines.push(json!({
            "id": m.id, "name": m.name, "kind": m.kind, "now": now, "queue": rows, "waiting": queue.len(), "seconds": total, "unknown": unknown,
            "free": free, "today": last.len(), "recent": recent,
        }));
    }
    let places = |k: &str| -> Result<Vec<String>> {
        let sql_text = format!("SELECT DISTINCT json_extract(json, '$.{k}') AS v FROM stock WHERE v <> '' ORDER BY v LIMIT 60");
        shop::rows(sql, &sql_text, [], |r| r.get(0))
    };
    Ok(json!({
        "at": t, "offset": offset, "language": settings.language, "unit": settings.unit, "active": machines::active(db), "machines": machines,
        "risk": risks(sql, &orders, &ends, t + offset, offset)?, "locations": places("location")?, "shelves": places("shelf")?,
    }))
}

/// Termini geçmiş, bugün biten veya tahmine göre yetişmeyen açık siparişler. `now` yerel saniyedir.
fn risks(db: &Connection, orders: &[Order], ends: &BTreeMap<i64, Option<i64>>, now: i64, offset: i64) -> Result<Vec<Value>> {
    let mut on: HashMap<i64, Vec<i64>> = HashMap::new();
    let sql = "SELECT x.line, x.program FROM program_part x JOIN program p ON p.id = x.program WHERE p.state = 'released' AND x.line IS NOT NULL";
    for (line, program) in shop::rows(db, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        on.entry(line).or_default().push(program);
    }
    let today = now.div_euclid(DAY);
    let mut out = vec![];
    for o in orders.iter().filter(|o| !o.closed) {
        let Some(due) = day(&o.due) else { continue };
        let left: u32 = o.lines.iter().map(|l| l.quantity.saturating_sub(l.cut)).sum();
        if left == 0 {
            continue;
        }
        let unplanned: u32 = o.lines.iter().map(|l| l.quantity.saturating_sub(l.cut + l.released)).sum();
        let end = o.lines.iter().filter_map(|l| on.get(&l.id)).flatten().filter_map(|p| *ends.get(p)?).max();
        let level = if due < today {
            "late"
        } else if end.is_some_and(|e| (e + offset).div_euclid(DAY) > due) {
            "slow"
        } else if due == today {
            "today"
        } else if unplanned > 0 && due - today <= 2 {
            "unplanned"
        } else {
            continue;
        };
        out.push(json!({ "id": o.id, "order": o.number, "due": o.due, "left": left, "unplanned": unplanned, "end": end, "level": level }));
    }
    Ok(out)
}

/// Eski kesim kayıtları süresi dolunca silinir; bozuk adet siparişin hesabıdır, kalır.
pub fn clean(db: &Connection, months: u32, t: i64) -> Result<()> {
    if months > 0 {
        let before = t - i64::from(months) * 30 * DAY;
        db.execute("DELETE FROM sheet_run WHERE state = 'done' AND ended < ?1", [before])?;
        db.execute("DELETE FROM machine_log WHERE ended < ?1", [before])?;
    }
    Ok(())
}

impl App {
    /// Yayımlanan plakanın her makinedeki süresi ile maliyetini ve çıkabilecek artıkları saklar:
    /// kesim başladığında proje kapalı olabilir.
    pub(crate) fn foresee(&self, programs: &[i64]) -> Result<()> {
        let (machines, list) = {
            let db = lock(&self.0.db);
            let mut machines = vec![];
            for m in machines::all(&db)? {
                machines.push((m.id, machines::seen(&db, Some(m.id))?));
            }
            (machines, shop::pick(db.sql(), "", [])?.into_iter().filter(|p| programs.contains(&p.id)).collect::<Vec<_>>())
        };
        let project = self.state().project.clone();
        let made = files::parallel(&list, |x| {
            let own = Project {
                result: None,
                released: project.released.iter().filter(|r| r.program == Some(x.id)).cloned().collect(),
                name: x.doc.project.clone(),
                ..project.clone()
            };
            let times: Vec<_> = machines.iter().filter_map(|(id, s)| took(&own, None, *id, s)).map(|(t, _)| t).collect();
            (times, own.released.first().and_then(|r| offers(&own, r, &machines[0].1).ok()).unwrap_or_default())
        });
        let db = lock(&self.0.db);
        let tx = db.sql().unchecked_transaction()?;
        for (x, (times, rests)) in list.iter().zip(made) {
            // Hesap sürerken program kesilmiş olabilir; kaydın son hâline eklenir.
            if let Some(now) = shop::program(db.sql(), x.id)? {
                shop::redoc(db.sql(), x.id, &ProgramDoc { times, rests, ..now.doc })?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Projedeki işin her makinedeki süresi ve maliyeti, yan yana.
    fn compare(&self) -> Result<Value> {
        let project = self.state().project.clone();
        let (machines, active) = {
            let db = lock(&self.0.db);
            let mut machines = vec![];
            for m in machines::all(&db)? {
                machines.push((m.clone(), machines::seen(&db, Some(m.id))?));
            }
            (machines, machines::active(&db))
        };
        let result = project.result.as_ref().filter(|_| !project.stale());
        ensure!(result.is_some() || !project.released.is_empty(), fail(Code::NoResult, &[]));
        let rows = files::parallel(&machines, |(m, s)| {
            let found = took(&project, result, m.id, s);
            json!({
                "id": m.id, "name": m.name, "kind": m.kind, "suits": found.is_some(), "seconds": found.as_ref().map(|f| f.1.seconds), "cost": found.as_ref().map(|f| f.0.cost),
                "sheets": found.as_ref().map(|f| f.1.sheets), "missing": found.map(|f| f.1.missing).unwrap_or_default(),
            })
        });
        Ok(json!({ "active": active, "rows": rows }))
    }
}

/// İşin bu makinedeki süresi ve maliyeti; makine bu kesim yöntemini yapamıyorsa yok.
fn took(p: &Project, r: Option<&crate::project::Outcome>, machine: i64, s: &Settings) -> Option<(Took, cost::Cost)> {
    let waste = p.quote.as_ref().unwrap_or(&s.quote).waste;
    if crate::sectors::method(&s.sector, &s.machine) != p.nest.method {
        return None;
    }
    let c = cost::of(p, r, true, s, s.lang(), waste).ok()?;
    Some((Took { machine, raw: c.raw_seconds, cost: c.total.value() }, c))
}

/// Yayımlanmış plakadan çıkabilecek artıklar, en değerlisi önde.
fn offers(p: &Project, r: &crate::project::Released, s: &Settings) -> Result<Vec<Offer>> {
    let (job, terms, layout) = p.work_released(r)?;
    let nest = r.nest.as_ref().unwrap_or(&p.nest);
    let credit = if nest.method == crate::project::Method::Roll { 1.0 } else { s.process.credit };
    let gross = r.plate.width * r.plate.height;
    let list = p.rests(nest, &job, &terms, &layout, &layout.sheets[0].id, s.process.remnant.clamp(10.0, 5000.0), 3)?;
    Ok(list.into_iter().map(|x| Offer { value: r.plate.cost.map(|c| c * x.area / gross * credit), rest: x }).collect())
}

/// `floor.…` komutları: bilgisayardaki pano, rapor ve öğrenen süre.
pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    match name {
        "floor.get" => {}
        "floor.compare" => return app.compare(),
        // Yayımlanan plakanın saklanan resmi.
        "floor.picture" => {
            let svg = kept::plain(lock(&app.0.db).sql(), arg(a, "program")?, "svg")?;
            return Ok(json!({ "svg": svg.map(|b| String::from_utf8_lossy(&b).into_owned()) }));
        }
        "floor.report" => return report::of(&lock(&app.0.db), arg(a, "days")?, clock()),
        "floor.learn" => {
            report::learn(&lock(&app.0.db), arg(a, "machine")?, &arg::<String>(a, "material")?, arg(a, "thickness")?, arg(a, "factor")?)?;
            return report::of(&lock(&app.0.db), arg(a, "days")?, clock());
        }
        // Ölçülen güç, seçili makinenin veya kaydın maliyet ayarına yazılır.
        "floor.power" => {
            report::power(&lock(&app.0.db), arg(a, "machine")?, arg(a, "power")?)?;
            return report::of(&lock(&app.0.db), arg(a, "days")?, clock());
        }
        "floor.move" | "floor.sort" => {
            let db = lock(&app.0.db);
            let tx = db.sql().unchecked_transaction()?;
            let machine: i64 = arg(a, "machine")?;
            machines::get(&db, machine)?;
            if name == "floor.sort" {
                db.sql().execute("UPDATE program SET rank = NULL WHERE machine IS ?1 OR (machine IS NULL AND ?1 = ?2)", [machine, machines::active(&db)])?;
            } else {
                let (program, place): (i64, Option<usize>) = (arg(a, "program")?, arg(a, "place")?);
                free(db.sql(), program)?;
                assign(db.sql(), program, machine)?;
                if let Some(place) = place {
                    let queue = queues(&db, &shop::orders(db.sql())?)?.remove(&machine).unwrap_or_default();
                    let mut ids: Vec<i64> = queue.iter().map(|(p, _)| p.id).filter(|id| *id != program).collect();
                    ids.insert(place.min(ids.len()), program);
                    for (rank, id) in ids.iter().enumerate() {
                        db.sql().execute("UPDATE program SET rank = ?2 WHERE id = ?1", params![id, rank as i64])?;
                    }
                }
            }
            tx.commit()?;
        }
        _ => {
            let what = name.strip_prefix("floor.").unwrap_or(name);
            let out = board::act(app, what, a)?;
            // Proje açıksa plakası da kesilmiş, bozuk parçası eksik görünür.
            app.reconcile()?;
            return Ok(json!({ "made": out, "board": board::view(app)? }));
        }
    }
    board::view(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gun_sayimi() {
        assert_eq!(day("1970-01-01"), Some(0));
        assert_eq!(day("2024-02-29"), Some(19_782));
        assert_eq!(day("2026-12-28"), Some(20_815));
        assert_eq!(day("2026-13-01"), None);
        assert_eq!(day("bozuk"), None);
    }

    /// 2026-12-28 pazartesidir.
    #[test]
    fn vardiya_hesabi() {
        let monday = 20_815 * DAY;
        let s = Shift { rest: 0, ..Shift::default() };
        // 08.00–18.00: akşam 17'de başlayan üç saatlik iş ertesi gün 10'da biter.
        assert_eq!(s.after(monday + 17 * 3600, 3.0 * 3600.0), monday + DAY + 10 * 3600);
        // Cuma akşamından pazartesiye geçer.
        assert_eq!(s.after(monday + 4 * DAY + 17 * 3600, 2.0 * 3600.0), monday + 7 * DAY + 9 * 3600);
        assert_eq!(s.within(monday, monday + 7 * DAY), 50.0 * 3600.0);
        // Bir saat mola: on saatlik vardiyada dokuz saat iş.
        assert_eq!(Shift::default().within(monday, monday + DAY).round(), 9.0 * 3600.0);
        // Gece vardiyası salıya sarkar; pazar gecesi başlayan yoktur.
        let night = Shift { start: 22 * 60, end: 6 * 60, rest: 0, ..Shift::default() };
        assert_eq!(night.within(monday, monday + DAY), 2.0 * 3600.0);
        assert_eq!(night.within(monday + DAY, monday + DAY + 12 * 3600), 6.0 * 3600.0);
        assert!(night.good() && !Shift { days: [false; 7], ..Shift::default() }.good() && !Shift { rest: 600, ..Shift::default() }.good());
    }
}
