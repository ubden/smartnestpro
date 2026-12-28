//! Gönderme sırası ve geçmişi: hangi programın hangi revizyonu, hangi makineye, hangi adla gitti.
//! Yalnız dosya taşınır; "gönderildi" hiçbir zaman "kesildi" sayılmaz.
//!
//! Sıra veritabanında durur: program kapanıp açılınca bekleyen gönderim sürer. Her hedefin
//! dosyaları sırayla, hedefler birbirini beklemeden gider.
use std::{
    collections::BTreeSet,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_host::WEB;
use snp_link::{Error, Fault, Found, Link, Naming, Values, vault};

use crate::{
    App, arg, floor, kept, lock,
    machines::{self, Output},
    messages::{self, Code, fail},
    settings::Settings,
    shop,
};

/// Geçmişte tutulan gönderim.
const HISTORY: i64 = 3000;
/// Bir hedefe ulaşılamadıkça beklenen süre: 15 sn'den 5 dakikaya.
const WAIT: [u64; 6] = [15, 30, 60, 120, 240, 300];
/// Denenmekte olan gönderimin `due` değeri; program yarıda kapanırsa açılışta yeniden denenir.
const TAKEN: i64 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    #[default]
    Machine,
    /// Ortak, ofis klasörü veya etiket yazıcısı.
    Target,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Place {
    pub at: At,
    pub id: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Delivery {
    #[serde(skip_deserializing)]
    pub id: i64,
    #[serde(skip_deserializing)]
    pub state: String,
    #[serde(skip_deserializing)]
    pub program: Option<i64>,
    #[serde(skip_deserializing)]
    pub sha: String,
    pub place: Place,
    /// Gönderildiği günkü adı; makine sonradan silinse de geçmiş okunur.
    pub place_name: String,
    /// `dxf`, `nc`, `package`, `labels`.
    pub what: String,
    /// Paketin projesi ve ortağın yanıtında dönen rastgele kimliği.
    pub uid: String,
    pub token: String,
    /// Karşıdaki dosya adı.
    pub name: String,
    pub number: String,
    pub project: String,
    pub revision: u32,
    pub size: usize,
    pub tries: usize,
    pub fault: Option<Fault>,
    pub detail: String,
    pub created: String,
    pub done: Option<String>,
    /// Aynı dosya zaten oradaydı.
    pub same: bool,
    /// Geri okunup karşılaştırıldı.
    pub checked: bool,
    pub overwrite: bool,
    /// Dosyaya kaydedildi veya e-posta taslağı oldu; ulaştığını biz bilmiyoruz.
    pub draft: bool,
    /// Aynı adla duran dosya daha önce gönderdiğimiz bu revizyondu.
    pub ours: Option<u32>,
    /// Karşıda bizim geçici dosyamız kalmış olabilir.
    pub left: bool,
    /// Ortağın "teslim aldım" yanıtı.
    pub reply: Option<Reply>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reply {
    pub by: String,
    pub at: String,
    pub note: String,
}

impl Delivery {
    /// Neden gitmediğinin kullanıcıya anlatımı.
    fn message(&self, language: &str) -> Option<String> {
        Some(match (self.fault?, self.ours) {
            (Fault::Exists, Some(n)) => messages::text(Code::LinkOurs, &[&self.place_name, &self.name, &n], language),
            (f, _) => explain(f, &self.place_name, &self.name, &self.detail, language),
        })
    }
}

fn seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Delivery> {
    let d: Delivery = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default();
    Ok(Delivery { id: r.get(0)?, state: r.get(1)?, program: r.get(2)?, sha: r.get(3)?, ..d })
}

const COLUMNS: &str = "SELECT id, state, program, sha, json FROM delivery";

pub fn select(db: &Connection, rest: &str, args: impl rusqlite::Params) -> Result<Vec<Delivery>> {
    Ok(db.prepare(&format!("{COLUMNS} {rest}"))?.query_map(args, row)?.collect::<rusqlite::Result<_>>()?)
}

fn load(db: &Connection, id: i64) -> Result<Delivery> {
    db.query_row(&format!("{COLUMNS} WHERE id = ?1"), [id], row).optional()?.ok_or_else(|| fail(Code::NotFound, &[]))
}

/// Sıraya ekler; aynı hedefte aynı program ve ad bekliyorsa yenisi onun yerine geçer.
pub fn add(db: &Connection, d: &mut Delivery) -> Result<()> {
    for old in select(db, "WHERE state IN ('waiting', 'failed')", [])? {
        if old.place == d.place && old.name == d.name {
            save(db, &old, "cancelled", 0)?;
        }
    }
    if d.created.is_empty() {
        d.created = shop::now(db)?;
    }
    db.execute("INSERT INTO delivery(state, program, sha, due, json) VALUES ('waiting', ?1, ?2, 0, ?3)", params![d.program, d.sha, serde_json::to_string(d)?])?;
    d.id = db.last_insert_rowid();
    d.state = "waiting".into();
    db.execute("DELETE FROM delivery WHERE state IN ('sent', 'cancelled') AND id <= ?1", [d.id - HISTORY])?;
    Ok(())
}

pub fn save(db: &Connection, d: &Delivery, state: &str, due: i64) -> Result<()> {
    db.execute("UPDATE delivery SET state = ?2, due = ?3, json = ?4 WHERE id = ?1", params![d.id, state, due, serde_json::to_string(d)?])?;
    Ok(())
}

/// Bir makineye veya hedefe silinirken bekleyen gönderim sayısı.
pub fn waiting(db: &Connection, place: Place) -> Result<usize> {
    Ok(select(db, "WHERE state IN ('waiting', 'failed')", [])?.iter().filter(|d| d.place == place).count())
}

/// Hedefin bağlantısı ve adı; silinmişse yok.
fn link(app: &App, place: Place) -> Result<(Link, String)> {
    let db = lock(&app.0.db);
    Ok(match place.at {
        At::Machine => {
            let m = machines::get(&db, place.id)?;
            (m.link.clone(), m.title(db.get::<Settings>("settings").lang()))
        }
        At::Target => {
            let t = crate::targets::get(db.sql(), place.id)?;
            (t.link, t.name)
        }
    })
}

/// Yanlış giden gönderimin kullanıcıya anlatımı; `place` hedefin adıdır.
pub fn explain(fault: Fault, place: &str, name: &str, detail: &str, language: &str) -> String {
    let code = match fault {
        Fault::Unreachable => Code::LinkUnreachable,
        Fault::Auth => Code::LinkAuth,
        Fault::Untrusted => Code::LinkUntrusted,
        Fault::Insecure => Code::LinkInsecure,
        Fault::Missing => Code::LinkMissing,
        Fault::Denied => Code::LinkDenied,
        Fault::Full => Code::LinkFull,
        Fault::Exists => Code::LinkExists,
        Fault::Busy => Code::LinkBusy,
        Fault::Damaged => Code::LinkDamaged,
        Fault::Refused => Code::LinkRefused,
        Fault::Address => Code::LinkAddress,
        Fault::Unsure => Code::ErpUnsure,
    };
    // Sistemin cümlesi kendi dilindedir; numarası her dilde aranabilir.
    let detail = detail.find("os error ").map_or(detail, |i| detail[i..].trim_end_matches([')', '.']));
    let detail = if detail.is_empty() { "-" } else { detail };
    messages::text(code, &[&place, &name, &detail], language)
}

pub fn password(link: &Link) -> snp_link::Result<String> {
    if link.secret.is_empty() {
        return Ok(String::new());
    }
    // Veritabanı başka bilgisayara taşındıysa veya kasasız Linux'ta program yeniden açıldıysa parola yoktur.
    vault::get(&link.secret).ok_or_else(|| Error { fault: Fault::Auth, detail: String::new(), left: false })
}

impl App {
    /// Bekleyen gönderimleri hedef başına bir iş parçacığında başlatır.
    pub(crate) fn dispatch(&self) -> Result<()> {
        if WEB {
            return Ok(());
        }
        let due: BTreeSet<Place> = select(lock(&self.0.db).sql(), "WHERE state = 'waiting' AND due <= ?1", [seconds()])?.iter().map(|d| d.place).collect();
        for place in due {
            if !lock(&self.0.sending).insert(place) {
                continue;
            }
            let app = self.clone();
            std::thread::spawn(move || {
                // Panik de olsa hedefin sırası bir daha hiç açılmaz hâle gelmesin.
                struct Free(App, Place);
                impl Drop for Free {
                    fn drop(&mut self) {
                        lock(&self.0.0.sending).remove(&self.1);
                    }
                }
                let free = Free(app, place);
                while let Ok(true) = free.0.deliver(place) {}
            });
        }
        Ok(())
    }

    /// Hedefin sıradaki dosyasını gönderir; `false`: şimdilik iş yok.
    fn deliver(&self, place: Place) -> Result<bool> {
        let (mut d, bytes) = {
            let db = lock(&self.0.db);
            let all = select(db.sql(), "WHERE state = 'waiting' AND due <= ?1 ORDER BY id", [seconds()])?;
            let Some(d) = all.into_iter().find(|d| d.place == place) else { return Ok(false) };
            let bytes = kept::content(db.sql(), &d.sha);
            // Deneme sürerken kullanıcı bağlantıyı düzeltir veya "yeniden dene" derse `due` 0 olur.
            db.sql().execute("UPDATE delivery SET due = ?2 WHERE id = ?1", params![d.id, TAKEN])?;
            (d, bytes)
        };
        let mut there = None;
        let to = link(self, place);
        let used = to.as_ref().ok().map(|l| l.0.clone());
        let done = match (to, bytes) {
            (Ok((link, _)), Ok(bytes)) => {
                let work = self.0.config.data.join("gonder");
                let done = password(&link).and_then(|p| snp_link::send(&link, &p, &d.name, &bytes, d.overwrite, &work));
                // Aynı adla duran dosya bizim eski revizyonumuz mu, yoksa makinede değişmiş mi?
                if done.as_ref().is_err_and(|e| e.fault == Fault::Exists)
                    && let Ok(Found::Bytes(b)) = password(&link).and_then(|p| snp_link::look(&link, &p, &d.name))
                {
                    there = Some(kept::sha(&b));
                }
                done
            }
            (Err(e), _) | (_, Err(e)) => Err(Error { fault: Fault::Address, detail: e.to_string(), left: false }),
        };
        // Bağlantı bu arada değiştiyse dosya yeni adrese de gitmeli; etiket ikinci kez basılmaz.
        let moved = d.what != "labels" && link(self, place).ok().map(|l| l.0) != used;
        let db = lock(&self.0.db);
        // Gönderim sürerken vazgeçildiyse sonucu yine yazılır: dosya makineye ulaştıysa bilinmeli.
        let mut now = load(db.sql(), d.id)?;
        let due: i64 = db.sql().query_row("SELECT due FROM delivery WHERE id = ?1", [d.id], |r| r.get(0))?;
        if now.state == "waiting" && due != TAKEN && (moved || done.is_err()) {
            // Sonuç eskidi; kullanıcının yeni isteği ezilmeden hemen yeniden denenir.
            now.left |= !moved && done.is_err_and(|e| e.left);
            save(db.sql(), &now, "waiting", 0)?;
            return Ok(true);
        }
        let state = now.state;
        d.tries += 1;
        d.ours = match there {
            Some(sha) => select(db.sql(), "WHERE state = 'sent' AND sha = ?1", [sha])?.iter().find(|o| o.place == place).map(|o| o.revision),
            None => None,
        };
        match done {
            Ok(s) => {
                (d.same, d.checked, d.fault, d.left) = (s.same, s.checked, None, false);
                d.detail.clear();
                d.done = Some(shop::now(db.sql())?);
                save(db.sql(), &d, "sent", 0)?;
                kept::sweep(db.sql())?;
            }
            Err(e) => {
                (d.fault, d.left) = (Some(e.fault), e.left || d.left);
                d.detail = e.detail;
                let next = seconds() + WAIT[(d.tries - 1).min(WAIT.len() - 1)] as i64;
                match state.as_str() {
                    // Etiket yazıcı açılınca beklenmedik anda basılmasın.
                    "waiting" if e.fault.passes() && d.what != "labels" => {
                        save(db.sql(), &d, "waiting", next)?;
                        // Aynı yere gidecek öbür dosyalar da beklesin; her biri ayrı ayrı zaman aşımına uğramasın.
                        for o in select(db.sql(), "WHERE state = 'waiting' AND due < ?1", [next])?.iter().filter(|o| o.place == place) {
                            db.sql().execute("UPDATE delivery SET due = ?2 WHERE id = ?1", params![o.id, next])?;
                        }
                    }
                    "waiting" => save(db.sql(), &d, "failed", 0)?,
                    s => save(db.sql(), &d, s, 0)?,
                }
            }
        }
        Ok(true)
    }
}

/// Makinenin alacağı ad.
fn named(naming: &Naming, x: &shop::Program, revision: u32, extension: &str) -> String {
    let v = Values {
        number: x.number.clone(),
        project: x.doc.project.clone(),
        sheet: x.doc.plate.clone(),
        material: if x.doc.grade.is_empty() { x.doc.material.clone() } else { x.doc.grade.clone() },
        thickness: x.doc.thickness.to_string(),
        revision,
    };
    naming.name(&v, extension)
}

/// Seçilen programların makineye gidecek dosyaları. Dosya yoksa üretilir ve saklanır; üretilemeyenin
/// nedeni satırında yazar.
fn prepare(app: &App, a: &Value) -> Result<Vec<(Result<Delivery>, Value)>> {
    let (programs, machine): (Vec<i64>, i64) = (arg(a, "programs")?, arg(a, "machine")?);
    let accept = a["accept"].as_bool().unwrap_or(false);
    let (m, language, list, sent) = {
        let db = lock(&app.0.db);
        let place = Place { at: At::Machine, id: machine };
        let sent: Vec<_> = select(db.sql(), "WHERE state = 'sent' ORDER BY id DESC", [])?.into_iter().filter(|d| d.place == place).collect();
        (machines::get(&db, machine)?, db.get::<Settings>("settings").language, shop::programs(db.sql())?, sent)
    };
    let mut out = vec![];
    for id in programs {
        let x = list.iter().find(|x| x.id == id).ok_or_else(|| fail(Code::NotFound, &[]))?;
        let mut row = json!({ "program": id, "number": x.number, "project": x.doc.project, "cut": x.state == "cut" });
        let made = match kept::file(app, id, machine, accept) {
            Ok(k) => k,
            Err(e) => {
                row["error"] = crate::told(&e, &language);
                out.push((Err(e), row));
                continue;
            }
        };
        let name = named(&m.naming, x, made.revision, &made.extension);
        let before: Vec<_> = sent.iter().filter(|d| d.program == Some(id) && d.number == x.number).collect();
        row["name"] = name.clone().into();
        row["revision"] = made.revision.into();
        row["size"] = made.size.into();
        row["sent"] = before.iter().find(|d| d.sha == made.sha).map(|d| d.done.clone()).into();
        // Önceki revizyon makinede duruyor; operatör eskisini kesmesin diye söylenir.
        let old: BTreeSet<_> = before.iter().filter(|d| d.sha != made.sha && d.name != name).map(|d| d.name.clone()).collect();
        row["old"] = serde_json::to_value(old)?;
        let d = Delivery {
            program: Some(id),
            sha: made.sha,
            place: Place { at: At::Machine, id: machine },
            place_name: m.title(snp_export::frame::Lang::new(&language)),
            what: if m.output == Output::Nc { "nc" } else { "dxf" }.into(),
            name,
            number: x.number.clone(),
            project: x.doc.project.clone(),
            revision: made.revision,
            size: made.size,
            ..Default::default()
        };
        out.push((Ok(d), row));
    }
    Ok(out)
}

fn list(app: &App, a: &Value) -> Result<Value> {
    let busy = lock(&app.0.sending).clone();
    let db = lock(&app.0.db);
    let language = db.get::<Settings>("settings").language;
    let programs = shop::programs(db.sql())?;
    let most = a["limit"].as_i64().unwrap_or(300);
    let all = select(db.sql(), "ORDER BY state IN ('waiting', 'failed') DESC, id DESC LIMIT ?1", [most])?;
    // Aynı programın aynı yerdeki en yeni dosyası; daha eskisi "eski" diye işaretlenir.
    let newest = |d: &Delivery| {
        !all.iter().any(|o| o.state == "sent" && o.place == d.place && o.program == d.program && o.number == d.number && o.id > d.id && o.sha != d.sha)
    };
    let mut first = BTreeSet::new();
    let mut rows = all
        .iter()
        .map(|d| {
            let mut v = serde_json::to_value(d)?;
            let x = d.program.and_then(|id| programs.iter().find(|x| x.id == id && x.number == d.number));
            v["message"] = d.message(&language).into();
            // Yayımı geri alınan programın dosyası makinede kaldı.
            v["gone"] = (d.program.is_some() && x.is_none()).into();
            v["cut"] = x.is_some_and(|x| x.state == "cut").into();
            v["old"] = (d.state == "sent" && d.program.is_some() && !newest(d)).into();
            v["now"] = (d.state == "waiting" && busy.contains(&d.place)).into();
            Ok(v)
        })
        .collect::<Result<Vec<_>>>()?;
    // Hedefte aynı anda tek dosya gider: sıradaki ilk bekleyen.
    for v in rows.iter_mut().rev() {
        if v["now"] == true {
            v["now"] = first.insert(v["place"].to_string()).into();
        }
    }
    let count = |state: &str| all.iter().filter(|d| d.state == state).count();
    Ok(json!({ "deliveries": rows, "waiting": count("waiting"), "failed": count("failed") }))
}

/// Karşıdaki dosya hâlâ gönderdiğimiz mi? `same`, `different`, `missing`, `unknown`.
fn check(app: &App, id: i64) -> Result<&'static str> {
    let d = load(lock(&app.0.db).sql(), id)?;
    let (link, place) = link(app, d.place)?;
    let language = lock(&app.0.db).get::<Settings>("settings").language;
    let found = password(&link).and_then(|p| snp_link::look(&link, &p, &d.name));
    Ok(match found.map_err(|e| anyhow!(explain(e.fault, &place, &d.name, &e.detail, &language)))? {
        Found::No => "missing",
        Found::Bytes(b) if kept::sha(&b) == d.sha => "same",
        Found::Unread(Some(n)) if n != d.size as u64 => "different",
        Found::Unread(_) => "unknown",
        Found::Bytes(_) => "different",
    })
}

/// Bağlantının denenmesi: hata olsa da yanıt döner, çünkü parmak izi onaylatılacak olabilir.
fn test(app: &App, a: &Value) -> Result<Value> {
    let link: Link = arg(a, "link")?;
    let name = a["name"].as_str().unwrap_or_default();
    let typed = a["password"].as_str().map(str::to_owned);
    let language = lock(&app.0.db).get::<Settings>("settings").language;
    let done = typed.map_or_else(|| password(&link), Ok).and_then(|p| snp_link::test(&link, &p));
    Ok(match done {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "fault": e.fault, "detail": e.detail, "message": explain(e.fault, name, "", &e.detail, &language) }),
    })
}

