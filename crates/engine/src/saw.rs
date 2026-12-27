//! Giyotin kesim: panel testeresi ve makas plakayı yalnız uçtan uca keser.
//!
//! Kesim planı motordan alınmaz, yerleşimden yeniden çıkarılır ([`plan`]). Böylece hangi motor
//! bulursa bulsun, plakayı gerçekten uçtan uca kesimlerle ayıran bir sıra yoksa yerleşim
//! denetimden geçmez; ekrandaki ve kâğıttaki kesim sırası da aynı hesaptan gelir.
use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use snp_host::Instant;

use crate::{Job, Layout, Part, Placement, RigidTransform, Rotations, Sheet, SolveOptions, Stock, Terms, check::turn_allowed, terms::put};

/// Koordinat payı (mm).
const EPS: f64 = 1e-3;

/// İlk kesimin yönü. Boy, plakanın x ölçüsüdür.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum First {
    #[default]
    Any,
    /// Kesim plakanın boyunca gider, şeritler enine sıralanır.
    Length,
    /// Kesim plakanın eninde gider.
    Width,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saw {
    /// Yön değiştirme sayısı; 0 sınırsız. Tek parçanın son kırpma kesimi sayılmaz.
    pub stages: u8,
    pub first: First,
    /// İlk kesimde çıkan şeridin en küçük genişliği.
    pub strip: f64,
    /// Aynı plaka sayısında daha az kesimli plan yeğlenir.
    pub few: bool,
}

impl Default for Saw {
    fn default() -> Self {
        Self { stages: 3, first: First::Any, strip: 0.0, few: false }
    }
}

/// Bir testere kesimi: `axis` 0 ise x = `at` doğrusu boyunca, 1 ise y = `at` doğrusu boyunca.
/// Bıçağın yediği malzeme `at` ile `at + bıçak payı` arasındadır.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    /// 0 kenar tıraşı, 1 ilk kesimler…
    pub stage: u8,
    pub axis: u8,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

/// Bir plakanın kesim sırası.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Plan {
    pub cuts: Vec<Cut>,
    /// Parçaların çıkış sırası (`layout.placements` sırası).
    pub parts: Vec<usize>,
    /// Kesimle ayrılan boş dikdörtgenler: x, y, en, boy.
    pub rests: Vec<[f64; 4]>,
    pub stages: u8,
    /// Kesilen toplam uzunluk.
    pub length: f64,
}

#[derive(Clone, Copy)]
struct Item {
    index: usize,
    low: [f64; 2],
    high: [f64; 2],
}

/// Parçaların konabileceği dikdörtgen.
fn usable(job: &Job, s: &Stock) -> [f64; 4] {
    let (m, e) = (s.margins, job.edge_clearance);
    [m.left + e, m.bottom + e, s.width - m.right - e, s.height - m.top - e]
}

fn bounds(part: &Part, t: &RigidTransform) -> ([f64; 2], [f64; 2]) {
    let mut b = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in put(&part.geometry, t).iter().flat_map(|g| &g.outer) {
        for k in 0..2 {
            b.0[k] = b.0[k].min(q[k]);
            b.1[k] = b.1[k].max(q[k]);
        }
    }
    b
}

struct Splitter<'a> {
    saw: &'a Saw,
    kerf: f64,
    plan: Plan,
}

