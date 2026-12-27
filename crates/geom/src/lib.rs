//! Özgün eğrileri koruyan geometri çekirdeği. Bütün ölçüler milimetre, y yukarı.
//!
//! Akış: ham nesneler → [`chain`] (tekrar silme, uç birleştirme, boşluk ve köprü) →
//! [`parts`] (dış hat, delik, markalama ağacı) → yerleştirme çokgeni. Çıktıya her zaman
//! özgün eğriler gider; çokgen yalnız yerleştirme ve ekran içindir.

pub mod arcs;
pub mod chain;
pub mod nurbs;
pub mod parts;

pub use nestbolt_core::curves::{Affine, Contour, Point, Segment};
pub use nestbolt_validator::{Polygon, RigidTransform};
use serde::{Deserialize, Serialize};

pub fn dist(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Açık veya kapalı bir çizgi. `bridges` içindeki parçalar özgün çizimde yoktur: tutma
/// köprüsünü yerleştirme için kapatırlar, dışa aktarırken yazılmazlar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Path {
    /// İçe aktarmadaki stil (katman + renk) sırası.
    pub style: usize,
    pub closed: bool,
    pub curve: Contour,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<usize>,
}

impl Path {
    pub fn new(style: usize, curve: Contour, closed: bool) -> Self {
        Self { style, closed, curve, bridges: Vec::new() }
    }

    pub fn end(&self) -> Point {
        self.curve.segments.last().map_or(self.curve.start, Segment::end)
    }

    /// Eğriye en çok `tolerance` uzaklıkta noktalar; kapalı çizgide ilk nokta yinelenmez.
    pub fn flatten(&self, tolerance: f64) -> Vec<Point> {
        let mut out = vec![self.curve.start];
        let mut from = self.curve.start;
        for s in &self.curve.segments {
            if s.flatten(from, tolerance, &mut out).is_err() {
                out.push(s.end());
            }
            from = s.end();
        }
        out.dedup_by(|a, b| dist(*a, *b) < 1e-9);
        if self.closed && out.len() > 1 && dist(out[0], out[out.len() - 1]) <= chain::JOIN {
            out.pop();
        }
        out
    }

    /// Eğrinin tam sınırları. Köşeleri seyrek alınmış çizginin sınırı dairede yüzde birler
    /// kadar küçük çıkar; ölçü onayında gösterilen sayı bu olmalı.
    pub fn bounds(&self) -> Bounds {
        let mut from = self.curve.start;
        let mut points = vec![from];
        for s in &self.curve.segments {
            extremes(s, from, &mut points);
            from = s.end();
            points.push(from);
        }
        bounds(points)
    }

    /// Köprüler çıkarıldıktan sonra gerçekten kesilecek çizgiler: (eğri, kapalı mı).
    pub fn cut_pieces(&self) -> Vec<(Contour, bool)> {
        if self.bridges.is_empty() {
            return vec![(self.curve.clone(), self.closed)];
        }
        let n = self.curve.segments.len();
        let starts: Vec<Point> = std::iter::once(self.curve.start).chain(self.curve.segments.iter().map(Segment::end)).collect();
        // Kapalı çizgide ilk köprüden sonra başlanır; başlangıç noktası köprü olmayan bir yeri bölmez.
        let first = if self.closed { self.bridges[0] + 1 } else { 0 };
        let (mut out, mut current): (Vec<(Contour, bool)>, Option<Contour>) = (Vec::new(), None);
        for k in 0..n {
            let i = (first + k) % n;
            if self.bridges.contains(&i) {
                out.extend(current.take().map(|c| (c, false)));
            } else {
                current.get_or_insert_with(|| Contour { start: starts[i], segments: Vec::new() }).segments.push(self.curve.segments[i].clone());
            }
        }
        out.extend(current.map(|c| (c, false)));
        out
    }

    pub fn length(&self) -> f64 {
        let mut from = self.curve.start;
        let mut total = 0.0;
        for (i, s) in self.curve.segments.iter().enumerate() {
            if !self.bridges.contains(&i) {
                total += length(s, from);
            }
            from = s.end();
        }
        total
    }

