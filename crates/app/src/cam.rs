//! Takım yolu, post ve makineye ait kesim ayarları (`cam.…`).
//!
//! Süre, maliyet, föy, benzetim ve makine kodu aynı takım yolundan çıkar; hepsi
//! [`Planner`] ile hesaplanır.
use std::{
    collections::{BTreeMap, HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Result, anyhow, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use snp_cam::{
    Issue, Origin, Problem, Process, Program, Rules, Tech,
    path::Track,
    post::{self, BUILTIN, Job as Code_, Meta, Post, Units, Written},
    read::{self, Fault, Reason, Wanted},
    suggested, table,
};
use snp_engine::remnant::Rest;
use snp_export::{
    Item, SheetOut,
    frame::Lang,
    report::Job,
    time::{Pace, Work},
};
use snp_geom::Point;

use crate::{
    App, arg, docs, lock,
    messages::{Code, fail},
    project::{Method, Nest, Plate, Project},
    settings::Settings,
};

/// Kullanıcının bir post'u makinesinde denediğinin kaydı. Yalnız o makine türü ve post'un o
/// günkü hâli için geçerlidir ([`mark`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Verified {
    pub mark: String,
    pub post: String,
    pub model: String,
    pub date: String,
    pub person: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cam {
    /// Boşsa makine türünün başlangıç kuralları.
    pub rules: Option<Rules>,
    /// Boşsa makine türüne uygun ilk post.
    pub post: String,
    pub props: BTreeMap<String, Map<String, Value>>,
    /// Kesim tablosunda kerf'i olmayan malzemede (frezede takım çapı); boşsa öneri.
    pub kerf: Option<f64>,
    /// Lazerde markalama gücü (%).
    pub mark_power: f64,
    /// İlk kullanım uyarısı onaylanmış makine ve post'lar ([`mark`]).
    pub approved: Vec<String>,
    pub verified: Vec<Verified>,
}

impl Default for Cam {
    fn default() -> Self {
        Self { rules: None, post: String::new(), props: BTreeMap::new(), kerf: None, mark_power: 15.0, approved: vec![], verified: vec![] }
    }
}

impl Cam {
    pub fn check(&self) -> Result<()> {
        let within = |v: f64, max: f64| if v.is_finite() && (0.0..=max).contains(&v) { Ok(()) } else { Err(fail(Code::BadNumber, &[&v])) };
        within(self.mark_power, 100.0)?;
        within(self.kerf.unwrap_or(0.0), 60.0)?;
        let Some(r) = &self.rules else { return Ok(()) };
        for v in [r.lead_in, r.lead_out, r.overlap, r.joints.width, r.small.over] {
            within(v, 200.0)?;
        }
        within(r.angle, 90.0)?;
        within(r.small.speed, 1.0)?;
        ensure!(r.small.speed >= 0.1 && r.joints.count <= 50, fail(Code::BadNumber, &[&r.small.speed.min(r.joints.count as f64)]));
        for v in [r.small.diameter, r.joints.below, r.spread, r.skeleton.x, r.skeleton.y, r.area[0], r.area[1], r.depth.plunge] {
            within(v, 100_000.0)?;
        }
        for v in [r.depth.step, r.depth.through, r.depth.mark] {
            within(v, 500.0)?;
        }
        within(r.depth.safe, 500.0)?;
        ensure!(r.depth.safe >= 0.5 && r.depth.plunge > 0.0, fail(Code::BadNumber, &[&r.depth.safe]));
        Ok(())
    }
}

pub fn rules(s: &Settings) -> Option<Rules> {
    Process::of(&s.machine).map(|p| s.cam.rules.clone().unwrap_or_else(|| Rules::of(p)))
}

/// Bir malzeme ve kalınlıkta kullanılacak değerler: önce kesim tablosu, sonra genel ayar,
/// en son kaynaklı öneri.
pub fn tech(s: &Settings, material: &str, thickness: f64) -> Option<Tech> {
    let process = Process::of(&s.machine)?;
    let advice = suggested(process, thickness);
    let row = s.process.row(material, thickness).cloned().unwrap_or_default();
    let pace = s.process.pace(material, thickness);
    let pick = |a: f64, b: f64| if a > 0.0 { a } else { b };
    Some(Tech {
        process,
        material: material.into(),
        thickness,
        kerf: pick(row.kerf, s.cam.kerf.unwrap_or(advice.kerf)),
        lead: pick(row.lead, advice.lead),
        speed: pace.cut,
        mark: pace.mark,
        pierce: pace.pierce,
        number: row.number,
        pierce_height: row.pierce_height,
        cut_height: row.cut_height,
        power: pick(row.power, 100.0),
        mark_power: s.cam.mark_power,
        volts: row.volts,
        amps: row.amps,
    })
}

/// Ayarlardaki makinenin takım yolu hesabı.
pub struct Planner {
    pub rules: Rules,
    pub tech: Tech,
    pub pace: Pace,
}

/// Aynı plaka aynı kurallarla yeniden hesaplanmaz.
static KNOWN: Mutex<Option<HashMap<u64, Arc<Program>>>> = Mutex::new(None);

/// Testere, makas ve çubuk işinde parçanın şekli kesilmez, takım yolu yoktur.
pub(crate) fn shapes(m: Method) -> bool {
    matches!(m, Method::Shape | Method::Roll)
}

/// Yolun plakadan ayıracağı artıkların sınırları; yolu olmayan yöntemde yok.
pub(crate) fn keep(nest: &Nest, rests: &[Rest]) -> Option<Vec<Vec<Point>>> {
    let ring = |r: &Rest| {
        let ([x, y], w, h) = (r.at, r.width, r.height);
        r.outline.first().map_or_else(|| vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]], |o| o.outer.clone())
    };
    shapes(nest.method).then(|| rests.iter().map(ring).collect())
}

