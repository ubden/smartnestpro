//! Ham nesneleri kapalı çizgilere bağlar.
//!
//! Sıra: tekrarı sil → aynı uçları bağla (kavşakta önce dosya sırası, sonra en düz devam) →
//! küçük boşluğu kapat → karşılıklı uçları tutma köprüsü olarak tanı → kalanı açık bildir.
//! Hiçbir adım çizimdeki bir eğriyi değiştirmez; yalnız araya düz parça eklenebilir.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{Contour, Path, Point, Segment, dist, reversed};

/// Aynı nokta sayılan uçlar (mm); yuvarlama farkı.
pub const SAME: f64 = 1e-3;
/// Bildirmeden kapatılan boşluk (mm).
pub const JOIN: f64 = 0.01;
/// Onay istenebilecek en büyük boşluk (mm).
pub const ASK: f64 = 0.5;
/// Köprü uçlarının birbirine bakarken izin verilen sapması: cos 20°.
const FACING: f64 = 0.94;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Bu boya kadar boşluklar kapatılır ve bildirilir.
    pub close: f64,
    /// Bu boya kadar karşılıklı uçlar tutma köprüsü sayılır; 0 kapatır.
    pub bridge: f64,
    /// Kullanıcının geri aldığı onarımlar ([`Fix::at`]).
    pub undo: Vec<Point>,
    /// Kullanıcının onayladığı büyük boşluklar ([`FixKind::Ask`]) ve kaba yaylar ([`FixKind::Arc`]).
    pub accept: Vec<Point>,
    /// Kısa parçalara bölünmüş yaylar aransın mı ([`crate::arcs`]).
    pub arcs: bool,
}

/// Listedeki bir onarım noktası mı?
pub(crate) fn listed(list: &[Point], at: Point) -> bool {
    list.iter().any(|p| dist(*p, at) <= SAME)
}

