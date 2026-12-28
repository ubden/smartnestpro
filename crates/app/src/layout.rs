//! Yerleşim üzerinde elle iş: taşıma, sabitleme, plaka yayımlama, kesildi, artık.
use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use snp_engine::{
    Layout, Placement, RigidTransform, Sheet, check,
    check::measure,
    place::Board,
    remnant::{self, Rest},
    worker::EngineKind,
};

use crate::{
    App, arg, lock,
    messages::{Code, fail},
    project::{Method, Outcome, Part, Plate, Project, Released, Rotation, Used},
    settings::Settings,
    shop::{self, ProgramDoc, ProgramPart, Stock},
};

/// Bir yerleşim: (parça, kopya).
type Id = (u32, u32);

fn id(p: &Placement) -> Id {
    (p.part_id.parse().unwrap_or(0), p.copy_index)
}

fn may_turn(p: Option<&Part>, project: &Project, radians: f64) -> bool {
    let Some(p) = p else { return true };
    let d = radians.to_degrees().rem_euclid(360.0);
    let is = |a: f64| ((d - a + 180.0).rem_euclid(360.0) - 180.0).abs() < 1e-5;
    match &p.rule.as_ref().unwrap_or(&project.nest.rule).rotation {
        Rotation::Free => true,
        Rotation::Quarter => [0.0, 90.0, 180.0, 270.0].iter().any(|a| is(*a)),
        Rotation::Grain => is(0.0) || is(180.0),
        Rotation::Fixed => is(0.0),
        Rotation::List { degrees } => degrees.iter().any(|a| is(a.rem_euclid(360.0))),
    }
}

/// Ölçüleri yeniden hesaplar; yerleşim geçersizse hata.
fn refresh(project: &Project, r: &mut Outcome) -> Result<()> {
    r.layout.sheets.retain(|s| r.layout.placements.iter().any(|p| p.sheet_id == s.id));
    let (mut job, terms) = project.work_of(r, false)?;
    let asked = r.metrics.requested_parts;
    for p in &mut job.parts {
        p.quantity = r.parts.iter().find(|u| u.id.to_string() == p.id).map_or(0, |u| u.quantity);
    }
    r.metrics = check(&job, &terms, &r.layout).map_err(|e| fail(Code::MoveBreaks, &[&format!("{e:#}")]))?;
    r.metrics.requested_parts = asked;
    Ok(())
}

#[derive(Deserialize)]
struct Move {
    items: Vec<Id>,
    /// Kayma (mm) ve seçimin ortası çevresinde dönüş (derece).
    by: [f64; 2],
    #[serde(default)]
    turn: f64,
    /// Başka plakaya taşınıyorsa.
    sheet: Option<String>,
    /// Bu kadar yakındaki komşuya yapışır (mm).
    #[serde(default)]
    snap: f64,
}

/// Seçilen parçaları taşır; düştüğü yer doluysa en yakın boş yere oturtur.
fn moved(p: &Project, r: &Outcome, m: &Move) -> Result<Vec<Placement>> {
    ensure!([m.by[0], m.by[1], m.turn, m.snap].iter().all(|v| v.is_finite()), fail(Code::BadNumber, &[&"?"]));
    let own: Vec<&Placement> = r.layout.placements.iter().filter(|x| m.items.contains(&id(x))).collect();
    let first = own.first().ok_or_else(|| fail(Code::NotFound, &[]))?;
    let sheet = m.sheet.clone().unwrap_or_else(|| first.sheet_id.clone());
    let (job, terms) = p.work_of(r, false)?;
    let part = |x: &Placement| job.parts.iter().find(|j| j.id == x.part_id).ok_or_else(|| fail(Code::NotFound, &[]));
    // Dönüş merkezi: seçimin kutusunun ortası.
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut reach: f64 = 0.0;
    for x in &own {
        for q in snp_engine::terms::put(&part(x)?.geometry, &x.transform).iter().flat_map(|g| &g.outer) {
            b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
        }
    }
    reach = reach.max(b[2] - b[0]).max(b[3] - b[1]);
    let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let (sin, cos) = m.turn.to_radians().sin_cos();
    let mut list = vec![];
    for x in &own {
        let t = &x.transform;
        let radians = t.rotation_radians + m.turn.to_radians();
        ensure!(m.turn == 0.0 || may_turn(p.parts.iter().find(|q| q.id == id(x).0), p, radians), fail(Code::TurnForbidden, &[]));
        let d = [t.translation[0] - c[0], t.translation[1] - c[1]];
        let at = [c[0] + d[0] * cos - d[1] * sin + m.by[0], c[1] + d[0] * sin + d[1] * cos + m.by[1]];
        list.push((part(x)?, RigidTransform { translation: at, rotation_radians: radians, mirrored: t.mirrored }));
    }
    let board = Board::new(&job, &terms, &r.layout, &sheet, &|x| m.items.contains(&id(x)))?;
    let by = board.settle(&list, m.snap.clamp(0.0, 100.0), (reach * 1.2).clamp(50.0, 1500.0)).ok_or_else(|| fail(Code::NoRoom, &[]))?;
    Ok(own
        .into_iter()
        .zip(list)
        .map(|(x, (_, t))| Placement {
            sheet_id: sheet.clone(),
            transform: RigidTransform { translation: [t.translation[0] + by[0], t.translation[1] + by[1]], ..t },
            ..x.clone()
        })
        .collect())
}

