//! Parçanın teknik resmi: ölçek, ölçüler, delik tablosu, antet ve yan bilgiler. Kullanıcının
//! düzenlemeleri [`Sheet`] içinde saklanır; geri kalan her şey parçadan yeniden hesaplanır.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use snp_geom::{Path, Point, Segment, dist, parts::Shape};
use snp_import::Op;

use crate::{
    dims::{self, Dim, DimKind, Space, View},
    frame::{BLOCK, Brand, Frame, Lang, Paper, Title, cell},
    page::{BLACK, GRAY, Page, Pen, Text, WHITE, circle, fit, pen, wrap},
    table::{date, number},
};

/// Bu sayıdan çok delikte konumlar ölçüyle değil tabloyla verilir.
const FEW: usize = 8;
/// Bu sayıdan çok delik tek tek yazılmaz; yalnız çapa göre özet verilir.
const MANY: usize = 600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    #[default]
    First,
    Third,
    None,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Revision {
    pub zone: String,
    pub revision: String,
    pub text: String,
    pub date: String,
    pub by: String,
}

/// Bir parçanın resim ayarları ve elle yapılan değişiklikler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    pub paper: Paper,
    /// Yalnız A4'te anlamlı; A3–A0 her zaman yataydır.
    pub landscape: bool,
    /// Boşsa sığan en büyük standart ölçek.
    pub scale: Option<f64>,
    /// Boş alanlar projeden ve firmadan dolar.
    pub title: Title,
    pub projection: Projection,
    pub tolerance: String,
    pub quality: String,
    pub notes: String,
    pub revisions: Vec<Revision>,
    pub parts_list: bool,
    /// Boşsa delik sayısına göre.
    pub hole_table: Option<bool>,
    /// Değiştirilen veya eklenen ölçüler; diğerleri kendiliğinden gelir.
    pub dims: Vec<Dim>,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            landscape: false,
            scale: None,
            title: Title::default(),
            projection: Projection::First,
            tolerance: String::new(),
            quality: String::new(),
            notes: String::new(),
            revisions: vec![],
            parts_list: true,
            hole_table: None,
            dims: vec![],
        }
    }
}

/// Resmi çizilecek parça ve iş bilgisi.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    pub shape: &'a Shape,
    pub ops: &'a [Op],
    pub name: &'a str,
    pub code: &'a str,
    pub quantity: usize,
    pub material: &'a str,
    pub grade: &'a str,
    pub thickness: f64,
    pub density: f64,
}

impl Subject<'_> {
    pub fn material(&self) -> String {
        [self.material, self.grade].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
    }
    /// Net ağırlık (kg); kalınlık veya yoğunluk bilinmiyorsa boş.
    pub fn mass(&self) -> Option<f64> {
        mass(self.shape.area, self.thickness, self.density)
    }
}

pub fn mass(area: f64, thickness: f64, density: f64) -> Option<f64> {
    (thickness > 0.0 && density > 0.0).then_some(area * thickness * density / 1e6)
}

#[derive(Clone, Debug)]
pub struct Drawing {
    pub pages: Vec<Page>,
    /// Çizilen bütün ölçüler, gizlenenler dahil: arayüz bunlarla çalışır.
    pub dims: Vec<Dim>,
    pub view: View,
    pub scale: f64,
    /// Ölçü eklerken yapışılacak noktalar (parça milimetresi).
    pub snaps: Vec<Point>,
    /// Toleranstaki standart yürürlükten kalkmış.
    pub withdrawn: bool,
}

/// ISO 5455 dizisi.
pub const SCALES: [f64; 19] = [50.0, 20.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001, 0.0005, 0.0002, 0.0001, 0.00005];

pub fn ratio(scale: f64) -> String {
    let show = |v: f64| number(v, 2, Lang::En);
    if scale >= 1.0 { format!("{}:1", show(scale)) } else { format!("1:{}", show(1.0 / scale)) }
}

/// Kutuya sığan en büyük standart ölçek.
pub fn best_scale(size: [f64; 2], room: [f64; 2]) -> f64 {
    let fit = (room[0] / size[0].max(1e-6)).min(room[1] / size[1].max(1e-6));
    SCALES.into_iter().find(|s| *s <= fit * (1.0 + 1e-9)).unwrap_or(SCALES[SCALES.len() - 1])
}

/// ISO 2768-1:1989 (ve eski 2768-2) 9 Kasım 2026'da yürürlükten kalktı.
pub fn withdrawn(tolerance: &str) -> bool {
    tolerance.contains("2768") && !tolerance.contains("2026")
}

// ---------------------------------------------------------------- özellikler

/// Kapalı çizgi çember mi? Çokgenle çizilmiş daireler de tanınır.
pub fn round(p: &Path) -> Option<(Point, f64)> {
    let b = p.bounds();
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let (c, r) = ([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], (w + h) / 4.0);
    let slack = (r * 0.004).clamp(0.01, 0.1);
    if (w - h).abs() > 2.0 * slack || r <= 0.0 {
        return None;
    }
    let points = p.flatten(slack / 4.0);
    (points.len() >= 10 && points.iter().all(|q| (dist(c, *q) - r).abs() <= slack)).then_some((c, r))
}

#[derive(Clone, Debug)]
struct Hole {
    at: Point,
    /// Yuvarlaksa çap.
    round: Option<f64>,
    size: [f64; 2],
}