impl Default for Options {
    fn default() -> Self {
        Self { close: 0.1, bridge: 3.0, undo: vec![], accept: vec![], arcs: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixKind {
    /// Üst üste çizilmiş kopya silindi.
    Duplicate,
    /// Boşluk düz çizgiyle kapatıldı.
    Gap,
    /// Tutma köprüsü: yerleştirmede kapalı, çıktıda açık.
    Bridge,
    /// Kapatmak için onay bekleyen boşluk.
    Ask,
    /// Açık kalan çizgi.
    Open,
    /// Kısa düz parçalar tek yay yapıldı.
    Arc,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub kind: FixKind,
    pub at: Point,
    /// Boşluğun boyu, silinen/açık çizginin uzunluğu veya yayın yarıçapı (mm).
    pub size: f64,
    pub style: usize,
    /// Onarım uygulanmadı, çizgi dosyadaki gibi: kullanıcı geri aldı veya yay yalnız öneri.
    #[serde(default)]
    pub undone: bool,
}

/// Sabit hücreli komşuluk araması.
pub struct Grid {
    cell: f64,
    map: HashMap<(i64, i64), Vec<u32>>,
}

impl Grid {
    pub fn new(cell: f64) -> Self {
        Self { cell, map: HashMap::new() }
    }

    fn key(&self, p: Point) -> (i64, i64) {
        ((p[0] / self.cell).floor() as i64, (p[1] / self.cell).floor() as i64)
    }

    pub fn add(&mut self, p: Point, id: usize) {
        self.map.entry(self.key(p)).or_default().push(id as u32);
    }

    /// `cell` uzaklığındaki bütün adaylar (daha uzaktakiler de gelebilir).
    pub fn near(&self, p: Point) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = self.key(p);
        (x - 1..=x + 1).flat_map(move |i| (y - 1..=y + 1).map(move |j| (i, j))).filter_map(|k| self.map.get(&k)).flatten().map(|&i| i as usize)
    }
}

fn close_to(points: &[Point], poly: &[Point], closed: bool, tolerance: f64) -> bool {
    let n = poly.len() - usize::from(!closed);
    let step = points.len().div_ceil(48).max(1);
    points.iter().step_by(step).all(|&p| (0..n).any(|i| crate::segment_distance(p, poly[i], poly[(i + 1) % poly.len()]) <= tolerance))
}

/// Üst üste çizilmiş aynı çizgilerden ilkini bırakır.
fn dedupe(paths: Vec<Path>, undo: &[Point], fixes: &mut Vec<Fix>) -> Vec<Path> {
    let mut grid = Grid::new(0.01);
    let mut kept: Vec<(Path, Vec<Point>, [f64; 4])> = Vec::new();
    for p in paths {
        let points = p.flatten(0.002);
        let b = crate::bounds(points.iter().copied());
        if points.len() < 2 {
            continue; // boyu sıfır
        }
        let center = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let twin = grid.near(center).any(|i| {
            let (q, other, c) = &kept[i];
            q.closed == p.closed
                && (0..4).all(|k| (b[k] - c[k]).abs() < 0.005)
                && close_to(&points, other, q.closed, 0.005)
                && close_to(other, &points, p.closed, 0.005)
        });
        // Çizginin ortası: uçta kapatılan bir boşluğun işaretiyle karışmaz.
        let (a, z) = (points[(points.len() - 1) / 2], points[points.len() / 2]);
        let at = [(a[0] + z[0]) / 2.0, (a[1] + z[1]) / 2.0];
        let undone = twin && listed(undo, at);
        if twin {
            fixes.push(Fix { kind: FixKind::Duplicate, at, size: p.length(), style: p.style, undone });
        }
        if !twin || undone {
            grid.add(center, kept.len());
            kept.push((p, points, b));
        }
    }
    kept.into_iter().map(|k| k.0).collect()
}

const NONE: usize = usize::MAX;

/// Nesne uçları: `2i` başlangıç, `2i+1` bitiş.
struct Ends {
    at: Vec<Point>,
    mate: Vec<usize>,
}

impl Ends {
    fn join(&mut self, a: usize, b: usize) {
        self.mate[a] = b;
        self.mate[b] = a;
    }

    fn free(&self, e: usize) -> bool {
        self.mate[e] == NONE
    }

    /// Serbest `e` ucundan zincirin öbür serbest ucuna gider.
    fn other(&self, e: usize) -> usize {
        let mut out = e ^ 1;
        while self.mate[out] != NONE {
            out = self.mate[out] ^ 1;
        }
        out
    }

    /// `limit` içindeki serbest uç çiftleri, yakından uzağa.
    fn pairs(&self, limit: f64) -> Vec<(f64, usize, usize)> {
        let mut grid = Grid::new(limit);
        let free: Vec<usize> = (0..self.at.len()).filter(|&e| self.free(e)).collect();
        free.iter().for_each(|&e| grid.add(self.at[e], e));
        let mut out: Vec<_> = free
            .iter()
            .flat_map(|&a| grid.near(self.at[a]).filter(move |&b| b > a).map(move |b| (dist(self.at[a], self.at[b]), a, b)))
            .filter(|p| p.0 <= limit)
            .collect();
        out.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        out
    }
}

/// Çizginin `end` ucundan dışarı bakan birim yön; `reach` kadar gerideki noktaya göre.
fn heading(points: &[Point], end: bool, reach: f64) -> Point {
    let at = |k: usize| points[if end { points.len() - 1 - k } else { k }];
    let tip = at(0);
    let back = (1..points.len()).map(at).find(|p| dist(*p, tip) >= reach);
    let p = back.unwrap_or_else(|| at(points.len() - 1));
    let l = dist(p, tip).max(1e-12);
    [(tip[0] - p[0]) / l, (tip[1] - p[1]) / l]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn chain(paths: Vec<Path>, options: &Options, fixes: &mut Vec<Fix>) -> Vec<Path> {
    let (mut done, mut open): (Vec<Path>, Vec<Path>) = (Vec::new(), Vec::new());
    for mut p in dedupe(paths, &options.undo, fixes) {
        let d = dist(p.curve.start, p.end());
        p.closed |= d <= SAME && p.length() > 4.0 * SAME;
        if p.closed { done.push(p) } else { open.push(p) }
    }
    if open.is_empty() {
        return done;
    }
    let flat: Vec<Vec<Point>> = open.iter().map(|p| p.flatten(0.01)).collect();
    let length: Vec<f64> = open.iter().map(Path::length).collect();
    let mut ends = Ends { at: open.iter().flat_map(|p| [p.curve.start, p.end()]).collect(), mate: vec![NONE; open.len() * 2] };

    // Aynı noktadaki uçlar bir düğümdür.
    let mut grid = Grid::new(SAME);
    let mut node = vec![0; ends.at.len()];
    let mut nodes: Vec<Vec<usize>> = Vec::new();
    let mut centers: Vec<Point> = Vec::new();
    for e in 0..ends.at.len() {
        let found = grid.near(ends.at[e]).find(|&n| dist(centers[n], ends.at[e]) <= SAME);
        node[e] = found.unwrap_or_else(|| {
            grid.add(ends.at[e], nodes.len());
            centers.push(ends.at[e]);
            nodes.push(Vec::new());
            nodes.len() - 1
        });
        nodes[node[e]].push(e);
    }
    let crossing = |n: usize| nodes[n].len() > 2;
    for n in nodes.iter().filter(|n| n.len() == 2 && n[0] / 2 != n[1] / 2) {
        ends.join(n[0], n[1]);
    }
    // Kavşak: CAD programları bir kapalı çizginin nesnelerini art arda yazar.
    let mut run: Option<(usize, usize)> = None;
    for i in 0..open.len() {
        let next = run.and_then(|(h, t)| {
            let turns = if h / 2 == t / 2 { vec![(h, t), (t, h)] } else { vec![(h, t)] };
            turns.into_iter().find_map(|(h, t)| [2 * i, 2 * i + 1].into_iter().find(|&x| node[x] == node[t]).map(|x| (h, t, x)))
        });
        run = match next {
            Some((h, t, x)) => {
                if crossing(node[t]) && ends.free(t) && ends.free(x) {
                    ends.join(t, x);
                }
                let y = x ^ 1;
                if node[y] == node[h] {
                    if crossing(node[h]) && ends.free(y) && ends.free(h) {
                        ends.join(y, h);
                    }
                    None
                } else {
                    Some((h, y))
                }
            }
            None => Some((2 * i, 2 * i + 1)),
        };
    }
    let turn = |a: usize, b: usize| dot(heading(&flat[a / 2], a % 2 == 1, 0.05), heading(&flat[b / 2], b % 2 == 1, 0.05));
    for n in nodes.iter().filter(|n| n.len() > 2) {
        // Aynı noktaya dönen zincir kendi üstüne kapanır.
        for &e in n {
            if ends.free(e) {
                let o = ends.other(e);
                if o != e && node[o] == node[e] && o / 2 != e / 2 {
                    ends.join(e, o);
                }
            }
        }
        loop {
            let rest: Vec<usize> = n.iter().copied().filter(|&e| ends.free(e)).collect();
            let best = rest
                .iter()
                .flat_map(|&a| rest.iter().filter(move |&&b| b > a).map(move |&b| (a, b)))
                .filter(|(a, b)| a / 2 != b / 2)
                .min_by(|x, y| turn(x.0, x.1).total_cmp(&turn(y.0, y.1)));
            match best {
                Some((a, b)) => ends.join(a, b),
                None => break,
            }
        }
    }

    // Bir zincirin toplam boyu; kısa bir çizgi kendi üstüne kapanmasın diye.
    let chain_length = |ends: &Ends, e: usize| {
        let (mut x, mut sum) = (e, 0.0);
        loop {
            sum += length[x / 2];
            let m = ends.mate[x ^ 1];
            if m == NONE || m == e {
                return sum;
            }
            x = m;
        }
    };
    let close = options.close.max(JOIN);
    for (d, a, b) in ends.pairs(if options.accept.is_empty() { close } else { close.max(ASK) }) {
        if d > close && !listed(&options.accept, ends.at[a]) {
            continue;
        }
        if ends.free(a) && ends.free(b) && (ends.other(a) != b || chain_length(&ends, a) > 10.0 * d) {
            let undone = d > JOIN && listed(&options.undo, ends.at[a]);
            if !undone {
                ends.join(a, b);
            }
            if d > JOIN {
                fixes.push(Fix { kind: FixKind::Gap, at: ends.at[a], size: d, style: open[a / 2].style, undone });
            }
        }
    }

    // Köprü: uçlar birbirine bakar ve sonuçta çizgi kapanır. Kapanmıyorsa geri alınır.
    let mut bridged = vec![false; ends.at.len()];
    if options.bridge > 0.0 {
        let mut made = Vec::new();
        for (d, a, b) in ends.pairs(options.bridge) {
            let to = [(ends.at[b][0] - ends.at[a][0]) / d, (ends.at[b][1] - ends.at[a][1]) / d];
            let out = |e: usize| heading(&flat[e / 2], e % 2 == 1, d.min(0.5));
            if ends.free(a)
                && ends.free(b)
                && dot(out(a), to) >= FACING
                && -dot(out(b), to) >= FACING
                && chain_length(&ends, a).min(chain_length(&ends, b)) > 2.0 * d
            {
                ends.join(a, b);
                made.push((d, a, b));
            }
        }
        for &(d, a, b) in &made {
            let mut x = a;
            let closed = loop {
                match ends.mate[x ^ 1] {
                    NONE => break false,
                    m if m == a => break true,
                    m => x = m,
                }
            };
            if closed {
                let at = [(ends.at[a][0] + ends.at[b][0]) / 2.0, (ends.at[a][1] + ends.at[b][1]) / 2.0];
                let undone = listed(&options.undo, at);
                bridged[a] = !undone;
                bridged[b] = !undone;
                fixes.push(Fix { kind: FixKind::Bridge, at, size: d, style: open[a / 2].style, undone });
            }
        }
        for &(_, a, b) in made.iter().filter(|m| !bridged[m.1]) {
            ends.mate[a] = NONE;
            ends.mate[b] = NONE;
        }
    }
    for (d, a, b) in ends.pairs(ASK) {
        let known = fixes.iter().any(|f| f.undone && dist(f.at, ends.at[a]) <= d);
        if !known && (ends.other(a) != b || chain_length(&ends, a) > 10.0 * d) {
            fixes.push(Fix { kind: FixKind::Ask, at: ends.at[a], size: d, style: open[a / 2].style, undone: false });
        }
    }

    let mut used = vec![false; open.len()];
    let free_first = (0..ends.at.len()).filter(|&e| ends.free(e)).chain((0..open.len()).map(|i| 2 * i));
    for first in free_first.collect::<Vec<_>>() {
        if used[first / 2] {
            continue;
        }
        let mut path = Path::new(open[first / 2].style, Contour { start: ends.at[first], segments: vec![] }, false);
        let mut e = first;
        loop {
            used[e / 2] = true;
            let piece = &open[e / 2].curve;
            let piece = if e % 2 == 0 { piece.clone() } else { reversed(piece) };
            path.curve.segments.extend(piece.segments);
            let tail = e ^ 1;
            let m = ends.mate[tail];
            if m == NONE {
                fixes.push(Fix { kind: FixKind::Open, at: ends.at[tail], size: path.length(), style: path.style, undone: false });
                break;
            }
            if dist(ends.at[tail], ends.at[m]) > SAME {
                if bridged[tail] {
                    path.bridges.push(path.curve.segments.len());
                }
                path.curve.segments.push(Segment::Line { to: ends.at[m] });
            }
            if m == first {
                path.closed = true;
                break;
            }
            e = m;
        }
        done.push(path);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: Point, b: Point) -> Path {
        Path::new(0, Contour { start: a, segments: vec![Segment::Line { to: b }] }, false)
    }

    fn square(x: f64, y: f64, s: f64) -> Vec<Path> {
        let p = [[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
        (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
    }

    fn run(p: Vec<Path>, o: Options) -> (Vec<Path>, Vec<FixKind>) {
        let mut f = vec![];
        let out = chain(p, &o, &mut f);
        (out, f.iter().map(|f| f.kind).collect())
    }

    #[test]
    fn karisik_sira_ve_yon_tek_kare_verir() {
        let mut p = square(0., 0., 10.);
        p.swap(0, 2);
        p[1].curve = reversed(&p[1].curve);
        let (out, fixes) = run(p, Options::default());
        assert_eq!((out.len(), out[0].closed, out[0].curve.segments.len(), fixes.len()), (1, true, 4, 0));
    }

    #[test]
    fn koseden_degen_iki_kare_ayri_kalir() {
        let mut p = square(0., 0., 10.);
        p.extend(square(10., 10., 10.));
        for order in [vec![0, 1, 2, 3, 4, 5, 6, 7], vec![4, 0, 5, 1, 6, 2, 7, 3]] {
            let (out, _) = run(order.iter().map(|&i| p[i].clone()).collect(), Options::default());
            assert!(out.iter().all(|p| p.closed), "{order:?}");
            let total: f64 = out.iter().map(Path::length).sum();
            assert!((total - 80.0).abs() < 1e-9);
        }
    }

    #[test]
    fn kopya_silinir_bosluk_kapanir_buyugu_sorulur() {
        let mut p = square(0., 0., 10.);
        p.push(p[1].clone());
        p[3].curve.segments = vec![Segment::Line { to: [0.0, 0.05] }];
        let (out, fixes) = run(p.clone(), Options::default());
        assert!(out.len() == 1 && out[0].closed && out[0].bridges.is_empty());
        assert_eq!(fixes, [FixKind::Duplicate, FixKind::Gap]);
        p[3].curve.segments = vec![Segment::Line { to: [0.2, 0.3] }];
        let (out, fixes) = run(p, Options::default());
        assert!(!out[0].closed && fixes.contains(&FixKind::Ask) && fixes.contains(&FixKind::Open));
    }

    #[test]
    fn tutma_koprusu_kapali_sayilir_ama_ciktida_acik_kalir() {
        let mut p = square(0., 0., 50.);
        p.remove(1);
        p.push(line([50., 0.], [50., 20.]));
        p.push(line([50., 21.], [50., 50.]));
        let (out, fixes) = run(p.clone(), Options::default());
        assert_eq!((out.len(), out[0].closed, fixes), (1, true, vec![FixKind::Bridge]));
        assert!((crate::area(&out[0].flatten(0.01)).abs() - 2500.0).abs() < 1e-6);
        let cut = out[0].cut_pieces();
        assert_eq!((cut.len(), cut[0].1), (1, false));
        assert!((out[0].length() - 199.0).abs() < 1e-9);
        let (out, _) = run(p, Options { bridge: 0.0, ..Default::default() });
        assert!(!out[0].closed);
    }

    #[test]
    fn onarim_tek_tek_geri_alinir_ve_buyuk_bosluk_onaylanir() {
        let mut p = square(0., 0., 50.);
        p.push(p[0].clone());
        p[3].curve.segments = vec![Segment::Line { to: [0.0, 0.05] }];
        let mut f = vec![];
        assert!(chain(p.clone(), &Options::default(), &mut f)[0].closed);
        for fix in f.clone() {
            let mut again = vec![];
            let out = chain(p.clone(), &Options { undo: vec![fix.at], ..Default::default() }, &mut again);
            let own: Vec<_> = again.iter().filter(|g| g.kind == fix.kind).collect();
            assert!(own.len() == 1 && own[0].undone, "{again:?}");
            assert!(out.len() == 2 || !out[0].closed);
        }
        p[3].curve.segments = vec![Segment::Line { to: [0.2, 0.3] }];
        let mut f = vec![];
        chain(p.clone(), &Options::default(), &mut f);
        let ask = f.iter().find(|f| f.kind == FixKind::Ask).unwrap().at;
        assert!(chain(p, &Options { accept: vec![ask], ..Default::default() }, &mut vec![])[0].closed);
    }
}
