//! Çubuk, profil ve boru kesimi (tek boyut). Plakanın eni çubuğun boyudur.
//!
//! Önce sütun üretimiyle alt sınır bulunur, sonra yuvarlanan kalıplar tamamlanır. Bulunan
//! çözüm alt sınıra eşitse daha iyisinin olmadığı kanıtlanmıştır; arada fark kalan küçük işlerde
//! bütün seçenekler taranır.
use std::collections::BTreeMap;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use snp_host::Instant;

use crate::{
    Job, Layout, Placement, Sheet, SolveOptions, Terms,
    saw::{Dice, Kind, kinds},
};

/// Bir çubuk işinin sayıları; uzunluklar ortak birimde tam sayı.
#[derive(Clone, Debug, Default)]
pub struct Bars {
    /// Parça boyu + testere payı ve adet; uzundan kısaya.
    pub items: Vec<(i64, u32)>,
    pub stocks: Vec<Bar>,
    /// Bir birimin mm karşılığı.
    pub unit: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    /// Kullanılabilir boy + bir testere payı: son parçanın arkasında kesim gerekmeyebilir.
    pub room: i64,
    /// Bir çubuğun maliyeti.
    pub cost: f64,
    pub count: u32,
}

/// Aynı kesilen çubuklar: stok sırası, parça adetleri, kaç kez.
pub type Pattern = (usize, Vec<u32>, u32);

#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub patterns: Vec<Pattern>,
    pub cost: f64,
    /// Bundan ucuza kesilemeyeceği hesaplanan maliyet.
    pub bound: f64,
    /// Yerleşmeyen parça sayısı.
    pub missing: u32,
}

impl Answer {
    pub fn proven(&self) -> bool {
        self.missing == 0 && self.cost <= self.bound * (1.0 + 1e-9) + 1e-9
    }
}

/// Sınırlı sırt çantası: `room` içine sığan en değerli kalıp. `best[r]` tablosu tam sayı uzunlukta.
fn knapsack(items: &[(i64, u32)], left: &[u32], value: &[f64], room: i64) -> (f64, Vec<u32>) {
    let n = items.len();
    let mut out = vec![0u32; n];
    if room <= 0 {
        return (0.0, out);
    }
    let cap = room as usize;
    let mut best = vec![0.0f64; cap + 1];
    // Adetler ikili parçalara bölünür: 7 = 1 + 2 + 4.
    let mut bits: Vec<(usize, u32)> = vec![];
    for i in (0..n).filter(|i| value[*i] > 1e-12 && items[*i].0 <= room) {
        let mut rest = left[i].min((room / items[i].0) as u32);
        let mut k = 1;
        while rest > 0 {
            let take = k.min(rest);
            bits.push((i, take));
            rest -= take;
            k *= 2;
        }
    }
    let words = cap / 64 + 1;
    let mut took = vec![0u64; bits.len() * words];
    for (b, (i, k)) in bits.iter().enumerate() {
        let (size, gain) = (items[*i].0 as usize * *k as usize, value[*i] * f64::from(*k));
        if size > cap {
            continue;
        }
        let row = &mut took[b * words..(b + 1) * words];
        for r in (size..=cap).rev() {
            let v = best[r - size] + gain;
            if v > best[r] + 1e-12 {
                best[r] = v;
                row[r / 64] |= 1 << (r % 64);
            }
        }
    }
    let mut r = cap;
    for (b, (i, k)) in bits.iter().enumerate().rev() {
        if took[b * words + r / 64] >> (r % 64) & 1 == 1 {
            out[*i] += k;
            r -= items[*i].0 as usize * *k as usize;
        }
    }
    (best[cap], out)
}

/// Bir çubuğun kesim kalıbı: stok ve parça başına adet.
type Fill = (usize, Vec<u32>);
/// Gevşetmede kullanılan kalıp ve payı.
type Share = (usize, Vec<u32>, f64);
/// Sütun: bedel, satırlardaki katsayılar ve temsil ettiği kalıp.
type Column = (f64, Vec<(usize, f64)>, Option<Fill>);

