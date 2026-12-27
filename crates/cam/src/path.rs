//! Takım yolu yalnız çizgi ve daire yayıdır: her denetleyicinin anladığı iki hareket.
use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};
use snp_geom::{Contour, Path, Point, Segment, dist};

/// Çıktının yuvarlamasında kaybolacak kadar kısa hareket.
pub const TINY: f64 = 0.01;
/// Serbest eğrinin düz parçalara bölünürken sapması.
const CURVE: f64 = 0.001;
/// Kısa düz parçaların yaya çevrilirken sapması; kirişlerin ortası da ölçülür.
const FIT: f64 = 0.005;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Move {
    /// `sweep` artı ise saat yönünün tersi; tam dairede `to` başlangıçla aynıdır.
    Arc {
        to: Point,
        center: Point,
        sweep: f64,
    },
    Line {
        to: Point,
    },
}

impl Move {
    pub fn to(&self) -> Point {
        match self {
            Move::Line { to } | Move::Arc { to, .. } => *to,
        }
    }

    pub fn length(&self, from: Point) -> f64 {
        match self {
            Move::Line { to } => dist(from, *to),
            Move::Arc { center, sweep, .. } => dist(from, *center) * sweep.abs(),
        }
    }

    /// `t` (0–1) konumundaki nokta.
    pub fn at(&self, from: Point, t: f64) -> Point {
        match self {
            Move::Line { to } => [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t],
            Move::Arc { center, sweep, .. } => turn(from, *center, sweep * t),
        }
    }

    /// `t` konumundaki birim gidiş yönü.
    pub fn heading(&self, from: Point, t: f64) -> Point {
        let v = match self {
            Move::Line { to } => [to[0] - from[0], to[1] - from[1]],
            Move::Arc { center, sweep, .. } => {
                let p = turn(from, *center, sweep * t);
                [-(p[1] - center[1]) * sweep.signum(), (p[0] - center[0]) * sweep.signum()]
            }
        };
        unit(v)
    }

    /// `t` konumunda ikiye böler.
    fn cut(&self, from: Point, t: f64) -> (Move, Move) {
        let p = self.at(from, t);
        match *self {
            Move::Line { to } => (Move::Line { to: p }, Move::Line { to }),
            Move::Arc { to, center, sweep } => (Move::Arc { to: p, center, sweep: sweep * t }, Move::Arc { to, center, sweep: sweep * (1.0 - t) }),
        }
    }
}

pub fn unit(v: Point) -> Point {
    let l = v[0].hypot(v[1]);
    if l > 1e-12 { [v[0] / l, v[1] / l] } else { [1.0, 0.0] }
}

/// Noktayı merkez çevresinde döndürür.
pub fn turn(p: Point, c: Point, a: f64) -> Point {
    let (s, k) = a.sin_cos();
    let d = [p[0] - c[0], p[1] - c[1]];
    [c[0] + d[0] * k - d[1] * s, c[1] + d[0] * s + d[1] * k]
}

/// `p`'den `v` yönünde `l` mm.
pub fn step(p: Point, v: Point, l: f64) -> Point {
    [p[0] + v[0] * l, p[1] + v[1] * l]
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub start: Point,
    pub moves: Vec<Move>,
}

impl Track {
    pub fn new(start: Point, moves: Vec<Move>) -> Self {
        Self { start, moves }
    }

