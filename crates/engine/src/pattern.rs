//! Tek tip parça için düzenli kalıp: aynı yönde ya da 180° çevrilmiş çiftler hâlinde satırlar.
//!
//! Satırlar yatay kayar; iki şeklin hangi aralıkta yan yana durabildiği, sağ ve sol kenar
//! çizgileri karşılaştırılarak tam bulunur. Sonuç başka her yerleşim gibi denetimden geçer.
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    f64::consts::{FRAC_PI_2, PI},
};

use anyhow::{Context, Result};
use nestbolt_validator::Footprint;

use crate::{
    Job, Layout, Placement, Polygon, RigidTransform, Rotations, Sheet, Stock, Units,
    check::{Gaps, Kind, Placed, clear, obstacles},
    terms::{Terms, put},
};

type P = [f64; 2];

/// Yayların çokgenle büyütülmesinde kalan pay (mm).
const EXTRA: f64 = 0.012;

/// Bir çizginin her yükseklikteki en sağ (veya en sol) noktası: `[y0, y1, x0, x1]` parçaları.
type Profile = Vec<[f64; 4]>;

struct Turned {
    angle: f64,
    ring: Vec<P>,
    left: Profile,
    /// Boşluk kadar büyütülmüş çizginin sağı.
    right: Profile,
    low: P,
    high: P,
}

struct Shapes {
    gap: f64,
    turned: Vec<Turned>,
    cache: RefCell<HashMap<(usize, usize, i64), Option<f64>>>,
}

/// Bir kalıp birimi: yönü ve yeri belli bir veya iki parça.
type Unit = Vec<(usize, P)>;

struct Grid {
    unit: Unit,
    step: P,
    /// Satırdan satıra yatay kayma.
    shift: f64,
}

/// Bir satır farkı için izinli kayma: adım `ax` iken `[0]..=ax - [1]`; engel yoksa boş.
type Limit = Option<P>;

fn allowed(limits: &[Limit], ax: f64, m: usize, shift: f64) -> bool {
    limits.get(m - 1).copied().flatten().is_none_or(|[a, b]| (shift - a + 1e-7).rem_euclid(ax) + a - 1e-7 <= ax - b + 1e-6)
}

struct Region {
    low: P,
    high: P,
}

fn profile(ring: &[P], side: f64) -> Profile {
    let mut ys: Vec<f64> = ring.iter().map(|p| p[1]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    ys.windows(2)
        .filter_map(|w| {
            // Kenarlar kesişmez: aralığın ortasında en dışta olan, bütün aralıkta en dıştadır.
            let mid = (w[0] + w[1]) / 2.0;
            let edges = ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(a, b)| (a[1] > mid) != (b[1] > mid));
            let x = |a: &P, b: &P, y: f64| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]);
            let (a, b) = edges.max_by(|p, q| (x(p.0, p.1, mid) * side).total_cmp(&(x(q.0, q.1, mid) * side)))?;
            Some([w[0], w[1], x(a, b, w[0]), x(a, b, w[1])])
        })
        .collect()
}

impl Shapes {
    /// Solda duran `a` ile ondan `dy` yukarıdaki `b` arasındaki en küçük yatay uzaklık.
    fn reach(&self, a: usize, b: usize, dy: f64) -> Option<f64> {
        let key = (a, b, (dy * 1e5).round() as i64);
        if let Some(v) = self.cache.borrow().get(&key) {
            return *v;
        }
        let (right, left) = (&self.turned[a].right, &self.turned[b].left);
        let mut v: Option<f64> = None;
        let mut j = 0;
        for r in right {
            while j < left.len() && left[j][1] + dy <= r[0] {
                j += 1;
            }
            for l in left[j..].iter().take_while(|l| l[0] + dy < r[1]) {
                let (low, high) = (r[0].max(l[0] + dy), r[1].min(l[1] + dy));
                // Yalnız uçları değen aralık engel sayılmaz.
                if high - low > 2e-4 {
                    let at = |y: f64| r[2] + (r[3] - r[2]) * (y - r[0]) / (r[1] - r[0]) - l[2] - (l[3] - l[2]) * (y - dy - l[0]) / (l[1] - l[0]);
                    v = Some(at(low).max(at(high)).max(v.unwrap_or(f64::MIN)));
                }
            }
        }
        self.cache.borrow_mut().insert(key, v);
        v
    }

