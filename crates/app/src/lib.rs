//! Uygulama mantığı. Arayüz (masaüstü penceresi, komut satırı veya geliştirme sunucusu)
//! yalnız [`App::call`] ile konuşur: komut adı ve JSON girer, JSON çıkar.
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, atomic::Ordering},
    time::Duration,
};

use anyhow::{Result, anyhow, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use snp_geom::parts::Shape;
use snp_host::{Instant, WEB, disk};

// Demoda telefon bağlanamaz; cihaz onayının sunucuya bakan yarısı orada kullanılmaz.
#[cfg_attr(target_family = "wasm", allow(dead_code))]
mod board;
mod cam;
pub mod cost;
mod docs;
#[cfg_attr(target_family = "wasm", path = "erp_none.rs")]
mod erp;
pub mod files;
pub mod finish;
mod floor;
mod intake;
mod kept;
mod layout;
mod lists;
mod machines;
pub mod messages;
mod package;
#[cfg_attr(target_family = "wasm", path = "panel_none.rs")]
mod panel;
mod plan;
pub mod project;
mod report;
mod search;
pub mod sectors;
mod send;
pub mod settings;
pub mod shop;
mod targets;
mod watch;

use messages::{Code, Fail, fail};
pub use snp_engine::race::Tools;

use project::{File, Keep, Nest, Part, Plate, Project, Rotation, Rule, key};
use search::Search;
use settings::{Company, Db, Settings};

/// `--worker` ile başlatıldıysa işi yapar ve `true` döner; `main`in ilk işi budur.
pub fn worker() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--worker") {
        return false;
    }
    match args.next().as_deref() {
        Some("solve") => snp_engine::worker::solve(),
        Some(mode) => {
            use std::io::Write;
            let out = answer(mode, std::io::BufReader::new(std::io::stdin()));
            std::io::stdout().write_all(&out).ok();
        }
        None => {}
    }
    true
}

/// Ayrı sürecin (tarayıcıda yalıtılmış kopyanın) tek yanıtlık işi.
pub fn answer(mode: &str, input: impl std::io::BufRead + Send) -> Vec<u8> {
    match mode {
        "post" => cam::work(input),
        _ => files::work(mode, input).unwrap_or_default(),
    }
}

pub struct Config {
    /// `--worker` ile yeniden başlatılacak program (genellikle kendisi).
    pub exe: PathBuf,
    /// Ek motorlar; bulunmayan kullanılmaz.
    pub tools: Tools,
    /// Ayarların ve kurtarma dosyasının klasörü.
    pub data: PathBuf,
}

const UNDO: usize = 200;
/// Bu süre içinde yinelenen aynı düzenleme tek geri alma adımıdır (ok tuşuyla kaydırma, adedi artırma).
const SAME: Duration = Duration::from_millis(1200);

/// Yinelenince birleşen düzenlemenin kimliği; birleşmeyenlerde yok.
fn repeated(name: &str, a: &Value) -> Option<String> {
    let keys = |v: &Value| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    match name {
        "part.set" => Some(format!("{name} {} {} {} {}", a["ids"], keys(a), keys(&a["tag"]), keys(a["finish"].get(0).unwrap_or(&a["finish"])))),
        // Fareyle taşıma yapışır veya plaka değiştirir; her biri ayrı adımdır.
        "layout.move" if a["sheet"].is_null() && a["snap"].as_f64().unwrap_or(0.0) == 0.0 => {
            Some(format!("{name} {} {}", a["items"], a["turn"].as_f64().unwrap_or(0.0) != 0.0))
        }
        _ => None,
    }
}

struct State {
    project: Project,
    path: Option<PathBuf>,
    /// Son kayıttan beri değişti mi; kapatırken sorulur.
    dirty: bool,
    /// Kurtarma dosyası güncel değil.
    unsaved: bool,
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// Son geri alma adımının kimliği ve zamanı.
    last: Option<(String, Instant)>,
    /// Her değişiklikte artar; arayüz yalnız değişince yeniden okur.
    version: u64,
    search: Search,
}

struct Inner {
    config: Config,
    db: Mutex<Db>,
    /// Kurtarma dosyasını yazan ile silen birbirini beklesin; silinen dosya geri gelmesin.
    disk: Mutex<()>,
    state: Mutex<State>,
    /// Tarayıcıda süren arama; iş parçacığı olmadığından [`App::tick`] ilerletir.
    hunt: Mutex<Option<search::Hunt>>,
    /// Şu an dosya gönderilen hedefler; her hedefe tek iş parçacığı.
    sending: Mutex<BTreeSet<send::Place>>,
    /// Atölye ekranının sunucusu ve eşleşmeyi bekleyen cihazlar.
    board: board::Live,
    /// Çalışan ERP bağlantıları.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    erp: erp::Live,
    /// Makinelerden son okunanlar.
    watch: watch::Live,
}

#[derive(Clone)]
pub struct App(Arc<Inner>);

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null)).map_err(|_| fail(Code::BadNumber, &[&name]))
}

/// Bir panikten sonra kilit "zehirli" kalmasın; veri yine tutarlıdır (değişiklikler tek atamadır).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Hatanın arayüze giden hâli.
fn told(e: &anyhow::Error, language: &str) -> Value {
    let known = e.chain().find_map(|c| c.downcast_ref::<Fail>()).or_else(|| e.downcast_ref::<Fail>());
    json!({ "message": known.map_or_else(|| e.to_string(), |f| f.text(language)), "detail": format!("{e:#}"), "code": known.map(|f| format!("{:?}", f.code)) })
}