/// Bağlantı düzeltildi: ona gidecek dosyalar beklemeden yeniden denenir. Aynı adlı dosya sorunu
/// bağlantıyla ilgili değildir, onu kullanıcı çözer.
pub fn wake(app: &App, place: Place) -> Result<()> {
    {
        let db = lock(&app.0.db);
        for d in select(db.sql(), "WHERE state IN ('waiting', 'failed')", [])?.iter().filter(|d| d.place == place && d.fault != Some(Fault::Exists)) {
            save(db.sql(), d, "waiting", 0)?;
        }
    }
    app.dispatch()
}

/// Tahmin edilemez kısa kimlik.
pub fn random() -> String {
    use std::hash::{BuildHasher, Hasher};
    format!("{:016x}", std::hash::RandomState::new().build_hasher().finish())
}

/// Gizli değeri kasaya yazar ve oradaki adını döndürür; `typed` yoksa eskisi kalır, boşsa silinir.
/// `true`: kasa yok, program kapanınca unutulur.
pub fn hide(old: &str, typed: Option<&str>) -> (String, bool) {
    let Some(p) = typed else { return (old.into(), false) };
    vault::remove(old);
    if p.is_empty() {
        return (String::new(), false);
    }
    let name = random();
    let kept = vault::set(&name, p);
    (name, !kept)
}

