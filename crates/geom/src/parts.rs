//! Kapalı çizgilerden parça ağacı: dış hat, delik, içindeki çizgi ve markalama.
use anyhow::{Result, ensure};
use nestbolt_validator::{Footprint, Units};
use serde::{Deserialize, Serialize};

use crate::{Affine, Bounds, Path, Point, Polygon, RigidTransform, area, bounds, chain::Grid, dist, inside, simplify, translation};

/// Denetim çokgeninin eğriden en büyük sapması (mm).
pub const FINE: f64 = 0.002;
/// Yerleştirme çokgeninin en büyük sapması (mm); çokgen bu kadar dışa alınır.
pub const COARSE: f64 = 0.03;

/// Yerleştirilecek parça. Sıfır noktası dış hattın sol alt köşesidir.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shape {
    pub outer: Path,
    pub holes: Vec<Path>,
    /// Parçayla birlikte taşınan açık kesimler ve markalama.
    pub lines: Vec<Path>,
    pub size: [f64; 2],
    /// Net alan (mm²).
    pub area: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Found {
    pub shape: Shape,
    /// Çizimdeki eş kopyaların sol alt köşeleri; boyu adettir.
    pub at: Vec<Point>,
}

#[derive(Debug, Default)]
pub struct Tree {
    pub parts: Vec<Found>,
    /// Hiçbir parçanın içinde kalmayan çizgiler.
    pub loose: Vec<Path>,
}

struct Ring {
    path: Path,
    points: Vec<Point>,
    b: Bounds,
    area: f64,
}

fn ring(path: Path) -> Ring {
    let points = path.flatten(0.01);
    Ring { b: path.bounds(), area: area(&points).abs(), path, points }
}

fn holds(outer: &Ring, b: &Bounds, points: &[Point]) -> bool {
    let o = &outer.b;
    const E: f64 = 0.005;
    if b[0] < o[0] - E || b[1] < o[1] - E || b[2] > o[2] + E || b[3] > o[3] + E {
        return false;
    }
    // Kenara değen noktalar yanıltmasın: örneklerin çoğunluğu sayılır.
    let step = points.len().div_ceil(15).max(1);
    let sample: Vec<bool> = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .step_by(step)
        .map(|(a, b)| inside([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], &outer.points))
        .collect();
    sample.iter().filter(|x| **x).count() * 2 > sample.len()
}

/// `cuts`: kapalı kesim çizgileri; `lines`: açık kesimler ve markalama.
pub fn tree(cuts: Vec<Path>, lines: Vec<Path>) -> Tree {
    let mut rings: Vec<Ring> = cuts.into_iter().map(ring).filter(|r| r.area > 1e-6).collect();
    rings.sort_by(|a, b| b.area.total_cmp(&a.area));
    // Büyükten küçüğe: en son bulunan kapsayan, en küçük kapsayandır.
    let mut parent = vec![None; rings.len()];
    let mut depth = vec![0usize; rings.len()];
    for i in 1..rings.len() {
        parent[i] = (0..i).rev().find(|&j| holds(&rings[j], &rings[i].b, &rings[i].points));
        depth[i] = parent[i].map_or(0, |p| depth[p] + 1);
    }
    let mut slot = vec![usize::MAX; rings.len()];
    let mut raw: Vec<(usize, Vec<usize>, Vec<Path>)> = Vec::new();
    for i in 0..rings.len() {
        if depth[i] % 2 == 0 {
            slot[i] = raw.len();
            raw.push((i, vec![], vec![]));
        } else if let Some(p) = parent[i] {
            raw[slot[p]].1.push(i);
        }
    }
    let mut loose = Vec::new();
    for l in lines {
        let points = l.flatten(0.01);
        let b = bounds(points.iter().copied());
        match (0..rings.len()).rev().find(|&j| holds(&rings[j], &b, &points)) {
            // Deliğin içindeki işaret malzemeye düşmez ama parçanın çizimine aittir.
            Some(j) => raw[slot[if depth[j] % 2 == 0 { j } else { parent[j].unwrap_or(j) }]].2.push(l),
            None => loose.push(l),
        }
    }
    let mut parts: Vec<Found> = Vec::new();
    for (o, holes, lines) in raw {
        let at = [rings[o].b[0], rings[o].b[1]];
        let to = translation([-at[0], -at[1]]);
        let net = rings[o].area - holes.iter().map(|&h| rings[h].area).sum::<f64>();
        let shape = Shape {
            size: [rings[o].b[2] - at[0], rings[o].b[3] - at[1]],
            area: net,
            outer: rings[o].path.transformed(&to),
            holes: holes.iter().map(|&h| rings[h].path.transformed(&to)).collect(),
            lines: lines.iter().map(|l| l.transformed(&to)).collect(),
        };
        match parts.iter_mut().find(|p| p.shape.same(&shape)) {
            Some(p) => p.at.push(at),
            None => parts.push(Found { shape, at: vec![at] }),
        }
    }
    Tree { parts, loose }
}