    /// `dy` yukarıdaki satırın izinli kaymaları.
    fn limit(&self, u: &Unit, dy: f64) -> Limit {
        let mut out: Limit = None;
        for (i, p) in u {
            for (j, q) in u {
                let d = dy + q[1] - p[1];
                if let (Some(a), Some(b)) = (self.reach(*i, *j, d), self.reach(*j, *i, -d)) {
                    let (a, b) = (a + p[0] - q[0], b + q[0] - p[0]);
                    out = Some(out.map_or([a, b], |o| [o[0].max(a), o[1].max(b)]));
                }
            }
        }
        out
    }

    /// Birbirine değebilecek bütün satır farkları.
    fn limits(&self, u: &Unit, dy: f64) -> Vec<Limit> {
        let [low, high] = self.height(u);
        (1..=((high - low + self.gap) / dy).ceil() as usize).map(|m| self.limit(u, dy * m as f64)).collect()
    }

    fn height(&self, u: &Unit) -> [f64; 2] {
        let low = u.iter().map(|(i, p)| self.turned[*i].low[1] + p[1]).fold(f64::MAX, f64::min);
        [low, u.iter().map(|(i, p)| self.turned[*i].high[1] + p[1]).fold(f64::MIN, f64::max)]
    }

    /// Bir birim için satır aralıkları ve gerektirdikleri yatay adım, sıkıdan seyreğe.
    fn grids(&self, unit: &Unit, critical: &[f64], out: &mut Vec<(f64, Grid)>) {
        let Some([own, _]) = self.limit(unit, 0.0) else { return };
        let [low, high] = self.height(unit);
        let full = high - low + self.gap;
        let mut rows: Vec<f64> =
            unit.iter().flat_map(|(_, p)| unit.iter().map(move |(_, q)| p[1] - q[1])).flat_map(|d| critical.iter().map(move |c| c + d)).collect();
        // Üst üste binen iki veya üç satırın birlikte bir köşeye denk geldiği aralıklar.
        rows.extend(rows.clone().into_iter().flat_map(|d| [d / 2.0, d / 3.0]));
        rows.extend((1..=24).map(|k| full * f64::from(k) / 24.0));
        rows.retain(|d| *d > full * 0.15 && *d <= full + 1e-9);
        rows.sort_by(f64::total_cmp);
        rows.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        let skip = rows.len().div_ceil(120).max(1);
        for dy in rows.into_iter().rev().step_by(skip) {
            let limits = self.limits(unit, dy);
            let need = limits.iter().flatten().map(|l| l[0] + l[1]).fold(own, f64::max);
            // Uzak satırlar da birbirine değmeyecek en küçük adım ve kayma.
            let shift = |ax: f64| {
                let edge = |m: usize, turn: usize| {
                    limits.get(m - 1).copied().flatten().map(|[a, b]| [a + turn as f64 * ax, ax * (turn + 1) as f64 - b].map(|v| v / m as f64))
                };
                let options = [edge(1, 0), edge(2, 0), edge(2, 1), edge(3, 0), edge(3, 1), edge(3, 2)].into_iter().flatten().flatten().chain([0.0]);
                options.into_iter().find(|s| (1..=limits.len()).all(|m| allowed(&limits, ax, m, s * m as f64)))
            };
            let near = |k: i32| need * (1.0 + f64::from(k) * 0.03);
            let Some(k) = (0..=40).find(|k| shift(near(*k)).is_some()) else { continue };
            let (mut bad, mut ax) = (near(k - 1), near(k));
            while k > 0 && ax - bad > 0.005 {
                let mid = (bad + ax) / 2.0;
                if shift(mid).is_some() { ax = mid } else { bad = mid }
            }
            if let Some(shift) = shift(ax) {
                out.push((ax * dy / unit.len() as f64, Grid { unit: unit.clone(), step: [ax, dy], shift }));
            }
        }
    }

