//! ERP'ye giden: yayımlanan, kesilen ve geri alınan plakalar.
//!
//! Her olay bir iletidir ve sırada bekler. İleti, gönderileceği an atölye kaydından yazılır: arada
//! eklenen bozuk parça da sayılır. Gönderimi başlayan ileti artık değişmez; sonradan değişen kesim önce
//! geri alınır, sonra yeniden bildirilir.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_link::{
    Error, Fault,
    erp::{
        self, Bin, Event, Folders, Kind, Report, Sent, Step, Steps, What,
        doc::{self, Attached, Cut, Rest, Used},
    },
};

use super::{Erp, all, explain, get, hex, lang, linked, log, maps, secret, take, tell, theirs};
use crate::{
    App, arg,
    docs::safe,
    floor::{self, clock},
    kept, lock, machines,
    messages::{Code, fail},
    panel,
    settings::{Db, Settings},
    shop::{self, Program},
};

/// Geçici hatada bekleme süreleri (sn).
const WAIT: [i64; 6] = [15, 30, 60, 120, 240, 300];
/// Gönderimi süren iletinin zamanı; program kapanırsa sonraki açılışta sıradadır.
const TAKEN: i64 = 1;
/// Yerel API'nin bir yanıtındaki en çok ileti.
const PAGE: usize = 50;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Letter {
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub erp: i64,
    /// ERP'nin gördüğü kimlik.
    #[serde(skip)]
    pub uid: String,
    #[serde(skip)]
    pub program: i64,
    #[serde(skip)]
    pub kind: Event,
    #[serde(skip)]
    pub state: String,
    pub number: String,
    pub project: String,
    /// Projenin kimliği; program silinse de aynı projenin öbür plakaları bulunur.
    pub job: String,
    /// Geri alınan ileti.
    pub of: String,
    pub stock: Option<i64>,
    /// Yazma kapalıyken kullanıcı bu iletiyi elle gönderdi.
    pub real: bool,
    /// Gönderimi başlayan içerik.
    pub report: Option<Report>,
    /// Biten adımlar: yeniden denemede yinelenmez.
    pub done: BTreeMap<String, Value>,
    pub steps: Vec<Step>,
    pub sent: Option<Sent>,
    pub fault: Option<Fault>,
    pub detail: String,
    pub tries: usize,
    pub at: String,
    pub ended: Option<String>,
    /// ERP işledi: taslak onaylandı, dosya veya ileti alındı.
    pub settled: bool,
    /// Yerel API'den okundu, daha onaylanmadı.
    pub taken: bool,
}

impl Letter {
    /// Alışveriş klasörüne yazılan dosya.
    pub fn file(&self) -> Option<&str> {
        self.done.get("file")?.as_str()
    }

    /// ERP bunu görmüş olabilir mi?
    fn begun(&self) -> bool {
        !self.done.is_empty() || self.taken || self.state == "sent"
    }
}

fn select(db: &Connection, rest: &str, args: impl rusqlite::Params) -> Result<Vec<Letter>> {
    let sql = format!("SELECT id, erp, uid, program, kind, state, json FROM outbox {rest}");
    let rows = shop::rows(db, &sql, args, |r| {
        let l = Letter { id: r.get(0)?, erp: r.get(1)?, uid: r.get(2)?, program: r.get(3)?, state: r.get(5)?, ..Default::default() };
        Ok((l, r.get::<_, String>(4)?, r.get::<_, String>(6)?))
    })?;
    rows.into_iter()
        .map(|(l, kind, j)| {
            let kind = serde_json::from_value(kind.into())?;
            Ok(Letter { id: l.id, erp: l.erp, uid: l.uid, program: l.program, kind, state: l.state, ..serde_json::from_str(&j)? })
        })
        .collect()
}

fn save(db: &Connection, l: &Letter, state: &str, due: i64) -> Result<()> {
    db.execute("UPDATE outbox SET state = ?2, due = ?3, json = ?4 WHERE id = ?1", params![l.id, state, due, serde_json::to_string(l)?])?;
    Ok(())
}

