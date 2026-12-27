//! Desenli kumaş ve kalite bölgeli deri için kendi yerleştirmemiz.
//!
//! Çizgi ve ekose eşlemede parçanın eşleme noktası desenin aynı yerine gelmek zorundadır; genel
//! motorlar bunu bilmez. Burada plaka ince bir ızgaraya dizilir, her parça izinli konumların en
//! solundakine konur ve sıra süre boyunca iyileştirilir. Izgara her zaman dışa yuvarlanır; son
//! sözü yine gerçek geometriyle denetim söyler.
use std::{collections::BTreeMap, f64::consts::FRAC_PI_2};

use anyhow::{Result, ensure};
use nestbolt_validator::{Footprint, job::rectangle};
use serde::{Deserialize, Serialize};
use snp_host::Instant;

use crate::{
    Job, Layout, Metrics, Placement, Polygon, RigidTransform, Rotations, Sheet, SolveOptions, Stock, Terms, Units, better, check,
    saw::Dice,
    terms::{grown, put},
};

type P = [f64; 2];

/// Eşleme noktası desenden en çok bu kadar kayabilir (mm).
pub const MATCH: f64 = 0.25;

/// Kumaşın deseni: x ve y yönünde yineleme boyu ve ilk çizginin yeri. 0: o yönde desen yok.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weave {
    pub step: P,
    pub offset: P,
}

impl Weave {
    /// Nokta desenin eşleme yerinden ne kadar uzakta?
    pub fn off(&self, p: P) -> f64 {
        (0..2)
            .filter(|k| self.step[*k] > 0.0)
            .map(|k| {
                let r = (p[k] - self.offset[k]).rem_euclid(self.step[k]);
                r.min(self.step[k] - r)
            })
            .fold(0.0, f64::max)
    }
}

/// Satır satır bit eşlem; satırlar gerektikçe uzar.
#[derive(Clone, Default)]
struct Rows(Vec<Vec<u64>>);

impl Rows {
    fn set(&mut self, row: usize, from: usize, to: usize) {
        if row >= self.0.len() {
            self.0.resize(row + 1, vec![]);
        }
        let r = &mut self.0[row];
        if r.len() <= to / 64 {
            r.resize(to / 64 + 1, 0);
        }
        for (w, word) in r.iter_mut().enumerate().take(to / 64 + 1).skip(from / 64) {
            let low = if w == from / 64 { from % 64 } else { 0 };
            let high = if w == to / 64 { to % 64 } else { 63 };
            *word |= (u64::MAX >> (63 - high)) & (u64::MAX << low);
        }
    }

    /// `from..=to` içindeki son dolu hücre.
    fn last(&self, row: usize, from: usize, to: usize) -> Option<usize> {
        let r = self.0.get(row)?;
        if r.is_empty() {
            return None;
        }
        let to = to.min(r.len() * 64 - 1);
        if from > to {
            return None;
        }
        for w in (from / 64..=to / 64).rev() {
            let low = if w == from / 64 { from % 64 } else { 0 };
            let high = if w == to / 64 { to % 64 } else { 63 };
            let bits = r[w] & (u64::MAX >> (63 - high)) & (u64::MAX << low);
            if bits != 0 {
                return Some(w * 64 + 63 - bits.leading_zeros() as usize);
            }
        }
        None
    }

    /// `at`tan sonraki ilk boş hücre.
    fn free(&self, row: usize, at: usize) -> usize {
        let Some(r) = self.0.get(row) else { return at };
        let mut w = at / 64;
        let mut mask = u64::MAX << (at % 64);
        while let Some(word) = r.get(w) {
            let bits = !word & mask;
            if bits != 0 {
                return w * 64 + bits.trailing_zeros() as usize;
            }
            w += 1;
            mask = u64::MAX;
        }
        w * 64
    }
}