    /// Kalıbı bölgeye döşer. `half`: ilk satırda hangi parçanın alta dayanacağı.
    fn tile(&self, g: &Grid, region: &Region, half: usize) -> Vec<(usize, P)> {
        let [ax, dy] = g.step;
        let (i, p) = g.unit[half];
        let start = region.low[1] - self.turned[i].low[1] - p[1];
        let low = self.height(&g.unit)[0];
        let limits = self.limits(&g.unit, dy);
        let left: Vec<f64> = g.unit.iter().map(|(i, p)| region.low[0] - self.turned[*i].low[0] - p[0]).collect();
        // Bir satırda, verilen kaymada bölgeye sığan parçalar.
        let row = |s: f64, y: f64| -> Vec<(usize, P)> {
            let mut out = vec![];
            for (i, p) in &g.unit {
                let t = &self.turned[*i];
                if y + p[1] + t.low[1] < region.low[1] - 1e-6 || y + p[1] + t.high[1] > region.high[1] + 1e-6 {
                    continue;
                }
                let first = ((region.low[0] - t.low[0] - p[0] - s) / ax - 1e-9).ceil();
                let last = ((region.high[0] - t.high[0] - p[0] - s) / ax + 1e-9).floor();
                out.extend((0..(last - first + 1.0).max(0.0) as usize).map(|k| (*i, [s + (first + k as f64) * ax + p[0], y + p[1]])));
            }
            out
        };
        let mut best = vec![];
        // Düz kafes, sonra her satırda en çok parçayı alan kayma.
        for (s0, greedy) in left.iter().flat_map(|s| [(*s, false), (*s, true)]) {
            let mut out: Vec<(usize, P)> = vec![];
            let mut shifts: Vec<f64> = vec![];
            for k in 0..2000 {
                let y = start + dy * f64::from(k);
                if y + low > region.high[1] {
                    break;
                }
                let next = if !greedy || k == 0 {
                    let s = s0 + g.shift * f64::from(k);
                    Some((row(s, y), s))
                } else {
                    let fits = |s: f64| shifts.iter().rev().take(limits.len()).enumerate().all(|(i, old)| allowed(&limits, ax, i + 1, s - old));
                    let near = shifts.iter().rev().zip(&limits).filter_map(|(old, l)| l.map(|[a, b]| [old + a, old - b])).flatten();
                    let last = shifts.last().map_or(s0, |s| s + g.shift);
                    near.chain(left.iter().copied())
                        .chain([last])
                        .filter(|s| fits(*s))
                        .map(|s| (row(s, y), s))
                        .max_by(|a, b| a.0.len().cmp(&b.0.len()).then(b.1.rem_euclid(ax).total_cmp(&a.1.rem_euclid(ax))))
                };
                let Some((parts, s)) = next else { break };
                out.extend(parts);
                shifts.push(s);
            }
            if out.len() > best.len() {
                best = out;
            }
        }
        best
    }
}