fn check_nest(n: &Nest) -> Result<()> {
    let ok = |v: f64, max: f64| v.is_finite() && (0.0..=max).contains(&v);
    ensure!(ok(n.gap, 500.0), fail(Code::BadNumber, &[&n.gap]));
    ensure!(ok(n.edge, 1000.0), fail(Code::BadNumber, &[&n.edge]));
    ensure!(ok(n.seconds, 300.0) && n.seconds >= 1.0, fail(Code::BadNumber, &[&n.seconds]));
    ensure!(n.defect.is_none_or(|v| ok(v, 1000.0)), fail(Code::BadNumber, &[&n.defect.unwrap_or(0.0)]));
    ensure!(n.target.is_none_or(|v| ok(v, 100.0)), fail(Code::BadNumber, &[&n.target.unwrap_or(0.0)]));
    ensure!(n.saw.stages <= 20 && ok(n.saw.strip, 10_000.0), fail(Code::BadNumber, &[&n.saw.strip]));
    if let snp_engine::Repeat::Times(t) = n.repeat {
        ensure!((1..=1000).contains(&t), fail(Code::BadNumber, &[&t]));
    }
    Ok(())
}

fn check_plates(plates: &[Plate]) -> Result<()> {
    for p in plates {
        for v in [p.width, p.height] {
            ensure!(v.is_finite() && (1.0..=100_000.0).contains(&v), fail(Code::BadNumber, &[&v]));
        }
        let points = p.outline.iter().chain(p.defects.iter().flatten()).chain(p.zones.iter().flat_map(|z| &z.shape)).flatten();
        ensure!(p.zones.iter().all(|z| z.shape.len() > 2 && (2..=9).contains(&z.grade)), fail(Code::BadNumber, &[&p.name]));
        if let Some(w) = &p.weave {
            ensure!(w.step.iter().chain(&w.offset).all(|v| v.is_finite() && (0.0..=10_000.0).contains(v)), fail(Code::BadNumber, &[&w.step[0]]));
            ensure!(w.step.iter().all(|v| *v == 0.0 || *v >= 2.0), fail(Code::BadNumber, &[&w.step[0].min(w.step[1])]));
        }
        for v in p.margins.iter().chain(p.cost.iter()).chain(points) {
            ensure!(v.is_finite() && (0.0..=1e9).contains(v), fail(Code::BadNumber, &[v]));
        }
        ensure!(p.defects.iter().all(|d| d.len() > 2) && p.outline.len() != 1 && p.outline.len() != 2, fail(Code::BadNumber, &[&p.name]));
    }
    Ok(())
}