    pub fn transformed(&self, a: &Affine) -> Self {
        Self { curve: self.curve.transformed(a), ..self.clone() }
    }
}

/// Eğrinin yatay veya dikey uç verdiği iç noktalar.
fn extremes(s: &Segment, from: Point, out: &mut Vec<Point>) {
    match s {
        Segment::Line { .. } => {}
        Segment::Arc { center, radii: [a, b], rotation, start, sweep } => {
            let (sin, cos) = rotation.sin_cos();
            for angle in [(-b * sin).atan2(a * cos), (b * cos).atan2(a * sin)] {
                // Yayın taradığı aralıktaki her yarım tur bir uçtur.
                let (low, high) = (start.min(start + sweep), start.max(start + sweep));
                let first = ((low - angle) / std::f64::consts::PI).ceil();
                for k in 0..4 {
                    let t = angle + (first + f64::from(k)) * std::f64::consts::PI;
                    if t > high {
                        break;
                    }
                    let (x, y) = (a * t.cos(), b * t.sin());
                    out.push([center[0] + x * cos - y * sin, center[1] + x * sin + y * cos]);
                }
            }
        }
        Segment::Quad { control, to } => {
            for k in 0..2 {
                let t = (from[k] - control[k]) / (from[k] - 2.0 * control[k] + to[k]);
                if t > 0.0 && t < 1.0 {
                    let (m, p) = (1.0 - t, |i: usize| (from[i], control[i], to[i]));
                    out.push([0, 1].map(|i| m * m * p(i).0 + 2.0 * m * t * p(i).1 + t * t * p(i).2));
                }
            }
        }
        Segment::Cubic { controls: [c, d], to } => {
            for k in 0..2 {
                // Türevin kökleri: a·t² + 2·b·t + e = 0
                let (p, q, r) = (c[k] - from[k], d[k] - c[k], to[k] - d[k]);
                let (a, b, e) = (p - 2.0 * q + r, q - p, p);
                let root = (b * b - a * e).max(0.0).sqrt();
                let w = -(b + root.copysign(b));
                for t in [w / a, e / w] {
                    if t > 0.0 && t < 1.0 {
                        let m = 1.0 - t;
                        out.push([0, 1].map(|i| m * m * m * from[i] + 3.0 * m * m * t * c[i] + 3.0 * m * t * t * d[i] + t * t * t * to[i]));
                    }
                }
            }
        }
    }
}

/// Eğri uzunluğu. Bézier için uyarlamalı Gauss–Legendre: Nestbolt'un kiriş sınırlı
/// yöntemiyle aynı sonuç, yüzlerce kat az işlem.
pub fn length(s: &Segment, from: Point) -> f64 {
    let (d, n) = match s {
        Segment::Cubic { controls: [a, b], to } => {
            let v = |p: Point, q: Point| [3.0 * (q[0] - p[0]), 3.0 * (q[1] - p[1])];
            ([v(from, *a), v(*a, *b), v(*b, *to)], 3)
        }
        Segment::Quad { control, to } => {
            let v = |p: Point, q: Point| [2.0 * (q[0] - p[0]), 2.0 * (q[1] - p[1])];
            ([v(from, *control), v(*control, *to), [0.0; 2]], 2)
        }
        _ => return s.length(from),
    };
    let speed = |t: f64| {
        let m = 1.0 - t;
        let w = if n == 3 { [m * m, 2.0 * m * t, t * t] } else { [m, t, 0.0] };
        let c = |i: usize| w[0] * d[0][i] + w[1] * d[1][i] + w[2] * d[2][i];
        c(0).hypot(c(1))
    };
    const X: [(f64, f64); 3] =
        [(0.0, 0.568_888_888_888_888_9), (0.538_469_310_105_683_1, 0.478_628_670_499_366_47), (0.906_179_845_938_664, 0.236_926_885_056_189_1)];
    let gauss = |a: f64, b: f64| {
        let (m, h) = ((a + b) / 2.0, (b - a) / 2.0);
        h * X.iter().map(|&(x, w)| if x == 0.0 { w * speed(m) } else { w * (speed(m - h * x) + speed(m + h * x)) }).sum::<f64>()
    };
    let mut stack = vec![(0.0, 1.0, gauss(0.0, 1.0), 0)];
    let mut total = 0.0;
    while let Some((a, b, whole, depth)) = stack.pop() {
        let m = (a + b) / 2.0;
        let (l, r) = (gauss(a, m), gauss(m, b));
        if (l + r - whole).abs() <= 1e-9 * (1.0 + whole) || depth > 20 {
            total += l + r;
        } else {
            stack.extend([(a, m, l, depth + 1), (m, b, r, depth + 1)]);
        }
    }
    total
}