/// Kaydedilen bağlantının parolası. Adres, tür veya kullanıcı değiştiyse eski parola oraya
/// gönderilmez; yeniden yazılması gerekir.
pub fn secret(old: &Link, new: &mut Link, a: &Value) -> bool {
    let moved = (old.kind, &old.host, &old.user) != (new.kind, &new.host, &new.user);
    let (name, forgets) = hide(&old.secret, a.get("password").and_then(Value::as_str).or(moved.then_some("")));
    new.secret = name;
    forgets
}

pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    ensure!(!WEB, fail(Code::DesktopOnly, &[]));
    match name {
        "send.list" => {}
        "send.preview" => return Ok(prepare(app, a)?.into_iter().map(|(_, row)| row).collect()),
        "send.start" => {
            let made = prepare(app, a)?.into_iter().map(|m| m.0).collect::<Result<Vec<_>>>()?;
            {
                let db = lock(&app.0.db);
                let m = machines::get(&db, arg(a, "machine")?)?;
                ensure!(m.link.ready(), fail(Code::LinkNone, &[&m.title(db.get::<Settings>("settings").lang())]));
                let tx = db.sql().unchecked_transaction()?;
                for mut d in made {
                    add(db.sql(), &mut d)?;
                    if let Some(program) = d.program {
                        floor::assign(db.sql(), program, m.id)?;
                    }
                }
                tx.commit()?;
            }
            app.dispatch()?;
        }
        "send.retry" => {
            // Bir hedefin sorunu giderilince ona gidecek hepsi birden denenir.
            let id: i64 = arg(a, "id")?;
            {
                let db = lock(&app.0.db);
                let mut d = load(db.sql(), id)?;
                ensure!(matches!(d.state.as_str(), "waiting" | "failed"), fail(Code::NotFound, &[]));
                if a["overwrite"] == true {
                    ensure!(d.fault == Some(Fault::Exists), fail(Code::NotFound, &[]));
                    d.overwrite = true;
                }
                if let Some(new) = a["name"].as_str() {
                    d.name = rename(new)?;
                    d.overwrite = false;
                }
                save(db.sql(), &d, "waiting", 0)?;
                for o in select(db.sql(), "WHERE state IN ('waiting', 'failed') AND id <> ?1", [id])? {
                    if o.place == d.place && o.fault.is_none_or(|f| Some(f) == d.fault && f != Fault::Exists) {
                        save(db.sql(), &o, "waiting", 0)?;
                    }
                }
            }
            app.dispatch()?;
        }
        "send.cancel" => {
            let ids: Vec<i64> = arg(a, "ids")?;
            let mut left = vec![];
            {
                let db = lock(&app.0.db);
                let tx = db.sql().unchecked_transaction()?;
                for id in ids {
                    let d = load(db.sql(), id)?;
                    if matches!(d.state.as_str(), "waiting" | "failed") {
                        save(db.sql(), &d, "cancelled", 0)?;
                        if d.left {
                            left.push(d);
                        }
                    }
                }
                kept::sweep(db.sql())?;
                tx.commit()?;
            }
            // Yarıda kalan geçici dosya elden geldiğince silinir; ulaşılamıyorsa kalır, adı kullanılmaz.
            for d in left {
                let Ok((link, _)) = link(app, d.place) else { continue };
                std::thread::spawn(move || password(&link).and_then(|p| snp_link::clean(&link, &p, &d.name)));
            }
        }
        "send.check" => return Ok(check(app, arg(a, "id")?)?.into()),
        "send.idle" => {
            // Testler ve kapanış: bekleyen iş bitene kadar en çok bu kadar beklenir.
            let end = std::time::Instant::now() + Duration::from_millis(arg(a, "wait")?);
            while std::time::Instant::now() < end && !lock(&app.0.sending).is_empty() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        "send.package" => crate::package::send(app, a)?,
        "send.labels" => crate::package::labels(app, a)?,
        "send.reply" => return crate::package::reply(app, &arg::<String>(a, "data")?),
        "link.test" => return test(app, a),
        // Ad kuralının örneği; ayar yazılırken görünür.
        "link.name" => {
            let v = Values {
                number: "N-0042".into(),
                project: "Şase sacı".into(),
                sheet: "P-0007".into(),
                material: "S235JR".into(),
                thickness: "3".into(),
                revision: 1,
            };
            return Ok(json!(arg::<Naming>(a, "naming")?.name(&v, &arg::<String>(a, "extension")?)));
        }
        "link.masso" => {
            let link: Link = arg(a, "link")?;
            let language = lock(&app.0.db).get::<Settings>("settings").language;
            let found = snp_link::masso::machines(&link).map_err(|e| anyhow!(explain(e.fault, "MASSO Link", "", &e.detail, &language)))?;
            return Ok(serde_json::to_value(found)?);
        }
        _ => return Err(anyhow!("bilinmeyen komut: {name}")),
    }
    list(app, a)
}

/// Kullanıcının yazdığı yeni ad tek başına bir dosya adı olmalı.
fn rename(s: &str) -> Result<String> {
    let s = s.trim();
    let bad = s.is_empty() || s.len() > 200 || s.starts_with('.') || s.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c));
    ensure!(!bad, fail(Code::FileName, &[&s]));
    Ok(s.into())
}