/// Şeklin `cell` yüksekliğindeki her bantta kapladığı aralıklar (dışa yuvarlanmış).
fn bands(shape: &[Polygon], cell: f64, low: f64) -> Vec<Vec<P>> {
    let rings: Vec<&Vec<P>> = shape.iter().flat_map(|g| std::iter::once(&g.outer).chain(&g.holes)).collect();
    let high = rings.iter().flat_map(|r| r.iter()).map(|p| p[1]).fold(f64::MIN, f64::max);
    let n = ((high - low) / cell).ceil().max(1.0) as usize;
    let edges = || rings.iter().flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)));
    let mut out: Vec<Vec<P>> = vec![vec![]; n];
    for (a, b) in edges() {
        let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
        let first = (((a[1] - low) / cell).floor().max(0.0) as usize).min(n - 1);
        let last = (((b[1] - low) / cell).floor().max(0.0) as usize).min(n - 1);
        for (k, band) in out.iter_mut().enumerate().take(last + 1).skip(first) {
            let (y0, y1) = (low + k as f64 * cell, low + (k + 1) as f64 * cell);
            let x = |y: f64| if b[1] - a[1] < 1e-12 { a[0] } else { a[0] + (b[0] - a[0]) * ((y - a[1]) / (b[1] - a[1])).clamp(0.0, 1.0) };
            let ends = if b[1] - a[1] < 1e-12 { [a[0], b[0]] } else { [x(y0.max(a[1])), x(y1.min(b[1]))] };
            band.push([ends[0].min(ends[1]), ends[0].max(ends[1])]);
        }
    }
    // Kenar geçmeyen iç bölgeler bandın alt çizgisinden okunur.
    for (k, band) in out.iter_mut().enumerate() {
        let y = low + (k as f64 + 0.5) * cell;
        let mut cross: Vec<f64> = edges().filter(|(a, b)| (a[1] > y) != (b[1] > y)).map(|(a, b)| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1])).collect();
        cross.sort_by(f64::total_cmp);
        band.extend(cross.as_chunks::<2>().0);
        band.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut joined: Vec<P> = vec![];
        for s in band.drain(..) {
            match joined.last_mut() {
                Some(l) if s[0] <= l[1] + cell => l[1] = l[1].max(s[1]),
                _ => joined.push(s),
            }
        }
        *band = joined;
    }
    out
}

/// Bir parçanın bir duruşu; koordinatlar kutusunun sol alt köşesine göredir.
struct Way {
    angle: f64,
    mirrored: bool,
    /// Parça orijininin kutu köşesine göre yeri.
    origin: P,
    size: P,
    /// Boş yer ararken bakılan aralıklar ve yerleşince kapanan, boşluk payıyla büyütülmüş aralıklar.
    body: Vec<Vec<P>>,
    wide: Vec<Vec<P>>,
    wide_low: f64,
    /// Eşleme noktası.
    point: Option<P>,
}

struct Item {
    id: String,
    ways: Vec<Way>,
    area: f64,
    grade: u8,
    filler: bool,
    group: u32,
}

struct Plate<'a> {
    stock: &'a Stock,
    used: Rows,
    /// Kalite sınırı → o parçaların giremeyeceği yerler.
    bad: BTreeMap<u8, Rows>,
    group: Option<u32>,
}

struct Cloth<'a> {
    job: &'a Job,
    terms: &'a Terms,
    cell: f64,
    items: Vec<Item>,
    grades: Vec<u8>,
    start: Instant,
    options: SolveOptions,
}

fn mark(rows: &mut Rows, bands: &[Vec<P>], at: P, cell: f64) {
    for (k, band) in bands.iter().enumerate() {
        let y = at[1] + k as f64 * cell;
        let first = (y / cell + 1e-6).floor();
        let last = ((y + cell) / cell - 1e-6).ceil() - 1.0;
        for row in first as i64..=last as i64 {
            for s in band {
                let (from, to) = (((s[0] + at[0]) / cell).floor().max(0.0), ((s[1] + at[0]) / cell).ceil());
                if row >= 0 && to >= 0.0 {
                    rows.set(row as usize, from as usize, to as usize);
                }
            }
        }
    }
}

