//! İşi motorun anlayacağı aşamalara böler ve sonuçları birleştirir.
//!
//! Sıra: sabit parçalı plakalar ve artıklar, sonra yeni plakalar, en son dolgu parçaları. Gruplar
//! birbirinden ayrı plakalara gider. Plaka fiyatları farklıysa birkaç stok karışımı denenir.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::Result;
use snp_host::Instant;

use crate::{
    Job, Layout, Metrics, Mode, NestEngine, Nestbolt, Placement, Polygon, Sheet, SolveOptions, Stock, better, check,
    terms::{Terms, plain, put},
};

/// Üzerinde parça olan plakanın aşama içindeki kimliği.
const OPEN: &str = "\u{1}";

struct Run<'a> {
    engine: &'a dyn NestEngine,
    job: &'a Job,
    terms: &'a Terms,
    options: SolveOptions,
    found: &'a mut dyn FnMut(Layout),
    best: Option<(Layout, Metrics)>,
    start: Instant,
    /// Tekrarlanabilir aramada saat yerine harcanan bütçe sayılır.
    spent: f64,
    round: u64,
    error: Option<anyhow::Error>,
}

/// Bir aşama: hangi plakalar, hangi parçalar, ne kadar süre.
struct Step<'a> {
    stocks: &'a [&'a str],
    open: bool,
    /// Hepsi yerleşmek zorunda değil: sığdığı kadar.
    fill: bool,
    seconds: f64,
}

pub fn solve(engine: &dyn NestEngine, job: &Job, terms: &Terms, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
    let mut run = Run { engine, job, terms, options, found, best: None, start: Instant::now(), spent: 0.0, round: 0, error: None };
    run.all()?;
    match (run.best, run.error) {
        (None, Some(e)) => Err(e),
        _ => Ok(()),
    }
}

