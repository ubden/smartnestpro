//! Makinelerin okunan durumu: canlı panoya yazılır, istenirse kesim kaydını kendiliğinden tutar,
//! ölçülen elektriği kesime ve maliyete taşır. Okumanın kendisi [`snp_link::watch`]dadır.
//!
//! Buradan makineye hiçbir komut gitmez. Bağlantı kopunca durum "bilinmiyor" olur; "durdu" denmez.
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use snp_host::WEB;
use snp_link::{
    Error, Fault, vault,
    watch::{Reader, Reading, Source, State, Watch, open},
};

use crate::{
    App, Inner, arg,
    floor::{self, Run, Seen},
    lock,
    machines::{self, Machine},
    messages::{self, Code, fail},
    send,
    settings::{Db, Settings},
    shop,
};

/// Kesim kaydına makineden gelenler ve makinenin durum aralıkları. `energy` Wh, `metered` sn.
pub const SCHEMA: &str = "BEGIN;
ALTER TABLE sheet_run ADD COLUMN seen INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sheet_run ADD COLUMN halted INTEGER;
ALTER TABLE sheet_run ADD COLUMN finished INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sheet_run ADD COLUMN energy REAL NOT NULL DEFAULT 0;
ALTER TABLE sheet_run ADD COLUMN metered REAL NOT NULL DEFAULT 0;
CREATE TABLE machine_log(id INTEGER PRIMARY KEY, machine INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('unknown', 'idle', 'running', 'paused', 'fault')),
    started INTEGER NOT NULL, ended INTEGER NOT NULL, energy REAL NOT NULL DEFAULT 0) STRICT;
CREATE INDEX machine_log_ended ON machine_log(ended);
PRAGMA user_version = 6;
COMMIT;";

/// Son iyi okuma bundan (sn) eskiyse durum bilinmiyordur.
const STALE: i64 = 15;
/// Bundan kısa beklemeler (delme, takım ucu temizleme) duruş yazılmaz.
const PAUSE: i64 = 20;
/// Boşa geçiş bu kadar sürerse gerçektir.
const SETTLE: i64 = 3;
/// Kayıtla makine bu kadar uyuşmazsa operatöre söylenir.
const QUIET: i64 = 60;
/// Akım ölçerin eşiği bu kadar aralıksız geçilmeden durum değişmez: lazerin gücü kesimde iner çıkar.
const SMOOTH: i64 = 9;
/// Güç, iki okumanın arası en çok bu kadarsa ortalamayla toplanır; uzunsa sayaca bakılır.
const NEAR: i64 = 10;
/// Durum aralığı ve enerji bu kadar sn'de bir diske yazılır.
const FLUSH: i64 = 15;

/// Bir makineden okunacaklar.
#[derive(Clone, Default, PartialEq)]
struct Plan {
    watch: Source,
    meter: Source,
    follow: bool,
}

impl Plan {
    fn of(m: &Machine) -> Self {
        let ready = |s: &Source| if s.ready() { s.clone() } else { Source::default() };
        let watch = ready(&m.watch);
        // Durum zaten akım ölçerden okunuyorsa ikinci ölçer aynı elektriği iki kez sayardı.
        let meter = if watch.kind == Reader::Shelly { Source::default() } else { ready(&m.meter) };
        Self { watch, meter, follow: m.follow }
    }

    fn any(&self) -> bool {
        self.watch.kind != Reader::None || self.meter.kind != Reader::None
    }
}

/// Makinenin bir programı çalıştırması: çalışmaya başladığı andan boşa geçtiği ana.
struct Episode {
    name: String,
    from: i64,
    /// Başlangıcı görüldü mü, yoksa okuma ortasında mı başladı?
    whole: bool,
    to: Option<i64>,
    finished: Option<bool>,
    /// Kesim kaydı açıldı. Operatör onu geri alırsa kendiliğinden yeniden açılmaz.
    used: bool,
    /// Bitişi kayda işlendi.
    told: bool,
}

struct Power {
    at: i64,
    watts: f64,
    counter: Option<f64>,
    run: Option<i64>,
}

struct Span {
    id: i64,
    state: State,
    to: i64,
    energy: f64,
}

/// Kayıt silinince okuyan iş parçacıklarına dur der.
#[derive(Default)]
struct Leash(Arc<AtomicBool>);

