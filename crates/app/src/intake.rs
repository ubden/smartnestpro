//! Dosya dışından parça girişi (`intake.…`): hazır şekiller ve parça listeleri.
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Result, anyhow, ensure};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_import::{
    shape::Recipe,
    table::{self, Field, Row, Table, Turn, fold},
};

use crate::{
    App, BASE64, arg,
    files::{self, Imported},
    lock,
    messages::{Code, Fail, fail},
    project::{File, Part, Project, Rotation, Rule, key},
    put_parts, refill,
    settings::Settings,
};

pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    match name {
        "intake.shape.preview" => preview(&arg(a, "recipe")?),
        "intake.shape.add" => {
            let recipe: Recipe = arg(a, "recipe")?;
            let (name, quantity) = (arg::<String>(a, "name")?, arg::<u32>(a, "quantity")?);
            ensure!((1..=10_000).contains(&quantity), fail(Code::BadNumber, &[&quantity]));
            app.edit(true, |p| {
                let name = clean(&name).unwrap_or_else(|| title(&recipe));
                name_project(p, &name);
                let i = add_shape(p, &name, &recipe)?;
                p.parts[i].quantity = quantity;
                Ok(())
            })?;
            Ok(app.view())
        }
        "intake.shape.get" => Ok(serde_json::to_value(Recipe::parse(&app.source(arg(a, "id")?)?.1)?)?),
        "intake.shape.set" => {
            let (id, recipe): (u32, Recipe) = (arg(a, "id")?, arg(a, "recipe")?);
            app.edit(true, |p| {
                let mut file = p.file(id)?.clone();
                let bytes = serde_json::to_vec(&recipe)?;
                let i = files::here(&file.name, &bytes)?;
                file.data = key(&bytes);
                p.data.insert(file.data.clone(), Arc::new(bytes));
                (file.settings, file.styles, file.size) = (i.settings, i.styles, i.built.size);
                refill(p, file, i.built.parts, vec![])
            })?;
            Ok(app.view())
        }
        "intake.table.read" => read_table(app, a),
        "intake.table.apply" => apply_table(app, a),
        _ => Err(anyhow!("bilinmeyen komut: {name}")),
    }
}

/// Dosya adında kullanılamayan karakterler atılır; boş kalırsa `None`.
fn clean(name: &str) -> Option<String> {
    let s: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).take(120).collect();
    Some(s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty())
}

fn title(r: &Recipe) -> String {
    let size = files::here("a.sekil", &serde_json::to_vec(r).unwrap_or_default()).map_or([0.0; 2], |i| i.built.size);
    let [w, h] = size.map(|v| (v * 100.0).round() / 100.0);
    format!("{w} x {h}")
}

fn name_project(p: &mut Project, name: &str) {
    if p.name.is_empty() && p.files.is_empty() {
        p.name = name.to_owned();
    }
}

pub fn insert(p: &mut Project, name: String, bytes: Vec<u8>, i: Imported, confirmed: bool, habit: bool) -> Result<u32> {
    let (id, data) = (p.id(), key(&bytes));
    p.data.insert(data.clone(), Arc::new(bytes));
    let file = File {
        id,
        name,
        data,
        settings: i.settings,
        unit: i.unit,
        styles: i.styles,
        fixes: i.built.fixes,
        warnings: i.built.warnings,
        size: i.built.size,
        confirmed,
        only: None,
        habit,
    };
    put_parts(p, &file, i.built.parts, i.built.labels, &[])?;
    p.files.push(file);
    Ok(id)
}

/// Ölçüsü elle yazıldığı için ayrıca onay istenmez. Eklenen parçanın sırasını döndürür.
pub fn add_shape(p: &mut Project, name: &str, recipe: &Recipe) -> Result<usize> {
    let bytes = serde_json::to_vec(recipe)?;
    let i = files::here("a.sekil", &bytes)?;
    insert(p, format!("{name}.sekil"), bytes, i, true, false)?;
    let last = p.parts.len() - 1;
    // Dosya adındaki "x4" gibi ekler ad sayılır, adet değil.
    p.parts[last].name = name.to_owned();
    Ok(last)
}