/// Yolun gerektirdiği kadarıyla bir plaka.
pub(crate) fn sheet<'a>(plate: &Plate, items: Vec<Item<'a>>, keep: Option<Vec<Vec<Point>>>) -> SheetOut<'a> {
    SheetOut { width: plate.width, height: plate.height, outline: plate.outline.clone(), defects: plate.defects.clone(), items, keep, ..Default::default() }
}

impl Planner {
    /// Testerede, makasta ve makinesi seçilmemiş işte yok.
    pub fn new(s: &Settings, p: &Project) -> Option<Self> {
        Some(Self { rules: rules(s)?, tech: tech(s, &p.material, p.thickness)?, pace: s.process.pace(&p.material, p.thickness) })
    }

    pub fn program(&self, sheet: &SheetOut) -> Arc<Program> {
        let key = self.key(sheet);
        if let Some(p) = lock(&KNOWN).as_ref().and_then(|k| k.get(&key).cloned()) {
            return p;
        }
        let p = Arc::new(snp_cam::plan(sheet, &self.rules, &self.tech));
        let mut known = lock(&KNOWN);
        let known = known.get_or_insert_with(HashMap::new);
        if known.len() > 200 {
            known.clear();
        }
        known.insert(key, p.clone());
        p
    }

    pub fn work(&self, sheet: &SheetOut) -> Work {
        self.program(sheet).work(&self.pace)
    }

    fn key(&self, s: &SheetOut) -> u64 {
        let mut h = DefaultHasher::new();
        let mut feed = |v: &dyn erased::Json| v.text().hash(&mut h);
        // Artık yalnız ayrılacaksa yolu değiştirir.
        let keep = s.keep.as_ref().filter(|_| self.rules.offcut);
        feed(&(&self.rules, &self.tech, s.width, s.height, &s.outline, &s.defects, keep));
        let mut shapes: HashMap<*const snp_geom::parts::Shape, String> = HashMap::new();
        for i in &s.items {
            let shape = shapes.entry(std::ptr::from_ref(i.shape)).or_insert_with(|| {
                let mut h = DefaultHasher::new();
                serde_json::to_string(i.shape).unwrap_or_default().hash(&mut h);
                h.finish().to_string()
            });
            feed(&(&*shape, i.ops, i.at));
        }
        h.finish()
    }
}

