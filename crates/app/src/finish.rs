//! Net parçadan kesilecek parçaya: kenar bandı düşümü, işleme payı, dikiş payı, katta kesim,
//! damar açısı ve ayna eşi. Net şekil değişmez; kesilen şekil ondan her seferinde yeniden kurulur.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use snp_geom::{Affine, Contour, Path, Point, RigidTransform, Segment, bounds, dist, offset, parts::Shape, reversed, translation};

use crate::messages::{Code, fail};

/// Kenar sırası her yerde aynıdır: sol, alt, sağ, üst.
pub const SIDES: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Band {
    pub name: String,
    pub thickness: f64,
    /// Rulo eni.
    pub width: f64,
    /// Bandın kalınlığı kesim ölçüsünden düşülür.
    pub deduct: bool,
}

/// Parçaya ayrıca yapılan iş: büküm, delme, menteşe… Birim fiyat parça başınadır.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extra {
    pub name: String,
    /// Bir parçada kaç tane.
    pub count: f64,
    pub price: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finish {
    pub bands: [Option<Band>; SIDES],
    /// Her kenara eklenen işleme payı: x yönünde, y yönünde.
    pub allow: [f64; 2],
    /// Dikiş veya kenar payı: dış hat bu kadar büyür.
    pub seam: f64,
    /// Kalıbın damar açısı (derece): parça önce bu kadar döndürülür.
    pub turn: f64,
    /// Katta kesim: yarım kalıp bu kenardan açılır.
    pub fold: Option<u8>,
    /// Ayna eşi (sağ/sol çiftin diğer teki).
    pub flip: bool,
    /// Deride kabul edilen en düşük kalite; 1 en iyi. Boşsa her yer.
    pub grade: Option<u8>,
    /// Desende eşlenen nokta, net çizimin koordinatında.
    pub point: Option<Point>,
    /// Yüz işaretleri: ön, arka.
    pub faces: [String; 2],
    pub extras: Vec<Extra>,
}

/// Kesilecek şekil; `point` eşleme noktasının ondaki yeridir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Raw {
    /// Net şeklin ve işlemlerin özeti; değişince yeniden kurulur.
    pub from: String,
    pub shape: String,
    pub point: Option<Point>,
}

impl Finish {
    pub fn plain(&self) -> bool {
        *self == Self::default()
    }

    /// Kesilen şekli değiştiren bir işlem var mı?
    pub fn shapes(&self) -> bool {
        self.bands.iter().flatten().any(|b| b.deduct && b.thickness > 0.0)
            || self.allow != [0.0; 2]
            || self.seam != 0.0
            || self.turn != 0.0
            || self.fold.is_some()
            || self.flip
    }

    pub fn check(&self) -> Result<()> {
        let ok = |v: f64, low: f64, high: f64| v.is_finite() && (low..=high).contains(&v);
        for b in self.bands.iter().flatten() {
            ensure!(ok(b.thickness, 0.0, 50.0) && ok(b.width, 0.0, 1000.0), fail(Code::BadNumber, &[&b.thickness]));
        }
        ensure!(self.allow.iter().all(|v| ok(*v, 0.0, 500.0)), fail(Code::BadNumber, &[&self.allow[0].max(self.allow[1])]));
        ensure!(ok(self.seam, 0.0, 200.0), fail(Code::BadNumber, &[&self.seam]));
        ensure!(ok(self.turn, -360.0, 360.0), fail(Code::BadNumber, &[&self.turn]));
        ensure!(self.fold.is_none_or(|s| usize::from(s) < SIDES), fail(Code::BadNumber, &[&"fold"]));
        ensure!(self.grade.is_none_or(|g| (1..=9).contains(&g)), fail(Code::BadNumber, &[&"grade"]));
        ensure!(self.point.is_none_or(|p| p.iter().all(|v| v.is_finite())), fail(Code::BadNumber, &[&"point"]));
        ensure!(self.extras.iter().all(|e| ok(e.count, 0.0, 1e6) && ok(e.price, 0.0, 1e9)), fail(Code::BadNumber, &[&"extra"]));
        Ok(())
    }

