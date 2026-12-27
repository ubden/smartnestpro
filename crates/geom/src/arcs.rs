//! Yay geri kazanma: kısa düz parçalara bölünmüş çemberi ve yayı yeniden tek yay yapar.
//!
//! Yayın iki ucu her zaman özgün köşelerdedir, aradaki köşeler en çok [`FIT`] sapar. Bütün çizgi
//! (kirişlerin ortası dahil) [`FIT`] içinde kalıyorsa yay sorulmadan kurulur; daha kaba
//! bölünmüş yay yalnız önerilir ([`Options::accept`]). Altıgen gibi gerçek çokgenler [`STEP`]
//! sınırına takılır. Sık bölünmüş serbest eğri de kısa kısa çembere benzer; onu [`sharp`] ayırır:
//! gerçek yayın iki ucunda parça boyu veya dönüş birden değişir.
use std::f64::consts::TAU;

use crate::{
    Contour, Path, Point, Segment,
    chain::{Fix, FixKind, Options, SAME, listed},
    dist,
};

/// Sorulmadan yapılan çevirmede izin verilen en büyük sapma (mm).
pub const FIT: f64 = 0.01;
/// Önerilen yayda kiriş ortasının yaya en büyük uzaklığı (mm).
const COARSE: f64 = 0.1;
/// Bir yayın en az parça sayısı ve bir parçanın görebileceği en büyük açı (20,5°).
const PIECES: usize = 5;
const STEP: f64 = 0.358;
/// Yayın yüksekliği köşe sapmasının en az bu kadar katıdır.
const CLEAR: f64 = 100.0;

#[derive(Clone, Copy)]
struct Round {
    center: Point,
    r: f64,
    /// Bütün çizginin (köşeler ve kiriş ortaları) çembere en büyük uzaklığı.
    whole: f64,
    start: f64,
    sweep: f64,
}

impl Round {
    fn segment(&self) -> Segment {
        Segment::Arc { center: self.center, radii: [self.r, self.r], rotation: 0.0, start: self.start, sweep: self.sweep }
    }

    fn on(&self, angle: f64) -> Point {
        [self.center[0] + self.r * angle.cos(), self.center[1] + self.r * angle.sin()]
    }

    /// Onarımın kimliği: çizginin yönünden ve başlangıcından bağımsız, köşeye denk gelmeyen nokta.
    fn mark(&self, ring: bool) -> Point {
        self.on(if ring { 1.0 } else { self.start.min(self.start + self.sweep) + 0.382 * self.sweep.abs() })
    }
}