/// Farklı türde değerleri tek kapanışla özetlemek için.
mod erased {
    pub trait Json {
        fn text(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn text(&self) -> String {
            serde_json::to_string(self).unwrap_or_default()
        }
    }
}

// ---------------------------------------------------------------- post'lar

const FOLDER: &str = "postlar";

fn folder(app: &App) -> PathBuf {
    app.0.config.data.join(FOLDER)
}

/// Paketle gelenler ve kullanıcının klasöründekiler: (anahtar, kaynak).
fn sources(app: &App) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = BUILTIN.iter().map(|(id, s)| ((*id).into(), (*s).into())).collect();
    let mut own: Vec<PathBuf> =
        std::fs::read_dir(folder(app)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "js")).collect();
    own.sort();
    out.extend(own.into_iter().take(100).filter_map(|p| {
        let small = std::fs::metadata(&p).is_ok_and(|m| m.len() < 1 << 20);
        let text = small.then(|| std::fs::read_to_string(&p).ok()).flatten()?;
        Some((format!("dosya:{}", p.file_stem()?.to_string_lossy()), text))
    }));
    out
}

/// Kullanıcının klasöründeki post ayrı süreçte çalışır: takılan betik süreciyle birlikte kapanır.
#[derive(Serialize, Deserialize)]
struct Ask {
    source: String,
    /// Yoksa yalnız tanımı sorulur.
    input: Option<String>,
}

type Reply<T> = std::result::Result<T, String>;

/// Alt sürecin işi: post'u okur, istenirse çalıştırır.
pub(crate) fn work(input: impl std::io::BufRead + Send) -> Vec<u8> {
    let answer = || -> Result<Value> {
        let a: Ask = serde_json::from_reader(input)?;
        let p = Post::load(&a.source)?;
        Ok(match a.input {
            Some(text) => serde_json::to_value(p.run(text)?)?,
            None => serde_json::to_value(&p.meta)?,
        })
    };
    let answer = || answer().map_err(|e| format!("{e:#}"));
    // Betiğin yığını ana iş parçacığınınkinden büyüktür; tarayıcıda yığın baştan büyük kurulur.
    let reply: Reply<Value> = if snp_host::WEB {
        answer()
    } else {
        std::thread::scope(|s| {
            let run = std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(s, answer);
            run.map_err(|e| e.to_string())?.join().unwrap_or_else(|_| Err("panik".into()))
        })
    };
    serde_json::to_vec(&reply).unwrap_or_default()
}

fn outside<T: serde::de::DeserializeOwned>(app: &App, source: &str, input: Option<String>, limit: Duration) -> Reply<T> {
    let ask = serde_json::to_vec(&Ask { source: source.into(), input }).map_err(|e| e.to_string())?;
    let out = snp_host::run::ask(&app.0.config.exe, "post", &ask, &[], limit).map_err(|e| e.to_string())?;
    let out = out.ok_or_else(|| format!("{} s", limit.as_secs()))?;
    serde_json::from_slice::<Reply<T>>(&out).map_err(|e| e.to_string())?
}

fn own(key: &str) -> bool {
    key.starts_with("dosya:")
}

