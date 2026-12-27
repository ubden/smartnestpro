//! Spline'ları kübik Bézier parçalarına çevirir. Üçüncü dereceye kadar rasyonel olmayan
//! spline'larda sonuç tamdır; diğerlerinde sapma [`FIT`] ile sınırlıdır.
use crate::{Contour, Point, Segment, dist};

/// Rasyonel ve yüksek dereceli eğrilerde izin verilen sapma (mm).
pub const FIT: f64 = 0.0005;

pub struct Nurbs {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub points: Vec<Point>,
    /// Boşsa rasyonel değildir.
    pub weights: Vec<f64>,
}

impl Nurbs {
    fn valid(&self) -> bool {
        let (n, p) = (self.points.len(), self.degree);
        (1..=15).contains(&p)
            && n > p
            && self.knots.len() > n + p
            && self.knots.windows(2).all(|k| k[1] >= k[0])
            && self.knots[n] > self.knots[p]
            && (self.weights.is_empty() || self.weights.len() == n && self.weights.iter().all(|w| *w > 0.0))
    }

    /// Homojen de Boor: `span` aralığında değer ve birinci türev.
    fn eval(&self, span: usize, u: f64) -> (Point, Point) {
        let (p, k) = (self.degree, &self.knots);
        let mut d: Vec<[f64; 3]> = (0..=p)
            .map(|j| {
                let i = span - p + j;
                let w = self.weights.get(i).copied().unwrap_or(1.0);
                [self.points[i][0] * w, self.points[i][1] * w, w]
            })
            .collect();
        let mut dd = [0.0; 3];
        for r in 1..=p {
            if r == p {
                let h = k[span + 1] - k[span];
                for c in 0..3 {
                    dd[c] = (d[p][c] - d[p - 1][c]) * p as f64 / h;
                }
            }
            for j in (r..=p).rev() {
                let i = span - p + j;
                let den = k[i + p + 1 - r] - k[i];
                let a = if den > 0.0 { (u - k[i]) / den } else { 0.0 };
                for c in 0..3 {
                    d[j][c] = (1.0 - a) * d[j - 1][c] + a * d[j][c];
                }
            }
        }
        let [x, y, w] = d[p];
        let q = [x / w, y / w];
        (q, [(dd[0] - q[0] * dd[2]) / w, (dd[1] - q[1] * dd[2]) / w])
    }

    pub fn to_contour(&self) -> Option<Contour> {
        if !self.valid() {
            return None;
        }
        let exact = self.degree <= 3 && self.weights.iter().all(|w| (w - self.weights[0]).abs() < 1e-12);
        let mut out: Option<Contour> = None;
        for s in self.degree..self.points.len() {
            let (a, b) = (self.knots[s], self.knots[s + 1]);
            if b > a {
                let c = out.get_or_insert_with(|| Contour { start: self.eval(s, a).0, segments: vec![] });
                self.fit(s, a, b, if exact { 0 } else { 12 }, &mut c.segments);
            }
        }
        out
    }

    fn fit(&self, s: usize, a: f64, b: f64, depth: u32, out: &mut Vec<Segment>) {
        let ((p, dp), (q, dq)) = (self.eval(s, a), self.eval(s, b));
        let h = (b - a) / 3.0;
        let c = [[p[0] + dp[0] * h, p[1] + dp[1] * h], [q[0] - dq[0] * h, q[1] - dq[1] * h]];
        let at = |t: f64| {
            let m = 1.0 - t;
            let w = [m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t];
            [0, 1].map(|i| w[0] * p[i] + w[1] * c[0][i] + w[2] * c[1][i] + w[3] * q[i])
        };
        let bad = depth > 0 && [0.25, 0.5, 0.75].iter().any(|&t| dist(at(t), self.eval(s, a + (b - a) * t).0) > FIT);
        if bad {
            let m = (a + b) / 2.0;
            self.fit(s, a, m, depth - 1, out);
            self.fit(s, m, b, depth - 1, out);
        } else {
            out.push(Segment::Cubic { controls: c, to: q });
        }
    }
}