/// Çubuk işinin doğrusal gevşetmesi: satır başına bir parça türü, sınırlı stoklar için birer satır.
struct Master {
    rows: usize,
    /// Temel matrisin tersi ve temeldeki değişkenlerin değeri.
    inverse: Vec<Vec<f64>>,
    level: Vec<f64>,
    basis: Vec<usize>,
    columns: Vec<Column>,
}

impl Master {
    fn new(need: &[f64], big: f64) -> Self {
        let rows = need.len();
        let mut m = Self { rows, inverse: vec![vec![0.0; rows]; rows], level: need.to_vec(), basis: vec![], columns: vec![] };
        for i in 0..rows {
            m.inverse[i][i] = 1.0;
            // Yapay sütun: karşılanmayan parça çok pahalıdır.
            m.basis.push(m.columns.len());
            m.columns.push((big, vec![(i, 1.0)], None));
        }
        m
    }

    fn prices(&self) -> Vec<f64> {
        let mut y = vec![0.0; self.rows];
        for (r, b) in self.basis.iter().enumerate() {
            let c = self.columns[*b].0;
            if c != 0.0 {
                y.iter_mut().zip(&self.inverse[r]).for_each(|(y, v)| *y += c * v);
            }
        }
        y
    }

    /// Sütunu temele alır; `false`: ilerlemedi.
    fn enter(&mut self, column: usize) -> bool {
        let d: Vec<f64> = (0..self.rows).map(|r| self.columns[column].1.iter().map(|(i, v)| self.inverse[r][*i] * v).sum()).collect();
        let mut out: Option<(f64, usize)> = None;
        for r in 0..self.rows {
            if d[r] > 1e-9 {
                let t = (self.level[r] / d[r]).max(0.0);
                if out.is_none_or(|(best, k)| t < best - 1e-12 || t < best + 1e-12 && self.basis[r] < self.basis[k]) {
                    out = Some((t, r));
                }
            }
        }
        let Some((t, r)) = out else { return false };
        for (k, v) in d.iter().enumerate() {
            self.level[k] = (self.level[k] - t * v).max(0.0);
        }
        self.level[r] = t;
        let pivot: Vec<f64> = self.inverse[r].iter().map(|v| v / d[r]).collect();
        for (k, row) in self.inverse.iter_mut().enumerate() {
            if k != r && d[k] != 0.0 {
                row.iter_mut().zip(&pivot).for_each(|(v, p)| *v -= d[k] * p);
            }
        }
        self.inverse[r] = pivot;
        self.basis[r] = column;
        true
    }

    fn cost(&self) -> f64 {
        self.basis.iter().zip(&self.level).map(|(b, v)| self.columns[*b].0 * v).sum()
    }
}

struct Solver<'a> {
    bars: &'a Bars,
    /// Boyu aynı olan stoklar tek fiyatla sayılabilsin diye maliyetlerin ortak adımı.
    step: f64,
    end: &'a dyn Fn() -> bool,
}