fn preview(recipe: &Recipe) -> Result<Value> {
    let problems = recipe.problems();
    if !problems.is_empty() {
        return Ok(json!({ "problems": problems }));
    }
    let (cuts, folds) = recipe.draw()?;
    let ring = |c: snp_geom::Contour, closed: bool| snp_geom::Path::new(0, c, closed);
    let (cuts, folds): (Vec<_>, Vec<_>) = (cuts.into_iter().map(|c| ring(c, true)).collect(), folds.into_iter().map(|c| ring(c, false)).collect());
    let b = cuts[0].bounds();
    let tolerance = ((b[2] - b[0]).max(b[3] - b[1]) / 4000.0).clamp(0.002, 1.0);
    let area = |p: &snp_geom::Path| snp_geom::area(&p.flatten(tolerance)).abs();
    let flat = |p: &snp_geom::Path| -> Vec<f32> { p.flatten(tolerance).into_iter().flat_map(|q| [(q[0] - b[0]) as f32, (q[1] - b[1]) as f32]).collect() };
    Ok(json!({
        "problems": [],
        "size": [b[2] - b[0], b[3] - b[1]],
        "area": area(&cuts[0]) - cuts[1..].iter().map(area).sum::<f64>(),
        "rings": cuts.iter().map(flat).collect::<Vec<_>>(),
        "folds": folds.iter().map(flat).collect::<Vec<_>>(),
    }))
}

// ——— Parça listesi ———

/// Kaydedilen eşlemeler: başlık imzası → sütun anlamları; en son kullanılan sonda.
type Maps = Vec<(String, Vec<Option<Field>>)>;
const MAPS: usize = 50;

struct Source {
    name: String,
    table: Table,
    /// Tablonun klasörü: dosya sütunundaki çizimler burada aranır.
    folder: Option<PathBuf>,
}

/// `path`, yoksa `name` + `data` (base64).
fn open(a: &Value) -> Result<Source> {
    let (name, bytes, folder) = match arg::<Option<PathBuf>>(a, "path")? {
        Some(path) => {
            let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            (name, files::load(&path)?, path.parent().map(Path::to_path_buf))
        }
        None => (arg::<String>(a, "name")?, BASE64.decode(arg::<String>(a, "data")?)?, None),
    };
    let sheet = arg::<Option<usize>>(a, "sheet")?;
    // Bozuk çalışma kitabı okuyucuyu çökertse de uygulama sürer.
    let read = std::panic::catch_unwind(|| table::read(&name, &bytes, sheet));
    let table = match read {
        Ok(Ok(t)) => t,
        Ok(Err(e)) if e.to_string() == "table_empty" => return Err(fail(Code::TableEmpty, &[&name])),
        _ => return Err(fail(Code::TableBroken, &[&name])),
    };
    Ok(Source { name, table, folder })
}

fn read_table(app: &App, a: &Value) -> Result<Value> {
    /// Pencerede gösterilen satır sayısı.
    const SHOWN: usize = 60;
    let Source { name, table, .. } = open(a)?;
    let maps: Maps = lock(&app.0.db).get("table_maps");
    let saved = |header: Option<usize>| {
        let own = table.signature(header);
        maps.iter().find(|m| m.0 == own && m.1.len() == table.columns()).map(|m| m.1.clone())
    };
    // `header` verilmemişse önce tanınan bir düzen aranır.
    let (header, known) = match a.get("header") {
        Some(h) => {
            let h: Option<usize> = serde_json::from_value(h.clone())?;
            (h, saved(h))
        }
        None => match (0..table.rows.len().min(30)).find_map(|i| Some((Some(i), saved(Some(i))?))) {
            Some((h, m)) => (h, Some(m)),
            None => (table.header, saved(table.header)),
        },
    };
    let found = known.is_some();
    Ok(json!({
        "name": name,
        "sheets": table.sheets,
        "sheet": table.sheet,
        "header": header,
        "known": found,
        "map": known.unwrap_or_else(|| table.guessed(header)),
        "rows": table.rows.iter().take(SHOWN).collect::<Vec<_>>(),
        "total": table.rows.len(),
        "cut": table.cut,
    }))
}

