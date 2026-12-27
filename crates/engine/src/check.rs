//! Hızlı ve bağımsız denetim.
//!
//! `nestbolt-validator` her komşu çift için Clipper işlemi yapar; yuvarlak, sık yerleşmiş yüz
//! parçada saniyeler sürer ve canlı sonucu bekletir. Burada aynı kurallar, parça kenarlarını
//! ızgaraya dizip yalnız yakın kenarların gerçek uzaklığını ölçerek denetlenir. İki denetimin
//! aynı kararı verdiği `tests/denetim.rs` içinde rastgele yerleşimlerle sınanır.
use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::{Context, Result, bail, ensure};
use nestbolt_validator::{Polygon, Units, job::validate};

use crate::{
    Job, Layout, Metrics, Mode, Rotations, Stock,
    cloth::MATCH,
    repeat::{Repeat, programs},
    terms::{Terms, plain, put},
};

type P = [f64; 2];

/// Yuvarlama payı (mm). Motorlar parçaları tam istenen boşlukta bırakır.
const SLACK: f64 = 5e-6;
/// Doğrulayıcının koordinat ızgarası (mm); kalan malzeme bununla aşağı yuvarlanır.
const GRID: f64 = 1e-6;

/// Ek kuralı olmayan işin denetimi.
pub fn checked(job: &Job, layout: &Layout) -> Result<Metrics> {
    check(job, &Terms::default(), layout)
}

/// Bir yerleşimi çokgenlerden yeniden denetler; geçersizse hata döner. Eksik parça ihlal
/// sayılmaz, [`Metrics::placed_parts`] ile görülür.
pub fn check(job: &Job, terms: &Terms, layout: &Layout) -> Result<Metrics> {
    if job.units == Units::Mm && layout.units == Units::Mm && job.clearance >= 0.01 {
        fast(job, terms, layout)?;
    } else {
        // Sıfır boşlukta değme ile üst üste binmeyi ayırmak alan hesabı ister.
        reference(&plain(job, terms, &BTreeMap::new())?, layout)?;
    }
    rules(job, terms, layout)?;
    measure(job, terms, layout)
}

/// Geometri dışındaki kurallar: gruplar, kalite bölgeleri, desen, giyotin.
fn rules(job: &Job, terms: &Terms, layout: &Layout) -> Result<()> {
    if !terms.groups.is_empty() {
        let mut on: HashMap<&str, u32> = HashMap::new();
        for p in &layout.placements {
            if let Some(g) = terms.groups.get(&p.part_id) {
                ensure!(on.insert(&p.sheet_id, *g).is_none_or(|old| old == *g), "bir plakada iki grup var");
            }
        }
    }
    if !(terms.zones.is_empty() && terms.weaves.is_empty()) {
        let parts: HashMap<_, _> = job.parts.iter().map(|p| (p.id.as_str(), p)).collect();
        let sheets: HashMap<_, _> = layout.sheets.iter().map(|s| (s.id.as_str(), s.stock_id.as_str())).collect();
        let mut zones: HashMap<&str, Vec<(u8, Placed)>> = HashMap::new();
        for (id, list) in &terms.zones {
            let list = list.iter().map(|z| Ok((z.grade, Placed::new(Kind::Defect, vec![z.shape.clone()])?))).collect::<Result<_>>()?;
            zones.insert(id, list);
        }
        // Bölgenin sınırına değmek serbesttir, içine girmek değil.
        let touch = Gaps { part: 0.0, edge: 0.0, defect: 0.01 };
        for (i, p) in layout.placements.iter().enumerate() {
            let stock = *sheets.get(p.sheet_id.as_str()).context("bilinmeyen plaka")?;
            let part = parts.get(p.part_id.as_str()).context("bilinmeyen parça")?;
            let grade = terms.grade(&p.part_id);
            if let Some(zones) = zones.get(stock)
                && zones.iter().any(|z| z.0 > grade)
            {
                let s = Placed::new(Kind::Part, put(&part.geometry, &p.transform))?;
                ensure!(zones.iter().filter(|z| z.0 > grade).all(|z| clear(&s, &z.1, &touch)), "{i}. yerleşim: parça düşük kaliteli bölgede");
            }
            if let (Some(weave), Some(point)) = (terms.weaves.get(stock), terms.points.get(&p.part_id)) {
                let at = put(&[Polygon { outer: vec![*point], holes: vec![] }], &p.transform)[0].outer[0];
                ensure!(weave.off(at) <= MATCH, "{i}. yerleşim: eşleme noktası desenden {:.2} mm kaymış", weave.off(at));
            }
        }
    }
    if let Some(saw) = &terms.saw {
        crate::saw::plans(job, terms, saw, layout)?;
    }
    Ok(())
}

