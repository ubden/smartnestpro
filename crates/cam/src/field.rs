//! Plakadaki bütün parça sınırlarının dizini: uzaklık, kesişme ve içeride mi soruları.
use std::collections::HashMap;

use snp_geom::{Point, bounds, dist, inside, segment_distance};

/// Bir parçanın çokgenleri.
pub struct Outline {
    pub outer: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
    pub bounds: [f64; 4],
}

impl Outline {
    pub fn new(outer: Vec<Point>, holes: Vec<Vec<Point>>) -> Self {
        let b = bounds(outer.iter().copied());
        Self { outer, holes, bounds: b }
    }

    /// Nokta parçanın malzemesinde mi?
    pub fn solid(&self, p: Point) -> bool {
        let b = self.bounds;
        p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3] && inside(p, &self.outer) && !self.holes.iter().any(|h| inside(p, h))
    }
}

struct Edge {
    a: Point,
    b: Point,
    part: u32,
    outer: bool,
}

pub struct Field {
    pub parts: Vec<Outline>,
    cell: f64,
    edges: Vec<Edge>,
    cells: HashMap<(i32, i32), Vec<u32>>,
    /// Parçaların kutuları için daha iri gözler.
    boxes: HashMap<(i32, i32), Vec<u32>>,
}

const BOX: f64 = 80.0;

impl Field {
    pub fn new(parts: Vec<Outline>) -> Self {
        let mut f = Self { parts: vec![], cell: 12.0, edges: vec![], cells: HashMap::new(), boxes: HashMap::new() };
        for (i, p) in parts.iter().enumerate() {
            let b = p.bounds.map(|v| (v / BOX).floor() as i32);
            for c in (b[0]..=b[2]).flat_map(|x| (b[1]..=b[3]).map(move |y| (x, y))) {
                f.boxes.entry(c).or_default().push(i as u32);
            }
            for (k, ring) in std::iter::once(&p.outer).chain(&p.holes).enumerate() {
                for j in 0..ring.len() {
                    let (a, b) = (ring[j], ring[(j + 1) % ring.len()]);
                    let id = f.edges.len() as u32;
                    f.edges.push(Edge { a, b, part: i as u32, outer: k == 0 });
                    for c in f.walk(a, b) {
                        f.cells.entry(c).or_default().push(id);
                    }
                }
            }
        }
        f.parts = parts;
        f
    }

    fn key(&self, p: Point) -> (i32, i32) {
        ((p[0] / self.cell).floor() as i32, (p[1] / self.cell).floor() as i32)
    }

    /// Doğru parçasının değdiği gözler.
    fn walk(&self, a: Point, b: Point) -> Vec<(i32, i32)> {
        let (from, to) = (self.key(a), self.key(b));
        let mut at = from;
        let mut out = vec![at];
        let d = [b[0] - a[0], b[1] - a[1]];
        // Her eksende bir sonraki göz sınırına kalan oran.
        let next = |k: usize, c: i32| {
            let line = if d[k] > 0.0 { f64::from(c + 1) * self.cell } else { f64::from(c) * self.cell };
            if d[k].abs() < 1e-12 { f64::INFINITY } else { (line - a[k]) / d[k] }
        };
        let most = (to.0 - from.0).unsigned_abs() + (to.1 - from.1).unsigned_abs();
        for _ in 0..most {
            if next(0, at.0) < next(1, at.1) {
                at.0 += d[0].signum() as i32;
            } else {
                at.1 += d[1].signum() as i32;
            }
            out.push(at);
        }
        if at != to {
            out.push(to);
        }
        out
    }

    /// `p` noktasına `r` içinde en yakın sınırın uzaklığı.
    pub fn clearance(&self, p: Point, r: f64) -> f64 {
        self.clearance_of(p, r, |_| true)
    }

    /// Yalnız `of` ile seçilen parçalara uzaklık.
    pub fn clearance_of(&self, p: Point, r: f64, of: impl Fn(usize) -> bool) -> f64 {
        let (c, n) = (self.key(p), (r / self.cell).ceil() as i32);
        let mut best = f64::INFINITY;
        for i in -n..=n {
            for j in -n..=n {
                for &e in self.cells.get(&(c.0 + i, c.1 + j)).into_iter().flatten() {
                    let e = &self.edges[e as usize];
                    if of(e.part as usize) {
                        best = best.min(segment_distance(p, e.a, e.b));
                    }
                }
            }
        }
        if best <= r { best } else { f64::INFINITY }
    }