/// Kaynağın özeti; sürümden sürüme değişmez (FNV-1a).
fn digest(source: &str) -> u64 {
    source.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Post'un tanımı. Kullanıcınınki dosya değişene kadar bir kez okunur.
fn describe(app: &App, key: &str, source: &str) -> Reply<Meta> {
    static KNOWN: Mutex<BTreeMap<u64, Reply<Meta>>> = Mutex::new(BTreeMap::new());
    if !own(key) {
        return Post::load(source).map(|p| p.meta).map_err(|e| format!("{e:#}"));
    }
    let id = digest(source);
    if let Some(m) = lock(&KNOWN).get(&id) {
        return m.clone();
    }
    let made = outside(app, source, None, Duration::from_secs(8));
    lock(&KNOWN).insert(id, made.clone());
    made
}

fn write(app: &App, key: &str, source: &str, input: String) -> Reply<Written> {
    if own(key) {
        return outside(app, source, Some(input), Duration::from_secs(30));
    }
    Post::load(source).and_then(|p| p.run(input)).map_err(|e| format!("{e:#}"))
}

/// Seçili post, bu makineyi desteklemiyorsa destekleyen ilki.
fn chosen(s: &Settings, all: &[(String, Meta)], process: Process) -> String {
    let fits = |k: &&(String, Meta)| k.1.processes.contains(&process);
    all.iter().filter(fits).find(|k| k.0 == s.cam.post).or_else(|| all.iter().find(fits)).map_or_else(String::new, |k| k.0.clone())
}

/// Onayın ve deneme kaydının geçerli olduğu yer: makine türü, post ve post'un içeriği.
fn mark(s: &Settings, key: &str, source: &str) -> String {
    format!("{}:{key}:{:016x}", s.machine, digest(source))
}

fn meta(app: &App) -> Result<Value> {
    let s: Settings = lock(&app.0.db).get("settings");
    let Some(process) = Process::of(&s.machine) else { return Ok(Value::Null) };
    let (material, thickness) = {
        let state = app.state();
        (state.project.material.clone(), state.project.thickness)
    };
    let mut broken = vec![];
    let (mut posts, mut marks): (Vec<(String, Meta)>, Vec<String>) = (vec![], vec![]);
    let mut props = Map::new();
    for (key, source) in sources(app) {
        match describe(app, &key, &source) {
            Ok(m) => {
                props.insert(key.clone(), Value::Object(m.props(s.cam.props.get(&key).unwrap_or(&Map::new()))));
                marks.push(mark(&s, &key, &source));
                posts.push((key, m));
            }
            Err(e) => broken.push(json!({ "key": key, "error": e })),
        }
    }
    let list: Vec<Value> = posts
        .iter()
        .zip(&marks)
        .map(|((key, m), mark)| {
            let own = own(key);
            let tried = s.cam.verified.iter().find(|v| v.mark == *mark);
            // Paketteki post'un çıktısı her testte geri okunup yolla karşılaştırılır; kullanıcının değiştirdiği topluluk post'udur.
            let status = if tried.is_some() {
                "verified"
            } else if own {
                "community"
            } else {
                "simulated"
            };
            json!({ "key": key, "meta": m, "own": own, "status": status, "verified": tried, "mark": mark, "approved": s.cam.approved.contains(mark) })
        })
        .collect();
    let row = s.process.row(&material, thickness);
    let from = |own: bool, general: bool| {
        if own {
            "table"
        } else if general {
            "setting"
        } else {
            "suggested"
        }
    };
    Ok(json!({
        "process": process,
        "rules": rules(&s),
        "defaults": Rules::of(process),
        "tech": tech(&s, &material, thickness),
        "advice": suggested(process, thickness),
        "from": {
            "kerf": from(row.is_some_and(|r| r.kerf > 0.0), s.cam.kerf.is_some()),
            "lead": from(row.is_some_and(|r| r.lead > 0.0), rules(&s).is_some_and(|r| r.lead_in > 0.0)),
            "speed": from(row.is_some_and(|r| r.speed > 0.0), true),
            "pierce": from(row.is_some_and(|r| r.pierce > 0.0), true),
        },
        "post": chosen(&s, &posts, process),
        "posts": list,
        "props": props,
        "broken": broken,
        "folder": folder(app),
    }))
}

// ---------------------------------------------------------------- komutlar

pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    match name {
        "cam.meta" => meta(app),
        "cam.path" => path(app, &arg::<String>(a, "sheet")?),
        // Başka programın kesim tablosu; hangi malzemeye ait olduğunu kullanıcı seçer.
        "cam.import" => {
            let data = match arg::<Option<PathBuf>>(a, "path")? {
                Some(p) => {
                    ensure!(std::fs::metadata(&p).is_ok_and(|m| m.len() < 20 << 20), fail(Code::FileMissing, &[&p.display()]));
                    std::fs::read(&p).map_err(|_| fail(Code::FileMissing, &[&p.display()]))?
                }
                None => BASE64.decode(arg::<String>(a, "data")?).map_err(|_| fail(Code::CutTable, &[&"data"]))?,
            };
            let t = table::import(&data).map_err(|e| fail(Code::CutTable, &[&format!("{e:#}")]))?;
            Ok(serde_json::to_value(t)?)
        }
        // Paketteki post'un düzenlenebilir kopyası.
        "cam.post.copy" => {
            let key: String = arg(a, "post")?;
            let (_, source) = sources(app).into_iter().find(|s| s.0 == key).ok_or_else(|| fail(Code::PostMissing, &[&key]))?;
            let dir = folder(app);
            std::fs::create_dir_all(&dir)?;
            let stem = key.trim_start_matches("dosya:");
            let target = (1..1000).map(|i| dir.join(format!("{stem}-{i}.js"))).find(|p| !p.exists()).ok_or_else(|| anyhow!("klasör dolu"))?;
            std::fs::write(&target, source).map_err(|e| anyhow!(e).context(fail(Code::SaveFailed, &[&target.display()])))?;
            Ok(json!({ "key": format!("dosya:{}", target.file_stem().unwrap_or_default().to_string_lossy()), "path": target }))
        }
        "cam.post.folder" => {
            let dir = folder(app);
            std::fs::create_dir_all(&dir)?;
            docs::show(&dir)?;
            Ok(Value::Null)
        }
        _ => Err(anyhow!("bilinmeyen komut: {name}")),
    }
}

