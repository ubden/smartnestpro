//! Kumaş topu ve rulo: motorlar plakayı aşağıdan yukarı doldurur, topun açık ucu ise x yönündedir.
//! İş çeyrek tur çevrilip çözülür, sonuç geri çevrilir.
use std::{collections::HashMap, f64::consts::FRAC_PI_2};

use anyhow::Result;

use crate::{
    Job, Layout, Margins, Polygon, RigidTransform, Rotations, SolveOptions, Stock, Terms,
    terms::{Open, Zone},
};

/// (x, y) → (H − y, x)
fn point(p: [f64; 2], height: f64) -> [f64; 2] {
    [height - p[1], p[0]]
}

fn polygon(g: &Polygon, height: f64) -> Polygon {
    let ring = |r: &Vec<[f64; 2]>| r.iter().map(|p| point(*p, height)).collect();
    Polygon { outer: ring(&g.outer), holes: g.holes.iter().map(ring).collect() }
}

fn forward(t: &RigidTransform, height: f64) -> RigidTransform {
    RigidTransform { translation: point(t.translation, height), rotation_radians: t.rotation_radians + FRAC_PI_2, ..*t }
}

fn back(t: &RigidTransform, height: f64) -> RigidTransform {
    let [x, y] = t.translation;
    RigidTransform { translation: [y, height - x], rotation_radians: t.rotation_radians - FRAC_PI_2, ..*t }
}

fn rotations(r: &Rotations) -> Rotations {
    let list = |d: Vec<f64>| Rotations::List { degrees: d.into_iter().map(|a| (a + 90.0).rem_euclid(360.0)).collect() };
    match r {
        Rotations::Free => Rotations::Free,
        Rotations::Step { degrees } if (90.0 / degrees).fract() == 0.0 => r.clone(),
        Rotations::Step { degrees } => list((0..).map(|k| f64::from(k) * degrees).take_while(|a| *a < 360.0 - 1e-9).collect()),
        Rotations::List { degrees } => list(degrees.clone()),
    }
}

/// Dönmüş işi çözen motor.
type Solver<'a> = &'a mut dyn FnMut(&Job, &Terms, SolveOptions, &mut dyn FnMut(Layout)) -> Result<()>;

pub fn solve(job: &Job, terms: &Terms, options: SolveOptions, run: Solver, found: &mut dyn FnMut(Layout)) -> Result<()> {
    let height: HashMap<&str, f64> = job.stocks.iter().map(|s| (s.id.as_str(), s.height)).collect();
    let stocks = job
        .stocks
        .iter()
        .map(|s| Stock {
            width: s.height,
            height: s.width,
            margins: Margins { left: s.margins.top, right: s.margins.bottom, bottom: s.margins.left, top: s.margins.right },
            outline: s.outline.iter().map(|g| polygon(g, s.height)).collect(),
            defects: s.defects.iter().map(|g| polygon(g, s.height)).collect(),
            ..s.clone()
        })
        .collect();
    let parts = job.parts.iter().map(|p| crate::Part { rotations: rotations(&p.rotations), ..p.clone() }).collect();
    let own = Job { stocks, parts, ..job.clone() };
    let of = |stock: &str| height.get(stock).copied().unwrap_or(0.0);
    let zones = |(id, z): (&String, &Vec<Zone>)| {
        let z = z.iter().map(|z| Zone { grade: z.grade, shape: polygon(&z.shape, of(id)) }).collect();
        (id.clone(), z)
    };
    let open = |o: &Open| {
        let h = of(&o.sheet.stock_id);
        let placements = o.placements.iter().map(|p| crate::Placement { transform: forward(&p.transform, h), ..p.clone() }).collect();
        Open { sheet: o.sheet.clone(), placements }
    };
    let turned = Terms { long: false, zones: terms.zones.iter().map(zones).collect(), open: terms.open.iter().map(open).collect(), ..terms.clone() };
    run(&own, &turned, options, &mut |mut l| {
        let on: HashMap<String, f64> = l.sheets.iter().map(|s| (s.id.clone(), of(&s.stock_id))).collect();
        for p in &mut l.placements {
            p.transform = back(&p.transform, on.get(&p.sheet_id).copied().unwrap_or(0.0));
        }
        found(l);
    })
}