/// `nestbolt-validator` ile denetim: sıfır boşluklu işler ve hızlı denetimin sınanması için.
pub fn reference(job: &Job, layout: &Layout) -> Result<Metrics> {
    let partial = Job { mode: Mode::FillArea, ..job.clone() };
    let report = validate(&partial, layout)?;
    ensure!(report.valid, "yerleşim denetimden geçmedi ({} ihlal): {}", report.violation_count, report.violations.first().map_or("", |v| v.message.as_str()));
    let m = report.metrics.context("denetim ölçü üretmedi")?;
    Ok(Metrics {
        sheets_used: m.sheets_used,
        placed_parts: m.placed_parts,
        requested_parts: m.requested_parts as usize,
        placed_area: m.placed_area,
        full_stock_area: m.full_stock_area,
        material_area: m.material_area,
        normalized_material: m.normalized_material,
        utilization: m.utilization,
        last_sheet_used_height: m.last_sheet_used_height,
        last_sheet: m.last_sheet_id.and_then(|id| layout.sheets.iter().position(|s| s.id == id)).unwrap_or(0),
        value: m.placed_area,
        cost: m.material_area,
        filler_area: 0.0,
        rest: None,
        cuts: 0,
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Part,
    /// Düzensiz plakanın kenarı.
    Rim,
    Defect,
}

pub(crate) struct Placed {
    kind: Kind,
    /// Bütün halkalar: her gövdenin dış çizgisi ve delikleri.
    rings: Vec<Vec<P>>,
    /// Her gövdenin dış çizgisinden birer nokta.
    probes: Vec<P>,
    low: P,
    high: P,
}

impl Placed {
    pub fn new(kind: Kind, polygons: Vec<Polygon>) -> Result<Self> {
        let mut s = Self { kind, rings: vec![], probes: vec![], low: [f64::INFINITY; 2], high: [f64::NEG_INFINITY; 2] };
        for g in polygons {
            s.probes.push(*g.outer.first().context("boş çokgen")?);
            for q in &g.outer {
                for a in 0..2 {
                    s.low[a] = s.low[a].min(q[a]);
                    s.high[a] = s.high[a].max(q[a]);
                }
            }
            s.rings.push(g.outer);
            s.rings.extend(g.holes);
        }
        Ok(s)
    }
}

/// Plakanın kendisi: düzensiz kenar ve kusurlar.
pub(crate) fn obstacles(stock: &Stock) -> Result<Vec<Placed>> {
    let rim = (!stock.outline.is_empty()).then(|| Placed::new(Kind::Rim, stock.outline.clone()));
    rim.into_iter().chain(stock.defects.iter().map(|d| Placed::new(Kind::Defect, vec![d.clone()]))).collect()
}

pub(crate) struct Gaps {
    part: f64,
    edge: f64,
    defect: f64,
}

impl Gaps {
    pub fn new(job: &Job, terms: &Terms) -> Self {
        Self { part: job.clearance, edge: job.edge_clearance, defect: terms.defect_gap(job) }
    }

    /// İki çizgi arasında istenen boşluk; plakanın kendi çizgileri arasında kural yoktur.
    fn of(&self, a: Kind, b: Kind) -> Option<f64> {
        Some(match (a, b) {
            (Kind::Part, Kind::Part) => self.part,
            (Kind::Part, Kind::Rim) | (Kind::Rim, Kind::Part) => self.edge,
            (Kind::Part, Kind::Defect) | (Kind::Defect, Kind::Part) => self.defect,
            _ => return None,
        })
    }

    fn largest(&self) -> f64 {
        self.part.max(self.edge).max(self.defect)
    }
}

pub(crate) fn inside_plate(s: &Placed, stock: &Stock, edge: f64) -> bool {
    let (m, e) = (stock.margins, edge - SLACK);
    s.low[0] >= m.left + e && s.low[1] >= m.bottom + e && s.high[0] <= stock.width - m.right - e && s.high[1] <= stock.height - m.top - e
}

fn fast(job: &Job, terms: &Terms, layout: &Layout) -> Result<()> {
    let gaps = Gaps::new(job, terms);
    ensure!([gaps.part, gaps.edge, gaps.defect].iter().all(|g| g.is_finite() && *g >= 0.0), "boşluk sayı değil");
    let parts: HashMap<_, _> = job.parts.iter().map(|p| (p.id.as_str(), p)).collect();
    let stocks: HashMap<_, _> = job.stocks.iter().map(|s| (s.id.as_str(), s)).collect();
    ensure!(parts.len() == job.parts.len() && stocks.len() == job.stocks.len(), "aynı kimlik iki kez kullanılmış");
    let mut sheets = HashMap::new();
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for (i, s) in layout.sheets.iter().enumerate() {
        ensure!(sheets.insert(s.id.as_str(), i).is_none(), "plaka {} iki kez geçiyor", s.id);
        let stock = stocks.get(s.stock_id.as_str()).with_context(|| format!("bilinmeyen plaka ölçüsü {}", s.stock_id))?;
        let n = counts.entry(&s.stock_id).or_default();
        *n += 1;
        ensure!(stock.count.is_none_or(|limit| *n <= limit), "{} plakası stoktan fazla kullanılmış", s.stock_id);
    }
    let mut copies = HashSet::new();
    let mut by_sheet: Vec<Vec<Placed>> = layout.sheets.iter().map(|_| vec![]).collect();
    for (i, p) in layout.placements.iter().enumerate() {
        let part = parts.get(p.part_id.as_str()).with_context(|| format!("bilinmeyen parça {}", p.part_id))?;
        ensure!(p.copy_index < part.quantity && copies.insert((p.part_id.as_str(), p.copy_index)), "{i}. yerleşim: fazla veya tekrar eden kopya");
        let k = *sheets.get(p.sheet_id.as_str()).with_context(|| format!("bilinmeyen plaka {}", p.sheet_id))?;
        let t = &p.transform;
        ensure!(t.rotation_radians.is_finite() && t.translation.iter().all(|v| v.is_finite()), "{i}. yerleşim: konum sayı değil");
        ensure!(!t.mirrored || part.allow_mirror, "{i}. yerleşim: aynalama yasak");
        ensure!(turn_allowed(&part.rotations, t.rotation_radians), "{i}. yerleşim: bu dönüşe izin yok");
        let s = Placed::new(Kind::Part, put(&part.geometry, t))?;
        ensure!(inside_plate(&s, stocks[layout.sheets[k].stock_id.as_str()], job.edge_clearance), "{i}. yerleşim: kenar payı yetmiyor");
        by_sheet[k].push(s);
    }
    for (k, placed) in by_sheet.iter_mut().enumerate() {
        ensure!(!placed.is_empty(), "plaka {k} boş");
        placed.extend(obstacles(stocks[layout.sheets[k].stock_id.as_str()])?);
        placed.sort_by(|a, b| a.low[0].total_cmp(&b.low[0]));
        apart(placed, &gaps).with_context(|| format!("plaka {k}"))?;
    }
    Ok(())
}

/// Yerleşimin ölçüleri; geçerli olduğu varsayılır.
pub fn measure(job: &Job, terms: &Terms, layout: &Layout) -> Result<Metrics> {
    struct Sum {
        /// Dolgu parçaları dahil ve hariç en yüksek nokta; topta en sağdaki nokta.
        top: [f64; 2],
        height: f64,
    }
    // Topta ve çubukta kalan uç sağdadır.
    let open_x = terms.long || terms.bar;
    let plans = terms.saw.as_ref().map(|saw| crate::saw::plans(job, terms, saw, layout)).transpose()?;
    let size = |g: &[Polygon]| g.iter().map(|g| area(&g.outer) - g.holes.iter().map(|h| area(h)).sum::<f64>()).sum::<f64>();
    let parts: HashMap<_, _> = job.parts.iter().map(|p| (p.id.as_str(), (p, size(&p.geometry), terms.fillers.contains(&p.id), terms.weight(&p.id)))).collect();
    let stocks: HashMap<_, _> = job.stocks.iter().map(|s| (s.id.as_str(), s)).collect();
    let mut sums: HashMap<&str, Sum> = layout.sheets.iter().map(|s| (s.id.as_str(), Sum { top: [0.0; 2], height: 0.0 })).collect();
    let (mut placed_area, mut value, mut filler_area) = (0.0, 0.0, 0.0);
    for p in &layout.placements {
        let (part, area, filler, weight) = parts.get(p.part_id.as_str()).context("bilinmeyen parça")?;
        let sum = sums.get_mut(p.sheet_id.as_str()).context("bilinmeyen plaka")?;
        placed_area += area;
        if *filler {
            filler_area += area
        } else {
            value += area * weight
        }
        let (sin, cos) = p.transform.rotation_radians.sin_cos();
        let flip = if p.transform.mirrored { -1.0 } else { 1.0 };
        let reach = |a: f64, b: f64, k: usize| {
            part.geometry.iter().flat_map(|g| &g.outer).map(|&[x, y]| x * flip * a + y * b).fold(f64::MIN, f64::max) + p.transform.translation[k]
        };
        let high = reach(sin, cos, 1);
        let top = if open_x { reach(cos, -sin, 0) } else { high };
        sum.height = sum.height.max(high);
        sum.top[0] = sum.top[0].max(top);
        if !filler {
            sum.top[1] = sum.top[1].max(top);
        }
    }
    let (mut full, mut offcut, mut last, mut height, mut rest) = (0.0, -1.0, 0, 0.0, None);
    let (mut cost, mut saved) = (0.0, 0.0f64);
    for (k, s) in layout.sheets.iter().enumerate() {
        let stock = stocks.get(s.stock_id.as_str()).context("bilinmeyen plaka ölçüsü")?;
        // Düzensiz artığın kalanı düz bir şerit değildir; düşülmez.
        let whole = stock.outline.is_empty();
        let gross = if whole { stock.width * stock.height } else { size(&stock.outline) };
        let price = terms.price(&s.stock_id);
        full += gross;
        cost += gross * price;
        let used = |top: f64, margin: f64, size: f64| (((top + job.edge_clearance + margin) / GRID).ceil() * GRID).clamp(0.0, size);
        let sum = &sums[s.id.as_str()];
        // Kalan: aramaların kısalttığı yönde plakanın kullanılmayan ucu; testerede en büyük boş panel.
        let ([all, main], left): ([f64; 2], [f64; 4]) = if let Some(plan) = plans.as_ref().map(|p| &p[k]) {
            let r = plan.rests.iter().copied().max_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3]))).unwrap_or_default();
            ([r[2] * r[3]; 2], r)
        } else if open_x {
            // Çubukta son parçadan sonra yalnız testere payı gider; uç payı kalan boyun kendisindedir.
            let x = sum.top.map(|t| used(t, if terms.bar { job.clearance } else { stock.margins.right }, stock.width));
            (x.map(|x| stock.height * (stock.width - x)), [x[0], 0.0, stock.width - x[0], stock.height])
        } else {
            let y = sum.top.map(|t| used(t, stock.margins.top, stock.height));
            (y.map(|y| stock.width * (stock.height - y)), [0.0, y[0], stock.width, stock.height - y[0]])
        };
        let saving = if whole { all } else { 0.0 };
        if saving >= offcut {
            (offcut, last, height) = (saving, k, used(sum.height, stock.margins.top, stock.height));
            rest = whole.then_some(left);
        }
        saved = saved.max(if whole { main * price } else { 0.0 });
    }
    let largest = job.stocks.iter().filter(|s| s.count != Some(0)).map(|s| s.width * s.height).fold(0.0, f64::max);
    let material = (full - offcut.max(0.0)).max(0.0);
    let cuts = plans.map_or(0, |p| p.iter().map(|p| p.cuts.len()).sum::<usize>());
    // Çubukta, tekrarlı plakada ve az kesimde bütün plakalar sayılır; kalan uç yalnız eşitliği bozar.
    let few = terms.saw.is_some_and(|s| s.few);
    let cost = if terms.bar || few || terms.repeat == Repeat::Auto {
        let mean = cost / layout.sheets.len().max(1) as f64;
        let programs = if terms.repeat == Repeat::Auto { programs(layout).len() as f64 * 1e-3 } else { 0.0 };
        cost + mean * (programs + if few { cuts as f64 * 1e-4 } else { 0.0 }) - saved * 1e-6
    } else {
        (cost - saved).max(0.0) + cuts as f64 * 1e-6
    };
    Ok(Metrics {
        sheets_used: layout.sheets.len(),
        placed_parts: layout.placements.len(),
        requested_parts: job.parts.iter().map(|p| p.quantity as usize).sum(),
        placed_area,
        full_stock_area: full,
        material_area: material,
        normalized_material: material / largest,
        utilization: if material > 0.0 { placed_area / material } else { 0.0 },
        last_sheet_used_height: height,
        last_sheet: last,
        value,
        cost,
        filler_area,
        rest,
        cuts,
    })
}