impl Splitter<'_> {
    fn cut(&mut self, stage: u8, axis: usize, at: f64, r: [f64; 4]) {
        let (from, to) = (r[1 - axis], r[3 - axis]);
        self.plan.cuts.push(Cut { stage, axis: axis as u8, at, from, to });
        self.plan.length += to - from;
        self.plan.stages = self.plan.stages.max(stage);
    }

    fn rest(&mut self, r: [f64; 4], axis: usize, from: f64, to: f64) {
        if to - from > EPS {
            let mut q = r;
            (q[axis], q[axis + 2]) = (from, to);
            self.plan.rests.push([q[0], q[1], q[2] - q[0], q[3] - q[1]]);
        }
    }

    /// `r` panelini `axis` yönünde ayrılabildiği kadar ayırır, her dilimi öteki yönde sürdürür.
    fn split(&mut self, r: [f64; 4], items: &mut [Item], axis: usize, stage: u8, idle: bool) -> Result<()> {
        items.sort_by(|a, b| a.low[axis].total_cmp(&b.low[axis]));
        let mut spans: Vec<(f64, f64, usize, usize)> = vec![];
        for (i, q) in items.iter().enumerate() {
            match spans.last_mut() {
                Some(s) if q.low[axis] < s.1 + self.kerf.max(0.0) - EPS => {
                    s.1 = s.1.max(q.high[axis]);
                    s.3 = i + 1;
                }
                _ => spans.push((q.low[axis], q.high[axis], i, i + 1)),
            }
        }
        // Sıfır bıçak payında yan yana duran parçalar da kesimle ayrılır; üst üste binenler ayrılmaz.
        let (lead, trail) = (spans[0].0 - r[axis] > EPS, r[axis + 2] - spans[spans.len() - 1].1 > EPS);
        if spans.len() == 1 && !lead && !trail {
            let one = items.len() == 1 && (items[0].low[1 - axis] - r[1 - axis]).abs() <= EPS && (items[0].high[1 - axis] - r[3 - axis]).abs() <= EPS;
            if one {
                self.plan.parts.push(items[0].index);
                return Ok(());
            }
            ensure!(!idle, "plaka uçtan uca kesimlerle ayrılmıyor (x {:.1}, y {:.1})", r[0], r[1]);
            return self.split(r, items, 1 - axis, stage, true);
        }
        let stage = stage + 1;
        // Tek parçayı ölçüsüne getiren son kesim kademe sayılmaz.
        let limit = u8::from(items.len() == 1) + self.saw.stages;
        ensure!(self.saw.stages == 0 || stage <= limit, "kesim {} kademeyi aşıyor", self.saw.stages);
        if stage == 1 && self.saw.strip > 0.0 {
            // Dar parça, yanındaki fireyle veya komşusuyla birlikte yeterince geniş bir şerit olarak ayrılır.
            let least = self.saw.strip - EPS;
            let mut wide: Vec<(f64, f64, usize, usize)> = vec![];
            for (i, s) in spans.iter().enumerate() {
                match wide.last_mut() {
                    Some(l) if l.1 - l.0 < least => (l.1, l.3) = (s.1, s.3),
                    _ => wide.push(*s),
                }
                let room = spans.get(i + 1).map_or(r[axis + 2], |n| n.0 - self.kerf);
                if let Some(l) = wide.last_mut().filter(|l| l.0 + self.saw.strip <= room + EPS) {
                    l.1 = l.1.max((l.0 + self.saw.strip).min(room));
                }
            }
            if let [.., a, b] = &mut wide[..]
                && b.1 - b.0 < least
            {
                (a.1, a.3) = (b.1, b.3);
                wide.pop();
            }
            spans = wide;
            let s = spans[spans.len() - 1];
            ensure!(s.1 - s.0 >= least, "şerit en küçük genişlikten dar ({:.1} mm)", s.1 - s.0);
        }
        let trail = r[axis + 2] - spans[spans.len() - 1].1 > EPS;
        if lead {
            let at = (spans[0].0 - self.kerf).max(r[axis]);
            self.cut(stage, axis, at, r);
            self.rest(r, axis, r[axis], at);
        }
        for (i, s) in spans.iter().enumerate() {
            let next = spans.get(i + 1).map(|n| n.0);
            if next.is_none() && !trail {
                break;
            }
            self.cut(stage, axis, s.1, r);
            match next {
                Some(n) if n - s.1 > self.kerf + EPS => {
                    let at = (n - self.kerf).max(s.1 + self.kerf);
                    self.cut(stage, axis, at, r);
                    self.rest(r, axis, s.1 + self.kerf, at);
                }
                Some(_) => {}
                None => self.rest(r, axis, s.1 + self.kerf, r[axis + 2]),
            }
        }
        for (a, b, from, to) in spans {
            let mut q = r;
            (q[axis], q[axis + 2]) = (a, b);
            self.split(q, &mut items[from..to], 1 - axis, stage, false)?;
        }
        Ok(())
    }
}