    /// Özgün eğri; elips ve spline en çok [`FIT`] saparak yaylara çevrilir.
    pub fn of(c: &Contour, closed: bool) -> Self {
        let mut t = Track::new(c.start, Vec::with_capacity(c.segments.len()));
        let mut i = 0;
        while i < c.segments.len() {
            let from = t.end();
            match &c.segments[i] {
                Segment::Line { to } => t.moves.push(Move::Line { to: *to }),
                Segment::Arc { center, radii: [a, b], sweep, .. } if (a - b).abs() < 1e-6 && sweep.abs() <= TAU + 1e-9 => {
                    t.moves.push(Move::Arc { to: c.segments[i].end(), center: *center, sweep: *sweep });
                }
                _ => {
                    // Art arda gelen serbest eğriler birlikte çevrilir; aralarında gereksiz köşe kalmaz.
                    let free = |s: &Segment| {
                        !matches!(s, Segment::Line { .. } | Segment::Arc { .. }) || matches!(s, Segment::Arc { radii: [a, b], .. } if (a - b).abs() >= 1e-6)
                    };
                    let j = (i..c.segments.len()).find(|j| !free(&c.segments[*j])).unwrap_or(c.segments.len()).max(i + 1);
                    let whole = closed && i == 0 && j == c.segments.len();
                    let part = Path::new(0, Contour { start: from, segments: c.segments[i..j].to_vec() }, whole);
                    let points = part.flatten(CURVE);
                    let ring = points.iter().skip(1).chain(whole.then_some(&points[0]));
                    let back = Track::new(from, ring.map(|q| Move::Line { to: *q }).collect());
                    t.moves.extend(back.smooth().moves);
                    i = j - 1;
                }
            }
            i += 1;
        }
        t.clean(closed)
    }

    /// Yuvarlamada kaybolacak hareketleri komşusuna katar. Sıfır boylu bir yay, denetleyicide
    /// tam daire olarak okunur; bu yüzden hiç yazılmaz.
    fn clean(mut self, closed: bool) -> Self {
        let mut out: Vec<Move> = Vec::with_capacity(self.moves.len());
        let mut from = self.start;
        for m in &self.moves {
            let chord = dist(from, m.to());
            match m {
                Move::Line { .. } if chord < TINY => continue,
                Move::Arc { sweep, .. } if chord < TINY && sweep.abs() < PI => continue,
                // Yayın oku ihmal edilecek kadar küçükse düz çizgidir.
                Move::Arc { to, sweep, .. } if sweep.abs() < PI && chord * (sweep.abs() / 4.0).tan() / 2.0 < 5e-4 => out.push(Move::Line { to: *to }),
                Move::Arc { to, center, sweep } => {
                    // Önceki hareket kaydıysa merkez de iki uca eşit uzaklığa kaydırılır.
                    let (a, b) = (dist(from, *center), dist(*to, *center));
                    if (a - b).abs() < 1e-7 || sweep.abs() > TAU - 1e-6 {
                        out.push(*m);
                    } else if let Some(c) = recentre(from, *to, *sweep) {
                        out.push(Move::Arc { to: *to, center: c, sweep: *sweep });
                    }
                }
                _ => out.push(*m),
            }
            from = m.to();
        }
        if closed && let Some(last) = out.last_mut() {
            // Son hareket tam başlangıca döner.
            let start = self.start;
            match last {
                Move::Line { to } => *to = start,
                Move::Arc { to, .. } if dist(*to, start) < 1e-6 => *to = start,
                Move::Arc { to, .. } => {
                    if dist(*to, start) > TINY {
                        out.push(Move::Line { to: start });
                    } else {
                        *to = start;
                    }
                }
            }
        }
        self.moves = out;
        self
    }

