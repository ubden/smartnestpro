//! Arama: motorları başlatır, her sonucu son denetimden geçirip projeye yazar. Senaryolar aynı
//! yoldan sırayla çözülür.
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::Result;
use serde_json::{Value, json};
use snp_engine::{Layout, Metrics, SolveOptions, better, check, race::Race, worker::EngineKind};
use snp_host::WEB;

use crate::{
    App, cost, lock,
    messages::{Code, Fail, fail},
    project::{Blocked, Keep, Key, Outcome, Project, Stats, Used, Work},
    settings::Settings,
    shop,
};

#[derive(Default)]
pub(crate) struct Search {
    /// Her başlatmada artar; eski arama yeni projeye yazamaz.
    pub run: u64,
    pub running: bool,
    pub stop: Arc<AtomicBool>,
    pub seconds: f64,
    pub limit: f64,
    /// (saniye, plaka, malzeme) iyileşme geçmişi.
    pub history: Vec<(f64, usize, f64)>,
    pub errors: Vec<(EngineKind, String)>,
    pub failed: Option<String>,
    /// Çözülmekte olan senaryo; ana yerleşimde boş.
    pub scenario: Option<u32>,
    pub waiting: Vec<u32>,
}

struct Task {
    scenario: Option<u32>,
    project: Project,
    work: Work,
    blocked: Vec<Blocked>,
    input: Key,
    options: SolveOptions,
    earlier: Option<Metrics>,
}

/// Senaryoların yan yana konan ölçüleri; süre ve tutar maliyet hesabındandır.
pub fn stats(p: &Project, r: &Outcome, settings: &Settings) -> Result<Stats> {
    let c = cost::of(p, Some(r), false, settings, snp_export::frame::Lang::Tr, cost::Waste::Net)?;
    Ok(Stats {
        sheets: r.layout.sheets.len(),
        placed: r.layout.placements.len(),
        wanted: r.parts.iter().map(|u| u.quantity as usize).sum(),
        share: r.metrics.placed_area / r.metrics.full_stock_area.max(1.0),
        utilization: r.metrics.utilization,
        cut: c.cut,
        pierces: c.pierces,
        seconds: c.seconds,
        remnant: c.kept,
        remnant_value: c.credit.map(cost::Money::value),
        cost: c.plates.map(|_| c.total.value()),
        programs: snp_engine::programs(&r.layout).len(),
    })
}

/// "Sığdığı kadar" parçaların adedi, yerleşen kopya sayısıdır; kopyalar 0'dan numaralanır.
fn settle(p: &Project, parts: &mut [Used], layout: &mut Layout) {
    for u in parts.iter_mut().filter(|u| p.parts.iter().any(|x| x.id == u.id && x.most)) {
        let id = u.id.to_string();
        u.quantity = 0;
        for x in layout.placements.iter_mut().filter(|x| x.part_id == id) {
            x.copy_index = u.quantity;
            u.quantity += 1;
        }
    }
}

/// Önce bitmesi gereken plaka önce: en öncelikli parçayı taşıyan plaka öne alınır.
fn arrange(p: &Project, layout: &mut Layout, metrics: &mut Metrics) {
    let weights = p.weights(p.parts.iter());
    if weights.is_empty() {
        return;
    }
    let last = layout.sheets.get(metrics.last_sheet).map(|s| s.id.clone());
    let mut rank: BTreeMap<String, f64> = BTreeMap::new();
    for x in &layout.placements {
        let r = rank.entry(x.sheet_id.clone()).or_default();
        *r = r.max(weights.get(&x.part_id).copied().unwrap_or(1.0));
    }
    layout.sheets.sort_by(|a, b| rank.get(&b.id).unwrap_or(&0.0).total_cmp(rank.get(&a.id).unwrap_or(&0.0)));
    metrics.last_sheet = layout.sheets.iter().position(|s| Some(&s.id) == last.as_ref()).unwrap_or(0);
}

