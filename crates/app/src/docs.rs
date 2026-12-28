//! Dosya çıktıları ve belge komutları (`doc.…`): teknik resim, föy, kesim listesi, etiket.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Result, anyhow, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use snp_engine::{Job as Search, Layout, Placement, Terms};
use snp_export::{
    Item, Options, SheetOut, Slice,
    drawing::{self, Subject},
    frame::{Brand, FIELDS, Lang, Paper, Title},
    label::{self, Design, Label, Line},
    page::{Image, MAX_PAGE, Page, hex, pdf},
    quote::{self, Entry, Offer},
    report::{self, Job, RemnantInfo, Row},
    table::{Table, number, xlsx},
};
use snp_geom::Point;
use snp_host::disk;

use crate::{
    App, arg, lock,
    messages::{Code, fail},
    plan::density,
    project::{Method, Nest, Part, Plate, Project, Used},
    settings::{Company, Db, Settings},
    shop,
};

/// (dosya adına eklenecek, uzantı, içerik)
pub(crate) type Out<E = &'static str> = (String, E, Vec<u8>);

pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    match name {
        "doc.meta" => {
            let db = lock(&app.0.db);
            let stocks: Vec<_> = label::stocks().into_iter().map(|(size, grid)| json!({ "size": size, "grid": grid })).collect();
            Ok(json!({
                "title": FIELDS.map(|(id, max, needed)| json!({ "id": id, "max": max, "needed": needed })),
                "label_fields": label::FIELDS.map(|(tr, en, de, code)| json!({ "tr": tr, "en": en, "de": de, "code": code })),
                "stocks": stocks,
                "scales": drawing::SCALES,
                "label": db.get::<Option<LabelSettings>>("label").unwrap_or_default(),
                "label_default": LabelSettings::default(),
                "options": db.get::<Option<Options>>("output"),
            }))
        }
        "doc.number" => Ok(json!(next_number(&lock(&app.0.db), &arg::<String>(a, "date")?)?)),
        "doc.quote_number" => Ok(json!(counted(&lock(&app.0.db), "quote_number", "T-{yil}-{000}", &arg::<String>(a, "date")?)?)),
        "doc.drawing" => drawing_view(app, a),
        "doc.drawing.save" => {
            let part: u32 = arg(a, "part")?;
            let sheet: Option<drawing::Sheet> = arg(a, "sheet")?;
            if let Some(s) = &sheet {
                // Kâğıt, tolerans ve kesim kalitesi yeni resimlerin başlangıç değeri olur.
                let defaults = drawing::Sheet {
                    paper: s.paper,
                    landscape: s.landscape,
                    projection: s.projection,
                    tolerance: s.tolerance.clone(),
                    quality: s.quality.clone(),
                    ..Default::default()
                };
                lock(&app.0.db).set("drawing", &Some(defaults))?;
            }
            // Resim ekranındaki art arda değişiklikler projede tek geri alma adımıdır.
            app.edit(a.get("first").and_then(Value::as_bool) != Some(false), |p| {
                ensure!(p.parts.iter().any(|x| x.id == part), fail(Code::NotFound, &[]));
                match &sheet {
                    Some(s) => p.drawings.insert(part, serde_json::to_value(s)?),
                    None => p.drawings.remove(&part),
                };
                Ok(())
            })?;
            Ok(app.view())
        }
        "doc.label.save" => {
            let value: LabelSettings = arg(a, "label")?;
            lock(&app.0.db).set("label", &Some(value))?;
            Ok(Value::Null)
        }
        _ => Err(anyhow!("bilinmeyen komut: {name}")),
    }
}

// ---------------------------------------------------------------- ortak

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Format {
    Dxf,
    Svg,
    Png,
    Report,
    /// Teklif
    Quote,
    FullSize,
    ListPdf,
    ListXlsx,
    ListCsv,
    Drawings,
    DrawingsPng,
    /// Her parçanın 1:1 DXF'i.
    PartDxf,
    Labels,
    LabelsPng,
    Zpl,
    /// Makine kodu; plaka başına bir dosya.
    Nc,
    /// Ortağa üretim paketi (ZIP).
    Package,
}