    /// Art arda gelen kısa düz parçaları, [`FIT`] içinde kalan en uzun yaylarla değiştirir.
    /// Kaydırılmış elips ve spline yüzlerce çizgi yerine birkaç yayla kesilir; makine durmaz.
    pub fn smooth(&self) -> Track {
        const TURN: f64 = 0.35;
        let p: Vec<Point> = std::iter::once(self.start).chain(self.moves.iter().map(Move::to)).collect();
        let line = |i: usize| i < self.moves.len() && matches!(self.moves[i], Move::Line { .. });
        // `i` köşesinde keskin dönüş var mı?
        let bends = |i: usize| {
            let (a, b) = (unit([p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]]), unit([p[i + 1][0] - p[i][0], p[i + 1][1] - p[i][1]]));
            (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs() > TURN
        };
        let mut out: Vec<Move> = vec![];
        let mut i = 0;
        while i < self.moves.len() {
            if !line(i) {
                out.push(self.moves[i]);
                i += 1;
                continue;
            }
            let mut most = i + 1;
            while line(most) && !bends(most) {
                most += 1;
            }
            let fit = |j: usize| through(&p[i..=j]);
            let (mut good, mut jump) = (None, 4);
            while i + jump <= most {
                match fit(i + jump) {
                    Some(m) => good = Some((i + jump, m)),
                    None => break,
                }
                jump += (jump / 2).max(1);
            }
            let Some((mut low, mut arc)) = good else {
                out.push(self.moves[i]);
                i += 1;
                continue;
            };
            let mut high = (i + jump).min(most + 1);
            while high - low > 1 {
                let k = (low + high) / 2;
                match fit(k) {
                    Some(m) => (low, arc) = (k, m),
                    None => high = k,
                }
            }
            out.push(arc);
            i = low;
        }
        Track::new(self.start, out)
    }

    pub fn end(&self) -> Point {
        self.moves.last().map_or(self.start, Move::to)
    }

    pub fn length(&self) -> f64 {
        self.each().map(|(from, m)| m.length(from)).sum()
    }

    /// Hareketler, başladıkları noktayla.
    pub fn each(&self) -> impl Iterator<Item = (Point, &Move)> {
        let mut from = self.start;
        self.moves.iter().map(move |m| {
            let a = from;
            from = m.to();
            (a, m)
        })
    }

    /// Başından `s` mm sonraki hareketin sırası ve içindeki oran.
    fn locate(&self, s: f64) -> (usize, f64) {
        let mut left = s.max(0.0);
        for (i, (from, m)) in self.each().enumerate() {
            let l = m.length(from);
            if left <= l || i + 1 == self.moves.len() {
                return (i, if l > 0.0 { (left / l).min(1.0) } else { 0.0 });
            }
            left -= l;
        }
        (0, 0.0)
    }

    /// `s` mm'deki nokta ve gidiş yönü.
    pub fn at(&self, s: f64) -> (Point, Point) {
        if self.moves.is_empty() {
            return (self.start, [1.0, 0.0]);
        }
        let (i, t) = self.locate(s);
        let from = if i == 0 { self.start } else { self.moves[i - 1].to() };
        (self.moves[i].at(from, t), self.moves[i].heading(from, t))
    }

    /// `a`–`b` arası (mm).
    pub fn slice(&self, a: f64, b: f64) -> Track {
        let (mut out, mut done) = (Track { start: self.at(a).0, moves: vec![] }, 0.0);
        for (from, m) in self.each() {
            let l = m.length(from);
            let (low, high) = ((a - done).max(0.0), (b - done).min(l));
            done += l;
            if l <= 0.0 || high - low < 1e-9 {
                continue;
            }
            let tail = if low > 1e-9 { m.cut(from, low / l).1 } else { *m };
            let start = m.at(from, low / l);
            out.moves.push(if l - high > 1e-9 { tail.cut(start, (high - low) / (l - low)).0 } else { tail });
        }
        out
    }

    /// Kapalı yolu `s` mm'den başlatır.
    pub fn rotated(&self, s: f64) -> Track {
        let l = self.length();
        // Tam daire bölünmez: denetleyiciye tek hareket gider.
        if let [Move::Arc { center, sweep, .. }] = self.moves[..] {
            let p = turn(self.start, center, sweep * s / l.max(1e-9));
            return Track::new(p, vec![Move::Arc { to: p, center, sweep }]);
        }
        if s < 1e-9 || s > l - 1e-9 {
            return self.clone();
        }
        let mut t = self.slice(s, l);
        t.moves.extend(self.slice(0.0, s).moves);
        t.moves.last_mut().into_iter().for_each(|m| match m {
            Move::Line { to } | Move::Arc { to, .. } => *to = t.start,
        });
        t
    }