/// Biten iletiler eskidikçe silinir; ERP'nin daha işlemediği hep kalır.
fn tidy(db: &Connection, erp: i64) -> Result<()> {
    let sql = "DELETE FROM outbox WHERE erp = ?1 AND state IN ('sent', 'cancelled', 'hand') AND (json_extract(json, '$.settled') OR state <> 'sent')
        AND id <= (SELECT id FROM outbox WHERE erp = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)";
    db.execute(sql, [erp, super::LOG * 4])?;
    Ok(())
}

pub fn due(db: &Connection, erp: i64, t: i64) -> bool {
    db.query_row("SELECT EXISTS(SELECT 1 FROM outbox WHERE erp = ?1 AND state = 'waiting' AND due <= ?2)", [erp, t], |r| r.get(0)).unwrap_or(false)
}

/// Ayar düzeltildi: bağlantıya takılan iletiler yeniden sıraya girer.
pub fn again(db: &Connection, erp: i64) -> Result<()> {
    for l in select(db, "WHERE erp = ?1 AND state IN ('waiting', 'failed') AND due <> ?2", [erp, TAKEN])? {
        if l.state == "waiting" && l.tries == 0 || l.fault == Some(Fault::Unsure) {
            continue;
        }
        save(db, &l, "waiting", 0)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- olaylar

/// Program bu ERP'yi ilgilendiriyor mu: siparişi veya plakası oradan mı geldi?
fn concerns(db: &Connection, erp: i64, p: &Program) -> Result<bool> {
    if let Some(s) = p.stock
        && theirs(db, erp, "stock", s)?.is_some()
    {
        return Ok(true);
    }
    for l in p.doc.parts.iter().filter_map(|x| x.line) {
        if theirs(db, erp, "line", l)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn add(db: &Connection, e: &Erp, mut l: Letter) -> Result<()> {
    l.at = shop::now(db)?;
    let wait = if matches!(l.kind, Event::Released | Event::Cut) { i64::from(e.hold) * 60 } else { 0 };
    let kind = serde_json::to_value(l.kind)?;
    db.execute(
        "INSERT INTO outbox(erp, uid, program, kind, state, due, json) VALUES (?1, ?2, ?3, ?4, 'waiting', ?5, ?6)",
        params![e.id, hex(&panel::random::<16>()), l.program, kind.as_str(), clock() + wait, serde_json::to_string(&l)?],
    )?;
    tidy(db, e.id)
}

fn happened(db: &Connection, kind: Event, program: i64) -> Result<()> {
    let list: Vec<Erp> = all(db)?.into_iter().filter(|e| e.setup.kind.wants(kind)).collect();
    if list.is_empty() {
        return Ok(());
    }
    let Some(p) = shop::program(db, program)? else { return Ok(()) };
    for e in list {
        // Bağlantı kapalıyken de oradan gelen işin kesimi unutulmaz; açılınca gider.
        if concerns(db, e.id, &p)? || (e.on && e.all) {
            add(
                db,
                &e,
                Letter {
                    program,
                    kind,
                    number: p.number.clone(),
                    project: p.doc.project.clone(),
                    job: p.project.clone(),
                    stock: p.stock,
                    ..Default::default()
                },
            )?;
        }
    }
    Ok(())
}

/// Olayın geri alınması: ERP görmediyse ileti düşer, gördüyse geri alma iletisi gider. Düşen veya geri
/// alınan her ileti için bağlantısı döner.
fn revoked(db: &Connection, kind: Event, program: i64) -> Result<Vec<Erp>> {
    let first = if kind == Event::Undone { Event::Cut } else { Event::Released };
    let mut out = vec![];
    let Some(p) = shop::program(db, program)? else { return Ok(out) };
    let first = serde_json::to_value(first)?;
    for e in all(db)? {
        let list =
            select(db, "WHERE erp = ?1 AND program = ?2 AND kind = ?3 AND state <> 'cancelled' ORDER BY id DESC", params![e.id, program, first.as_str()])?;
        // Silinen programın numarası (satır kimliği) yeniden kullanılabilir.
        let Some(l) = list.into_iter().find(|l| l.number == p.number) else { continue };
        let due: i64 = db.query_row("SELECT due FROM outbox WHERE id = ?1", [l.id], |r| r.get(0))?;
        let begun = l.begun() || (l.state == "waiting" && due == TAKEN);
        match l.state.as_str() {
            // Kullanıcı ERP'ye elle işledi; geri alması da ona kalır.
            "hand" => tell(db, e.id, "manual", None, None, &json!({ "number": l.number, "name": l.number, "why": "undo" }))?,
            _ if !begun => save(db, &l, "cancelled", 0)?,
            s => {
                // Gönderilmiş ileti geçmişte durur; yarıda kalan bir daha denenmez.
                if s != "sent" {
                    save(db, &l, "cancelled", if due == TAKEN { TAKEN } else { 0 })?;
                }
                let report = l.report.clone().map(|r| Report { kind, of: l.uid.clone(), report: None, ..r });
                add(
                    db,
                    &e,
                    Letter {
                        program,
                        kind,
                        number: l.number,
                        project: l.project,
                        job: p.project.clone(),
                        stock: l.stock,
                        of: l.uid,
                        report,
                        real: l.real,
                        ..Default::default()
                    },
                )?;
            }
        }
        out.push(e);
    }
    Ok(out)
}

pub fn released(db: &Connection, program: i64) -> Result<()> {
    happened(db, Event::Released, program)
}

pub fn cancelled(db: &Connection, program: i64) -> Result<()> {
    revoked(db, Event::Cancelled, program).map(drop)
}

pub fn cut(db: &Connection, program: i64) -> Result<()> {
    happened(db, Event::Cut, program)
}

pub fn undone(db: &Connection, program: i64) -> Result<()> {
    revoked(db, Event::Undone, program).map(drop)
}

/// Kesilmiş plakanın bozuk adedi değişti: gitmemişse yeni hâliyle gider, gitmişse düzeltilir.
pub fn scrapped(db: &Connection, program: i64) -> Result<()> {
    let Some(p) = shop::program(db, program)?.filter(|p| p.state == "cut") else { return Ok(()) };
    for e in revoked(db, Event::Undone, program)? {
        add(
            db,
            &e,
            Letter {
                program,
                kind: Event::Cut,
                number: p.number.clone(),
                project: p.doc.project.clone(),
                job: p.project.clone(),
                stock: p.stock,
                ..Default::default()
            },
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------- içerik

/// Plakanın atölye kaydından yazılan bildirimi.
fn write(db: &Db, e: &Erp, l: &Letter, p: &Program) -> Result<Report> {
    let sql = db.sql();
    let (doc, settings) = (&p.doc, db.get::<Settings>("settings"));
    // Yayım bildirimi kesimden sonra da gitse planı söyler; kesimin sonucu kendi bildirimindedir.
    let plan = l.kind == Event::Released;
    let run = floor::runs(sql, "WHERE r.program = ?1", [p.id])?.pop().filter(|_| !plan);
    let machine = p.machine.unwrap_or_else(|| machines::active(db));
    let machine = machines::get(db, machine).ok();
    let time = |t: i64| -> Result<String> { Ok(sql.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1, 'unixepoch')", [t], |r| r.get(0))?) };
    let bad = shop::rows(sql, "SELECT part, quantity, reason FROM scrap WHERE program = ?1 AND NOT ?2", params![p.id, plan], |r| {
        Ok((r.get::<_, u32>(0)? as usize, r.get::<_, u32>(1)?, r.get::<_, String>(2)?))
    })?;
    let stocks = shop::stocks(sql)?;
    let own = p.stock.and_then(|id| stocks.iter().find(|s| s.id == id));
    let sheet = p.stock.map(|id| theirs(sql, e.id, "stock", id)).transpose()?.flatten();
    let remnant = own.is_some_and(|s| s.remnant);

    // Alanı bilinmeyen (1.3'ten önce yayımlanan) plakada pay adetle hesaplanır.
    let known = doc.parts.iter().all(|x| x.area > 0.0);
    let weight = |x: &shop::ProgramPart| if known { x.area } else { 1.0 } * f64::from(x.quantity);
    let total: f64 = doc.parts.iter().map(weight).sum();
    let mut parts = vec![];
    for (i, x) in doc.parts.iter().enumerate() {
        let scrap = bad.iter().find(|b| b.0 == i);
        let at = x.line.map(|id| theirs(sql, e.id, "line", id)).transpose()?.flatten().unwrap_or_default();
        let (order, line) = take::split(&at);
        let (part, material) = take::part_of(sql, e.id, &at)?;
        let bad = scrap.map_or(0, |b| b.1).min(x.quantity);
        parts.push(Cut {
            order: order.into(),
            line: line.into(),
            part,
            number: x.order.clone(),
            code: x.code.clone(),
            name: x.name.clone(),
            good: x.quantity - bad,
            scrap: bad,
            reason: scrap.map(|b| b.2.clone()).unwrap_or_default(),
            area: x.area.round(),
            share: if total > 0.0 { weight(x) / total } else { 0.0 },
            material,
        });
    }
    let remnants: Vec<Rest> = doc
        .remnants
        .iter()
        .filter(|_| !plan)
        .filter_map(|id| stocks.iter().find(|s| s.id == *id))
        .map(|s| Rest {
            code: s.code.clone(),
            width: s.width,
            height: s.height,
            area: s.area().round(),
            outline: s.outline.clone(),
            heat: s.heat.clone(),
            location: s.location.clone(),
        })
        .collect();
    // Dikdörtgen plakada kusur da stoktan düşer; artığın alanı kendi dış hattınınkidir.
    let gross = if remnant { doc.area } else { doc.width * doc.height };
    let used = (gross - doc.remnant).max(0.0);
    let density = if doc.density > 0.0 { doc.density } else { crate::plan::density(&settings, &doc.material) };
    let code = sheet.as_ref().map(|t| linked(sql, e.id, "stock", t)).transpose()?.flatten().and_then(|x| Some(x.1["material"]["code"].as_str()?.to_owned()));
    let code = code.or_else(|| parts.iter().map(|c: &Cut| c.material.clone()).find(|c| !c.is_empty())).unwrap_or_default();
    let map = maps(sql, e.id)?.remove(&code).unwrap_or_default();
    let round = |v: f64| (v * 1e4).round() / 1e4;
    let estimated = run.as_ref().map(|r| r.estimated).filter(|v| *v > 0.0).or_else(|| Some(floor::expected(machine.as_ref()?, doc)?.1));
    let ended = run.as_ref().and_then(|r| r.ended);
    Ok(Report {
        schema: doc::SCHEMA.into(),
        id: l.uid.clone(),
        created: time(clock())?,
        kind: l.kind,
        of: l.of.clone(),
        program: doc::Program {
            number: p.number.clone(),
            project: doc.project.clone(),
            material: doc.material.clone(),
            grade: doc.grade.clone(),
            thickness: doc.thickness,
            machine: machine.map(|m| m.title(settings.lang())).unwrap_or_default(),
            started: run.as_ref().map(|r| time(r.started)).transpose()?.unwrap_or_default(),
            ended: ended.map(time).transpose()?.unwrap_or_default(),
            // "Kesildi" bilgisayardan dendiyse süre ölçü sayılmaz.
            seconds: run.as_ref().filter(|r| r.counted && r.ended.is_some()).map(|r| r.work(clock()) as f64),
            estimated: estimated.map(f64::round),
        },
        sheet: Used {
            id: sheet.unwrap_or_default(),
            code: doc.code.clone(),
            heat: doc.heat.clone(),
            width: doc.width,
            height: doc.height,
            r#yield: if gross > 0.0 { round(doc.placed / gross) } else { 0.0 },
            sheets: if remnant { 0.0 } else { 1.0 },
            m2: round(used / 1e6),
            kg: round(used * doc.thickness * density / 1e6),
            unit: if map.per > 0.0 { map.unit } else { String::new() },
            used: if gross > 0.0 { round(map.per * used / gross) } else { 0.0 },
        },
        parts,
        remnants,
        report: None,
        nest: vec![],
    })
}

/// İletinin adı: `cut-N-0007-3f2a91c0`. Dosya adı ve rapor adı bundan gelir.
fn named(l: &Letter) -> String {
    let kind = serde_json::to_value(l.kind).ok().and_then(|k| k.as_str().map(str::to_owned)).unwrap_or_default();
    format!("{kind}-{}-{}", safe(&l.number), &l.uid[..8.min(l.uid.len())])
}

/// Yerleşim raporu; saklanmamışsa yok.
fn pdf(db: &Connection, e: &Erp, l: &Letter) -> Result<Option<Vec<u8>>> {
    let wanted = e.attach && matches!(l.kind, Event::Released | Event::Cut);
    let same = || Ok::<_, anyhow::Error>(shop::program(db, l.program)?.is_some_and(|p| p.number == l.number));
    if wanted && same()? { kept::plain(db, l.program, "pdf") } else { Ok(None) }
}

// ---------------------------------------------------------------- gönderim

/// Yazılamayan ileti (bozuk kayıt) sırayı tıkamasın: hatasıyla ayrılır, kullanıcı görür.
pub fn stuck(app: &App, erp: i64, why: &anyhow::Error) -> Result<()> {
    let text = crate::told(why, &super::language(app))["message"].as_str().unwrap_or_default().to_owned();
    let db = lock(&app.0.db);
    if let Some(mut l) = select(db.sql(), "WHERE erp = ?1 AND state = 'waiting' AND due <= ?2 ORDER BY id LIMIT 1", [erp, clock()])?.pop() {
        (l.fault, l.detail) = (Some(Fault::Refused), text.clone());
        save(db.sql(), &l, "failed", 0)?;
        log(db.sql(), erp, true, "failed", &json!({ "number": l.number, "kind": l.kind, "text": text }))?;
    }
    Ok(())
}

/// Sıradaki iletiyi gönderir; `false`: şimdilik iş yok.
pub fn next(app: &App, erp: i64) -> Result<bool> {
    let (e, mut l, before, language) = {
        let db = lock(&app.0.db);
        let sql = db.sql();
        let mut e = get(sql, erp)?;
        if !e.on {
            return Ok(false);
        }
        let Some(mut l) = select(sql, "WHERE erp = ?1 AND state = 'waiting' AND due <= ?2 ORDER BY id LIMIT 1", [erp, clock()])?.pop() else {
            return Ok(false);
        };
        e.setup.zone = floor::offset(sql)?;
        if matches!(l.kind, Event::Released | Event::Cut) {
            let p = shop::program(sql, l.program)?.filter(|p| p.number == l.number);
            if l.done.is_empty() {
                let Some(p) = &p else {
                    save(sql, &l, "cancelled", 0)?;
                    return Ok(true);
                };
                l.report = Some(write(&db, &e, &l, p)?);
            }
        } else if let Some(r) = &mut l.report {
            (r.id, r.created) = (l.uid.clone(), sql.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| r.get(0))?);
        }
        if let (Kind::Fulcrum, Event::Released | Event::Cancelled, Some(r)) = (e.setup.kind, l.kind, &mut l.report) {
            // Fulcrum yerleşimi iş emri başına bir bütün olarak alır.
            r.nest =
                shop::pick(sql, "WHERE project = ?1 ORDER BY id", [&l.job])?.iter().map(|p| write(&db, &e, &Letter::default(), p)).collect::<Result<_>>()?;
        }
        let title = format!("{}.pdf", named(&l));
        if let Some(bytes) = pdf(sql, &e, &l)?
            && let Some(r) = &mut l.report
        {
            r.report = Some(Attached { name: title, bytes, ..Default::default() });
        }
        save(sql, &l, "waiting", TAKEN)?;
        let before = if l.of.is_empty() { Letter::default() } else { select(sql, "WHERE uid = ?1", [&l.of])?.pop().unwrap_or_default() };
        (e, l, before, db.get::<Settings>("settings").language)
    };
    let dry = !e.write && !l.real;
    let id = l.id;
    let mut keep = |done: &BTreeMap<String, Value>| {
        let json = serde_json::to_string(done).unwrap_or_default();
        lock(&app.0.db).sql().execute("UPDATE outbox SET json = json_set(json, '$.done', json(?2)) WHERE id = ?1", params![id, json]).ok();
    };
    let mut steps = Steps::new(dry, std::mem::take(&mut l.done), before.done.clone(), &mut keep);
    let report = l.report.clone().unwrap_or_default();
    let done = match e.setup.kind {
        Kind::Rest => offer(&report, &mut steps),
        Kind::Folder => drop_in(&e, &l, &before, &report, &mut steps, lang(&language)),
        _ => secret(&e.setup).and_then(|key| erp::open(&e.setup, &key)).and_then(|mut s| s.send(&report, &mut steps)),
    };
    (l.done, l.tries) = (steps.done, l.tries + 1);
    if l.steps.iter().all(|s| steps.log.iter().all(|x| x.key != s.key)) && !dry {
        l.steps.extend(steps.log);
    } else {
        l.steps = steps.log;
    }
    let db = lock(&app.0.db);
    let sql = db.sql();
    let (state, due): (String, i64) = sql.query_row("SELECT state, due FROM outbox WHERE id = ?1", [l.id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    // Gönderim sürerken geri alındıysa sonucu yine yazılır; geri alma iletisi buna bakar.
    let gone = state != "waiting";
    let kind = serde_json::to_value(l.kind)?;
    match done {
        Ok(sent) => {
            (l.fault, l.ended, l.settled) = (None, Some(shop::now(sql)?), e.setup.kind.calls() && !sent.draft);
            l.detail.clear();
            for m in &sent.manual {
                if !dry {
                    tell(sql, e.id, "manual", None, None, &json!({ "number": l.number, "name": m.name, "why": m.why }))?;
                }
            }
            let next = match e.setup.kind {
                _ if gone => state.as_str(),
                _ if dry => "dry",
                Kind::Rest => "ready",
                _ => "sent",
            };
            log(sql, e.id, false, next, &json!({ "number": l.number, "kind": kind, "names": sent.names, "draft": sent.draft }))?;
            l.sent = Some(sent);
            save(sql, &l, next, 0)?;
        }
        Err(x) => {
            let text = explain(&e.name, &x, &language);
            (l.fault, l.detail) = (Some(x.fault), x.detail.clone());
            let wait = clock() + WAIT[(l.tries - 1).min(WAIT.len() - 1)];
            if gone {
                save(sql, &l, &state, 0)?;
            } else if due != TAKEN {
                // Kullanıcı bu arada ayarı düzeltti veya "yeniden dene" dedi.
                save(sql, &l, "waiting", 0)?;
                return Ok(true);
            } else if x.fault.passes() {
                save(sql, &l, "waiting", wait)?;
                // Öbürleri de beklesin; her biri ayrı ayrı zaman aşımına uğramasın.
                sql.execute("UPDATE outbox SET due = ?2 WHERE erp = ?1 AND state = 'waiting' AND due < ?2", [e.id, wait])?;
            } else {
                save(sql, &l, "failed", 0)?;
            }
            // Geçici hata her denemede yeniden yazılmaz.
            if l.tries == 1 || !x.fault.passes() {
                log(sql, e.id, true, "failed", &json!({ "number": l.number, "kind": kind, "text": text }))?;
            }
        }
    }
    Ok(true)
}

/// Yerel API: ERP gelip alana kadar bekler.
fn offer(r: &Report, steps: &mut Steps) -> snp_link::Result<Sent> {
    if steps.dry {
        steps.once("file", What::File, "GET /erp/v1/messages", serde_json::to_value(r).unwrap_or_default(), |_| Ok(Value::Null))?;
    }
    Ok(Sent::default())
}

/// Alışveriş klasörü: önce rapor, sonra ileti; ERP iletiyi gördüğünde rapor yerindedir.
fn drop_in(e: &Erp, l: &Letter, before: &Letter, r: &Report, steps: &mut Steps, language: usize) -> snp_link::Result<Sent> {
    let folders = Folders::open(&e.setup.folder, language)?;
    let name = format!("{}.{}", named(l), e.setup.format.extension());
    if !l.of.is_empty() {
        // ERP daha almadıysa eski dosya geri çekilir; hiç yazılmadıysa söylenecek bir şey yoktur.
        let Some(old) = before.file() else { return Ok(Sent::default()) };
        if !steps.dry && !steps.done.contains_key("file") && folders.withdraw(old) {
            let stem = old.rsplit_once('.').map_or(old, |x| x.0);
            folders.withdraw(&format!("{stem}.pdf"));
            return Ok(Sent::default());
        }
    }
    let body = json!({ "file": name, "report": r });
    steps.once("file", What::File, &folders.at(Bin::Out).display().to_string(), body, |_| {
        // Yazıldıktan hemen sonra program kapandıysa dosya oradadır, ama kaydı yoktur.
        folders.withdraw(&name);
        if let Some(a) = &r.report {
            folders.write(&a.name, &a.bytes)?;
        }
        folders.write(&name, &e.setup.format.write(r))?;
        Ok(name.clone().into())
    })?;
    Ok(Sent { names: vec![name], ..Default::default() })
}

// ---------------------------------------------------------------- ERP'nin işlemesi

/// ERP'de taslak duran iletiler ve adımları.
pub fn drafts(db: &Connection, erp: i64) -> Result<BTreeMap<String, BTreeMap<String, Value>>> {
    let list = select(db, "WHERE erp = ?1 AND state = 'sent' AND NOT json_extract(json, '$.settled')", [erp])?;
    Ok(list.into_iter().map(|l| (l.uid, l.done)).collect())
}

/// ERP'nin işlediği iletiler işaretlenir; plakaları artık ERP'nin stok sayısında düşülmüştür.
pub fn settle(db: &Connection, erp: i64, done: impl Fn(&Letter) -> bool) -> Result<()> {
    for mut l in select(db, "WHERE erp = ?1 AND state = 'sent' AND NOT json_extract(json, '$.settled')", [erp])? {
        if done(&l) {
            l.settled = true;
            save(db, &l, "sent", 0)?;
        }
    }
    Ok(())
}

/// ERP'nin stok sayısına daha girmemiş kesimler: plaka kaydı → adet. Geri alınan kesim eksi sayılır.
pub fn pending(db: &Connection, erp: i64) -> Result<BTreeMap<i64, i64>> {
    let mut out = BTreeMap::new();
    let sql = "WHERE erp = ?1 AND kind IN ('cut', 'undone') AND (state IN ('waiting', 'failed', 'dry', 'ready') OR (state = 'sent' AND NOT json_extract(json, '$.settled')))";
    for l in select(db, sql, [erp])? {
        if let Some(s) = l.stock {
            *out.entry(s).or_insert(0) += if l.kind == Event::Cut { 1 } else { -1 };
        }
    }
    Ok(out)
}

/// Yerel API'de bekleyen iletiler. Okunan ileti onaylanana kadar yeniden verilir.
pub fn ready(db: &Connection, e: &Erp) -> Result<Vec<Report>> {
    let mut out = vec![];
    for mut l in select(db, &format!("WHERE erp = ?1 AND state = 'ready' ORDER BY id LIMIT {PAGE}"), [e.id])? {
        let Some(mut r) = l.report.clone() else { continue };
        if let Some(bytes) = pdf(db, e, &l)? {
            use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
            r.report = Some(Attached { name: format!("{}.pdf", named(&l)), data: BASE64.encode(bytes), ..Default::default() });
        }
        if !l.taken {
            l.taken = true;
            save(db, &l, "ready", 0)?;
        }
        out.push(r);
    }
    Ok(out)
}

/// ERP iletiyi işledi. Aynı onay ikinci kez gelebilir.
pub fn acknowledge(db: &Connection, e: &Erp, uid: &str) -> Result<bool> {
    let Some(mut l) = select(db, "WHERE erp = ?1 AND uid = ?2 AND state IN ('ready', 'sent')", params![e.id, uid])?.pop() else { return Ok(false) };
    if l.state == "ready" {
        (l.settled, l.ended) = (true, Some(shop::now(db)?));
        save(db, &l, "sent", 0)?;
        log(db, e.id, false, "sent", &json!({ "number": l.number, "kind": l.kind }))?;
    }
    Ok(true)
}

// ---------------------------------------------------------------- arayüz

/// Kullanıcının kararı: `send` gönder veya yeniden dene, değilse "ERP'ye elle işledim". Uyandırılacak
/// bağlantılar döner.
pub fn decide(app: &App, ids: &[i64], send: bool) -> Result<BTreeSet<i64>> {
    let db = lock(&app.0.db);
    let sql = db.sql();
    let tx = sql.unchecked_transaction()?;
    let mut out = BTreeSet::new();
    for id in ids {
        let mut l = select(sql, "WHERE id = ?1", [id])?.pop().ok_or_else(|| fail(Code::NotFound, &[]))?;
        let due: i64 = sql.query_row("SELECT due FROM outbox WHERE id = ?1", [id], |r| r.get(0))?;
        ensure!(matches!(l.state.as_str(), "waiting" | "failed" | "dry" | "ready") && due != TAKEN, fail(Code::ErpSent, &[&l.number]));
        if send {
            // Ne olduğu bilinemeyen adımı yineleme kararı kullanıcınındır.
            if l.fault == Some(Fault::Unsure) {
                l.done.retain(|k, _| !k.starts_with('~'));
            }
            if l.state == "dry" {
                (l.real, l.steps) = (true, vec![]);
            }
            save(sql, &l, if l.state == "ready" { "ready" } else { "waiting" }, 0)?;
        } else {
            (l.settled, l.ended) = (true, Some(shop::now(sql)?));
            save(sql, &l, "hand", 0)?;
            log(sql, l.erp, false, "hand", &json!({ "number": l.number, "kind": l.kind }))?;
        }
        out.insert(l.erp);
    }
    tx.commit()?;
    Ok(out)
}

fn shown(l: &Letter, name: &str, language: &str) -> Value {
    let message = l.fault.map(|f| explain(name, &Error { fault: f, detail: l.detail.clone(), left: false }, language));
    let count = |f: &dyn Fn(&Cut) -> u32| l.report.as_ref().map(|r| r.parts.iter().map(f).sum::<u32>());
    json!({
        "id": l.id, "erp": l.erp, "kind": l.kind, "state": l.state, "number": l.number, "project": l.project, "at": l.at, "ended": l.ended, "message": message,
        "unsure": l.fault == Some(Fault::Unsure), "names": l.sent.as_ref().map(|s| &s.names), "draft": l.sent.as_ref().is_some_and(|s| s.draft) && !l.settled,
        "settled": l.settled, "taken": l.taken, "good": count(&|c| c.good), "scrap": count(&|c| c.scrap),
    })
}

/// Giden iletiler; karar bekleyenler başta.
pub fn list(app: &App, a: &Value) -> Result<Value> {
    let erp: i64 = arg(a, "erp")?;
    let db = lock(&app.0.db);
    let (e, language) = (get(db.sql(), erp)?, db.get::<Settings>("settings").language);
    let all = select(db.sql(), "WHERE erp = ?1 ORDER BY state IN ('failed', 'dry', 'ready', 'waiting') DESC, id DESC LIMIT 300", [erp])?;
    Ok(all.iter().map(|l| shown(l, &e.name, &language)).collect())
}

/// Bir iletinin içeriği ve ERP'de yapılan (veya yapılacak) adımlar.
pub fn one(app: &App, id: i64) -> Result<Value> {
    let db = lock(&app.0.db);
    let mut l = select(db.sql(), "WHERE id = ?1", [id])?.pop().ok_or_else(|| fail(Code::NotFound, &[]))?;
    let (e, language) = (get(db.sql(), l.erp)?, db.get::<Settings>("settings").language);
    if l.report.is_none()
        && let Some(p) = shop::program(db.sql(), l.program)?.filter(|p| p.number == l.number)
    {
        l.report = Some(write(&db, &e, &l, &p)?);
    }
    let mut v = shown(&l, &e.name, &language);
    v["steps"] = serde_json::to_value(&l.steps)?;
    v["report"] = serde_json::to_value(&l.report)?;
    v["manual"] = serde_json::to_value(l.sent.as_ref().map(|s| &s.manual))?;
    Ok(v)
}