impl Solver<'_> {
    /// Kalan parçalar için alt sınır ve kesirli kalıplar.
    fn relax(&self, left: &[u32], stock: &[u32]) -> (f64, Vec<Share>, bool) {
        let b = self.bars;
        let on: Vec<usize> = (0..left.len()).filter(|i| left[*i] > 0).collect();
        // Sınırlı stok satırı "en çok n": −Σx + boşta = −n yerine boşta değişkenli Σx + s = n.
        let limited: Vec<usize> = (0..stock.len()).filter(|s| stock[*s] != u32::MAX).collect();
        let big = b.stocks.iter().map(|s| s.cost).fold(1.0, f64::max) * 1e3;
        let mut need: Vec<f64> = on.iter().map(|i| f64::from(left[*i])).collect();
        need.extend(limited.iter().map(|s| f64::from(stock[*s])));
        let mut m = Master::new(&need, big);
        for (k, _) in limited.iter().enumerate() {
            // Stok satırının yapay sütunu aslında boşta değişkenidir; bedeli yoktur.
            m.columns[on.len() + k].0 = 0.0;
        }
        for k in 0..on.len() {
            m.columns.push((0.0, vec![(k, -1.0)], None));
        }
        let surplus = m.rows;
        let mut value = vec![0.0; left.len()];
        let mut closed = false;
        for _ in 0..2000 {
            let y = m.prices();
            value.fill(0.0);
            on.iter().enumerate().for_each(|(k, i)| value[*i] = y[k].max(0.0));
            let mut best = (-1e-7, None);
            // Sınırlı stokun boşta değişkeni temelden çıktıysa geri girebilir.
            for (k, price) in y.iter().enumerate() {
                let (cost, column) = if k < on.len() { (*price, surplus + k) } else { (-price, k) };
                if cost < best.0 {
                    best = (cost, Some(column));
                }
            }
            let mut new = None;
            for (s, bar) in b.stocks.iter().enumerate().filter(|(s, _)| stock[*s] > 0) {
                let row = limited.iter().position(|l| *l == s).map(|k| on.len() + k);
                let (gain, pattern) = knapsack(&b.items, left, &value, bar.room);
                let reduced = (bar.cost - gain - row.map_or(0.0, |r| y[r])) / bar.cost.max(1e-9);
                if reduced < best.0.min(-1e-7) {
                    best = (reduced, None);
                    new = Some((s, pattern, row));
                }
            }
            let column = match (new, best.1) {
                (Some((s, pattern, row)), _) => {
                    let mut on_rows: Vec<(usize, f64)> =
                        on.iter().enumerate().filter(|(_, i)| pattern[**i] > 0).map(|(k, i)| (k, f64::from(pattern[*i]))).collect();
                    on_rows.extend(row.map(|r| (r, 1.0)));
                    m.columns.push((b.stocks[s].cost, on_rows, Some((s, pattern))));
                    m.columns.len() - 1
                }
                (None, Some(c)) => c,
                _ => {
                    closed = true;
                    break;
                }
            };
            if !m.enter(column) || (self.end)() {
                break;
            }
        }
        let use_of = m.basis.iter().zip(&m.level).filter(|(_, v)| **v > 1e-9);
        let patterns = use_of.filter_map(|(c, v)| m.columns[*c].2.clone().map(|(s, p)| (s, p, *v))).collect();
        (m.cost(), patterns, closed)
    }

    /// Maliyetler ortak adımın katıdır; sınır yukarıdaki kata yuvarlanır.
    fn up(&self, bound: f64) -> f64 {
        if self.step > 0.0 { ((bound / self.step) - 1e-6).ceil() * self.step } else { bound }
    }

    /// Kalanları tek tek en dolu çubukla bitirir. `noise` parçaların çekiciliğini oynatır.
    fn finish(&self, left: &mut [u32], stock: &mut [u32], out: &mut Vec<Pattern>, dice: &mut Dice, noise: f64) {
        let b = self.bars;
        while left.iter().any(|n| *n > 0) {
            let value: Vec<f64> = b.items.iter().map(|i| i.0 as f64 * (1.0 + noise * dice.roll())).collect();
            let mut best: Option<(f64, usize, Vec<u32>)> = None;
            for (s, bar) in b.stocks.iter().enumerate().filter(|(s, _)| stock[*s] > 0) {
                let (_, p) = knapsack(&b.items, left, &value, bar.room);
                let used: i64 = p.iter().zip(&b.items).map(|(n, i)| i64::from(*n) * i.0).sum();
                // Uzunluk başına en ucuz; kısa stok, kalan az olduğunda kendiliğinden öne geçer.
                let rate = bar.cost / used.max(1) as f64;
                if used > 0 && best.as_ref().is_none_or(|b| rate < b.0 - 1e-15) {
                    best = Some((rate, s, p));
                }
            }
            let Some((_, s, p)) = best else { return };
            let times = p.iter().zip(left.iter()).filter(|(n, _)| **n > 0).map(|(n, l)| l / n).min().unwrap_or(1).min(stock[s]);
            take(left, stock, out, s, p, times);
        }
    }

    /// Bütün seçenekleri tarar: `limit` maliyetinden ucuzu var mı? `None`: iş tarama için büyük.
    fn search(&self, left: &mut Vec<u32>, stock: &mut Vec<u32>, spent: f64, limit: f64, path: &mut Vec<Pattern>, nodes: &mut u32) -> Option<bool> {
        let b = self.bars;
        let Some(big) = left.iter().position(|n| *n > 0) else { return Some(spent < limit - 1e-9 * limit.max(1.0)) };
        *nodes += 1;
        if *nodes > 400_000 || *nodes % 256 == 0 && (self.end)() {
            return None;
        }
        let total: i64 = left.iter().zip(&b.items).map(|(n, i)| i64::from(*n) * i.0).sum();
        let rate = b.stocks.iter().enumerate().filter(|(s, _)| stock[*s] > 0).map(|(_, s)| s.cost / s.room as f64).fold(f64::INFINITY, f64::min);
        if self.up(spent + total as f64 * rate) >= limit - 1e-9 * limit.max(1.0) {
            return Some(false);
        }
        // En uzun parça bir çubukta olmak zorundadır; o çubuk şimdi seçilir.
        for s in 0..b.stocks.len() {
            if stock[s] == 0 || b.stocks[s].room < b.items[big].0 {
                continue;
            }
            let mut patterns = vec![];
            let mut p = vec![0; left.len()];
            p[big] = 1;
            maximal(&b.items, left, big, b.stocks[s].room - b.items[big].0, &mut p, &mut patterns)?;
            patterns.sort_by_key(|p| std::cmp::Reverse(p.iter().zip(&b.items).map(|(n, i)| i64::from(*n) * i.0).sum::<i64>()));
            for p in patterns {
                p.iter().zip(left.iter_mut()).for_each(|(n, l)| *l -= n);
                stock[s] -= u32::from(stock[s] != u32::MAX);
                path.push((s, p, 1));
                let hit = self.search(left, stock, spent + b.stocks[s].cost, limit, path, nodes);
                if hit != Some(false) {
                    return hit;
                }
                let (_, p, _) = path.pop()?;
                p.iter().zip(left.iter_mut()).for_each(|(n, l)| *l += n);
                stock[s] += u32::from(stock[s] != u32::MAX);
            }
        }
        Some(false)
    }
}

