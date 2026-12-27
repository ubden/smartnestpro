//! Hazır şekiller: ölçüleriyle anlatılan parça. Projeye `.sekil` uzantılı JSON olarak girer
//! (`{"kind":"flange","outer":200,…}`), sonradan ölçüsü değiştirilebilir. Bütün ölçüler mm.
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use snp_geom::{Contour, Path, Point, Segment, dist, nurbs::through_points};

use crate::{Op, Raw, Style, Unit, UnitSource};

/// En büyük ölçü (mm).
const MOST: f64 = 100_000.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Recipe {
    /// Köşeleri isteğe bağlı yuvarlak, dört köşesi isteğe bağlı delikli dikdörtgen.
    Rect {
        width: f64,
        height: f64,
        #[serde(default)]
        radius: f64,
        /// Köşe deliğinin çapı; 0 deliksiz.
        #[serde(default)]
        hole: f64,
        /// Delik merkezinin iki kenara uzaklığı.
        #[serde(default)]
        inset: f64,
    },
    Disc {
        outer: f64,
        #[serde(default)]
        inner: f64,
    },
    Flange {
        outer: f64,
        #[serde(default)]
        inner: f64,
        count: u32,
        hole: f64,
        /// Delik merkezlerinin çember çapı.
        circle: f64,
    },
    /// `web` dik kolun, `flange` yatay kolun kalınlığı.
    L { width: f64, height: f64, web: f64, flange: f64 },
    /// `web` iki dik kolun, `flange` tabanın kalınlığı.
    U { width: f64, height: f64, web: f64, flange: f64 },
    /// `web` gövdenin, `flange` başlığın kalınlığı.
    T { width: f64, height: f64, web: f64, flange: f64 },
    /// Dik üçgen.
    Triangle { width: f64, height: f64 },
    /// İki ucu yarım daire; `width` toplam boy.
    Slot { width: f64, height: f64 },
    /// Dikdörtgen kanalın açınımı: dört yüz, büküm çizgileri, isteğe bağlı dikiş payı.
    Duct {
        width: f64,
        height: f64,
        length: f64,
        #[serde(default)]
        seam: f64,
    },
    /// Dikdörtgenden daireye geçiş parçasının açınımı; dikiş `width` kenarının ortasında.
    Transition { width: f64, height: f64, diameter: f64, length: f64 },
}

/// Geçersiz bir ölçü: `low` en az, `high` en çok bu olmalı.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub field: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub high: Option<f64>,
}