impl App {
    pub fn new(config: Config) -> Result<Self> {
        disk::create_dir(&config.data)?;
        let db = Db::open(&config.data.join("ayarlar.db"))?;
        let project = fresh(&db.get::<Settings>("settings"));
        let state = State { project, path: None, dirty: false, unsaved: false, undo: vec![], redo: vec![], last: None, version: 1, search: Search::default() };
        let app = Self(Arc::new(Inner {
            config,
            db: Mutex::new(db),
            disk: Mutex::new(()),
            state: Mutex::new(state),
            hunt: Mutex::default(),
            sending: Mutex::default(),
            board: Default::default(),
            erp: Default::default(),
            watch: Default::default(),
        }));
        if WEB {
            return Ok(app);
        }
        let weak = Arc::downgrade(&app.0);
        std::thread::spawn(move || {
            while let Some(inner) = weak.upgrade() {
                let app = App(inner);
                app.autosave();
                app.dispatch().ok();
                board::tick(&app).ok();
                erp::tick(&app);
                watch::tick(&app).ok();
                drop(app);
                std::thread::sleep(Duration::from_secs(3));
            }
        });
        Ok(app)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.0.state)
    }

    /// Tarayıcıda arka plan işlerini bir adım ilerletir: süren arama ve kurtarma dosyası.
    /// Kurtarma dosyası yeniden yazıldıysa `true`.
    pub fn tick(&self, save: bool) -> bool {
        self.advance();
        let due = save && self.state().unsaved;
        if due {
            self.autosave();
        }
        due
    }

    /// Ayarlar ve atölye kayıtları, tarayıcının deposu için.
    pub fn image(&self) -> Result<Vec<u8>> {
        lock(&self.0.db).image()
    }

    /// Ayar veritabanı kaç kez değişti.
    pub fn changes(&self) -> u64 {
        lock(&self.0.db).changes()
    }

    /// Kurtarma dosyasının adı.
    pub fn recovery(&self) -> PathBuf {
        self.0.config.data.join("kurtarma.snest")
    }

    fn forget(&self) {
        let _disk = lock(&self.0.disk);
        disk::remove(&self.recovery()).ok();
    }

    /// Değişiklik varsa kurtarma dosyasını yeniler (arka planda birkaç saniyede bir).
    fn autosave(&self) {
        let _disk = lock(&self.0.disk);
        let project = {
            let mut s = self.state();
            if !s.unsaved {
                return;
            }
            s.unsaved = false;
            s.project.clone()
        };
        if project::save(&project, &self.recovery()).is_err() {
            self.state().unsaved = true;
        }
    }

    /// Projeyi değiştirir; başarısız olursa hiçbir şey değişmez. `undo`: geri alınabilir adım.
    fn edit<R>(&self, undo: bool, f: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.step(undo, None, f)
    }

    /// `edit` gibi; `SAME` içinde aynı kimlikle gelen düzenleme öncekinin geri alma adımına katılır.
    fn step<R>(&self, undo: bool, same: Option<String>, f: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        let mut s = self.state();
        let mut next = s.project.clone();
        let out = f(&mut next)?;
        next.reshape()?;
        let before = s.project.input();
        next.prune();
        let changed = next.input() != before;
        let old = std::mem::replace(&mut s.project, next);
        if undo {
            let joined = !s.undo.is_empty() && s.last.as_ref().is_some_and(|(k, t)| Some(k) == same.as_ref() && t.elapsed() < SAME);
            if !joined {
                s.undo.push(old);
                if s.undo.len() > UNDO {
                    s.undo.remove(0);
                }
            }
            s.last = same.map(|k| (k, Instant::now()));
            s.redo.clear();
        }
        // Girdi değiştiyse süren arama artık başka bir işin araması olur.
        if changed {
            s.search.stop.store(true, Ordering::Relaxed);
        }
        s.touch();
        Ok(out)
    }

    fn replace(&self, project: Project, path: Option<PathBuf>, dirty: bool) {
        let mut s = self.state();
        s.search.stop.store(true, Ordering::Relaxed);
        s.search = Search { run: s.search.run + 1, ..Default::default() };
        s.project = project;
        s.path = path;
        s.undo.clear();
        s.redo.clear();
        s.last = None;
        s.touch();
        s.dirty = dirty;
        s.unsaved = dirty;
    }

    /// Hata iletisi arayüz dilinde, teknik ayrıntı ayrıca döner.
    pub fn call(&self, name: &str, args: Value) -> std::result::Result<Value, Value> {
        self.run(name, &args).map_err(|e| {
            let language = lock(&self.0.db).get::<Settings>("settings").language;
            told(&e, &language)
        })
    }

    fn run(&self, name: &str, a: &Value) -> Result<Value> {
        match name {
            "boot" => {
                // Yalnız önceki oturumdan kalan dosya sorulur; bu oturumunki değil.
                let recovery = self.state().version == 1 && disk::is_file(&self.recovery());
                let db = lock(&self.0.db);
                return Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "settings": db.get::<Settings>("settings"),
                    "company": db.get::<Company>("company"),
                    "recent": db.recent()?,
                    "recovery": recovery,
                    "engines": engines(&self.0.config.tools),
                }));
            }
            "settings.set" => {
                let value: Settings = arg(a, "settings")?;
                check_nest(&value.nest)?;
                check_plates(&value.plates)?;
                value.quote.check()?;
                value.cam.check()?;
                let own = value.materials.iter().flat_map(|m| {
                    let prices = m.prices.iter().flat_map(|p| [Some(p.value), p.thickness, p.size.map(|s| s[0]), p.size.map(|s| s[1])]).flatten();
                    [m.density, m.scrap].into_iter().chain(m.spare).chain(m.thicknesses.iter().copied()).chain(m.sizes.iter().flatten().copied()).chain(prices)
                });
                for x in value.process.numbers().chain(own) {
                    ensure!(x.is_finite() && (0.0..=1e7).contains(&x), fail(Code::BadNumber, &[&x]));
                }
                let first = {
                    let db = lock(&self.0.db);
                    let first = !db.get::<Settings>("settings").ready;
                    db.set("settings", &value)?;
                    first
                };
                // Sihirbaz bitince boş proje yeni varsayılanlarla başlar.
                if first && self.state().project.files.is_empty() {
                    self.replace(fresh(&value), None, false);
                }
            }
            "sector.list" => return Ok(serde_json::to_value(sectors::ALL)?),
            // Kaydetmez: sihirbaz ve ayar ekranı sonucu gösterir, kullanıcı onaylar.
            "sector.apply" => {
                return Ok(serde_json::to_value(sectors::apply(arg(a, "settings")?, &arg::<String>(a, "sector")?, &arg::<String>(a, "machine")?)?)?);
            }
            "sample.open" => {
                let lang = lock(&self.0.db).get::<Settings>("settings").lang();
                self.replace(sectors::sample(&arg::<String>(a, "sample")?, lang)?, None, false);
                self.forget();
            }
            "company.set" => lock(&self.0.db).set("company", &arg::<Company>(a, "company")?)?,
            "recent" => return Ok(serde_json::to_value(lock(&self.0.db).recent()?)?),
            "project.get" => {}
            "project.new" => {
                let settings = lock(&self.0.db).get("settings");
                self.replace(fresh(&settings), None, false);
                self.forget();
            }
            "project.open" => {
                let path: PathBuf = arg(a, "path")?;
                let project = project::open(&path)?;
                lock(&self.0.db).opened(&path, &project.name)?;
                self.replace(project, Some(path), false);
                self.reconcile()?;
                self.forget();
            }
            "project.recover" => {
                let project = project::open(&self.recovery())?;
                self.replace(project, None, true);
                self.reconcile()?;
            }
            "project.discard" => self.forget(),
            "project.save" => self.save(arg(a, "path")?)?,
            "project.set" => {
                let materials = lock(&self.0.db).get::<Settings>("settings").materials;
                self.edit(true, |p| {
                    let before = p.material.clone();
                    for (field, target) in [("name", &mut p.name), ("material", &mut p.material), ("grade", &mut p.grade)] {
                        if let Some(v) = a.get(field).and_then(Value::as_str) {
                            *target = v.trim().chars().take(200).collect();
                        }
                    }
                    for (field, target) in [("thickness", &mut p.thickness), ("density", &mut p.density)] {
                        if let Some(v) = a.get(field).and_then(Value::as_f64) {
                            ensure!((0.0..=1000.0).contains(&v), fail(Code::BadNumber, &[&v]));
                            *target = v;
                        }
                    }
                    if a.get("customer").is_some() {
                        p.customer = arg(a, "customer")?;
                    }
                    if p.material != before {
                        follow_grain(p, &before, &materials);
                    }
                    Ok(())
                })?
            }
            "files.add" => return self.add_paths(&arg::<Vec<PathBuf>>(a, "paths")?),
            "files.data" => {
                #[derive(Deserialize)]
                struct Data {
                    name: String,
                    data: String,
                }
                let files = arg::<Vec<Data>>(a, "files")?;
                let files = files.into_iter().map(|f| Ok((f.name, BASE64.decode(f.data)?))).collect::<Result<Vec<_>>>()?;
                return self.add(files, vec![]);
            }
            "file.set" => {
                let id = arg(a, "id")?;
                let ops = self.source(id)?.0.settings.ops;
                self.reimport(id, arg(a, "settings")?)?;
                if self.source(id)?.0.settings.ops != ops {
                    self.learn_layers(id)?;
                }
            }
            "file.drawing" => {
                let (f, bytes) = self.source(arg(a, "id")?)?;
                return Ok(serde_json::to_value(files::drawing(&self.0.config.exe, &f.name, &bytes, f.settings)?)?);
            }
            "file.confirm" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                self.edit(false, |p| {
                    p.files.iter_mut().filter(|f| ids.contains(&f.id)).for_each(|f| f.confirmed = true);
                    Ok(())
                })?;
            }
            "file.remove" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                self.edit(true, |p| {
                    p.files.retain(|f| !ids.contains(&f.id));
                    p.parts.retain(|x| !ids.contains(&x.file));
                    Ok(())
                })?;
            }
            "part.set" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                let quantity = a.get("quantity").map(|_| arg::<u32>(a, "quantity")).transpose()?;
                ensure!(quantity.is_none_or(|q| q <= 10_000), fail(Code::BadNumber, &[&quantity.unwrap_or(0)]));
                let name = a.get("name").and_then(Value::as_str).map(|n| n.trim().chars().take(200).collect::<String>()).filter(|n| !n.is_empty());
                let rule = a.get("rule").map(|_| arg::<Option<Rule>>(a, "rule")).transpose()?;
                let priority = a.get("priority").map(|_| arg::<i32>(a, "priority")).transpose()?;
                // Bir nesne bütün parçalara, bir liste sırayla her parçaya kendi değişikliğini verir.
                let finish = |id: u32| match a.get("finish") {
                    Some(Value::Array(list)) => ids.iter().position(|i| *i == id).and_then(|i| list.get(i)).and_then(Value::as_object),
                    one => one.and_then(Value::as_object),
                };
                let (filler, most) = (a.get("filler").and_then(Value::as_bool), a.get("most").and_then(Value::as_bool));
                // İş bilgilerinden yalnız gönderilen alanlar değişir.
                let tag = a.get("tag").and_then(Value::as_object).cloned().unwrap_or_default();
                self.step(true, repeated("part.set", a), |p| {
                    let default = p.nest.rule.clone();
                    for x in p.parts.iter_mut().filter(|x| ids.contains(&x.id)) {
                        x.quantity = quantity.unwrap_or(x.quantity);
                        x.name = name.clone().unwrap_or(std::mem::take(&mut x.name));
                        if let Some(r) = &rule {
                            // Varsayılana eşit istisna, istisna değildir.
                            x.rule = r.clone().filter(|r| *r != default);
                        }
                        x.priority = priority.unwrap_or(x.priority).clamp(-3, 3);
                        x.filler = filler.unwrap_or(x.filler);
                        x.most = most.unwrap_or(x.most);
                        if !tag.is_empty() {
                            let mut now = serde_json::to_value(&x.tag)?;
                            tag.iter().for_each(|(k, v)| now[k] = v.clone());
                            x.tag = serde_json::from_value(now).map_err(|_| fail(Code::BadNumber, &[&"tag"]))?;
                        }
                        if let Some(finish) = finish(x.id) {
                            let mut now = serde_json::to_value(&x.finish)?;
                            finish.iter().for_each(|(k, v)| now[k] = v.clone());
                            x.finish = serde_json::from_value(now).map_err(|_| fail(Code::BadNumber, &[&"finish"]))?;
                            x.finish.check()?;
                        }
                    }
                    Ok(())
                })?;
            }
            // Sağ/sol çiftin eksik tekini ekler: aynı parçanın aynalanmış hâli.
            "part.twin" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                let lang = lock(&self.0.db).get::<Settings>("settings").lang();
                self.edit(true, |p| {
                    for id in &ids {
                        let Some(i) = p.parts.iter().position(|x| x.id == *id) else { continue };
                        let mut twin = p.parts[i].clone();
                        twin.id = p.id();
                        twin.finish.flip = !twin.finish.flip;
                        twin.name = format!("{} ({})", twin.name, lang.of("ayna", "mirrored", "gespiegelt"));
                        twin.raw = None;
                        (twin.tag.item, twin.tag.line) = (None, None);
                        p.parts.insert(i + 1, twin);
                    }
                    Ok(())
                })?;
            }
            "part.remove" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                self.edit(true, |p| {
                    p.parts.retain(|x| !ids.contains(&x.id));
                    p.files.retain(|f| p.parts.iter().any(|x| x.file == f.id));
                    Ok(())
                })?;
            }
            "plates.set" => {
                let mut plates: Vec<Plate> = arg(a, "plates")?;
                check_plates(&plates)?;
                self.edit(true, |p| {
                    plates.iter_mut().filter(|x| x.id == 0).for_each(|x| x.id = p.id());
                    p.plates = plates;
                    Ok(())
                })?;
            }
            "nest.set" => {
                let nest: Nest = arg(a, "nest")?;
                check_nest(&nest)?;
                self.edit(true, |p| {
                    p.nest = nest;
                    Ok(())
                })?;
            }
            "close" => {
                self.close();
                return Ok(Value::Null);
            }
            "undo" | "redo" => {
                let mut s = self.state();
                let s = &mut *s;
                let (from, to) = if name == "undo" { (&mut s.undo, &mut s.redo) } else { (&mut s.redo, &mut s.undo) };
                s.last = None;
                if let Some(p) = from.pop() {
                    to.push(std::mem::replace(&mut s.project, p));
                    s.search.stop.store(true, Ordering::Relaxed);
                    s.touch();
                }
            }
            "shapes" => {
                let keys: Vec<String> = arg(a, "keys")?;
                let s = self.state();
                let found: Vec<_> = keys.iter().filter_map(|k| Some((k.clone(), s.project.shapes.get(k)?.clone()))).collect();
                drop(s);
                return Ok(files::parallel(&found, |(k, s)| (k.clone(), drawing(s))).into_iter().collect::<serde_json::Map<_, _>>().into());
            }
            "nest.start" => self.start(arg::<Option<Keep>>(a, "keep")?.unwrap_or(Keep::Pinned))?,
            "nest.stop" => self.state().search.stop.store(true, Ordering::Relaxed),
            "nest.poll" => {
                self.advance();
                return Ok(self.poll(arg(a, "since").unwrap_or(0)));
            }
            "export" => return docs::export(self, a),
            "view" => {}
            _ if name.starts_with("shop.") => {
                let out = shop::run(self, name, a)?;
                if name.starts_with("shop.program.") {
                    self.reconcile()?;
                }
                if name == "shop.order.set" {
                    self.follow_order(out["id"].as_i64().unwrap_or_default())?;
                }
                return Ok(out);
            }
            _ if name.starts_with("machine.") => return machines::run(self, name, a),
            _ if name.starts_with("target.") => return targets::run(self, name, a),
            _ if name.starts_with("send.") || name.starts_with("link.") => return send::run(self, name, a),
            _ if name.starts_with("floor.") => return floor::run(self, name, a),
            _ if name.starts_with("board.") => return board::run(self, name, a),
            _ if name.starts_with("erp.") => return erp::run(self, name, a),
            _ if name.starts_with("watch.") => return watch::run(self, name, a),
            _ if name.starts_with("list.") => return lists::run(self, name, a),
            _ if ["layout.", "sheet."].iter().any(|p| name.starts_with(p)) => {
                if let Some(out) = self.layout(name, a)? {
                    return Ok(out);
                }
            }
            _ if ["scenario.", "version.", "item.", "order."].iter().any(|p| name.starts_with(p)) || name == "plates.stock" => {
                if let Some(out) = self.plan(name, a)? {
                    return Ok(out);
                }
            }
            "cuts.get" => return self.cuts(),
            "cost.get" => return self.cost(),
            "cost.measured" => self.measured(arg(a, "minutes")?)?,
            "quote.set" => {
                let quote: Option<cost::Quote> = arg(a, "quote")?;
                quote.iter().try_for_each(cost::Quote::check)?;
                self.step(true, Some("quote.set".into()), |p| {
                    p.quote = quote;
                    Ok(())
                })?;
            }
            _ if name.starts_with("doc.") => return docs::run(self, name, a),
            _ if name.starts_with("cam.") => return cam::run(self, name, a),
            _ if name.starts_with("intake.") => return intake::run(self, name, a),
            _ => return Err(anyhow!("bilinmeyen komut: {name}")),
        }
        Ok(self.view())
    }

    fn save(&self, path: Option<PathBuf>) -> Result<()> {
        let (project, path) = {
            let mut s = self.state();
            let path = path.or(s.path.clone()).ok_or_else(|| fail(Code::SaveFailed, &[&"?"]))?;
            if s.project.name.is_empty() {
                s.project.name = path.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            }
            (s.project.clone(), path)
        };
        project::save(&project, &path)?;
        {
            let db = lock(&self.0.db);
            db.opened(&path, &project.name)?;
            let items: Vec<_> = project.parts.iter().filter_map(|x| Some((x.tag.item?, x.tag.revision.clone()))).collect();
            shop::track(db.sql(), &project.uid, &path.to_string_lossy(), &project.name, &items)?;
        }
        let mut s = self.state();
        s.path = Some(path);
        s.dirty = false;
        s.unsaved = false;
        s.version += 1;
        drop(s);
        self.forget();
        Ok(())
    }

    /// Pencere kapanırken: bilerek kapatılan oturum kurtarma dosyası bırakmaz.
    pub fn close(&self) {
        let mut s = self.state();
        s.search.stop.store(true, Ordering::Relaxed);
        s.unsaved = false;
        drop(s);
        self.forget();
    }

    pub fn dirty(&self) -> bool {
        self.state().dirty
    }

    fn add_paths(&self, paths: &[PathBuf]) -> Result<Value> {
        let paths = files::expand(paths);
        let mut errors = Vec::new();
        let mut found = Vec::new();
        for p in paths {
            let name = p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
            match files::load(&p) {
                Ok(b) => found.push((name, b)),
                Err(e) => errors.push((name, e)),
            }
        }
        self.add(found, errors)
    }

    /// Dosyaları paralel okur; okunamayan dosya diğerlerini durdurmaz.
    fn add(&self, files: Vec<(String, Vec<u8>)>, mut errors: Vec<(String, anyhow::Error)>) -> Result<Value> {
        let read = files::parallel(&files, |(name, bytes)| {
            let i = files::import(&self.0.config.exe, name, bytes, None)?;
            // Projenin müşterisi bu katmanları daha önce eşlediyse onun seçimi önerilir.
            Ok(match self.habit(&i.styles, &i.settings) {
                Some(s) => (files::import(&self.0.config.exe, name, bytes, Some(s))?, true),
                None => (i, false),
            })
        });
        let mut added = Vec::new();
        let mut good = Vec::new();
        for ((name, bytes), result) in files.into_iter().zip(read) {
            match result {
                Ok((i, known)) => good.push((name, bytes, i, known)),
                Err(e) => errors.push((name, e)),
            }
        }
        if !good.is_empty() {
            self.edit(true, |p| {
                if p.name.is_empty() && p.files.is_empty() {
                    p.name = files::name_and_count(&good[0].0).0;
                }
                for (name, bytes, i, habit) in good {
                    let id = p.id();
                    let data = key(&bytes);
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
                        confirmed: false,
                        only: None,
                        habit,
                    };
                    put_parts(p, &file, i.built.parts, i.built.labels, &[])?;
                    p.files.push(file);
                    added.push(id);
                }
                Ok(())
            })?;
        }
        let language = lock(&self.0.db).get::<Settings>("settings").language;
        let errors: Vec<_> = errors
            .iter()
            .map(|(name, e)| json!({ "name": name, "message": e.downcast_ref::<Fail>().map_or_else(|| format!("{e:#}"), |f| f.text(&language)) }))
            .collect();
        Ok(json!({ "added": added, "errors": errors, "view": self.view() }))
    }

    fn source(&self, id: u32) -> Result<(File, Arc<Vec<u8>>)> {
        let s = self.state();
        let f = s.project.file(id)?;
        Ok((f.clone(), s.project.data.get(&f.data).cloned().ok_or_else(|| fail(Code::NotFound, &[]))?))
    }

    /// Ölçek, katman işlemi veya onarım seçimi değişince dosya yeniden kurulur; aynı sıradaki
    /// parçaların adı, adedi ve kuralı korunur.
    fn reimport(&self, id: u32, settings: snp_import::Settings) -> Result<()> {
        ensure!(settings.scale.is_finite() && (1e-6..=1e6).contains(&settings.scale), fail(Code::BadNumber, &[&settings.scale]));
        let (f, bytes) = self.source(id)?;
        let i = files::import(&self.0.config.exe, &f.name, &bytes, Some(settings))?;
        self.edit(true, |p| {
            p.file(id)?;
            let mut file = p.files.iter().find(|f| f.id == id).cloned().ok_or_else(|| fail(Code::NotFound, &[]))?;
            file.settings = i.settings;
            file.fixes = i.built.fixes;
            file.warnings = i.built.warnings;
            file.size = i.built.size;
            refill(p, file, i.built.parts, i.built.labels)
        })
    }

    /// Projenin maliyeti ve teklifi; yerleşim yoksa boş.
    /// Testere ve çubuk kesimleri: plaka → `[kademe, x1, y1, x2, y2]`; yayımlanmış plakanın adı `r<no>`.
    fn cuts(&self) -> Result<Value> {
        let p = self.state().project.clone();
        let flat = |cuts: Vec<snp_export::Slice>| json!(cuts.iter().map(|c| (c.stage, c.a[0], c.a[1], c.b[0], c.b[1])).collect::<Vec<_>>());
        let mut out = serde_json::Map::new();
        if let Some(r) = &p.result {
            let (job, terms) = p.work_of(r, false)?;
            let cuts = p.slices(r.nest.as_ref().unwrap_or(&p.nest), &job, &terms, &r.layout)?;
            out.extend(r.layout.sheets.iter().zip(cuts).map(|(s, c)| (s.id.clone(), flat(c))));
        }
        for r in &p.released {
            let (job, terms, layout) = p.work_released(r)?;
            let cuts = p.slices(r.nest.as_ref().unwrap_or(&p.nest), &job, &terms, &layout)?;
            out.insert(format!("r{}", r.id), flat(cuts.into_iter().next().unwrap_or_default()));
        }
        Ok(out.into())
    }

    fn cost(&self) -> Result<Value> {
        let settings: Settings = lock(&self.0.db).get("settings");
        let p = self.state().project.clone();
        let Some((c, quote, quoted)) = costing(&p, &settings)? else { return Ok(Value::Null) };
        let left: u32 = p.missing().iter().map(|m| m.count).sum();
        let row = settings.process.row(&p.material, p.thickness);
        Ok(json!({ "cost": c, "quoted": quoted, "quote": quote, "own": p.quote.is_some(), "left": left, "row": row }))
    }

    /// Atölyede ölçülen kesim süresinden düzeltme katsayısı; malzeme ve kalınlığın satırına yazılır.
    fn measured(&self, minutes: f64) -> Result<()> {
        ensure!(minutes.is_finite() && (0.01..=100_000.0).contains(&minutes), fail(Code::BadNumber, &[&minutes]));
        let mut settings: Settings = lock(&self.0.db).get("settings");
        let p = self.state().project.clone();
        let result = p.result.as_ref().filter(|_| !p.stale());
        let c = cost::of(&p, result, true, &settings, snp_export::frame::Lang::Tr, cost::Waste::Net)?;
        ensure!(c.raw_seconds > 0.0, fail(Code::NoResult, &[]));
        let factor = (minutes * 60.0 / c.raw_seconds * 1e4).round() / 1e4;
        ensure!((0.05..=20.0).contains(&factor), fail(Code::BadFactor, &[&format!("{:.1}", c.raw_seconds / 60.0)]));
        settings.process.learn(&p.material, p.thickness, factor);
        lock(&self.0.db).set("settings", &settings)
    }

    /// Arayüzün gördüğü her şey; geometri ayrıca [`drawing`] ile istenir.
    fn view(&self) -> Value {
        let items: Vec<i64> = self.state().project.parts.iter().filter_map(|x| x.tag.item).collect();
        let latest: std::collections::HashMap<i64, (String, String)> = if items.is_empty() {
            Default::default()
        } else {
            let db = lock(&self.0.db);
            items.iter().filter_map(|id| Some((*id, shop::revision(db.sql(), *id).ok()??))).collect()
        };
        let s = self.state();
        let p = &s.project;
        let parts: Vec<_> = p
            .parts
            .iter()
            .filter_map(|x| {
                let shape = p.shapes.get(&x.shape)?;
                Some(json!({
                    "id": x.id, "file": x.file, "name": x.name, "quantity": x.quantity, "shape": x.shape, "rule": x.rule,
                    "priority": x.priority, "filler": x.filler, "most": x.most, "tag": x.tag, "released": p.released(x.id),
                    // Kütüphanede daha yeni bir şekil var.
                    "outdated": x.tag.item.and_then(|id| latest.get(&id)).filter(|(_, shape)| *shape != x.shape).map(|(r, _)| r),
                    "size": shape.size, "area": shape.area, "holes": shape.holes.len(), "lines": shape.lines.len(),
                    "finish": x.finish, "cut": x.cut(), "cut_size": p.shapes.get(x.cut()).map(|s| s.size),
                    "bridges": shape.paths().map(|q| q.bridges.len()).sum::<usize>(),
                }))
            })
            .collect();
        let scenarios: Vec<_> = p
            .scenarios
            .iter()
            .map(|x| {
                let stale = x.result.as_ref().is_some_and(|r| r.input != p.input_of(&x.nest, &x.plates));
                json!({ "id": x.id, "name": x.name, "nest": x.nest, "plates": x.plates, "stats": x.stats, "ready": x.result.is_some(), "stale": stale })
            })
            .collect();
        let versions: Vec<_> = p.versions.iter().map(|v| json!({ "id": v.id, "name": v.name, "date": v.date })).collect();
        let programs = p.result.as_ref().map(|r| snp_engine::programs(&r.layout));
        json!({
            "programs": programs, "quote": p.quote,
            "grade": p.grade, "thickness": p.thickness, "density": p.density, "customer": p.customer,
            "released": p.released, "scenarios": scenarios, "versions": versions, "missing": p.missing(),
            "version": s.version, "name": p.name, "material": p.material, "path": s.path, "dirty": s.dirty,
            "files": p.files, "parts": parts, "plates": p.plates, "nest": p.nest,
            "result": p.result, "stale": p.stale(), "blocked": p.blocked(),
            "undo": s.undo.len(), "redo": s.redo.len(), "running": s.search.running,
        })
    }
}