/// Malzeme ve kalınlık: bir iş tek malzemedir, karışık listede biri seçilir.
fn group(r: &Row) -> String {
    let thickness = r.thickness.map(|t| format!("{t} mm")).unwrap_or_default();
    format!("{} {thickness}", r.material).trim().to_owned()
}

enum Plan {
    /// Projedeki parçalar (`Project::parts` sırası).
    Update(Vec<usize>),
    Load(PathBuf),
    Create(Recipe),
    Missing,
}

/// Projedeki parçaların aranacağı adlar.
struct Index {
    files: HashMap<String, Vec<usize>>,
    names: HashMap<String, Vec<usize>>,
    codes: HashMap<String, Vec<usize>>,
}

fn stem(file: &str) -> String {
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    match base.rsplit_once('.') {
        Some((s, e)) if files::KNOWN.iter().any(|k| e.eq_ignore_ascii_case(k)) => fold(s),
        _ => fold(base),
    }
}

impl Index {
    fn new(p: &Project) -> Self {
        let mut out = Self { files: HashMap::new(), names: HashMap::new(), codes: HashMap::new() };
        for (i, part) in p.parts.iter().enumerate() {
            out.names.entry(fold(&part.name)).or_default().push(i);
            if !part.tag.code.is_empty() {
                out.codes.entry(fold(&part.tag.code)).or_default().push(i);
            }
            if let Ok(f) = p.file(part.file) {
                // `kapak x4.dxf` hem tam adıyla hem `kapak` olarak bulunur.
                for name in BTreeSet::from([stem(&f.name), fold(&files::name_and_count(&f.name).0)]) {
                    out.files.entry(name).or_default().push(i);
                }
            }
        }
        out
    }

    fn find(&self, p: &Project, r: &Row) -> Option<Vec<usize>> {
        let (file, code, name) = (stem(&r.file), fold(&r.code), fold(&r.name));
        let tries = [(&self.files, &file), (&self.codes, &code), (&self.names, &code), (&self.files, &code), (&self.names, &name), (&self.files, &name)];
        let hit = tries.into_iter().filter(|(_, k)| !k.is_empty()).find_map(|(m, k)| m.get(k))?;
        // Aynı adlı birkaç dosyadan ilki; bir dosyanın bütün parçaları birlikte sayılır.
        let first = p.parts[hit[0]].file;
        Some(hit.iter().copied().filter(|&i| p.parts[i].file == first).collect())
    }
}

/// Dosya sütunundaki ad tablonun yanındaki bir çizim mi? Yalnız o klasöre bakılır.
fn beside(folder: Option<&Path>, file: &str) -> Option<PathBuf> {
    let (folder, base) = (folder?, file.rsplit(['/', '\\']).next().filter(|b| !b.is_empty() && !b.contains(':'))?);
    let names = std::iter::once(base.to_owned()).chain(files::KNOWN.iter().map(|k| format!("{base}.{k}")));
    names.map(|n| folder.join(n)).find(|p| files::known(p) && p.is_file())
}

fn plan(p: &Project, index: &Index, folder: Option<&Path>, r: &Row) -> Plan {
    if let Some(parts) = index.find(p, r) {
        return Plan::Update(parts);
    }
    if let Some(path) = beside(folder, &r.file) {
        return Plan::Load(path);
    }
    match (r.width, r.height) {
        (Some(width), Some(height)) => {
            let recipe = Recipe::Rect { width, height, radius: 0.0, hole: 0.0, inset: 0.0 };
            if recipe.problems().is_empty() { Plan::Create(recipe) } else { Plan::Missing }
        }
        _ => Plan::Missing,
    }
}

