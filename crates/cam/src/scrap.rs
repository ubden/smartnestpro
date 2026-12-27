//! Programın sonu: artığı ayıran çizgi ve iskeletin parçalanması.
use snp_geom::{Contour, Path, Point, Segment, dist, inside};

use crate::{
    Grid, Track,
    field::{Field, dense},
    lead::to_edge,
    path::{Move, TINY},
};

/// İskelet kesimi parçadan bu kadar uzakta biter (mm).
const AWAY: f64 = 0.5;
/// Bundan kısa iskelet kesimi yapılmaz (mm).
const LEAST: f64 = 15.0;

/// Artığın plaka içinde kalan kenarları; kerf'in tamamı fire tarafında kalır.
pub fn offcut(keep: &[Point], plate: &[Point], kerf: f64) -> Vec<Track> {
    let n = keep.len();
    let segments = (1..=n).map(|i| Segment::Line { to: keep[i % n] }).collect();
    let ring = Path::new(0, Contour { start: keep[0], segments }, true);
    let ring = if kerf > 0.0 { snp_geom::offsets(&ring, kerf / 2.0, snp_geom::Corner::Sharp(4.0)).into_iter().next() } else { Some(ring) };
    let Some(ring) = ring else { return vec![] };
    let points = ring.flatten(0.01);
    let (x1, y1) = plate.iter().fold((0.0f64, 0.0f64), |m, p| (m.0.max(p[0]), m.1.max(p[1])));
    let hold = |p: Point| [p[0].clamp(0.0, x1), p[1].clamp(0.0, y1)];
    let mut out: Vec<Track> = vec![];
    // Plaka kenarından başlanır ki çizgi ortasından bölünmesin.
    let edge = |i: usize| {
        let (a, b) = (points[i % points.len()], points[(i + 1) % points.len()]);
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        (hold(a), hold(b), inside(m, plate) && to_edge(m, plate) > kerf / 2.0 + 0.6)
    };
    let first = (0..points.len()).find(|i| !edge(*i).2).map_or(0, |i| i + 1);
    for i in first..first + points.len() {
        let (a, b, cut) = edge(i);
        if !cut || dist(a, b) < TINY {
            continue;
        }
        match out.last_mut() {
            Some(t) if dist(t.end(), a) < 1e-6 => t.moves.push(Move::Line { to: b }),
            _ => out.push(Track::new(a, vec![Move::Line { to: b }])),
        }
    }
    out
}

/// İskeleti en çok `grid` ölçüsünde parçalara bölen düz kesimler. Parçalara ve ayrılan
/// artığa girmez; kenara varan kesim dışarıya doğru yapılır.
pub fn skeleton(field: &Field, plate: &[Point], size: Point, kerf: f64, grid: &Grid, keep: &[Vec<Point>]) -> Vec<Track> {
    let need = kerf / 2.0 + AWAY;
    let free = |p: Point| {
        inside(p, plate) && !field.within(p) && field.clearance(p, need) >= need && !keep.iter().any(|k| inside(p, k) || to_edge(p, k) < kerf + AWAY)
    };
    let mut out = vec![];
    for (axis, pitch) in [(0, grid.x), (1, grid.y)] {
        let (long, across) = (size[axis], size[1 - axis]);
        if pitch < 50.0 {
            continue;
        }
        let n = (long / pitch).ceil() as usize;
        for i in 1..n {
            let at = long * i as f64 / n as f64;
            let p = |v: f64| if axis == 0 { [at, v] } else { [v, at] };
            let points = dense(&[p(0.001), p(across - 0.001)], 0.5);
            let mut run: Vec<Point> = vec![];
            for q in points.into_iter().map(Some).chain([None]) {
                match q {
                    Some(q) if free(q) => run.push(q),
                    _ => {
                        if let (Some(&a), Some(&b)) = (run.first(), run.last())
                            && dist(a, b) >= LEAST
                        {
                            // Başı kenardaysa ters çevrilir: kesim plakadan çıkarak biter.
                            let (a, b) = if to_edge(a, plate) < 0.01 && to_edge(b, plate) > 0.01 { (b, a) } else { (a, b) };
                            out.push(Track::new(a, vec![Move::Line { to: b }]));
                        }
                        run.clear();
                    }
                }
            }
        }
    }
    out
}