/// Bir plakanın takım yolu ve her kesimin süresi. `sheet`: yerleşimdeki plakanın adı, yayımlanmışsa `r<no>`.
fn path(app: &App, sheet: &str) -> Result<Value> {
    let s: Settings = lock(&app.0.db).get("settings");
    let p = app.state().project.clone();
    let all = docs::sheets(&p, &s)?;
    let Some((_, out)) = all.iter().find(|x| x.0 == sheet) else { return Err(fail(Code::NotFound, &[])) };
    let Some(planner) = Planner::new(&s, &p).filter(|_| out.keep.is_some()) else { return Ok(Value::Null) };
    let program = planner.program(out);
    let work = program.work(&planner.pace);
    // Ekran için düz çizgilere bölünür: x, y, x, y…
    let flat = |from: Point, moves: &[snp_cam::path::Move]| -> Vec<f64> {
        if moves.is_empty() {
            return vec![];
        }
        Track::new(from, moves.to_vec()).points(0.02).iter().flatten().map(|v| (v * 1e3).round() / 1e3).collect()
    };
    let steps: Vec<Value> = program
        .steps
        .iter()
        .zip(program.times(&planner.pace))
        .map(|(s, time)| {
            let after = |moves: &[snp_cam::path::Move], from: Point| moves.last().map_or(from, snp_cam::path::Move::to);
            let (a, b) = (after(&s.lead, s.start), after(&s.path, after(&s.lead, s.start)));
            json!({
                "kind": s.kind, "part": s.part, "start": s.start, "via": s.via, "time": time, "speed": s.speed, "rate": s.rate, "passes": s.passes,
                "lead": flat(s.start, &s.lead), "path": flat(a, &s.path), "out": flat(b, &s.out), "over": flat(after(&s.out, b), &s.over),
            })
        })
        .collect();
    Ok(json!({
        "sheet": sheet,
        "steps": steps,
        "problems": program.problems,
        "stopped": program.stopped(),
        "shared": program.shared,
        "joints": program.joints,
        "controller": planner.rules.controller,
        "origin": planner.rules.origin,
        "factor": planner.pace.factor,
        "seconds": planner.pace.seconds(&work),
        "work": { "cut": work.cut, "mark": work.mark, "idle": work.idle, "pierces": work.pierces },
        "names": out.items.iter().map(|i| i.name).collect::<Vec<_>>(),
        "tech": planner.tech,
    }))
}

