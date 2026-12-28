//! Süre, maliyet ve teklif. Her tutar kuruşa yuvarlanır, toplamlar yuvarlanmış tutarların
//! toplamıdır ve her satır hesabını yanında taşır: ekrandaki sayı elle yeniden bulunabilir.
use std::collections::BTreeMap;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize, Serializer};
use snp_engine::remnant::Rest;
use snp_export::{
    Item,
    frame::Lang,
    table::number,
    time::{Pace, Work},
};
use snp_geom::{Point, area};

use crate::{
    finish::SIDES,
    messages::{Code, fail},
    project::{Method, Nest, Outcome, Plate, Project, Used},
    settings::{Kind, Material, Per, Price, Settings},
};

/// Kuruş.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Money(pub i64);

impl Serialize for Money {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_f64(self.0 as f64 / 100.0)
    }
}

impl std::iter::Sum for Money {
    fn sum<I: Iterator<Item = Self>>(it: I) -> Self {
        Self(it.map(|m| m.0).sum())
    }
}

impl Money {
    /// En yakın kuruş; yarım kuruş yukarı.
    pub fn of(v: f64) -> Self {
        Self((v * 100.0 + 1e-6f64.copysign(v)).round() as i64)
    }

    pub fn value(self) -> f64 {
        self.0 as f64 / 100.0
    }

    /// `1.250,00`; İngilizcede `1,250.00`.
    pub fn text(self, lang: Lang) -> String {
        let (whole, cents) = (self.0.unsigned_abs() / 100, self.0.unsigned_abs() % 100);
        let digits = whole.to_string();
        let (dot, comma) = if lang == Lang::En { (",", ".") } else { (".", ",") };
        let groups: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
        format!("{}{}{comma}{cents:02}", if self.0 < 0 { "-" } else { "" }, groups.join(dot))
    }
}

/// Para biriminin simgesi.
pub fn symbol(currency: &str) -> &str {
    match currency {
        "TRY" => "₺",
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        other => other,
    }
}

/// Fire kime yazılır?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waste {
    /// Parçalara, net alanları oranında.
    #[default]
    Net,
    /// Parçalara, çevreleyen dikdörtgenleri oranında: düzensiz parça daha çok öder.
    Box,
    /// Parçalara, ağırlıkları oranında.
    Weight,
    /// İşe: teklifte ayrı satır olur.
    Job,
}

/// Teklifin kullanıcı bilgisi. Ayarlardaki kopyası yeni tekliflerin başlangıcıdır.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quote {
    pub number: String,
    /// `2026-12-26`
    pub date: String,
    /// Geçerlilik (gün)
    pub valid: u32,
    /// Boşsa ayarlardaki para birimi.
    pub currency: String,
    /// Yüzdeler.
    pub overhead: f64,
    pub profit: f64,
    pub discount: f64,
    pub vat: f64,
    pub waste: Waste,
    /// Nakliye gibi ek kalemler; satış fiyatıyla.
    pub items: Vec<QuoteItem>,
    pub contact: String,
    pub delivery: String,
    pub payment: String,
    pub conditions: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuoteItem {
    pub name: String,
    pub count: f64,
    pub price: f64,
}

impl Default for Quote {
    fn default() -> Self {
        Self {
            number: String::new(),
            date: String::new(),
            valid: 15,
            currency: String::new(),
            overhead: 0.0,
            profit: 0.0,
            discount: 0.0,
            vat: 20.0,
            waste: Waste::Net,
            items: vec![],
            contact: String::new(),
            delivery: String::new(),
            payment: String::new(),
            conditions: String::new(),
        }
    }
}

impl Quote {
    pub fn check(&self) -> Result<()> {
        for v in [self.overhead, self.profit, self.vat] {
            ensure!(v.is_finite() && (0.0..=1000.0).contains(&v), fail(Code::BadNumber, &[&v]));
        }
        ensure!(self.discount.is_finite() && (0.0..=100.0).contains(&self.discount), fail(Code::BadNumber, &[&self.discount]));
        ensure!(self.valid <= 3650, fail(Code::BadNumber, &[&self.valid]));
        ensure!(self.items.iter().all(|i| i.count.is_finite() && (0.0..=1e6).contains(&i.count) && i.price.abs() <= 1e9), fail(Code::BadNumber, &[&"fiyat"]));
        Ok(())
    }
}

/// Bir maliyet kalemi ve hesabı.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub id: &'static str,
    pub name: String,
    pub amount: Money,
    pub how: String,
}