impl Hole {
    fn key(&self) -> (bool, i64, i64) {
        let k = |v: f64| (v * 100.0).round() as i64;
        match self.round {
            Some(d) => (true, k(d), 0),
            None => (false, k(self.size[0]), k(self.size[1])),
        }
    }
    fn label(&self, lang: Lang) -> String {
        match self.round {
            Some(d) => format!("Ø{}", number(d, 2, lang)),
            None => format!("{} × {}", number(self.size[0], 2, lang), number(self.size[1], 2, lang)),
        }
    }
}

/// Eş aralıklı delik çemberi: merkez ve yarıçap.
fn bolt_circle(at: &[Point], centers: &[Point]) -> Option<(Point, f64)> {
    let n = at.len();
    if n < 3 {
        return None;
    }
    let c = [0, 1].map(|k| at.iter().map(|p| p[k]).sum::<f64>() / n as f64);
    let r = dist(c, at[0]);
    let mut angles: Vec<f64> = at.iter().map(|p| (p[1] - c[1]).atan2(p[0] - c[0])).collect();
    angles.sort_by(f64::total_cmp);
    let step = std::f64::consts::TAU / n as f64;
    let even = angles.windows(2).all(|w| (w[1] - w[0] - step).abs() < 0.01);
    let same = at.iter().all(|p| (dist(c, *p) - r).abs() < 0.05);
    // Kare dizilmiş dört delik de çembere uyar; ortasında bir merkez yoksa çember sayılmaz.
    (r > 1.0 && even && same && (n >= 5 || centers.iter().any(|q| dist(*q, c) < 0.05))).then_some((c, r))
}

struct Features {
    /// Dış hat tam çemberse.
    disc: Option<(Point, f64)>,
    holes: Vec<Hole>,
    /// Yarıçapa göre köşe yuvarlatmaları: (yarıçap, [(merkez, yay ortası)]).
    radii: Vec<(f64, Vec<(Point, Point)>)>,
    /// Dış hattın ara kenarları: (konum, o kenarda bir nokta).
    steps: [Vec<(f64, Point)>; 2],
    bends: [Vec<(f64, Point)>; 2],
}

fn features(s: &Shape, ops: &[Op]) -> Features {
    let disc = round(&s.outer);
    let holes = s
        .holes
        .iter()
        .map(|h| {
            let b = h.bounds();
            match round(h) {
                Some((at, r)) => Hole { at, round: Some((2.0 * r * 1000.0).round() / 1000.0), size: [2.0 * r; 2] },
                None => Hole { at: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], round: None, size: [b[2] - b[0], b[3] - b[1]] },
            }
        })
        .collect();
    let mut radii: BTreeMap<i64, Vec<(Point, Point)>> = BTreeMap::new();
    let mut steps: [Vec<(f64, Point)>; 2] = Default::default();
    if disc.is_none() {
        let mut from = s.outer.curve.start;
        for g in &s.outer.curve.segments {
            match g {
                Segment::Arc { center, radii: [a, b], rotation, start, sweep } if (a - b).abs() < 1e-6 * a.max(1.0) && (0.15..3.2).contains(&sweep.abs()) => {
                    let t = rotation + start + sweep / 2.0;
                    radii.entry((a * 100.0).round() as i64).or_default().push((*center, [center[0] + a * t.cos(), center[1] + a * t.sin()]));
                }
                Segment::Line { to } => {
                    for k in 0..2 {
                        // Düşey kenar x konumu, yatay kenar y konumu verir.
                        let long = (to[1 - k] - from[1 - k]).abs();
                        let at = to[k];
                        if (to[k] - from[k]).abs() < 0.005 && long > 0.04 * s.size[1 - k] && at > 0.01 && at < s.size[k] - 0.01 {
                            let near = if to[1 - k] > from[1 - k] { *to } else { from };
                            match steps[k].iter_mut().find(|q| (q.0 - at).abs() < 0.01) {
                                Some(q) if q.1[1 - k] < near[1 - k] => q.1 = near,
                                Some(_) => {}
                                None => steps[k].push((at, near)),
                            }
                        }
                    }
                }
                _ => {}
            }
            from = g.end();
        }
    }
    let mut bends: [Vec<(f64, Point)>; 2] = Default::default();
    for l in s.lines.iter().filter(|l| ops.get(l.style) == Some(&Op::Bend)) {
        let (a, b) = (l.curve.start, l.end());
        for k in 0..2 {
            if (a[k] - b[k]).abs() < 0.01 && (a[1 - k] - b[1 - k]).abs() > 0.5 && !bends[k].iter().any(|q| (q.0 - a[k]).abs() < 0.01) {
                bends[k].push((a[k], if a[1 - k] > b[1 - k] { a } else { b }));
            }
        }
    }
    let mut radii: Vec<_> = radii.into_iter().map(|(r, at)| (r as f64 / 100.0, at)).collect();
    radii.sort_by_key(|r| std::cmp::Reverse(r.1.len()));
    Features { disc, holes, radii, steps, bends }
}