/// Başka parça eklenemeyen bütün kalıplar; çok fazlaysa `None`.
fn maximal(items: &[(i64, u32)], left: &[u32], from: usize, room: i64, p: &mut Vec<u32>, out: &mut Vec<Vec<u32>>) -> Option<()> {
    if from == items.len() {
        let more = (0..items.len()).any(|i| p[i] < left[i] && items[i].0 <= room);
        if !more {
            out.push(p.clone());
        }
        return (out.len() < 20_000).then_some(());
    }
    let base = p[from];
    let most = (left[from] - base).min((room / items[from].0).max(0) as u32);
    for n in (0..=most).rev() {
        p[from] = base + n;
        maximal(items, left, from + 1, room - i64::from(n) * items[from].0, p, out)?;
    }
    p[from] = base;
    Some(())
}

fn take(left: &mut [u32], stock: &mut [u32], out: &mut Vec<Pattern>, s: usize, p: Vec<u32>, times: u32) {
    if times == 0 {
        return;
    }
    p.iter().zip(left.iter_mut()).for_each(|(n, l)| *l -= n * times);
    if stock[s] != u32::MAX {
        stock[s] -= times;
    }
    match out.iter_mut().find(|o| o.0 == s && o.1 == p) {
        Some(o) => o.2 += times,
        None => out.push((s, p, times)),
    }
}