pub(crate) fn turn_allowed(rotations: &Rotations, radians: f64) -> bool {
    let degrees = radians.to_degrees().rem_euclid(360.0);
    let close = |a: f64| ((degrees - a + 180.0).rem_euclid(360.0) - 180.0).abs() <= 1e-5;
    match rotations {
        Rotations::Free => true,
        Rotations::Step { degrees: step } => {
            let multiple = (degrees / step).round() * step;
            close(0.0) || multiple < 360.0 && close(multiple)
        }
        Rotations::List { degrees } => degrees.iter().any(|a| close(*a)),
    }
}

fn edges(r: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    r.iter().copied().zip(r.iter().copied().cycle().skip(1))
}

fn area(r: &[P]) -> f64 {
    (edges(r).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0).abs()
}

/// Bir plakadaki çizgiler (`low[0]` sırasında) birbirinden istenen kadar uzakta mı?
fn apart(placed: &[Placed], gaps: &Gaps) -> Result<()> {
    let gap = gaps.largest();
    // Kenarlar en az bu kadar uzaksa iki parça ya ayrıktır ya biri ötekinin içindedir;
    // içindeyse dolu yerinde mi deliğinde mi olduğunu tek nokta gösterir.
    let cell = gap.max(4.0);
    let mut lines: Vec<(P, P, u32)> = vec![];
    let mut grid: Vec<(u64, u32)> = vec![];
    let at = |v: f64| (v / cell).floor() as i64;
    let key = |x: i64, y: i64| ((x as u32 as u64) << 32) | y as u32 as u64;
    // Uzun kenar parçalara bölünür; her parça en çok dört hücreye değer.
    let pieces = |a: P, b: P| {
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / cell).ceil().max(1.0);
        (0..n as usize).map(move |i| {
            let p = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let (p, q) = (p(i as f64 / n), p((i + 1) as f64 / n));
            ([p[0].min(q[0]), p[1].min(q[1])], [p[0].max(q[0]), p[1].max(q[1])])
        })
    };
    for (owner, s) in placed.iter().enumerate() {
        for (a, b) in s.rings.iter().flat_map(|r| edges(r)) {
            let id = lines.len() as u32;
            lines.push((a, b, owner as u32));
            for (low, high) in pieces(a, b) {
                for x in at(low[0])..=at(high[0]) {
                    for y in at(low[1])..=at(high[1]) {
                        grid.push((key(x, y), id));
                    }
                }
            }
        }
    }
    grid.sort_unstable();
    grid.dedup();
    let mut cells: HashMap<u64, (u32, u32)> = HashMap::new();
    for (i, (k, _)) in grid.iter().enumerate() {
        cells.entry(*k).or_insert((i as u32, i as u32)).1 = i as u32 + 1;
    }
    let mut near = vec![];
    for &(a, b, owner) in &lines {
        near.clear();
        for (low, high) in pieces(a, b) {
            for x in at(low[0] - gap)..=at(high[0] + gap) {
                for y in at(low[1] - gap)..=at(high[1] + gap) {
                    if let Some(&(from, to)) = cells.get(&key(x, y)) {
                        near.extend(grid[from as usize..to as usize].iter().map(|c| c.1).filter(|&i| lines[i as usize].2 > owner));
                    }
                }
            }
        }
        near.sort_unstable();
        near.dedup();
        for &i in &near {
            let (c, d, other) = lines[i as usize];
            let Some(limit) = gaps.of(placed[owner as usize].kind, placed[other as usize].kind).map(|g| g - SLACK) else { continue };
            let gap = |k: usize| (a[k].min(b[k]) - c[k].max(d[k])).max(c[k].min(d[k]) - a[k].max(b[k]));
            if gap(0) < limit && gap(1) < limit && distance(a, b, c, d) < limit {
                bail!("iki parça arasındaki boşluk yetmiyor (x {:.3}, y {:.3})", a[0], a[1]);
            }
        }
    }
    let rim = placed.iter().find(|p| p.kind == Kind::Rim);
    for (i, a) in placed.iter().enumerate() {
        if let Some(rim) = rim
            && a.kind == Kind::Part
            && (a.probes.iter().any(|p| !solid(rim, *p)) || rim.rings.iter().any(|r| solid(a, r[0])))
        {
            bail!("parça plakanın dışında (x {:.3}, y {:.3})", a.low[0], a.low[1]);
        }
        for b in placed[i + 1..].iter().take_while(|b| b.low[0] < a.high[0]) {
            if gaps.of(a.kind, b.kind).is_none() || a.kind == Kind::Rim || b.kind == Kind::Rim {
                continue;
            }
            if b.low[1] < a.high[1] && b.high[1] > a.low[1] && (a.probes.iter().any(|p| solid(b, *p)) || b.probes.iter().any(|p| solid(a, *p))) {
                bail!("iki parça üst üste (x {:.3}, y {:.3})", b.low[0], b.low[1]);
            }
        }
    }
    Ok(())
}