/// Plakayı uçtan uca kesimlerle ayıran sıralar, en az kademeli ve en az kesimli önde.
fn split(job: &Job, saw: &Saw, stock: &Stock, items: &mut [Item]) -> Result<Vec<Plan>> {
    ensure!(stock.outline.is_empty(), "düzensiz plaka testerede kesilmez");
    ensure!(!items.is_empty(), "plaka boş");
    let r = usable(job, stock);
    let axes: &[usize] = match saw.first {
        First::Any => &[0, 1],
        First::Width => &[0],
        First::Length => &[1],
    };
    let mut out: Vec<Plan> = vec![];
    let mut error = None;
    for axis in axes {
        let mut s = Splitter { saw, kerf: job.clearance, plan: Plan::default() };
        // Kenar tıraşı: tıraş payı olan her kenardan bir kesim.
        for (k, on) in [(0, r[0]), (1, r[1]), (2, stock.width - r[2]), (3, stock.height - r[3])] {
            if on > EPS {
                let at = if k < 2 { (r[k] - job.clearance).max(0.0) } else { r[k] };
                s.cut(0, k % 2, at, [0.0, 0.0, stock.width, stock.height]);
            }
        }
        // İlk yönde hiç kesim yoksa istenen yön zaten bozulmaz: o plaka öteki yönde başlar.
        match s.split(r, items, *axis, 0, false) {
            Ok(()) => out.push(s.plan),
            Err(e) => error = Some(e),
        }
    }
    out.sort_by(|a, b| (a.stages, a.cuts.len()).cmp(&(b.stages, b.cuts.len())).then(a.length.total_cmp(&b.length)));
    match error {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok(out),
    }
}

/// Her plakanın kesim sırası. Uçtan uca kesilemeyen plaka veya istenen sırayla çıkmayan parça hatadır.
pub fn plans(job: &Job, terms: &Terms, saw: &Saw, layout: &Layout) -> Result<Vec<Plan>> {
    let parts: HashMap<_, _> = job.parts.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut on: HashMap<&str, Vec<Item>> = HashMap::new();
    for (index, p) in layout.placements.iter().enumerate() {
        let (low, high) = bounds(parts.get(p.part_id.as_str()).context("parça yok")?, &p.transform);
        on.entry(&p.sheet_id).or_default().push(Item { index, low, high });
    }
    let mut out = vec![];
    let mut last: HashMap<u32, u32> = HashMap::new();
    for s in &layout.sheets {
        let stock = job.stocks.iter().find(|x| x.id == s.stock_id).context("plaka ölçüsü yok")?;
        let ways = split(job, saw, stock, on.get_mut(s.id.as_str()).context("boş plaka")?).with_context(|| format!("plaka {}", s.id))?;
        // Yığın sırasını bozmayan ilk plan alınır.
        let next = ways.into_iter().find_map(|plan| {
            let mut now = last.clone();
            let ordered =
                plan.parts.iter().filter_map(|i| terms.stacks.get(&layout.placements[*i].part_id)).all(|(s, r)| now.insert(*s, *r).is_none_or(|o| o <= *r));
            ordered.then_some((plan, now))
        });
        let (plan, now) = next.with_context(|| format!("plaka {}: parçalar liste sırasıyla çıkmıyor", s.id))?;
        last = now;
        out.push(plan);
    }
    Ok(out)
}

// ---------------------------------------------------------------- arama