// ---------------------------------------------------------------- makine kodu

fn reason(r: Reason, lang: Lang) -> &'static str {
    let (tr, en, de) = match r {
        Reason::Word => ("denetleyicinin bilmediği kod", "code unknown to the controller", "der Steuerung unbekannter Code"),
        Reason::TooLong => ("satır çok uzun", "line too long", "Zeile zu lang"),
        Reason::NotAscii => ("ASCII olmayan harf", "non-ASCII character", "Nicht-ASCII-Zeichen"),
        Reason::Units => ("birim", "units", "Einheiten"),
        Reason::Radius => ("yay merkezi", "arc centre", "Bogenmittelpunkt"),
        Reason::Path => ("yol farklı", "path differs", "Weg weicht ab"),
        Reason::Count => ("eksik veya fazla kesim", "missing or extra cut", "fehlender oder überzähliger Schnitt"),
        Reason::Tool => ("takım yanlış durumda", "tool in the wrong state", "Werkzeug im falschen Zustand"),
        Reason::Speed => ("hız", "feed rate", "Vorschub"),
        Reason::Power => ("güç", "power", "Leistung"),
        Reason::Pierce => ("delme süresi", "pierce time", "Einstechzeit"),
        Reason::Kerf => ("kerf telafisi", "kerf compensation", "Schnittfugenkorrektur"),
        Reason::Depth => ("derinlik", "depth", "Tiefe"),
        Reason::End => ("program sonu", "program end", "Programmende"),
        Reason::Material => ("malzeme numarası", "material number", "Materialnummer"),
    };
    lang.of(tr, en, de)
}

/// Denetleyicideki program numarası (O0042): yayımlanmış plakada kendi numarası, yoksa sırası.
fn order(sheet: &SheetOut, i: usize) -> u32 {
    let digits: String = sheet.number.chars().filter(char::is_ascii_digit).collect();
    let n = digits.parse::<u64>().unwrap_or(0) % 10_000;
    if n == 0 { i as u32 + 1 } else { n as u32 }
}

/// Dosyayı durduran sorunun iletisi.
fn stop(p: &Problem, sheet: &SheetOut, tech: &Tech) -> anyhow::Error {
    let part = p.parts.first().and_then(|i| sheet.items.get(*i)).map_or("", |i| i.name);
    let (name, kerf) = (&sheet.name, (tech.kerf * 1000.0).round() / 1000.0);
    match p.issue {
        Issue::Machine => fail(Code::CamMachine, &[name]),
        Issue::NoSpeed => fail(Code::CamSpeed, &[]),
        Issue::NoTool => fail(Code::CamTool, &[]),
        Issue::Missed => fail(Code::CamMissed, &[name, &part]),
        Issue::Order => fail(Code::CamOrder, &[name, &part]),
        Issue::Plate => fail(Code::CamPlate, &[name, &part]),
        _ => fail(Code::CamGouge, &[name, &part, &kerf]),
    }
}