    /// Doğru parçasının kestiği parçalar; yalnız `of` ile seçilenlere bakılır.
    pub fn crossed(&self, a: Point, b: Point, outer: bool, of: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut out: Vec<usize> = vec![];
        for c in self.walk(a, b) {
            for &e in self.cells.get(&c).into_iter().flatten() {
                let e = &self.edges[e as usize];
                let p = e.part as usize;
                if (!outer || e.outer) && of(p) && !out.contains(&p) && cross(a, b, e.a, e.b).is_some() {
                    out.push(p);
                }
            }
        }
        out
    }

    fn near(&self, p: Point) -> impl Iterator<Item = usize> + '_ {
        self.boxes.get(&((p[0] / BOX).floor() as i32, (p[1] / BOX).floor() as i32)).into_iter().flatten().map(|i| *i as usize)
    }

    /// Nokta hangi parçanın malzemesinde?
    pub fn solid(&self, p: Point) -> Option<usize> {
        self.solid_of(p, |_| true)
    }

    pub fn solid_of(&self, p: Point, of: impl Fn(usize) -> bool) -> Option<usize> {
        self.near(p).find(|i| of(*i) && self.parts[*i].solid(p))
    }

    /// Nokta bir parçanın dış hattının içinde mi (delikleri dahil)?
    pub fn within(&self, p: Point) -> bool {
        self.near(p).any(|i| inside(p, &self.parts[i].outer))
    }
}

/// İki doğru parçasının kesiştiği yer (`a`–`b` üstündeki oran).
pub fn cross(a: Point, b: Point, c: Point, d: Point) -> Option<f64> {
    let (r, s) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let w = r[0] * s[1] - r[1] * s[0];
    if w.abs() < 1e-12 {
        return None;
    }
    let q = [c[0] - a[0], c[1] - a[1]];
    let (t, u) = ((q[0] * s[1] - q[1] * s[0]) / w, (q[0] * r[1] - q[1] * r[0]) / w);
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// Çizgiyi en çok `gap` aralıklı noktalara böler; ilk ve son nokta kalır.
pub fn dense(points: &[Point], gap: f64) -> Vec<Point> {
    let mut out = vec![points[0]];
    for w in points.windows(2) {
        let n = (dist(w[0], w[1]) / gap).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|i| i as f64 / n as f64).map(|t| [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dizin_kaba_aramayla_ayni_sonucu_verir() {
        let square = |x: f64, y: f64, s: f64| vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
        let f = Field::new(
            (0..40)
                .map(|i| {
                    Outline::new(
                        square(f64::from(i % 8) * 37.0, f64::from(i / 8) * 41.0, 30.0),
                        vec![square(f64::from(i % 8) * 37.0 + 8.0, f64::from(i / 8) * 41.0 + 8.0, 9.0)],
                    )
                })
                .collect(),
        );
        let mut seed = 7u64;
        let mut rnd = |m: f64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f64 / (1u64 << 24) as f64 * m
        };
        for _ in 0..4000 {
            let (a, b) = ([rnd(310.0) - 5.0, rnd(215.0) - 5.0], [rnd(310.0) - 5.0, rnd(215.0) - 5.0]);
            let all: Vec<&Edge> = f.edges.iter().collect();
            let far = all.iter().map(|e| segment_distance(a, e.a, e.b)).fold(f64::INFINITY, f64::min);
            assert_eq!(f.clearance(a, 6.0), if far <= 6.0 { far } else { f64::INFINITY });
            let mut slow: Vec<usize> = all.iter().filter(|e| cross(a, b, e.a, e.b).is_some()).map(|e| e.part as usize).collect();
            slow.sort_unstable();
            slow.dedup();
            let mut fast = f.crossed(a, b, false, |_| true);
            fast.sort_unstable();
            assert_eq!(fast, slow, "{a:?} {b:?}");
        }
    }
}