impl Recipe {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(bytes).context("şekil tarifi okunamadı")
    }

    /// Alan alan hatalar; boşsa çizilebilir.
    pub fn problems(&self) -> Vec<Problem> {
        let mut out: Vec<Problem> = Vec::new();
        // Bir alanın yalnız ilk hatası söylenir.
        let mut check = |field: &str, v: f64, low: f64, high: f64| {
            let bad = !v.is_finite() || v < low - 1e-9 || v > high + 1e-9;
            if bad && out.iter().all(|p| p.field != field) {
                let too_low = !v.is_finite() || v < low;
                out.push(Problem { field: field.into(), low: too_low.then_some(low), high: (!too_low).then_some(high.max(0.0)) });
            }
        };
        const LEAST: f64 = 0.1;
        match *self {
            Self::Rect { width, height, radius, hole, inset } => {
                let small = width.min(height);
                check("width", width, LEAST, MOST);
                check("height", height, LEAST, MOST);
                check("radius", radius, 0.0, small / 2.0);
                check("hole", hole, 0.0, small / 2.0 - LEAST);
                if hole > 0.0 {
                    // Delik kenardan ve yuvarlak köşeden içeride, komşusundan ayrı kalır.
                    let corner = if radius > hole / 2.0 { radius - (radius - hole / 2.0) / std::f64::consts::SQRT_2 } else { 0.0 };
                    check("inset", inset, corner.max(hole / 2.0) + LEAST / 2.0, (small - hole - LEAST) / 2.0);
                }
            }
            Self::Disc { outer, inner } => {
                check("outer", outer, LEAST, MOST);
                check("inner", inner, 0.0, outer - LEAST);
            }
            Self::Flange { outer, inner, count, hole, circle } => {
                check("outer", outer, LEAST, MOST);
                check("inner", inner, 0.0, outer - LEAST);
                check("count", f64::from(count), 1.0, 360.0);
                check("hole", hole, LEAST, (outer - inner) / 2.0 - LEAST);
                check("circle", circle, inner + hole + LEAST, outer - hole - LEAST);
                if count > 1 {
                    check("hole", hole, LEAST, circle * (PI / f64::from(count)).sin() - LEAST);
                }
            }
            Self::L { width, height, web, flange } | Self::T { width, height, web, flange } => {
                check("width", width, LEAST, MOST);
                check("height", height, LEAST, MOST);
                check("web", web, LEAST, width - LEAST);
                check("flange", flange, LEAST, height - LEAST);
            }
            Self::U { width, height, web, flange } => {
                check("width", width, LEAST, MOST);
                check("height", height, LEAST, MOST);
                check("web", web, LEAST, (width - LEAST) / 2.0);
                check("flange", flange, LEAST, height - LEAST);
            }
            Self::Triangle { width, height } => {
                check("width", width, LEAST, MOST);
                check("height", height, LEAST, MOST);
            }
            Self::Slot { width, height } => {
                check("width", width, LEAST, MOST);
                check("height", height, LEAST, width - LEAST / 10.0);
            }
            Self::Duct { width, height, length, seam } => {
                check("width", width, 1.0, MOST / 4.0);
                check("height", height, 1.0, MOST / 4.0);
                check("length", length, 1.0, MOST);
                check("seam", seam, 0.0, width.min(height));
            }
            Self::Transition { width, height, diameter, length } => {
                check("width", width, 1.0, MOST / 10.0);
                check("height", height, 1.0, MOST / 10.0);
                check("diameter", diameter, 1.0, MOST / 10.0);
                check("length", length, 1.0, MOST / 10.0);
            }
        }
        out
    }

    /// (kesim çizgileri, büküm çizgileri)
    pub fn draw(&self) -> Result<(Vec<Contour>, Vec<Contour>)> {
        if let Some(p) = self.problems().first() {
            bail!("geçersiz ölçü: {}", p.field);
        }
        let none = Vec::new;
        Ok(match *self {
            Self::Rect { width: w, height: h, radius, hole, inset: i } => {
                let mut out = vec![rounded(w, h, radius)];
                if hole > 0.0 {
                    out.extend([[i, i], [w - i, i], [w - i, h - i], [i, h - i]].map(|c| circle(c, hole)));
                }
                (out, none())
            }
            Self::Disc { outer, inner } => (ring(outer, inner), none()),
            Self::Flange { outer, inner, count, hole, circle: c } => {
                let mut out = ring(outer, inner);
                let r = outer / 2.0;
                // Delikler eksenlerin iki yanındadır (flanşlarda alışılmış düzen).
                out.extend(
                    (0..count)
                        .map(|i| (TAU * (f64::from(i) + 0.5) / f64::from(count)).sin_cos())
                        .map(|(s, k)| circle([r + c / 2.0 * k, r + c / 2.0 * s], hole)),
                );
                (out, none())
            }
            Self::L { width: w, height: h, web, flange: f } => (vec![polygon(&[[0., 0.], [w, 0.], [w, f], [web, f], [web, h], [0., h]])], none()),
            Self::U { width: w, height: h, web, flange: f } => {
                (vec![polygon(&[[0., 0.], [w, 0.], [w, h], [w - web, h], [w - web, f], [web, f], [web, h], [0., h]])], none())
            }
            Self::T { width: w, height: h, web, flange: f } => {
                let (a, b) = ((w - web) / 2.0, (w + web) / 2.0);
                (vec![polygon(&[[a, 0.], [b, 0.], [b, h - f], [w, h - f], [w, h], [0., h], [0., h - f], [a, h - f]])], none())
            }
            Self::Triangle { width: w, height: h } => (vec![polygon(&[[0., 0.], [w, 0.], [0., h]])], none()),
            Self::Slot { width: w, height: h } => (vec![rounded(w, h, h / 2.0)], none()),
            Self::Duct { width: a, height: b, length, seam } => {
                let total = 2.0 * (a + b) + seam;
                let folds = [a, a + b, 2.0 * a + b, 2.0 * (a + b)];
                let n = if seam > 0.0 { 4 } else { 3 };
                (vec![rounded(total, length, 0.0)], folds[..n].iter().map(|&x| line([x, 0.0], [x, length])).collect())
            }
            Self::Transition { width, height, diameter, length } => transition(width, height, diameter, length)?,
        })
    }
}