fn snaps(s: &Shape) -> Vec<Point> {
    let mut out = vec![[0.0, 0.0], [s.size[0], 0.0], s.size, [0.0, s.size[1]]];
    for p in s.paths() {
        match round(p) {
            Some((c, r)) => out.extend([c, [c[0] + r, c[1]], [c[0], c[1] + r], [c[0] - r, c[1]], [c[0], c[1] - r]]),
            None => {
                let b = p.bounds();
                out.extend([[(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], p.curve.start]);
                for g in &p.curve.segments {
                    out.push(g.end());
                    if let Segment::Arc { center, .. } = g {
                        out.push(*center);
                    }
                }
            }
        }
    }
    let round = |p: &Point| (p[0] * 100.0).round() as i64;
    out.sort_by_key(|p| (round(p), (p[1] * 100.0).round() as i64));
    out.dedup_by(|a, b| dist(*a, *b) < 0.005);
    out.truncate(4000);
    out
}

// ---------------------------------------------------------------- ölçü listesi

/// Oklu ölçü, gösterebileceği (merkez, yarıçap) özellikler ve her yöne çekilip çekilemeyeceği.
type Leader = (Dim, Vec<(Point, f64)>, bool);
/// Revizyon tablosunun sütunu: genişlik, başlık, içerik.
type RevisionColumn<'a> = (f64, &'a str, fn(&Revision) -> String);

/// Kenar ölçüleri (dört yan, kısa olandan uzuna) ve oklu ölçüler (hedefleriyle).
struct Plan {
    linear: Vec<Dim>,
    leaders: Vec<Leader>,
    /// Delik çemberleri: (merkez, yarıçap).
    circles: Vec<(Point, f64)>,
    table: bool,
}

