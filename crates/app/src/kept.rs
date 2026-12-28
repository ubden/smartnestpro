//! Yayımlanan programın dosyaları: makineye ne gittiği sonradan da bilinsin diye içerik, özeti
//! ve revizyonuyla saklanır. Aynı ayarlarla istenen dosya yeniden üretilmez, saklanan verilir.
use std::io::{Read, Write};

use anyhow::{Result, ensure};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use snp_export::Options;
use snp_host::WEB;

use crate::{
    App, cam, docs, erp, files, lock,
    machines::{self, Machine, Output},
    messages::{Code, fail},
    project::Project,
    settings::Settings,
    shop,
};

/// Makineye bağlı olmayan dosyaların makine numarası.
const ANY: i64 = 0;

#[derive(Clone, Debug, Serialize)]
pub struct Kept {
    pub extension: String,
    /// Aynı makineye aynı programın kaçıncı içeriği.
    pub revision: u32,
    pub sha: String,
    pub size: usize,
}

pub fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// İçeriği saklar; aynı içerik bir kez durur.
pub fn store(db: &Connection, bytes: &[u8]) -> Result<String> {
    let id = sha(bytes);
    let known: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM blob WHERE sha = ?1)", [&id], |r| r.get(0))?;
    if !known {
        let mut z = ZlibEncoder::new(vec![], Compression::default());
        z.write_all(bytes)?;
        db.execute("INSERT INTO blob VALUES (?1, ?2, ?3)", params![id, bytes.len() as i64, z.finish()?])?;
    }
    Ok(id)
}

pub fn content(db: &Connection, sha: &str) -> Result<Vec<u8>> {
    let packed: Option<Vec<u8>> = db.query_row("SELECT data FROM blob WHERE sha = ?1", [sha], |r| r.get(0)).optional()?;
    let mut out = vec![];
    ZlibDecoder::new(packed.ok_or_else(|| fail(Code::NotFound, &[]))?.as_slice()).read_to_end(&mut out)?;
    Ok(out)
}

/// Hiçbir programın ve bekleyen gönderimin kullanmadığı içerikler gider.
pub fn sweep(db: &Connection) -> Result<()> {
    db.execute(
        "DELETE FROM blob WHERE sha NOT IN (SELECT sha FROM program_file) AND sha NOT IN (SELECT sha FROM delivery WHERE state IN ('waiting', 'failed'))",
        [],
    )?;
    Ok(())
}

fn find(db: &Connection, program: i64, kind: &str, machine: i64) -> Result<Option<(Kept, String)>> {
    let sql = "SELECT f.extension, f.revision, f.sha, b.size, f.recipe FROM program_file f JOIN blob b ON b.sha = f.sha WHERE program = ?1 AND kind = ?2 AND machine = ?3";
    let row = |r: &rusqlite::Row| {
        let kept = Kept { extension: r.get(0)?, revision: r.get(1)?, sha: r.get(2)?, size: r.get::<_, u32>(3)? as usize };
        Ok((kept, r.get(4)?))
    };
    Ok(db.query_row(sql, params![program, kind, machine], row).optional()?)
}

fn put(db: &Connection, program: i64, kind: &str, machine: i64, recipe: &str, extension: &str, bytes: &[u8]) -> Result<Kept> {
    let old = find(db, program, kind, machine)?.map(|o| o.0);
    let sha = store(db, bytes)?;
    let revision = old.as_ref().map_or(1, |o| if o.sha == sha { o.revision } else { o.revision + 1 });
    db.execute(
        "INSERT OR REPLACE INTO program_file(program, kind, machine, extension, revision, sha, recipe, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![program, kind, machine, extension, revision, sha, recipe, shop::now(db)?],
    )?;
    if old.is_some_and(|o| o.sha != sha) {
        sweep(db)?;
    }
    Ok(Kept { extension: extension.into(), revision, sha, size: bytes.len() })
}

/// Projenin yalnız verilen programları; malzemesi yayımlandığı günkü gibi.
fn only(p: &Project, programs: &[shop::Program]) -> Project {
    let mut p = p.clone();
    p.result = None;
    p.released.retain(|r| programs.iter().any(|x| r.program == Some(x.id) && r.number == x.number));
    if let Some(x) = programs.first() {
        (p.name, p.material, p.grade, p.thickness) = (x.doc.project.clone(), x.doc.material.clone(), x.doc.grade.clone(), x.doc.thickness);
    }
    p
}