    /// Kenar bandı boyları (mm), net ölçüden; `spare` her kenardaki kesim payıdır.
    pub fn band_lengths(&self, net: [f64; 2], spare: f64) -> [f64; SIDES] {
        std::array::from_fn(|i| if self.bands[i].is_some() { net[1 - i % 2] + spare } else { 0.0 })
    }
}

/// Köşeleri dik, kenarları eksenlere paralel dikdörtgen mi?
fn boxed(s: &Shape) -> bool {
    let lines = s.outer.curve.segments.iter().all(|s| matches!(s, Segment::Line { .. }));
    let ring = snp_geom::area(&s.outer.flatten(0.01)).abs();
    lines && (ring - s.size[0] * s.size[1]).abs() <= 1e-3 * (s.size[0] + s.size[1])
}

fn rect(style: usize, b: [f64; 4]) -> Path {
    let p = [[b[2], b[1]], [b[2], b[3]], [b[0], b[3]], [b[0], b[1]]];
    Path::new(style, Contour { start: [b[0], b[1]], segments: p.map(|to| Segment::Line { to }).to_vec() }, true)
}

/// `side` kenarının doğrusuna göre ayna.
fn mirror(size: [f64; 2], side: usize) -> Affine {
    let axis = side % 2;
    let at = if side < 2 { 0.0 } else { size[axis] };
    let mut a = Affine::IDENTITY;
    a.m[axis][axis] = -1.0;
    a.t[axis] = 2.0 * at;
    a
}

/// Yarım kalıbı kat kenarından açar: eğriler olduğu gibi aynalanır.
fn unfolded(name: &str, s: &Shape, side: usize) -> Result<Shape> {
    const E: f64 = 0.02;
    let axis = side % 2;
    let at = if side < 2 { 0.0 } else { s.size[axis] };
    let on = |p: Point| (p[axis] - at).abs() <= E;
    let segments = &s.outer.curve.segments;
    let n = segments.len();
    let starts: Vec<Point> = std::iter::once(s.outer.curve.start).chain(segments.iter().map(Segment::end)).collect();
    let edge = |i: usize| matches!(segments[i], Segment::Line { .. }) && on(starts[i]) && on(starts[i + 1]) && dist(starts[i], starts[i + 1]) > E;
    let flat: Vec<bool> = (0..n).map(edge).collect();
    // Kat kenarı tek parça bir doğru olmalı; arka arkaya bölünmüş olabilir.
    let runs = (0..n).filter(|i| flat[*i] && !flat[(i + n - 1) % n]).count();
    ensure!(runs == 1, fail(Code::NoFold, &[&name]));
    let first = (0..n).find(|i| !flat[*i] && flat[(i + n - 1) % n]).ok_or_else(|| fail(Code::NoFold, &[&name]))?;
    let open: Vec<Segment> = (0..n).map(|k| (first + k) % n).take_while(|i| !flat[*i]).map(|i| segments[i].clone()).collect();
    let half = Contour { start: starts[first], segments: open };
    let flip = mirror(s.size, side);
    let other = reversed(&half.transformed(&flip));
    let mut segments = half.segments.clone();
    segments.extend(other.segments);
    let both = |list: &Vec<Path>| -> Vec<Path> { list.iter().cloned().chain(list.iter().map(|p| p.transformed(&flip))).collect() };
    // Kat çizgisinin kendisi açılmış kalıpta çizilmez.
    let lines: Vec<Path> = s.lines.iter().filter(|p| !p.flatten(0.1).iter().all(|q| on(*q))).cloned().collect();
    Ok(Shape { outer: Path::new(s.outer.style, Contour { start: half.start, segments }, true), holes: both(&s.holes), lines: both(&lines), ..s.clone() })
}