/// Ardışık köşelere uyan çember. `ring`: son köşe ilkine bağlanır.
fn round(p: &[Point], ring: bool, tolerance: f64) -> Option<Round> {
    let n = p.len();
    let edges = if ring { n } else { n - 1 };
    if edges < PIECES {
        return None;
    }
    let edge = |i: usize| [p[(i + 1) % n][0] - p[i][0], p[(i + 1) % n][1] - p[i][1]];
    // Eşit adımlar ve hep aynı yana dönüş; yalnız uçtaki parçalar kısa olabilir.
    let inner = if ring { 0..edges } else { 1..edges - 1 };
    let mean = inner.clone().map(|i| edge(i)[0].hypot(edge(i)[1])).sum::<f64>() / inner.len() as f64;
    let mut turn = 0.0;
    for i in 0..edges {
        let e = edge(i);
        let l = e[0].hypot(e[1]);
        if l > 1.5 * mean || l < 1e-9 || inner.contains(&i) && l < 0.5 * mean {
            return None;
        }
        if ring || i + 1 < edges {
            let f = edge((i + 1) % n);
            let cross = e[0] * f[1] - e[1] * f[0];
            if cross == 0.0 || cross * turn < 0.0 || e[0] * f[0] + e[1] * f[1] <= 0.0 {
                return None;
            }
            turn = cross;
        }
    }
    // En küçük kareler (Kåsa); sayılar ortalamaya göre alınır.
    let m = [0, 1].map(|k| p.iter().map(|q| q[k]).sum::<f64>() / n as f64);
    let (mut uu, mut vv, mut uv, mut a, mut b, mut w) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for q in p {
        let (u, v) = (q[0] - m[0], q[1] - m[1]);
        let z = u * u + v * v;
        (uu, vv, uv, a, b, w) = (uu + u * u, vv + v * v, uv + u * v, a + u * z, b + v * z, w + z);
    }
    let det = uu * vv - uv * uv;
    if det <= 1e-12 * w * w {
        return None;
    }
    let mut center = [m[0] + (a * vv - b * uv) / (2.0 * det), m[1] + (b * uu - a * uv) / (2.0 * det)];
    let mut r = p.iter().map(|q| dist(*q, center)).sum::<f64>() / n as f64;
    if !ring {
        // Yay iki uçtan tam geçer: merkez, uçların orta dikmesine çekilir.
        let (s, e) = (p[0], p[n - 1]);
        let d = [e[0] - s[0], e[1] - s[1]];
        let l = d[0] * d[0] + d[1] * d[1];
        let k = ((center[0] - (s[0] + e[0]) / 2.0) * d[0] + (center[1] - (s[1] + e[1]) / 2.0) * d[1]) / l;
        center = [center[0] - k * d[0], center[1] - k * d[1]];
        r = dist(center, s);
    }
    let off = |q: Point| (dist(q, center) - r).abs();
    let vertex = p.iter().map(|q| off(*q)).fold(0.0, f64::max);
    if vertex > tolerance {
        return None;
    }
    let (mut longest, mut whole) = (0.0_f64, vertex);
    for (i, q) in p.iter().enumerate().take(edges) {
        let e = edge(i);
        longest = longest.max(e[0].hypot(e[1]));
        whole = whole.max(off([q[0] + e[0] / 2.0, q[1] + e[1] / 2.0]));
    }
    let step = 2.0 * (longest / (2.0 * r)).min(1.0).asin();
    if step > STEP || whole > COARSE {
        return None;
    }
    let angle = |q: Point| (q[1] - center[1]).atan2(q[0] - center[0]);
    let start = angle(p[0]);
    let sweep = if ring { TAU } else { (turn.signum() * (angle(p[n - 1]) - start)).rem_euclid(TAU) };
    let height = if ring { 2.0 * r } else { r * (1.0 - (sweep / 2.0).cos()) };
    (height >= CLEAR * vertex && height >= 5.0 * FIT).then_some(Round { center, r, whole, start, sweep: sweep.copysign(turn) })
}

/// Yay `next` noktalarının başladığı uçta gerçekten bitiyor mu? `last` yayın son parçası
/// (`next[0]` son köşe), `step` yayın ortalama parça boyu, `turn` ortalama dönüşü.
fn sharp(last: Point, next: &[Point], step: f64, turn: f64) -> bool {
    let Some(second) = next.get(1) else { return true };
    let l = dist(next[0], *second);
    if !(0.5 * step..=1.5 * step).contains(&l) {
        return true;
    }
    let (mut from, mut sum) = (last, 0.0);
    for w in next.windows(2) {
        let e = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        sum += (from[0] * e[1] - from[1] * e[0]).atan2(from[0] * e[0] + from[1] * e[1]);
        from = e;
    }
    (sum / (turn * (next.len() - 1) as f64) - 1.0).abs() > 0.4
}

/// `fits` doğru kaldıkça büyüyen en büyük sayı (`first`ten başlayarak, en çok `most`).
fn grow(first: usize, most: usize, give_up: usize, fits: impl Fn(usize) -> Option<Round>) -> Option<(usize, Round)> {
    let (mut size, mut good) = (first, None);
    while size <= most {
        match fits(size) {
            Some(r) => good = Some((size, r)),
            // Kısa pencere yüksekliği yüzünden elenebilir; biraz daha büyüğüne de bakılır.
            None if good.is_some() || size >= give_up => break,
            None => {}
        }
        size += (size / 2).max(1);
    }
    let (mut low, mut found) = good?;
    let mut high = size.min(most + 1);
    while high - low > 1 {
        let m = (low + high) / 2;
        match fits(m) {
            Some(r) => (low, found) = (m, r),
            None => high = m,
        }
    }
    Some((low, found))
}