/// Bir plakayı sonuçtan ayırır; kalan kopyalar yeniden numaralanır.
fn detach(r: &mut Outcome, sheet: &str) -> Result<(Sheet, Vec<Placement>, Vec<Used>)> {
    let i = r.layout.sheets.iter().position(|s| s.id == sheet).ok_or_else(|| fail(Code::NotFound, &[]))?;
    let own = r.layout.sheets.remove(i);
    let (gone, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut r.layout.placements).into_iter().partition(|p| p.sheet_id == sheet);
    let mut parts = vec![];
    for u in &mut r.parts {
        let id = u.id.to_string();
        let n = gone.iter().filter(|p| p.part_id == id).count() as u32;
        if n > 0 {
            parts.push(Used { quantity: n, ..u.clone() });
            u.quantity = u.quantity.saturating_sub(n);
        }
    }
    let mut next: HashMap<String, u32> = HashMap::new();
    let mut names: BTreeMap<Id, Id> = BTreeMap::new();
    r.layout.placements = stay
        .into_iter()
        .map(|mut p| {
            let old = id(&p);
            let n = next.entry(p.part_id.clone()).or_default();
            p.copy_index = *n;
            *n += 1;
            names.insert(old, id(&p));
            p
        })
        .collect();
    r.pinned = r.pinned.iter().filter_map(|k| names.get(k).copied()).collect();
    Ok((own, gone, parts))
}

fn doc(project: &Project, plate: &Plate, parts: &[Used]) -> Result<ProgramDoc> {
    let mut placed = 0.0;
    for u in parts {
        placed += project.shape(&u.shape)?.area * f64::from(u.quantity);
    }
    let area = |r: &Vec<[f64; 2]>| snp_geom::area(r).abs();
    let gross = if plate.outline.is_empty() { plate.width * plate.height } else { area(&plate.outline) };
    Ok(ProgramDoc {
        project: project.name.clone(),
        plate: plate.name.clone(),
        code: plate.code.clone(),
        heat: plate.heat.clone(),
        material: project.material.clone(),
        grade: project.grade.clone(),
        thickness: project.thickness,
        density: project.density,
        width: plate.width,
        height: plate.height,
        area: (gross - plate.defects.iter().map(area).sum::<f64>()).max(0.0),
        placed,
        cost: plate.cost,
        parts: parts
            .iter()
            .map(|u| ProgramPart {
                name: u.name.clone(),
                code: u.tag.code.clone(),
                order: u.tag.order.clone(),
                customer: u.tag.customer.clone(),
                line: u.tag.line,
                item: u.tag.item,
                quantity: u.quantity,
            })
            .collect(),
        ..Default::default()
    })
}

/// Bu projenin atölye kaydındaki programı; başka bilgisayarda yayımlandıysa yoktur.
fn program(db: &rusqlite::Connection, p: &Project, r: &Released) -> Result<Option<shop::Program>> {
    let found = r.program.map(|id| shop::program(db, id)).transpose()?.flatten();
    Ok(found.filter(|x| x.project == p.uid && x.number == r.number))
}