/// Satırın bilgileri parçaya yazılır. `again`: parça bu listede ikinci kez geçiyor; adet
/// toplanır, farklı sipariş ve müşteriler yan yana yazılır, en erken termin kalır.
fn fill(part: &mut Part, r: &Row, again: bool, mirror: bool, note: Option<&str>) {
    if let Some(n) = r.quantity {
        part.quantity = if again { part.quantity.saturating_add(n) } else { n }.min(10_000);
    }
    let put = |to: &mut String, v: &str| {
        if v.is_empty() || again && to.split(", ").any(|x| x == v) {
            return;
        }
        *to = if again && !to.is_empty() { format!("{to}, {v}") } else { v.to_owned() };
    };
    let tag = &mut part.tag;
    put(&mut tag.code, &r.code);
    put(&mut tag.customer, &r.customer);
    put(&mut tag.order, &r.order);
    put(&mut tag.note, &r.note);
    put(&mut tag.note, note.filter(|n| *n != r.note).unwrap_or(""));
    if !r.due.is_empty() && (!again || tag.due.is_empty() || r.due < tag.due) {
        tag.due.clone_from(&r.due);
    }
    if let Some(t) = r.turn {
        let rotation = match t {
            Turn::Free => Rotation::Free,
            Turn::Quarter => Rotation::Quarter,
            Turn::Grain => Rotation::Grain,
            Turn::Fixed => Rotation::Fixed,
        };
        part.rule = Some(Rule { rotation, mirror: part.rule.as_ref().map_or(mirror, |r| r.mirror) });
    }
}

#[derive(Serialize)]
struct Lost {
    line: usize,
    name: String,
}