fn text(a: &Value, name: &str) -> String {
    a.get(name).and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

fn flag(a: &Value, name: &str) -> bool {
    a.get(name).and_then(Value::as_bool) == Some(true)
}

/// Firma, ayarlar ve proje bilgisinden belgelerin ortak başlığı. `a` içindeki `number`,
/// `date`, `paper` ve `portrait` bu çıktıya özeldir.
pub(crate) fn job(app: &App, project: &Project, a: &Value) -> Job {
    let (company, settings): (Company, Settings) = {
        let db = lock(&app.0.db);
        let machine = arg(a, "machine").unwrap_or_default();
        (db.get("company"), crate::machines::seen(&db, machine).unwrap_or_else(|_| db.get("settings")))
    };
    let lang = settings.lang();
    let machine = crate::machines::kind_name(&settings.machine, lang);
    let named = |name: &str, v: &str| if v.is_empty() { String::new() } else { format!("{name} {v}") };
    let join = |v: Vec<String>| v.into_iter().filter(|x| !x.trim().is_empty()).collect::<Vec<_>>().join(" · ");
    let tax = [company.tax_office.as_str(), company.tax_no.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let default_paper = match settings.paper.as_str() {
        "a3" => Paper::A3,
        "ansi_a" => Paper::AnsiA,
        "ansi_b" => Paper::AnsiB,
        _ => Paper::A4,
    };
    Job {
        project: project.name.clone(),
        number: text(a, "number"),
        material: project.material.clone(),
        grade: project.grade.clone(),
        thickness: project.thickness,
        // Projede yazmıyorsa malzeme listesindeki yoğunluk.
        density: if project.density > 0.0 {
            project.density
        } else {
            density(&settings, &project.material).max(density(&settings, &format!("{} {}", project.material, project.grade)))
        },
        machine: machine.into(),
        pace: Some(settings.process.pace(&project.material, project.thickness)),
        date: text(a, "date"),
        drawn_by: company.drawn_by,
        approved_by: company.approved_by,
        brand: Brand {
            legal: join(vec![
                named(lang.of("Vergi", "Tax", "Steuer-Nr."), &tax),
                named("MERSİS", &company.mersis),
                named(lang.of("Ticaret sicil", "Trade registry", "Handelsregister"), &company.registry),
            ]),
            contact: join(vec![company.address, company.phone, company.email]),
            company: company.name,
            // Okunamayan logo belgeyi durdurmaz.
            logo: logo(&company.logo),
            accent: hex(&company.accent),
            extra: (!company.extra_name.is_empty()).then_some((company.extra_name, company.extra_value)),
        },
        paper: arg(a, "paper").unwrap_or(default_paper),
        portrait: flag(a, "portrait"),
        lang,
        sawn: matches!(project.nest.method, Method::Saw | Method::Bar),
        roll: project.nest.method == Method::Roll,
    }
}

fn logo(data: &str) -> Option<Arc<Image>> {
    let bytes = BASE64.decode(data.rsplit(',').next()?).ok().filter(|b| !b.is_empty())?;
    Image::png(&bytes).ok().map(Arc::new)
}

/// `path` verilmişse dosyalara yazar ve yollarını döndürür; verilmemişse içerik döner:
/// önizleme, yazdırma ve tarayıcı için. `open`: sistemin kendi programında açar.
pub(crate) fn finish<E: std::fmt::Display + Serialize>(app: &App, a: &Value, out: Vec<Out<E>>) -> Result<Value> {
    if flag(a, "open") {
        let dir = app.0.config.data.join("baski");
        // Önceki baskı dosyası hâlâ açık olabilir; silinemeyen kalır.
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        for (i, (suffix, ext, bytes)) in out.iter().enumerate() {
            let target = dir.join(format!("SmartNestPro{suffix}-{}-{i}.{ext}", snp_host::pid()));
            std::fs::write(&target, bytes).map_err(|e| anyhow!(e).context(fail(Code::SaveFailed, &[&target.display()])))?;
            show(&target)?;
        }
        return Ok(json!({ "opened": out.len() }));
    }
    let Some(path) = arg::<Option<PathBuf>>(a, "path")? else {
        return Ok(json!({ "files": out.iter().map(|(n, e, b)| json!({ "suffix": n, "ext": e, "data": BASE64.encode(b) })).collect::<Vec<_>>() }));
    };
    let written = out
        .iter()
        .map(|(suffix, _, bytes)| {
            let target = with_suffix(&path, suffix);
            disk::replace(&target, bytes).map_err(|e| anyhow!(e).context(fail(Code::SaveFailed, &[&target.display()])))?;
            Ok(target)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({ "written": written }))
}

/// Önizleme değil, gerçek çıktı: dosyaya, yazıcıya veya (tarayıcıda) indirmeye gidiyor.
pub(crate) fn real(a: &Value) -> bool {
    flag(a, "open") || flag(a, "final") || a.get("path").is_some_and(|p| !p.is_null())
}

/// Dosyayı kullanıcının varsayılan programında açar.
pub(crate) fn show(path: &Path) -> Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(path).spawn()?;
    Ok(())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    if suffix.is_empty() {
        return path.into();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    path.with_file_name(format!("{stem}{suffix}{ext}"))
}

/// Dosya adında kullanılabilir hâli.
pub(crate) fn safe(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).take(60).collect();
    s.trim_matches([' ', '.']).to_owned()
}

/// Sayfaları tek PDF'e veya `separate` ise sayfa grubu başına bir PDF'e yazar.
fn pdfs(groups: Vec<(String, Vec<Page>)>, separate: bool, title: &str, lang: Lang) -> Result<Vec<Out>> {
    if separate && groups.len() > 1 {
        return groups.into_iter().map(|(name, pages)| Ok((name, "pdf", pdf(&pages, title, lang)?))).collect();
    }
    let pages: Vec<Page> = groups.into_iter().flat_map(|g| g.1).collect();
    Ok(vec![(String::new(), "pdf", pdf(&pages, title, lang)?)])
}

/// Bir tabloyu verilen biçimde yazar: `pdf`, `xlsx` veya `csv`. Stok ve sipariş listeleri için.
pub(crate) fn table(app: &App, table: &Table, a: &Value) -> Result<Value> {
    let project = app.state().project.clone();
    let job = Job { project: String::new(), material: String::new(), grade: String::new(), thickness: 0.0, pace: None, ..job(app, &project, a) };
    let out = match text(a, "format").as_str() {
        "xlsx" => ("xlsx", xlsx(std::slice::from_ref(table), &job.brand.company, job.lang)?),
        "csv" => ("csv", table.csv(job.lang)),
        _ => ("pdf", pdf(&report::table_pages(table, &job, None), &table.title, job.lang)?),
    };
    finish(app, a, vec![(String::new(), out.0, out.1)])
}

/// Artık föyleri veya etiketleri (`format`: `pdf`, `png`, `labels`, `zpl`).
pub(crate) fn remnants(app: &App, all: &[RemnantInfo], a: &Value) -> Result<Value> {
    let project = app.state().project.clone();
    let job = job(app, &project, a);
    let format = text(a, "format");
    if format == "labels" || format == "zpl" {
        let settings: LabelSettings = a.get("label").map(|_| arg(a, "label")).transpose()?.unwrap_or_else(remnant_label);
        let labels: Vec<Label> = all
            .iter()
            .map(|r| {
                let rect = vec![[0.0, 0.0], [r.width, 0.0], [r.width, r.height], [0.0, r.height]];
                let values = [
                    ("ad", job.lang.of("Artık plaka", "Remnant", "Reststück").to_owned()),
                    ("no", r.code.clone()),
                    ("kimlik", r.code.clone()),
                    ("plaka", r.code.clone()),
                    ("ana", r.parent.clone()),
                    ("dokum", r.heat.clone()),
                    ("yer", r.location.clone()),
                    ("malzeme", [r.material.as_str(), r.grade.as_str()].join(" ").trim().to_owned()),
                    ("kalinlik", thick(r.thickness, job.lang)),
                    ("en", number(r.width, 1, job.lang)),
                    ("boy", number(r.height, 1, job.lang)),
                    ("agirlik", r.weight.map_or_else(String::new, |w| format!("{} kg", number(w, 2, job.lang)))),
                    ("firma", job.brand.company.clone()),
                    ("tarih", snp_export::table::date(&r.date, job.lang)),
                    ("n", "1".to_owned()),
                    ("toplam", "1".to_owned()),
                ];
                Label { values: values.into(), shape: None, outline: if r.outline.len() > 2 { r.outline.clone() } else { rect }, bands: [false; 4] }
            })
            .collect();
        return finish(app, a, print_labels(&labels, &settings, if format == "zpl" { Format::Zpl } else { Format::Labels }, a, job.lang)?);
    }
    let pages: Vec<(String, Page)> = all.iter().map(|r| (format!("-{}", safe(&r.code)), report::remnant(r, &job))).collect();
    let out = if format == "png" {
        pages.iter().map(|(n, p)| Ok((n.clone(), "png", p.png(8.0)?))).collect::<Result<_>>()?
    } else {
        pdfs(pages.into_iter().map(|(n, p)| (n, vec![p])).collect(), flag(a, "separate"), "Artık", job.lang)?
    };
    finish(app, a, out)
}

fn thick(v: f64, lang: Lang) -> String {
    if v > 0.0 { format!("{} mm", number(v, 2, lang)) } else { String::new() }
}

// ---------------------------------------------------------------- numara

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    year: String,
    last: u64,
}

/// Firmanın kalıbına göre sıradaki belge veya program numarası; sayaç yıl değişince baştan başlar.
pub(crate) fn next_number(db: &Db, date: &str) -> Result<String> {
    counted(db, "number", &db.get::<Company>("company").number_pattern, date)
}

fn counted(db: &Db, key: &str, pattern: &str, date: &str) -> Result<String> {
    let mut c: Counter = db.get(key);
    let year = date.get(..4).unwrap_or_default().to_owned();
    if c.year != year {
        c = Counter { year, last: 0 };
    }
    c.last += 1;
    db.set(key, &c)?;
    Ok(numbered(pattern, date, c.last))
}

/// `{yil}`, `{ay}` ve sıra için `{0000}`; kalıpta sıra yoksa sona eklenir.
fn numbered(pattern: &str, date: &str, n: u64) -> String {
    let pattern = if pattern.trim().is_empty() { "{yil}-{000}" } else { pattern.trim() };
    let (mut out, mut rest, mut used) = (String::new(), pattern, false);
    while let Some((i, j)) = rest.find('{').and_then(|i| rest[i..].find('}').map(|j| (i, i + j))) {
        out += &rest[..i];
        let name = &rest[i + 1..j];
        match name {
            "yil" | "year" => out += date.get(..4).unwrap_or_default(),
            "ay" | "month" => out += date.get(5..7).unwrap_or_default(),
            _ if !name.is_empty() && name.bytes().all(|b| b == b'0') => {
                out += &format!("{n:0>w$}", w = name.len());
                used = true;
            }
            _ => out += &rest[i..=j],
        }
        rest = &rest[j + 1..];
    }
    out += rest;
    if used { out } else { format!("{out}-{n:03}") }
}

// ---------------------------------------------------------------- plakalar

/// Bütün plakalar (önce yayımlanmışlar) ve kesim listesinin satırları.
pub(crate) struct Work<'a> {
    pub sheets: Vec<SheetOut<'a>>,
    pub rows: Vec<Row<'a>>,
    /// Satırların parça kimlikleri.
    ids: Vec<u32>,
    /// Tam listedeki satır numarasından bu listedekine: seçili parçaların etiketi için.
    kept: Vec<Option<usize>>,
}