/// Bir parçanın payına düşen maliyet (bütün kopyaları).
#[derive(Clone, Debug, Default, Serialize)]
pub struct PartCost {
    pub id: u32,
    pub name: String,
    pub code: String,
    pub count: u32,
    pub material: Money,
    pub cutting: Money,
    pub extra: Money,
    pub total: Money,
    /// Bir kopyanın kesim süresi (sn), kopyalar arası boş yol hariç.
    pub seconds: f64,
    pub how: [String; 3],
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Cost {
    pub lines: Vec<Line>,
    pub parts: Vec<PartCost>,
    pub total: Money,
    /// Süre satırları (sn) ve hesapları.
    pub time: Vec<Span>,
    pub seconds: f64,
    /// Kesim süresi, düzeltme katsayısından önce; ölçümle kıyaslanır.
    pub raw_seconds: f64,
    pub cut: f64,
    pub mark: f64,
    pub pierces: usize,
    pub sheets: usize,
    /// Alanlar (mm²): kullanılan malzeme, parçalar, alacak yazılan artık, fire.
    pub gross: f64,
    pub net: f64,
    pub kept: f64,
    pub waste: f64,
    /// Plakaların ve artık alacağının tutarı; fiyat bilinmiyorsa boş.
    pub plates: Option<Money>,
    pub credit: Option<Money>,
    /// Hesaba katılamayanlar: `price`, `density`, `machine`, `band`.
    pub missing: Vec<&'static str>,
    #[serde(skip)]
    waste_line: Money,
    #[serde(skip)]
    setup: Money,
}

#[derive(Clone, Debug, Serialize)]
pub struct Span {
    pub id: &'static str,
    pub name: String,
    pub seconds: f64,
    pub how: String,
}

/// Hesaplanmış teklif. Satır tutarı birim fiyat × adettir; toplam satırların toplamıdır.
#[derive(Clone, Debug, Serialize)]
pub struct Quoted {
    pub rows: Vec<QuoteRow>,
    /// Maliyetten satışa: her adımın tutarı ve hesabı.
    pub steps: Vec<Line>,
    pub subtotal: Money,
    pub discount: Money,
    pub net: Money,
    pub vat: Money,
    pub total: Money,
    pub currency: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct QuoteRow {
    /// Parça numarası; hazırlık, fire ve ek kalemde boş.
    pub part: Option<u32>,
    pub name: String,
    pub code: String,
    pub count: f64,
    pub price: Money,
    pub amount: Money,
    pub how: String,
}

/// Bir tutarı ağırlıklar oranında kuruşu kuruşuna dağıtır (en büyük kalan yöntemi).
fn share(total: Money, weights: &[f64]) -> Vec<Money> {
    let sum: f64 = weights.iter().sum();
    if weights.is_empty() || sum <= 0.0 {
        return vec![Money(0); weights.len()];
    }
    let exact: Vec<f64> = weights.iter().map(|w| total.0 as f64 * w / sum).collect();
    let mut out: Vec<i64> = exact.iter().map(|v| v.floor() as i64).collect();
    let mut left = total.0 - out.iter().sum::<i64>();
    let mut order: Vec<usize> = (0..out.len()).collect();
    order.sort_by(|a, b| (exact[*b] - exact[*b].floor()).total_cmp(&(exact[*a] - exact[*a].floor())));
    for i in order {
        if left <= 0 {
            break;
        }
        out[i] += 1;
        left -= 1;
    }
    out.into_iter().map(Money).collect()
}

/// Aynı kesilen plakalar.
struct Slab<'a> {
    plate: &'a Plate,
    nest: &'a Nest,
    times: usize,
    items: Vec<(&'a Used, Item<'a>)>,
    cuts: Vec<f64>,
    /// Yeniden kullanılacak artıkların alanı (mm²).
    kept: f64,
    /// Topta kullanılan boy (mm).
    reach: f64,
    /// Şekil kesiminde plakadan ayrılacak artıklar.
    keep: Option<Vec<Vec<Point>>>,
}

fn slabs<'a>(p: &'a Project, r: Option<&'a Outcome>, released: bool, size: f64) -> Result<Vec<Slab<'a>>> {
    let missing = || fail(Code::NotFound, &[]);
    let mut out = vec![];
    let mut add = |nest: &'a Nest,
                   plate: &'a Plate,
                   times: usize,
                   parts: &'a [Used],
                   placements: &mut dyn Iterator<Item = &'a snp_engine::Placement>,
                   cuts: &[snp_export::Slice],
                   rests: Vec<Rest>,
                   reach: f64|
     -> Result<()> {
        let items = placements
            .map(|x| {
                let u = parts.iter().find(|u| u.id.to_string() == x.part_id).ok_or_else(missing)?;
                Ok((u, Item { name: &u.name, shape: p.shape(&u.shape)?, styles: &u.styles, ops: &u.ops, at: x.transform, row: 0, bands: [false; 4] }))
            })
            .collect::<Result<_>>()?;
        let kept = rests.iter().map(|x| x.area).sum();
        out.push(Slab {
            plate,
            nest,
            times,
            items,
            cuts: cuts.iter().map(snp_export::Slice::length).collect(),
            kept,
            reach,
            keep: crate::cam::keep(nest, &rests),
        });
        Ok(())
    };
    let most = |n: &Nest| if n.method == Method::Saw { 50 } else { 1 };
    for r in p.released.iter().filter(|_| released) {
        let nest = r.nest.as_ref().unwrap_or(&p.nest);
        let (job, terms, layout) = p.work_released(r)?;
        let rests = p.rests(nest, &job, &terms, &layout, &layout.sheets[0].id, size, most(nest))?;
        let cuts = p.slices(nest, &job, &terms, &layout)?;
        add(nest, &r.plate, 1, &r.parts, &mut r.placements.iter(), &cuts[0], rests, p.reach(&job, &layout))?;
    }
    if let Some(r) = r {
        let nest = r.nest.as_ref().unwrap_or(&p.nest);
        let (job, terms) = p.work_of(r, false)?;
        let cuts = p.slices(nest, &job, &terms, &r.layout)?;
        for group in snp_engine::programs(&r.layout) {
            let s = &r.layout.sheets[group[0]];
            let plate = r.plates.iter().find(|x| x.id.to_string() == s.stock_id).ok_or_else(missing)?;
            let rests = p.rests(nest, &job, &terms, &r.layout, &s.id, size, most(nest))?;
            let mut one = r.layout.clone();
            one.placements.retain(|x| x.sheet_id == s.id);
            let own = r.layout.placements.iter().filter(|x| x.sheet_id == s.id);
            add(nest, plate, group.len(), &r.parts, &mut own.into_iter(), &cuts[group[0]], rests, p.reach(&job, &one))?;
        }
    }
    Ok(out)
}

fn whole(p: &Plate) -> f64 {
    if p.outline.len() > 2 { area(&p.outline).abs() } else { p.width * p.height }
}

/// Fiyatı bulunacak miktar (mm, mm²).
struct Amount {
    area: f64,
    length: f64,
}

/// Malzeme fiyatının arama sırası: tam ölçü, kalınlık, varsayılan.
pub fn price(m: &Material, thickness: f64, size: [f64; 2]) -> Option<&Price> {
    let same = |a: f64, b: f64| (a - b).abs() < 0.5;
    let thick = |x: &Price| x.thickness.is_none_or(|t| (t - thickness).abs() < 0.005);
    let exact = |s: [f64; 2]| same(s[0], size[0]) && same(s[1], size[1]) || same(s[0], size[1]) && same(s[1], size[0]);
    let list = || m.prices.iter().filter(|x| x.value > 0.0);
    let found = list().find(|x| x.size.is_some_and(exact) && x.thickness.is_some() && thick(x));
    let found = found.or_else(|| list().find(|x| x.size.is_some_and(exact) && x.thickness.is_none()));
    let found = found.or_else(|| list().find(|x| x.size.is_none() && x.thickness.is_some() && thick(x)));
    found.or_else(|| list().find(|x| x.size.is_none() && x.thickness.is_none()))
}

pub fn material<'a>(s: &'a Settings, p: &Project) -> Option<&'a Material> {
    let find = |name: String| s.materials.iter().find(|m| m.name.trim().to_lowercase() == name.trim().to_lowercase());
    find(format!("{} {}", p.material, p.grade)).or_else(|| find(p.material.clone()))
}