fn kind(m: &Machine) -> &'static str {
    match m.output {
        Output::Dxf => "dxf",
        Output::Nc => "nc",
    }
}

/// Dosyanın içeriğini belirleyen her ayar; değişmediyse saklanan dosya geçerlidir.
fn recipe(app: &App, s: &Settings, m: &Machine, x: &shop::Program) -> Result<String> {
    match m.output {
        Output::Dxf => Ok(serde_json::to_string(&m.dxf.clone().unwrap_or_else(machines::dxf))?),
        Output::Nc => cam::recipe(app, s, &x.doc.material, x.doc.thickness).ok_or_else(|| fail(Code::CamNone, &[])),
    }
}

fn day(date: &str) -> &str {
    date.get(..10).unwrap_or(date)
}

/// Yayımlanan plakanın makineye gidecek dosyası. Proje açık değilse ve makinenin ayarları
/// yayımdan sonra değiştiyse yeniden üretilemez. `accept`: post'un ilk kullanım uyarısı onaylandı.
pub fn file(app: &App, program: i64, machine: i64, accept: bool) -> Result<Kept> {
    let (settings, m, x) = {
        let db = lock(&app.0.db);
        let x = shop::program(db.sql(), program)?.ok_or_else(|| fail(Code::NotFound, &[]))?;
        (machines::seen(&db, Some(machine))?, machines::get(&db, machine)?, x)
    };
    let (kind, recipe) = (kind(&m), recipe(app, &settings, &m, &x)?);
    let old = find(lock(&app.0.db).sql(), program, kind, machine)?;
    if let Some((kept, r)) = old
        && r == recipe
    {
        return Ok(kept);
    }
    let project = app.state().project.clone();
    let project = only(&project, std::slice::from_ref(&x));
    ensure!(project.uid == x.project && !project.released.is_empty(), fail(Code::ProjectNeeded, &[&x.number, &x.doc.project]));
    let (extension, bytes) = make(app, &settings, &m, &x, &project, accept)?;
    put(lock(&app.0.db).sql(), program, kind, machine, &recipe, &extension, &bytes)
}

fn make(app: &App, s: &Settings, m: &Machine, x: &shop::Program, p: &Project, accept: bool) -> Result<(String, Vec<u8>)> {
    let sheets: Vec<_> = docs::sheets(p, s)?.into_iter().map(|q| q.1).collect();
    Ok(match m.output {
        Output::Dxf => ("dxf".into(), snp_export::dxf(&sheets, &m.dxf.clone().unwrap_or_else(machines::dxf))?),
        Output::Nc => {
            let a = json!({ "final": true, "accept": accept, "machine": m.id, "date": day(&x.released), "number": x.number });
            let (mut out, _) = cam::code(app, s, p, &docs::job(app, p, &a), &sheets, &|_| String::new(), &a)?;
            let (_, extension, bytes) = out.pop().ok_or_else(|| fail(Code::NotFound, &[]))?;
            (extension, bytes)
        }
    })
}