/// `only`: yalnız bu parçalar; boşsa hepsi. Plakalar seçimden etkilenmez.
fn work<'a>(p: &'a Project, s: &Settings, only: &[u32]) -> Result<Work<'a>> {
    let missing = || fail(Code::NotFound, &[]);
    let used = || p.released.iter().flat_map(|r| &r.parts).chain(p.result.iter().flat_map(|r| &r.parts));
    // Satırlar projedeki sırayla; sonradan silinmiş ama plakada duran parçalar sonda.
    let mut ids: Vec<u32> = p.parts.iter().filter(|x| x.quantity > 0 || used().any(|u| u.id == x.id)).map(|x| x.id).collect();
    for u in used() {
        if !ids.contains(&u.id) {
            ids.push(u.id);
        }
    }
    let index: BTreeMap<String, usize> = ids.iter().enumerate().map(|(i, id)| (id.to_string(), i)).collect();
    let mut placed = vec![0usize; ids.len()];
    let mut sheets = Vec::new();
    // Sıra ekrandaki gibi: yayımlanmış plakanın adı program numarasıdır, kalanlar 1'den sayılır.
    // Bant simgesi kesim planında yalnız parçanın şekli değişmediyse yönüyle birlikte çizilebilir;
    // döndürülmüş veya aynalanmış kalıpta kenarların sırası değişir.
    let banded = |id: u32| {
        let f = p.parts.iter().find(|x| x.id == id).map(|x| &x.finish).filter(|f| f.turn == 0.0 && !f.flip && f.fold.is_none());
        f.map_or([false; 4], |f| std::array::from_fn(|i| f.bands[i].is_some()))
    };
    let mut add = |nest: &Nest,
                   plate: &'a Plate,
                   order: usize,
                   number: &str,
                   parts: &'a [Used],
                   places: &mut dyn Iterator<Item = &'a Placement>,
                   cuts: Vec<Slice>,
                   keep: Option<Vec<Vec<Point>>>|
     -> Result<()> {
        let items = places
            .map(|x| {
                let u = parts.iter().find(|u| u.id.to_string() == x.part_id).ok_or_else(missing)?;
                let row = *index.get(&x.part_id).ok_or_else(missing)?;
                placed[row] += 1;
                Ok(Item { name: &u.name, shape: p.shape(&u.shape)?, styles: &u.styles, ops: &u.ops, at: x.transform, row, bands: banded(u.id) })
            })
            .collect::<Result<_>>()?;
        sheets.push(SheetOut {
            name: order.to_string(),
            number: number.into(),
            code: plate.code.clone(),
            heat: plate.heat.clone(),
            remnant: plate.remnant,
            times: 1,
            cuts,
            zones: plate.zones.iter().map(|z| (z.grade, z.shape.clone())).collect(),
            weave: plate.weave.map(|w| [w.step, w.offset]),
            tail: Project::tail(nest, plate),
            ..crate::cam::sheet(plate, items, keep)
        });
        Ok(())
    };
    // Artık aramak pahalıdır; yalnız yol onu ayıracaksa.
    let apart = crate::cam::rules(s).is_some_and(|r| r.offcut);
    let keep = |nest: &Nest, job: &Search, terms: &Terms, layout: &Layout, id: &str| {
        let rests = if apart && crate::cam::shapes(nest.method) { p.rests(nest, job, terms, layout, id, s.process.remnant, 1)? } else { vec![] };
        Ok::<_, anyhow::Error>(crate::cam::keep(nest, &rests))
    };
    for (i, r) in p.released.iter().enumerate() {
        let (job, terms, layout) = p.work_released(r)?;
        let nest: &Nest = r.nest.as_ref().unwrap_or(&p.nest);
        let keep = keep(nest, &job, &terms, &layout, &layout.sheets[0].id)?;
        let cuts = p.slices(nest, &job, &terms, &layout)?.into_iter().next().unwrap_or_default();
        add(nest, &r.plate, i + 1, &r.number, &r.parts, &mut r.placements.iter(), cuts, keep)?;
    }
    if let Some(r) = &p.result {
        let (job, terms) = p.work_of(r, false)?;
        let nest = r.nest.as_ref().unwrap_or(&p.nest);
        let cuts = p.slices(nest, &job, &terms, &r.layout)?;
        for (i, (s, cuts)) in r.layout.sheets.iter().zip(cuts).enumerate() {
            let plate = r.plates.iter().find(|x| x.id.to_string() == s.stock_id).ok_or_else(missing)?;
            let keep = keep(nest, &job, &terms, &r.layout, &s.id)?;
            add(nest, plate, i + 1, "", &r.parts, &mut r.layout.placements.iter().filter(|x| x.sheet_id == s.id), cuts, keep)?;
        }
    }
    let mut out = Work { sheets, rows: vec![], ids: vec![], kept: vec![None; ids.len()] };
    for (i, id) in ids.iter().enumerate().filter(|(_, id)| only.is_empty() || only.contains(id)) {
        let part = p.parts.iter().find(|x| x.id == *id);
        let (name, tag, shape, ops) = match (part, used().find(|u| u.id == *id)) {
            (Some(x), _) => (&x.name, &x.tag, x.cut(), &p.file(x.file)?.settings.ops),
            (None, Some(u)) => (&u.name, &u.tag, &u.shape, &u.ops),
            (None, None) => continue,
        };
        out.kept[i] = Some(out.ids.len());
        out.ids.push(*id);
        out.rows.push(Row {
            shape: p.shape(shape)?,
            ops,
            name,
            code: &tag.code,
            revision: &tag.revision,
            customer: &tag.customer,
            order: &tag.order,
            due: &tag.due,
            next_op: &tag.next_op,
            // "Sığdığı kadar" parçada ve silinmiş parçada istenen, yerleşendir.
            wanted: part.filter(|x| !x.most).map_or(placed[i], |x| x.quantity as usize),
            placed: placed[i],
            net: part.filter(|x| x.raw.is_some()).map(|x| Ok::<_, anyhow::Error>(p.shape(&x.shape)?.size)).transpose()?,
            bands: part.map_or([""; 4], |x| std::array::from_fn(|i| x.finish.bands[i].as_ref().map_or("", |b| if b.name.is_empty() { "✓" } else { &b.name }))),
            faces: part.map_or([""; 2], |x| [&x.finish.faces[0], &x.finish.faces[1]]),
        });
    }
    Ok(out)
}