fn apply_table(app: &App, a: &Value) -> Result<Value> {
    #[derive(Deserialize)]
    struct Choice {
        header: Option<usize>,
        map: Vec<Option<Field>>,
        /// Yalnız bu malzeme/kalınlık ([`group`]); boşsa hepsi.
        #[serde(default)]
        group: Option<String>,
        /// Yalnız ne olacağını say.
        #[serde(default)]
        dry: bool,
    }
    let choice: Choice = serde_json::from_value(a.clone()).map_err(|_| fail(Code::BadNumber, &[&"map"]))?;
    let Source { name, table, folder } = open(a)?;
    let mut rows = table.read_rows(choice.header, &choice.map);
    let mut groups: Vec<(String, usize)> = Vec::new();
    for g in rows.iter().map(group).filter(|g| !g.is_empty()) {
        match groups.iter_mut().find(|x| x.0 == g) {
            Some(x) => x.1 += 1,
            None => groups.push((g, 1)),
        }
    }
    if let Some(only) = &choice.group {
        rows.retain(|r| group(r) == *only);
    }
    let title = |r: &Row| [&r.name, &r.code, &r.file].into_iter().find(|s| !s.is_empty()).cloned();
    let project = app.state().project.clone();
    let index = Index::new(&project);
    let plans: Vec<Plan> = rows.iter().map(|r| plan(&project, &index, folder.as_deref(), r)).collect();
    let count = |f: fn(&Plan) -> bool| plans.iter().filter(|p| f(p)).count();
    let mut out = json!({
        "rows": rows.len(),
        "update": count(|p| matches!(p, Plan::Update(_))),
        "load": count(|p| matches!(p, Plan::Load(_))),
        "create": count(|p| matches!(p, Plan::Create(_))),
        "pieces": rows.iter().zip(&plans).filter(|(_, p)| !matches!(p, Plan::Missing)).map(|(r, _)| u64::from(r.quantity.unwrap_or(1))).sum::<u64>(),
        "missing": rows.iter().zip(&plans).filter(|(_, p)| matches!(p, Plan::Missing)).map(|(r, _)| Lost { line: r.line, name: title(r).unwrap_or_default() }).collect::<Vec<_>>(),
        "bad": rows.iter().flat_map(|r| r.bad.iter().map(|f| json!({ "line": r.line, "field": f }))).take(100).collect::<Vec<_>>(),
        "groups": groups,
    });
    if choice.dry {
        return Ok(out);
    }
    // Klasördeki çizimler ayrı süreçte, projeye dokunmadan önce okunur.
    let paths: Vec<PathBuf> =
        plans.iter().filter_map(|p| if let Plan::Load(p) = p { Some(p.clone()) } else { None }).collect::<BTreeSet<_>>().into_iter().collect();
    let base = |p: &Path| p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let read = files::parallel(&paths, |p| {
        let bytes = files::load(p)?;
        let mut i = files::import(&app.0.config.exe, &base(p), &bytes, None)?;
        let habit = app.habit(&i.styles, &i.settings);
        let known = habit.is_some();
        if known {
            i = files::import(&app.0.config.exe, &base(p), &bytes, habit)?;
        }
        Ok::<_, anyhow::Error>((bytes, i, known))
    });
    let (mut errors, mut good) = (Vec::new(), Vec::new());
    for (path, r) in paths.into_iter().zip(read) {
        match r {
            Ok((bytes, i, known)) => good.push((path, bytes, i, known)),
            Err(e) => errors.push((base(&path), e)),
        }
    }
    let mixed = choice.group.is_none() && groups.len() > 1;
    let added = app.edit(true, |p| {
        name_project(p, &files::name_and_count(&name).0);
        let mirror = p.nest.rule.mirror;
        let mut added = Vec::new();
        let mut loaded: HashMap<PathBuf, Vec<u32>> = HashMap::new();
        for (path, bytes, i, known) in good {
            let id = insert(p, base(&path), bytes, i, false, known)?;
            added.push(id);
            loaded.insert(path, p.parts.iter().filter(|x| x.file == id).map(|x| x.id).collect());
        }
        let mut made: HashMap<(String, u64, u64), u32> = HashMap::new();
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        // Parça sırası ekleme ve silmeyle değişebilir; kimlikle izlenir.
        let before: Vec<u32> = project.parts.iter().map(|x| x.id).collect();
        for (r, plan) in rows.iter().zip(&plans) {
            let ids: Vec<u32> = match plan {
                Plan::Missing => continue,
                Plan::Update(parts) => parts.iter().map(|&i| before[i]).collect(),
                Plan::Load(path) => {
                    let Some(ids) = loaded.get(path) else { continue };
                    if let ([id], Some(name)) = (&ids[..], clean(&r.name))
                        && let Some(x) = p.parts.iter_mut().find(|x| x.id == *id)
                    {
                        x.name = name;
                    }
                    ids.clone()
                }
                Plan::Create(recipe) => {
                    let name = title(r).as_deref().and_then(clean).unwrap_or_else(|| self::title(recipe));
                    let id = (fold(&name), r.width.unwrap_or(0.0).to_bits(), r.height.unwrap_or(0.0).to_bits());
                    vec![match made.get(&id) {
                        Some(id) => *id,
                        None => {
                            let i = add_shape(p, &name, recipe)?;
                            made.insert(id, p.parts[i].id);
                            p.parts[i].id
                        }
                    }]
                }
            };
            let note = mixed.then(|| group(r)).filter(|g| !g.is_empty());
            for id in ids {
                let again = !seen.insert(id);
                if let Some(x) = p.parts.iter_mut().find(|x| x.id == id) {
                    fill(x, r, again, mirror, note.as_deref());
                }
            }
        }
        if let Some(r) = rows.first().filter(|_| !mixed && !groups.is_empty()) {
            if p.material.is_empty() {
                p.material = r.material.chars().take(200).collect();
            }
            if p.thickness == 0.0 {
                p.thickness = r.thickness.unwrap_or(0.0);
            }
        }
        Ok(added)
    })?;
    {
        let db = lock(&app.0.db);
        let own = table.signature(choice.header);
        let mut maps: Maps = db.get("table_maps");
        maps.retain(|m| m.0 != own);
        maps.push((own, choice.map));
        maps.drain(..maps.len().saturating_sub(MAPS));
        db.set("table_maps", &maps)?;
    }
    out["added"] = json!(added);
    let language = lock(&app.0.db).get::<Settings>("settings").language;
    let text = |e: &anyhow::Error| e.downcast_ref::<Fail>().map_or_else(|| format!("{e:#}"), |f| f.text(&language));
    out["errors"] = errors.iter().map(|(name, e)| json!({ "name": name, "message": text(e) })).collect();
    out["view"] = app.view();
    Ok(out)
}