    pub fn reversed(&self) -> Track {
        let moves = self.each().map(|(from, m)| match *m {
            Move::Line { .. } => Move::Line { to: from },
            Move::Arc { center, sweep, .. } => Move::Arc { to: from, center, sweep: -sweep },
        });
        let mut moves: Vec<Move> = moves.collect();
        moves.reverse();
        Track { start: self.end(), moves }
    }

    pub fn points(&self, tolerance: f64) -> Vec<Point> {
        let mut out = vec![self.start];
        for (from, m) in self.each() {
            if let Move::Arc { center, sweep, .. } = m {
                let r = dist(from, *center).max(1e-9);
                let one = 2.0 * (1.0 - (tolerance / r).min(1.0)).clamp(-1.0, 1.0).acos();
                let n = (sweep.abs() / one.clamp(1e-4, PI / 4.0)).ceil().max(1.0) as usize;
                out.extend((1..n).map(|i| turn(from, *center, sweep * i as f64 / n as f64)));
            }
            out.push(m.to());
        }
        out
    }

    /// İşaretli alan; saat yönünün tersi artı.
    pub fn area(&self) -> f64 {
        snp_geom::area(&self.points(0.05))
    }

    /// Tek tam daire ise merkezi ve yarıçapı.
    pub fn circle(&self) -> Option<(Point, f64)> {
        match self.moves[..] {
            [Move::Arc { center, sweep, .. }] if sweep.abs() > TAU - 1e-6 => Some((center, dist(self.start, center))),
            _ => None,
        }
    }

    /// Yola en yakın noktanın baştan uzaklığı ve yola uzaklığı.
    pub fn nearest(&self, p: Point) -> (f64, f64) {
        let (mut best, mut done) = ((0.0, f64::INFINITY), 0.0);
        for (from, m) in self.each() {
            let l = m.length(from);
            let t = match m {
                Move::Line { to } => {
                    let d = [to[0] - from[0], to[1] - from[1]];
                    (((p[0] - from[0]) * d[0] + (p[1] - from[1]) * d[1]) / (l * l).max(1e-18)).clamp(0.0, 1.0)
                }
                Move::Arc { center, sweep, .. } => {
                    let a = |q: Point| (q[1] - center[1]).atan2(q[0] - center[0]);
                    let mut d = (a(p) - a(from)) * sweep.signum();
                    d = d.rem_euclid(TAU);
                    let w = sweep.abs();
                    // Yayın dışında kalan nokta için yakın uç seçilir.
                    if d <= w {
                        d / w
                    } else if d - w < TAU - d {
                        1.0
                    } else {
                        0.0
                    }
                }
            };
            let q = dist(p, m.at(from, t));
            if q < best.1 {
                best = (done + l * t, q);
            }
            done += l;
        }
        best
    }

    /// Süre hesabı köşeleri bu biçimden sayar.
    pub fn contour(&self) -> Contour {
        let segments = self.each().map(|(from, m)| match *m {
            Move::Line { to } => Segment::Line { to },
            Move::Arc { center, sweep, .. } => {
                let r = dist(from, center);
                Segment::Arc { center, radii: [r, r], rotation: 0.0, start: (from[1] - center[1]).atan2(from[0] - center[0]), sweep }
            }
        });
        Contour { start: self.start, segments: segments.collect() }
    }
}