/// Tekrarlanabilir rastgele sayılar.
pub(crate) struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2545_f491_4f6c_dd1d)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// 0 ile 1 arasında.
    pub fn roll(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub(crate) struct Kind {
    pub id: String,
    /// Plakada duruş: en, boy, açı (radyan).
    pub ways: Vec<([f64; 2], f64)>,
    pub count: u32,
    area: f64,
    filler: bool,
    weight: f64,
    stack: Option<(u32, u32)>,
    group: u32,
    /// Döndürülmemiş kutunun sol alt köşesi ve ölçüsü.
    at: [f64; 2],
    size: [f64; 2],
}

impl Kind {
    /// Stok yetmediğinde hangi parçanın öne geçeceğini belirleyen değer.
    pub fn worth(&self) -> f64 {
        self.area * self.weight
    }

    /// Kutusu `low` köşesine gelen yerleşim.
    pub fn place(&self, way: usize, low: [f64; 2]) -> RigidTransform {
        let angle = self.ways[way].1;
        let (sin, cos) = angle.sin_cos();
        let corner = |x: f64, y: f64| [x * cos - y * sin, x * sin + y * cos];
        let ([x, y], [w, h]) = (self.at, self.size);
        let c = [corner(x, y), corner(x + w, y), corner(x + w, y + h), corner(x, y + h)];
        let min = |k: usize| c.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
        RigidTransform { translation: [low[0] - min(0), low[1] - min(1)], rotation_radians: angle, mirrored: false }
    }
}

/// Dikdörtgen sayılan parçalar; izinli dik açılarıyla.
pub(crate) fn kinds(job: &Job, terms: &Terms) -> Vec<Kind> {
    use std::f64::consts::{FRAC_PI_2, PI};
    job.parts
        .iter()
        .map(|p| {
            let still = RigidTransform { translation: [0.0; 2], rotation_radians: 0.0, mirrored: false };
            let (low, high) = bounds(p, &still);
            let size = [high[0] - low[0], high[1] - low[1]];
            let free = |a: f64| matches!(p.rotations, Rotations::Free) || turn_allowed(&p.rotations, a);
            let mut ways = vec![];
            if let Some(a) = [0.0, PI].into_iter().find(|a| free(*a)) {
                ways.push((size, a));
            }
            let square = (size[0] - size[1]).abs() < 1e-9 && !ways.is_empty();
            if let Some(a) = [FRAC_PI_2, 3.0 * FRAC_PI_2].into_iter().find(|a| free(*a)).filter(|_| !square) {
                ways.push(([size[1], size[0]], a));
            }
            Kind {
                id: p.id.clone(),
                ways,
                count: p.quantity,
                area: size[0] * size[1],
                filler: terms.fillers.contains(&p.id),
                weight: terms.weight(&p.id),
                stack: terms.stacks.get(&p.id).copied(),
                group: terms.groups.get(&p.id).copied().unwrap_or(u32::MAX),
                at: low,
                size,
            }
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Panel {
    low: [f64; 2],
    size: [f64; 2],
    axis: usize,
    stage: u8,
}

/// Plakadaki bir parça: tür, duruş, sol alt köşe.
type Put = (usize, usize, [f64; 2]);

/// Bir plakayı doldurma denemesinin rastgele seçilen huyu.
struct Mood {
    axis: usize,
    fit: f64,
    size: f64,
    noise: f64,
}

struct Search<'a> {
    job: &'a Job,
    terms: &'a Terms,
    saw: Saw,
    kinds: Vec<Kind>,
    /// Parçanın zorluğu: verimsiz plakaya düşenin değeri bir sonraki turda artar.
    value: Vec<f64>,
    dice: Dice,
}

impl Search<'_> {
    /// Kusurlar, istenen payla büyütülmüş kutular olarak.
    fn bad(&self, s: &Stock) -> Vec<[f64; 4]> {
        let g = self.terms.defect_gap(self.job);
        s.defects
            .iter()
            .map(|d| d.outer.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]))
            .map(|b| [b[0] - g, b[1] - g, b[2] + g, b[3] + g])
            .collect()
    }

    /// Paneli hep en içtekinden doldurur; böylece koyma sırası parçaların çıkış sırasıdır.
    fn fill(&mut self, r: [f64; 4], bad: &[[f64; 4]], left: &[u32], group: u32, mood: &Mood) -> Vec<Put> {
        let kerf = self.job.clearance;
        let stages = if self.saw.stages == 0 { u8::MAX - 2 } else { self.saw.stages };
        let mut left = left.to_vec();
        let mut out: Vec<Put> = vec![];
        let mut open = vec![Panel { low: [r[0], r[1]], size: [r[2] - r[0], r[3] - r[1]], axis: mood.axis, stage: 1 }];
        let largest = self.kinds.iter().zip(&left).filter(|(_, n)| **n > 0).map(|(k, _)| k.area).fold(1.0, f64::max);
        let noise: Vec<f64> = self.kinds.iter().map(|_| 1.0 + mood.noise * (self.dice.roll() - 0.5)).collect();
        while let Some(p) = open.pop() {
            let (a, c) = (p.axis, 1 - p.axis);
            // İstif sırası: her yığından yalnız sıradaki parça alınabilir.
            let mut heads: BTreeMap<u32, u32> = BTreeMap::new();
            for (k, n) in self.kinds.iter().zip(&left).filter(|(_, n)| **n > 0) {
                if let Some((s, rank)) = k.stack.filter(|_| *n > 0) {
                    heads.entry(s).and_modify(|x| *x = (*x).min(rank)).or_insert(rank);
                }
            }
            let mut best: Option<(f64, usize, usize)> = None;
            for (i, k) in self.kinds.iter().enumerate() {
                if left[i] == 0 || k.group != group || k.stack.is_some_and(|(s, rank)| heads[&s] != rank) {
                    continue;
                }
                for (w, (size, _)) in k.ways.iter().enumerate() {
                    if size[a] > p.size[a] + EPS || size[c] > p.size[c] + EPS || p.stage == 1 && size[a] < self.saw.strip - EPS {
                        continue;
                    }
                    let q = [p.low[0], p.low[1], p.low[0] + size[0], p.low[1] + size[1]];
                    if bad.iter().any(|d| q[0] < d[2] && d[0] < q[2] && q[1] < d[3] && d[1] < q[3]) {
                        continue;
                    }
                    // İlk kademede şeridi büyük parça belirler; içeride şeridin enini dolduran yeğdir.
                    let fit = if p.stage == 1 { 1.0 } else { (size[c] / p.size[c]).min(1.0).powf(mood.fit) };
                    let score = fit * (k.area / largest).powf(mood.size) * self.value[i] * noise[i] * if k.filler { 1e-9 } else { k.weight };
                    if best.is_none_or(|b| score > b.0) {
                        best = Some((score, i, w));
                    }
                }
            }
            let Some((_, i, w)) = best else {
                // Köşedeki kusur paneli tümden boşa çıkarmasın: kusurlu dilim kesilip atılır.
                let end = [p.low[0] + p.size[0], p.low[1] + p.size[1]];
                let hit =
                    bad.iter().filter(|d| d[0] < end[0] && d[2] > p.low[0] && d[1] < end[1] && d[3] > p.low[1]).map(|d| d[a + 2]).fold(f64::MAX, f64::min);
                if hit + kerf < end[a] {
                    let mut q = p;
                    let from = hit.max(p.low[a] + kerf);
                    q.low[a] = from;
                    q.size[a] = end[a] - from;
                    open.push(q);
                }
                continue;
            };
            let size = self.kinds[i].ways[w].0;
            left[i] -= 1;
            out.push((i, w, p.low));
            let rest = |k: usize| p.size[k] - size[k] - kerf;
            if rest(a) > EPS {
                let mut q = p;
                q.low[a] += size[a] + kerf;
                q.size[a] = rest(a);
                open.push(q);
            }
            if rest(c) > EPS && p.stage < stages {
                let mut q = Panel { axis: c, stage: p.stage + 1, ..p };
                q.low[c] += size[c] + kerf;
                q.size[c] = rest(c);
                q.size[a] = size[a];
                open.push(q);
            }
        }
        out
    }

    fn worth(&self, on: &[Put]) -> f64 {
        on.iter().map(|(i, ..)| self.kinds[*i].area * self.value[*i] * if self.kinds[*i].filler { 1e-6 } else { self.kinds[*i].weight }).sum()
    }

    fn mood(&mut self) -> Mood {
        let axis = match self.saw.first {
            First::Any if self.dice.roll() < 0.5 => 0,
            First::Any | First::Length => 1,
            First::Width => 0,
        };
        Mood { axis, fit: 0.5 + 9.5 * self.dice.roll(), size: 1.6 * self.dice.roll(), noise: self.dice.roll().powi(2) }
    }

    /// Bütün işi bir kez baştan sona plakalara dağıtır.
    fn round(&mut self, tries: usize, end: &dyn Fn() -> bool) -> (Vec<Sheet>, Vec<(usize, Put)>) {
        let (job, terms) = (self.job, self.terms);
        let mut left: Vec<u32> = self.kinds.iter().map(|k| k.count).collect();
        let mut stock: Vec<u32> = job.stocks.iter().map(|s| s.count.unwrap_or(u32::MAX)).collect();
        let (mut sheets, mut puts): (Vec<Sheet>, Vec<(usize, Put)>) = (vec![], vec![]);
        let mut groups: Vec<u32> = self.kinds.iter().map(|k| k.group).collect();
        groups.sort_unstable();
        groups.dedup();
        for group in groups {
            loop {
                let waits = |s: &Self, left: &[u32]| s.kinds.iter().zip(left).any(|(k, n)| *n > 0 && !k.filler && k.group == group);
                if !waits(self, &left) && !(sheets.is_empty() && left.iter().any(|n| *n > 0)) {
                    break;
                }
                // Artık varken yeni plakaya bakılmaz.
                let some =
                    |first: bool| (0..job.stocks.len()).filter(|s| stock[*s] > 0 && terms.first.contains(&job.stocks[*s].id) == first).collect::<Vec<_>>();
                let mut best: Option<(f64, usize, Vec<Put>)> = None;
                for list in [some(true), some(false)] {
                    for s in list {
                        let plate = &job.stocks[s];
                        let (r, bad) = (usable(job, plate), self.bad(plate));
                        if r[2] <= r[0] || r[3] <= r[1] || !plate.outline.is_empty() {
                            continue;
                        }
                        let price = plate.width * plate.height * terms.price(&plate.id);
                        for t in 0..tries {
                            if t > 3 && end() {
                                break;
                            }
                            let mood = self.mood();
                            let on = self.fill(r, &bad, &left, group, &mood);
                            let worth = self.worth(&on) / price.max(1.0);
                            if !on.is_empty() && best.as_ref().is_none_or(|b| worth > b.0 * (1.0 + 1e-9)) {
                                best = Some((worth, s, on));
                            }
                        }
                    }
                    if best.is_some() {
                        break;
                    }
                }
                let Some((_, s, on)) = best else { break };
                // Aynı plaka, parçalar yettikçe yinelenir: daha az kalıp, daha az ayar.
                let mut need: HashMap<usize, u32> = HashMap::new();
                on.iter().for_each(|(i, ..)| *need.entry(*i).or_default() += 1);
                let ordered = need.keys().any(|i| self.kinds[*i].stack.is_some());
                let most = if ordered { 1 } else { need.iter().map(|(i, n)| left[*i] / n).min().unwrap_or(1) };
                let used: f64 = on.iter().map(|(i, ..)| self.kinds[*i].area).sum();
                let full = used / (job.stocks[s].width * job.stocks[s].height);
                for _ in 0..most.min(stock[s]) {
                    sheets.push(Sheet { id: format!("s{}", sheets.len() + 1), stock_id: job.stocks[s].id.clone() });
                    puts.extend(on.iter().map(|p| (sheets.len() - 1, *p)));
                    need.iter().for_each(|(i, n)| left[*i] -= n);
                    if stock[s] != u32::MAX {
                        stock[s] -= 1;
                    }
                }
                for i in need.keys() {
                    self.value[*i] = 0.6 * self.value[*i] + 0.4 * (0.95 / full.max(0.05)).powf(1.5);
                }
            }
        }
        // Dolgu parçaları ana parçaların plakalarına aynı doldurmada girer; ayrıca plaka açılmaz.
        (sheets, puts)
    }
}

