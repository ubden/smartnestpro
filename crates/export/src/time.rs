//! Süre hesabı. Föydeki, listedeki ve tekliftaki süre aynı yerden gelir.
use snp_geom::{Affine, Point, dist, parts::Shape, stretches};
use snp_import::Op;

use crate::Item;

/// Süre hesabının hızları.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// Kesim, markalama ve boşta hareket hızı (mm/dk).
    pub cut: f64,
    pub mark: f64,
    pub rapid: f64,
    /// İvme (mm/s²); 0 ise hızlanma süresi sayılmaz.
    pub accel: f64,
    /// Bir delme (sn). Testerede ve çubukta: bir kesimin hazırlığı.
    pub pierce: f64,
    /// Kesimler arasında kafanın kalkıp inmesi (sn).
    pub head: f64,
    /// Ölçülen sürenin hesaplanana oranı.
    pub factor: f64,
}

impl Default for Pace {
    fn default() -> Self {
        Self { cut: 3000.0, mark: 6000.0, rapid: 30_000.0, accel: 0.0, pierce: 0.0, head: 0.0, factor: 1.0 }
    }
}

/// Duruştan duruşa `length` mm: `a` ivmesiyle hızlanıp yavaşlar. Yol kısaysa tam hıza çıkamaz.
pub fn run(length: f64, speed: f64, accel: f64) -> f64 {
    let v = speed.max(1.0) / 60.0;
    if accel <= 0.0 {
        length / v
    } else if length >= v * v / accel {
        length / v + v / accel
    } else {
        2.0 * (length / accel).sqrt()
    }
}

/// Bir işin ölçüleri (mm) ve süreleri (sn, düzeltme katsayısından önce).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    pub cut: f64,
    pub mark: f64,
    pub idle: f64,
    pub pierces: usize,
    pub lifts: usize,
    /// Yavaşlamadan geçilen bölüm sayısı.
    pub stretches: usize,
    pub cut_time: f64,
    pub mark_time: f64,
    pub idle_time: f64,
}

impl Work {
    pub fn add(&mut self, o: &Work, times: f64) {
        self.cut += o.cut * times;
        self.mark += o.mark * times;
        self.idle += o.idle * times;
        self.pierces += (o.pierces as f64 * times) as usize;
        self.lifts += (o.lifts as f64 * times) as usize;
        self.stretches += (o.stretches as f64 * times) as usize;
        self.cut_time += o.cut_time * times;
        self.mark_time += o.mark_time * times;
        self.idle_time += o.idle_time * times;
    }
}

impl Pace {
    /// Toplam süre (sn).
    pub fn seconds(&self, w: &Work) -> f64 {
        self.factor * (w.cut_time + w.mark_time + w.idle_time + self.pierce * w.pierces as f64 + self.head * w.lifts as f64)
    }

    /// Bir parçanın kendi kesimi; aralardaki boş yol sayılmaz.
    pub fn part(&self, shape: &Shape, ops: &[Op]) -> Work {
        let mut w = Work::default();
        for p in shape.paths() {
            let mark = match ops.get(p.style).copied().unwrap_or(Op::Cut) {
                Op::Cut => false,
                Op::Mark => true,
                _ => continue,
            };
            for (c, _) in p.cut_pieces() {
                let all = stretches(&c);
                let speed = if mark { self.mark } else { self.cut };
                let (length, time) = all.iter().fold((0.0, 0.0), |(l, t), s| (l + s, t + run(*s, speed, self.accel)));
                w.lifts += 1;
                if mark {
                    w.mark += length;
                    w.mark_time += time;
                } else {
                    w.pierces += 1;
                    w.stretches += all.len();
                    w.cut += length;
                    w.cut_time += time;
                }
            }
        }
        w
    }

    /// Bir testere veya makas kesimi.
    pub fn slice(&self, length: f64) -> Work {
        Work { cut: length, cut_time: run(length, self.cut, self.accel), pierces: 1, stretches: 1, ..Default::default() }
    }