impl Run<'_> {
    fn left(&self) -> f64 {
        self.options.seconds - if self.options.repeatable { self.spent } else { self.start.elapsed().as_secs_f64() }
    }

    fn offer(&mut self, layout: Layout) -> Option<Metrics> {
        let m = check(self.job, self.terms, &layout).ok()?;
        if self.best.as_ref().is_none_or(|b| better(&m, &b.1)) {
            self.best = Some((layout.clone(), m.clone()));
            let cheap = self.cheaper(&layout, &m);
            (self.found)(layout);
            if let Some(cheap) = cheap {
                self.best = Some(cheap.clone());
                (self.found)(cheap.0);
            }
        }
        Some(m)
    }

    /// Aynı yerleşimi, üzerindeki parçaları olduğu gibi alan daha ucuz boş plakalara geçirir.
    fn cheaper(&self, layout: &Layout, metrics: &Metrics) -> Option<(Layout, Metrics)> {
        let (job, terms) = (self.job, self.terms);
        if terms.prices.is_empty() {
            return None;
        }
        let cost = |s: &Stock| terms.price(&s.id) * if s.outline.is_empty() { s.width * s.height } else { area(&s.outline) };
        let mut order: Vec<&Stock> = job.stocks.iter().collect();
        order.sort_by(|a, b| cost(a).total_cmp(&cost(b)));
        let begin = Instant::now();
        let mut best: Option<(Layout, Metrics)> = None;
        for stock in order {
            for k in 0..layout.sheets.len() {
                let now = best.as_ref().map_or(layout, |b| &b.0);
                let (sheet, taken) = (&now.sheets[k], now.sheets.iter().filter(|s| s.stock_id == stock.id).count() as u32);
                if stock.count.is_some_and(|c| c <= taken) || begin.elapsed().as_millis() > 300 {
                    break;
                }
                let dearer = job.stocks.iter().find(|s| s.id == sheet.stock_id).is_some_and(|s| cost(s) > cost(stock) + 1e-9);
                if !dearer || terms.open.iter().any(|o| o.sheet.id == sheet.id) {
                    continue;
                }
                let mut next = now.clone();
                next.sheets[k].stock_id = stock.id.clone();
                // Sığıp sığmadığına ve gerçekten ucuzladığına denetim karar verir.
                if let Ok(m) = check(job, terms, &next)
                    && better(&m, best.as_ref().map_or(metrics, |b| &b.1))
                {
                    best = Some((next, m));
                }
            }
        }
        best
    }

    fn all(&mut self) -> Result<()> {
        let (job, terms) = (self.job, self.terms);
        let main = |id: &str| !terms.fillers.contains(id);
        let ids: Vec<&str> = job.stocks.iter().filter(|s| s.count != Some(0)).map(|s| s.id.as_str()).collect();
        if !terms.open.is_empty() {
            self.offer(terms.start(job));
        }
        if job.parts.iter().any(|p| main(&p.id)) {
            let share = if terms.fillers.is_empty() { 1.0 } else { 0.8 };
            self.main(&ids, self.options.seconds * share)?;
        }
        if terms.fillers.is_empty() {
            return Ok(());
        }
        // Dolgu parçaları en iyi yerleşimin boşluklarına girer. Hiç plaka yoksa bir tane açılır.
        let filler = |id: &str| !main(id);
        let base = self.best.as_ref().map(|b| b.0.clone());
        let seconds = self.left().max(1.0);
        match base {
            Some(base) if !base.sheets.is_empty() => {
                // Motor ana parçaları plakaya yayabilir; sabit parça yoksa hepsi birlikte de denenir.
                let together = terms.open.is_empty() && terms.groups.is_empty() && terms.zones.is_empty();
                let seconds = if together { seconds / 2.0 } else { seconds };
                self.fill(&base, &filler, None, &Step { stocks: &[], open: true, fill: true, seconds })?;
                if together {
                    self.together(&base)?;
                }
            }
            _ => {
                let one = ids.iter().find(|id| terms.first.contains(**id)).or(ids.first()).copied();
                self.fill(&terms.start(job), &filler, Some(1), &Step { stocks: one.as_slice(), open: false, fill: true, seconds })?;
            }
        }
        Ok(())
    }

    fn main(&mut self, ids: &[&str], seconds: f64) -> Result<()> {
        let (job, terms) = (self.job, self.terms);
        let (first, new): (Vec<&str>, Vec<&str>) = ids.iter().partition(|id| terms.first.contains(**id));
        let ways = self.ways(&new);
        let simple = ways.len() == 1 && first.is_empty() && terms.open.is_empty() && terms.groups.is_empty() && terms.zones.is_empty();
        if simple {
            // Tek aşama: bütün süre tek aramaya.
            return self.round(&first, &ways[0], seconds).map(drop);
        }
        // Önce her yol kısa denenir, sonra en iyisine kalan süre verilir.
        let quick = seconds * if ways.len() == 1 { 0.2 } else { (0.13 * ways.len() as f64).min(0.5) };
        let mut best: Option<(usize, Metrics)> = None;
        for (i, way) in ways.iter().enumerate() {
            if best.is_some() && self.left() < 1.0 {
                break;
            }
            let layout = self.round(&first, way, quick / ways.len() as f64)?;
            if let Ok(m) = check(job, terms, &layout)
                && best.as_ref().is_none_or(|b| better(&m, &b.1))
            {
                best = Some((i, m));
            }
        }
        let way = &ways[best.map_or(0, |b| b.0)];
        let end = self.options.seconds - seconds;
        while self.left() - end > (seconds * 0.1).max(0.5) {
            let before = self.left();
            self.round(&first, way, before - end)?;
            if self.left() >= before {
                break;
            }
        }
        Ok(())
    }

    /// Yeni plakalar için denenecek yollar: sırayla açılacak plaka kümeleri.
    fn ways<'s>(&self, new: &[&'s str]) -> Vec<Vec<Vec<&'s str>>> {
        let mut out = vec![vec![new.to_vec()]];
        if new.len() < 2 {
            return out;
        }
        let stock = |id: &str| self.job.stocks.iter().find(|s| s.id == id);
        let mut order = new.to_vec();
        order.sort_by(|a, b| self.terms.price(a).total_cmp(&self.terms.price(b)));
        // En ucuzdan başlayıp bittikçe sıradakine geçen yol.
        let endless = order.iter().position(|id| stock(id).is_some_and(|s| s.count.is_none())).map_or(order.len(), |i| i + 1);
        if endless > 1 {
            out.push(order[..endless].iter().map(|id| vec![*id]).collect());
        }
        out.extend(order.iter().take(3).filter(|id| stock(id).is_some_and(|s| s.count.is_none())).map(|id| vec![vec![*id]]));
        out
    }

    /// Bütün parçaların bir kez baştan yerleştirilmesi.
    fn round(&mut self, first: &[&str], way: &[Vec<&str>], seconds: f64) -> Result<Layout> {
        let (job, terms) = (self.job, self.terms);
        // Deride seçici parça önce: kalan yere kalitesi yeten parçalar girer.
        let level = |id: &str| if terms.zones.is_empty() { u8::MAX } else { terms.grade(id) };
        let mut groups: BTreeMap<(u32, u8), f64> = BTreeMap::new();
        for p in job.parts.iter().filter(|p| !terms.fillers.contains(&p.id)) {
            // Grupsuz parçalar en sona kalır ve açık plakaların boşluğunu da kullanır.
            let group = terms.groups.get(&p.id).copied().unwrap_or(u32::MAX);
            *groups.entry((group, level(&p.id))).or_default() += f64::from(p.quantity) * area(&p.geometry);
        }
        let total: f64 = groups.values().sum();
        let mut layout = terms.start(job);
        for ((group, grade), share) in groups {
            let seconds = seconds * share / total.max(1e-9);
            let mine = |id: &str| !terms.fillers.contains(id) && terms.groups.get(id).copied().unwrap_or(u32::MAX) == group && level(id) == grade;
            let open = layout.placements.iter().any(|p| group == u32::MAX || terms.groups.get(&p.part_id) == Some(&group));
            let reuse = open || !first.is_empty();
            if reuse {
                layout = self.fill(&layout, &mine, None, &Step { stocks: first, open, fill: true, seconds: seconds * 0.4 })?;
            }
            let rest = seconds * if reuse { 0.6 } else { 1.0 };
            for (i, stocks) in way.iter().enumerate() {
                let last = i + 1 == way.len();
                layout = self.fill(&layout, &mine, None, &Step { stocks, open: false, fill: !last, seconds: rest / way.len() as f64 })?;
            }
        }
        self.round += 1;
        Ok(layout)
    }

    /// Ana parçaları ve dolguyu aynı plakalara birlikte yerleştirir; ana parça her zaman önce gelir.
    fn together(&mut self, base: &Layout) -> Result<()> {
        let (job, terms) = (self.job, self.terms);
        let m = check::measure(job, terms, base)?;
        let stocks: Vec<Stock> = base
            .sheets
            .iter()
            .enumerate()
            .filter_map(|(k, sheet)| {
                let mut s = Stock { id: k.to_string(), count: Some(1), ..job.stocks.iter().find(|s| s.id == sheet.stock_id)?.clone() };
                if m.last_sheet == k && s.outline.is_empty() {
                    s.margins.top = s.margins.top.max(s.height - m.last_sheet_used_height);
                }
                Some(s)
            })
            .collect();
        let weight = |p: &crate::Part| if terms.fillers.contains(&p.id) { 1e-3 } else { terms.weight(&p.id) };
        let parts = job.parts.iter().map(|p| crate::Part { priority: weight(p) * area(&p.geometry), ..p.clone() }).collect();
        let own = plain(&Job { parts, stocks, mode: Mode::FillPriority, ..job.clone() }, terms, &BTreeMap::new())?;
        let options = SolveOptions { seconds: self.left().max(0.5), ..self.options };
        Nestbolt.solve(&own, options, &mut |mut l| {
            for (i, s) in l.sheets.iter_mut().enumerate() {
                let new = format!("s{}", i + 1);
                l.placements.iter_mut().filter(|p| p.sheet_id == s.id).for_each(|p| p.sheet_id = format!("{OPEN}{new}"));
                let from = s.stock_id.parse().ok().and_then(|k: usize| base.sheets.get(k));
                *s = Sheet { id: new, stock_id: from.map(|b| b.stock_id.clone()).unwrap_or_default() };
            }
            l.placements.iter_mut().for_each(|p| p.sheet_id = p.sheet_id.trim_start_matches(OPEN).to_string());
            self.offer(l);
        })
    }

    /// `base` yerleşimine kalan parçalardan ekler; yeni yerleşimi döndürür.
    fn fill(&mut self, base: &Layout, mine: &dyn Fn(&str) -> bool, limit: Option<u32>, step: &Step) -> Result<Layout> {
        let (job, terms) = (self.job, self.terms);
        let mut used: HashMap<&str, BTreeSet<u32>> = HashMap::new();
        for p in &base.placements {
            used.entry(&p.part_id).or_default().insert(p.copy_index);
        }
        let parts: Vec<_> = job
            .parts
            .iter()
            .filter(|p| mine(&p.id))
            .filter_map(|p| {
                let quantity = p.quantity.saturating_sub(used.get(p.id.as_str()).map_or(0, |u| u.len() as u32));
                let priority = if terms.weights.is_empty() { 1.0 } else { terms.weight(&p.id) * area(&p.geometry) / 1000.0 };
                (quantity > 0).then(|| crate::Part { quantity, priority, ..p.clone() })
            })
            .collect();
        // Bu parçaların giremeyeceği kalite bölgeleri engel sayılır.
        let grade = parts.iter().map(|p| terms.grade(&p.id)).min().unwrap_or(u8::MAX);
        let walled = |s: &Stock| -> Result<Stock> {
            let mut s = s.clone();
            s.defects.extend(terms.walls(&s.id, grade)?);
            Ok(s)
        };
        let opened = |id: &str| base.sheets.iter().filter(|s| s.stock_id == id).count() as u32;
        let mut stocks: Vec<Stock> = job
            .stocks
            .iter()
            .filter(|s| step.stocks.contains(&s.id.as_str()))
            .map(|s| Ok(Stock { count: s.count.map(|c| c.saturating_sub(opened(&s.id))).into_iter().chain(limit).min(), ..walled(s)? }))
            .collect::<Result<_>>()?;
        stocks.retain(|s| s.count != Some(0));
        let mut taken: BTreeMap<String, Vec<Polygon>> = BTreeMap::new();
        if step.open {
            let geometry: HashMap<_, _> = job.parts.iter().map(|p| (p.id.as_str(), &p.geometry)).collect();
            // Dolgu, sonradan artık olacak en büyük kalanı harcamaz.
            let keep = parts.iter().all(|p| terms.fillers.contains(&p.id)).then(|| check::measure(job, terms, base).ok()).flatten();
            for (k, sheet) in base.sheets.iter().enumerate() {
                let on: Vec<_> = base.placements.iter().filter(|p| p.sheet_id == sheet.id).collect();
                let Some(stock) = job.stocks.iter().find(|s| s.id == sheet.stock_id).filter(|_| on.iter().all(|p| mine_or_free(terms, &p.part_id, mine)))
                else {
                    continue;
                };
                let id = format!("{OPEN}{}", sheet.id);
                let mut stock = Stock { id: id.clone(), count: Some(1), ..walled(stock)? };
                if let Some(m) = keep.as_ref().filter(|m| m.last_sheet == k && stock.outline.is_empty()) {
                    stock.margins.top = stock.margins.top.max(stock.height - m.last_sheet_used_height);
                }
                stocks.push(stock);
                taken.insert(id, on.iter().filter_map(|p| Some(put(geometry.get(p.part_id.as_str())?, &p.transform))).flatten().collect());
            }
        }
        if parts.is_empty() || stocks.is_empty() {
            return Ok(base.clone());
        }
        let mode = match (step.fill, terms.weights.is_empty()) {
            (false, _) => job.mode,
            (true, true) => Mode::FillArea,
            (true, false) => Mode::FillPriority,
        };
        let own = plain(&Job { parts, stocks, mode, ..job.clone() }, terms, &taken)?;
        let seconds = step.seconds.min(self.left()).max(0.5);
        self.spent += seconds;
        let mut options = SolveOptions { seconds, seed: self.options.seed.wrapping_add(self.round.wrapping_mul(7919)), ..self.options };
        let mut best: Option<(Layout, Metrics)> = None;
        let engine: &dyn NestEngine = if self.engine.accepts(&own) { self.engine } else { &Nestbolt };
        let mut search = |options| {
            engine.solve(&own, options, &mut |l| {
                let l = merge(base, l, &used);
                if let Some(m) = self.offer(l.clone())
                    && best.as_ref().is_none_or(|b| better(&m, &b.1))
                {
                    best = Some((l, m));
                }
            })
        };
        let mut result = search(options);
        // Meşgul bilgisayarda aşamanın payı ilk yerleşime bile yetmeyebilir; parçalar açıkta kalmasın.
        if !options.repeatable && result.as_ref().is_err_and(|e| format!("{e:#}").contains("Deadline")) {
            options.seconds = (seconds * 4.0).max(5.0);
            result = search(options);
        }
        if let Err(e) = result {
            self.error.get_or_insert(e);
        }
        Ok(best.map_or_else(|| base.clone(), |b| b.0))
    }
}