fn engines(tools: &Tools) -> Vec<&'static str> {
    let all = [("Nestbolt 0.5.0", true), ("Dunnock 2.0.0", tools.dunnock.is_some()), ("PackingSolver", tools.saw.is_some())];
    all.iter().filter(|e| e.1).map(|e| e.0).collect()
}

/// Damarlı malzemede parçalar dönmez; damarsıza geçince kilit kalkar. Parçanın kendi kuralı kalır.
fn follow_grain(p: &mut Project, before: &str, materials: &[settings::Material]) {
    let grain = |name: &str| materials.iter().find(|m| m.name.to_lowercase() == name.trim().to_lowercase()).map(|m| m.grain);
    match (grain(before), grain(&p.material)) {
        (_, Some(true)) if !matches!(p.nest.rule.rotation, Rotation::Grain | Rotation::Fixed) => {
            p.nest.rule = Rule { rotation: Rotation::Grain, mirror: false }
        }
        (Some(true), Some(false)) if p.nest.rule.rotation == Rotation::Grain => p.nest.rule.rotation = Rotation::Quarter,
        _ => {}
    }
}

impl State {
    fn touch(&mut self) {
        self.version += 1;
        self.dirty = true;
        self.unsaved = true;
    }
}

fn fresh(s: &Settings) -> Project {
    let next = s.plates.iter().map(|p| p.id).max().unwrap_or(0);
    Project { uid: project::uid(), plates: s.plates.clone(), nest: s.nest.clone(), next, ..Default::default() }
}