/// Kendini kesen veya değen çizgilerin kapladığı alan, basit çokgenler olarak.
fn cover(p: &Polygon) -> Result<Vec<Polygon>> {
    use clipper2_rust::{ClipType, Clipper64, FillRule, Path64, Paths64, Point64, PolyTree64};
    const K: f64 = 1e6;
    let ring = |r: &Vec<Point>| -> Path64 { r.iter().map(|q| Point64::new((q[0] * K).round() as i64, (q[1] * K).round() as i64)).collect() };
    let run = |kind, subject: &Paths64, clip: &Paths64| -> Result<PolyTree64> {
        let mut engine = Clipper64::new();
        engine.add_subject(subject);
        engine.add_clip(clip);
        let mut tree = PolyTree64::new();
        ensure!(engine.execute_tree(kind, FillRule::NonZero, &mut tree, &mut vec![]) && engine.error_code() == 0, "kontur birleştirilemedi");
        Ok(tree)
    };
    let holes: Paths64 = p.holes.iter().map(ring).collect();
    let tree = run(ClipType::Difference, &vec![ring(&p.outer)], &holes)?;
    let points = |i: usize| -> Vec<Point> { tree.nodes[i].polygon().iter().map(|q| [q.x as f64 / K, q.y as f64 / K]).collect() };
    Ok((1..tree.nodes.len())
        .filter(|&i| !tree.is_hole(i))
        .map(|i| Polygon { outer: points(i), holes: tree.nodes[i].children().iter().map(|&j| points(j)).collect() })
        // Kesişmeden artan kırıntı parça değildir.
        .filter(|p| area(&p.outer).abs() > 1e-4)
        .collect())
}