/// Yalnız geçiş noktaları bilinen eğri: AutoCAD'in kurduğu C2 kübik. Düğüm aralığı kirişin
/// `power` kuvvetidir (1 kiriş, 0,5 karekök, 0 eşit). Uç teğeti yoksa doğal uç kullanılır.
/// `closed`: son nokta ilkine eğrilik sürekli bağlanır.
pub fn through_points(points: &[Point], tangents: [Option<Point>; 2], power: f64, closed: bool) -> Option<Contour> {
    let mut p = points.to_vec();
    p.dedup_by(|a, b| dist(*a, *b) < 1e-9);
    if closed && p.len() > 2 {
        if dist(p[0], p[p.len() - 1]) < 1e-9 {
            p.pop();
        }
        // Bir noktanın etkisi her aralıkta 0,27 katına iner: 24 nokta ötesi uç koşulunu görmez.
        let n = p.len();
        let around: Vec<Point> = (0..=n + 48).map(|i| p[(i + n * 24 - 24) % n]).collect();
        let c = through_points(&around, [None, None], power, false)?;
        return Some(Contour { start: p[0], segments: c.segments[24..24 + n].to_vec() });
    }
    let n = p.len();
    if n < 2 {
        return None;
    }
    let chord: Vec<f64> = p.windows(2).map(|w| dist(w[0], w[1])).collect();
    let h: Vec<f64> = chord.iter().map(|c| c.powf(power)).collect();
    // Teğetin yalnız yönü bilinir; boyu ortalama hızdır (kiriş aralığında tam 1).
    let speed = chord.iter().sum::<f64>() / h.iter().sum::<f64>();
    let unit = |t: Option<Point>| t.and_then(|v| Some(v[0].hypot(v[1])).filter(|l| *l > 1e-9).map(|l| [v[0] / l * speed, v[1] / l * speed]));
    let ends = tangents.map(unit);
    let mut m = vec![[0.0; 2]; n];
    for c in 0..2 {
        // Üç köşegenli sistem (Thomas): bilinmeyenler nokta türevleri.
        let slope = |i: usize| (p[i + 1][c] - p[i][c]) / h[i];
        let (mut up, mut rhs) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let (lo, di, hi, r) = match (i, ends) {
                (0, [Some(t), _]) => (0.0, 1.0, 0.0, t[c]),
                (0, _) => (0.0, 2.0, 1.0, 3.0 * slope(0)),
                (i, [_, Some(t)]) if i == n - 1 => (0.0, 1.0, 0.0, t[c]),
                (i, _) if i == n - 1 => (1.0, 2.0, 0.0, 3.0 * slope(i - 1)),
                _ => (h[i], 2.0 * (h[i] + h[i - 1]), h[i - 1], 3.0 * (h[i] * slope(i - 1) + h[i - 1] * slope(i))),
            };
            let (pu, pr) = if i > 0 { (up[i - 1], rhs[i - 1]) } else { (0.0, 0.0) };
            let d = di - lo * pu;
            up[i] = hi / d;
            rhs[i] = (r - lo * pr) / d;
        }
        for i in (0..n).rev() {
            m[i][c] = rhs[i] - if i + 1 < n { up[i] * m[i + 1][c] } else { 0.0 };
        }
    }
    let segments = (0..n - 1)
        .map(|i| {
            let k = h[i] / 3.0;
            Segment::Cubic {
                controls: [[p[i][0] + m[i][0] * k, p[i][1] + m[i][1] * k], [p[i + 1][0] - m[i + 1][0] * k, p[i + 1][1] - m[i + 1][1] * k]],
                to: p[i + 1],
            }
        })
        .collect();
    Some(Contour { start: p[0], segments })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Path;

    #[test]
    fn rasyonel_ceyrek_cember_yarim_mikron_icinde() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let n = Nurbs { degree: 2, knots: vec![0., 0., 0., 1., 1., 1.], points: vec![[100., 0.], [100., 100.], [0., 100.]], weights: vec![1., s, 1.] };
        let p = Path::new(0, n.to_contour().unwrap(), false);
        assert!(p.flatten(1e-5).iter().all(|q| (q[0].hypot(q[1]) - 100.0).abs() < 0.0006));
        assert!((p.length() - 50.0 * std::f64::consts::PI).abs() < 1e-3);
    }

    #[test]
    fn kubik_bspline_ortak_dugumde_surekli_ve_uclardan_gecer() {
        let n = Nurbs {
            degree: 3,
            knots: vec![0., 0., 0., 0., 1., 2., 2., 2., 2.],
            points: vec![[0., 0.], [1., 3.], [4., 3.], [6., 0.], [9., 1.]],
            weights: vec![],
        };
        let c = n.to_contour().unwrap();
        assert_eq!(c.segments.len(), 2);
        assert_eq!((c.start, c.segments[1].end()), ([0., 0.], [9., 1.]));
        assert!((Path::new(0, c.clone(), false).length() - c.length()).abs() < 1e-6);
    }

    #[test]
    fn gecis_noktalari_cembere_yakin() {
        let p: Vec<Point> = (0..=16)
            .map(|i| {
                let a = i as f64 * std::f64::consts::PI / 16.0;
                [50.0 * a.cos(), 50.0 * a.sin()]
            })
            .collect();
        let c = through_points(&p, [Some([0., 1.]), Some([0., -1.])], 1.0, false).unwrap();
        let worst = Path::new(0, c, false).flatten(1e-4).iter().map(|q| (q[0].hypot(q[1]) - 50.0).abs()).fold(0.0, f64::max);
        assert!(worst < 0.01, "{worst}");
    }

    #[test]
    fn kapali_gecis_egrisi_ek_yerinde_de_yumusak() {
        let p: Vec<Point> = (0..12).map(|i| f64::from(i) * std::f64::consts::TAU / 12.0).map(|a| [50.0 * a.cos(), 50.0 * a.sin()]).collect();
        for power in [1.0, 0.5, 0.0] {
            let c = through_points(&p, [None, None], power, true).unwrap();
            assert_eq!((c.segments.len(), c.segments[11].end()), (12, p[0]));
            let worst = Path::new(0, c, true).flatten(1e-4).iter().map(|q| (q[0].hypot(q[1]) - 50.0).abs()).fold(0.0, f64::max);
            assert!(worst < 0.02, "{worst}");
        }
    }

    /// AutoCAD'in iki dosyada kendi yazdığı denetim noktalarıyla karşılaştırma: uç teğeti olan
    /// ve olmayan eğri. Sayılar LibreDWG sınama dosyalarındaki (GPL-3.0) çizimlerden.
    #[test]
    fn autocad_egrisiyle_ayni() {
        type Case = (&'static [Point], &'static [Point], [Option<Point>; 2]);
        let cases: [Case; 2] = [
            (
                &[
                    [-1160.708289495, 1466.299598018],
                    [-803.258420639, 1216.773557431],
                    [-1263.536333621, 1021.06685962],
                    [-1297.81234833, 1896.85433364],
                    [-1493.675290113, 1867.498328089],
                    [-1449.606128933, 1436.943592467],
                ],
                &[
                    [-1160.708289495, 1466.299598018],
                    [-1278.733898858, 1381.5363634],
                    [-393.954445925, 1231.131526495],
                    [-1793.156271928, 719.569222829],
                    [-936.550514371, 1967.430418369],
                    [-1656.36324485, 1879.620298504],
                    [-1444.406509912, 1581.117926364],
                    [-1449.606128933, 1436.943592467],
                ],
                [Some([-0.8122360233169471, -0.5833289315868635]), Some([-0.0360413721468526, -0.9993502986909906])],
            ),
            (
                &[
                    [25.626210497, 12.371899998],
                    [25.626210497, 15.767025563],
                    [28.758083095, 13.344462018],
                    [29.625098584, 16.527392278],
                    [31.65932346, 14.493167402],
                ],
                &[
                    [25.626210497, 12.371899998],
                    [25.348850402, 14.126827166],
                    [24.748026486, 17.928391383],
                    [29.533646832, 10.726433924],
                    [29.054776966, 18.255184761],
                    [30.831620191, 15.688705311],
                    [31.65932346, 14.493167402],
                ],
                [None, None],
            ),
        ];
        for (fit, control, tangents) in cases {
            let mut u = vec![0.0; 4];
            for w in fit.windows(2) {
                u.push(u[u.len() - 1] + dist(w[0], w[1]));
            }
            u.extend([u[u.len() - 1]; 3]);
            let theirs = Nurbs { degree: 3, knots: u, points: control.to_vec(), weights: vec![] }.to_contour().unwrap();
            let ours = through_points(fit, tangents, 1.0, false).unwrap();
            assert_eq!(theirs.segments.len(), ours.segments.len());
            for (a, b) in theirs.segments.iter().zip(&ours.segments) {
                let (Segment::Cubic { controls: [a, b], to: c }, Segment::Cubic { controls: [d, e], to: f }) = (a, b) else { panic!() };
                assert!(dist(*a, *d).max(dist(*b, *e)).max(dist(*c, *f)) < 1e-3, "{a:?} {d:?} {b:?} {e:?}");
            }
        }
    }
}