pub fn translation(t: Point) -> Affine {
    Affine { t, ..Affine::IDENTITY }
}

pub fn reversed(curve: &Contour) -> Contour {
    let starts: Vec<Point> = std::iter::once(curve.start).chain(curve.segments.iter().map(Segment::end)).collect();
    Contour {
        start: starts[starts.len() - 1],
        segments: curve
            .segments
            .iter()
            .enumerate()
            .rev()
            .map(|(i, s)| {
                let to = starts[i];
                match s {
                    Segment::Line { .. } => Segment::Line { to },
                    Segment::Quad { control, .. } => Segment::Quad { control: *control, to },
                    Segment::Cubic { controls: [a, b], .. } => Segment::Cubic { controls: [*b, *a], to },
                    Segment::Arc { center, radii, rotation, start, sweep } => {
                        Segment::Arc { center: *center, radii: *radii, rotation: *rotation, start: start + sweep, sweep: -sweep }
                    }
                }
            })
            .collect(),
    }
}

/// `[x0, y0, x1, y1]`
pub type Bounds = [f64; 4];

pub fn bounds(points: impl IntoIterator<Item = Point>) -> Bounds {
    points
        .into_iter()
        .fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

/// İşaretli alan; saat yönünün tersi pozitiftir.
pub fn area(p: &[Point]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

pub fn inside(q: Point, poly: &[Point]) -> bool {
    let mut odd = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

pub fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, [a[0] + t * d[0], a[1] + t * d[1]])
}

/// Kapalı çokgeni en çok `tolerance` saparak seyreltir (Douglas–Peucker).
pub fn simplify(ring: &[Point], tolerance: f64) -> Vec<Point> {
    if ring.len() < 5 {
        return ring.to_vec();
    }
    // Halkayı birbirinden uzak iki noktadan böler; ikisi de her zaman kalır.
    let far = (0..ring.len()).max_by(|&i, &j| dist(ring[0], ring[i]).total_cmp(&dist(ring[0], ring[j]))).unwrap_or(0);
    let mut keep = vec![false; ring.len() + 1];
    let at = |i: usize| ring[i % ring.len()];
    let mut stack = vec![(0, far), (far, ring.len())];
    while let Some((a, b)) = stack.pop() {
        keep[a] = true;
        keep[b] = true;
        let worst = (a + 1..b).map(|i| (segment_distance(at(i), at(a), at(b)), i)).max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, i)) = worst
            && d > tolerance
        {
            stack.extend([(a, i), (i, b)]);
        }
    }
    (0..ring.len()).filter(|&i| keep[i]).map(|i| ring[i]).collect()
}

/// Kapalı çizgiyi `by` mm dışa (eksi ise içe) kaydırır. Köşeler sivri kalır; bölünen yaylar yeniden yaya çevrilir.
pub fn offset(path: &Path, by: f64) -> anyhow::Result<Path> {
    let rings = offsets(path, by, Corner::Sharp(4.0));
    rings.into_iter().next().ok_or_else(|| anyhow::anyhow!("pay parçadan büyük"))
}

/// Kaydırılan çizginin dış köşesi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    /// Sivri kalır; köşeden uzaklığı payın bu katını aşacaksa kesilir.
    Sharp(f64),
    Round,
}