/// Yayımlanan plakayı sonuca geri koyar. Sonuç eskiyse veya parçanın şekli değiştiyse parça
/// yalnız yeniden aranacaklar arasına döner.
fn restore(project: &mut Project, rel: Released) -> Result<()> {
    let input = project.input();
    let mut r = match project.result.take() {
        Some(r) if r.input != input => {
            project.result = Some(r);
            return Ok(());
        }
        Some(r) => r,
        None => {
            let layout = Layout { version: 1, units: snp_engine::Units::Mm, sheets: vec![], placements: vec![] };
            let metrics = measure(&project.work_released(&rel)?.0, &Default::default(), &layout)?;
            Outcome {
                engine: EngineKind::Nestbolt,
                seconds: 0.0,
                layout,
                metrics,
                parts: vec![],
                plates: project.plates.clone(),
                input,
                blocked: project.blocked(),
                pinned: vec![],
                manual: true,
                taken: vec![],
                nest: Some(project.nest.clone()),
                proof: None,
            }
        }
    };
    if r.plates.iter().all(|p| p.id != rel.plate.id) {
        r.plates.push(rel.plate.clone());
    }
    let name = (1..).map(|n| format!("s{n}")).find(|n| r.layout.sheets.iter().all(|s| s.id != *n)).unwrap_or_default();
    r.layout.sheets.push(Sheet { id: name.clone(), stock_id: rel.plate.id.to_string() });
    r.parts = project.used();
    for p in rel.placements {
        let same = |u: &&Used| u.id.to_string() == p.part_id && rel.parts.iter().any(|x| x.id == u.id && x.shape == u.shape);
        if r.parts.iter().find(same).is_none() {
            continue;
        }
        let taken: Vec<u32> = r.layout.placements.iter().filter(|x| x.part_id == p.part_id).map(|x| x.copy_index).collect();
        let copy_index = (0..).find(|n| !taken.contains(n)).unwrap_or_default();
        r.layout.placements.push(Placement { sheet_id: name.clone(), copy_index, ..p });
    }
    for u in &mut r.parts {
        if project.parts.iter().any(|p| p.id == u.id && p.most) {
            u.quantity = r.layout.placements.iter().filter(|x| id(x).0 == u.id).count() as u32;
        }
    }
    r.metrics.requested_parts = asked(&r);
    refresh(project, &mut r)?;
    project.result = (!r.layout.sheets.is_empty()).then_some(r);
    Ok(())
}

/// Aranan adet: hiçbir plakaya sığmayanlar sayılmaz.
fn asked(r: &Outcome) -> usize {
    r.parts.iter().filter(|u| r.blocked.iter().all(|b| b.part != u.id)).map(|u| u.quantity as usize).sum()
}

/// Kesimde stoğa girecek artık: kullanıcının seçtiği aday ve bilgileri.
#[derive(Deserialize)]
struct Keep {
    rest: Rest,
    #[serde(default)]
    name: String,
    #[serde(default)]
    location: String,
    #[serde(default)]
    shelf: String,
    #[serde(default)]
    value: Option<f64>,
}

impl App {
    /// Sonucu değiştirir; süren arama varsa bırakılır, değişiklik geri alınabilir.
    fn change<R>(&self, same: Option<String>, f: impl FnOnce(&Project, &mut Outcome) -> Result<R>) -> Result<R> {
        self.detach();
        self.step(true, same, |p| {
            let mut r = p.result.take().ok_or_else(|| fail(Code::NoResult, &[]))?;
            let out = f(p, &mut r)?;
            p.result = (!r.layout.sheets.is_empty()).then_some(r);
            Ok(out)
        })
    }

    /// Veritabanıyla birlikte yürüyen adım: projedeki geçmiş geri alınamaz, çünkü stok da değişti.
    fn commit<R>(&self, f: impl FnOnce(&mut Project, &rusqlite::Connection) -> Result<R>) -> Result<R> {
        self.detach();
        let out = {
            let mut s = self.state();
            let mut next = s.project.clone();
            let guard = lock(&self.0.db);
            let tx = guard.sql().unchecked_transaction()?;
            let out = f(&mut next, guard.sql())?;
            tx.commit()?;
            drop(guard);
            next.prune();
            s.project = next;
            s.undo.clear();
            s.redo.clear();
            s.touch();
            out
        };
        // Stok ile proje dosyası ayrı düşmesin.
        if self.state().path.is_some() {
            self.save(None)?;
        }
        Ok(out)
    }