/// Grup kendi plakasında kalır; grupsuz parçalar her açık plakaya girebilir.
fn mine_or_free(terms: &Terms, on: &str, mine: &dyn Fn(&str) -> bool) -> bool {
    mine(on)
        || terms.groups.is_empty()
        || terms.groups.get(on).is_some_and(|g| terms.groups.iter().any(|(id, o)| o == g && mine(id)))
        || !terms.groups.keys().any(|id| mine(id))
}

pub(crate) fn area(geometry: &[Polygon]) -> f64 {
    let ring = |r: &[[f64; 2]]| {
        let next = r.iter().cycle().skip(1);
        (r.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0).abs()
    };
    geometry.iter().map(|g| ring(&g.outer) - g.holes.iter().map(|h| ring(h)).sum::<f64>()).sum()
}

fn merge(base: &Layout, new: Layout, used: &HashMap<&str, BTreeSet<u32>>) -> Layout {
    let mut out = base.clone();
    let names: BTreeSet<_> = base.sheets.iter().map(|s| s.id.clone()).collect();
    let mut fresh = (base.sheets.len() + 1..).map(|n| format!("s{n}")).filter(|n| !names.contains(n));
    let ids: HashMap<String, String> = new
        .sheets
        .into_iter()
        .map(|s| match s.stock_id.strip_prefix(OPEN) {
            Some(id) => (s.id, id.to_string()),
            None => {
                let id = fresh.next().unwrap_or_default();
                out.sheets.push(Sheet { id: id.clone(), stock_id: s.stock_id });
                (s.id, id)
            }
        })
        .collect();
    // Aşama kendi kopyalarını sıfırdan sayar; boştaki numaralara çevrilir.
    let mut free: HashMap<String, Vec<u32>> = HashMap::new();
    for p in new.placements {
        let list = free.entry(p.part_id.clone()).or_default();
        let taken = used.get(p.part_id.as_str());
        while list.len() <= p.copy_index as usize {
            let next = list.last().map_or(0, |n| n + 1);
            list.push((next..).find(|n| taken.is_none_or(|t| !t.contains(n))).unwrap_or(next));
        }
        out.placements.push(Placement { copy_index: list[p.copy_index as usize], sheet_id: ids.get(&p.sheet_id).cloned().unwrap_or_default(), ..p });
    }
    out
}