/// Düz parçalardan oluşan dizideki yaylar: (ilk köşe, son köşe, çember). `ring`: dizi kapalı
/// bir çizginin tamamıdır, son nokta ilkidir.
fn scan(p: &[Point], ring: bool, from: usize, out: &mut Vec<(usize, usize, Round)>) {
    let n = p.len();
    let edges = n - 1;
    let ends = |i: usize, j: usize, r: &Round| {
        // Uçtan ötedeki üç parça; kapalı çizgide başa dolanır.
        let beyond = |start: usize, back: bool| -> Vec<Point> {
            let room = if back { start } else { edges - start };
            (0..=if ring { 3 } else { room.min(3) }).map(|k| if back { p[(start + edges - k) % edges] } else { p[(start + k) % edges] }).collect()
        };
        let count = (j - i) as f64;
        let turn = r.sweep / count;
        let step = r.r * turn.abs();
        let edge = |a: usize, b: usize| [p[b][0] - p[a][0], p[b][1] - p[a][1]];
        let (mut after, mut before) = (beyond(j % if ring { edges } else { n }, false), beyond(i, true));
        if !ring {
            (after[0], before[0]) = (p[j], p[i]);
        }
        sharp(edge(j - 1, j), &after, step, turn) && sharp(edge(i + 1, i), &before, step, -turn)
    };
    let (mut i, mut floor) = (0, 0);
    while i + PIECES < n {
        let mut reach = 0;
        // Önce dar sınır: yaya teğet komşu çizginin köşeleri yaya karışmasın.
        let best = [FIT / 20.0, FIT / 5.0, FIT].iter().find_map(|&t| {
            let (size, r) = grow(PIECES, n - 1 - i, 8 * PIECES, |k| round(&p[i..=i + k], false, t))?;
            let j = i + size;
            let (back, r) = grow(1, i - floor, 1, |k| round(&p[i - k..=j], false, t)).unwrap_or((0, r));
            reach = reach.max(size);
            ends(i - back, j, &r).then_some((i - back, j, r))
        });
        match best {
            Some((a, b, r)) => {
                out.push((from + a, from + b, r));
                (i, floor) = (b, b);
            }
            // Serbest eğride adım adım değil yarı yarıya ilerlenir; atlanan başa geri uzanılır.
            None => i += (reach / 2).max(1),
        }
    }
}

