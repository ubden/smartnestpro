//! Kesim sırası ve boş yol.
use snp_geom::{Point, bounds, dist};

use crate::{Issue, Kind, Problem, Rules, Step, field::Field, note};

/// Birlikte bitirilen parçalar. Evreler sırayla kesilir; bir evrenin içindeki sıra serbesttir.
#[derive(Default)]
pub struct Group {
    pub stages: Vec<Vec<Step>>,
}

impl Group {
    fn entry(&self, from: Point) -> f64 {
        self.stages.first().map_or(f64::INFINITY, |s| s.iter().take(8).map(|x| dist(from, x.start)).fold(f64::INFINITY, f64::min))
    }

    fn center(&self) -> Point {
        let b = bounds(self.stages.iter().flatten().flat_map(|s| [s.start, s.end()]));
        [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
    }
}

/// En yakındakinden giderek dizer.
fn nearest(mut steps: Vec<Step>, at: &mut Point) -> Vec<Step> {
    let mut out = Vec::with_capacity(steps.len());
    while let Some(i) = (0..steps.len()).min_by(|a, b| dist(*at, steps[*a].start).total_cmp(&dist(*at, steps[*b].start))) {
        let s = steps.swap_remove(i);
        *at = s.end();
        out.push(s);
    }
    out
}

/// Grupların sırası: en yakın komşu, sonra çaprazları açan iyileştirme.
fn tour(groups: &[Group], start: Point, spread: f64) -> Vec<usize> {
    let centers: Vec<Point> = groups.iter().map(Group::center).collect();
    let mut left: Vec<usize> = (0..groups.len()).collect();
    let mut out: Vec<usize> = Vec::with_capacity(left.len());
    let mut at = start;
    while !left.is_empty() {
        let hot = |i: usize| out.iter().rev().take(3).any(|j| dist(centers[*j], centers[i]) < spread);
        let pick =
            |cold: bool| (0..left.len()).filter(|k| !cold || !hot(left[*k])).min_by(|a, b| groups[left[*a]].entry(at).total_cmp(&groups[left[*b]].entry(at)));
        // Yeterince uzakta parça kalmadıysa en yakınına gidilir.
        let k = pick(spread > 0.0).or_else(|| pick(false)).unwrap_or(0);
        let i = left.remove(k);
        at = groups[i].stages.last().and_then(|s| s.last()).map_or(centers[i], Step::end);
        out.push(i);
    }
    if spread > 0.0 || out.len() > 1500 {
        return out;
    }
    let p = |order: &[usize], i: usize| if i == 0 { start } else { centers[order[i - 1]] };
    for _ in 0..12 {
        let mut better = false;
        for i in 0..out.len().saturating_sub(1) {
            for j in i + 1..out.len() {
                let (a, b, c) = (p(&out, i), centers[out[i]], centers[out[j]]);
                let end = out.get(j + 1).map(|k| centers[*k]);
                let old = dist(a, b) + end.map_or(0.0, |e| dist(c, e));
                let new = dist(a, c) + end.map_or(0.0, |e| dist(b, e));
                if new + 1e-6 < old {
                    out[i..=j].reverse();
                    better = true;
                }
            }
        }
        if !better {
            break;
        }
    }
    out
}

fn idle(steps: &[Step], start: Point) -> f64 {
    let mut at = start;
    steps.iter().map(|s| dist(std::mem::replace(&mut at, s.end()), s.start)).sum()
}

/// Bütün kesimleri sıralar: önce markalama, sonra parçalar, en son artık ve iskelet.
pub fn arrange(marks: Vec<Step>, groups: Vec<Group>, tail: Vec<Vec<Step>>, field: &Field, rules: &Rules, problems: &mut Vec<Problem>) -> Vec<Step> {
    let mut at = [0.0, 0.0];
    let mut out = nearest(marks, &mut at);
    let lay = |order: &[usize]| {
        let mut p = at;
        let list: Vec<Step> = order.iter().flat_map(|i| groups[*i].stages.iter()).flat_map(|s| nearest(s.clone(), &mut p)).collect();
        (list, p)
    };
    let (list, end) = lay(&tour(&groups, at, rules.spread));
    // Merkezlere göre açılan sıra gerçek giriş ve çıkışlarla daha uzun çıkabilir.
    let plain = lay(&near_only(&groups, at, rules.spread));
    let (list, end) = if idle(&plain.0, at) < idle(&list, at) { plain } else { (list, end) };
    out.extend(list);
    at = end;
    for t in tail {
        out.extend(nearest(t, &mut at));
    }
    if rules.avoid {
        travel(&mut out, field, problems);
    }
    out
}

fn near_only(groups: &[Group], start: Point, spread: f64) -> Vec<usize> {
    let mut left: Vec<usize> = (0..groups.len()).collect();
    let (mut out, mut at) = (vec![], start);
    if spread > 0.0 {
        return tour(groups, start, spread);
    }
    while let Some(k) = (0..left.len()).min_by(|a, b| groups[left[*a]].entry(at).total_cmp(&groups[left[*b]].entry(at))) {
        let i = left.remove(k);
        for s in &groups[i].stages {
            nearest(s.clone(), &mut at);
        }
        out.push(i);
    }
    out
}

/// Boş yolu, kesilip düşebilecek parçaların çevresinden dolaştırır.
fn travel(steps: &mut [Step], field: &Field, problems: &mut Vec<Problem>) {
    let mut last = vec![usize::MAX; field.parts.len()];
    for (i, s) in steps.iter().enumerate() {
        if matches!(s.kind, Kind::Outer | Kind::Common) {
            s.parts().for_each(|p| last[p] = i);
        }
    }
    let mut done = vec![false; field.parts.len()];
    let mut at: Option<Point> = None;
    for (i, s) in steps.iter_mut().enumerate() {
        if let Some(from) = at {
            let to = s.start;
            if !field.crossed(from, to, true, |p| done[p]).is_empty() {
                match around(field, from, to, &done) {
                    Some(via) => s.via = via,
                    None => note(problems, Issue::Over, s.part, to, dist(from, to)),
                }
            }
        }
        at = Some(s.end());
        // Dört yanı ortak kesilen parçanın kendi dış kesimi yoktur; son ortak kesimle biter.
        s.parts().filter(|p| last[*p] == i).for_each(|p| done[p] = true);
    }
}

/// Kesilmiş parçaların köşelerinden dolaşan en kısa yol (ara noktalar).
fn around(field: &Field, from: Point, to: Point, done: &[bool]) -> Option<Vec<Point>> {
    let direct = dist(from, to);
    let mut blocking = field.crossed(from, to, true, |p| done[p]);
    for _ in 0..4 {
        if blocking.len() > 10 {
            return None;
        }
        let mut nodes = vec![from, to];
        for b in &blocking {
            nodes.extend(hull(&field.parts[*b].outer, 1.5).into_iter().filter(|p| field.solid(*p).is_none_or(|i| !done[i])));
        }
        if nodes.len() > 120 {
            return None;
        }
        // Dijkstra; kenarlar gerektikçe denenir.
        let n = nodes.len();
        let (mut cost, mut back, mut seen) = (vec![f64::INFINITY; n], vec![0usize; n], vec![false; n]);
        let mut more: Vec<usize> = vec![];
        cost[0] = 0.0;
        while let Some(i) = (0..n).filter(|i| !seen[*i] && cost[*i].is_finite()).min_by(|a, b| cost[*a].total_cmp(&cost[*b])) {
            seen[i] = true;
            if i == 1 {
                break;
            }
            for j in 1..n {
                let c = cost[i] + dist(nodes[i], nodes[j]);
                if seen[j] || c >= cost[j] || c > direct * 3.0 + 400.0 {
                    continue;
                }
                let hit = field.crossed(nodes[i], nodes[j], true, |p| done[p]);
                if hit.is_empty() {
                    (cost[j], back[j]) = (c, i);
                } else {
                    more.extend(hit);
                }
            }
        }
        if cost[1].is_finite() {
            let (mut out, mut i) = (vec![], back[1]);
            while i != 0 {
                out.push(nodes[i]);
                i = back[i];
            }
            out.reverse();
            return Some(out);
        }
        let known = blocking.len();
        more.sort_unstable();
        more.dedup();
        more.retain(|p| !blocking.contains(p));
        more.sort_by(|a, b| from_line(field, *a, from, to).total_cmp(&from_line(field, *b, from, to)));
        blocking.extend(more.into_iter().take(4));
        if blocking.len() == known {
            return None;
        }
    }
    None
}

fn from_line(field: &Field, part: usize, a: Point, b: Point) -> f64 {
    field.parts[part].outer.iter().map(|p| snp_geom::segment_distance(*p, a, b)).fold(f64::INFINITY, f64::min)
}

/// Dışbükey örtü, `by` mm dışa taşınmış ve seyreltilmiş.
fn hull(points: &[Point], by: f64) -> Vec<Point> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let turn = |a: Point, b: Point, c: Point| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let half = |list: &mut dyn Iterator<Item = Point>| {
        let mut h: Vec<Point> = vec![];
        for q in list {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut h = half(&mut p.iter().copied());
    h.extend(half(&mut p.iter().rev().copied()));
    let b = bounds(h.iter().copied());
    let size = (b[2] - b[0]).max(b[3] - b[1]);
    let h = snp_geom::simplify(&h, (size * 0.02).clamp(0.05, 1.0));
    let n = h.len();
    (0..n)
        .flat_map(|i| {
            // Köşe, iki kenarın dışa kaydırılmış uzantısında kesilir; sivri köşede iki nokta.
            let (a, c, d) = (h[(i + n - 1) % n], h[i], h[(i + 1) % n]);
            let out = |a: Point, b: Point| {
                let l = dist(a, b).max(1e-9);
                [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]
            };
            let (u, v) = (out(a, c), out(c, d));
            let m = [u[0] + v[0], u[1] + v[1]];
            let k = by * 2.0 / (m[0] * m[0] + m[1] * m[1]).max(0.5);
            [[c[0] + m[0] * k, c[1] + m[1] * k]]
        })
        .collect()
}