fn put_parts(p: &mut Project, file: &File, found: Vec<snp_geom::parts::Found>, labels: Vec<Option<snp_import::Label>>, old: &[Part]) -> Result<()> {
    let (stem, count) = files::name_and_count(&file.name);
    let single = found.len() == 1;
    for (i, (f, label)) in found.into_iter().zip(labels.into_iter().chain(std::iter::repeat(None))).enumerate() {
        // Kütüphaneden gelen parçanın çizimindeki diğer parçalar projeye girmez.
        if file.only.is_some_and(|n| n != i) {
            continue;
        }
        let shape = key(&serde_json::to_vec(&f.shape)?);
        p.shapes.entry(shape.clone()).or_insert_with(|| Arc::new(f.shape));
        // Aynı şekil aynı parçadır; ölçek değiştiyse sıraya bakılır.
        let before = old.iter().find(|o| o.shape == shape).or(old.iter().find(|o| o.nth == Some(i))).or(old.get(i).filter(|o| o.nth.is_none()));
        let name = label.as_ref().map(|l| l.name.clone()).unwrap_or_else(|| if single { stem.clone() } else { format!("{stem} {}", i + 1) });
        let quantity = label.and_then(|l| l.quantity).or(count.filter(|_| single)).unwrap_or(1).saturating_mul(f.at.len() as u32).min(10_000);
        let part = match before {
            Some(b) if p.parts.iter().all(|x| x.id != b.id) => Part { shape, nth: Some(i), ..b.clone() },
            _ => Part {
                id: p.id(),
                file: file.id,
                name,
                quantity,
                shape,
                rule: None,
                priority: 0,
                filler: false,
                most: false,
                nth: Some(i),
                tag: Default::default(),
                finish: Default::default(),
                raw: None,
            },
        };
        p.parts.push(part);
        // Aynı çizimden üretilmiş ayna eşleri de yeni şekle geçer.
        let own = (p.parts[p.parts.len() - 1].id, p.parts[p.parts.len() - 1].shape.clone());
        for twin in old.iter().filter(|o| o.nth == Some(i) && o.id != own.0) {
            if p.parts.iter().all(|x| x.id != twin.id) {
                p.parts.push(Part { shape: own.1.clone(), ..twin.clone() });
            }
        }
    }
    Ok(())
}