/// Bütün plakalar, ekrandaki kimlikleriyle: yerleşimdeki plakanın adı, yayımlanmışsa `r<no>`.
pub(crate) fn sheets<'a>(p: &'a Project, s: &Settings) -> Result<Vec<(String, SheetOut<'a>)>> {
    let ids = p.released.iter().map(|r| format!("r{}", r.id)).chain(p.result.iter().flat_map(|r| r.layout.sheets.iter().map(|s| s.id.clone())));
    Ok(ids.zip(work(p, s, &[])?.sheets).collect())
}

/// Yayımlanan tek plakanın yerleşim raporu (PDF); ERP'ye gider.
pub(crate) fn sheet_report(app: &App, p: &Project, s: &Settings, a: &Value) -> Result<Vec<u8>> {
    let ids: Vec<u32> = p.released.iter().flat_map(|r| r.parts.iter().map(|u| u.id)).collect();
    let (mut w, job) = (work(p, s, &ids)?, job(app, p, a));
    // Listede yalnız bu plakanın parçaları var; resimdeki numara listedeki sırayı göstermeli.
    for i in w.sheets.iter_mut().flat_map(|s| &mut s.items) {
        i.row = w.kept[i.row].unwrap_or(0);
    }
    let bars = p.released.iter().any(|r| r.nest.as_ref().unwrap_or(&p.nest).method == Method::Bar);
    let pages = if bars { report::bars(&w.sheets, &w.rows, &job) } else { report::nest(&w.sheets, &w.rows, &job) };
    pdf(&pages, &format!("{} {}", p.name, job.number), job.lang)
}

/// Aynı programla kesilen, henüz yayımlanmamış plakaları tek satırda toplar: `1–3, 5`, 4 adet.
fn merged(sheets: Vec<SheetOut>) -> Vec<SheetOut> {
    let mut out: Vec<(SheetOut, Vec<usize>)> = vec![];
    for (i, s) in sheets.into_iter().enumerate() {
        let program = report::program(&s);
        let same = |o: &&mut (SheetOut, Vec<usize>)| {
            s.number.is_empty()
                && o.0.number.is_empty()
                && (&o.0.code, &o.0.heat, o.0.remnant) == (&s.code, &s.heat, s.remnant)
                && report::program(&o.0) == program
        };
        match out.iter_mut().find(same) {
            Some(o) => o.1.push(s.name.parse().unwrap_or(i + 1)),
            None => {
                let first = s.name.parse().unwrap_or(i + 1);
                out.push((s, vec![first]));
            }
        }
    }
    out.into_iter()
        .map(|(mut s, all)| {
            if all.len() > 1 {
                let runs = all.chunk_by(|a, b| a + 1 == *b).map(|r| match r {
                    [a] => a.to_string(),
                    [a, .., b] => format!("{a}–{b}"),
                    [] => String::new(),
                });
                (s.name, s.times) = (runs.collect::<Vec<_>>().join(", "), all.len());
            }
            s
        })
        .collect()
}

/// Pakete girecek plakalar ve parçalar: `sheets` ile seçilenler, aynı programla kesilenler bir arada.
pub(crate) fn chosen<'a>(p: &'a Project, s: &Settings, a: &Value) -> Result<Work<'a>> {
    ready(p, a)?;
    let mut w = work(p, s, &[])?;
    pick(&mut w.sheets, &arg::<Option<Vec<usize>>>(a, "sheets")?.unwrap_or_default())?;
    w.sheets = merged(w.sheets);
    Ok(w)
}

/// Yalnız seçilen plakalar kalır; seçim boşsa hepsi.
fn pick(sheets: &mut Vec<SheetOut>, keep: &[usize]) -> Result<()> {
    ensure!(keep.iter().all(|i| *i < sheets.len()), fail(Code::NotFound, &[]));
    if !keep.is_empty() {
        let mut i = 0;
        sheets.retain(|_| {
            i += 1;
            keep.contains(&(i - 1))
        });
    }
    Ok(())
}