    /// Kafanın kesmeden gittiği yol: her parçadan en yakın sıradakine, parçada delikler dıştan önce.
    pub fn tour(&self, items: &[Item]) -> Work {
        // Parça başına: kesimlerin başladığı ve bittiği yerler.
        let stops: Vec<Vec<[Point; 2]>> = items
            .iter()
            .map(|i| {
                let to = Affine::placement(&i.at);
                let inner = i.shape.holes.iter().chain(&i.shape.lines).chain(std::iter::once(&i.shape.outer));
                inner
                    .filter(|p| matches!(i.ops.get(p.style).copied().unwrap_or(Op::Cut), Op::Cut | Op::Mark))
                    .flat_map(|p| p.cut_pieces().into_iter().map(move |(c, closed)| (p.style, c, closed)))
                    .map(|(style, c, closed)| {
                        let end = if closed { c.start } else { snp_geom::Path::new(style, c.clone(), false).end() };
                        [to.apply(c.start), to.apply(end)]
                    })
                    .collect()
            })
            .collect();
        let mut left: Vec<usize> = (0..stops.len()).filter(|i| !stops[*i].is_empty()).collect();
        let mut w = Work::default();
        let mut at = [0.0, 0.0];
        while let Some(k) = (0..left.len()).min_by(|a, b| dist(at, stops[left[*a]][0][0]).total_cmp(&dist(at, stops[left[*b]][0][0]))) {
            for [start, end] in &stops[left.swap_remove(k)] {
                let d = dist(at, *start);
                w.idle += d;
                w.idle_time += if d > 1e-9 { run(d, self.rapid, self.accel) } else { 0.0 };
                at = *end;
            }
        }
        w
    }

    /// Bir plakanın bütünü. `slices` doluysa testere işidir, parçaların şekli kesilmez.
    pub fn sheet(&self, items: &[Item], slices: &[f64]) -> Work {
        let mut w = Work::default();
        if slices.is_empty() {
            items.iter().for_each(|i| w.add(&self.part(i.shape, i.ops), 1.0));
            w.add(&self.tour(items), 1.0);
        } else {
            slices.iter().for_each(|l| w.add(&self.slice(*l), 1.0));
        }
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snp_geom::{Contour, Path, RigidTransform, Segment};

    #[test]
    fn ivmeli_sure_elle_hesapla_ayni() {
        // 6000 mm/dk = 100 mm/s, 1000 mm/s²: v²/a = 10 mm. 100 mm → 1 + 0,1 = 1,1 sn; 2,5 mm → 2·√0,0025 = 0,1 sn.
        assert!((run(100.0, 6000.0, 1000.0) - 1.1).abs() < 1e-12);
        assert!((run(2.5, 6000.0, 1000.0) - 0.1).abs() < 1e-12);
        assert!((run(10.0, 6000.0, 1000.0) - 0.2).abs() < 1e-12);
        assert!((run(100.0, 6000.0, 0.0) - 1.0).abs() < 1e-12);
    }

    fn square(side: f64, hole: f64) -> Shape {
        let c = side / 2.0;
        let outer = [[side, 0.0], [side, side], [0.0, side], [0.0, 0.0]].map(|to| Segment::Line { to }).to_vec();
        let arc = Segment::Arc { center: [c, c], radii: [hole, hole], rotation: 0.0, start: 0.0, sweep: std::f64::consts::TAU };
        Shape {
            outer: Path::new(0, Contour { start: [0.0, 0.0], segments: outer }, true),
            holes: vec![Path::new(0, Contour { start: [c + hole, c], segments: vec![arc] }, true)],
            lines: vec![],
            size: [side, side],
            area: 0.0,
        }
    }

    #[test]
    fn kosede_durur_dairede_durmaz() {
        let p = Pace { cut: 6000.0, rapid: 60_000.0, accel: 1000.0, pierce: 0.5, head: 0.25, factor: 1.2, ..Default::default() };
        let s = square(100.0, 10.0);
        let w = p.part(&s, &[Op::Cut]);
        // Dört kenar 4 × 1,1 sn; daire 62,83 mm tek bölüm: 0,628 + 0,1 sn.
        assert_eq!((w.pierces, w.stretches), (2, 5));
        assert!((w.cut_time - (4.4 + 0.1 + 20.0 * std::f64::consts::PI / 100.0)).abs() < 1e-9, "{}", w.cut_time);
        assert!((p.seconds(&w) - 1.2 * (w.cut_time + 1.0 + 0.5)).abs() < 1e-12);
        // Boş yol: sıfırdan deliğin başına (60, 50), oradan dış hattın başına (0, 0).
        let at = RigidTransform { translation: [0.0; 2], rotation_radians: 0.0, mirrored: false };
        let item = Item { name: "a", shape: &s, styles: &[], ops: &[Op::Cut], at, row: 0, bands: [false; 4] };
        let t = p.tour(&[item]);
        assert!((t.idle - 2.0 * 60f64.hypot(50.0)).abs() < 1e-9);
    }
}