    pub(crate) fn layout(&self, name: &str, a: &Value) -> Result<Option<Value>> {
        match name {
            "layout.try" => {
                let m: Move = serde_json::from_value(a.clone())?;
                let p = self.state().project.clone();
                let r = p.result.as_ref().ok_or_else(|| fail(Code::NoResult, &[]))?;
                return Ok(Some(json!({ "placements": moved(&p, r, &m)? })));
            }
            "layout.move" => {
                let m: Move = serde_json::from_value(a.clone())?;
                self.change(crate::repeated("layout.move", a), |p, r| {
                    for new in moved(p, r, &m)? {
                        let key = id(&new);
                        r.layout.placements.iter_mut().filter(|x| id(x) == key).for_each(|x| *x = new.clone());
                        // Elle konan parça, yeniden yerleştirmede yerinde kalsın.
                        if !r.pinned.contains(&key) {
                            r.pinned.push(key);
                        }
                    }
                    r.manual = true;
                    refresh(p, r)
                })?;
            }
            "layout.pin" => {
                let (items, on): (Vec<Id>, bool) = (arg(a, "items")?, arg(a, "on")?);
                self.change(None, |_, r| {
                    r.pinned.retain(|k| !items.contains(k));
                    if on {
                        r.pinned.extend(r.layout.placements.iter().map(id).filter(|k| items.contains(k)));
                    }
                    Ok(())
                })?;
            }
            "layout.remove" => {
                let items: Vec<Id> = arg(a, "items")?;
                self.change(None, |p, r| {
                    r.taken.extend(r.layout.placements.iter().map(id).filter(|k| items.contains(k)));
                    r.layout.placements.retain(|x| !items.contains(&id(x)));
                    r.pinned.retain(|k| !items.contains(k));
                    r.manual = true;
                    refresh(p, r)
                })?;
            }
            "sheet.release" => {
                let sheets: Vec<String> = arg(a, "sheets")?;
                let programs = self.commit(|p, db| {
                    let mut programs = vec![];
                    ensure!(!p.stale(), fail(Code::Stale, &[]));
                    let mut r = p.result.take().ok_or_else(|| fail(Code::NoResult, &[]))?;
                    p.verify(&r)?;
                    for sheet in &sheets {
                        let (own, placements, parts) = detach(&mut r, sheet)?;
                        let plate = r.plates.iter().find(|x| x.id.to_string() == own.stock_id).ok_or_else(|| fail(Code::NotFound, &[]))?.clone();
                        let (program, number) = shop::release(db, &p.uid, plate.stock, &doc(p, &plate, &parts)?)?;
                        programs.push(program);
                        let id = p.id();
                        p.released.push(Released {
                            id,
                            number,
                            date: shop::now(db)?,
                            plate,
                            parts,
                            placements,
                            cut: None,
                            program: Some(program),
                            nest: r.nest.clone(),
                        });
                    }
                    if !r.layout.sheets.is_empty() {
                        r.metrics.requested_parts = asked(&r);
                        r.parts.retain(|u| u.quantity > 0);
                        refresh(p, &mut r)?;
                        r.input = p.input();
                        p.result = Some(r);
                    }
                    Ok(programs)
                })?;
                // Yayım bitti; saklanamayan dosya gönderirken yeniden üretilir.
                self.keep(&programs).ok();
            }
            "sheet.unrelease" => {
                let id: u32 = arg(a, "id")?;
                self.commit(|p, db| {
                    let i = p.released.iter().position(|r| r.id == id).ok_or_else(|| fail(Code::NotFound, &[]))?;
                    ensure!(p.released[i].cut.is_none(), fail(Code::SheetLocked, &[]));
                    let live = p.result.is_some() && !p.stale();
                    let rel = p.released.remove(i);
                    // Stok sayfasından zaten bırakılmış olabilir.
                    if let Some(x) = program(db, p, &rel)? {
                        shop::cancel(db, x.id)?;
                    }
                    let input = p.input();
                    if live && let Some(r) = &mut p.result {
                        r.input = input;
                    }
                    restore(p, rel)
                })?;
            }
            "sheet.remnants" => {
                let size: f64 = arg::<Option<f64>>(a, "size")?.unwrap_or_else(|| lock(&self.0.db).get::<Settings>("settings").process.remnant);
                let exact = a.get("exact").and_then(Value::as_bool).unwrap_or(false);
                let p = self.state().project.clone();
                let (nest, job, terms, layout, plate) = match arg::<Option<u32>>(a, "released")? {
                    Some(id) => {
                        let r = p.released.iter().find(|r| r.id == id).ok_or_else(|| fail(Code::NotFound, &[]))?;
                        let (job, terms, layout) = p.work_released(r)?;
                        (r.nest.clone().unwrap_or_else(|| p.nest.clone()), job, terms, layout, r.plate.clone())
                    }
                    None => {
                        let r = p.result.as_ref().ok_or_else(|| fail(Code::NoResult, &[]))?;
                        let sheet: String = arg(a, "sheet")?;
                        let mut layout = r.layout.clone();
                        layout.sheets.retain(|s| s.id == sheet);
                        layout.placements.retain(|x| x.sheet_id == sheet);
                        let own = layout.sheets.first().ok_or_else(|| fail(Code::NotFound, &[]))?;
                        let plate = r.plates.iter().find(|x| x.id.to_string() == own.stock_id).ok_or_else(|| fail(Code::NotFound, &[]))?.clone();
                        let (job, terms) = p.work_of(r, false)?;
                        (r.nest.clone().unwrap_or_else(|| p.nest.clone()), job, terms, layout, plate)
                    }
                };
                let sheet = &layout.sheets[0].id;
                let size = size.clamp(10.0, 5000.0);
                let list = if exact { remnant::shapes(&job, &layout, sheet, size)? } else { p.rests(&nest, &job, &terms, &layout, sheet, size, 3)? };
                // Topta işe yalnız kullanılan boy yazılır; kalan kendi değerini korur.
                let credit = if nest.method == Method::Roll { 1.0 } else { lock(&self.0.db).get::<Settings>("settings").process.credit };
                let gross = plate.width * plate.height;
                let out: Vec<_> = list
                    .into_iter()
                    .map(|r| json!({ "value": plate.cost.map(|c| c * r.area / gross * credit), "worth": remnant::worth_of(&r), "rest": r }))
                    .collect();
                return Ok(Some(Value::from(out)));
            }
            "sheet.cut" => {
                let (id, keep): (u32, Vec<Keep>) = (arg(a, "id")?, arg(a, "remnants")?);
                let made = self.commit(|p, db| {
                    let rel = p.released.iter().find(|r| r.id == id && r.cut.is_none()).ok_or_else(|| fail(Code::NotFound, &[]))?;
                    let program = program(db, p, rel)?.ok_or_else(|| fail(Code::ProgramMissing, &[&rel.number]))?.id;
                    let stock = keep
                        .into_iter()
                        .map(|k| {
                            // Dış hattın iç boşlukları kusur sayılır.
                            let shape = k.rest.outline.into_iter().next();
                            let (outline, defects) = shape.map_or((vec![], vec![]), |g| (g.outer, g.holes));
                            let name = if k.name.is_empty() { format!("{:.0} × {:.0}", k.rest.width, k.rest.height) } else { k.name };
                            Stock {
                                name,
                                material: p.material.clone(),
                                grade: p.grade.clone(),
                                thickness: p.thickness,
                                width: k.rest.width,
                                height: k.rest.height,
                                location: k.location,
                                shelf: k.shelf,
                                cost: k.value,
                                outline,
                                defects,
                                ..Default::default()
                            }
                        })
                        .collect();
                    let made = shop::cut(db, program, stock)?;
                    p.released.iter_mut().filter(|r| r.id == id).for_each(|r| r.cut = Some(program));
                    Ok(made)
                })?;
                return Ok(Some(json!({ "remnants": made, "view": self.view() })));
            }
            "sheet.uncut" => {
                let id: u32 = arg(a, "id")?;
                self.commit(|p, db| {
                    let i = p.released.iter().position(|r| r.id == id && r.cut.is_some()).ok_or_else(|| fail(Code::NotFound, &[]))?;
                    let program = program(db, p, &p.released[i])?.ok_or_else(|| fail(Code::ProgramMissing, &[&p.released[i].number]))?;
                    p.released[i].cut = None;
                    shop::uncut(db, program.id)
                })?;
            }
            _ => return Err(anyhow::anyhow!("bilinmeyen komut: {name}")),
        }
        Ok(None)
    }
}