impl App {
    /// Yayımlanan plakaların çizimi, resmi ve seçili makinenin dosyası saklanır. Post daha
    /// onaylanmamışsa kod atlanır; gönderirken üretilir.
    pub(crate) fn keep(&self, programs: &[i64]) -> Result<()> {
        if WEB || programs.is_empty() {
            return Ok(());
        }
        let (settings, machine, options, list, report) = {
            let db = lock(&self.0.db);
            let list: Vec<_> = shop::programs(db.sql())?.into_iter().filter(|p| programs.contains(&p.id)).collect();
            (
                db.get::<Settings>("settings"),
                machines::get(&db, machines::active(&db))?,
                db.get::<Option<Options>>("output").unwrap_or_default(),
                list,
                erp::wants_report(db.sql()),
            )
        };
        let project = self.state().project.clone();
        let project = only(&project, &list);
        let sheets = docs::sheets(&project, &settings)?;
        let work: Vec<_> = sheets.iter().filter_map(|(_, s)| Some((list.iter().find(|x| x.number == s.number)?, s))).collect();
        let plain = serde_json::to_string(&options)?;
        let made = files::parallel(&work, |(x, sheet)| -> Result<_> {
            let own = Project { released: project.released.iter().filter(|r| r.number == x.number).cloned().collect(), ..project.clone() };
            let file = recipe(self, &settings, &machine, x).and_then(|r| Ok((r, make(self, &settings, &machine, x, &own, false)?)));
            // Resimdeki numara, işin parça listesindeki sırasıdır.
            let mut plan = (*sheet).clone();
            for r in &own.released {
                for (item, at) in plan.items.iter_mut().zip(&r.placements) {
                    item.row = r.parts.iter().position(|u| u.id.to_string() == at.part_id).unwrap_or(item.row);
                }
            }
            let a = json!({ "number": x.number, "date": day(&x.released) });
            let pdf = report.then(|| docs::sheet_report(self, &own, &settings, &a)).transpose()?;
            Ok((snp_export::dxf(std::slice::from_ref(*sheet), &options)?, snp_export::report::board(&plan).svg().into_bytes(), file.ok(), pdf))
        });
        let db = lock(&self.0.db);
        let tx = db.sql().unchecked_transaction()?;
        for ((x, _), made) in work.iter().zip(made) {
            let (dxf, svg, file, pdf) = made?;
            put(db.sql(), x.id, "dxf", ANY, &plain, "dxf", &dxf)?;
            put(db.sql(), x.id, "svg", ANY, "", "svg", &svg)?;
            if let Some(pdf) = pdf {
                put(db.sql(), x.id, "pdf", ANY, "", "pdf", &pdf)?;
            }
            if let Some((recipe, (extension, bytes))) = file {
                put(db.sql(), x.id, kind(&machine), machine.id, &recipe, &extension, &bytes)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Projedeki "kesildi" bilgisini atölye kaydıyla eşitler: plaka proje kapalıyken de kesilebilir.
    /// Bu bilgisayarda kaydı olmayan programa dokunulmaz.
    pub(crate) fn reconcile(&self) -> Result<()> {
        let mut s = self.state();
        if s.project.released.is_empty() {
            return Ok(());
        }
        let (list, bad) = {
            let db = lock(&self.0.db);
            let bad = shop::rows(db.sql(), "SELECT program, part, quantity FROM scrap ORDER BY program, part", [], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, u32>(1)? as usize, r.get::<_, u32>(2)?))
            })?;
            (shop::pick(db.sql(), "WHERE project = ?1", [&s.project.uid])?, bad)
        };
        let fix = |p: &mut Project| {
            let mut changed = false;
            for r in &mut p.released {
                let Some(x) = list.iter().find(|x| Some(x.id) == r.program && x.project == p.uid && x.number == r.number) else { continue };
                let cut = (x.state == "cut").then_some(x.id);
                // Bozulan parça yeniden kesilecekler arasına döner.
                let scrapped: Vec<_> = bad.iter().filter(|b| b.0 == x.id).filter_map(|b| Some((x.doc.parts.get(b.1)?.part, b.2))).filter(|b| b.0 > 0).collect();
                changed |= r.cut != cut || r.scrapped != scrapped;
                (r.cut, r.scrapped) = (cut, scrapped);
            }
            changed
        };
        let s = &mut *s;
        for p in s.undo.iter_mut().chain(&mut s.redo) {
            fix(p);
        }
        if fix(&mut s.project) {
            // Kaydedilmiş proje "değişti" sayılmaz: bu bilgi her açılışta atölye kaydından gelir.
            s.version += 1;
        }
        Ok(())
    }
}

/// Saklanan dosyaların listesi: `shop.program.files`.
pub fn list(db: &Connection, program: i64) -> Result<Value> {
    let mut q = db.prepare("SELECT f.kind, f.machine, f.extension, f.revision, f.sha, b.size, f.at FROM program_file f JOIN blob b ON b.sha = f.sha WHERE program = ?1 ORDER BY f.kind, f.machine")?;
    let rows = q.query_map([program], |r| {
        Ok(json!({
            "kind": r.get::<_, String>(0)?, "machine": r.get::<_, i64>(1)?, "extension": r.get::<_, String>(2)?, "revision": r.get::<_, i64>(3)?,
            "sha": r.get::<_, String>(4)?, "size": r.get::<_, i64>(5)?, "at": r.get::<_, String>(6)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.into())
}

/// Programın saklanan çizimi, resmi veya raporu (`dxf`, `svg`, `pdf`); makineye özel olmayan hâli.
pub fn plain(db: &Connection, program: i64, kind: &str) -> Result<Option<Vec<u8>>> {
    find(db, program, kind, ANY)?.map(|(k, _)| content(db, &k.sha)).transpose()
}