/// `found` her daha iyi çözümde çağrılır; son verilen en iyisidir.
pub fn cut(bars: &Bars, seed: u64, end: &dyn Fn() -> bool, found: &mut dyn FnMut(&Answer)) -> Answer {
    // Bütün maliyetler aynı sayının katıysa sınır o kata yuvarlanabilir.
    let step = {
        let whole: Vec<i64> = bars.stocks.iter().map(|s| (s.cost * 1000.0).round() as i64).collect();
        let exact = bars.stocks.iter().zip(&whole).all(|(s, w)| (s.cost * 1000.0 - *w as f64).abs() < 1e-6);
        if exact { whole.iter().fold(0, |a, b| gcd(a, *b)) as f64 / 1000.0 } else { 0.0 }
    };
    let s = Solver { bars, step, end };
    let left: Vec<u32> = bars.items.iter().map(|i| i.1).collect();
    let stock: Vec<u32> = bars.stocks.iter().map(|b| b.count).collect();
    let mut dice = Dice::new(seed);
    let mut best = Answer { missing: u32::MAX, ..Default::default() };
    let mut offer = |patterns: Vec<Pattern>, bound: f64, best: &mut Answer| {
        let cost: f64 = patterns.iter().map(|p| bars.stocks[p.0].cost * f64::from(p.2)).sum();
        let placed: u32 = patterns.iter().map(|p| p.1.iter().sum::<u32>() * p.2).sum();
        let missing = left.iter().sum::<u32>() - placed;
        let kept = |a: &[Pattern]| -> i64 {
            a.iter().map(|p| bars.stocks[p.0].room - p.1.iter().zip(&bars.items).map(|(n, i)| i64::from(*n) * i.0).sum::<i64>()).max().unwrap_or(0)
        };
        // Eşit maliyette en uzun tek artık, sonra daha az farklı kalıp.
        let key = |missing: u32, cost: f64| (missing, (cost * 1e6).round() as i64);
        let (new, old) = (key(missing, cost), key(best.missing, best.cost));
        let rank = |a: &[Pattern]| (std::cmp::Reverse(kept(a)), a.len());
        best.bound = best.bound.max(bound);
        if new < old || new == old && rank(&patterns) < rank(&best.patterns) {
            *best = Answer { patterns, cost, bound: best.bound, missing };
            found(best);
        }
    };
    {
        let (mut l, mut k, mut out) = (left.clone(), stock.clone(), vec![]);
        s.finish(&mut l, &mut k, &mut out, &mut dice, 0.0);
        offer(out, 0.0, &mut best);
    }
    let (bound, patterns, closed) = s.relax(&left, &stock);
    let bound = if closed { s.up(bound) } else { 0.0 };
    best.bound = bound;
    // Yuvarlama ve dalış: kesirli çözümün tam kısmı alınır, kalan için yeniden sorulur.
    let mut round = 0u32;
    let most = if best.proven() { 6 } else { 60 };
    while round < most && !end() {
        let (mut l, mut k, mut out) = (left.clone(), stock.clone(), vec![]);
        let mut now = patterns.clone();
        loop {
            now.sort_by(|a, b| b.2.total_cmp(&a.2));
            let before = l.iter().sum::<u32>();
            for (s, p, x) in &now {
                let most = p.iter().zip(&l).filter(|(n, _)| **n > 0).map(|(n, l)| l / n).min().unwrap_or(0).min(k[*s]);
                take(&mut l, &mut k, &mut out, *s, p.clone(), (x.floor() as u32).min(most));
            }
            if l.iter().sum::<u32>() == before {
                // Tam kısım kalmadı: en dolgun kesirli kalıp bir kez alınır. Farklı turlar farklı kalıp dener.
                let i = if round == 0 { 0 } else { (dice.roll().powi(2) * now.len() as f64) as usize };
                let Some((s, p, _)) = now.get(i) else { break };
                let fits = k[*s] > 0 && p.iter().zip(&l).all(|(n, l)| n <= l);
                if !fits {
                    break;
                }
                take(&mut l, &mut k, &mut out, *s, p.clone(), 1);
            }
            if l.iter().all(|n| *n == 0) || end() {
                break;
            }
            now = s.relax(&l, &k).1;
        }
        s.finish(&mut l, &mut k, &mut out, &mut dice, if round < 2 { 0.0 } else { 0.3 });
        offer(out, bound, &mut best);
        round += 1;
        if best.proven() && round >= 6 {
            break;
        }
    }
    if !best.proven() && best.missing == 0 && !end() {
        let mut nodes = 0;
        loop {
            let (mut l, mut k, mut path) = (left.clone(), stock.clone(), vec![]);
            match s.search(&mut l, &mut k, 0.0, best.cost, &mut path, &mut nodes) {
                Some(true) => {
                    let mut out: Vec<Pattern> = vec![];
                    for (s, p, _) in path {
                        match out.iter_mut().find(|o| o.0 == s && o.1 == p) {
                            Some(o) => o.2 += 1,
                            None => out.push((s, p, 1)),
                        }
                    }
                    offer(out, bound, &mut best);
                }
                Some(false) => {
                    best.bound = best.cost;
                    found(&best);
                    break;
                }
                None => break,
            }
        }
    }
    best
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// Çubuk işinin sonucu hakkında arayüzde yazılan: kanıtlı mı, değilse en az ne kadar gerekir.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Proof {
    pub proven: bool,
    /// Kullanılan boyun alt sınırı (mm), fiyatlar farklıysa göreli maliyetle.
    pub bound: f64,
}

