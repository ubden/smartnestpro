//! Ölçüler: verisi, kâğıttaki geometrisi ve birbirinin üstüne binmeyen kendiliğinden yerleşimi.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use snp_geom::{Affine, Point, dist};

use crate::{
    frame::Lang,
    page::{BLACK, Page, Pen, Text, pen, width},
    table::number,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimKind {
    /// Parçanın üstünde, yatay.
    Top,
    #[default]
    Bottom,
    Left,
    Right,
    /// İki noktaya paralel.
    Aligned,
    /// `a` merkez, `b` çember üstünde.
    Diameter,
    Radius,
    /// Oklu not: ok `a` noktasını gösterir, `b` yönü verir.
    Note,
}

/// Bir ölçü. Noktalar parçanın kendi milimetresindedir, uzaklıklar kâğıt milimetresidir;
/// böylece ölçek değişse de ölçü yazısı parçaya aynı uzaklıkta kalır.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dim {
    pub id: String,
    pub kind: DimKind,
    pub a: Point,
    pub b: Point,
    /// Kenar ölçülerinde parçanın o kenarından dışa; eğik ölçüde noktalardan dikine; çap,
    /// yarıçap ve notta ok ucundan yazıya.
    pub offset: f64,
    /// Yazının ölçü çizgisi boyunca kayması.
    pub shift: f64,
    /// Boşsa ölçülen değer; `<>` ölçülen değerin yerini tutar (`Ø<> H7`).
    pub text: String,
    /// Aynı özelliğin sayısı: `4× Ø10`.
    pub count: u32,
    pub hidden: bool,
    /// Kendiliğinden gelen ölçü; kullanıcı değiştirdiyse listede bu hâliyle durur.
    pub auto: bool,
}

impl Default for Dim {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: DimKind::Bottom,
            a: [0.0; 2],
            b: [0.0; 2],
            offset: 9.0,
            shift: 0.0,
            text: String::new(),
            count: 1,
            hidden: false,
            auto: false,
        }
    }
}

impl Dim {
    pub fn value(&self) -> f64 {
        match self.kind {
            DimKind::Top | DimKind::Bottom => (self.b[0] - self.a[0]).abs(),
            DimKind::Left | DimKind::Right => (self.b[1] - self.a[1]).abs(),
            DimKind::Aligned | DimKind::Radius => dist(self.a, self.b),
            DimKind::Diameter => 2.0 * dist(self.a, self.b),
            DimKind::Note => 0.0,
        }
    }

    pub fn label(&self, lang: Lang) -> String {
        let value = number(self.value(), 2, lang);
        let base = match (self.kind, self.text.trim()) {
            (DimKind::Note, t) => t.to_owned(),
            (DimKind::Diameter, "") => format!("Ø{value}"),
            (DimKind::Radius, "") => format!("R{value}"),
            (_, "") => value,
            (_, t) => t.replace("<>", &value),
        };
        if self.count > 1 { format!("{}× {base}", self.count) } else { base }
    }
}

/// Parçadan kâğıda: ölçek ve parçanın kâğıttaki kutusu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub scale: f64,
    /// Parçanın sıfır noktasının (sol alt) kâğıttaki yeri.
    pub origin: Point,
    pub size: [f64; 2],
}

impl View {
    pub fn affine(&self) -> Affine {
        Affine { m: [[self.scale, 0.0], [0.0, -self.scale]], t: self.origin }
    }
    pub fn at(&self, p: Point) -> Point {
        [self.origin[0] + p[0] * self.scale, self.origin[1] - p[1] * self.scale]
    }
    /// Parçanın kâğıttaki kutusu `[sol, üst, sağ, alt]`.
    pub fn bounds(&self) -> [f64; 4] {
        let (w, h) = (self.size[0] * self.scale, self.size[1] * self.scale);
        [self.origin[0], self.origin[1] - h, self.origin[0] + w, self.origin[1]]
    }
}