/// Köşe sayısı azaltılmış çizgi (Douglas–Peucker) ve en büyük sapması.
fn thin(ring: &[P]) -> (Vec<P>, f64) {
    fn cut(r: &[P], e: f64, out: &mut Vec<P>) {
        let (a, b) = (r[0], r[r.len() - 1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let away = |p: &P| if l < 1e-9 { (p[0] - a[0]).hypot(p[1] - a[1]) } else { ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs() / l };
        match (1..r.len() - 1).max_by(|i, j| away(&r[*i]).total_cmp(&away(&r[*j]))) {
            Some(i) if away(&r[i]) > e => {
                cut(&r[..=i], e, out);
                cut(&r[i..], e, out);
            }
            _ => out.push(a),
        }
    }
    let mut e = 0.0;
    let mut out = ring.to_vec();
    while out.len() > 48 && e < 0.8 {
        e = if e == 0.0 { 0.02 } else { e * 2.0 };
        let far = (0..ring.len())
            .max_by(|a, b| (ring[*a][0] - ring[0][0]).hypot(ring[*a][1] - ring[0][1]).total_cmp(&(ring[*b][0] - ring[0][0]).hypot(ring[*b][1] - ring[0][1])))
            .unwrap_or(0);
        out = vec![];
        cut(&ring[..=far], e, &mut out);
        let back: Vec<P> = ring[far..].iter().chain(&ring[..1]).copied().collect();
        cut(&back, e, &mut out);
    }
    (out, e)
}

fn angles(r: &Rotations, ring: &[P]) -> Vec<f64> {
    let mut out: Vec<f64> = match r {
        Rotations::List { degrees } => degrees.clone(),
        Rotations::Step { degrees } if *degrees >= 15.0 => (0..(360.0 / degrees) as usize).map(|k| k as f64 * degrees).collect(),
        Rotations::Step { degrees } => [0.0, 90.0, 180.0, 270.0].into_iter().filter(|a| (a / degrees - (a / degrees).round()).abs() < 1e-9).collect(),
        Rotations::Free => {
            // En uzun kenarı yatay yapan yönler de denenir.
            let long = ring.iter().zip(ring.iter().cycle().skip(1)).max_by(|a, b| {
                let l = |(p, q): &(&P, &P)| (q[0] - p[0]).hypot(q[1] - p[1]);
                l(a).total_cmp(&l(b))
            });
            let extra = long.map_or(0.0, |(p, q)| -(q[1] - p[1]).atan2(q[0] - p[0]).to_degrees());
            [0.0, extra].into_iter().flat_map(|a| [0.0, 90.0, 180.0, 270.0].map(|b| a + b)).collect::<Vec<_>>()
        }
    };
    out.iter_mut().for_each(|a| *a = (a.rem_euclid(360.0) * 1e7).round() / 1e7);
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    out.truncate(24);
    out
}

/// Tek parçalı iş için kalıplardan kurulan yerleşimler; iş uygun değilse boş.
pub fn layouts(job: &Job) -> Vec<Layout> {
    let one = job.parts.len() == 1 && job.parts[0].geometry.len() == 1 && job.parts[0].quantity > 1;
    if !one || job.units != Units::Mm || job.clearance < 0.01 {
        return vec![];
    }
    job.stocks.iter().filter(|s| s.count != Some(0)).take(4).filter_map(|s| build(job, s).ok().flatten()).collect()
}

fn build(job: &Job, stock: &Stock) -> Result<Option<Layout>> {
    let part = &job.parts[0];
    let (ring, error) = thin(&part.geometry[0].outer);
    let gap = job.clearance + 2.0 * error + EXTRA;
    let allowed = angles(&part.rotations, &ring);
    let still = RigidTransform { translation: [0.0; 2], rotation_radians: 0.0, mirrored: false };
    let body = Footprint::new(&Polygon { outer: ring.clone(), holes: vec![] }, Units::Mm, still)?;
    let wide = body.expand(gap)?.polygons()?.into_iter().next().context("boş")?.outer;
    let (wide, _) = if wide.len() > 160 { thin(&wide) } else { (wide, 0.0) };
    let turn = |r: &[P], a: f64| {
        let (sin, cos) = a.sin_cos();
        r.iter().map(|p| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos]).collect::<Vec<P>>()
    };
    let (m, e) = (stock.margins, job.edge_clearance + error);
    let (low, high) = ([m.left + e, m.bottom + e], [stock.width - m.right - e, stock.height - m.top - e]);
    let walls = obstacles(stock)?;
    let gaps = Gaps::new(job, &Terms::default());

    // (yerleşimler, tepe yükseklikleri) — yükseklik sırasında; bütün denenmiş kalıplar.
    let mut all: Vec<Vec<(RigidTransform, f64)>> = vec![];
    for flat in [true, false] {
        // Dikey satırlar, plakanın 90° çevrilmiş hâlinde yatay satırlardır.
        let region = if flat { Region { low, high } } else { Region { low: [low[1], stock.width - high[0]], high: [high[1], stock.width - low[0]] } };
        let turned: Vec<Turned> = allowed
            .iter()
            .map(|a| {
                let own = a.to_radians() - if flat { 0.0 } else { FRAC_PI_2 };
                let ring = turn(&ring, own);
                let bound = |k: usize, f: fn(f64, f64) -> f64, from: f64| ring.iter().map(|p| p[k]).fold(from, f);
                let (low, high) = ([bound(0, f64::min, f64::MAX), bound(1, f64::min, f64::MAX)], [bound(0, f64::max, f64::MIN), bound(1, f64::max, f64::MIN)]);
                Turned { angle: own, left: profile(&ring, -1.0), right: profile(&turn(&wide, own), 1.0), ring, low, high }
            })
            .collect();
        let shapes = Shapes { gap, turned, cache: RefCell::default() };
        let mut grids: Vec<(f64, Grid)> = vec![];
        for (i, t) in shapes.turned.iter().enumerate() {
            // Köşelerin karşı karşıya geldiği yükseklikler: en sıkı dizilimler buralardadır.
            // Plakayla birlikte 180° dönen kalıp aynı kalıptır; yalnız biri denenir.
            let other = shapes.turned.iter().position(|o| ((o.angle - t.angle).abs() - PI).abs() < 1e-9);
            if other.is_some_and(|j| j < i) {
                continue;
            }
            let critical = |to: &Turned| {
                let set: BTreeSet<i64> =
                    t.ring.iter().flat_map(|p| to.ring.iter().flat_map(move |q| [-gap, 0.0, gap].map(|g| ((p[1] - q[1] + g) * 1e4).round() as i64))).collect();
                let list: Vec<f64> = set.into_iter().map(|v| v as f64 / 1e4).collect();
                let skip = list.len().div_ceil(60).max(1);
                list.into_iter().step_by(skip).collect::<Vec<_>>()
            };
            let own = critical(t);
            shapes.grids(&vec![(i, [0.0; 2])], &own, &mut grids);
            if let Some(j) = other {
                let cross = critical(&shapes.turned[j]);
                let every: Vec<f64> = own.iter().chain(&cross).copied().collect();
                let tall = t.high[1] - t.low[1];
                for dy in cross.iter().copied().chain((-8..=8).map(|k| tall * f64::from(k) / 8.0)) {
                    if let Some(dx) = shapes.reach(i, j, dy) {
                        shapes.grids(&vec![(i, [0.0; 2]), (j, [dx, dy])], &every, &mut grids);
                    }
                }
            }
        }
        grids.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, g) in grids.iter().take(160) {
            for half in 0..g.unit.len() {
                let mut list: Vec<(RigidTransform, f64)> = shapes
                    .tile(g, &region, half)
                    .into_iter()
                    .map(|(i, at)| {
                        let t = &shapes.turned[i];
                        let (angle, at, top) =
                            if flat { (t.angle, at, at[1] + t.high[1]) } else { (t.angle + FRAC_PI_2, [stock.width - at[1], at[0]], at[0] + t.high[0]) };
                        (RigidTransform { translation: at, rotation_radians: angle, mirrored: false }, top)
                    })
                    .collect();
                if !walls.is_empty() {
                    list.retain(|(t, _)| Placed::new(Kind::Part, put(&part.geometry, t)).is_ok_and(|p| walls.iter().all(|w| clear(&p, w, &gaps))));
                }
                list.sort_by(|a, b| a.1.total_cmp(&b.1));
                all.push(list);
            }
        }
    }
    let Some(full) =
        all.iter().max_by(|a, b| a.len().cmp(&b.len()).then(b.last().map_or(0.0, |l| l.1).total_cmp(&a.last().map_or(0.0, |l| l.1)))).filter(|l| !l.is_empty())
    else {
        return Ok(None);
    };
    let mut left = part.quantity as usize;
    let mut layout = Layout { version: 1, units: job.units, sheets: vec![], placements: vec![] };
    while left > 0 && stock.count.is_none_or(|c| layout.sheets.len() < c as usize) {
        // Son plakada en alçakta biten kalıp seçilir.
        let list = if left >= full.len() {
            full
        } else {
            all.iter().filter(|l| l.len() >= left).min_by(|a, b| a[left - 1].1.total_cmp(&b[left - 1].1)).unwrap_or(full)
        };
        let id = format!("k{}", layout.sheets.len() + 1);
        for (t, _) in list.iter().take(left) {
            layout.placements.push(Placement { part_id: part.id.clone(), copy_index: layout.placements.len() as u32, sheet_id: id.clone(), transform: *t });
        }
        left -= left.min(list.len());
        layout.sheets.push(Sheet { id, stock_id: stock.id.clone() });
    }
    Ok(Some(layout))
}