/// Tamsayı ölçüler, kullanılan stokların sırası ve her satırın (parça, yön) karşılığı.
type Table = (Bars, Vec<usize>, Vec<(usize, usize)>);

fn table(job: &Job, terms: &Terms, kinds: &[Kind]) -> Result<Table> {
    let up = |v: f64| (v * 100.0 - 1e-4).ceil() as i64;
    let down = |v: f64| (v * 100.0 + 1e-4).floor() as i64;
    let kerf = up(job.clearance);
    let room = |s: &crate::Stock| s.width - s.margins.left - s.margins.right - 2.0 * job.edge_clearance;
    let height = |s: &crate::Stock| s.height - s.margins.bottom - s.margins.top;
    let tall = job.stocks.iter().map(height).fold(f64::INFINITY, f64::min);
    // Parça çubuğa uzun kenarı boyunca girer.
    let mut items: Vec<(i64, u32, usize, usize)> = vec![];
    for (i, k) in kinds.iter().enumerate() {
        let way = (0..k.ways.len()).filter(|w| k.ways[*w].0[1] <= tall + 1e-6).max_by(|a, b| k.ways[*a].0[0].total_cmp(&k.ways[*b].0[0]));
        let way = way.ok_or_else(|| anyhow::anyhow!("parça profile sığmıyor: {}", k.id))?;
        items.push((up(k.ways[way].0[0]) + kerf, k.count, i, way));
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.0));
    let stocks: Vec<usize> = (0..job.stocks.len()).filter(|s| job.stocks[*s].count != Some(0) && room(&job.stocks[*s]) > 0.0).collect();
    let mut unit = kerf;
    items.iter().for_each(|i| unit = gcd(unit, i.0));
    stocks.iter().for_each(|s| unit = gcd(unit, down(room(&job.stocks[*s])) + kerf));
    // Çok ince birim tabloyu büyütür; o zaman parça yukarı, çubuk aşağı yuvarlanır.
    let longest = stocks.iter().map(|s| down(room(&job.stocks[*s])) + kerf).max().unwrap_or(0);
    unit = unit.max(1);
    while longest / unit > 150_000 {
        unit += 1;
    }
    let bars = Bars {
        items: items.iter().map(|i| ((i.0 + unit - 1) / unit, i.1)).collect(),
        stocks: stocks
            .iter()
            .map(|s| {
                let x = &job.stocks[*s];
                Bar { room: (down(room(x)) + kerf) / unit, cost: x.width * terms.price(&x.id), count: x.count.unwrap_or(u32::MAX) }
            })
            .collect(),
        unit: unit as f64 / 100.0,
    };
    ensure!(!bars.stocks.is_empty(), "uygun çubuk yok");
    Ok((bars, stocks, items.into_iter().map(|i| (i.2, i.3)).collect()))
}