/// Kâğıt üzerindeki hâli.
pub struct Laid {
    pub lines: Vec<[Point; 2]>,
    /// (uç, okun geldiği yönün birim vektörü)
    pub arrows: Vec<(Point, Point)>,
    pub text: Text,
}

const ARROW: f64 = 3.0;

fn add(p: Point, d: Point, k: f64) -> Point {
    [p[0] + d[0] * k, p[1] + d[1] * k]
}

fn unit(a: Point, b: Point) -> Point {
    let l = dist(a, b);
    if l < 1e-9 { [1.0, 0.0] } else { [(b[0] - a[0]) / l, (b[1] - a[1]) / l] }
}

/// `size`: yazı boyu. Uzatma çizgileri noktadan 1 mm sonra başlar, ölçü çizgisini 2 mm aşar.
pub fn lay(d: &Dim, v: &View, size: f64, lang: Lang) -> Laid {
    let label = d.label(lang);
    let w = width(&label, size, false);
    let (a, b) = (v.at(d.a), v.at(d.b));
    let box_ = v.bounds();
    if matches!(d.kind, DimKind::Diameter | DimKind::Radius | DimKind::Note) {
        let dir = unit(a, b);
        let tip = if d.kind == DimKind::Note { a } else { b };
        let knee = add(tip, dir, d.offset);
        // Yazı, dirsekten dışa giden yatay çizginin üstünde durur.
        let side = if knee[0] < tip[0] - 1e-6 { -1.0 } else { 1.0 };
        let end = [knee[0] + side * (w + 1.6), knee[1]];
        let at = [(knee[0] + end[0]) / 2.0, knee[1] - 0.9];
        let from = if d.offset >= 0.0 { dir } else { [-dir[0], -dir[1]] };
        return Laid { lines: vec![[tip, knee], [knee, end]], arrows: vec![(tip, from)], text: Text::new(at[0], at[1], size, label).center() };
    }
    // Ölçü çizgisinin iki ucu ve yazının "yukarı" yönü.
    let (p, q, up) = match d.kind {
        DimKind::Top | DimKind::Bottom => {
            let y = if d.kind == DimKind::Top { box_[1] - d.offset } else { box_[3] + d.offset };
            ([a[0].min(b[0]), y], [a[0].max(b[0]), y], [0.0, -1.0])
        }
        DimKind::Left | DimKind::Right => {
            let x = if d.kind == DimKind::Left { box_[0] - d.offset } else { box_[2] + d.offset };
            ([x, a[1].max(b[1])], [x, a[1].min(b[1])], [-1.0, 0.0])
        }
        _ => {
            // Yazı soldan sağa, dikse aşağıdan yukarı okunur.
            let (a, b) = if b[0] < a[0] - 1e-6 || ((b[0] - a[0]).abs() <= 1e-6 && b[1] > a[1]) { (b, a) } else { (a, b) };
            let u = unit(a, b);
            let up = [u[1], -u[0]];
            (add(a, up, d.offset), add(b, up, d.offset), up)
        }
    };
    let u = [-up[1], up[0]];
    let long = dist(p, q);
    let mut lines = Vec::new();
    for from in [a, b] {
        // Noktanın ölçü çizgisindeki izdüşümü.
        let t = (from[0] - p[0]) * u[0] + (from[1] - p[1]) * u[1];
        let foot = add(p, u, t);
        let far = dist(from, foot);
        if far > 1.0 {
            let dir = unit(from, foot);
            lines.push([add(from, dir, 1.0), add(foot, dir, 2.0)]);
        }
    }
    let middle = long / 2.0 + d.shift;
    // Yazı uçların dışındaysa çizgi altına kadar uzar.
    let (low, high) = ((middle - w / 2.0 - 0.5).min(0.0), (middle + w / 2.0 + 0.5).max(long));
    let inside = low == 0.0 && high == long;
    let tight = long < 2.0 * ARROW + 1.0;
    let (low, high) = if tight {
        (low.min(-ARROW - 2.0), high.max(long + ARROW + 2.0))
    } else if inside {
        (0.0, long)
    } else {
        (low, high)
    };
    lines.push([add(p, u, low), add(p, u, high)]);
    let back = [-u[0], -u[1]];
    let arrows = if tight { vec![(p, back), (q, u)] } else { vec![(p, u), (q, back)] };
    let turn = (-u[1]).atan2(u[0]).to_degrees();
    let at = add(add(p, u, middle), up, 0.9);
    Laid { lines, arrows, text: Text::new(at[0], at[1], size, label).center().turn(turn) }
}