fn line(a: Point, b: Point) -> Contour {
    Contour { start: a, segments: vec![Segment::Line { to: b }] }
}

fn polygon(p: &[Point]) -> Contour {
    Contour { start: p[0], segments: p[1..].iter().chain(&p[..1]).map(|&to| Segment::Line { to }).collect() }
}

fn arc(center: Point, r: f64, start: f64, sweep: f64) -> Segment {
    Segment::Arc { center, radii: [r, r], rotation: 0.0, start, sweep }
}

fn circle(center: Point, diameter: f64) -> Contour {
    let r = diameter / 2.0;
    Contour { start: [center[0] + r, center[1]], segments: vec![arc(center, r, 0.0, TAU)] }
}

fn ring(outer: f64, inner: f64) -> Vec<Contour> {
    let c = [outer / 2.0, outer / 2.0];
    std::iter::once(circle(c, outer)).chain((inner > 0.0).then(|| circle(c, inner))).collect()
}

fn rounded(w: f64, h: f64, r: f64) -> Contour {
    if r <= 0.0 {
        return polygon(&[[0., 0.], [w, 0.], [w, h], [0., h]]);
    }
    let mut segments = Vec::new();
    let mut from = [r, 0.0];
    let corners =
        [([w - r, r], [w - r, 0.0], [w, r]), ([w - r, h - r], [w, h - r], [w - r, h]), ([r, h - r], [r, h], [0.0, h - r]), ([r, r], [0.0, r], [r, 0.0])];
    for (i, (center, a, b)) in corners.into_iter().enumerate() {
        if dist(from, a) > 1e-9 {
            segments.push(Segment::Line { to: a });
        }
        segments.push(arc(center, r, (i as f64 - 1.0) * FRAC_PI_2, FRAC_PI_2));
        from = b;
    }
    Contour { start: [r, 0.0], segments }
}

type P3 = [f64; 3];

/// Üçgenleme açınımı: tabanda `a × b` dikdörtgen, `h` yukarıda eş merkezli `d` çaplı daire.
/// Yüzey köşelerde koni parçası, aralarda düz üçgendir; komşu üçgenler gerçek uzunluklarıyla
/// düzleme serilir.
fn transition(a: f64, b: f64, d: f64, h: f64) -> Result<(Vec<Contour>, Vec<Contour>)> {
    /// Çeyrek dairedeki bölme; dört büküm çizgisinden biri çizilir.
    const N: usize = 32;
    let far = |p: P3, q: P3| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
    // Dikişten başlayarak: dairedeki noktalar −90°'den bir tur, köşeler sırayla.
    let top = |i: usize| -> P3 {
        let t = TAU * i as f64 / (4 * N) as f64 - FRAC_PI_2;
        [d / 2.0 * t.cos(), d / 2.0 * t.sin(), h]
    };
    let corner = [[a / 2., -b / 2., 0.], [a / 2., b / 2., 0.], [-a / 2., b / 2., 0.], [-a / 2., -b / 2., 0.]];
    let middle: P3 = [0.0, -b / 2.0, 0.0];
    // p ve q yerleşmişken üçüncü köşe: p→q doğrusunun sağında.
    let place = |(p3, p): (P3, Point), (q3, q): (P3, Point), r3: P3| -> Point {
        let (l, m, n) = (far(p3, q3), far(p3, r3), far(q3, r3));
        let x = (l * l + m * m - n * n) / (2.0 * l);
        let y = (m * m - x * x).max(0.0).sqrt();
        let u = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
        [p[0] + u[0] * x + u[1] * y, p[1] + u[1] * x - u[0] * y]
    };
    let start = [0.0, 0.0];
    let mut upper = vec![[0.0, far(middle, top(0))]];
    let mut lower = vec![start];
    let mut folds = Vec::new();
    // `m`: alttaki son nokta, `t`: üstteki son nokta.
    let mut m = (middle, start);
    let mut t = (top(0), upper[0]);
    for (k, &c) in corner.iter().enumerate() {
        m = (c, place(m, t, c));
        lower.push(m.1);
        for i in k * N..(k + 1) * N {
            if i % (N / 4) == 0 {
                folds.push(line(m.1, t.1));
            }
            t = (top(i + 1), place(m, t, top(i + 1)));
            upper.push(t.1);
        }
        folds.push(line(m.1, t.1));
    }
    lower.push(place(m, t, middle));
    let curve = through_points(&upper, [None, None], 1.0, false).context("açınım kurulamadı")?;
    let mut outline = Contour { start: lower[0], segments: lower[1..].iter().map(|&to| Segment::Line { to }).collect() };
    outline.segments.push(Segment::Line { to: upper[upper.len() - 1] });
    outline.segments.extend(snp_geom::reversed(&curve).segments);
    outline.segments.push(Segment::Line { to: lower[0] });
    Ok((vec![outline], folds))
}