/// "Önce artık" kuralı: boş kalan artığa, en az dolu yeni çubuklardan parça taşınır. Yeni çubuk sayısı artmaz.
fn settled(bars: &Bars, first: &[bool], a: &Answer) -> Answer {
    let mut free: Vec<(usize, u32)> = (0..first.len())
        .filter(|s| first[*s])
        .map(|s| (s, bars.stocks[s].count - a.patterns.iter().filter(|p| p.0 == s).map(|p| p.2).sum::<u32>().min(bars.stocks[s].count)))
        .collect();
    if free.iter().all(|f| f.1 == 0) || a.patterns.iter().all(|p| first[p.0]) {
        return a.clone();
    }
    free.sort_by_key(|f| std::cmp::Reverse(bars.stocks[f.0].room));
    let used = |p: &[u32]| p.iter().zip(&bars.items).map(|(n, i)| i64::from(*n) * i.0).sum::<i64>();
    let (old, new): (Vec<Pattern>, Vec<Pattern>) = a.patterns.iter().cloned().partition(|p| first[p.0]);
    let mut new: Vec<(usize, Vec<u32>)> = new.into_iter().flat_map(|(s, p, n)| std::iter::repeat_n((s, p), n as usize)).collect();
    let mut out = old;
    let long: Vec<f64> = bars.items.iter().map(|i| i.0 as f64).collect();
    let mut add = |s: usize, p: Vec<u32>| match out.iter_mut().find(|o| o.0 == s && o.1 == p) {
        Some(o) => o.2 += 1,
        None => out.push((s, p, 1)),
    };
    for (s, count) in free {
        for _ in 0..count {
            new.sort_by_key(|b| used(&b.1));
            let left: Vec<u32> = (0..bars.items.len()).map(|i| new.iter().map(|b| b.1[i]).sum()).collect();
            let (_, pattern) = knapsack(&bars.items, &left, &long, bars.stocks[s].room);
            if used(&pattern) == 0 {
                break;
            }
            for (i, n) in pattern.iter().enumerate() {
                let mut rest = *n;
                for b in &mut new {
                    let k = b.1[i].min(rest);
                    b.1[i] -= k;
                    rest -= k;
                }
            }
            new.retain(|b| b.1.iter().any(|n| *n > 0));
            add(s, pattern);
        }
    }
    new.into_iter().for_each(|(s, p)| add(s, p));
    Answer { patterns: out, ..a.clone() }
}

pub fn solve(job: &Job, terms: &Terms, options: SolveOptions, found: &mut dyn FnMut(Layout), proof: &mut dyn FnMut(Proof)) -> Result<()> {
    let kinds = kinds(job, terms);
    let mut groups: BTreeMap<u32, Vec<&Kind>> = BTreeMap::new();
    kinds.iter().for_each(|k| groups.entry(terms.groups.get(&k.id).copied().unwrap_or(u32::MAX)).or_default().push(k));
    let start = Instant::now();
    let end = || !options.repeatable && start.elapsed().as_secs_f64() > options.seconds;
    let (bars, stocks, order) = table(job, terms, &kinds)?;
    let kerf = job.clearance;
    let show = |a: &Answer| {
        let mut layout = Layout { version: 1, units: job.units, sheets: vec![], placements: vec![] };
        let mut copies = vec![0u32; kinds.len()];
        // Dolu çubuk önce, artığı en uzun olan en sonda.
        let used = |p: &Pattern| p.1.iter().zip(&bars.items).map(|(n, i)| i64::from(*n) * i.0).sum::<i64>();
        let mut list: Vec<&Pattern> = a.patterns.iter().collect();
        list.sort_by_key(|p| (bars.stocks[p.0].room - used(p), std::cmp::Reverse(p.2)));
        for (s, p, times) in list {
            let stock = &job.stocks[stocks[*s]];
            for _ in 0..*times {
                let id = format!("s{}", layout.sheets.len() + 1);
                let mut x = stock.margins.left + job.edge_clearance;
                for (n, (i, way)) in p.iter().zip(&order) {
                    for _ in 0..*n {
                        let transform = kinds[*i].place(*way, [x, stock.margins.bottom]);
                        layout.placements.push(Placement { part_id: kinds[*i].id.clone(), copy_index: copies[*i], sheet_id: id.clone(), transform });
                        copies[*i] += 1;
                        x += kinds[*i].ways[*way].0[0] + kerf;
                    }
                }
                layout.sheets.push(Sheet { id, stock_id: stock.id.clone() });
            }
        }
        layout
    };
    if groups.len() > 1 {
        // Gruplar ayrı çubuklarda: küçük işlere bölünür, sonuçlar arka arkaya eklenir.
        return staged(job, terms, options, &groups, found, proof);
    }
    let first: Vec<bool> = stocks.iter().map(|s| terms.first.contains(&job.stocks[*s].id)).collect();
    if first.contains(&true) {
        // Her zaman kurala uyan bir başlangıç: önce artıklar doldurulur.
        staged(job, terms, SolveOptions { seconds: options.seconds / 4.0, ..options }, &groups, found, proof)?;
    }
    let answer = cut(&bars, options.seed, &end, &mut |a| {
        if a.patterns.is_empty() {
            return;
        }
        found(show(&settled(&bars, &first, a)));
    });
    ensure!(!answer.patterns.is_empty(), "hiçbir parça çubuğa sığmadı");
    proof(Proof { proven: answer.proven(), bound: answer.bound });
    Ok(())
}