/// Sıfır noktasını sol alt köşeye alır, ölçüyü ve alanı yeniden hesaplar.
fn settled(s: Shape) -> (Shape, Affine) {
    let b = s.outer.bounds();
    let to = translation([-b[0], -b[1]]);
    let mut s = s.transformed(&to);
    let area = |p: &Path| snp_geom::area(&p.flatten(0.002)).abs();
    s.size = [b[2] - b[0], b[3] - b[1]];
    s.area = area(&s.outer) - s.holes.iter().map(area).sum::<f64>();
    (s, to)
}

/// Net şekilden kesilecek şekil ve eşleme noktasının yeni yeri.
pub fn cut_shape(name: &str, net: &Shape, f: &Finish) -> Result<(Shape, Option<Point>)> {
    let mut s = net.clone();
    let mut point = f.point;
    let mut step = |s: Shape, a: Option<Affine>| {
        let (s, to) = settled(s);
        for a in a.iter().chain([&to]) {
            point = point.map(|p| a.apply(p));
        }
        s
    };
    if let Some(side) = f.fold {
        s = step(unfolded(name, &s, usize::from(side))?, None);
    }
    let cut = |i: usize| f.bands[i].as_ref().filter(|b| b.deduct).map_or(0.0, |b| b.thickness);
    if (0..SIDES).any(|i| cut(i) > 0.0) || f.allow != [0.0; 2] {
        ensure!(boxed(&s), fail(Code::NotBox, &[&name]));
        let ([w, h], [x, y]) = (s.size, f.allow);
        let b = [cut(0) - x, cut(1) - y, w - cut(2) + x, h - cut(3) + y];
        ensure!(b[2] - b[0] > 1.0 && b[3] - b[1] > 1.0, fail(Code::TooThin, &[&name]));
        s.outer = rect(s.outer.style, b);
        s = step(s, None);
    }
    if f.seam > 0.0 {
        s.outer = offset(&s.outer, f.seam).map_err(|_| fail(Code::TooThin, &[&name]))?;
        s = step(s, None);
    }
    if f.flip || f.turn != 0.0 {
        // Önce ayna, sonra dönüş: iki tek de aynı damar yönünde durur.
        let radians = if f.flip { -f.turn } else { f.turn }.to_radians();
        let a = Affine::placement(&RigidTransform { translation: [0.0; 2], rotation_radians: radians, mirrored: f.flip });
        s = step(s.transformed(&a), Some(a));
    }
    Ok((s, point))
}