fn plan(f: &Features, size: [f64; 2], outer: &[Point], hole_table: Option<bool>, lang: Lang) -> Plan {
    let mut linear = Vec::new();
    let mut leaders = Vec::new();
    let mut circles = Vec::new();
    let auto = |id: String, kind, a, b| Dim { id, kind, a, b, auto: true, ..Default::default() };
    // Sınır noktalarından, ölçünün konacağı kenara en yakın olanı.
    let edge = |k: usize, value: f64, low: bool| {
        let it = outer.iter().filter(|p| (p[k] - value).abs() < 0.02);
        let by = |a: &&Point, b: &&Point| a[1 - k].total_cmp(&b[1 - k]);
        let found = if low { it.min_by(by) } else { it.max_by(by) };
        found.copied().unwrap_or(if k == 0 { [value, 0.0] } else { [0.0, value] })
    };
    let mut groups: BTreeMap<(bool, i64, i64), Vec<&Hole>> = BTreeMap::new();
    f.holes.iter().for_each(|h| groups.entry(h.key()).or_default().push(h));
    let mut centers: Vec<Point> = f.holes.iter().filter(|h| h.round.is_some()).map(|h| h.at).collect();
    centers.extend(f.disc.map(|d| d.0));
    let mut placed: Vec<&Hole> = Vec::new();
    for g in groups.values() {
        let at: Vec<Point> = g.iter().map(|h| h.at).collect();
        match bolt_circle(&at, &centers).filter(|_| g[0].round.is_some()) {
            Some(c) => circles.push(c),
            None => placed.extend(g.iter().filter(|h| f.disc.is_none_or(|d| dist(d.0, h.at) > 0.01))),
        }
    }
    // Çemberin merkezi de konumlanmalı; ortasında delik veya dış çember varsa zaten bellidir.
    let loose: Vec<Point> = circles.iter().map(|c| c.0).filter(|c| centers.iter().all(|q| dist(*q, *c) > 0.05)).collect();
    let positions = |k: usize| {
        let mut out: Vec<(f64, Point)> = Vec::new();
        for p in placed.iter().map(|h| h.at).chain(loose.iter().copied()) {
            match out.iter_mut().find(|q| (q.0 - p[k]).abs() < 0.01) {
                Some(q) if q.1[1 - k] > p[1 - k] => q.1 = p,
                Some(_) => {}
                None => out.push((p[k], p)),
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    };
    let (xs, ys) = (positions(0), positions(1));
    let table = hole_table.unwrap_or(f.holes.len() > FEW && placed.len() > 1 || xs.len() > 5 || ys.len() > 5);
    if !table {
        linear.extend(xs.iter().map(|(x, p)| auto(format!("x{x:.2}"), DimKind::Bottom, edge(0, 0.0, true), *p)));
        linear.extend(ys.iter().map(|(y, p)| auto(format!("y{y:.2}"), DimKind::Left, edge(1, 0.0, true), *p)));
    }
    match f.disc {
        Some((c, r)) => {
            let d = Dim { text: "Ø<>".into(), ..auto("w".into(), DimKind::Bottom, [c[0] - r, c[1]], [c[0] + r, c[1]]) };
            linear.push(d);
        }
        None => {
            linear.push(auto("w".into(), DimKind::Bottom, edge(0, 0.0, true), edge(0, size[0], true)));
            linear.push(auto("h".into(), DimKind::Left, edge(1, 0.0, true), edge(1, size[1], true)));
        }
    }
    for (k, side) in [(0, DimKind::Top), (1, DimKind::Right)] {
        let mut all: Vec<_> = f.steps[k].iter().take(6).map(|q| ("s", q)).chain(f.bends[k].iter().take(10).map(|q| ("b", q))).collect();
        all.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
        all.dedup_by(|a, b| (a.1.0 - b.1.0).abs() < 0.01);
        let axis = if k == 0 { 'x' } else { 'y' };
        linear.extend(all.into_iter().map(|(what, (v, p))| auto(format!("{what}{axis}{v:.2}"), side, edge(k, 0.0, false), *p)));
    }
    if !table {
        for (key, g) in groups.iter().take(12) {
            let d =
                Dim { count: g.len() as u32, ..auto(format!("d{}_{}", key.1, key.2), if key.0 { DimKind::Diameter } else { DimKind::Note }, g[0].at, g[0].at) };
            let d = if key.0 { d } else { Dim { text: g[0].label(lang), ..d } };
            leaders.push((d, g.iter().map(|h| (h.at, h.size[0].min(h.size[1]) / 2.0)).collect(), true));
        }
    }
    for (i, c) in circles.iter().enumerate() {
        leaders.push((auto(format!("c{i}"), DimKind::Diameter, c.0, c.0), vec![*c], true));
    }
    for (r, at) in f.radii.iter().take(6) {
        let d = Dim { count: at.len() as u32, ..auto(format!("r{r:.2}"), DimKind::Radius, at[0].0, at[0].1) };
        // Yay ortasından geçen yön: dışbükey köşede dışarı, içbükeyde malzemeye doğru.
        leaders.push((d, at.iter().map(|(c, m)| (*c, dist(*c, *m))).collect(), false));
    }
    Plan { linear, leaders, circles, table }
}

// ---------------------------------------------------------------- sayfa

const TABLE_COLUMN: f64 = 60.0;
const ROW: f64 = 5.0;

struct HoleRow {
    tag: String,
    at: Point,
    label: String,
}

/// Aynı ölçüdeki delikler aynı harfi alır: A1, A2, B1…
fn hole_rows(f: &Features, lang: Lang) -> Vec<HoleRow> {
    let mut groups: BTreeMap<(bool, i64, i64), Vec<&Hole>> = BTreeMap::new();
    f.holes.iter().for_each(|h| groups.entry(h.key()).or_default().push(h));
    let mut out = Vec::new();
    for (i, g) in groups.values_mut().enumerate() {
        g.sort_by(|a, b| {
            ((a.at[1] * 10.0).round() as i64, (a.at[0] * 10.0).round() as i64).cmp(&((b.at[1] * 10.0).round() as i64, (b.at[0] * 10.0).round() as i64))
        });
        let letter = if i < 26 {
            char::from(b'A' + i as u8).to_string()
        } else {
            format!("{}{}", char::from(b'A' + (i / 26 - 1) as u8 % 26), char::from(b'A' + (i % 26) as u8))
        };
        out.extend(g.iter().enumerate().map(|(n, h)| HoleRow { tag: format!("{letter}{}", n + 1), at: h.at, label: h.label(lang) }));
    }
    out
}

fn hole_table(p: &mut Page, x: f64, y: f64, rows: &[HoleRow], lang: Lang) {
    const AT: [f64; 5] = [0.0, 12.0, 28.0, 44.0, TABLE_COLUMN - 2.0];
    let h = ROW * (rows.len() + 1) as f64;
    p.rect(x, y, AT[4], h, Some(WHITE), Some(pen(0.35)));
    for (i, name) in [lang.of("Delik", "Hole", "Loch"), "X", "Y", lang.of("Ölçü", "Size", "Maß")].into_iter().enumerate() {
        p.text(Text::new((x + AT[i] + x + AT[i + 1]) / 2.0, y + 3.6, 2.8, name).bold(true).center());
        if i > 0 {
            p.line([x + AT[i], y], [x + AT[i], y + h], pen(0.18));
        }
    }
    for (i, r) in rows.iter().enumerate() {
        let top = y + ROW * (i + 1) as f64;
        p.line([x, top], [x + AT[4], top], pen(if i == 0 { 0.35 } else { 0.13 }));
        let n = |v: f64| number(v, 2, lang);
        p.text(Text::new(x + 6.0, top + 3.6, 2.8, &r.tag).bold(true).center());
        p.text(Text::new(x + AT[2] - 1.5, top + 3.6, 2.8, n(r.at[0])).right());
        p.text(Text::new(x + AT[3] - 1.5, top + 3.6, 2.8, n(r.at[1])).right());
        p.text(Text::new(x + AT[4] - 1.0, top + 3.6, 2.8, fit(&r.label, 2.8, false, 13.0)).right());
    }
}

/// Yan şerit: ölçek, projeksiyon, kütle, malzeme, kalınlık, tolerans, kesim kalitesi.
fn strip(p: &mut Page, [x, y]: Point, side: bool, s: &Sheet, part: &Subject, scale: &str, lang: Lang) {
    let l = |tr, en, de| lang.of(tr, en, de);
    let mass = part.mass().map_or_else(|| "–".into(), |m| format!("{} kg", number(m, if m < 10.0 { 3 } else { 2 }, lang)));
    let thick = if part.thickness > 0.0 { format!("{} mm", number(part.thickness, 2, lang)) } else { "–".into() };
    let or = |v: &str| if v.trim().is_empty() { "–".to_owned() } else { v.to_owned() };
    let boxes: Vec<([f64; 4], &str, String)> = if side {
        vec![
            ([0.0, 0.0, 22.0, 13.0], l("Ölçek", "Scale", "Maßstab"), scale.into()),
            ([22.0, 0.0, 26.0, 13.0], l("Projeksiyon", "Projection", "Projektion"), String::new()),
            ([48.0, 0.0, 22.0, 13.0], l("Kütle", "Mass", "Masse"), mass),
            ([0.0, 13.0, 48.0, 9.0], l("Malzeme", "Material", "Material"), or(&part.material())),
            ([48.0, 13.0, 22.0, 9.0], l("Kalınlık", "Thickness", "Dicke"), thick),
            ([0.0, 22.0, 70.0, 9.0], l("Genel tolerans", "General tolerance", "Allgemeintoleranz"), or(&s.tolerance)),
            ([0.0, 31.0, 70.0, 9.0], l("Kesim kalitesi", "Cut quality", "Schnittgüte"), or(&s.quality)),
        ]
    } else {
        vec![
            ([0.0, 0.0, 25.0, 13.0], l("Ölçek", "Scale", "Maßstab"), scale.into()),
            ([25.0, 0.0, 27.0, 13.0], l("Projeksiyon", "Projection", "Projektion"), String::new()),
            ([52.0, 0.0, 68.0, 13.0], l("Malzeme", "Material", "Material"), or(&part.material())),
            ([120.0, 0.0, 28.0, 13.0], l("Kalınlık", "Thickness", "Dicke"), thick),
            ([148.0, 0.0, 32.0, 13.0], l("Kütle", "Mass", "Masse"), mass),
            ([0.0, 13.0, 90.0, 9.0], l("Genel tolerans", "General tolerance", "Allgemeintoleranz"), or(&s.tolerance)),
            ([90.0, 13.0, 90.0, 9.0], l("Kesim kalitesi", "Cut quality", "Schnittgüte"), or(&s.quality)),
        ]
    };
    let (w, h) = if side { (70.0, 40.0) } else { (180.0, 22.0) };
    p.rect(x, y, w, h, Some(WHITE), None);
    for ([bx, by, bw, bh], label, value) in &boxes {
        cell(p, [x + bx, y + by, *bw, *bh], label, value, if *bh > 10.0 { 4.0 } else { 3.2 });
        if value.is_empty() {
            symbol(p, [x + bx + bw / 2.0, y + by + 7.9], s.projection);
        }
    }
    p.rect(x, y, w, h, None, Some(pen(0.7)));
}

/// Projeksiyon simgesi (ISO 5456-2 oranları: küçük çap h, büyük çap ve boy 2h).
fn symbol(p: &mut Page, c: Point, kind: Projection) {
    let h = 3.5;
    let line = pen(h / 10.0);
    // Koninin dar ucu solda; birinci açıda solda, üçüncü açıda sağda durur.
    let (cone, rings) = match kind {
        Projection::First => (c[0] - 9.5, c[0] + 5.5),
        Projection::Third => (c[0] + 2.5, c[0] - 5.5),
        Projection::None => return p.text(Text::new(c[0], c[1] + 1.4, 4.0, "–").center()),
    };
    let y = c[1];
    p.poly(&[[cone, y - h / 2.0], [cone + 2.0 * h, y - h], [cone + 2.0 * h, y + h], [cone, y + h / 2.0]], true, None, Some(line));
    p.circle([rings, y], h, None, Some(line));
    p.circle([rings, y], h / 2.0, None, Some(line));
    let axis = pen(0.13).dash(&[1.6, 0.5, 0.3, 0.5]);
    p.line([cone - 1.0, y], [cone + 2.0 * h + 1.0, y], axis);
    p.line([rings - h - 1.0, y], [rings + h + 1.0, y], axis);
    p.line([rings, y - h - 0.7], [rings, y + h + 0.7], axis);
}

/// Parça listesi: başlığı antete bitişik, satırlar yukarı doğru. Kapladığı yüksekliği döndürür.
fn parts_list(p: &mut Page, x: f64, bottom: f64, part: &Subject, lang: Lang) -> f64 {
    let l = |tr, en, de| lang.of(tr, en, de);
    let n = |v: f64| number(v, 2, lang);
    let mass = part.mass().map_or_else(String::new, |m| number(m, 3, lang));
    let columns = [
        (10.0, l("Poz.", "Item", "Pos."), "1".to_owned()),
        (12.0, l("Adet", "Qty", "Menge"), part.quantity.to_string()),
        (33.0, l("Parça no", "Part number", "Teilenummer"), part.code.to_owned()),
        (53.0, l("Ad", "Part name", "Benennung"), part.name.to_owned()),
        (30.0, l("Malzeme", "Material", "Material"), part.material()),
        (27.0, l("Ölçü (mm)", "Size (mm)", "Maß (mm)"), format!("{} × {}", n(part.shape.size[0]), n(part.shape.size[1]))),
        (15.0, l("Kütle (kg)", "Mass (kg)", "Masse (kg)"), mass),
    ];
    let (head, row) = (5.0, 6.0);
    let top = bottom - head - row;
    p.rect(x, top, BLOCK[0], head + row, Some(WHITE), Some(pen(0.35)));
    p.line([x, bottom - head], [x + BLOCK[0], bottom - head], pen(0.35));
    let mut at = x;
    for (w, name, value) in columns {
        if at > x {
            p.line([at, top], [at, bottom], pen(0.18));
        }
        p.text(Text::new(at + 1.2, bottom - 1.6, 2.2, name).color(GRAY).within(w - 2.0));
        p.text(Text::new(at + 1.2, bottom - head - 1.9, 2.9, value).within(w - 2.0));
        at += w;
    }
    head + row
}

/// Revizyon tablosu sağ üst köşede; kapladığı yüksekliği döndürür.
fn revisions(p: &mut Page, right: f64, y: f64, all: &[Revision], lang: Lang) -> f64 {
    let l = |tr, en, de| lang.of(tr, en, de);
    let columns: [RevisionColumn; 5] = [
        (12.0, l("Bölge", "Zone", "Feld"), |r| r.zone.clone()),
        (10.0, l("Rev.", "Rev.", "Rev."), |r| r.revision.clone()),
        (56.0, l("Açıklama", "Description", "Beschreibung"), |r| r.text.clone()),
        (20.0, l("Tarih", "Date", "Datum"), |r| r.date.clone()),
        (22.0, l("Onay", "Approved", "Genehmigt"), |r| r.by.clone()),
    ];
    let w: f64 = columns.iter().map(|c| c.0).sum();
    let h = 5.0 * (all.len() + 1) as f64;
    let x = right - w;
    p.rect(x, y, w, h, Some(WHITE), Some(pen(0.35)));
    let mut at = x;
    for (cw, name, get) in columns {
        if at > x {
            p.line([at, y], [at, y + h], pen(0.18));
        }
        p.text(Text::new(at + 1.2, y + 3.5, 2.2, name).color(GRAY));
        for (i, r) in all.iter().enumerate() {
            let value = if name == columns[3].1 { date(&r.date, lang) } else { get(r) };
            p.text(Text::new(at + 1.2, y + 5.0 * (i + 1) as f64 + 3.6, 2.7, value).within(cw - 2.0));
        }
        at += cw;
    }
    for i in 1..=all.len() {
        p.line([x, y + 5.0 * i as f64], [right, y + 5.0 * i as f64], pen(if i == 1 { 0.35 } else { 0.13 }));
    }
    h
}

const AXIS: &[f64] = &[6.0, 1.0, 1.0, 1.0];
const BEND: &[f64] = &[7.0, 1.0, 1.0, 1.0, 1.0, 1.0];
const MARK: &[f64] = &[2.0, 0.8];

pub(crate) fn op_pen(op: Op, thick: f64, thin: f64) -> Pen {
    match op {
        Op::Bend => pen(thin).dash(BEND),
        Op::Mark => pen(thin).dash(MARK),
        _ => pen(thick),
    }
}

/// `title`: boş alanları doldurulmuş antet. Toplam sayfa sayısı boşsa kendiliğinden yazılır.
pub fn draw(part: &Subject, sheet: &Sheet, title: &Title, brand: &Brand, lang: Lang) -> Drawing {
    let l = |tr, en, de| lang.of(tr, en, de);
    let paper = sheet.paper;
    let portrait = paper.small() && !sheet.landscape;
    let (thick, thin) = paper.lines();
    let size = paper.text();
    let shape = part.shape;
    let f = features(shape, part.ops);
    let outer = shape.outer.flatten(0.01);
    let plan = plan(&f, shape.size, &outer, sheet.hole_table, lang);
    let holes = if plan.table { hole_rows(&f, lang) } else { vec![] };
    let summary = holes.len() > MANY;

    let mut frame = Frame::new(paper, portrait, true, lang);
    let inner = frame.inner;
    let block = [inner[2] - BLOCK[0], inner[3] - BLOCK[1]];
    let mut top = inner[1];
    let mut bottom = block[1] - if portrait { 22.0 } else { 0.0 };
    if sheet.parts_list {
        bottom -= parts_list(&mut frame.page, block[0], bottom, part, lang);
    }
    if !sheet.revisions.is_empty() {
        top += revisions(&mut frame.page, inner[2], inner[1], &sheet.revisions, lang);
    }

    // Notlar: yatayda antetin solunda yer varsa orada, yoksa çizim alanının altında.
    let left_room = block[0] - 70.0 - inner[0];
    let beside = !portrait && left_room >= 60.0;
    let note_width = if beside { left_room - 6.0 } else { inner[2] - inner[0] - 8.0 };
    let mut notes = vec![(
        l(
            "Ölçüler milimetredir. Resimden ölçü alınmaz.",
            "Dimensions in millimetres. Do not scale the drawing.",
            "Maße in Millimetern. Keine Maße aus der Zeichnung abnehmen.",
        )
        .to_owned(),
        None,
    )];
    let used = |op: Op| shape.lines.iter().any(|p| part.ops.get(p.style) == Some(&op));
    if used(Op::Bend) {
        notes.push((l("Büküm çizgisi", "Bend line", "Biegelinie").to_owned(), Some(Op::Bend)));
    }
    if used(Op::Mark) {
        notes.push((l("Markalama", "Marking", "Markierung").to_owned(), Some(Op::Mark)));
    }
    if summary {
        let mut groups: Vec<(String, usize)> = Vec::new();
        for h in &holes {
            match groups.iter_mut().find(|g| g.0 == h.label) {
                Some(g) => g.1 += 1,
                None => groups.push((h.label.clone(), 1)),
            }
        }
        let list = groups.iter().map(|g| format!("{}× {}", g.1, g.0)).collect::<Vec<_>>().join(", ");
        notes.push((
            format!(
                "{}: {list}. {}",
                l("Delikler", "Holes", "Löcher"),
                l("Konumlar DXF dosyasındadır.", "Positions are in the DXF file.", "Die Positionen stehen in der DXF-Datei.")
            ),
            None,
        ));
    }
    let note_size = 2.7;
    let mut lines: Vec<(String, Option<Op>)> = Vec::new();
    for (text, op) in notes.into_iter().chain((!sheet.notes.trim().is_empty()).then(|| (sheet.notes.clone(), None))) {
        lines.extend(wrap(&text, note_size, false, note_width).into_iter().map(|t| (t, op)));
    }
    lines.truncate(if beside { 8 } else { 6 });
    let note_top = if beside { block[1] + 5.0 } else { bottom - 4.2 * lines.len() as f64 };
    if !beside {
        bottom = note_top - 3.5;
    }
    for (i, (text, op)) in lines.iter().enumerate() {
        let y = note_top + 4.2 * i as f64;
        let mut x = inner[0] + 4.0;
        if let Some(op) = op {
            frame.page.line([x, y - 0.9], [x + 16.0, y - 0.9], op_pen(*op, thick, thin));
            x += 18.5;
        }
        frame.page.text(Text::new(x, y, note_size, text));
    }

    // Delik tablosu sağda; sığmayan satırlar ek sayfaya geçer.
    let room = [inner[2] - inner[0], bottom - top];
    let per = ((room[1] - 6.0) / ROW - 1.0).max(1.0) as usize;
    let side = if holes.is_empty() || summary { 0 } else { holes.len().div_ceil(per).min(((room[0] * 0.4 / TABLE_COLUMN) as usize).max(1)) };
    let shown = holes.len().min(per * side);
    if !summary {
        for (i, rows) in holes[..shown].chunks(per).enumerate() {
            hole_table(&mut frame.page, inner[2] - TABLE_COLUMN * (side - i) as f64 - 1.0, top + 3.0, rows, lang);
        }
    }
    let area = [inner[0] + 2.0, top + 2.0, inner[2] - 2.0 - TABLE_COLUMN * side as f64, bottom];

    // Ölçülerin kenarlarda isteyeceği yer, sonra ölçek.
    let (first, step) = (size * 2.3, size * 1.95);
    let levels = |k: DimKind| plan.linear.iter().filter(|d| d.kind == k).count();
    let margin = |k: DimKind| match levels(k) {
        0 => size * 1.6,
        n => first + step * (n - 1) as f64 + size * 0.8,
    };
    let mut m = [DimKind::Left, DimKind::Top, DimKind::Right, DimKind::Bottom].map(|k| margin(k) + size * 0.6);
    // Köşe yarıçapı ve kenardaki delik ölçülerinin yazısı dışarı taşar.
    if !plan.leaders.is_empty() {
        m[1] = m[1].max(size * 3.0);
        m[2] = m[2].max(size * 4.5);
    }
    let free = [area[2] - area[0] - m[0] - m[2], area[3] - area[1] - m[1] - m[3]];
    let scale = sheet.scale.filter(|s| s.is_finite() && *s > 1e-6 && *s <= 1000.0).unwrap_or_else(|| best_scale(shape.size, free));
    let (w, h) = (shape.size[0] * scale, shape.size[1] * scale);
    let view = View { scale, origin: [area[0] + m[0] + (free[0] - w) / 2.0, area[1] + m[1] + (free[1] - h) / 2.0 + h], size: shape.size };
    let to = view.affine();

    // Parça: önce eksenler, sonra ince çizgiler, en üstte dış hat.
    let mut space = Space::new([inner[0] + 0.5, top + 0.5, inner[2] - 0.5 - TABLE_COLUMN * side as f64, bottom + 1.0]);
    for path in shape.paths() {
        let points: Vec<Point> = path.flatten(0.05 / scale).into_iter().map(|p| to.apply(p)).collect();
        space.solid(&points, path.closed);
    }
    let axis = pen(thin * 0.72).dash(AXIS);
    let p = &mut frame.page;
    let few = f.holes.len() <= MANY;
    // Dış çemberle aynı merkezli deliğin ekseni dış çemberinkidir.
    let own = |h: &&Hole| few && f.disc.is_none_or(|d| dist(d.0, h.at) > 0.01);
    for h in f.holes.iter().filter(own).filter(|h| h.round.is_none()) {
        let c = view.at(h.at);
        for d in [[2.2, 0.0], [0.0, 2.2]] {
            p.line([c[0] - d[0], c[1] - d[1]], [c[0] + d[0], c[1] + d[1]], pen(thin * 0.72));
        }
    }
    for (c, r) in f.holes.iter().filter(own).filter_map(|h| h.round.map(|d| (h.at, d / 2.0))).chain(f.disc) {
        let (c, r) = (view.at(c), r * scale);
        let reach = r + (r * 0.3).clamp(0.8, 2.5);
        let line = if r < 5.0 { pen(thin * 0.72) } else { axis };
        for d in [[reach, 0.0], [0.0, reach]] {
            p.line([c[0] - d[0], c[1] - d[1]], [c[0] + d[0], c[1] + d[1]], line);
        }
    }
    for (c, r) in &plan.circles {
        p.path(vec![(circle(view.at(*c), r * scale), true)], None, Some(axis));
    }
    for path in shape.lines.iter().chain(&shape.holes).chain([&shape.outer]) {
        let op = part.ops.get(path.style).copied().unwrap_or(Op::Cut);
        if op == Op::Ignore {
            continue;
        }
        let curves = path.cut_pieces().into_iter().map(|(c, closed)| (c.transformed(&to), closed)).collect();
        p.path(curves, None, Some(op_pen(op, thick, thin)));
    }

    // Delik etiketleri ölçülerden önce yer tutar: küçük olanın seçeneği azdır.
    if plan.table && !summary {
        let origin = view.origin;
        p.circle(origin, 1.1, None, Some(pen(thin)));
        for h in &holes {
            let r = f.holes.iter().find(|x| x.at == h.at).map_or(0.0, |x| x.size[0].max(x.size[1]) / 2.0 * if x.round.is_some() { 1.0 } else { 0.7 });
            let done = [size * 0.8, size * 0.62, size * 0.5].into_iter().find_map(|s| space.tag(view.at(h.at), r * scale, &h.tag, s));
            if let Some((text, line)) = done {
                if let Some([a, b]) = line {
                    p.line(a, b, pen(0.13));
                }
                p.text(text);
            }
        }
    }

    // Kendiliğinden ölçüler; ardından kullanıcının değiştirdikleri onların yerine geçer.
    let mut all: Vec<Dim> = Vec::new();
    let mut used_levels: BTreeMap<u8, usize> = BTreeMap::new();
    for mut d in plan.linear {
        let n = used_levels.entry(d.kind as u8).or_default();
        d.offset = first + step * *n as f64;
        *n += 1;
        if space.linear(&mut d, &view, size, lang) {
            all.push(d);
        }
    }
    const AROUND: [f64; 12] = [45.0, 60.0, 30.0, 135.0, 120.0, 150.0, -45.0, -60.0, -30.0, -135.0, -120.0, -150.0];
    for (mut d, targets, around) in plan.leaders {
        let found = if around {
            space.leader(&mut d, &targets, &AROUND, &view, size, lang)
        } else {
            // Yarıçap oku yayın ortasından geçer; her köşe kendi açısıyla denenir.
            let own = f.radii.iter().find(|r| format!("r{:.2}", r.0) == d.id).map(|r| r.1.clone()).unwrap_or_default();
            own.iter().take(12).any(|(c, m)| {
                let angle = (m[1] - c[1]).atan2(m[0] - c[0]).to_degrees();
                space.leader(&mut d, &[(*c, dist(*c, *m))], &[angle], &view, size, lang)
            })
        };
        if found {
            all.push(d);
        }
    }
    for d in &sheet.dims {
        match all.iter_mut().find(|x| x.id == d.id) {
            // Parça sonradan değiştiyse ölçü yeni noktalardan okunur; yeri ve yazısı kalır.
            Some(x) if matches!(d.kind, DimKind::Diameter | DimKind::Radius) => {
                let (way, r) = ([d.b[0] - d.a[0], d.b[1] - d.a[1]], dist(x.a, x.b));
                let same = (dist(d.a, d.b) - r).abs() < 1e-3;
                let long = way[0].hypot(way[1]);
                let (a, b) = match (same, long > 1e-9) {
                    (true, _) => (d.a, d.b),
                    (_, true) => (x.a, [x.a[0] + way[0] / long * r, x.a[1] + way[1] / long * r]),
                    _ => (x.a, x.b),
                };
                *x = Dim { a, b, count: x.count, ..d.clone() };
            }
            Some(x) => *x = Dim { a: x.a, b: x.b, count: x.count, ..d.clone() },
            // Parça değişince karşılığı kalmayan düzenleme bırakılır.
            None if !d.auto => all.push(d.clone()),
            None => {}
        }
    }
    let line = pen(thin * 0.72);
    for d in all.iter().filter(|d| !d.hidden) {
        p.group(format!("dim:{}", d.id), |p| dims::draw(p, dims::lay(d, &view, size, lang), line));
    }

    strip(p, if portrait { [block[0], block[1] - 22.0] } else { [block[0] - 70.0, block[1]] }, !portrait, sheet, part, &ratio(scale), lang);
    let rest = if summary { &[][..] } else { &holes[shown..] };
    let per_row = ((inner[2] - inner[0] - 6.0) / TABLE_COLUMN) as usize;
    let per_page = per_row * ((block[1] - inner[1] - 8.0) / ROW - 1.0) as usize;
    let count = 1 + rest.len().div_ceil(per_page);
    let first_no: usize = title.sheet.trim().parse().unwrap_or(1);
    let numbered = |i: usize| Title {
        sheet: if i == 0 && !title.sheet.is_empty() { title.sheet.clone() } else { (first_no + i).to_string() },
        sheets: if title.sheets.is_empty() { count.to_string() } else { title.sheets.clone() },
        ..title.clone()
    };
    frame.title(&numbered(0), brand);
    let mut pages = vec![frame.page];
    for (i, rows) in rest.chunks(per_page.max(1)).enumerate() {
        let mut next = Frame::new(paper, portrait, true, lang);
        for (c, rows) in rows.chunks(per_page / per_row).enumerate() {
            hole_table(&mut next.page, inner[0] + 4.0 + TABLE_COLUMN * c as f64, inner[1] + 4.0, rows, lang);
        }
        next.title(&numbered(i + 1), brand);
        pages.push(next.page);
    }
    Drawing { pages, dims: all, view, scale, snaps: snaps(shape), withdrawn: withdrawn(&sheet.tolerance) }
}

/// Liste ve etiketlerdeki küçük resim: parçayı kutunun ortasına çizer.
pub fn thumbnail(p: &mut Page, shape: &Shape, ops: &[Op], [x, y, w, h]: [f64; 4], line: f64) -> snp_geom::Affine {
    let k = (w / shape.size[0].max(1e-6)).min(h / shape.size[1].max(1e-6));
    let (sw, sh) = (shape.size[0] * k, shape.size[1] * k);
    let view = View { scale: k, origin: [x + (w - sw) / 2.0, y + (h + sh) / 2.0], size: shape.size };
    let to = view.affine();
    let solid = std::iter::once(&shape.outer).chain(&shape.holes).map(|c| (c.curve.transformed(&to), true)).collect();
    p.path(solid, Some([238, 241, 245]), Some(pen(line).color(BLACK)));
    for l in shape.lines.iter().filter(|l| ops.get(l.style) != Some(&Op::Ignore)) {
        p.path(vec![(l.curve.transformed(&to), l.closed)], None, Some(pen(line * 0.7).color(GRAY)));
    }
    to
}