/// Noktaların ilkinden sonuncusuna, hepsine [`FIT`] içinde yaklaşan yay.
fn through(p: &[Point]) -> Option<Move> {
    let (a, b) = (p[0], *p.last()?);
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    if l < TINY {
        return None;
    }
    // Kirişe en uzak nokta yayın okunu verir.
    let height = |q: &Point| ((q[1] - a[1]) * d[0] - (q[0] - a[0]) * d[1]) / l;
    let h = p.iter().map(height).fold(0.0f64, |m, v| if v.abs() > m.abs() { v } else { m });
    if h.abs() < 1e-6 {
        return None;
    }
    let r = (l * l / 4.0 + h * h) / (2.0 * h.abs());
    let n = [-d[1] / l * h.signum(), d[0] / l * h.signum()];
    let c = [(a[0] + b[0]) / 2.0 + n[0] * (h.abs() - r), (a[1] + b[1]) / 2.0 + n[1] * (h.abs() - r)];
    let far = |q: Point| (dist(q, c) - r).abs() > FIT;
    let mid = |w: &[Point]| [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
    if r > 5e4 || p.iter().any(|q| far(*q)) || p.windows(2).any(|w| far(mid(w))) {
        return None;
    }
    // Ok kirişin solundaysa yay saat yönünde döner.
    let sweep = 4.0 * (2.0 * h.abs() / l).atan();
    (sweep < PI).then_some(Move::Arc { to: b, center: c, sweep: -sweep * h.signum() })
}

/// İki uca eşit uzaklıkta, açısı aynı kalan yayın merkezi.
fn recentre(a: Point, b: Point, sweep: f64) -> Option<Point> {
    let half = (sweep / 2.0).tan();
    let (m, d) = ([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], [b[0] - a[0], b[1] - a[1]]);
    (half.abs() > 1e-12).then(|| [m[0] - d[1] / 2.0 / half, m[1] + d[0] / 2.0 / half])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot() -> Track {
        // 100 × 20 yarık, saat yönünün tersi.
        let arc = |to: Point, center: Point| Move::Arc { to, center, sweep: PI };
        Track::new(
            [10.0, 0.0],
            vec![Move::Line { to: [90.0, 0.0] }, arc([90.0, 20.0], [90.0, 10.0]), Move::Line { to: [10.0, 20.0] }, arc([10.0, 0.0], [10.0, 10.0])],
        )
    }

    #[test]
    fn bol_dondur_ters_cevir() {
        let t = slot();
        let l = 160.0 + 20.0 * PI;
        assert!((t.length() - l).abs() < 1e-9);
        for s in [0.0, 13.0, 80.0, 95.5, 130.0, l - 0.5] {
            let r = t.rotated(s);
            assert!((r.length() - l).abs() < 1e-6 && dist(r.start, r.end()) < 1e-9, "{s}");
            assert!(dist(r.start, t.at(s).0) < 1e-9);
            assert!((r.area() - t.area()).abs() < 1.0);
            let (near, d) = t.nearest(r.start);
            assert!(d < 1e-6 && ((near - s).abs() < 1e-6 || (near - s).abs() > l - 1e-6));
        }
        let part = t.slice(70.0, 100.0);
        assert!((part.length() - 30.0).abs() < 1e-9 && dist(part.start, [80.0, 0.0]) < 1e-9);
        assert!((t.reversed().area() + t.area()).abs() < 1e-6);
        let ring = Track::new([5.0, 0.0], vec![Move::Arc { to: [5.0, 0.0], center: [0.0, 0.0], sweep: TAU }]);
        let r = ring.rotated(2.5 * PI);
        assert_eq!(r.moves.len(), 1);
        assert!(dist(r.start, [0.0, 5.0]) < 1e-9 && r.circle().is_some());
    }

    #[test]
    fn elips_yaylara_donusur() {
        let e = Segment::Arc { center: [0.0, 0.0], radii: [60.0, 25.0], rotation: 0.3, start: 0.0, sweep: TAU };
        let start = [60.0 * 0.3f64.cos(), 60.0 * 0.3f64.sin()];
        let c = Contour { start, segments: vec![e.clone()] };
        let t = Track::of(&c, true);
        assert!(dist(t.start, t.end()) < 1e-9);
        assert!(t.moves.len() < 200, "{}", t.moves.len());
        for q in Path::new(0, c, true).flatten(0.0005) {
            assert!(t.nearest(q).1 < 0.015, "{q:?} {}", t.nearest(q).1);
        }
    }
}