/// İki ucu arasındaki doğrultu: damar çizgisi katmanından damar açısı (derece, −90…90).
pub fn grain_angle(line: &Path) -> f64 {
    let b = bounds(line.flatten(0.1));
    let (p, q) = (line.curve.start, line.end());
    let d = if dist(p, q) > 1e-6 { [q[0] - p[0], q[1] - p[1]] } else { [b[2] - b[0], b[3] - b[1]] };
    let a = d[1].atan2(d[0]).to_degrees();
    let a = if a > 90.0 {
        a - 180.0
    } else if a <= -90.0 {
        a + 180.0
    } else {
        a
    };
    (a * 1e6).round() / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(outer: Path, holes: Vec<Path>) -> Shape {
        settled(Shape { outer, holes, lines: vec![], size: [0.0; 2], area: 0.0 }).0
    }

    fn band(t: f64) -> Option<Band> {
        Some(Band { name: "PVC".into(), thickness: t, width: 22.0, deduct: true })
    }

    #[test]
    fn bant_dusumu_ve_isleme_payi_elle_hesapla_ayni() {
        // Net 600 × 400; iki uzun kenar 2 mm, sol kenar 0,8 mm; her kenara 1 mm işleme payı.
        let f = Finish { bands: [band(0.8), band(2.0), None, band(2.0)], allow: [1.0, 1.0], ..Default::default() };
        let (s, _) = cut_shape("p", &shape(rect(0, [0.0, 0.0, 600.0, 400.0]), vec![]), &f).unwrap();
        assert!((s.size[0] - (600.0 - 0.8 + 2.0)).abs() < 1e-9 && (s.size[1] - (400.0 - 4.0 + 2.0)).abs() < 1e-9, "{:?}", s.size);
        assert_eq!(f.band_lengths([600.0, 400.0], 0.0), [400.0, 600.0, 0.0, 600.0]);
        assert_eq!(f.band_lengths([600.0, 400.0], 50.0), [450.0, 650.0, 0.0, 650.0]);
        // Düşüm kapalıysa ölçü değişmez.
        let off = Finish { bands: f.bands.clone().map(|b| b.map(|b| Band { deduct: false, ..b })), ..Default::default() };
        assert!(!off.shapes());
    }

    #[test]
    fn yarim_kalip_kat_kenarindan_acilir() {
        // Dörtte bir daire: 100 mm yarıçap; sol kenardan açılınca yarım daire olur.
        let arc = Segment::Arc { center: [0.0, 0.0], radii: [100.0, 100.0], rotation: 0.0, start: 0.0, sweep: std::f64::consts::FRAC_PI_2 };
        let q = Path::new(0, Contour { start: [0.0, 0.0], segments: vec![Segment::Line { to: [100.0, 0.0] }, arc, Segment::Line { to: [0.0, 0.0] }] }, true);
        let quarter = shape(q, vec![]);
        let (half, point) = cut_shape("p", &quarter, &Finish { fold: Some(0), point: Some([0.0, 50.0]), ..Default::default() }).unwrap();
        assert!((half.size[0] - 200.0).abs() < 1e-6 && (half.area - std::f64::consts::PI * 5000.0).abs() < 1.0, "{:?} {}", half.size, half.area);
        assert_eq!(half.outer.curve.segments.iter().filter(|s| matches!(s, Segment::Arc { .. })).count(), 2);
        assert!((point.unwrap()[0] - 100.0).abs() < 1e-9);
        let (whole, _) = cut_shape("p", &half, &Finish { fold: Some(1), ..Default::default() }).unwrap();
        assert!((whole.area - std::f64::consts::PI * 10_000.0).abs() < 2.0);
        // Düz kenarı olmayan yönden katlanamaz.
        assert!(cut_shape("p", &quarter, &Finish { fold: Some(2), ..Default::default() }).is_err());
    }

    #[test]
    fn dikis_payi_ayna_ve_damar_acisi() {
        let l = Path::new(
            0,
            Contour {
                start: [0.0, 0.0],
                segments: [[300.0, 0.0], [300.0, 100.0], [100.0, 100.0], [100.0, 250.0], [0.0, 250.0], [0.0, 0.0]].map(|to| Segment::Line { to }).to_vec(),
            },
            true,
        );
        let net = shape(l, vec![]);
        let (s, _) = cut_shape("p", &net, &Finish { seam: 10.0, ..Default::default() }).unwrap();
        assert!((s.size[0] - 320.0).abs() < 1e-3 && (s.size[1] - 270.0).abs() < 1e-3);
        // Sivri köşeli L: alan + çevre·pay + köşe kareleri (5 dışbükey, 1 içbükey).
        assert!((s.area - (net.area + 1100.0 * 10.0 + 4.0 * 100.0)).abs() < 1.0, "{}", s.area);
        let (m, p) = cut_shape("p", &net, &Finish { flip: true, point: Some([0.0, 0.0]), ..Default::default() }).unwrap();
        assert!((m.area - net.area).abs() < 1e-6 && (p.unwrap()[0] - 300.0).abs() < 1e-9);
        let (t, _) = cut_shape("p", &net, &Finish { turn: 90.0, ..Default::default() }).unwrap();
        assert!((t.size[0] - 250.0).abs() < 1e-6 && (t.size[1] - 300.0).abs() < 1e-6);
    }
}