impl Drop for Leash {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

#[derive(Default)]
struct Spot {
    plan: Plan,
    leash: Leash,
    reading: Reading,
    /// Son iyi okumanın ve şimdiki durumun başladığı anlar; 0: henüz okunmadı.
    at: i64,
    since: i64,
    /// Akım ölçerin henüz kesinleşmemiş durumu ve ne zamandır öyle olduğu.
    raw: (State, i64),
    fault: Option<Error>,
    episode: Option<Episode>,
    /// Program açılırken süren kayda bakıldı mı?
    adopted: bool,
    power: Option<Power>,
    meter_fault: Option<Error>,
    span: Option<Span>,
    /// Kesim kayıtlarına yazılmayı bekleyen enerji (Wh) ve süresi (sn).
    due: BTreeMap<i64, (f64, f64)>,
    flushed: i64,
}

#[derive(Default)]
pub struct Live {
    /// Kilit sırası: önce bu, sonra veritabanı.
    spots: Mutex<BTreeMap<i64, Spot>>,
}

// ---------------------------------------------------------------- okuma

/// Okunacak makineleri ayarla eşitler; arka planda ve makine kaydedilince çağrılır.
pub fn tick(app: &App) -> Result<()> {
    if WEB {
        return Ok(());
    }
    let want: BTreeMap<i64, Plan> = machines::all(&lock(&app.0.db))?.iter().map(|m| (m.id, Plan::of(m))).filter(|(_, p)| p.any()).collect();
    let mut spots = lock(&app.0.watch.spots);
    let before = spots.len();
    spots.retain(|id, s| want.get(id).is_some_and(|p| (&p.watch, &p.meter) == (&s.plan.watch, &s.plan.meter)));
    let mut news = spots.len() != before;
    for (id, plan) in want {
        let s = spots.entry(id).or_default();
        if s.plan.any() {
            s.plan.follow = plan.follow;
            continue;
        }
        news = true;
        for (source, meter) in [(&plan.watch, false), (&plan.meter, true)] {
            if source.kind != Reader::None {
                let (weak, source, stop) = (Arc::downgrade(&app.0), source.clone(), s.leash.0.clone());
                std::thread::spawn(move || listen(&weak, id, meter, &source, &stop));
            }
        }
        s.plan = plan;
    }
    drop(spots);
    if news {
        app.0.board.changed();
    }
    Ok(())
}

/// Bir cihazı, bağlantısı kaldırılana veya program kapanana kadar okur.
fn listen(weak: &Weak<Inner>, id: i64, meter: bool, source: &Source, stop: &AtomicBool) {
    let (mut way, mut wait): (Option<Box<dyn Watch>>, u64) = (None, 0);
    while !stop.load(Ordering::Acquire) {
        let read = match &mut way {
            Some(w) => w.read(),
            None => secret_of(source).and_then(|p| open(source, &p)).and_then(|mut w| {
                let r = w.read()?;
                way = Some(w);
                Ok(r)
            }),
        };
        let Some(inner) = weak.upgrade() else { return };
        let pause = if read.is_ok() {
            wait = 0;
            source.kind.every()
        } else {
            // Kapalı makine dakikada birden sık aranmaz.
            way = None;
            wait = (wait * 2).clamp(5, 60);
            wait
        };
        saw(&App(inner), id, meter, stop, read);
        for _ in 0..pause * 4 {
            if stop.load(Ordering::Acquire) || weak.strong_count() == 0 {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

fn secret_of(s: &Source) -> snp_link::Result<String> {
    if s.secret.is_empty() {
        return Ok(String::new());
    }
    vault::get(&s.secret).ok_or_else(|| Error { fault: Fault::Auth, detail: String::new(), left: false })
}

fn saw(app: &App, id: i64, meter: bool, stop: &AtomicBool, r: snp_link::Result<Reading>) {
    let t = floor::clock();
    let mut spots = lock(&app.0.watch.spots);
    // Okuma sürerken ayar değiştiyse bu sonuç eski cihazındır.
    let Some(s) = spots.get_mut(&id).filter(|_| !stop.load(Ordering::Acquire)) else { return };
    let news = {
        let db = lock(&app.0.db);
        s.step(&db, id, meter, r, t).unwrap_or(News::Seen)
    };
    drop(spots);
    if news == News::Recorded {
        app.0.board.dirty.store(true, Ordering::Release);
    }
    if news != News::Same {
        app.0.board.changed();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum News {
    Same,
    /// Ekranda görünen değişti.
    Seen,
    /// Kesim kaydı değişti.
    Recorded,
}

// ---------------------------------------------------------------- durum

/// Okunan ad, bu makinede kesilmeyi bekleyen tek bir programın mı? Kimliği ve numarası döner.
fn known(db: &Connection, machine: i64, name: &str) -> Result<Option<(i64, String)>> {
    let small = |s: &str| s.trim().to_lowercase();
    let stem = |s: &str| s.rsplit_once('.').map_or(s, |x| x.0).to_owned();
    let name = small(name);
    if name.is_empty() {
        return Ok(None);
    }
    let sql = "SELECT p.id, p.number, coalesce(json_extract(d.json, '$.name'), '') FROM program p
        LEFT JOIN delivery d ON d.program = p.id AND d.state = 'sent' AND json_extract(d.json, '$.number') = p.number
            AND json_extract(d.json, '$.place.at') = 'machine' AND json_extract(d.json, '$.place.id') = ?1
        WHERE p.state = 'released' AND NOT EXISTS (SELECT 1 FROM sheet_run r WHERE r.program = p.id AND r.machine <> ?1)";
    let mut found: BTreeMap<i64, String> = BTreeMap::new();
    for (id, number, sent) in shop::rows(db, sql, [machine], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
        let (own, sent) = (small(&number), small(&sent));
        if [&name, &stem(&name)].contains(&&own) || !sent.is_empty() && (name == sent || stem(&name) == stem(&sent)) {
            found.insert(id, number);
        }
    }
    // İki programa birden uyan ad hiçbirini göstermez.
    Ok(if found.len() == 1 { found.pop_first() } else { None })
}

fn live(db: &Connection, machine: i64) -> Result<Option<Run>> {
    Ok(floor::runs(db, "WHERE r.machine = ?1 AND r.state <> 'done'", [machine])?.pop())
}

/// Başlangıcı makineden görülen kesimi kaydeder.
pub fn begin(db: &Db, program: i64, machine: i64, from: i64, seen: Seen) -> Result<Value> {
    let out = floor::act(db, "start", &json!({ "program": program, "machine": machine }), from)?;
    db.sql()
        .execute("UPDATE sheet_run SET seen = ?3 WHERE program = ?1 AND state <> 'done' AND seen = 0 AND started = ?2", params![program, from, seen as i64])?;
    Ok(out)
}

/// Operatör "başladı" dedi; makine o programı zaten çalıştırıyorsa ne zamandan beri?
pub fn begun(app: &App, program: i64, machine: i64) -> Result<Option<(i64, Seen)>> {
    let spots = lock(&app.0.watch.spots);
    let Some((e, s)) = spots.get(&machine).and_then(|s| Some((s.episode.as_ref()?, s))) else { return Ok(None) };
    let going = s.fresh(floor::clock()) && !e.used && e.to.is_none();
    let own = going && known(lock(&app.0.db).sql(), machine, &e.name)?.is_some_and(|p| p.0 == program);
    Ok(own.then_some((e.from, e.seen())))
}

impl Episode {
    fn seen(&self) -> Seen {
        if self.whole { Seen::Whole } else { Seen::Part }
    }
}

impl Spot {
    fn fresh(&self, t: i64) -> bool {
        self.at > 0 && t - self.at <= STALE
    }

    fn state(&self, t: i64) -> State {
        if self.fresh(t) { self.reading.state } else { State::Unknown }
    }

    fn step(&mut self, db: &Db, id: i64, meter: bool, r: snp_link::Result<Reading>, t: i64) -> Result<News> {
        let mut news = News::Same;
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                let place = if meter { &mut self.meter_fault } else { &mut self.fault };
                let first = place.as_ref().is_none_or(|old| old.fault != e.fault);
                *place = Some(e);
                self.mark(db.sql(), id, t, 0.0)?;
                return Ok(if first { News::Seen } else { News::Same });
            }
        };
        let run = live(db.sql(), id)?;
        let wh = self.measure(r.watts, r.energy, run.as_ref().filter(|r| r.halted.is_none()), t);
        if meter {
            self.meter_fault = None;
        } else {
            news = self.follow(db, id, r, run, t)?;
        }
        self.mark(db.sql(), id, t, wh)?;
        Ok(news)
    }

    /// Yeni durumu işler; `follow` açıksa kesim kaydını da tutar.
    fn follow(&mut self, db: &Db, id: i64, mut r: Reading, run: Option<Run>, t: i64) -> Result<News> {
        let gap = !self.fresh(t);
        let before = if gap { State::Unknown } else { self.reading.state };
        if self.plan.watch.kind == Reader::Shelly {
            if self.raw.0 != r.state {
                self.raw = (r.state, t);
            }
            if before != State::Unknown && t - self.raw.1 < SMOOTH {
                r.state = before;
            }
        }
        let shown = (&self.reading.state, &self.reading.program, &self.reading.fault) != (&r.state, &r.program, &r.fault);
        let back = self.fault.take().is_some();
        let mut news = if shown || back || gap { News::Seen } else { News::Same };
        if r.state != before {
            self.since = t;
        }
        let ended = self.episode(&r, before, t);
        self.reading = r;
        self.at = t;
        if self.plan.watch.kind == Reader::Shelly {
            return Ok(news);
        }

        let mut run = run;
        // Boşa geçtiği hiç görülmeden yeni program başladı: öncekinin bitişi şimdi işlenir.
        if let Some(e) = ended
            && self.finish(db, id, e, &mut run)?.1
        {
            news = News::Recorded;
        }
        let state = self.reading.state;
        if let Some(e) = &mut self.episode
            && let Some((program, _)) = known(db.sql(), id, &e.name)?
        {
            e.used |= run.as_ref().is_some_and(|r| r.program == program);
            let running = matches!(state, State::Running | State::Paused) && e.to.is_none() || state == State::Idle && e.finished == Some(true);
            if self.plan.follow && run.is_none() && running && !e.used {
                does(db, |db| begin(db, program, id, e.from, e.seen()))?;
                (e.used, e.told) = (true, false);
                news = News::Recorded;
                run = live(db.sql(), id)?;
            }
            if self.plan.follow
                && let Some(r) = run.as_ref().filter(|r| r.program == program)
            {
                let still = t - self.since;
                let reason = if state == State::Fault { "fault" } else { "signal" };
                match state {
                    State::Running if r.halted.is_some() && !r.finished || r.stop.as_ref().is_some_and(|s| s.started < self.since) => {
                        floor::carry(db.sql(), r, self.since)?;
                        news = News::Recorded;
                    }
                    State::Paused | State::Fault if e.to.is_none() && r.halted.is_none() && still >= PAUSE && r.stop.is_none() => {
                        floor::halt(db.sql(), r, reason, &self.reading.fault, self.since)?;
                        news = News::Recorded;
                    }
                    State::Fault if r.stop.as_ref().is_some_and(|s| s.reason == "signal") => {
                        floor::halt(db.sql(), r, reason, &self.reading.fault, self.since)?;
                        news = News::Recorded;
                    }
                    _ => {}
                }
            }
        }
        if state == State::Idle
            && t - self.since >= SETTLE
            && let Some(e) = self.episode.take_if(|e| e.to.is_some() && !e.told)
        {
            let (e, did) = self.finish(db, id, e, &mut run)?;
            self.episode = Some(e);
            news = if did { News::Recorded } else { news };
        }
        // Program kapalıyken veya bağlantı yokken makine durmuş: ne zaman ve nasıl bittiği bilinmez, sorulur.
        if !std::mem::replace(&mut self.adopted, state != State::Unknown)
            && self.plan.follow
            && state == State::Idle
            && self.episode.is_none()
            && let Some(r) = run.filter(|r| r.seen != Seen::Told && r.halted.is_none() && r.stop.is_none())
        {
            db.sql().execute("UPDATE sheet_run SET halted = ?2, seen = ?3 WHERE id = ?1", params![r.id, t, Seen::Part as i64])?;
            news = News::Recorded;
        }
        Ok(news)
    }

    /// Program çalışmasını izler; yerini yenisine bırakan ve bitişi henüz işlenmeyen eskisini döndürür.
    fn episode(&mut self, r: &Reading, before: State, t: i64) -> Option<Episode> {
        let same = |e: &Episode| e.name.is_empty() || r.program.is_empty() || e.name.eq_ignore_ascii_case(&r.program);
        match (r.state, &mut self.episode) {
            (State::Running | State::Paused, Some(e)) if same(e) && e.finished != Some(true) && !e.told => {
                // Bir anlık boşa geçiş programı bitirmez.
                e.to = None;
                if e.name.is_empty() {
                    e.name.clone_from(&r.program);
                }
            }
            (State::Running | State::Paused, old) => {
                let whole = r.state == State::Running && before != State::Unknown;
                let new = Episode { name: r.program.clone(), from: t, whole, to: None, finished: None, used: false, told: false };
                let old = old.replace(new);
                // Arada okunamadıysa öncekinin ne zaman bittiği bilinmez.
                return old.filter(|e| !e.told).map(|e| Episode { whole: e.whole && (e.to.is_some() || before != State::Unknown), to: e.to.or(Some(t)), ..e });
            }
            (State::Idle, Some(e)) => {
                if e.to.is_none() {
                    e.to = Some(t);
                    // Arada okunamadıysa ne zaman bittiği bilinmez.
                    e.whole &= before != State::Unknown;
                }
                if same(e) {
                    e.finished = e.finished.or(r.finished);
                }
            }
            _ => {}
        }
        None
    }

    /// Makine boşa geçti: kaydın süresi o anda durur. Program sonuna kadar gittiyse ve ayrılacak artık
    /// yoksa plaka kesildi sayılır; yoksa operatöre sorulur.
    fn finish(&self, db: &Db, id: i64, mut e: Episode, run: &mut Option<Run>) -> Result<(Episode, bool)> {
        e.told = true;
        let Some(r) = run.as_ref().filter(|r| self.plan.follow && r.halted.is_none() && e.to.is_some_and(|to| to > r.started)) else { return Ok((e, false)) };
        if known(db.sql(), id, &e.name)?.is_none_or(|p| p.0 != r.program) {
            return Ok((e, false));
        }
        let (to, good) = (e.to.unwrap_or_default(), e.finished == Some(true));
        let seen = if r.seen == Seen::Told || e.whole { r.seen } else { Seen::Part };
        db.sql().execute("UPDATE sheet_run SET halted = ?2, finished = ?3, seen = ?4 WHERE id = ?1", params![r.id, to, good, seen as i64])?;
        let whole = shop::program(db.sql(), r.program)?.is_some_and(|p| p.doc.rests.is_empty());
        if good && whole {
            // Operatör "başladı"ya geç bastıysa süre çok kısa çıkar; ölçü sayılmaz.
            let late = seen == Seen::Told && r.estimated > 0.0 && (r.work(to) as f64) < 0.4 * r.estimated;
            let a = json!({ "program": r.program, "remnants": [], "counted": seen != Seen::Part && !late });
            // Stok kaydı uymuyorsa (plaka silinmiş gibi) kendiliğinden kapanmaz, operatör görür.
            does(db, |db| floor::act(db, "done", &a, to)).ok();
        }
        *run = live(db.sql(), id)?;
        Ok((e, true))
    }

    // ------------------------------------------------------------ elektrik

    /// Son okumadan beri harcanan (Wh); süren kesime de yazılır.
    fn measure(&mut self, watts: Option<f64>, counter: Option<f64>, run: Option<&Run>, t: i64) -> f64 {
        let Some(watts) = watts else { return 0.0 };
        let run = run.map(|r| r.id);
        let old = self.power.replace(Power { at: t, watts, counter, run });
        let Some(p) = old.filter(|p| t > p.at) else { return 0.0 };
        let seconds = t - p.at;
        let (wh, own) = if seconds <= NEAR {
            ((p.watts + watts) / 2.0 * seconds as f64 / 3600.0, run.or(p.run))
        } else {
            // Bağlantı kopukken sayaç saymaya devam etti. Sıfırlandıysa baştan başlamıştır.
            let Some((a, b)) = p.counter.zip(counter) else { return 0.0 };
            (if b >= a { b - a } else { b }, run.filter(|r| p.run == Some(*r)))
        };
        // Geri besleyen sürücü ölçeri eksiye götürebilir; harcanan eksi olmaz.
        let wh = wh.max(0.0);
        if let Some(own) = own {
            let due = self.due.entry(own).or_default();
            *due = (due.0 + wh, due.1 + seconds as f64);
        }
        wh
    }

    /// Makinenin durum aralığını uzatır veya yenisini açar.
    fn mark(&mut self, db: &Connection, id: i64, t: i64, wh: f64) -> Result<()> {
        let state = self.state(t);
        let metered = self.power.as_ref().is_some_and(|p| t - p.at <= STALE);
        let mut write = t - self.flushed >= FLUSH;
        match &mut self.span {
            Some(x) if x.state == state && t - x.to <= 2 * STALE => (x.to, x.energy) = (t.max(x.to), x.energy + wh),
            old => {
                if let Some(x) = old.take() {
                    // Önceki durum, yenisi görülene kadar sürmüştür; arada okunamadıysa bilinmez.
                    let to = if t - x.to <= STALE { t.max(x.to) } else { x.to };
                    db.execute("UPDATE machine_log SET ended = ?2, energy = ?3 WHERE id = ?1", params![x.id, to, x.energy])?;
                }
                if state != State::Unknown || metered {
                    let name = serde_json::to_value(state)?;
                    db.execute("INSERT INTO machine_log(machine, state, started, ended) VALUES (?1, ?2, ?3, ?3)", params![id, name.as_str(), t])?;
                    self.span = Some(Span { id: db.last_insert_rowid(), state, to: t, energy: wh });
                }
                write = true;
            }
        }
        if write {
            self.flushed = t;
            if let Some(x) = &self.span {
                db.execute("UPDATE machine_log SET ended = ?2, energy = ?3 WHERE id = ?1", params![x.id, x.to, x.energy])?;
            }
            for (run, (energy, time)) in std::mem::take(&mut self.due) {
                db.execute("UPDATE sheet_run SET energy = energy + ?2, metered = metered + ?3 WHERE id = ?1", params![run, energy, time])?;
            }
        }
        Ok(())
    }
}

/// Tek işlem: yarıda kalan kayıt değişikliği geri alınır.
fn does(db: &Db, f: impl FnOnce(&Db) -> Result<Value>) -> Result<()> {
    let tx = db.sql().unchecked_transaction()?;
    f(db)?;
    Ok(tx.commit()?)
}

// ---------------------------------------------------------------- ekran

/// Pano, makinelerin okunan durumuyla birlikte. Bilgisayar da telefonlar da bunu görür.
pub fn floor(app: &App, t: i64) -> Result<Value> {
    let spots = lock(&app.0.watch.spots);
    let db = lock(&app.0.db);
    let mut out = floor::view(&db, t)?;
    let settings: Settings = db.get("settings");
    for m in out["machines"].as_array_mut().into_iter().flatten() {
        let Some(s) = m["id"].as_i64().and_then(|id| spots.get(&id)) else { continue };
        let id = m["id"].as_i64().unwrap_or_default();
        let title = machines::get(&db, id)?.title(settings.lang());
        m["signal"] = s.show(db.sql(), id, &title, t, &settings.language)?;
    }
    Ok(out)
}

impl Spot {
    fn show(&self, db: &Connection, id: i64, title: &str, t: i64, language: &str) -> Result<Value> {
        let r = &self.reading;
        // Eşiği yazılmamış ölçer çalışıp çalışmadığını söylemez; "bilinmiyor" demek arıza sanılır.
        let silent = self.plan.watch.kind == Reader::None || self.plan.watch.kind == Reader::Shelly && self.plan.watch.watts <= 0.0;
        let fresh = self.fresh(t);
        let tell = |e: &Error| explain(e, title, language);
        let watts = self.power.as_ref().filter(|p| t - p.at <= STALE).map(|p| p.watts);
        Ok(json!({
            "state": (!silent).then_some(self.state(t)), "at": (self.at > 0).then_some(self.at), "since": fresh.then_some(self.since),
            "program": if fresh && r.state != State::Idle { &r.program } else { "" }, "percent": r.percent.filter(|_| fresh), "line": r.line.filter(|_| fresh), "fault": if fresh { &r.fault } else { "" },
            "watts": watts, "follow": self.plan.follow, "error": self.fault.as_ref().filter(|_| !fresh).map(tell),
            "meter_error": self.meter_fault.as_ref().filter(|_| watts.is_none()).map(tell), "prompt": self.prompt(db, id, t)?,
        }))
    }

    /// Makine ile kayıt uyuşmuyorsa operatöre sorulacak.
    fn prompt(&self, db: &Connection, id: i64, t: i64) -> Result<Value> {
        let run = live(db, id)?;
        if let Some(at) = run.as_ref().and_then(|r| r.halted) {
            return Ok(json!({ "what": "done", "at": at, "finished": run.is_some_and(|r| r.finished) }));
        }
        if !self.fresh(t) {
            return Ok(Value::Null);
        }
        let (state, long) = (self.reading.state, t - self.since >= QUIET);
        let running = state == State::Running;
        let own = self.episode.as_ref().filter(|e| e.to.is_none());
        let program = own.map(|e| known(db, id, &e.name)).transpose()?.flatten();
        let name = own.map_or("", |e| &e.name);
        Ok(match (run, program) {
            (Some(r), Some((p, _))) if r.program == p => Value::Null,
            (Some(_), p) if running && !name.is_empty() => json!({ "what": "other", "name": name, "number": p.map(|p| p.1) }),
            (Some(r), _) if state == State::Idle && r.state == "running" && long && t - r.started >= QUIET => json!({ "what": "quiet" }),
            (None, Some((p, number))) if own.is_some_and(|e| !e.used) => json!({ "what": "start", "program": p, "number": number }),
            (None, _) if running && long => json!({ "what": "busy", "name": name }),
            _ => Value::Null,
        })
    }
}

/// Okunamayan makinenin kullanıcıya anlatımı.
fn explain(e: &Error, title: &str, language: &str) -> String {
    let code = match e.fault {
        Fault::Auth => Code::WatchAuth,
        Fault::Missing => Code::WatchMissing,
        Fault::Refused | Fault::Damaged | Fault::Denied => Code::WatchRefused,
        f => return send::explain(f, title, "", &e.detail, language),
    };
    messages::text(code, &[&title, &if e.detail.is_empty() { "-" } else { &e.detail }], language)
}

/// Kaydedilen okuma yerinin parolası; cihaz değiştiyse eskisi oraya gönderilmez.
pub fn secret(old: &Source, new: &mut Source, typed: Option<&str>) -> bool {
    let (name, forgets) = send::hide(&old.secret, typed.or((!same(old, new)).then_some("")));
    new.secret = name;
    forgets
}

fn same(a: &Source, b: &Source) -> bool {
    (a.kind, &a.host, &a.user) == (b.kind, &b.host, &b.user)
}

pub fn check(m: &Machine) -> Result<()> {
    for s in [&m.watch, &m.meter] {
        ensure!((0.0..=1e7).contains(&s.watts), fail(Code::BadNumber, &[&s.watts]));
    }
    ensure!(matches!(m.meter.kind, Reader::None | Reader::Shelly), fail(Code::BadNumber, &[&"meter"]));
    Ok(())
}

/// `watch.…` komutları: ayar ekranındaki deneme. Yalnız bilgisayardan.
pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    ensure!(!WEB, fail(Code::DesktopOnly, &[]));
    ensure!(name == "watch.test", anyhow::anyhow!("bilinmeyen komut: {name}"));
    let source: Source = arg(a, "source")?;
    let (language, saved) = {
        let db = lock(&app.0.db);
        let saved = a["machine"].as_i64().filter(|id| *id != 0).map(|id| machines::get(&db, id)).transpose()?;
        (db.get::<Settings>("settings").language, saved)
    };
    let saved = saved.map(|m| if a["meter"] == true { m.meter } else { m.watch }).filter(|s| same(s, &source));
    let password = a["password"].as_str().map_or_else(|| saved.as_ref().map_or_else(|| Ok(String::new()), secret_of), |p| Ok(p.to_owned()));
    let title = a["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&source.host);
    Ok(match password.and_then(|p| snp_link::watch::test(&source, &p)) {
        Ok((reading, devices)) => json!({ "ok": true, "reading": reading, "devices": devices }),
        Err(e) => json!({ "ok": false, "fault": e.fault, "message": explain(&e, title, &language) }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zamanı testin ilerlettiği atölye: 1 numaralı makine ve sırasında bekleyen programlar.
    struct Shop {
        db: Db,
        spot: Spot,
        t: i64,
        dir: std::path::PathBuf,
    }

    impl Drop for Shop {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.dir).ok();
        }
    }

    fn sees(state: State, program: &str) -> Reading {
        Reading { state, program: program.into(), ..Default::default() }
    }

    fn ended(program: &str) -> Reading {
        Reading { finished: Some(true), ..sees(State::Idle, program) }
    }

    impl Shop {
        fn new(name: &str, kind: Reader, follow: bool) -> Self {
            let dir = std::env::temp_dir().join(format!("snp-izle-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let db = Db::open(&dir.join("ayarlar.db")).unwrap();
            let watch = Source { kind, host: "makine".into(), watts: 1000.0, ..Default::default() };
            Self { db, spot: Spot { plan: Plan { watch, follow, ..Default::default() }, ..Default::default() }, t: 1_800_000_000, dir }
        }

        /// Makineye `file` adıyla gönderilmiş, 100 saniyelik program; `rest`: kesince artık ayrılabilir.
        fn program(&self, number: &str, file: &str, rest: bool) -> i64 {
            let rests = if rest {
                json!([{ "rest": { "at": [0, 0], "width": 500, "height": 300, "area": 150_000, "outline": [] }, "value": null }])
            } else {
                json!([])
            };
            let doc = json!({ "times": [{ "machine": 1, "raw": 100.0, "cost": 1.0 }], "rests": rests, "parts": [] });
            let sql = "INSERT INTO program(number, project, state, released, json) VALUES (?1, 'p', 'released', '2026-12-29', ?2)";
            self.db.sql().execute(sql, params![number, doc.to_string()]).unwrap();
            let id = self.db.sql().last_insert_rowid();
            if !file.is_empty() {
                let d = json!({ "place": { "at": "machine", "id": 1 }, "name": file, "number": number });
                self.db
                    .sql()
                    .execute("INSERT INTO delivery(state, program, sha, due, json) VALUES ('sent', ?1, 'x', 0, ?2)", params![id, d.to_string()])
                    .unwrap();
            }
            id
        }

        /// `seconds` boyunca iki saniyede bir aynı şey okunur.
        fn read(&mut self, seconds: i64, r: &Reading) -> News {
            let mut news = News::Same;
            for _ in 0..(seconds / 2).max(1) {
                self.t += 2;
                news = news.max(self.spot.step(&self.db, 1, false, Ok(r.clone()), self.t).unwrap());
            }
            news
        }

        fn lost(&mut self, seconds: i64) {
            for _ in 0..seconds / 5 {
                self.t += 5;
                let e = Error { fault: Fault::Unreachable, detail: String::new(), left: false };
                self.spot.step(&self.db, 1, false, Err(e), self.t).unwrap();
            }
        }

        fn act(&self, what: &str, a: Value) {
            floor::act(&self.db, what, &a, self.t).unwrap();
        }

        fn run(&self) -> Option<Run> {
            live(self.db.sql(), 1).unwrap()
        }

        fn past(&self, program: i64) -> Run {
            floor::runs(self.db.sql(), "WHERE r.program = ?1", [program]).unwrap().pop().unwrap()
        }

        fn stops(&self) -> Vec<(String, i64)> {
            shop::rows(self.db.sql(), "SELECT reason, coalesce(ended - started, -1) FROM stop ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        }

        fn state(&self, program: i64) -> String {
            shop::program(self.db.sql(), program).unwrap().unwrap().state
        }

        fn show(&self) -> Value {
            self.spot.show(self.db.sql(), 1, "Lazer", self.t, "tr").unwrap()
        }

        fn asks(&self) -> String {
            self.show()["prompt"]["what"].as_str().unwrap_or_default().to_owned()
        }
    }

    #[test]
    fn a_cut_is_recorded_by_itself() {
        let mut s = Shop::new("tam", Reader::Duet, true);
        let p = s.program("N-0001", "N-0001.nc", false);
        assert_eq!(s.read(10, &sees(State::Idle, "")), News::Seen);
        assert_eq!(s.run().map(|r| r.id), None);
        // Aracı adı büyük harfe çevirmiş olabilir.
        assert_eq!(s.read(60, &sees(State::Running, "N-0001.NC")), News::Recorded);
        let r = s.run().unwrap();
        assert_eq!((r.program, r.seen, r.started, r.state.as_str()), (p, Seen::Whole, s.t - 58, "running"));
        // Kısa bekleme duruş değildir, uzunu başladığı andan yazılır.
        s.read(10, &sees(State::Paused, "N-0001.nc"));
        s.read(10, &sees(State::Running, "N-0001.nc"));
        assert_eq!(s.stops(), []);
        s.read(40, &sees(State::Paused, "N-0001.nc"));
        assert_eq!((s.run().unwrap().state, s.run().unwrap().work(s.t)), ("paused".into(), 80));
        s.read(20, &sees(State::Running, "N-0001.nc"));
        assert_eq!(s.stops(), [("signal".to_owned(), 40)]);
        assert_eq!(s.read(10, &ended("N-0001.nc")), News::Recorded);
        let r = s.past(p);
        assert_eq!((s.state(p).as_str(), r.state.as_str(), r.counted, r.work(s.t), r.ended), ("cut", "done", true, 100, Some(s.t - 8)));
        // Geri alınan kesim, makine hâlâ aynı şeyi söylüyor diye yeniden yazılmaz.
        shop::uncut(s.db.sql(), p).unwrap();
        s.read(60, &ended("N-0001.nc"));
        assert_eq!((s.state(p).as_str(), s.run().is_none(), s.asks().as_str()), ("released", true, ""));
    }

    #[test]
    fn what_the_machine_does_not_tell_is_asked() {
        let mut s = Shop::new("sor", Reader::Fluidnc, true);
        let (a, b) = (s.program("N-0001", "N-0001.nc", false), s.program("N-0002", "N-0002.nc", true));
        s.read(4, &sees(State::Idle, ""));
        s.read(50, &sees(State::Running, "N-0001.nc"));
        // Sonuna varmadan boşa geçti: kesildi denmez, süre orada durur.
        s.read(30, &sees(State::Idle, "N-0001.nc"));
        let r = s.run().unwrap();
        assert_eq!((s.state(a).as_str(), r.halted, r.finished, r.work(s.t), s.asks().as_str()), ("released", Some(s.t - 28), false, 50, "done"));
        // Aynı program yeniden çalıştı: arada geçen süre nedeni yazılmamış duruştur.
        s.read(20, &sees(State::Running, "N-0001.nc"));
        assert_eq!((s.run().unwrap().halted, s.stops(), s.asks().as_str()), (None, vec![("signal".to_owned(), 30)], ""));
        s.read(30, &sees(State::Idle, "N-0001.nc"));
        // Operatör nedenini söyledi: duruş makinenin durduğu anda başlamıştır; makine boşta diye yeniden sorulmaz.
        s.act("stop", json!({ "program": a, "reason": "gas" }));
        s.read(10, &sees(State::Idle, "N-0001.nc"));
        assert_eq!((s.run().unwrap().work(s.t), s.asks().as_str()), (70, ""));
        s.act("done", json!({ "program": a, "remnants": [] }));
        assert_eq!(s.past(a).work(s.t), 70);

        // Bitti ama ayrılabilecek artık var: plaka operatörün yanıtını bekler.
        s.read(40, &sees(State::Running, "N-0002.nc"));
        s.read(40, &ended("N-0002.nc"));
        let r = s.run().unwrap();
        assert_eq!((r.program, r.finished, s.state(b).as_str(), s.asks().as_str()), (b, true, "released", "done"));
        s.act("done", json!({ "program": b, "remnants": [{ "index": 0 }] }));
        let r = s.past(b);
        assert_eq!((r.work(s.t), r.counted, shop::stocks(s.db.sql()).unwrap().len()), (40, true, 1));
    }

    #[test]
    fn the_next_sheet_starts_before_the_answer() {
        let mut s = Shop::new("ardarda", Reader::Mtconnect, true);
        let (a, b) = (s.program("N-0001", "N-0001.nc", true), s.program("N-0002", "N-0002.nc", false));
        s.read(4, &sees(State::Idle, ""));
        s.read(30, &sees(State::Running, "N-0001.nc"));
        // Arada boşa geçtiği görülmedi.
        s.read(30, &sees(State::Running, "N-0002.nc"));
        let r = s.run().unwrap();
        assert_eq!((r.program, r.finished, r.work(s.t), s.asks().as_str()), (a, false, 30, "done"));
        s.act("done", json!({ "program": a, "remnants": [] }));
        s.read(2, &sees(State::Running, "N-0002.nc"));
        // İkincisi yanıt geldiği anda değil, makinede başladığı anda başlamıştır.
        let r = s.run().unwrap();
        assert_eq!((r.program, r.seen, r.work(s.t)), (b, Seen::Whole, 30));
        // O da bitmiş, üçüncüsü yok.
        s.read(6, &ended("N-0002.nc"));
        assert_eq!((s.state(b).as_str(), s.past(b).work(s.t)), ("cut", 32));
    }

    #[test]
    fn a_lost_connection_is_not_a_stop() {
        let mut s = Shop::new("kopuk", Reader::Linuxcnc, true);
        let p = s.program("N-0001", "", false);
        s.read(4, &sees(State::Idle, ""));
        s.read(20, &sees(State::Running, "N-0001.ngc"));
        s.lost(10);
        assert_eq!((&s.show()["state"], &s.show()["error"]), (&json!("running"), &Value::Null));
        s.lost(60);
        let v = s.show();
        assert_eq!((&v["state"], &v["program"], &v["prompt"]), (&json!("unknown"), &json!(""), &Value::Null));
        assert!(v["error"].as_str().unwrap().contains("Lazer"), "{v}");
        let r = s.run().unwrap();
        assert_eq!((r.state.as_str(), r.halted, r.work(s.t)), ("running", None, 88));
        // Bağlantı geldiğinde makine boştaydı: kesim ne zaman bitti bilinmez; sorulur, süresi ölçü sayılmaz.
        s.read(10, &sees(State::Idle, "N-0001.ngc"));
        let r = s.run().unwrap();
        assert_eq!((r.program, r.halted.is_some(), r.seen, s.asks().as_str()), (p, true, Seen::Part, "done"));
        s.act("done", json!({ "program": p, "remnants": [] }));
        assert!(!s.past(p).counted);
        // Durum kaydında kopuk süre boşta veya çalışıyor görünmez.
        let known: i64 = s.db.sql().query_row("SELECT sum(ended - started) FROM machine_log", [], |r| r.get(0)).unwrap();
        assert!((30..=50).contains(&known), "{known}");
    }

    #[test]
    fn the_program_was_closed_meanwhile() {
        let mut s = Shop::new("kapandi", Reader::Duet, true);
        let p = s.program("N-0001", "N-0001.nc", false);
        // Kesimin ortasında açıldı: kaydı açılır ama süresi ölçü değildir.
        s.read(20, &sees(State::Running, "N-0001.nc"));
        assert_eq!(s.run().unwrap().seen, Seen::Part);
        s.spot = Spot { plan: s.spot.plan.clone(), ..Default::default() };
        s.t += 7200;
        s.read(4, &ended("N-0001.nc"));
        let r = s.run().unwrap();
        assert_eq!((r.halted.is_some(), r.finished, s.state(p).as_str(), s.asks().as_str()), (true, false, "released", "done"));

        // Operatörün açtığı kayıt, makine henüz başlamadı diye durdurulmaz.
        s.act("drop", json!({ "program": p }));
        s.act("start", json!({ "program": p, "machine": 1 }));
        s.spot = Spot { plan: s.spot.plan.clone(), ..Default::default() };
        s.read(40, &sees(State::Idle, ""));
        assert_eq!((s.run().unwrap().halted, s.asks().as_str()), (None, ""));
        s.read(60, &sees(State::Idle, ""));
        assert_eq!(s.asks(), "quiet");
    }

    #[test]
    fn only_a_sure_name_is_followed() {
        let mut s = Shop::new("ad", Reader::Duet, true);
        let p = s.program("N-0001", "KAPAK_1.nc", false);
        s.program("N-0002", "KAPAK.nc", false);
        s.program("N-0003", "KAPAK.nc", false);
        s.read(4, &sees(State::Idle, ""));
        for name in ["KAPAK.nc", "N-000.nc", "N-00011.nc", "baska.nc", ""] {
            s.read(70, &sees(State::Running, name));
            assert_eq!((s.run().is_none(), s.asks().as_str()), (true, "busy"), "{name}");
            s.read(10, &ended(name));
        }
        s.read(10, &sees(State::Running, "kapak_1.nc"));
        assert_eq!(s.run().unwrap().program, p);
        // Kayıttaki plakadan başkası çalışıyorsa kayda dokunulmaz, söylenir.
        s.read(10, &sees(State::Idle, "KAPAK_1.nc"));
        s.act("resume", json!({ "program": p }));
        s.read(40, &sees(State::Running, "deneme.nc"));
        assert_eq!((s.run().unwrap().state.as_str(), s.asks().as_str()), ("running", "other"));
        // Yanlış başlatıldı deyip geri alınca aynı çalışma yeniden kaydedilmez.
        s.act("drop", json!({ "program": p }));
        s.read(6, &sees(State::Idle, ""));
        s.read(6, &sees(State::Running, "KAPAK_1.nc"));
        s.act("drop", json!({ "program": p }));
        s.read(20, &sees(State::Running, "KAPAK_1.nc"));
        assert!(s.run().is_none());
    }

    #[test]
    fn without_permission_it_only_shows() {
        let mut s = Shop::new("izinsiz", Reader::Duet, false);
        let p = s.program("N-0001", "N-0001.nc", false);
        s.read(4, &sees(State::Idle, ""));
        s.read(30, &sees(State::Running, "N-0001.nc"));
        let v = s.show();
        assert_eq!((s.run().is_none(), &v["prompt"]["what"], &v["prompt"]["program"]), (true, &json!("start"), &json!(p)));
        begin(&s.db, p, 1, s.t - 28, Seen::Whole).unwrap();
        s.read(40, &ended("N-0001.nc"));
        let r = s.run().unwrap();
        assert_eq!((r.halted, r.state.as_str(), s.state(p).as_str()), (None, "running", "released"));
    }

    #[test]
    fn a_fault_is_written_with_its_text() {
        let mut s = Shop::new("ariza", Reader::Masso, true);
        s.program("N-0001", "N-0001.nc", false);
        s.read(4, &sees(State::Idle, ""));
        s.read(20, &sees(State::Running, "N-0001.nc"));
        s.read(30, &sees(State::Paused, "N-0001.nc"));
        s.read(4, &Reading { fault: "Z motor alarm".into(), ..sees(State::Fault, "N-0001.nc") });
        let stop = s.run().unwrap().stop.unwrap();
        assert_eq!((stop.reason.as_str(), stop.note.as_str(), s.t - stop.started), ("fault", "Z motor alarm", 32));
        // Operatörün yazdığı nedeni makine değiştirmez.
        s.act("stop", json!({ "program": s.run().unwrap().program, "reason": "wear" }));
        s.read(30, &Reading { fault: "Z motor alarm".into(), ..sees(State::Fault, "N-0001.nc") });
        assert_eq!(s.run().unwrap().stop.unwrap().reason, "wear");
    }

    #[test]
    fn electricity_goes_to_the_running_sheet() {
        let mut s = Shop::new("elektrik", Reader::Shelly, true);
        let p = s.program("N-0001", "N-0001.nc", false);
        let watts =
            |w: f64, wh: f64| Reading { state: if w >= 1000.0 { State::Running } else { State::Idle }, watts: Some(w), energy: Some(wh), ..Default::default() };
        s.read(20, &watts(200.0, 0.0));
        // Ölçer hangi plaka olduğunu bilmez: kayıt açmaz, yalnız söyler.
        s.read(80, &watts(6000.0, 100.0));
        assert_eq!((s.run().is_none(), s.asks().as_str(), &s.show()["watts"]), (true, "busy", &json!(6000.0)));
        s.act("start", json!({ "program": p, "machine": 1 }));
        s.read(100, &watts(6000.0, 300.0));
        // Güç bir an düştü diye makine durmuş sayılmaz.
        s.read(4, &watts(300.0, 300.0));
        assert_eq!(s.show()["state"], "running");
        s.read(96, &watts(6000.0, 300.0));
        // Bağlantı koptu; arayı sayaç söyler.
        s.lost(100);
        s.read(2, &watts(6000.0, 480.0));
        s.act("done", json!({ "program": p, "remnants": [] }));
        s.read(20, &watts(200.0, 480.0));
        let r = s.past(p);
        assert!((r.energy - (200.0 / 3600.0 * 6000.0 + 180.0)).abs() < 12.0 && (296.0..=304.0).contains(&r.metered), "{r:?}");
        let v = crate::report::of(&s.db, 7, s.t).unwrap();
        let m = &v["signals"][0];
        assert!(m["energy"].as_f64().unwrap() > r.energy && m["running"].as_i64().unwrap() >= 270, "{v}");
        assert_eq!(v["power"], json!([]));

        // Üç ölçülü kesimden sonra maliyet ayarına ortalama güç önerilir ve yazılır.
        for i in 2..4 {
            let p = s.program(&format!("N-000{i}"), "", false);
            s.act("start", json!({ "program": p, "machine": 1 }));
            s.read(100, &watts(6000.0, 480.0));
            s.act("done", json!({ "program": p, "remnants": [] }));
            s.read(20, &watts(200.0, 480.0));
        }
        let v = crate::report::of(&s.db, 7, s.t).unwrap();
        let power = v["power"][0]["power"].as_f64().unwrap();
        assert!((5.7..=6.4).contains(&power) && v["power"][0]["runs"] == 3, "{v}");
        crate::report::power(&s.db, 1, power).unwrap();
        assert_eq!(machines::get(&s.db, 1).unwrap().process.power, power);
        assert_eq!(crate::report::of(&s.db, 7, s.t).unwrap()["power"], json!([]));
    }

    #[test]
    fn a_meter_reset_does_not_count_twice() {
        let mut s = Spot::default();
        assert_eq!(s.measure(Some(1000.0), Some(5000.0), None, 100), 0.0);
        assert_eq!(s.measure(Some(1000.0), Some(5001.0), None, 100), 0.0);
        assert_eq!(s.measure(Some(1000.0), Some(5100.0), None, 460), 99.0);
        assert_eq!(s.measure(Some(1000.0), Some(20.0), None, 820), 20.0);
        assert_eq!(s.measure(Some(-500.0), Some(20.0), None, 823), 0.0_f64.max(250.0 * 3.0 / 3600.0));
        assert_eq!(s.measure(None, None, None, 826), 0.0);
    }
}