impl<'a> Cloth<'a> {
    fn plate(&self, stock: &'a Stock) -> Result<Plate<'a>> {
        let mut base = Rows::default();
        let gap = self.terms.defect_gap(self.job);
        let close = |rows: &mut Rows, shape: Vec<Polygon>| {
            if shape.is_empty() {
                return;
            }
            let low = shape.iter().flat_map(|g| &g.outer).map(|p| p[1]).fold(f64::MAX, f64::min);
            mark(rows, &bands(&shape, self.cell, low), [0.0, low], self.cell);
        };
        for d in &stock.defects {
            close(&mut base, grown(d, gap)?);
        }
        if !stock.outline.is_empty() {
            let still = RigidTransform { translation: [0.0; 2], rotation_radians: 0.0, mirrored: false };
            let body = Footprint::from_polygons(&stock.outline, Units::Mm, still)?;
            let around = Footprint::new(&rectangle(-20.0, -20.0, stock.width + 40.0, stock.height + 40.0), Units::Mm, still)?;
            if let Some(out) = around.subtract(&body)? {
                close(&mut base, if self.job.edge_clearance > 0.0 { out.expand(self.job.edge_clearance)?.polygons()? } else { out.polygons()? });
            }
        }
        let mut bad = BTreeMap::new();
        for g in &self.grades {
            let mut rows = Rows::default();
            for z in self.terms.zones.get(&stock.id).into_iter().flatten().filter(|z| z.grade > *g) {
                close(&mut rows, grown(&z.shape, 0.02)?);
            }
            bad.insert(*g, rows);
        }
        Ok(Plate { stock, used: base, bad, group: None })
    }

    #[allow(clippy::too_many_arguments)]
    /// Kutunun köşesi `y` yüksekliğindeyken `from`dan başlayarak ilk uygun x.
    fn scan(&self, plate: &Plate, way: &Way, grade: u8, y: f64, from: f64, limit: f64, grid: Option<P>) -> Option<f64> {
        let c = self.cell;
        let bad = plate.bad.get(&grade);
        // Desende yalnız `grid` = (adım, ilk yer) konumları geçerlidir.
        let snap = |x: f64| grid.map_or(x, |[step, first]| first + ((x - first) / step - 1e-9).ceil() * step);
        let mut x = snap(from);
        'again: loop {
            if x > limit {
                return None;
            }
            for (k, band) in way.body.iter().enumerate() {
                let low = y + k as f64 * c;
                let (first, last) = ((low / c + 1e-6).floor() as usize, ((low + c) / c - 1e-6).ceil() as usize - 1);
                for row in first..=last {
                    for s in band {
                        let (a, b) = (((s[0] + x) / c + 1e-6).floor().max(0.0) as usize, ((s[1] + x) / c - 1e-6).ceil().max(1.0) as usize - 1);
                        for rows in std::iter::once(&plate.used).chain(bad) {
                            if let Some(hit) = rows.last(row, a, b.max(a)) {
                                // Aralığın solu, engelin bittiği yerin ötesine geçmeden bu satırda yer yoktur.
                                let end = rows.free(row, hit) as f64 * c - s[0];
                                x = snap(end.max(x + 1e-6));
                                continue 'again;
                            }
                        }
                    }
                }
            }
            return Some(x);
        }
    }

    /// Parçanın bu plakadaki en soldaki yeri: duruş, köşe.
    fn best(&self, plate: &Plate, item: &Item, quick: bool) -> Option<(usize, P)> {
        let (s, e) = (plate.stock, self.job.edge_clearance);
        let low = [s.margins.left + e, s.margins.bottom + e];
        let high = [s.width - s.margins.right - e, s.height - s.margins.top - e];
        let weave = self.terms.weaves.get(&s.id).copied().unwrap_or_default();
        let mut best: Option<(f64, usize, P)> = None;
        // İlk yerleşim hemen görünsün diye dik duruşlar yeter; hiçbiri sığmazsa hepsine bakılır.
        let straight = |way: &Way| (way.angle / FRAC_PI_2 - (way.angle / FRAC_PI_2).round()).abs() < 1e-6;
        let few = quick && item.ways.iter().any(straight);
        for (w, way) in item.ways.iter().enumerate().filter(|(_, way)| !few || straight(way)) {
            let room = [high[0] - way.size[0] + 1e-9, high[1] - way.size[1] + 1e-9];
            if room[0] < low[0] || room[1] < low[1] {
                continue;
            }
            // Desen varsa kutunun köşesi yalnız belli konumlara gelir.
            let grid = |k: usize| way.point.filter(|_| weave.step[k] > 0.0).map(|p| [weave.step[k], weave.offset[k] - p[k]]);
            let mut ys: Vec<f64> = match grid(1) {
                Some([step, first]) => {
                    let n = ((low[1] - first) / step - 1e-9).ceil();
                    (0..).map(|k| first + (n + f64::from(k)) * step).take_while(|y| *y <= room[1]).collect()
                }
                None => {
                    let step = self.cell * if quick { 16.0 } else { 6.0 };
                    let base = (low[1] / self.cell - 1e-9).ceil() * self.cell;
                    (0..).map(|k| base + f64::from(k) * step).take_while(|y| *y <= room[1]).chain([(room[1] / self.cell).floor() * self.cell]).collect()
                }
            };
            ys.retain(|y| *y >= low[1] - 1e-9);
            let mut offer = |x: f64, y: f64| {
                // En sola; eşitse aşağıya. Sağ kenar sayılır: uzun duran parça topu uzatmasın.
                let score = x + way.size[0] + y * 1e-3;
                if best.is_none_or(|b| score < b.0 - 1e-9) {
                    best = Some((score, w, [x, y]));
                    return true;
                }
                false
            };
            let mut top = None;
            for y in ys {
                if let Some(x) = self.scan(plate, way, item.grade, y, low[0], room[0], grid(0))
                    && offer(x, y)
                {
                    top = Some(y);
                }
            }
            if let Some(y) = top.filter(|_| grid(1).is_none() && !quick) {
                for k in 1..6 {
                    for y in [y - f64::from(k) * self.cell, y + f64::from(k) * self.cell] {
                        if y >= low[1]
                            && y <= room[1]
                            && let Some(x) = self.scan(plate, way, item.grade, y, low[0], room[0], grid(0))
                        {
                            offer(x, y);
                        }
                    }
                }
            }
        }
        match best {
            None if few && item.ways.iter().any(|w| !straight(w)) => self.best(plate, item, false),
            best => best.map(|(_, w, at)| (w, at)),
        }
    }