/// Yerleşim güncel ve denetimden geçiyor mu?
fn ready(p: &Project, a: &Value) -> Result<()> {
    ensure!(p.result.is_some() || !p.released.is_empty(), fail(Code::NoResult, &[]));
    if let Some(r) = &p.result {
        ensure!(!p.stale() || flag(a, "stale_ok"), fail(Code::Stale, &[]));
        p.verify(r)?;
    }
    Ok(())
}

/// Teklifin belgedeki hâli. Müşteri projeden, yoksa bütün parçaların ortak müşterisinden gelir.
fn offer(app: &App, p: &Project, job: &Job, a: &Value) -> Result<Offer> {
    let db = lock(&app.0.db);
    let settings: Settings = db.get("settings");
    let (_, q, sum) = crate::costing(p, &settings)?.ok_or_else(|| fail(Code::NoResult, &[]))?;
    let known = match p.customer {
        Some(id) => shop::customer(db.sql(), id)?,
        None => {
            let mut names: Vec<&str> = p.parts.iter().map(|x| x.tag.customer.trim()).filter(|n| !n.is_empty()).collect();
            names.sort_unstable();
            names.dedup();
            match names[..] {
                [one] => Some(
                    shop::customers(db.sql())?
                        .into_iter()
                        .find(|c| c.name.trim() == one)
                        .unwrap_or_else(|| shop::Customer { name: one.into(), ..Default::default() }),
                ),
                _ => None,
            }
        }
    }
    .unwrap_or_default();
    let day = if q.date.is_empty() { text(a, "date") } else { q.date.clone() };
    let day = if day.is_empty() { shop::today(db.sql())? } else { day };
    let until: Option<String> = db.sql().query_row("SELECT date(?1, ?2)", (&day, format!("+{} days", q.valid)), |r| r.get(0))?;
    let (l, sign) = (|tr: &str, en: &str, de: &str| job.lang.of(tr, en, de).to_owned(), crate::cost::symbol(&sum.currency));
    // Türkçede ve Almancada simge sonda, İngilizcede başta.
    let money = |m: crate::cost::Money| if job.lang == Lang::En { format!("{sign}{}", m.text(job.lang)) } else { format!("{} {sign}", m.text(job.lang)) };
    let percent = |v: f64| job.lang.percent(&number(v, 2, job.lang));
    let mut totals = vec![(l("Ara toplam", "Subtotal", "Zwischensumme"), money(sum.subtotal))];
    if sum.discount.0 != 0 {
        totals.push((format!("{} ({})", l("İskonto", "Discount", "Rabatt"), percent(q.discount)), format!("−{}", money(sum.discount))));
        totals.push((l("Net tutar", "Net amount", "Nettobetrag"), money(sum.net)));
    }
    totals.push((format!("{} ({})", l("KDV", "VAT", "MwSt."), percent(q.vat)), money(sum.vat)));
    totals.push((l("Genel toplam", "Grand total", "Gesamtbetrag"), money(sum.total)));
    Ok(Offer {
        number: if q.number.is_empty() { text(a, "number") } else { q.number },
        date: day,
        until: until.unwrap_or_default(),
        contact: if q.contact.is_empty() { known.contact.clone() } else { q.contact },
        address: vec![known.address, known.phone, known.email],
        customer: known.name,
        rows: sum
            .rows
            .iter()
            .map(|r| Entry { code: r.code.clone(), name: r.name.clone(), count: number(r.count, 3, job.lang), price: money(r.price), amount: money(r.amount) })
            .collect(),
        totals,
        delivery: q.delivery,
        payment: q.payment,
        conditions: q.conditions,
    })
}

// ---------------------------------------------------------------- çıktı

pub fn export(app: &App, a: &Value) -> Result<Value> {
    if arg::<Format>(a, "format")? == Format::Package {
        let (suffix, bytes) = crate::package::file(app, a)?;
        // Kaydedilen dosyanın adını kullanıcı verdi; tarayıcıda revizyon ada eklenir.
        let suffix = if a.get("path").is_some_and(|p| !p.is_null()) { String::new() } else { suffix };
        return finish(app, a, vec![(suffix, "zip", bytes)]);
    }
    let project = app.state().project.clone();
    export_of(app, &project, a)
}