pub fn read(bytes: &[u8]) -> Result<Raw> {
    let (cuts, folds) = Recipe::parse(bytes)?.draw()?;
    let style = |layer: &str, color: &str, op, count| Style { layer: layer.into(), color: color.into(), aci: None, hidden: false, count, op: Some(op) };
    let mut styles = vec![style("0", "#000000", Op::Cut, cuts.len())];
    if !folds.is_empty() {
        styles.push(style("bend", "#0000ff", Op::Bend, folds.len()));
    }
    let paths = cuts.into_iter().map(|c| Path::new(0, c, true)).chain(folds.into_iter().map(|c| Path::new(1, c, false))).collect();
    Ok(Raw { paths, styles, unit: Unit { mm: 1.0, source: UnitSource::File }, texts: vec![], skipped: Default::default(), warnings: vec![] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Settings, build, guess};

    /// (parça sayısı, ölçü, dış alan, delik sayısı, büküm sayısı)
    fn made(json: &str) -> (usize, [f64; 2], f64, usize, usize) {
        let raw = crate::read("a.sekil", json.as_bytes()).unwrap();
        let ops = guess(&raw, 1.0);
        let b = build(&raw, &Settings { scale: 1.0, ops, chain: Default::default() });
        assert!(b.fixes.is_empty() && b.warnings.is_empty(), "{json}: {:?} {:?}", b.fixes, b.warnings);
        let s = &b.parts[0].shape;
        (b.parts.len(), s.size, snp_geom::area(&s.outer.flatten(1e-4)).abs(), s.holes.len(), s.lines.iter().map(|l| l.curve.segments.len()).sum())
    }

    #[test]
    fn olculer_ve_alanlar() {
        let near = |json: &str, size: [f64; 2], area: f64, holes: usize, lines: usize| {
            let (n, s, a, h, l) = made(json);
            assert_eq!((n, h, l), (1, holes, lines), "{json}");
            assert!((s[0] - size[0]).abs() < 1e-6 && (s[1] - size[1]).abs() < 1e-6, "{json}: {s:?}");
            assert!((a - area).abs() < 1e-3 * area.sqrt(), "{json}: {a} ≠ {area}");
        };
        near(r#"{"kind":"rect","width":200,"height":100}"#, [200., 100.], 20_000., 0, 0);
        near(r#"{"kind":"rect","width":200,"height":100,"radius":10,"hole":8,"inset":15}"#, [200., 100.], 20_000. - (4. - PI) * 100., 4, 0);
        near(r#"{"kind":"disc","outer":80,"inner":30}"#, [80., 80.], PI * 1600., 1, 0);
        near(r#"{"kind":"flange","outer":200,"inner":90,"count":8,"hole":18,"circle":160}"#, [200., 200.], PI * 10_000., 9, 0);
        near(r#"{"kind":"l","width":100,"height":150,"web":20,"flange":30}"#, [100., 150.], 100. * 30. + 20. * 120., 0, 0);
        near(r#"{"kind":"u","width":100,"height":80,"web":15,"flange":10}"#, [100., 80.], 100. * 10. + 2. * 15. * 70., 0, 0);
        near(r#"{"kind":"t","width":120,"height":90,"web":20,"flange":10}"#, [120., 90.], 1200. + 20. * 80., 0, 0);
        near(r#"{"kind":"triangle","width":60,"height":40}"#, [60., 40.], 1200., 0, 0);
        near(r#"{"kind":"slot","width":60,"height":20}"#, [60., 20.], 40. * 20. + PI * 100., 0, 0);
        near(r#"{"kind":"duct","width":300,"height":200,"length":500,"seam":25}"#, [1025., 500.], 1025. * 500., 0, 4);
        near(r#"{"kind":"duct","width":300,"height":200,"length":500}"#, [1000., 500.], 500_000., 0, 3);
    }

    #[test]
    fn gecis_parcasi_gercek_uzunluklarla_serilir() {
        for (a, b, d, h) in [(300., 200., 180., 250.), (100., 100., 160., 80.), (400., 150., 150., 60.)] {
            let (cuts, folds) = Recipe::Transition { width: a, height: b, diameter: d, length: h }.draw().unwrap();
            let c = &cuts[0].segments;
            let from = |i: usize| if i == 0 { cuts[0].start } else { c[i - 1].end() };
            let line = |i: usize| dist(from(i), c[i].end());
            // Alt kenar: dikişten başlayan dikdörtgen çevresi; iki dikiş kenarı eşit.
            for (i, want) in [a / 2., b, a, b, a / 2.].into_iter().enumerate() {
                assert!((line(i) - want).abs() < 1e-9);
            }
            assert!((line(5) - line(c.len() - 1)).abs() < 1e-9);
            let top: f64 = (6..c.len() - 1).map(|i| snp_geom::length(&c[i], from(i))).sum();
            assert!((top - PI * d).abs() < 2e-3 * d, "{top} ≠ {}", PI * d);
            // Açınımın alanı yüzey alanına eşittir: dört düz üçgen + dört koni parçası.
            let path = Path::new(0, cuts[0].clone(), true);
            let flat = snp_geom::area(&path.flatten(1e-3)).abs();
            let n = 20_000;
            let on = |i: usize| (TAU * i as f64 / n as f64).sin_cos();
            let tri = |p: P3, q: P3, r: P3| {
                let (u, v) = ([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [r[0] - p[0], r[1] - p[1], r[2] - p[2]]);
                let x = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt() / 2.0
            };
            let (hx, hy) =
                (tri([a / 2., -b / 2., 0.], [a / 2., b / 2., 0.], [d / 2., 0., h]), tri([-a / 2., b / 2., 0.], [a / 2., b / 2., 0.], [0., d / 2., h]));
            let cone: f64 = (0..n)
                .map(|i| {
                    let ((s0, c0), (s1, c1)) = (on(i), on(i + 1));
                    let corner = [a / 2. * (c0 + c1).signum(), b / 2. * (s0 + s1).signum(), 0.];
                    tri(corner, [d / 2. * c0, d / 2. * s0, h], [d / 2. * c1, d / 2. * s1, h])
                })
                .sum();
            let want = 2.0 * (hx + hy) + cone;
            assert!((flat - want).abs() < 1e-3 * want, "{flat} ≠ {want}");
            // Aynı köşeden çıkan çizgiler zincirlenir; sayılan düz parçalardır.
            assert_eq!(folds.len(), 20);
            let json = serde_json::to_string(&Recipe::Transition { width: a, height: b, diameter: d, length: h }).unwrap();
            assert_eq!(made(&json).4, 20);
        }
    }

    #[test]
    fn gecersiz_olcu_alan_alan_soylenir() {
        let p = |json: &str| Recipe::parse(json.as_bytes()).unwrap().problems().into_iter().map(|p| (p.field, p.low, p.high)).collect::<Vec<_>>();
        assert_eq!(p(r#"{"kind":"rect","width":0,"height":50,"radius":0}"#)[0], ("width".into(), Some(0.1), None));
        assert_eq!(p(r#"{"kind":"rect","width":100,"height":50,"radius":30}"#), [("radius".into(), None, Some(25.0))]);
        assert_eq!(p(r#"{"kind":"disc","outer":50,"inner":60}"#)[0].0, "inner");
        // Birbirine değen flanş delikleri.
        assert_eq!(p(r#"{"kind":"flange","outer":200,"inner":90,"count":40,"hole":18,"circle":160}"#)[0].0, "hole");
        assert_eq!(p(r#"{"kind":"rect","width":100,"height":50,"radius":20,"hole":8,"inset":5}"#)[0].0, "inset");
        assert!(crate::read("a.sekil", br#"{"kind":"slot","width":10,"height":20}"#).is_err());
        assert!(crate::read("a.sekil", b"{}").is_err());
    }
}