/// Koda giren her ayar: post ve seçenekleri, kurallar, hız ve kerf. Aynıysa kod da aynıdır.
pub(crate) fn recipe(app: &App, s: &Settings, material: &str, thickness: f64) -> Option<String> {
    let (rules, tech) = (rules(s)?, tech(s, material, thickness)?);
    let sources = sources(app);
    let all: Vec<(String, Meta)> = sources.iter().filter_map(|(k, text)| Some((k.clone(), describe(app, k, text).ok()?))).collect();
    let key = chosen(s, &all, tech.process);
    let source = digest(&sources.iter().find(|x| x.0 == key)?.1);
    let props = s.cam.props.get(&key);
    let text = serde_json::to_string(&(&rules, &tech, &key, source, props, &s.unit, &s.language)).ok()?;
    Some(format!("{:016x}", digest(&text)))
}

/// Plakaların makine kodu: denetlenmiş yol → post → geri okuma. Biri tutmazsa dosya yok.
#[allow(clippy::type_complexity)]
pub(crate) fn code(
    app: &App,
    s: &Settings,
    p: &Project,
    job: &Job,
    sheets: &[SheetOut],
    suffix: &dyn Fn(&SheetOut) -> String,
    a: &Value,
) -> Result<(Vec<docs::Out<String>>, Value)> {
    let planner = Planner::new(s, p).filter(|_| sheets.iter().all(|s| s.keep.is_some())).ok_or_else(|| fail(Code::CamNone, &[]))?;
    let sources = sources(app);
    let all: Vec<(String, Meta)> = sources.iter().filter_map(|(k, text)| Some((k.clone(), describe(app, k, text).ok()?))).collect();
    let key = arg::<Option<String>>(a, "post")?.filter(|k| !k.is_empty()).unwrap_or_else(|| chosen(s, &all, planner.tech.process));
    let (_, source) = sources.iter().find(|s| s.0 == key).ok_or_else(|| fail(Code::PostMissing, &[&key]))?;
    let meta = describe(app, &key, source).map_err(|e| fail(Code::PostFailed, &[&key, &e]))?;
    ensure!(meta.processes.contains(&planner.tech.process), fail(Code::PostUnfit, &[&meta.name]));
    let mark = mark(s, &key, source);
    // Önizleme serbesttir; dosya için uyarı bu makine ve post'ta bir kez onaylanır.
    let first = docs::real(a) && !s.cam.approved.contains(&mark);
    ensure!(!first || a.get("accept").and_then(Value::as_bool) == Some(true), fail(Code::CamFirst, &[&meta.name]));
    let units = match s.unit.as_str() {
        "inch" if meta.units.contains(&Units::Inch) => Units::Inch,
        _ if meta.units.contains(&Units::Mm) => Units::Mm,
        _ => meta.units[0],
    };
    let controller = planner.rules.controller && meta.kerf.iter().any(|k| k == "controller");
    let props = match a.get("props") {
        Some(Value::Object(m)) => m.clone(),
        _ => s.cam.props.get(&key).cloned().unwrap_or_default(),
    };
    let tried = s.cam.verified.iter().find(|v| v.mark == mark);
    let l = |tr: &str, en: &str, de: &str| job.lang.of(tr, en, de).to_owned();
    let corner = match planner.rules.origin {
        Origin::BottomLeft => l("sol alt", "lower left", "unten links"),
        Origin::BottomRight => l("sağ alt", "lower right", "unten rechts"),
        Origin::TopLeft => l("sol üst", "upper left", "oben links"),
        Origin::TopRight => l("sağ üst", "upper right", "oben rechts"),
    };
    let n = |v: f64| snp_export::table::number(v, 3, Lang::En);
    let (mut out, mut warnings) = (vec![], vec![]);
    for (i, sheet) in sheets.iter().enumerate() {
        let program = planner.program(sheet);
        if let Some(bad) = program.problems.iter().find(|p| p.stops) {
            return Err(stop(bad, sheet, &planner.tech));
        }
        let written = if controller { program.nominal(&planner.rules) } else { (*program).clone() }.shifted(planner.rules.origin);
        let t = &planner.tech;
        let title = [job.project.as_str(), sheet.number.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" - ");
        let solid = matches!(t.process, Process::Router | Process::Knife);
        let width = match t.process {
            Process::Router => format!("{} {} mm - ", l("takım çapı", "tool diameter", "Werkzeugdurchmesser"), n(t.kerf)),
            Process::Knife => String::new(),
            _ => format!("kerf {} mm - ", n(t.kerf)),
        };
        let mut notes = vec![
            format!("SmartNestPro {} - {title} - {} {} ({}/{})", env!("CARGO_PKG_VERSION"), l("plaka", "sheet", "Platte"), sheet.name, i + 1, sheets.len()),
            format!("{} {} mm - {width}{}", job.material(), n(t.thickness), job.date),
            format!(
                "{} {} x {} mm, {}: {corner}",
                l("Plaka", "Sheet", "Platte"),
                n(sheet.width),
                n(sheet.height),
                l("sıfır noktası", "zero point", "Nullpunkt")
            ),
            match tried {
                Some(v) => format!(
                    "{}: {}, {}, {}",
                    l("Post makinede denendi", "Post tried on a machine", "Postprozessor an einer Maschine erprobt"),
                    v.model,
                    v.date,
                    v.person
                ),
                // Mil dururken derine inen takım kırılır: frezede ve bıçakta deneme havada yapılır.
                None if solid => l(
                    "DİKKAT: Bu kod makinede denenmedi. Sıfır noktasını, takımı ve derinliği denetle. İlk denemeyi Z sıfırını malzemenin üstüne alarak havada yap.",
                    "CAUTION: This code has not been tried on a machine. Check zero point, tool and depth. Make the first run in the air, with Z zero raised above the material.",
                    "ACHTUNG: Dieser Code wurde an keiner Maschine erprobt. Nullpunkt, Werkzeug und Tiefe prüfen. Beim ersten Lauf Z-Null über das Material legen und in der Luft abfahren.",
                ),
                None => l(
                    "DİKKAT: Bu kod makinede denenmedi. Sıfır noktasını, kerf ve gazı denetle. İlk denemeyi ışın, torç veya su kapalıyken yap.",
                    "CAUTION: This code has not been tried on a machine. Check zero point, kerf and gas. Make the first run with the beam, torch or water off.",
                    "ACHTUNG: Dieser Code wurde an keiner Maschine erprobt. Nullpunkt, Schnittfuge und Gas prüfen. Den ersten Lauf mit ausgeschaltetem Strahl, Brenner oder Wasser fahren.",
                ),
            },
        ];
        if sheet.times > 1 {
            notes.insert(
                1,
                format!("{} {}", l("Bu programı çalıştırma sayısı:", "Run this program this many times:", "So oft dieses Programm ausführen:"), sheet.times),
            );
        }
        let work = Code_ { program: &written, tech: t, depth: &planner.rules.depth, units, controller, number: order(sheet, i), notes, props: props.clone() };
        let made = write(app, &key, source, post::input(&meta, &work)?).map_err(|e| fail(Code::PostFailed, &[&meta.name, &e]))?;
        let wanted = Wanted { program: &written, tech: t, safe: planner.rules.depth.safe, plunge: planner.rules.depth.plunge, units };
        read::read(&made.code, &made.dialect)
            .and_then(|list| read::compare(&list, &made.dialect, &wanted))
            .map_err(|Fault { line, reason: r, text }| fail(Code::CamFault, &[&meta.name, &line, &reason(r, job.lang), &text]))?;
        warnings.push(json!({ "sheet": sheet.name, "problems": program.problems, "lines": made.code.lines().count(), "seconds": planner.pace.seconds(&program.work(&planner.pace)) }));
        out.push((suffix(sheet), meta.extension.clone(), made.code.into_bytes()));
    }
    if first {
        // Post'un eski hâlinin onayı artık geçmez.
        crate::machines::approve(&lock(&app.0.db), arg(a, "machine")?, &format!("{}:{key}:", s.machine), mark)?;
    }
    Ok((out, json!({ "post": key, "sheets": warnings })))
}