pub(crate) fn export_of(app: &App, project: &Project, a: &Value) -> Result<Value> {
    let format: Format = arg(a, "format")?;
    let options: Options = a.get("options").map(|_| arg(a, "options")).transpose()?.unwrap_or_default();
    let only: Vec<u32> = a.get("parts").map(|_| arg(a, "parts")).transpose()?.unwrap_or_default();
    let separate = flag(a, "separate");
    let job = job(app, project, a);
    use Format as F;

    if real(a) && a.get("options").is_some() {
        lock(&app.0.db).set("output", &Some(&options))?;
    }

    if matches!(format, F::Drawings | F::DrawingsPng | F::PartDxf) {
        return finish(app, a, part_files(app, project, &job, format, &only, separate, &options, a)?);
    }
    let on_plate = matches!(format, F::Dxf | F::Svg | F::Png | F::Report | F::FullSize | F::Quote | F::Nc);
    if on_plate || project.result.is_some() {
        ready(project, a)?;
    }
    if format == F::Quote {
        let offer = offer(app, project, &job, a)?;
        let title = [job.lang.of("Teklif", "Quotation", "Angebot"), &offer.number].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        return finish(app, a, pdfs(vec![(String::new(), quote::quote(&offer, &job))], false, &title, job.lang)?);
    }
    let labels = matches!(format, F::Labels | F::LabelsPng | F::Zpl);
    let settings = crate::machines::seen(&lock(&app.0.db), arg(a, "machine")?)?;
    let mut w = work(project, &settings, if labels { &only } else { &[] })?;
    let keep: Vec<usize> = a.get("sheets").map(|_| arg(a, "sheets")).transpose()?.unwrap_or_default();
    // Etikette n/toplam bütün işe göredir; plaka seçimi orada yalnız basılanı daraltır.
    if labels {
        ensure!(keep.iter().all(|i| *i < w.sheets.len()), fail(Code::NotFound, &[]));
    } else {
        pick(&mut w.sheets, &keep)?;
    }
    let bars = project.nest.method == Method::Bar;
    if !labels && (flag(a, "merge") || (bars && format == F::Report)) {
        w.sheets = merged(w.sheets);
    }
    if format == F::Report
        && let Some(q) = crate::cam::Planner::new(&settings, project)
    {
        w.sheets.iter_mut().filter(|s| s.keep.is_some()).for_each(|s| s.work = Some(q.work(s)));
    }
    // Plaka başına ayrı dosyanın adı: yayımlanmışsa program numarası, değilse sırası.
    let suffix = |s: &SheetOut| match (w.sheets.len(), s.number.as_str()) {
        (1, _) => String::new(),
        (_, "") if s.times > 1 => format!("-{} ({}x)", s.name.replace('–', "-").replace(", ", "+"), s.times),
        (_, "") => format!("-{}", s.name),
        (_, n) => format!("-{}", safe(n)),
    };
    if format == F::Nc {
        let (out, info) = crate::cam::code(app, &settings, project, &job, &w.sheets, &suffix, a)?;
        let mut done = finish(app, a, out)?;
        done["cam"] = info;
        return Ok(done);
    }
    let title = [project.name.as_str(), job.number.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let out = match format {
        F::Dxf if separate => w.sheets.iter().map(|s| Ok((suffix(s), "dxf", snp_export::dxf(std::slice::from_ref(s), &options)?))).collect::<Result<_>>()?,
        F::Dxf => vec![(String::new(), "dxf", snp_export::dxf(&w.sheets, &options)?)],
        F::Svg => w.sheets.iter().map(|s| (suffix(s), "svg", snp_export::svg(s, &options).into_bytes())).collect(),
        F::Png => w.sheets.iter().map(|s| Ok((suffix(s), "png", png(&report::image(s))?))).collect::<Result<_>>()?,
        F::Report => {
            let mut list = report::cut_list(&w.rows, &job);
            let mut groups: Vec<_> = if bars {
                vec![(String::new(), report::bars(&w.sheets, &w.rows, &job))]
            } else {
                let pages = report::nest(&w.sheets, &w.rows, &job);
                w.sheets.iter().map(&suffix).zip(pages.into_iter().map(|p| vec![p])).collect()
            };
            if project.nest.method == Method::Saw {
                list.extend(report::table_pages(&report::slice_table(&w.sheets, &job), &job, None));
            }
            // Tek dosyada kesim listesi föylerin ardındadır; ayrı dosyalarda her plaka yalnızdır.
            if !separate && a.get("list").and_then(Value::as_bool) != Some(false) {
                groups.push((String::new(), list));
            }
            pdfs(groups, separate, &title, job.lang)?
        }
        F::FullSize => {
            for s in &w.sheets {
                ensure!(s.width.max(s.height) <= MAX_PAGE, fail(Code::TooLargePage, &[]));
            }
            pdfs(w.sheets.iter().map(|s| (suffix(s), vec![report::full_size(s)])).collect(), separate, &title, job.lang)?
        }
        F::ListPdf => pdfs(vec![(String::new(), report::cut_list(&w.rows, &job))], false, &title, job.lang)?,
        F::ListXlsx => {
            let mut tables = vec![report::cut_table(&w.rows, &job)];
            if job.sawn && w.sheets.iter().any(|s| !s.cuts.is_empty()) {
                tables.push(report::slice_table(&w.sheets, &job));
            }
            vec![(String::new(), "xlsx", xlsx(&tables, &job.brand.company, job.lang)?)]
        }
        F::ListCsv => vec![(String::new(), "csv", report::cut_table(&w.rows, &job).csv(job.lang))],
        F::Labels | F::LabelsPng | F::Zpl => {
            let settings: LabelSettings = match a.get("label") {
                Some(_) => {
                    let value: LabelSettings = arg(a, "label")?;
                    if real(a) {
                        lock(&app.0.db).set("label", &Some(&value))?;
                    }
                    value
                }
                None => lock(&app.0.db).get::<Option<LabelSettings>>("label").unwrap_or_default(),
            };
            print_labels(&part_labels(project, &w, &job, settings.each, &keep), &settings, format, a, job.lang)?
        }
        F::Quote | F::Nc | F::Drawings | F::DrawingsPng | F::PartDxf | F::Package => unreachable!("yukarıda döndü"),
    };
    finish(app, a, out)
}

/// Ekran ve belge için PNG: milimetrede 8 nokta (203 dpi), büyük sayfada bellek için daha az.
fn png(p: &Page) -> Result<Vec<u8>> {
    p.png((40e6 / (p.width * p.height)).sqrt().min(8.0))
}

// ---------------------------------------------------------------- teknik resim

/// Yeni resmin başlangıç ayarları: son kullanılan kâğıt, tolerans ve kesim kalitesi.
fn sheet_of(p: &Project, part: u32, defaults: &drawing::Sheet) -> drawing::Sheet {
    p.drawings.get(&part).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_else(|| defaults.clone())
}

fn defaults(app: &App, job: &Job) -> drawing::Sheet {
    lock(&app.0.db).get::<Option<drawing::Sheet>>("drawing").unwrap_or_else(|| drawing::Sheet { paper: job.paper, ..Default::default() })
}

/// Boş antet alanlarını parçadan ve firmadan tamamlar.
fn title_of(part: &Part, own: &Title, job: &Job) -> Title {
    let first = |own: &str, other: &str| if own.trim().is_empty() { other } else { own }.trim().to_owned();
    let tag = &part.tag;
    // Parça numarası yoksa resim, parçanın adıyla anılır; uzun ad sözcük sonunda kesilir.
    let short: String = part.name.chars().take(16).collect();
    let name = match short.rfind(' ') {
        Some(i) if short.len() < part.name.len() && !part.name[short.len()..].starts_with(' ') && i >= 6 => &short[..i],
        _ => &short,
    };
    Title {
        owner: first(&own.owner, &job.brand.company),
        number: first(&own.number, if tag.code.trim().is_empty() { name } else { &tag.code }),
        date: first(&own.date, &job.date),
        sheet: first(&own.sheet, "1"),
        title: first(&own.title, &part.name),
        approved_by: first(&own.approved_by, &job.approved_by),
        drawn_by: first(&own.drawn_by, &job.drawn_by),
        kind: first(&own.kind, job.lang.of("Parça resmi", "Part drawing", "Einzelteilzeichnung")),
        revision: first(&own.revision, &tag.revision),
        language: first(&own.language, job.lang.code()),
        ..own.clone()
    }
}

fn subject<'a>(p: &'a Project, part: &'a Part, density: f64) -> Result<Subject<'a>> {
    Ok(Subject {
        shape: p.shape(&part.shape)?,
        ops: &p.file(part.file)?.settings.ops,
        name: &part.name,
        code: &part.tag.code,
        quantity: part.quantity as usize,
        material: &p.material,
        grade: &p.grade,
        thickness: p.thickness,
        density,
    })
}

/// `doc.drawing {part, sheet?, date}`: önizleme. `sheet` verilirse kaydedilmeden o çizilir.
fn drawing_view(app: &App, a: &Value) -> Result<Value> {
    let id: u32 = arg(a, "part")?;
    let project = app.state().project.clone();
    let job = job(app, &project, a);
    let part = project.parts.iter().find(|p| p.id == id).ok_or_else(|| fail(Code::NotFound, &[]))?;
    let saved = project.drawings.contains_key(&id);
    let sheet = arg::<Option<drawing::Sheet>>(a, "sheet")?.unwrap_or_else(|| sheet_of(&project, id, &defaults(app, &job)));
    let title = title_of(part, &sheet.title, &job);
    let d = drawing::draw(&subject(&project, part, job.density)?, &sheet, &title, &job.brand, job.lang);
    let labels: Vec<_> = d.dims.iter().map(|x| x.label(job.lang)).collect();
    let auto = title_of(part, &Title::default(), &job);
    Ok(json!({
        "pages": d.pages.iter().map(|p| json!({ "svg": p.svg(), "width": p.width, "height": p.height })).collect::<Vec<_>>(),
        "dims": d.dims,
        "labels": labels,
        "view": d.view,
        "snaps": d.snaps,
        "ratio": drawing::ratio(d.scale),
        "missing": title.missing(),
        "withdrawn": d.withdrawn,
        "auto": auto,
        "sheet": sheet,
        "saved": saved,
    }))
}

/// Parça resimleri (PDF, PNG) ve parçaların 1:1 DXF dosyaları.
#[allow(clippy::too_many_arguments)]
fn part_files(app: &App, project: &Project, job: &Job, format: Format, only: &[u32], separate: bool, options: &Options, a: &Value) -> Result<Vec<Out>> {
    let parts: Vec<&Part> = project.parts.iter().filter(|p| only.is_empty() || only.contains(&p.id)).collect();
    ensure!(!parts.is_empty(), fail(Code::NoParts, &[]));
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();
    let mut suffix = |p: &Part| {
        if parts.len() == 1 {
            return String::new();
        }
        let name = safe(if p.tag.code.is_empty() { &p.name } else { &p.tag.code });
        let n = taken.entry(name.to_lowercase()).or_default();
        *n += 1;
        if *n > 1 { format!("-{name}-{n}") } else { format!("-{name}") }
    };
    if format == Format::PartDxf {
        let sheets = parts
            .iter()
            .map(|p| {
                let (shape, f) = (project.shape(&p.shape)?, project.file(p.file)?);
                let at = snp_geom::RigidTransform { translation: [0.0; 2], rotation_radians: 0.0, mirrored: false };
                let item = Item { name: &p.name, shape, styles: &f.styles, ops: &f.settings.ops, at, row: 0, bands: [false; 4] };
                Ok(SheetOut { name: p.name.clone(), width: shape.size[0], height: shape.size[1], items: vec![item], ..Default::default() })
            })
            .collect::<Result<Vec<_>>>()?;
        let options = Options { sheet_outline: false, ..options.clone() };
        if !separate {
            return Ok(vec![(String::new(), "dxf", snp_export::dxf(&sheets, &options)?)]);
        }
        return parts.iter().zip(&sheets).map(|(p, s)| Ok((suffix(p), "dxf", snp_export::dxf(std::slice::from_ref(s), &options)?))).collect();
    }
    let defaults = defaults(app, job);
    // Önizleme eksik antetle de görünür; dosyaya veya yazıcıya eksik resim gitmez.
    let real = real(a);
    let mut groups = Vec::new();
    for p in &parts {
        let sheet = sheet_of(project, p.id, &defaults);
        let title = title_of(p, &sheet.title, job);
        ensure!(!real || title.missing().is_empty(), fail(Code::TitleFields, &[&p.name, &title.missing().len()]));
        groups.push((suffix(p), drawing::draw(&subject(project, p, job.density)?, &sheet, &title, &job.brand, job.lang).pages));
    }
    if format == Format::DrawingsPng {
        let mut out = Vec::new();
        for (name, pages) in &groups {
            for (i, page) in pages.iter().enumerate() {
                out.push((if pages.len() > 1 { format!("{name}-{}", i + 1) } else { name.clone() }, "png", png(page)?));
            }
        }
        return Ok(out);
    }
    pdfs(groups, separate, &project.name, job.lang)
}

// ---------------------------------------------------------------- etiket

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Each {
    /// Kesilen her parçaya bir etiket.
    #[default]
    Copy,
    /// Her parça türüne bir etiket (kasa, paket).
    Part,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LabelSettings {
    pub design: Design,
    pub each: Each,
    /// Tabakadaki ilk boş etiketin sırası (1'den).
    pub start: usize,
    /// Her etiketten kaç tane.
    pub copies: usize,
    /// ZPL çözünürlüğü: 203 veya 300 dpi.
    pub dpi: u32,
}

impl Default for LabelSettings {
    fn default() -> Self {
        let line = |text: &str, size: f64, bold: bool| Line { text: text.into(), size, bold };
        let lines = vec![
            line("{no} {rev}", 5.5, true),
            line("{ad}", 4.0, false),
            line("{malzeme} · {kalinlik}", 3.2, false),
            line("{en} × {boy} mm", 3.2, false),
            line("{musteri}", 3.2, false),
            line("{siparis}", 3.2, false),
            line("{sonraki}", 3.2, false),
            line("{plaka} · {n}/{toplam}", 3.2, false),
        ];
        Self { design: Design { lines, ..Default::default() }, each: Each::Copy, start: 1, copies: 1, dpi: 203 }
    }
}

/// Artık plaka etiketi.
pub(crate) fn remnant_label() -> LabelSettings {
    let line = |text: &str, size: f64, bold: bool| Line { text: text.into(), size, bold };
    let lines = vec![
        line("{no}", 7.0, true),
        line("{malzeme}", 4.5, true),
        line("{kalinlik}", 4.5, true),
        line("{en} × {boy} mm", 4.0, false),
        line("{agirlik}", 3.4, false),
        line("{dokum}", 3.4, false),
        line("{yer} · {tarih}", 3.4, false),
    ];
    LabelSettings { design: Design { lines, code_text: "{no}".into(), ..Default::default() }, ..Default::default() }
}

/// Parça etiketleri: plakalara göre sırayla, plaka yoksa istenen adetten. `keep`: yalnız bu
/// plakalar; boşsa hepsi. Sayaç her durumda parçanın işteki toplamına göredir.
fn part_labels<'a>(p: &Project, w: &Work<'a>, job: &Job, each: Each, keep: &[usize]) -> Vec<Label<'a>> {
    let lang = job.lang;
    let base: String = p.uid.chars().filter(char::is_ascii_alphanumeric).take(6).collect::<String>().to_uppercase();
    let base = if base.is_empty() { "SNP".to_owned() } else { base };
    let label = |i: usize, n: usize, total: usize, sheet: Option<&SheetOut>| {
        let (r, id) = (&w.rows[i], w.ids[i]);
        let plate = sheet.map_or_else(String::new, |s| if s.number.is_empty() { s.name.clone() } else { s.number.clone() });
        let kilos = drawing::mass(r.shape.area, p.thickness, job.density);
        let values = [
            ("ad", r.name.to_owned()),
            ("no", r.code.to_owned()),
            ("rev", r.revision.to_owned()),
            ("n", n.to_string()),
            ("toplam", total.to_string()),
            ("musteri", r.customer.to_owned()),
            ("siparis", r.order.to_owned()),
            ("termin", snp_export::table::date(r.due, lang)),
            ("malzeme", job.material()),
            ("kalinlik", thick(p.thickness, lang)),
            ("plaka", plate),
            // Etikette bitmiş ölçü; kesim ölçüsü ayrı alandır.
            ("en", number(r.net.unwrap_or(r.shape.size)[0], 1, lang)),
            ("boy", number(r.net.unwrap_or(r.shape.size)[1], 1, lang)),
            ("kesim", format!("{} × {}", number(r.shape.size[0], 1, lang), number(r.shape.size[1], 1, lang))),
            ("bant", r.band_text(lang)),
            ("yuz", r.faces.iter().filter(|f| !f.is_empty()).copied().collect::<Vec<_>>().join(" / ")),
            ("agirlik", kilos.map_or_else(String::new, |k| format!("{} kg", number(k, 3, lang)))),
            ("sonraki", r.next_op.to_owned()),
            ("firma", job.brand.company.clone()),
            ("tarih", snp_export::table::date(&job.date, lang)),
            ("dokum", sheet.map_or_else(String::new, |s| s.heat.clone())),
            ("kimlik", format!("{base}-{id}-{n}")),
        ];
        Label { values: values.into(), shape: Some((r.shape, r.ops)), outline: vec![], bands: r.banded() }
    };
    let all = |r: &Row| if w.sheets.is_empty() { r.wanted } else { r.placed };
    if each == Each::Part && keep.is_empty() {
        return (0..w.rows.len()).filter(|i| all(&w.rows[*i]) > 0).map(|i| label(i, all(&w.rows[i]), all(&w.rows[i]), None)).collect();
    }
    if w.sheets.is_empty() {
        return (0..w.rows.len()).flat_map(|i| (1..=w.rows[i].wanted).map(move |n| (i, n))).map(|(i, n)| label(i, n, w.rows[i].wanted, None)).collect();
    }
    let mut seen = vec![0usize; w.rows.len()];
    let mut out = Vec::new();
    for (k, s) in w.sheets.iter().enumerate() {
        let mut items: Vec<usize> = s.items.iter().filter_map(|x| w.kept[x.row]).collect();
        items.sort_unstable();
        let mut last = None;
        for i in items {
            seen[i] += 1;
            if keep.is_empty() || keep.contains(&k) && (each == Each::Copy || last != Some(i)) {
                out.push(label(i, seen[i], w.rows[i].placed, Some(s)));
            }
            last = Some(i);
        }
    }
    out
}

