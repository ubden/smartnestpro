//! Elle yerleştirme: sürüklenen parça için en yakın geçerli yer.
use std::f64::consts::TAU;

use anyhow::{Context, Result};

use crate::{
    Job, Layout, Part, Placement, RigidTransform, Stock,
    check::{Gaps, Kind, Placed, clear, inside_plate, obstacles},
    terms::{Terms, put},
};

/// Taşınan parçalar dışındaki her şeyiyle bir plaka.
pub struct Board<'a> {
    stock: &'a Stock,
    edge: f64,
    gaps: Gaps,
    fixed: Vec<Placed>,
}

pub type Moving<'a> = (&'a Part, RigidTransform);

fn moved(t: &RigidTransform, d: [f64; 2]) -> RigidTransform {
    RigidTransform { translation: [t.translation[0] + d[0], t.translation[1] + d[1]], ..*t }
}

impl<'a> Board<'a> {
    /// `skip`: taşınan yerleşimler.
    pub fn new(job: &'a Job, terms: &Terms, layout: &Layout, sheet: &str, skip: &dyn Fn(&Placement) -> bool) -> Result<Self> {
        let s = layout.sheets.iter().find(|s| s.id == sheet).context("plaka yok")?;
        let stock = job.stocks.iter().find(|x| x.id == s.stock_id).context("plaka ölçüsü yok")?;
        let mut fixed = obstacles(stock)?;
        for p in layout.placements.iter().filter(|p| p.sheet_id == sheet && !skip(p)) {
            let part = job.parts.iter().find(|x| x.id == p.part_id).context("parça yok")?;
            fixed.push(Placed::new(Kind::Part, put(&part.geometry, &p.transform))?);
        }
        Ok(Self { stock, edge: job.edge_clearance, gaps: Gaps::new(job, terms), fixed })
    }

    fn free(&self, parts: &[Moving], d: [f64; 2]) -> bool {
        parts.iter().all(|(part, t)| {
            Placed::new(Kind::Part, put(&part.geometry, &moved(t, d)))
                .is_ok_and(|p| inside_plate(&p, self.stock, self.edge) && self.fixed.iter().all(|f| clear(&p, f, &self.gaps)))
        })
    }

    /// Parçalar bırakıldıkları yere en yakın geçerli yere ne kadar kaydırılmalı? `snap` mm içindeki
    /// komşuya veya kenara dayanır; `reach` mm içinde yer yoksa `None`.
    pub fn settle(&self, parts: &[Moving], snap: f64, reach: f64) -> Option<[f64; 2]> {
        let mut at = [0.0; 2];
        if !self.free(parts, at) {
            let mut best = reach;
            let mut found = None;
            for i in 0..48 {
                let (sin, cos) = (f64::from(i) * TAU / 48.0).sin_cos();
                let to = |r: f64| [r * cos, r * sin];
                // Yakından uzağa; bulunan en iyi uzaklığın ötesine bakılmaz.
                let mut step = (reach / 64.0).max(0.25);
                let (mut bad, mut good) = (0.0, None);
                while bad + step < best {
                    if self.free(parts, to(bad + step)) {
                        good = Some(bad + step);
                        break;
                    }
                    bad += step;
                    step *= 1.15;
                }
                let Some(mut good) = good else { continue };
                while good - bad > 5e-4 {
                    let mid = (good + bad) / 2.0;
                    if self.free(parts, to(mid)) { good = mid } else { bad = mid }
                }
                best = good;
                found = Some(to(good));
            }
            at = found?;
        }
        if snap > 0.0 {
            for axis in [0, 1] {
                let go = |s: f64| {
                    let mut p = at;
                    p[axis] += s;
                    p
                };
                // Yakın olan yandaki komşuya dayan.
                let mut near: Option<f64> = None;
                for sign in [-1.0, 1.0] {
                    let limit = near.map_or(snap, f64::abs);
                    let steps = 8;
                    let Some(k) = (1..=steps).find(|k| !self.free(parts, go(sign * limit * f64::from(*k) / f64::from(steps)))) else { continue };
                    let (mut good, mut bad) = (limit * f64::from(k - 1) / f64::from(steps), limit * f64::from(k) / f64::from(steps));
                    while bad - good > 5e-4 {
                        let mid = (good + bad) / 2.0;
                        if self.free(parts, go(sign * mid)) { good = mid } else { bad = mid }
                    }
                    near = Some(sign * good);
                }
                at = go(near.unwrap_or(0.0));
            }
        }
        Some(at)
    }
}