/// Dosyayı ve parçalarını yeni hâliyle değiştirir; parçalar listede yerini, dolayısıyla numarasını korur.
fn refill(p: &mut Project, file: File, found: Vec<snp_geom::parts::Found>, labels: Vec<Option<snp_import::Label>>) -> Result<()> {
    let old: Vec<Part> = p.parts.iter().filter(|x| x.file == file.id).cloned().collect();
    let place = p.parts.iter().position(|x| x.file == file.id).unwrap_or(p.parts.len());
    p.parts.retain(|x| x.file != file.id);
    let rest = p.parts.split_off(place);
    put_parts(p, &file, found, labels, &old)?;
    p.parts.extend(rest);
    p.files.iter_mut().filter(|f| f.id == file.id).for_each(|f| *f = file.clone());
    Ok(())
}

/// Kanvasın çizdiği çokgenler: uzakta `far`, yakında `near`. Dışa aktarmada kullanılmaz.
fn drawing(s: &Shape) -> Value {
    let round = |r: Vec<snp_geom::Point>| -> Vec<f32> { r.into_iter().flatten().map(|v| v as f32).collect() };
    let big = s.size[0].max(s.size[1]);
    let level = |tolerance: f64| {
        json!({
            "outer": round(s.outer.flatten(tolerance)),
            "holes": s.holes.iter().map(|h| round(h.flatten(tolerance))).collect::<Vec<_>>(),
        })
    };
    // Kesilen çizgiler köprülerde kesintilidir.
    let strokes = |list: &mut dyn Iterator<Item = &snp_geom::Path>, tolerance: f64| -> Vec<Value> {
        list.flat_map(|p| p.cut_pieces().into_iter().map(|(c, closed)| (p.style, c, closed)))
            .map(|(style, c, closed)| json!({ "style": style, "closed": closed, "points": round(snp_geom::Path::new(style, c, closed).flatten(tolerance)) }))
            .collect()
    };
    let near = (big / 20_000.0).clamp(0.005, 0.1);
    json!({
        "size": s.size,
        "label": s.label(),
        "far": level((big / 300.0).clamp(0.05, 5.0)),
        "near": level(near),
        "strokes": strokes(&mut std::iter::once(&s.outer).chain(&s.holes), near),
        "lines": strokes(&mut s.lines.iter(), near),
    })
}

/// Projenin maliyeti, teklif ayarları ve hesaplanmış teklifi; yerleşim yoksa boş.
pub(crate) fn costing(p: &Project, settings: &Settings) -> Result<Option<(cost::Cost, cost::Quote, cost::Quoted)>> {
    let result = p.result.as_ref().filter(|_| !p.stale());
    if result.is_none() && p.released.is_empty() {
        return Ok(None);
    }
    let lang = settings.lang();
    let quote = p.quote.clone().unwrap_or_else(|| settings.quote.clone());
    let c = cost::of(p, result, true, settings, lang, quote.waste)?;
    let quoted = cost::quoted(&c, &quote, settings, lang);
    Ok(Some((c, quote, quoted)))
}