struct Text {
    lang: Lang,
    symbol: String,
}

impl Text {
    fn l(&self, tr: &str, en: &str, de: &str) -> String {
        self.lang.of(tr, en, de).to_owned()
    }
    fn n(&self, v: f64, digits: u8) -> String {
        number(v, digits, self.lang)
    }
    fn m(&self, v: Money) -> String {
        format!("{} {}", v.text(self.lang), self.symbol)
    }
    /// Birim fiyat: gerekirse dört basamak.
    fn p(&self, v: f64) -> String {
        if (v * 100.0 - (v * 100.0).round()).abs() < 1e-6 { self.m(Money::of(v)) } else { format!("{} {}", self.n(v, 4), self.symbol) }
    }
    fn clock(&self, seconds: f64) -> String {
        format!("{} {}", self.n(seconds, 1), self.l("sn", "s", "s"))
    }
    fn hours(&self, seconds: f64) -> String {
        format!("{} {}", self.n(seconds / 3600.0, 5), self.l("sa", "h", "h"))
    }
}

/// Miktarın fiyat birimindeki değeri ve yazılışı.
fn measure(per: Per, a: &Amount, thickness: f64, density: f64, t: &Text) -> Option<(f64, String)> {
    let kilos = snp_export::drawing::mass(a.area, thickness, density);
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let (v, unit) = match per {
        Per::Kg => (kilos?, "kg"),
        Per::Lb => (kilos? / 0.453_592_37, "lb"),
        Per::M2 => (a.area / 1e6, "m²"),
        Per::Dm2 => (a.area / 1e4, "dm²"),
        Per::Ft2 => (a.area / 92_903.04, "ft²"),
        Per::M => (a.length / 1e3, "m"),
        Per::Ft => (a.length / 304.8, "ft"),
        Per::M3 if thickness > 0.0 => (a.area * thickness / 1e9, "m³"),
        Per::Ft3 if thickness > 0.0 => (a.area * thickness / 28_316_846.592, "ft³"),
        Per::M3 | Per::Ft3 => return None,
        Per::Piece => (1.0, t.lang.of("adet", "pcs", "Stk.")),
    };
    let v = round(v);
    Some((v, format!("{} {unit}", t.n(v, 6))))
}