/// Kendi giyotin aramamız: hemen bir sonuç verir, süre boyunca iyileştirir. PackingSolver'ın
/// olmadığı bilgisayarda tek başına yeter.
pub fn solve(job: &Job, terms: &Terms, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
    // Tekrarlanabilir aramada tek iş parçacığı: sonuç bilgisayarın hızına bağlı olmasın.
    let threads = std::env::var("RAYON_NUM_THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(1u64);
    if options.repeatable || threads < 2 {
        return search(job, terms, options, found);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let mut best = None;
    let mut error = None;
    std::thread::scope(|scope| {
        for k in 0..threads {
            let tx = tx.clone();
            let options = SolveOptions { seed: options.seed.wrapping_add(k * 7919), ..options };
            scope.spawn(move || {
                let end = search(job, terms, options, &mut |l| drop(tx.send(Ok(l))));
                end.map_err(|e| drop(tx.send(Err(e)))).ok();
            });
        }
        drop(tx);
        for l in rx {
            match l {
                Ok(l) => {
                    if let Ok(m) = crate::check(job, terms, &l)
                        && best.as_ref().is_none_or(|b| crate::better(&m, b))
                    {
                        best = Some(m);
                        found(l);
                    }
                }
                Err(e) => error = Some(e),
            }
        }
    });
    error.filter(|_| best.is_none()).map_or(Ok(()), Err)
}

fn search(job: &Job, terms: &Terms, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
    let saw = terms.saw.context("testere kuralı yok")?;
    let start = Instant::now();
    let kinds = kinds(job, terms);
    let total: u32 = kinds.iter().map(|k| k.count).sum();
    let mut s = Search { job, terms, saw, value: vec![1.0; kinds.len()], kinds, dice: Dice::new(options.seed) };
    let mut best = None;
    // Büyük işte tur sayısı azalır; tekrarlanabilir aramada süreye bakılmaz.
    let rounds = if options.repeatable { (60_000 / u64::from(total.max(1))).clamp(8, 400) } else { u64::MAX };
    let mut n = 0;
    while n < rounds {
        let tries = [6, 20, 60][(n % 3) as usize];
        let late = || !options.repeatable && start.elapsed().as_secs_f64() > options.seconds;
        if n > 0 && late() {
            break;
        }
        let (sheets, puts) = s.round(tries, &late);
        let mut copies = vec![0; s.kinds.len()];
        let placements = puts
            .into_iter()
            .map(|(k, (i, w, low))| {
                copies[i] += 1;
                Placement { part_id: s.kinds[i].id.clone(), copy_index: copies[i] - 1, sheet_id: sheets[k].id.clone(), transform: s.kinds[i].place(w, low) }
            })
            .collect();
        let layout = Layout { version: 1, units: job.units, sheets, placements };
        if !layout.sheets.is_empty() {
            let m = crate::check(job, terms, &layout)?;
            if best.as_ref().is_none_or(|b| crate::better(&m, b)) {
                best = Some(m);
                found(layout);
            }
        }
        n += 1;
    }
    ensure!(best.is_some(), "hiçbir parça plakaya sığmadı");
    Ok(())
}