/// Tek parça ile plakadaki tek nesne arasında istenen boşluk var mı? Sürüklemede kullanılır.
pub(crate) fn clear(part: &Placed, other: &Placed, gaps: &Gaps) -> bool {
    let Some(limit) = gaps.of(part.kind, other.kind).map(|g| g - SLACK) else { return true };
    let apart = |a: P, b: P, c: P, d: P| (0..2).any(|k| (c[k] - b[k]).max(a[k] - d[k]) >= limit);
    if other.kind != Kind::Rim && apart(part.low, part.high, other.low, other.high) {
        return true;
    }
    let span = |a: P, b: P| ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
    let near: Vec<_> = other
        .rings
        .iter()
        .flat_map(|r| edges(r))
        .filter(|(c, d)| {
            let (low, high) = span(*c, *d);
            !apart(part.low, part.high, low, high)
        })
        .collect();
    let hit = part.rings.iter().flat_map(|r| edges(r)).any(|(a, b)| {
        let (low, high) = span(a, b);
        near.iter().any(|&(c, d)| {
            let (l, h) = span(c, d);
            !apart(low, high, l, h) && distance(a, b, c, d) < limit
        })
    });
    !hit && if other.kind == Kind::Rim {
        part.probes.iter().all(|p| solid(other, *p)) && !other.rings.iter().any(|r| solid(part, r[0]))
    } else {
        !part.probes.iter().any(|p| solid(other, *p)) && !other.probes.iter().any(|p| solid(part, *p))
    }
}

fn solid(s: &Placed, p: P) -> bool {
    s.rings.iter().flat_map(|r| edges(r)).filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]).count()
        % 2
        == 1
}

fn distance(a: P, b: P, c: P, d: P) -> f64 {
    let side = |p: P, q: P, r: P| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
        return 0.0;
    }
    let point = |p: P, a: P, b: P| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx * dx + dy * dy;
        let t = if l > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
        (a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1])
    };
    point(a, c, d).min(point(b, c, d)).min(point(c, a, b)).min(point(d, a, b))
}