fn print_labels(labels: &[Label], s: &LabelSettings, format: Format, a: &Value, lang: Lang) -> Result<Vec<Out>> {
    let d = &s.design;
    for (text, code) in d.lines.iter().map(|l| (&l.text, false)).chain((d.code != snp_export::code::CodeKind::None).then_some((&d.code_text, true))) {
        if let Some(bad) = label::unknown(text, code) {
            return Err(fail(Code::LabelField, &[&bad]));
        }
    }
    let ok = |v: f64, max: f64| v.is_finite() && (10.0..=max).contains(&v);
    ensure!(ok(d.size[0], 420.0) && ok(d.size[1], 594.0), fail(Code::BadNumber, &[&d.size[0].min(d.size[1])]));
    if let Some(g) = d.grid {
        ensure!(ok(g.paper[0], 1300.0) && ok(g.paper[1], 1300.0) && g.columns.saturating_mul(g.rows) <= 1000, fail(Code::BadNumber, &[&g.paper[0]]));
    }
    let count = labels.len() * s.copies.clamp(1, 100);
    ensure!((1..=5000).contains(&count), fail(Code::LabelCount, &[&count]));
    let mut all: Vec<Label> = labels.iter().flat_map(|l| std::iter::repeat_n(l.clone(), s.copies.clamp(1, 100))).collect();
    // Önizleme ilk sayfalarla yetinir; basılan ve kaydedilen eksiksizdir.
    if let Some(most) = a.get("preview").and_then(Value::as_u64) {
        all.truncate(most as usize);
    }
    let bad = |e: anyhow::Error| fail(Code::LabelCode, &[&e]);
    Ok(match format {
        Format::Zpl => vec![(String::new(), "zpl", label::zpl(&all, d, if s.dpi >= 300 { 12 } else { 8 }).map_err(bad)?.into_bytes())],
        Format::LabelsPng => {
            let pages = label::pages(&all, d, s.start).map_err(bad)?;
            let one = pages.len() == 1;
            pages.iter().enumerate().map(|(i, p)| Ok((if one { String::new() } else { format!("-{}", i + 1) }, "png", p.png(12.0)?))).collect::<Result<_>>()?
        }
        _ => {
            let mut pages = label::pages(&all, d, s.start).map_err(bad)?;
            if a.get("preview").is_some() {
                pages.iter_mut().for_each(|p| label::guides(p, d));
            }
            pdfs(vec![(String::new(), pages)], false, "Etiket", lang)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::numbered;

    #[test]
    fn numara_kalibi() {
        assert_eq!(numbered("", "2026-12-26", 7), "2026-007");
        assert_eq!(numbered("TR-{yil}{ay}-{0000}", "2026-12-26", 42), "TR-202612-0042");
        assert_eq!(numbered("SAC", "2026-12-26", 1), "SAC-001");
        assert_eq!(numbered("{x}-{00}", "2026-12-26", 123), "{x}-123");
    }
}