impl App {
    /// Süren arama varsa durdurur ve bitmesini bekler; ikisi birden işlemciyi paylaşmasın.
    fn quiet(&self) {
        self.state().search.stop.store(true, Ordering::Relaxed);
        for _ in 0..100 {
            if !self.state().search.running {
                break;
            }
            if WEB {
                self.advance();
            } else {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// Süren aramayı projeden koparır: elle yapılan değişikliğin üstüne yazamaz.
    pub(crate) fn detach(&self) {
        let mut s = self.state();
        s.search.stop.store(true, Ordering::Relaxed);
        s.search.run += 1;
        s.search.running = false;
        s.search.waiting.clear();
        s.search.scenario = None;
    }

    /// Stoktan gelen plakaların adedini bugünkü boş adetle sınırlar.
    fn limit_plates(&self) -> Result<()> {
        if self.state().project.plates.iter().all(|p| p.stock.is_none()) {
            return Ok(());
        }
        let stocks = shop::stocks(lock(&self.0.db).sql())?;
        let mut plates = self.state().project.plates.clone();
        let mut changed = false;
        {
            let s = self.state();
            for p in &mut plates {
                let Some(stock) = p.stock.and_then(|id| stocks.iter().find(|s| s.id == id)) else { continue };
                let own = s.project.released.iter().filter(|r| r.plate.id == p.id).count() as u32;
                let limit = stock.free() + own;
                if p.count.is_none_or(|c| c > limit) {
                    p.count = Some(limit);
                    changed = true;
                }
            }
        }
        if changed {
            self.edit(false, |p| {
                p.plates = plates;
                Ok(())
            })?;
        }
        Ok(())
    }

    fn task(project: Project, scenario: Option<u32>, keep: Keep, seconds: Option<f64>) -> Result<Task> {
        let blocked = project.blocked();
        let work = project.work(&blocked, keep)?;
        let input = project.input();
        let options =
            SolveOptions { seconds: seconds.unwrap_or(project.nest.seconds).clamp(1.0, 300.0), seed: project.nest.seed, repeatable: project.nest.repeatable };
        // Aynı işte yeniden başlatmak aramayı sürdürür: farklı tohum, eldeki sonuç korunur.
        let earlier = project
            .result
            .as_ref()
            .filter(|r| r.input == input && r.manual)
            .map_or_else(|| project.result.as_ref().filter(|r| r.input == input).map(|r| r.metrics.clone()), |_| None);
        Ok(Task { scenario, project, work, blocked, input, options, earlier })
    }

    pub(crate) fn start(&self, keep: Keep) -> Result<()> {
        self.quiet();
        self.limit_plates()?;
        let project = self.state().project.clone();
        self.launch(vec![Self::task(project, None, keep, None)?])
    }

    pub(crate) fn start_scenarios(&self, ids: &[u32], seconds: f64) -> Result<()> {
        self.quiet();
        self.limit_plates()?;
        let project = self.state().project.clone();
        let list = project.scenarios.iter().filter(|s| ids.contains(&s.id));
        let tasks = list
            .map(|s| {
                let mut p = Project { nest: s.nest.clone(), plates: s.plates.clone(), result: None, ..project.clone() };
                p.scenarios.clear();
                p.versions.clear();
                Self::task(p, Some(s.id), Keep::Pinned, Some(seconds))
            })
            .collect::<Result<Vec<_>>>()?;
        self.launch(tasks)
    }

    fn launch(&self, tasks: Vec<Task>) -> Result<()> {
        let mut tasks = VecDeque::from(tasks);
        let Some(mut first) = tasks.pop_front() else { return Ok(()) };
        let mut s = self.state();
        if first.earlier.is_some() && !first.options.repeatable {
            first.options.seed = first.options.seed.wrapping_add(s.search.run * 7919);
        }
        let race = self.race(&first)?;
        let stop = Arc::new(AtomicBool::new(false));
        let run = s.search.run + 1;
        s.search = Search {
            run,
            running: true,
            stop: stop.clone(),
            limit: first.options.seconds,
            scenario: first.scenario,
            waiting: tasks.iter().filter_map(|t| t.scenario).collect(),
            ..Default::default()
        };
        s.version += 1;
        drop(s);
        let mut hunt = Hunt { run, stop, tasks, now: Follow::new(first, race) };
        if WEB {
            *lock(&self.0.hunt) = Some(hunt);
            return Ok(());
        }
        let app = Arc::downgrade(&self.0);
        std::thread::spawn(move || while hunt.step(&|| Some(App(app.upgrade()?)), Duration::from_millis(40)) {});
        Ok(())
    }

    /// Tarayıcıda süren aramanın sıradaki adımı.
    pub(crate) fn advance(&self) {
        let hunt = lock(&self.0.hunt).take();
        if let Some(mut hunt) = hunt
            && hunt.step(&|| Some(self.clone()), Duration::ZERO)
        {
            // Adım sırasında yeni arama başlamadıysa sürer.
            lock(&self.0.hunt).get_or_insert(hunt);
        }
    }

    fn race(&self, t: &Task) -> Result<Race> {
        Race::start(&self.0.config.exe, self.0.config.tools.clone(), t.work.job.clone(), t.work.terms.clone(), t.options)
    }

    pub(crate) fn poll(&self, since: u64) -> Value {
        let language = lock(&self.0.db).get::<Settings>("settings").language;
        let s = self.state();
        let q = &s.search;
        let failed = q.failed.as_ref().map(|e| {
            (if e.is_empty() { fail(Code::NoTime, &[]) } else { fail(Code::EngineFailed, &[e]) })
                .downcast_ref::<Fail>()
                .map_or_else(String::new, |f| f.text(&language))
        });
        let search = json!({
            "running": q.running, "seconds": q.seconds, "limit": q.limit, "history": q.history, "errors": q.errors, "failed": failed,
            "advice": advice(q), "scenario": q.scenario, "waiting": q.waiting,
        });
        let changed = s.version != since;
        drop(s);
        json!({ "search": search, "view": changed.then(|| self.view()) })
    }
}

/// "Artık durabilirsin": son iyileşmeden beri geçen süre ve son kazanç; öneri yoksa boş.
/// Hiç iyileşme olmadıysa kazanç boştur.
fn advice(q: &Search) -> Option<Value> {
    let (last, _, material) = *q.history.last()?;
    let idle = q.seconds - last;
    let gain = q.history.len().checked_sub(2).map(|i| 1.0 - material / q.history[i].2.max(1.0));
    // Sürenin yarısı boş geçmiş, son iyileşmenin geldiği süre kadar da beklenmiş ve son kazanç küçükse.
    // Daha erken önermek yanıltır: ilk birkaç saniyede iyileşme gelmemesi olağandır.
    (q.running && idle > (q.limit * 0.5).max(8.0).max(last) && gain.is_none_or(|g| g < 0.01)).then(|| json!({ "idle": idle, "gain": gain }))
}

/// Süren arama ve sırada bekleyen senaryolar.
pub(crate) struct Hunt {
    run: u64,
    stop: Arc<AtomicBool>,
    tasks: VecDeque<Task>,
    now: Follow,
}

type Host<'a> = &'a dyn Fn() -> Option<App>;

enum Turn {
    More,
    /// Bu iş bitti; kuyrukta varsa sıradaki başlar.
    Next,
    End,
}

impl Hunt {
    /// Bir adım; `false`: arama bütünüyle bitti.
    fn step(&mut self, app: Host, wait: Duration) -> bool {
        match self.now.turn(app, self.run, &self.stop, wait, self.tasks.is_empty()) {
            Turn::More => return true,
            Turn::End => return false,
            Turn::Next => {}
        }
        let Some(app) = app() else { return false };
        let Some(next) = self.tasks.pop_front() else { return false };
        let race = app.race(&next);
        let mut s = app.state();
        if s.search.run != self.run {
            return false;
        }
        s.version += 1;
        match race {
            Ok(race) => {
                s.search.limit = next.options.seconds;
                s.search.scenario = next.scenario;
                s.search.waiting.retain(|id| Some(*id) != next.scenario);
                s.search.history.clear();
                self.now = Follow::new(next, race);
                true
            }
            Err(e) => {
                s.search.running = false;
                s.search.failed = Some(format!("{e:#}"));
                false
            }
        }
    }
}

/// İzlenen tek arama.
struct Follow {
    task: Task,
    race: Race,
    best: Option<Metrics>,
    shown: f64,
    kept: Option<Outcome>,
}

impl Follow {
    fn new(mut task: Task, race: Race) -> Self {
        Self { best: task.earlier.take(), task, race, shown: f64::NAN, kept: None }
    }

    fn turn(&mut self, app: Host, run: u64, stop: &AtomicBool, wait: Duration, last: bool) -> Turn {
        let Self { task, race, best, shown, kept } = self;
        let Task { scenario, project, work, blocked, input, .. } = task;
        let goal = project.nest.target.map(|t| t / 100.0);
        let reached = goal.is_some_and(|g| best.as_ref().is_some_and(|b| b.utilization >= g && b.placed_parts == b.requested_parts));
        let more = !stop.load(Ordering::Relaxed) && !reached && race.step(wait);
        let mut outcome = None;
        if let Some(b) = race.best.as_ref().filter(|b| b.seconds != *shown) {
            *shown = b.seconds;
            if best.as_ref().is_none_or(|old| better(&b.metrics, old)) {
                // Son denetim: gerçek eğriler, kullanıcının yazdığı boşluk.
                match check(&work.fine, &work.terms, &b.layout) {
                    Ok(_) => {
                        *best = Some(b.metrics.clone());
                        let (mut layout, mut metrics, mut parts) = (b.layout.clone(), b.metrics.clone(), project.used());
                        settle(project, &mut parts, &mut layout);
                        arrange(project, &mut layout, &mut metrics);
                        metrics.requested_parts = parts.iter().filter(|u| blocked.iter().all(|x| x.part != u.id)).map(|u| u.quantity as usize).sum();
                        outcome = Some(Outcome {
                            engine: b.engine,
                            seconds: b.seconds,
                            layout,
                            metrics,
                            parts,
                            plates: project.plates.clone(),
                            input: input.clone(),
                            blocked: blocked.clone(),
                            pinned: work.pinned.clone(),
                            manual: false,
                            taken: vec![],
                            nest: Some(project.nest.clone()),
                            proof: race.proof,
                        });
                    }
                    Err(e) => race.errors.push((b.engine, format!("{e:#}"))),
                }
            }
        }
        let Some(app) = app() else { return Turn::End };
        // Eksik yerleşimin malzemesi bütününkiyle kıyaslanmaz; geçmiş, parçalar tamamlanınca baştan başlar.
        let fuller = outcome
            .as_ref()
            .zip(kept.as_ref())
            .is_some_and(|(o, old)| old.metrics.placed_parts < old.metrics.requested_parts && o.metrics.placed_parts > old.metrics.placed_parts);
        if let Some(o) = &outcome {
            *kept = Some(o.clone());
        }
        // Kanıt, sonuçtan sonra da gelebilir.
        if let (Some(k), Some(p)) = (kept.as_mut(), race.proof) {
            k.proof = Some(p);
        }
        // Senaryonun ölçüleri uzun sürebilir; kilit dışında hesaplanır.
        let measured = scenario.filter(|_| !more).and(kept.as_ref()).map(|o| {
            let settings = lock(&app.0.db).get::<Settings>("settings");
            stats(project, o, &settings).unwrap_or_default()
        });
        let mut s = app.state();
        if s.search.run != run {
            return Turn::End;
        }
        s.search.seconds = race.elapsed();
        s.search.errors.clone_from(&race.errors);
        if let Some(o) = outcome {
            if fuller {
                s.search.history.clear();
            }
            s.search.history.push((o.seconds, o.metrics.sheets_used, o.metrics.material_area));
            if scenario.is_none() {
                s.project.result = Some(o);
                s.touch();
            }
        }
        if let (None, Some(proof)) = (*scenario, race.proof)
            && let Some(r) = s.project.result.as_mut().filter(|r| r.input == *input && r.proof != Some(proof))
        {
            r.proof = Some(proof);
            s.touch();
        }
        if more {
            return Turn::More;
        }
        race.stop();
        if let Some(id) = *scenario
            && let Some(x) = s.project.scenarios.iter_mut().find(|x| x.id == id)
        {
            x.result = kept.take().map(Arc::new);
            x.stats = measured;
            s.touch();
        }
        let stopped = stop.load(Ordering::Relaxed);
        if best.is_none() && !stopped {
            s.search.failed = Some(race.errors.iter().map(|e| e.1.as_str()).collect::<Vec<_>>().join("; "));
        }
        if last || stopped {
            s.search.running = false;
            s.search.waiting.clear();
            s.search.scenario = None;
        }
        s.version += 1;
        if stopped { Turn::End } else { Turn::Next }
    }
}
