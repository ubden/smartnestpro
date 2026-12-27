//! Ortak kesim: aralarında tam bir kerf olan iki düz kenar tek geçişte kesilir.
//!
//! Komşu parçaların takım merkez yolları bu kenarlarda üst üste gelir; ortak kesim bu
//! örtüşmedir. Emin olunmayan yerde normal kesim kalır.
use snp_geom::{Point, dist};

use crate::{Track, path::Move};

/// Bundan kısa ortak kenar ayrı kesilir (mm).
const LEAST: f64 = 10.0;
/// İki yolun aynı sayılacağı uzaklık (mm).
const SAME: f64 = 0.02;

#[derive(Clone, Debug)]
pub struct Shared {
    pub a: Point,
    pub b: Point,
    /// Parçaların listesindeki sıra ve o parçanın yolundaki aralık (mm).
    pub owners: [(usize, [f64; 2]); 2],
}

struct Edge {
    owner: usize,
    /// Kenarın yoldaki başlangıcı.
    s: f64,
    a: Point,
    b: Point,
}

pub fn find(tracks: &[Option<&Track>]) -> Vec<Shared> {
    let mut edges: Vec<Edge> = vec![];
    for (owner, t) in tracks.iter().enumerate() {
        let mut s = 0.0;
        for (from, m) in t.iter().flat_map(|t| t.each()) {
            let l = m.length(from);
            if let Move::Line { to } = m
                && l >= LEAST
            {
                edges.push(Edge { owner, s, a: from, b: *to });
            }
            s += l;
        }
    }
    // Yatay konuma göre sıralanır; yalnız kutuları değen kenarlar karşılaştırılır.
    let low = |e: &Edge| e.a[0].min(e.b[0]);
    edges.sort_by(|a, b| low(a).total_cmp(&low(b)));
    let mut out = vec![];
    for i in 0..edges.len() {
        let e = &edges[i];
        let high = e.a[0].max(e.b[0]) + SAME;
        for f in edges[i + 1..].iter().take_while(|f| low(f) <= high) {
            if e.owner != f.owner
                && let Some(x) = overlap(e, f)
            {
                out.push(x);
            }
        }
    }
    out
}

fn overlap(e: &Edge, f: &Edge) -> Option<Shared> {
    let l = dist(e.a, e.b);
    let d = [(e.b[0] - e.a[0]) / l, (e.b[1] - e.a[1]) / l];
    let on = |p: Point| [(p[0] - e.a[0]) * d[0] + (p[1] - e.a[1]) * d[1], (p[1] - e.a[1]) * d[0] - (p[0] - e.a[0]) * d[1]];
    let (p, q) = (on(f.a), on(f.b));
    // Komşular aynı yönde dolaşır; ortak kenarda birbirine ters giderler.
    if q[0] > p[0] || p[1].abs() > SAME || q[1].abs() > SAME {
        return None;
    }
    let (from, to) = (q[0].max(0.0), p[0].min(l));
    if to - from < LEAST {
        return None;
    }
    // Yol, iki kenarın tam ortasıdır.
    let side = |x: f64| (p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0])) / 2.0;
    let at = |x: f64| [e.a[0] + d[0] * x - d[1] * side(x), e.a[1] + d[1] * x + d[0] * side(x)];
    let there = |x: f64| f.s + (p[0] - x);
    Some(Shared { a: at(from), b: at(to), owners: [(e.owner, [e.s + from, e.s + to]), (f.owner, [there(to), there(from)])] })
}