/// `r`: aranan yerleşim. `released`: yayımlanmış plakalar da sayılır.
pub fn of(p: &Project, r: Option<&Outcome>, released: bool, s: &Settings, lang: Lang, waste: Waste) -> Result<Cost> {
    let currency = p.quote.as_ref().map(|q| q.currency.as_str()).filter(|c| !c.is_empty()).unwrap_or(&s.currency);
    let t = Text { lang, symbol: symbol(currency).to_owned() };
    let process = &s.process;
    let own = process.row(&p.material, p.thickness);
    let pace = process.pace(&p.material, p.thickness);
    let known = material(s, p);
    let density = if p.density > 0.0 { p.density } else { known.map_or(0.0, |m| m.density) };
    let slabs = slabs(p, r, released, process.remnant)?;
    let mut c = Cost::default();
    let mut lines: Vec<Line> = vec![];
    let missing = |what: &'static str, list: &mut Vec<&'static str>| {
        if !list.contains(&what) {
            list.push(what);
        }
    };

    // ——— parçalar
    let mut parts: Vec<(&Used, u32)> = vec![];
    let mut index: BTreeMap<u32, usize> = BTreeMap::new();
    for slab in &slabs {
        for (u, _) in &slab.items {
            let i = *index.entry(u.id).or_insert_with(|| {
                parts.push((u, 0));
                parts.len() - 1
            });
            parts[i].1 += slab.times as u32;
        }
    }
    let order = |id: u32| p.parts.iter().position(|x| x.id == id).unwrap_or(usize::MAX);
    parts.sort_by_key(|(u, _)| order(u.id));
    let shapes = parts.iter().map(|(u, _)| Ok(p.shape(&u.shape)?.as_ref())).collect::<Result<Vec<_>>>()?;
    let works: Vec<Work> = parts.iter().zip(&shapes).map(|((u, _), s)| pace.part(s, &u.ops)).collect();
    let count = |i: usize| f64::from(parts[i].1);
    let sawn = slabs.iter().any(|s| !s.cuts.is_empty());

    // ——— süre
    let mut work = Work::default();
    let planner = crate::cam::Planner::new(s, p);
    for slab in &slabs {
        let items: Vec<Item> = slab.items.iter().map(|i| i.1).collect();
        let one = match &planner {
            Some(q) if slab.keep.is_some() => q.work(&crate::cam::sheet(slab.plate, items, slab.keep.clone())),
            _ => pace.sheet(&items, &slab.cuts),
        };
        work.add(&one, slab.times as f64);
    }
    c.sheets = slabs.iter().map(|s| s.times).sum();
    let load = process.load * c.sheets as f64;
    c.raw_seconds = Pace { factor: 1.0, ..pace }.seconds(&work);
    c.seconds = pace.seconds(&work) + load;
    (c.cut, c.mark, c.pierces) = (work.cut, work.mark, work.pierces);
    let speed = |v: f64| format!("{} {}", t.n(v / 1000.0, 3), t.l("m/dk", "m/min", "m/min"));
    let ramp = if pace.accel > 0.0 { format!(", {} mm/s²", t.n(pace.accel, 0)) } else { String::new() };
    let spans = [
        (
            "cut",
            t.l("Kesim", "Cutting", "Schneiden"),
            work.cut_time,
            format!(
                "{} m, {}{ramp}, {} {}",
                t.n(work.cut / 1000.0, 3),
                speed(pace.cut),
                work.stretches,
                t.l("kesintisiz bölüm", "smooth stretches", "glatte Abschnitte")
            ),
        ),
        ("mark", t.l("Markalama", "Marking", "Markierung"), work.mark_time, format!("{} m, {}{ramp}", t.n(work.mark / 1000.0, 3), speed(pace.mark))),
        (
            "pierce",
            if sawn { t.l("Kesim hazırlığı", "Per-cut handling", "Nebenzeit je Schnitt") } else { t.l("Delme", "Piercing", "Einstechen") },
            pace.pierce * work.pierces as f64,
            format!("{} × {}", work.pierces, t.clock(pace.pierce)),
        ),
        (
            "head",
            t.l("Kafa kalkıp inme", "Head up and down", "Kopf heben und senken"),
            pace.head * work.lifts as f64,
            format!("{} × {}", work.lifts, t.clock(pace.head)),
        ),
        ("idle", t.l("Boşta hareket", "Rapid moves", "Eilgang"), work.idle_time, format!("{} m, {}{ramp}", t.n(work.idle / 1000.0, 3), speed(pace.rapid))),
    ];
    let mut time: Vec<Span> = spans.into_iter().filter(|s| s.2 > 0.0).map(|(id, name, seconds, how)| Span { id, name, seconds, how }).collect();
    if (pace.factor - 1.0).abs() > 1e-9 {
        let more = c.raw_seconds * (pace.factor - 1.0);
        time.push(Span {
            id: "factor",
            name: t.l("Ölçüm düzeltmesi", "Measured correction", "Korrektur nach Messung"),
            seconds: more,
            how: format!("{} × ({} − 1)", t.clock(c.raw_seconds), t.n(pace.factor, 3)),
        });
    }
    if load > 0.0 {
        time.push(Span {
            id: "load",
            name: t.l("Plaka yükleme", "Sheet loading", "Platte laden"),
            seconds: load,
            how: format!("{} × {}", c.sheets, t.clock(process.load)),
        });
    }
    c.time = time;

    // ——— malzeme
    let mut by_plate: Vec<(&Slab, usize, f64, f64)> = vec![];
    for slab in &slabs {
        let long = if slab.nest.method == Method::Roll { (slab.reach + Project::tail(slab.nest, slab.plate)).min(slab.plate.width) } else { 0.0 };
        let same =
            |x: &&mut (&Slab, usize, f64, f64)| x.0.plate.id == slab.plate.id && x.0.plate.cost == slab.plate.cost && x.0.nest.method == slab.nest.method;
        let n = slab.times as f64;
        match by_plate.iter_mut().find(same) {
            Some(x) => (x.1, x.2, x.3) = (x.1 + slab.times, x.2 + long * n, x.3 + slab.kept * n),
            None => by_plate.push((slab, slab.times, long * n, slab.kept * n)),
        }
    }
    let (mut plates, mut credit) = (Some(Money(0)), Some(Money(0)));
    for (slab, n, long, kept) in &by_plate {
        let plate = slab.plate;
        let full = whole(plate);
        let roll = slab.nest.method == Method::Roll;
        let size = format!("{} × {}", t.n(plate.width, 1), t.n(plate.height, 1));
        let gross = if roll { long * plate.height } else { full * *n as f64 };
        c.gross += gross;
        let name = if plate.name.is_empty() { size.clone() } else { plate.name.clone() };
        let entry = known.and_then(|m| price(m, p.thickness, [plate.width, plate.height]));
        // Bir plakanın (topta kullanılan boyun) fiyatı.
        let unit = if let Some(v) = plate.cost {
            if roll {
                Some((v * long / plate.width, format!("{} × {} / {} m", t.p(v), t.n(long / 1000.0, 3), t.n(plate.width / 1000.0, 3))))
            } else {
                Some((v, t.p(v)))
            }
        } else {
            let a = if roll { Amount { area: long * plate.height, length: *long } } else { Amount { area: full, length: plate.width } };
            entry.and_then(|e| measure(e.per, &a, p.thickness, density, &t).map(|(q, text)| (q * e.value, format!("{text} × {}", t.p(e.value)))))
        };
        let Some((unit, how)) = unit else {
            missing(if entry.is_some() { "density" } else { "price" }, &mut c.missing);
            (plates, credit) = (None, None);
            continue;
        };
        let unit = Money::of(unit);
        let (amount, how) = if roll {
            (unit, how)
        } else {
            (Money(unit.0 * *n as i64), if plate.cost.is_some() { format!("{n} × {how}") } else { format!("{n} × ({how} = {})", t.m(unit)) })
        };
        plates = plates.map(|x| Money(x.0 + amount.0));
        lines.push(Line {
            id: "plate",
            name: format!("{}: {name}", if roll { t.l("Top", "Roll", "Rolle") } else { t.l("Plaka", "Sheet", "Platte") }),
            amount,
            how,
        });
        // Topta kalan boy zaten ödenmez; ayrıca alacak yazılmaz.
        if *kept > 0.0 && !roll {
            c.kept += kept;
            let back = Money::of(unit.value() * process.credit * kept / full);
            credit = credit.map(|x| Money(x.0 + back.0));
            if back.0 > 0 {
                let how = format!("{} × {} × {} / {} m²", t.m(unit), t.n(process.credit, 3), t.n(kept / 1e6, 4), t.n(full / 1e6, 4));
                lines.push(Line {
                    id: "credit",
                    name: format!("{}: {name}", t.l("Artık alacağı", "Remnant credit", "Gutschrift für Rest")),
                    amount: Money(-back.0),
                    how,
                });
            }
        }
    }
    c.net = (0..parts.len()).map(|i| shapes[i].area * count(i)).sum();
    c.waste = (c.gross - c.net - c.kept).max(0.0);
    let scrap = known.map_or(0.0, |m| m.scrap);
    if scrap > 0.0
        && let Some(kilos) = snp_export::drawing::mass(c.waste, p.thickness, density)
    {
        let kilos = (kilos * 1000.0).round() / 1000.0;
        lines.push(Line {
            id: "scrap",
            name: t.l("Hurda geliri", "Scrap income", "Schrotterlös"),
            amount: Money(-Money::of(kilos * scrap).0),
            how: format!("{} kg × {}", t.n(kilos, 3), t.p(scrap)),
        });
    }
    (c.plates, c.credit) = (plates, credit);
    let material: Money = lines.iter().map(|l| l.amount).sum();

    // ——— kesim
    let from = lines.len();
    let burn = pace.factor * (work.cut_time + pace.pierce * work.pierces as f64);
    let total = c.seconds;
    let gas = own.map_or(process.gas, |r| if r.gas > 0.0 { r.gas } else { process.gas });
    let hour = |id, name: String, rate: f64, seconds: f64| Line {
        id,
        name,
        amount: Money::of(rate * seconds / 3600.0),
        how: format!("{} × {}/{}", t.hours(seconds), t.p(rate), t.l("sa", "h", "h")),
    };
    lines.extend([
        hour("machine", t.l("Makine", "Machine", "Maschine"), process.hourly, total),
        hour("operator", t.l("Operatör", "Operator", "Bediener"), process.operator, total),
        hour("gas", t.l("Gaz", "Gas", "Gas"), gas, burn),
        Line {
            id: "energy",
            name: t.l("Enerji", "Energy", "Energie"),
            amount: Money::of(process.power * process.energy * total / 3600.0),
            how: format!("{} × {} kW × {}/kWh", t.hours(total), t.n(process.power, 2), t.p(process.energy)),
        },
        hour("wear", t.l("Sarf malzemesi", "Consumables", "Verschleißteile"), process.wear, burn),
        Line {
            id: "metre",
            name: t.l("Kesim boyu", "Cut length", "Schnittlänge"),
            amount: Money::of(work.cut / 1000.0 * process.per_metre),
            how: format!("{} m × {}", t.n(work.cut / 1000.0, 3), t.p(process.per_metre)),
        },
        Line {
            id: "pierces",
            name: if sawn { t.l("Kesim sayısı", "Cuts", "Schnitte") } else { t.l("Delme sayısı", "Pierces", "Einstiche") },
            amount: Money::of(work.pierces as f64 * process.per_pierce),
            how: format!("{} × {}", work.pierces, t.p(process.per_pierce)),
        },
    ]);
    let mut k = 0;
    lines.retain(|l| {
        k += 1;
        k <= from || l.amount.0 != 0
    });
    let cutting: Money = lines[from..].iter().map(|l| l.amount).sum();
    if cutting.0 == 0 {
        missing("machine", &mut c.missing);
    }

    // ——— kenar bandı ve ek işlem: parçanın kendi üstüne yazılır
    let mut extra = vec![Money(0); parts.len()];
    let mut hows = vec![vec![]; parts.len()];
    let mut bands: BTreeMap<String, (f64, Money, f64)> = BTreeMap::new();
    let mut extras: BTreeMap<(String, i64), (f64, Money)> = BTreeMap::new();
    for (i, (u, n)) in parts.iter().enumerate() {
        let Some(part) = p.parts.iter().find(|x| x.id == u.id) else { continue };
        let net = p.shape(&part.shape)?.size;
        let f = &part.finish;
        let lengths = f.band_lengths(net, process.band_spare);
        let mut on: BTreeMap<&str, f64> = BTreeMap::new();
        for k in 0..SIDES {
            if let Some(b) = &f.bands[k] {
                *on.entry(b.name.trim()).or_default() += lengths[k];
            }
        }
        for (name, mm) in on {
            let list = s.materials.iter().filter(|m| m.kind == Kind::Band);
            let rate = list
                .filter(|m| m.name.trim().to_lowercase() == name.to_lowercase())
                .find_map(|m| price(m, 0.0, [0.0; 2]))
                .filter(|x| matches!(x.per, Per::M | Per::Ft));
            let rate = rate.map_or(0.0, |x| if x.per == Per::Ft { x.value / 0.3048 } else { x.value });
            if rate == 0.0 {
                missing("band", &mut c.missing);
            }
            let metres = (mm / 1000.0 * f64::from(*n) * 1e6).round() / 1e6;
            let amount = Money::of(metres * rate);
            extra[i].0 += amount.0;
            hows[i].push(format!("{name}: {} m × {}", t.n(metres, 3), t.p(rate)));
            let e = bands.entry(name.to_owned()).or_default();
            (e.0, e.1.0, e.2) = (e.0 + metres, e.1.0 + amount.0, rate);
        }
        for e in f.extras.iter().filter(|e| e.count > 0.0) {
            let many = e.count * f64::from(*n);
            let amount = Money::of(many * e.price);
            extra[i].0 += amount.0;
            hows[i].push(format!("{}: {} × {}", e.name, t.n(many, 3), t.p(e.price)));
            let x = extras.entry((e.name.trim().to_owned(), (e.price * 1e4).round() as i64)).or_default();
            (x.0, x.1.0) = (x.0 + many, x.1.0 + amount.0);
        }
    }
    let title = t.l("Kenar bandı", "Edge band", "Kantenband");
    lines.extend(bands.into_iter().map(|(name, (m, amount, rate))| Line {
        id: "band",
        name: format!("{title}: {name}"),
        amount,
        how: format!("{} m × {}", t.n(m, 3), t.p(rate)),
    }));
    lines.extend(extras.into_iter().map(|((name, rate), (n, amount))| Line {
        id: "extra",
        name,
        amount,
        how: format!("{} × {}", t.n(n, 3), t.p(rate as f64 / 1e4)),
    }));
    c.setup = Money::of(process.setup);
    if c.setup.0 > 0 && !parts.is_empty() {
        lines.push(Line {
            id: "setup",
            name: t.l("Hazırlık (parti başına)", "Setup (per batch)", "Rüsten (je Los)"),
            amount: c.setup,
            how: t.p(process.setup),
        });
    } else {
        c.setup = Money(0);
    }

    // ——— parçalara dağıtım
    let areas: Vec<f64> = (0..parts.len()).map(|i| shapes[i].area * count(i)).collect();
    let boxes: Vec<f64> = (0..parts.len()).map(|i| shapes[i].size[0] * shapes[i].size[1] * count(i)).collect();
    let (weights, basis) = match waste {
        Waste::Net | Waste::Job => (&areas, t.l("net alan", "net area", "Nettofläche")),
        Waste::Weight => (&areas, t.l("ağırlık", "weight", "Gewicht")),
        Waste::Box => (&boxes, t.l("çevreleyen dikdörtgen", "bounding rectangle", "umschließendes Rechteck")),
    };
    let sum: f64 = weights.iter().sum::<f64>().max(1e-9);
    let own_material = if waste == Waste::Job && c.gross > 0.0 { Money::of(plates.unwrap_or_default().value() * c.net / c.gross) } else { material };
    c.waste_line = Money(material.0 - own_material.0);
    let shares = share(own_material, weights);
    // Kesim, parçanın kendi kesim süresi oranında; testerede çevre, çubukta adet oranında.
    let bar = slabs.iter().any(|s| s.nest.method == Method::Bar);
    let effort: Vec<f64> = (0..parts.len())
        .map(|i| {
            count(i)
                * if bar {
                    1.0
                } else if sawn {
                    shapes[i].size[0] + shapes[i].size[1]
                } else {
                    pace.seconds(&works[i]).max(1e-9)
                }
        })
        .collect();
    let effort_name = if bar {
        t.l("adet", "quantity", "Stückzahl")
    } else if sawn {
        t.l("kenar boyu", "side length", "Kantenlänge")
    } else {
        t.l("kesim süresi", "cutting time", "Schnittzeit")
    };
    let efforts: f64 = effort.iter().sum::<f64>().max(1e-9);
    let cuts = share(cutting, &effort);
    let percent = |v: f64| lang.percent(&t.n(v * 100.0, 3));
    c.parts = (0..parts.len())
        .map(|i| {
            let (u, n) = parts[i];
            PartCost {
                id: u.id,
                name: u.name.clone(),
                code: u.tag.code.clone(),
                count: n,
                material: shares[i],
                cutting: cuts[i],
                extra: extra[i],
                total: Money(shares[i].0 + cuts[i].0 + extra[i].0),
                seconds: if sawn { 0.0 } else { pace.seconds(&works[i]) },
                how: [
                    format!("{} × {} ({basis})", t.m(own_material), percent(weights[i] / sum)),
                    format!("{} × {} ({effort_name})", t.m(cutting), percent(effort[i] / efforts)),
                    hows[i].join(" + "),
                ],
            }
        })
        .collect();
    c.total = lines.iter().map(|l| l.amount).sum();
    c.lines = lines;
    Ok(c)
}