/// Kaydırınca oluşan bütün halkalar, büyükten küçüğe: dar bir çizgi içe kayınca bölünebilir,
/// ağzı dar bir girinti dışa kayınca kapanıp içeride ters yönlü bir halka bırakabilir.
pub fn offsets(path: &Path, by: f64, corner: Corner) -> Vec<Path> {
    use clipper2_rust::{EndType, JoinType, Path64, Point64, inflate_paths_64};
    const K: f64 = 1e5;
    let mut ring: Path64 = path.flatten(0.002).iter().map(|q| Point64::new((q[0] * K).round() as i64, (q[1] * K).round() as i64)).collect();
    if area(&path.flatten(0.01)) < 0.0 {
        ring.reverse();
    }
    let (join, limit) = match corner {
        Corner::Sharp(limit) => (JoinType::Miter, limit),
        Corner::Round => (JoinType::Round, 2.0),
    };
    let out = inflate_paths_64(&vec![ring], by * K, join, EndType::Polygon, limit, 0.002 * K);
    let rings = out.iter().map(|r| r.iter().map(|p| [p.x as f64 / K, p.y as f64 / K]).collect::<Vec<Point>>());
    let mut rings: Vec<Vec<Point>> = rings.filter(|r| r.len() > 2 && area(r).abs() > 1e-4).collect();
    rings.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
    let back = |ring: &Vec<Point>| {
        let ring = simplify(ring, 1e-4);
        let segments = ring[1..].iter().chain(&ring[..1]).map(|p| Segment::Line { to: *p }).collect();
        let mut p = Path::new(path.style, Contour { start: ring[0], segments }, true);
        arcs::recover(&mut p, &chain::Options::default(), &mut vec![]);
        p
    };
    rings.iter().map(back).collect()
}

/// İki kapalı çokgenin ortak alanı; ayrık kalan her bölüm ayrı halkadır.
pub fn common(a: &[Point], b: &[Point]) -> Vec<Vec<Point>> {
    use clipper2_rust::{FillRule, Path64, Point64, intersect_64};
    const K: f64 = 1e4;
    let ring = |r: &[Point]| -> Path64 { r.iter().map(|q| Point64::new((q[0] * K).round() as i64, (q[1] * K).round() as i64)).collect() };
    let out = intersect_64(&vec![ring(a)], &vec![ring(b)], FillRule::NonZero);
    out.iter().filter(|r| r.len() > 2).map(|r| r.iter().map(|p| [p.x as f64 / K, p.y as f64 / K]).collect()).collect()
}

/// Bir parçanın başındaki ve sonundaki yön.
fn headings(s: &Segment, from: Point) -> [Point; 2] {
    let to = s.end();
    let d = |a: Point, b: Point| [b[0] - a[0], b[1] - a[1]];
    // Denetim noktası uçla çakışıyorsa bir sonrakine bakılır.
    let first = |list: &[Point], from: Point| list.iter().map(|p| d(from, *p)).find(|v| v[0].hypot(v[1]) > 1e-9).unwrap_or([1.0, 0.0]);
    let back = |v: Point| [-v[0], -v[1]];
    match s {
        Segment::Line { .. } => [d(from, to); 2],
        Segment::Quad { control, .. } => [first(&[*control, to], from), back(first(&[*control, from], to))],
        Segment::Cubic { controls: [a, b], .. } => [first(&[*a, *b, to], from), back(first(&[*b, *a, from], to))],
        Segment::Arc { radii: [a, b], rotation, start, sweep, .. } => [*start, start + sweep].map(|t| {
            let (x, y) = (-a * t.sin() * sweep.signum(), b * t.cos() * sweep.signum());
            let (sin, cos) = rotation.sin_cos();
            [x * cos - y * sin, x * sin + y * cos]
        }),
    }
}

/// Makinenin yavaşlamadan geçtiği kesintisiz bölümlerin boyları: 20 dereceden keskin köşede bölünür.
pub fn stretches(c: &Contour) -> Vec<f64> {
    let limit = 20f64.to_radians().cos();
    let mut out: Vec<f64> = vec![];
    let mut last: Option<Point> = None;
    let mut from = c.start;
    for s in &c.segments {
        let l = length(s, from);
        if l < 1e-9 {
            continue;
        }
        let [a, b] = headings(s, from);
        let smooth = last.is_some_and(|p| (p[0] * a[0] + p[1] * a[1]) >= limit * p[0].hypot(p[1]) * a[0].hypot(a[1]));
        match out.last_mut().filter(|_| smooth) {
            Some(x) => *x += l,
            None => out.push(l),
        }
        last = Some(b);
        from = s.end();
    }
    out
}