    fn late(&self) -> bool {
        !self.options.repeatable && self.start.elapsed().as_secs_f64() > self.options.seconds
    }

    /// Parçaları verilen sırayla yerleştirir.
    fn lay(&self, order: &[usize], blank: &[Plate<'a>], must: bool) -> Option<Layout> {
        let (job, terms) = (self.job, self.terms);
        let mut left: Vec<u32> = blank.iter().map(|p| p.stock.count.unwrap_or(u32::MAX)).collect();
        let mut plates: Vec<Plate<'a>> = vec![];
        let mut out = Layout { version: 1, units: job.units, sheets: vec![], placements: vec![] };
        let mut copies = vec![0; self.items.len()];
        let mut full = vec![vec![]; self.items.len()];
        for i in order {
            if !must && self.late() {
                return None;
            }
            let item = &self.items[*i];
            let mut at = None;
            for (k, p) in plates.iter().enumerate() {
                // Aynı parça bu plakaya az önce sığmadıysa yine sığmaz.
                if p.group == Some(item.group) && !full[*i].contains(&k) {
                    match self.best(p, item, must) {
                        Some(b) => {
                            at = Some((k, b));
                            break;
                        }
                        None => full[*i].push(k),
                    }
                }
            }
            if at.is_none() && !(item.filler && !plates.is_empty()) {
                for (s, p) in blank.iter().enumerate().filter(|(s, _)| left[*s] > 0) {
                    if let Some(b) = self.best(p, item, must) {
                        left[s] -= u32::from(left[s] != u32::MAX);
                        plates.push(Plate { stock: p.stock, used: p.used.clone(), bad: p.bad.clone(), group: Some(item.group) });
                        out.sheets.push(Sheet { id: format!("s{}", plates.len()), stock_id: p.stock.id.clone() });
                        at = Some((plates.len() - 1, b));
                        break;
                    }
                }
            }
            let Some((k, (w, corner))) = at else { continue };
            let way = &item.ways[w];
            mark(&mut plates[k].used, &way.wide, [corner[0], corner[1] + way.wide_low], self.cell);
            out.placements.push(Placement {
                part_id: item.id.clone(),
                copy_index: copies[*i],
                sheet_id: out.sheets[k].id.clone(),
                transform: RigidTransform {
                    translation: [corner[0] + way.origin[0], corner[1] + way.origin[1]],
                    rotation_radians: way.angle,
                    mirrored: way.mirrored,
                },
            });
            copies[*i] += 1;
        }
        let _ = terms;
        (!out.placements.is_empty()).then_some(out)
    }
}

fn angles(r: &Rotations) -> Vec<f64> {
    match r {
        Rotations::Free => (0..24).map(|k| f64::from(k) * 15.0).collect(),
        Rotations::Step { degrees } => (0..).map(|k| f64::from(k) * degrees.max(1.0)).take_while(|a| *a < 360.0 - 1e-9).collect(),
        Rotations::List { degrees } => degrees.clone(),
    }
}

pub fn solve(job: &Job, terms: &Terms, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
    let start = Instant::now();
    // İnce ızgara daha sıkı, kalın ızgara daha hızlıdır; kayıp en çok bir iki hücredir.
    let tall = job.stocks.iter().map(|s| s.height).fold(1.0, f64::max);
    let cell = (tall / 1500.0).clamp(0.25, 2.0);
    let mut items = vec![];
    for p in &job.parts {
        let mut ways = vec![];
        for mirrored in [false, true].into_iter().filter(|m| !m || p.allow_mirror) {
            for degrees in angles(&p.rotations) {
                let t = RigidTransform { translation: [0.0; 2], rotation_radians: degrees.to_radians(), mirrored };
                let g = put(&p.geometry, &t);
                let b = g
                    .iter()
                    .flat_map(|g| &g.outer)
                    .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
                let shift = |r: &Vec<P>| -> Vec<P> { r.iter().map(|q| [q[0] - b[0], q[1] - b[1]]).collect() };
                let g: Vec<Polygon> = g.iter().map(|g| Polygon { outer: shift(&g.outer), holes: g.holes.iter().map(shift).collect() }).collect();
                let mut wide = vec![];
                for g in &g {
                    wide.extend(grown(g, job.clearance)?);
                }
                let wide_low = wide.iter().flat_map(|g| &g.outer).map(|p| p[1]).fold(f64::MAX, f64::min);
                let point = terms.points.get(&p.id).map(|q| {
                    let dot = Polygon { outer: vec![*q], holes: vec![] };
                    let q = put(&[dot], &t)[0].outer[0];
                    [q[0] - b[0], q[1] - b[1]]
                });
                ways.push(Way {
                    angle: t.rotation_radians,
                    mirrored,
                    origin: [-b[0], -b[1]],
                    size: [b[2] - b[0], b[3] - b[1]],
                    body: bands(&g, cell, 0.0),
                    wide: bands(&wide, cell, wide_low),
                    wide_low,
                    point,
                });
            }
        }
        items.push(Item {
            id: p.id.clone(),
            ways,
            area: crate::stage::area(&p.geometry),
            grade: terms.grades.get(&p.id).copied().unwrap_or(u8::MAX),
            filler: terms.fillers.contains(&p.id),
            group: terms.groups.get(&p.id).copied().unwrap_or(u32::MAX),
        });
    }
    let mut grades: Vec<u8> = items.iter().map(|i| i.grade).collect();
    grades.sort_unstable();
    grades.dedup();
    let c = Cloth { job, terms, cell, items, grades, start, options };
    let mut stocks: Vec<&Stock> = job.stocks.iter().filter(|s| s.count != Some(0)).collect();
    stocks.sort_by(|a, b| {
        let key = |s: &Stock| (!terms.first.contains(&s.id), terms.price(&s.id) * s.width * s.height);
        key(a).0.cmp(&key(b).0).then(key(a).1.total_cmp(&key(b).1))
    });
    let blank = stocks.into_iter().map(|s| c.plate(s)).collect::<Result<Vec<_>>>()?;
    // Seçici parça önce, sonra büyük olan; dolgu en sonda.
    let mut order: Vec<usize> = job.parts.iter().enumerate().flat_map(|(i, p)| std::iter::repeat_n(i, p.quantity as usize)).collect();
    let key = |i: &usize| (c.items[*i].filler, c.items[*i].grade);
    order.sort_by(|a, b| key(a).cmp(&key(b)).then(c.items[*b].area.total_cmp(&c.items[*a].area)));
    let mut best: Option<Metrics> = None;
    let mut offer = |l: Layout, best: &mut Option<Metrics>| -> bool {
        let Ok(m) = check(job, terms, &l) else { return false };
        let new = best.as_ref().is_none_or(|b| better(&m, b));
        if new {
            *best = Some(m);
            found(l);
        }
        new
    };
    if let Some(l) = c.lay(&order, &blank, true) {
        offer(l, &mut best);
    }
    let mut dice = Dice::new(options.seed);
    let mut rounds = 0;
    while order.len() > 1 && !c.late() && (!options.repeatable || rounds < 40) {
        rounds += 1;
        let mut next = order.clone();
        // Birkaç parça sırada yer değiştirir; arada bir büyükçe bir karıştırma.
        let swaps = if dice.roll() < 0.15 { 2 + next.len() / 5 } else { 1 + (dice.roll() * 3.0) as usize };
        for _ in 0..swaps {
            let (a, b) = ((dice.roll() * next.len() as f64) as usize, (dice.roll() * next.len() as f64) as usize);
            if key(&next[a]).0 == key(&next[b]).0 {
                let v = next.remove(a);
                next.insert(b.min(next.len()), v);
            }
        }
        if next == order && rounds > 1 {
            continue;
        }
        if let Some(l) = c.lay(&next, &blank, false)
            && offer(l, &mut best)
        {
            order = next;
        }
    }
    ensure!(best.is_some(), "hiçbir parça yerleşmedi");
    Ok(())
}