/// (malzeme + kesim + hazırlık + ek işlem) × genel gider × kâr − iskonto + KDV.
pub fn quoted(c: &Cost, q: &Quote, s: &Settings, lang: Lang) -> Quoted {
    let currency = if q.currency.is_empty() { &s.currency } else { &q.currency };
    let t = Text { lang, symbol: symbol(currency).to_owned() };
    let percent = |v: f64| lang.percent(&t.n(v, 3));
    let rate = (1.0 + q.overhead / 100.0) * (1.0 + q.profit / 100.0);
    let grown = |m: Money, n: f64| {
        let unit = Money::of(m.value() / n * rate);
        (unit, Money::of(unit.value() * n))
    };
    let how = |m: Money, n: f64, unit: Money| {
        let by = if n == 1.0 { String::new() } else { format!(" / {}", t.n(n, 3)) };
        format!("{}{by} × {} × {} = {}", t.m(m), t.n(1.0 + q.overhead / 100.0, 4), t.n(1.0 + q.profit / 100.0, 4), t.m(unit))
    };
    let mut rows: Vec<QuoteRow> = c
        .parts
        .iter()
        .map(|p| {
            let n = f64::from(p.count.max(1));
            let (unit, amount) = grown(p.total, n);
            QuoteRow { part: Some(p.id), name: p.name.clone(), code: p.code.clone(), count: n, price: unit, amount, how: how(p.total, n, unit) }
        })
        .collect();
    for (m, name) in [(c.waste_line, t.l("Malzeme firesi", "Material waste", "Materialverschnitt")), (c.setup, t.l("Hazırlık", "Setup", "Rüsten"))] {
        if m.0 != 0 {
            let (unit, amount) = grown(m, 1.0);
            rows.push(QuoteRow { part: None, name, code: String::new(), count: 1.0, price: unit, amount, how: how(m, 1.0, unit) });
        }
    }
    let sold: Money = rows.iter().map(|r| r.amount).sum();
    for i in q.items.iter().filter(|i| !i.name.trim().is_empty() && i.count > 0.0) {
        let unit = Money::of(i.price);
        let amount = Money::of(unit.value() * i.count);
        rows.push(QuoteRow {
            part: None,
            name: i.name.trim().into(),
            code: String::new(),
            count: i.count,
            price: unit,
            amount,
            how: format!("{} × {}", t.n(i.count, 3), t.m(unit)),
        });
    }
    let subtotal: Money = rows.iter().map(|r| r.amount).sum();
    let discount = Money::of(subtotal.value() * q.discount / 100.0);
    let net = Money(subtotal.0 - discount.0);
    let vat = Money::of(net.value() * q.vat / 100.0);
    let overhead = Money::of(c.total.value() * q.overhead / 100.0);
    let base = Money(c.total.0 + overhead.0);
    let profit = Money::of(base.value() * q.profit / 100.0);
    let step = |id, name: String, amount: Money, how: String| Line { id, name, amount, how };
    let extra = Money(subtotal.0 - sold.0);
    let mut steps = vec![
        step("cost", t.l("Maliyet", "Cost", "Kosten"), c.total, String::new()),
        step("overhead", t.l("Genel gider", "Overhead", "Gemeinkosten"), overhead, format!("{} × {}", t.m(c.total), percent(q.overhead))),
        step("profit", t.l("Kâr", "Profit", "Gewinn"), profit, format!("{} × {}", t.m(base), percent(q.profit))),
        step(
            "rounding",
            t.l("Birim fiyat yuvarlaması", "Unit price rounding", "Rundung der Stückpreise"),
            Money(sold.0 - base.0 - profit.0),
            t.l(
                "satırların toplamı − (maliyet + genel gider + kâr)",
                "sum of rows − (cost + overhead + profit)",
                "Summe der Zeilen − (Kosten + Gemeinkosten + Gewinn)",
            ),
        ),
        step("items", t.l("Ek kalemler", "Extra items", "Weitere Posten"), extra, String::new()),
        step("discount", t.l("İskonto", "Discount", "Rabatt"), Money(-discount.0), format!("{} × {}", t.m(subtotal), percent(q.discount))),
        step("vat", t.l("KDV", "VAT", "MwSt."), vat, format!("{} × {}", t.m(net), percent(q.vat))),
    ];
    steps.retain(|s| s.amount.0 != 0 || s.id == "cost" || s.id == "vat");
    Quoted { rows, steps, subtotal, discount, net, vat, total: Money(net.0 + vat.0), currency: currency.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kurus_yuvarlama_ve_dagitim() {
        assert_eq!((Money::of(1.005), Money::of(-1.005), Money::of(2.675)), (Money(101), Money(-101), Money(268)));
        assert_eq!(Money(123_456_789).text(Lang::Tr), "1.234.567,89");
        assert_eq!(Money(-5).text(Lang::En), "-0.05");
        let s = share(Money(100), &[1.0, 1.0, 1.0]);
        assert_eq!(s.iter().map(|m| m.0).sum::<i64>(), 100);
        assert!(s.iter().all(|m| (33..=34).contains(&m.0)));
        assert_eq!(share(Money(-7), &[2.0, 1.0]).iter().copied().sum::<Money>(), Money(-7));
    }

    #[test]
    fn fiyat_once_tam_olcu_sonra_kalinlik_sonra_varsayilan() {
        let e = |value, thickness, size| Price { value, per: Per::M2, thickness, size };
        let m = Material {
            name: "MDF".into(),
            prices: vec![e(1.0, None, None), e(2.0, Some(18.0), None), e(3.0, Some(18.0), Some([2800.0, 2070.0])), e(4.0, None, Some([2440.0, 1220.0]))],
            ..Default::default()
        };
        let v = |t, s| price(&m, t, s).map(|x| x.value);
        assert_eq!(v(18.0, [2070.0, 2800.0]), Some(3.0));
        assert_eq!(v(18.0, [1000.0, 1000.0]), Some(2.0));
        assert_eq!(v(16.0, [2440.0, 1220.0]), Some(4.0));
        assert_eq!(v(16.0, [2800.0, 2070.0]), Some(1.0));
    }
}