/// Grupları ve artıkları sırayla çözer.
fn staged(
    job: &Job,
    terms: &Terms,
    options: SolveOptions,
    groups: &BTreeMap<u32, Vec<&Kind>>,
    found: &mut dyn FnMut(Layout),
    proof: &mut dyn FnMut(Proof),
) -> Result<()> {
    let mut whole = Layout { version: 1, units: job.units, sheets: vec![], placements: vec![] };
    let mut error = None;
    for on in groups.values() {
        for first in [true, false] {
            let stocks: Vec<_> = job
                .stocks
                .iter()
                .filter(|s| terms.first.contains(&s.id) == first)
                .map(|s| {
                    let used = whole.sheets.iter().filter(|x| x.stock_id == s.id).count() as u32;
                    crate::Stock { count: s.count.map(|c| c.saturating_sub(used)), ..s.clone() }
                })
                .filter(|s| s.count != Some(0))
                .collect();
            let parts: Vec<_> = job
                .parts
                .iter()
                .filter(|p| on.iter().any(|k| k.id == p.id))
                .map(|p| {
                    let done = whole.placements.iter().filter(|x| x.part_id == p.id).count() as u32;
                    crate::Part { quantity: p.quantity - done, ..p.clone() }
                })
                .filter(|p| p.quantity > 0)
                .collect();
            if stocks.is_empty() || parts.is_empty() {
                continue;
            }
            let own = Job { parts, stocks, ..job.clone() };
            let plain = Terms { first: Default::default(), groups: Default::default(), ..terms.clone() };
            let mut last = None;
            let share = SolveOptions { seconds: options.seconds / (2 * groups.len()) as f64, ..options };
            if let Err(e) = solve(&own, &plain, share, &mut |l| last = Some(l), &mut |_| {}) {
                error.get_or_insert(e);
            }
            let Some(l) = last else { continue };
            let mut names = BTreeMap::new();
            for s in l.sheets {
                let id = format!("s{}", whole.sheets.len() + 1);
                names.insert(s.id, id.clone());
                whole.sheets.push(Sheet { id, stock_id: s.stock_id });
            }
            let done: BTreeMap<String, u32> = whole.placements.iter().fold(BTreeMap::new(), |mut m, p| {
                *m.entry(p.part_id.clone()).or_default() += 1;
                m
            });
            for p in l.placements {
                let copy_index = p.copy_index + done.get(&p.part_id).copied().unwrap_or(0);
                whole.placements.push(Placement { copy_index, sheet_id: names[&p.sheet_id].clone(), ..p });
            }
        }
    }
    match error {
        Some(e) if whole.sheets.is_empty() => Err(e),
        _ => {
            found(whole);
            proof(Proof::default());
            Ok(())
        }
    }
}