/// `path` içindeki bölünmüş yayları tek yay yapar ve onarım listesine yazar.
pub fn recover(path: &mut Path, options: &Options, fixes: &mut Vec<Fix>) {
    let n = path.curve.segments.len();
    let style = path.style;
    // Listeye yazar; uygulanacaksa doğru döner.
    let mut decide = |r: &Round, ring: bool| {
        let at = r.mark(ring);
        let applied = if r.whole <= FIT { !listed(&options.undo, at) } else { listed(&options.accept, at) };
        fixes.push(Fix { kind: FixKind::Arc, at, size: r.r, style, undone: !applied });
        applied
    };
    let line = |i: usize| matches!(path.curve.segments[i], Segment::Line { .. }) && !path.bridges.contains(&i);
    let line: Vec<bool> = (0..n).map(line).collect();
    if line.iter().filter(|l| **l).count() < PIECES {
        return;
    }
    let mut at: Vec<Point> = std::iter::once(path.curve.start).chain(path.curve.segments.iter().map(Segment::end)).collect();
    if path.closed
        && line.iter().all(|l| *l)
        && dist(at[0], at[n]) <= SAME
        && let Some(r) = round(&at[..n], true, FIT)
    {
        if decide(&r, true) {
            path.curve = Contour { start: r.on(r.start), segments: vec![r.segment()] };
        }
        return;
    }
    let closed = path.closed && dist(at[0], at[n]) <= SAME;
    let find = |at: &[Point], line: &[bool]| {
        let (mut out, mut i) = (Vec::new(), 0);
        while i < n {
            let j = (i..n).find(|&j| !line[j]).unwrap_or(n);
            if j - i >= PIECES {
                scan(&at[i..=j], closed && j - i == n, i, &mut out);
            }
            i = j + 1;
        }
        out
    };
    let mut found = find(&at, &line);
    // Kapalı çizginin başlangıcı bir yayın ortasında olabilir: bir yay sınırından başlayıp bakılır.
    let turn =
        if closed && line[0] && line[n - 1] { line.iter().position(|l| !l).map(|k| k + 1).or(found.first().map(|f| f.1)).unwrap_or(n / 2) % n } else { 0 };
    if turn > 0 {
        let around: Vec<Point> = (0..=n).map(|i| at[(turn + i) % n]).collect();
        let kind: Vec<bool> = (0..n).map(|i| line[(turn + i) % n]).collect();
        let again = find(&around, &kind);
        // Özgün başlangıç yeni sırada `n - turn` köşesidir; yalnız bir yayın içindeyse dönülür.
        if again.iter().any(|(a, b, _)| *a < n - turn && n - turn < *b) {
            path.curve.segments[n - 1] = Segment::Line { to: at[0] };
            path.curve.segments.rotate_left(turn);
            path.curve.start = around[0];
            path.bridges.iter_mut().for_each(|b| *b = (*b + n - turn) % n);
            path.bridges.sort_unstable();
            (at, found) = (around, again);
        }
    }
    found.retain(|(_, _, r)| decide(r, false));
    if found.is_empty() {
        return;
    }
    let mut segments = Vec::with_capacity(n);
    let mut bridges = Vec::new();
    let mut arcs = found.into_iter().peekable();
    let mut i = 0;
    while i < n {
        if let Some((_, to, r)) = arcs.next_if(|a| a.0 == i) {
            segments.push(r.segment());
            i = to;
            continue;
        }
        if path.bridges.contains(&i) {
            bridges.push(segments.len());
        }
        segments.push(path.curve.segments[i].clone());
        i += 1;
    }
    path.curve = Contour { start: at[0], segments };
    path.bridges = bridges;
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    fn arc(c: Point, r: f64, a: f64, sweep: f64, n: usize) -> Vec<Point> {
        (0..=n).map(|i| a + sweep * i as f64 / n as f64).map(|t| [c[0] + r * t.cos(), c[1] + r * t.sin()]).collect()
    }

    fn poly(p: &[Point], closed: bool) -> Path {
        let rest = p[1..].iter().chain(closed.then_some(&p[0]));
        Path::new(0, Contour { start: p[0], segments: rest.map(|&to| Segment::Line { to }).collect() }, closed)
    }

    fn run(p: &Path, o: &Options) -> (Path, Vec<Fix>) {
        let (mut p, mut f) = (p.clone(), vec![]);
        recover(&mut p, o, &mut f);
        (p, f)
    }

    fn arcs(p: &Path) -> usize {
        p.curve.segments.iter().filter(|s| matches!(s, Segment::Arc { .. })).count()
    }

    fn rounded(p: Vec<Point>, k: f64) -> Vec<Point> {
        p.into_iter().map(|q| q.map(|v| (v * k).round() / k)).collect()
    }

    /// Her noktanın öbür çizgiye en büyük uzaklığı, iki yönde.
    fn gap(a: &Path, b: &Path) -> f64 {
        let (p, q) = (a.flatten(1e-4), b.flatten(1e-4));
        let one = |p: &[Point], q: &[Point], closed: bool| {
            let n = q.len() - usize::from(!closed);
            p.iter().map(|x| (0..n).map(|i| crate::segment_distance(*x, q[i], q[(i + 1) % q.len()])).fold(f64::MAX, f64::min)).fold(0.0, f64::max)
        };
        one(&p, &q, b.closed).max(one(&q, &p, a.closed))
    }

    /// Köşeleri R10, kenarları düz, her köşesi `n` parçaya bölünmüş 100 × 60 dikdörtgen.
    fn plate(n: usize) -> Vec<Point> {
        let mut p = Vec::new();
        for (i, c) in [[90., 10.], [90., 50.], [10., 50.], [10., 10.]].into_iter().enumerate() {
            p.extend(arc(c, 10.0, (i as f64 - 1.0) * PI / 2.0, PI / 2.0, n));
        }
        p
    }

    #[test]
    fn bolunmus_daire_tek_yay_olur_ve_geri_alinir() {
        let mut p = rounded(arc([120., -40.], 25.0, 0.3, TAU, 200), 1e4);
        p.pop();
        let src = poly(&p, true);
        let (out, f) = run(&src, &Options::default());
        assert_eq!((out.curve.segments.len(), arcs(&out), f.len(), f[0].kind, f[0].undone), (1, 1, 1, FixKind::Arc, false));
        assert!((f[0].size - 25.0).abs() < 1e-3 && gap(&src, &out) <= FIT);
        let (same, f) = run(&src, &Options { undo: vec![f[0].at], ..Default::default() });
        assert!(same == src && f[0].undone);
    }

    #[test]
    fn yuvarlak_koseler_yay_kenarlar_duz_kalir() {
        let src = poly(&rounded(plate(40), 1e3), true);
        let (out, f) = run(&src, &Options::default());
        assert_eq!((out.curve.segments.len(), arcs(&out), f.len()), (8, 4, 4));
        assert!(gap(&src, &out) <= FIT, "{}", gap(&src, &out));
        // Biri geri alınınca öbürleri durur.
        let (out, _) = run(&src, &Options { undo: vec![f[1].at], ..Default::default() });
        assert_eq!(arcs(&out), 3);
    }

    #[test]
    fn baslangici_yayin_ortasinda_olan_cizgi() {
        for shift in [1, 17, 20, 41, 60] {
            let mut p = plate(40);
            p.rotate_left(shift);
            for back in [false, true] {
                if back {
                    p.reverse();
                }
                let src = poly(&p, true);
                let (out, f) = run(&src, &Options::default());
                assert_eq!((arcs(&out), f.len()), (4, 4), "{shift}");
                assert!(gap(&src, &out) <= FIT && dist(out.curve.start, out.end()) < 1e-9);
            }
        }
    }

    #[test]
    fn kaba_bolunmus_yay_yalniz_onerilir() {
        // 64 parçalı R20 daire: kiriş ortası 0,024 mm içeride.
        let mut p = arc([0., 0.], 20.0, 0.0, TAU, 64);
        p.pop();
        let src = poly(&p, true);
        let (out, f) = run(&src, &Options::default());
        assert!(out == src && f.len() == 1 && f[0].undone);
        let (out, f) = run(&src, &Options { accept: vec![f[0].at], ..Default::default() });
        assert!(arcs(&out) == 1 && !f[0].undone);
    }

    #[test]
    fn cokgen_ve_serbest_egri_oldugu_gibi_kalir() {
        for n in [3, 4, 5, 6, 8, 12, 16] {
            let mut p = arc([5., 5.], 0.3 * n as f64, 0.1, TAU, n);
            p.pop();
            assert!(run(&poly(&p, true), &Options::default()).1.is_empty(), "{n}-gen");
        }
        // Sık bölünmüş elips ve sinüs.
        for (a, b, n) in [(50., 30., 720), (200., 90., 720), (12., 10., 360), (80., 20., 200), (500., 300., 3000)] {
            for shift in [0, n / 8, n / 4] {
                let p: Vec<Point> = (0..n).map(|i| TAU * (i + shift) as f64 / n as f64).map(|t| [a * t.cos(), b * t.sin()]).collect();
                let f = run(&poly(&p, true), &Options::default()).1;
                assert!(f.is_empty(), "elips {a} × {b}, {n}: {f:?}");
            }
        }
        let p: Vec<Point> = (0..400).map(|i| i as f64 * 0.25).map(|x| [x, 8.0 * (x / 9.0).sin()]).collect();
        assert!(run(&poly(&p, false), &Options::default()).1.is_empty());
        // Neredeyse düz, sık noktalı çizgi.
        let p: Vec<Point> = (0..50).map(|i| i as f64).map(|x| [x, 1e-5 * x * x]).collect();
        assert!(run(&poly(&p, false), &Options::default()).1.is_empty());
    }

    #[test]
    fn serbest_egriye_bitisik_ve_teget_yaylar() {
        // Sinüs → köşe → R15 yarım daire → teğet R4 → düz.
        let mut p: Vec<Point> = (0..200).map(|i| f64::from(i) * 0.2 - 40.0).map(|x| [x, 5.0 * (x / 6.0).sin() - 5.0 * (-0.2_f64 / 6.0).sin()]).collect();
        let o = p[199];
        p.extend(&arc([o[0] + 15.0, o[1]], 15.0, PI, -PI, 90)[1..]);
        p.extend(&arc([o[0] + 26.0, o[1]], 4.0, 0.0, -PI / 2.0, 30)[1..]);
        p.push([o[0] - 60.0, o[1] - 4.0]);
        let src = poly(&rounded(p, 1e4), false);
        let (out, f) = run(&src, &Options::default());
        let mut r: Vec<f64> = f.iter().map(|f| (f.size * 100.0).round() / 100.0).collect();
        r.sort_by(f64::total_cmp);
        assert_eq!(r, [4.0, 15.0]);
        assert!(gap(&src, &out) <= FIT);
    }

    #[test]
    fn kopru_ve_ozgun_yay_korunur() {
        // Dikdörtgenin üst kenarında tutma köprüsü, bir köşesi zaten yay.
        let mut src = poly(&plate(40), true);
        let top = 81;
        let (a, b) = (src.curve.segments[top - 1].end(), src.curve.segments[top].end());
        let mid = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        src.curve.segments.splice(top..=top, [Segment::Line { to: mid(0.4) }, Segment::Line { to: mid(0.45) }, Segment::Line { to: b }]);
        src.bridges = vec![top + 1];
        let (out, f) = run(&src, &Options::default());
        assert_eq!((arcs(&out), f.len(), out.bridges.len()), (4, 4, 1));
        assert!((out.length() - src.length()).abs() < 0.02 && out.cut_pieces().len() == 1);
        assert!(dist(out.curve.segments[out.bridges[0]].end(), mid(0.45)) < 1e-9);
    }
}