pub fn draw(page: &mut Page, laid: Laid, line: Pen) {
    for [a, b] in laid.lines {
        page.line(a, b, line);
    }
    for (tip, dir) in laid.arrows {
        arrow(page, tip, dir);
    }
    page.text(laid.text);
}

pub fn arrow(page: &mut Page, tip: Point, dir: Point) {
    let end = add(tip, dir, ARROW);
    let side = [-dir[1] * 0.45, dir[0] * 0.45];
    page.poly(&[tip, add(end, side, 1.0), add(end, side, -1.0)], true, Some(BLACK), None);
}

/// Plaka ve artık görüntülerinde kullanılan sade kenar ölçüsü.
pub fn simple(page: &mut Page, v: &View, kind: DimKind, offset: f64, size: f64, lang: Lang) {
    let d = Dim { kind, b: v.size, offset, ..Default::default() };
    let d = if matches!(kind, DimKind::Left | DimKind::Top) {
        Dim { a: [0.0, v.size[1]], b: if kind == DimKind::Left { [0.0, 0.0] } else { v.size }, ..d }
    } else {
        Dim { b: [v.size[0], 0.0], ..d }
    };
    draw(page, lay(&d, v, size, lang), pen(0.18));
}

// ---------------------------------------------------------------- çakışma

type Rect = [f64; 4];

pub fn overlap(a: &Rect, b: &Rect, gap: f64) -> bool {
    a[0] < b[2] + gap && b[0] < a[2] + gap && a[1] < b[3] + gap && b[1] < a[3] + gap
}

/// Doğru parçası dikdörtgenden geçiyor mu (Liang–Barsky)?
fn cuts([a, b]: &[Point; 2], r: &Rect) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for k in 0..2 {
        let d = b[k] - a[k];
        let (lo, hi) = (r[k] - a[k], r[k + 2] - a[k]);
        if d.abs() < 1e-12 {
            if lo > 0.0 || hi < 0.0 {
                return false;
            }
        } else {
            let (x, y) = (lo / d, hi / d);
            t0 = t0.max(x.min(y));
            t1 = t1.min(x.max(y));
        }
    }
    t0 <= t1
}