/// Aynı doğrudaki ortak kesimleri, araları bir kerf ise tek kesimde birleştirir.
/// Dönen her çizginin yanında katıldığı parçalar yazar.
pub fn lines(shared: &[Shared], kerf: f64) -> Vec<(Point, Point, Vec<usize>)> {
    let mut out: Vec<(Point, Point, Vec<usize>)> = vec![];
    for x in shared {
        // Her çizgi soldan sağa (dikeyse aşağıdan yukarı) yazılır.
        let (a, b) = if (x.a[0] - x.b[0], x.a[1] - x.b[1]) > (-1e-6, 0.0) && x.a[0] + 1e-6 >= x.b[0] { (x.b, x.a) } else { (x.a, x.b) };
        out.push((a, b, x.owners.iter().map(|o| o.0).collect()));
    }
    loop {
        let join = |p: &(Point, Point, Vec<usize>), q: &(Point, Point, Vec<usize>)| {
            let l = dist(p.0, p.1);
            let d = [(p.1[0] - p.0[0]) / l, (p.1[1] - p.0[1]) / l];
            let off = |r: Point| ((r[1] - p.0[1]) * d[0] - (r[0] - p.0[0]) * d[1]).abs();
            let along = (q.0[0] - p.1[0]) * d[0] + (q.0[1] - p.1[1]) * d[1];
            off(q.0) <= SAME && off(q.1) <= SAME && along > -0.1 && along <= kerf + 0.1
        };
        let pair = (0..out.len()).flat_map(|i| (0..out.len()).map(move |j| (i, j))).find(|&(i, j)| i != j && join(&out[i], &out[j]));
        let Some((i, j)) = pair else { break };
        let q = out[j].clone();
        out[i].1 = q.1;
        out[i].2.extend(q.2);
        out.remove(j);
    }
    for l in &mut out {
        l.2.sort_unstable();
        l.2.dedup();
    }
    out
}

/// Kapalı yoldan `gaps` aralıkları çıkarılınca kalan açık parçalar (yolun sırasıyla).
pub fn rest(track: &Track, gaps: &[[f64; 2]], least: f64) -> Vec<Track> {
    let l = track.length();
    let mut g: Vec<[f64; 2]> = gaps.iter().map(|g| [g[0].max(0.0), g[1].min(l)]).filter(|g| g[1] > g[0]).collect();
    g.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut merged: Vec<[f64; 2]> = vec![];
    for x in g {
        match merged.last_mut() {
            Some(m) if x[0] <= m[1] + 1e-6 => m[1] = m[1].max(x[1]),
            _ => merged.push(x),
        }
    }
    let n = merged.len();
    (0..n)
        .filter_map(|i| {
            let (from, to) = (merged[i][1], if i + 1 < n { merged[i + 1][0] } else { merged[0][0] + l });
            if to - from <= least {
                return None;
            }
            // Son parça yolun başından geçebilir.
            let mut t = if from >= l - 1e-9 { track.slice(from - l, to - l) } else { track.slice(from, to.min(l)) };
            if from < l - 1e-9 && to > l + 1e-9 {
                t.moves.extend(track.slice(0.0, to - l).moves);
            }
            Some(t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Track {
        // Saat yönü: takım merkez yolu.
        let p = [[x, y], [x, y + h], [x + w, y + h], [x + w, y]];
        Track::new(p[0], [p[1], p[2], p[3], p[0]].iter().map(|to| Move::Line { to: *to }).collect())
    }

    #[test]
    fn dort_dikdortgen_iki_uzun_cizgi() {
        // Dört parçanın merkez yolları ortadaki artıda örtüşür.
        let t = [rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 0.0, 80.0, 50.0), rect(0.0, 50.0, 100.0, 60.0), rect(100.0, 50.0, 80.0, 60.0)];
        let list: Vec<Option<&Track>> = t.iter().map(Some).collect();
        let s = find(&list);
        assert_eq!(s.len(), 4);
        let l = lines(&s, 0.0);
        assert_eq!(l.len(), 2, "{l:?}");
        let total: f64 = l.iter().map(|x| dist(x.0, x.1)).sum();
        assert!((total - 290.0).abs() < 1e-9);
        // Sol alttaki parçadan sağ ve üst kenar çıkar, sol ve alt kalır.
        let gaps: Vec<[f64; 2]> = s.iter().flat_map(|x| x.owners).filter(|o| o.0 == 0).map(|o| o.1).collect();
        let r = rest(&t[0], &gaps, 0.05);
        assert_eq!(r.len(), 1);
        assert!((r[0].length() - 150.0).abs() < 1e-9, "{}", r[0].length());
        assert!(dist(r[0].start, [100.0, 0.0]) < 1e-9 && dist(r[0].end(), [0.0, 50.0]) < 1e-9);
    }

    #[test]
    fn araligi_farkli_veya_kisa_kenar_ortak_degildir() {
        let far = [rect(0.0, 0.0, 100.0, 50.0), rect(100.1, 0.0, 80.0, 50.0)];
        assert!(find(&[Some(&far[0]), Some(&far[1])]).is_empty());
        let short = [rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 45.0, 80.0, 50.0)];
        assert!(find(&[Some(&short[0]), Some(&short[1])]).is_empty());
    }
}