impl Shape {
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(&self.outer).chain(&self.holes).chain(&self.lines)
    }

    /// Yalnız ötelenmiş, 0,005 mm içinde aynı çizim mi?
    fn same(&self, o: &Shape) -> bool {
        const E: f64 = 0.005;
        if (self.size[0] - o.size[0]).abs() > E
            || (self.size[1] - o.size[1]).abs() > E
            || (self.area - o.area).abs() > E * (self.size[0] + self.size[1])
            || self.holes.len() != o.holes.len()
            || self.lines.len() != o.lines.len()
        {
            return false;
        }
        let points = |s: &Shape| -> Vec<(bool, Point)> {
            s.paths().enumerate().flat_map(|(i, p)| p.flatten(0.02).into_iter().map(move |q| (i > s.holes.len(), q))).collect()
        };
        let (a, b) = (points(self), points(o));
        let covered = |from: &[(bool, Point)], to: &[(bool, Point)]| {
            let mut grid = Grid::new(E);
            to.iter().enumerate().for_each(|(i, p)| grid.add(p.1, i));
            from.iter().all(|p| grid.near(p.1).any(|i| to[i].0 == p.0 && dist(to[i].1, p.1) <= E))
        };
        a.len() == b.len() && covered(&a, &b) && covered(&b, &a)
    }

    pub fn transformed(&self, a: &Affine) -> Shape {
        let f = |p: &Vec<Path>| p.iter().map(|p| p.transformed(a)).collect();
        Shape { outer: self.outer.transformed(a), holes: f(&self.holes), lines: f(&self.lines), ..self.clone() }
    }

    /// Parçanın içinde, kenarlara en uzak noktaya yakın bir yer ve oradaki boş yarıçap: numara için.
    pub fn label(&self) -> (Point, f64) {
        let rings: Vec<Vec<Point>> = std::iter::once(&self.outer).chain(&self.holes).map(|p| simplify(&p.flatten(0.1), 0.2)).collect();
        let room = |p: Point| {
            let solid = inside(p, &rings[0]) && !rings[1..].iter().any(|h| inside(p, h));
            let d = rings.iter().flat_map(|r| (0..r.len()).map(move |i| crate::segment_distance(p, r[i], r[(i + 1) % r.len()]))).fold(f64::INFINITY, f64::min);
            if solid { d } else { -d }
        };
        let (mut at, mut half) = ([self.size[0] / 2.0, self.size[1] / 2.0], [self.size[0] / 2.0, self.size[1] / 2.0]);
        let mut best = (at, room(at));
        // Önce kaba ızgara, sonra en iyi hücrenin çevresinde daha ince.
        for _ in 0..3 {
            for i in 0..=14 {
                for j in 0..=14 {
                    let p = [at[0] + half[0] * (i as f64 / 7.0 - 1.0), at[1] + half[1] * (j as f64 / 7.0 - 1.0)];
                    let r = room(p);
                    if r > best.1 {
                        best = (p, r);
                    }
                }
            }
            at = best.0;
            half = half.map(|h| h / 7.0);
        }
        best
    }

    fn footprint(&self, f: impl Fn(&Path) -> Vec<Point>) -> Result<Footprint> {
        let holes: Vec<_> = self.holes.iter().map(&f).filter(|h| h.len() > 2).collect();
        let p = Polygon { outer: f(&self.outer), holes };
        // Gerçek çizimlerde dış hat mikron düzeyinde kendini kesebilir veya delik kenara
        // değebilir; o zaman çevrelenen bütün alan alınır, yerleşim güvenli tarafta kalır.
        Footprint::new(&p, Units::Mm, RigidTransform::default()).or_else(|_| {
            let whole = cover(&p)?;
            Footprint::from_polygons(&whole, Units::Mm, RigidTransform::default()).or_else(|_| {
                let solid: Vec<Polygon> = whole.into_iter().map(|p| Polygon { holes: vec![], ..p }).collect();
                Footprint::from_polygons(&solid, Units::Mm, RigidTransform::default())
            })
        })
    }

    /// Son denetimde kullanılan ince çokgen.
    pub fn fine(&self) -> Result<Footprint> {
        self.footprint(|p| p.flatten(FINE))
    }

    /// Yerleştirme çokgeni: gerçek şekli bütünüyle kaplar, köşe sayısı azdır.
    /// Yalnız düz kenarlı parçada büyütme yoktur; tam ölçüsüne sığar.
    pub fn nesting(&self) -> Result<Vec<Polygon>> {
        let exact = self.outer.curve.segments.iter().chain(self.holes.iter().flat_map(|h| &h.curve.segments)).all(|s| matches!(s, crate::Segment::Line { .. }))
            && self.paths().map(|p| p.curve.segments.len()).sum::<usize>() < 200;
        if exact {
            return self.footprint(|p| simplify(&p.flatten(FINE), 1e-6))?.polygons();
        }
        // Ayrıntılı eğride köşe sayısı aramayı yavaşlatır; pay en çok 0,1 mm'ye çıkarılır.
        let mut out = self.covering(COARSE)?;
        for tolerance in [0.06, 0.1] {
            if out.iter().map(|p| p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>()).sum::<usize>() <= 600 {
                break;
            }
            out = self.covering(tolerance)?;
        }
        Ok(out)
    }

    /// Şekli en çok yaklaşık `2 * tolerance` büyüterek kaplayan seyrek çokgen.
    fn covering(&self, tolerance: f64) -> Result<Vec<Polygon>> {
        // Büyütülen çokgenin yuvarlak köşeleri bir kez daha seyreltilir; payı baştan eklenir.
        const THIN: f64 = 0.004;
        let rough = self.footprint(|p| simplify(&p.flatten(0.005), tolerance - 0.005)).or_else(|_| self.fine())?;
        let mut polygons = rough.expand(tolerance + THIN)?.polygons()?;
        for p in &mut polygons {
            for r in std::iter::once(&mut p.outer).chain(&mut p.holes) {
                *r = simplify(r, THIN);
            }
            p.holes.retain(|h| h.len() > 2 && area(h).abs() > 0.5);
        }
        ensure!(!polygons.is_empty(), "parçanın alanı yok");
        Ok(polygons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Contour, Segment};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Path {
        let p = [[x + w, y], [x + w, y + h], [x, y + h], [x, y]];
        Path::new(0, Contour { start: [x, y], segments: p.map(|to| Segment::Line { to }).to_vec() }, true)
    }

    fn circle(x: f64, y: f64, r: f64) -> Path {
        let arc = Segment::Arc { center: [x, y], radii: [r, r], rotation: 0.0, start: 0.0, sweep: std::f64::consts::TAU };
        Path::new(0, Contour { start: [x + r, y], segments: vec![arc] }, true)
    }

    #[test]
    fn ic_ice_cizgiler_parca_ve_delik_olur() {
        let t = tree(vec![circle(25., 25., 5.), rect(0., 0., 50., 50.), circle(25., 25., 15.)], vec![rect(1., 1., 3., 3.), rect(90., 0., 1., 1.)]);
        assert_eq!((t.parts.len(), t.loose.len()), (2, 1));
        assert_eq!((t.parts[0].shape.holes.len(), t.parts[0].shape.lines.len()), (1, 1));
        assert!((t.parts[1].shape.size[0] - 10.0).abs() < 0.02);
    }

    #[test]
    fn es_kopyalar_adet_olur_donuk_olan_olmaz() {
        let t = tree(vec![rect(0., 0., 20., 10.), rect(30., 7., 20., 10.), rect(60., 0., 10., 20.)], vec![]);
        assert_eq!(t.parts.iter().map(|p| p.at.len()).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn yerlestirme_cokgeni_gercek_sekli_kaplar() {
        let t = tree(vec![circle(50., 50., 50.), circle(50., 50., 20.)], vec![]);
        let s = &t.parts[0].shape;
        let rough = s.nesting().unwrap();
        assert!(rough[0].outer.len() < 200);
        let rough = Footprint::from_polygons(&rough, Units::Mm, RigidTransform::default()).unwrap();
        let left = s.fine().unwrap().subtract(&rough).unwrap().map_or(0.0, |f| f.area());
        assert!(left < 1e-6, "{left}");
        assert!(rough.area() - s.fine().unwrap().area() < 100.0 * 3.2 * 0.08);
    }

    #[test]
    fn mikron_duzeyinde_kendini_kesen_hat_yerlesir() {
        let p = [[0., 0.], [40., 0.], [40., 30.], [0.004, 30.], [0.004, -0.003]];
        let c = Contour { start: p[0], segments: p.iter().skip(1).chain([&p[0]]).map(|&to| Segment::Line { to }).collect() };
        let c2 = Contour { start: [20., 0.], segments: [[25., 0.], [25., 5.], [20., 5.], [20., 0.]].map(|to| Segment::Line { to }).to_vec() };
        let t = tree(vec![Path::new(0, c, true), Path::new(0, c2, true)], vec![]);
        let f = t.parts[0].shape.fine().unwrap();
        assert!((f.area() - 1175.0).abs() < 0.2, "{}", f.area());
        assert_eq!(t.parts[0].shape.nesting().unwrap().len(), 1);
    }

    #[test]
    fn egrinin_siniri_tamdir() {
        let near = |b: [f64; 4], want: [f64; 4]| assert!((0..4).all(|k| (b[k] - want[k]).abs() < 1e-9), "{b:?}");
        near(circle(50., 50., 130.).bounds(), [-80., -80., 180., 180.]);
        let curve = |start, s| Path::new(0, Contour { start, segments: vec![s] }, false);
        let arc = |radii, rotation, start, sweep| Segment::Arc { center: [0., 0.], radii, rotation, start, sweep };
        use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
        // Çeyrek yay ortasında uç vermez; ters yönde aynı.
        near(curve([10., 0.], arc([10., 10.], 0., 0., FRAC_PI_2)).bounds(), [0., 0., 10., 10.]);
        near(curve([0., 10.], arc([10., 10.], 0., FRAC_PI_2, -FRAC_PI_2)).bounds(), [0., 0., 10., 10.]);
        // 45° dönük elips: yarı boy √((a²+b²)/2).
        let h = (500.0f64).sqrt();
        let p = [30.0 * FRAC_PI_4.cos(), 30.0 * FRAC_PI_4.sin()];
        near(curve(p, arc([30., 10.], FRAC_PI_4, 0., TAU)).bounds(), [-h, -h, h, h]);
        near(curve([0., 0.], Segment::Quad { control: [5., 10.], to: [10., 0.] }).bounds(), [0., 0., 10., 5.]);
        near(curve([0., 0.], Segment::Cubic { controls: [[0., 4.], [10., 4.]], to: [10., 0.] }).bounds(), [0., 0., 10., 3.]);
        near(curve([0., 0.], Segment::Cubic { controls: [[-3., 0.], [13., 0.]], to: [10., 0.] }).bounds(), {
            // x(t) uçları t ile 1−t bakışımlıdır.
            let b = curve([0., 0.], Segment::Cubic { controls: [[-3., 0.], [13., 0.]], to: [10., 0.] }).flatten(1e-9);
            let b = bounds(b);
            [b[0], 0., 10. - b[0], 0.]
        });
    }

    #[test]
    fn dikdortgen_tam_olcusunde_kalir() {
        let s = &tree(vec![rect(3., 3., 100., 50.)], vec![]).parts[0].shape;
        assert_eq!(bounds(s.nesting().unwrap()[0].outer.iter().copied()), [0., 0., 100., 50.]);
    }
}