fn cross([a, b]: &[Point; 2], [c, d]: &[Point; 2]) -> bool {
    let side = |p: &Point, q: &Point, r: &Point| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

const CELL: f64 = 6.0;

/// Doğru parçalarını kareli ızgarada tutar; yakın olanlar hızlı bulunur.
#[derive(Default)]
struct Lines {
    all: Vec<[Point; 2]>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

fn span(r: &Rect) -> impl Iterator<Item = (i32, i32)> + use<> {
    let c = |v: f64| (v / CELL).floor() as i32;
    let (x0, y0, x1, y1) = (c(r[0]), c(r[1]), c(r[2]), c(r[3]));
    (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
}

impl Lines {
    fn add(&mut self, l: [Point; 2]) {
        let i = self.all.len() as u32;
        self.all.push(l);
        for c in span(&snp_geom::bounds(l)) {
            let [x, y] = [f64::from(c.0) * CELL, f64::from(c.1) * CELL];
            if cuts(&l, &[x, y, x + CELL, y + CELL]) {
                self.cells.entry(c).or_default().push(i);
            }
        }
    }
    fn hits(&self, r: &Rect) -> bool {
        span(r).filter_map(|c| self.cells.get(&c)).flatten().any(|i| cuts(&self.all[*i as usize], r))
    }
    /// Işının ilk çizgiye uzaklığı.
    fn first(&self, from: Point, dir: Point) -> Option<f64> {
        let far = add(from, dir, 1e4);
        self.all
            .iter()
            .filter(|l| cross(l, &[from, far]))
            .map(|[a, b]| {
                let e = [b[0] - a[0], b[1] - a[1]];
                ((a[0] - from[0]) * e[1] - (a[1] - from[1]) * e[0]) / (dir[0] * e[1] - dir[1] * e[0])
            })
            .min_by(f64::total_cmp)
    }
    fn crossings(&self, l: &[Point; 2]) -> usize {
        let mut found: Vec<u32> =
            span(&snp_geom::bounds(*l)).filter_map(|c| self.cells.get(&c)).flatten().filter(|i| cross(&self.all[**i as usize], l)).copied().collect();
        found.sort_unstable();
        found.dedup();
        found.len()
    }
}

/// Sayfada dolu yerler.
pub struct Space {
    /// Yazılabilecek alan.
    area: Rect,
    texts: Vec<Rect>,
    dims: Lines,
    solid: Lines,
}

impl Space {
    pub fn new(area: Rect) -> Self {
        Self { area, texts: vec![], dims: Lines::default(), solid: Lines::default() }
    }

    /// Parçanın çizgileri (kâğıtta).
    pub fn solid(&mut self, points: &[Point], closed: bool) {
        points.windows(2).for_each(|w| self.solid.add([w[0], w[1]]));
        if closed && points.len() > 2 {
            self.solid.add([points[points.len() - 1], points[0]]);
        }
    }

    pub fn block(&mut self, r: Rect) {
        self.texts.push(r);
    }

    pub fn take(&mut self, l: &Laid) {
        self.texts.push(l.text.bounds());
        l.lines.iter().for_each(|x| self.dims.add(*x));
    }

    fn outside(&self, r: &Rect) -> bool {
        r[0] < self.area[0] || r[1] < self.area[1] || r[2] > self.area[2] || r[3] > self.area[3]
    }

    /// Yazının yeri boş mu; hiçbir koşulda başka yazının üstüne yazılmaz.
    fn free(&self, l: &Laid) -> bool {
        let r = l.text.bounds();
        !self.outside(&r) && !self.texts.iter().any(|t| overlap(t, &r, 0.4) || l.lines.iter().any(|x| cuts(x, t))) && !self.dims.hits(&r)
    }

    /// Kenar ölçüsü: `d.offset` ilk denenecek düzeydir, dolu ise dışa kayar.
    pub fn linear(&mut self, d: &mut Dim, v: &View, size: f64, lang: Lang) -> bool {
        let first = d.offset;
        let w = width(&d.label(lang), size, false);
        let long = d.value() * v.scale;
        // Yazı sığmazsa önce sıfır noktasının dışına, sonra öbür uca.
        let shifts = if w + 1.0 <= long - if long < 2.0 * ARROW + 1.0 { 0.0 } else { 2.0 } {
            [0.0, 0.0, 0.0]
        } else {
            [-(long / 2.0 + w / 2.0 + ARROW + 1.5), long / 2.0 + w / 2.0 + ARROW + 1.5, 0.0]
        };
        for level in 0..8 {
            d.offset = first + f64::from(level) * size;
            for shift in shifts {
                d.shift = shift;
                let l = lay(d, v, size, lang);
                if self.free(&l) {
                    self.take(&l);
                    return true;
                }
            }
        }
        false
    }

    /// Oklu ölçü: `targets` içindeki (merkez, yarıçap) özelliklerden en temiz duranı, en iyi
    /// açıda ve uzaklıkta seçer. `place` ölçüyü o yöne kurar.
    pub fn leader(&mut self, d: &mut Dim, targets: &[(Point, f64)], angles: &[f64], v: &View, size: f64, lang: Lang) -> bool {
        let mut best: Option<(f64, Dim)> = None;
        for (center, r) in targets.iter().take(24) {
            for (rank, angle) in angles.iter().enumerate() {
                let (s, c) = angle.to_radians().sin_cos();
                // Yuvarlak olmayan delikte ok, o yöndeki gerçek kenara değer.
                let reach = if d.kind == DimKind::Note { self.solid.first(v.at(*center), [c, -s]).map(|x| x / v.scale) } else { None };
                let r = reach.as_ref().unwrap_or(r);
                let on = [center[0] + r * c, center[1] + r * s];
                for offset in [5.0, 8.0, 12.0, 17.0, 23.0, 30.0, 40.0, 52.0, 66.0] {
                    let base = offset + rank as f64 * 0.4;
                    if best.as_ref().is_some_and(|b| b.0 <= base) {
                        break;
                    }
                    let mut now = Dim { offset, ..d.clone() };
                    if d.kind == DimKind::Note {
                        (now.a, now.b) = (on, [on[0] + c * r.max(1.0), on[1] + s * r.max(1.0)]);
                    } else {
                        (now.a, now.b) = (*center, on);
                    }
                    let l = lay(&now, v, size, lang);
                    if !self.free(&l) {
                        continue;
                    }
                    // Yazı ve altındaki çizgi parçanın çizgisine yapışmaz.
                    let (b, shelf) = (l.text.bounds(), l.lines[1]);
                    let text = [b[0].min(shelf[0][0]).min(shelf[1][0]) - 0.8, b[1], b[2].max(shelf[0][0]).max(shelf[1][0]) + 0.8, shelf[0][1] + 0.8];
                    // Ok kendi çizgisine değer; kesişme oku biraz geçtikten sonra sayılır.
                    let start = add(l.lines[0][0], unit(l.lines[0][0], l.lines[0][1]), 0.3);
                    let leader = [start, l.lines[0][1]];
                    let cost = base
                        + if self.solid.hits(&text) { 150.0 } else { 0.0 }
                        + 14.0 * self.solid.crossings(&leader) as f64
                        + 25.0 * (self.dims.crossings(&leader) + self.dims.crossings(&l.lines[1])) as f64;
                    if best.as_ref().is_none_or(|b| cost < b.0) {
                        best = Some((cost, now));
                    }
                }
            }
        }
        let Some((_, found)) = best else { return false };
        self.take(&lay(&found, v, size, lang));
        *d = found;
        true
    }

    /// Delik etiketi: özelliğin çevresinde ilk boş yer; uzaktaysa ince bir çizgi bağlar.
    pub fn tag(&mut self, center: Point, r: f64, label: &str, size: f64) -> Option<(Text, Option<[Point; 2]>)> {
        let w = width(label, size, true);
        for away in [0.7, 2.0, 4.0, 7.0, 11.0] {
            for angle in [45.0f64, 135.0, -45.0, -135.0, 0.0, 180.0, 90.0, -90.0] {
                let (s, c) = angle.to_radians().sin_cos();
                let at = [center[0] + c * (r + away), center[1] - s * (r + away)];
                let x = if c > 0.1 {
                    at[0] + w / 2.0
                } else if c < -0.1 {
                    at[0] - w / 2.0
                } else {
                    at[0]
                };
                let y = if s > 0.1 {
                    at[1]
                } else if s < -0.1 {
                    at[1] + 0.72 * size
                } else {
                    at[1] + 0.36 * size
                };
                let text = Text::new(x, y, size, label).bold(true).center();
                let b = text.bounds();
                if self.outside(&b) || self.texts.iter().any(|t| overlap(t, &b, 0.2)) || self.dims.hits(&b) || self.solid.hits(&b) {
                    continue;
                }
                self.texts.push(b);
                let line = (away > 1.0).then(|| [[center[0] + c * r, center[1] - s * r], at]);
                line.iter().for_each(|l| self.dims.add(*l));
                return Some((text, line));
            }
        }
        None
    }
}
