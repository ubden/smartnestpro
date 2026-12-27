//! Testlerin ortak plakaları.
#![allow(dead_code)]
use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;

use snp_cam::{Kind, Process, Program, Rules, Tech, suggested};
use snp_export::{Item, SheetOut};
use snp_geom::{Contour, Path, Point, RigidTransform, Segment, parts::Shape};
use snp_import::Op;

pub fn poly(p: &[Point]) -> Path {
    let segments = p[1..].iter().chain(&p[..1]).map(|to| Segment::Line { to: *to }).collect();
    Path::new(0, Contour { start: p[0], segments }, true)
}

pub fn circle(c: Point, r: f64) -> Path {
    let arc = Segment::Arc { center: c, radii: [r, r], rotation: 0.0, start: 0.0, sweep: TAU };
    Path::new(0, Contour { start: [c[0] + r, c[1]], segments: vec![arc] }, true)
}

pub fn ellipse(c: Point, a: f64, b: f64) -> Path {
    let arc = Segment::Arc { center: c, radii: [a, b], rotation: 0.0, start: 0.0, sweep: TAU };
    Path::new(0, Contour { start: [c[0] + a, c[1]], segments: vec![arc] }, true)
}

/// Köşeleri yuvarlatılmış dikdörtgen.
pub fn round(w: f64, h: f64, r: f64) -> Path {
    let arc = |c: Point, start: f64| Segment::Arc { center: c, radii: [r, r], rotation: 0.0, start, sweep: PI / 2.0 };
    let segments = vec![
        Segment::Line { to: [w - r, 0.0] },
        arc([w - r, r], -PI / 2.0),
        Segment::Line { to: [w, h - r] },
        arc([w - r, h - r], 0.0),
        Segment::Line { to: [r, h] },
        arc([r, h - r], PI / 2.0),
        Segment::Line { to: [0.0, r] },
        arc([r, r], PI),
    ];
    Path::new(0, Contour { start: [r, 0.0], segments }, true)
}

pub fn shape(outer: Path, holes: Vec<Path>) -> Shape {
    let b = outer.bounds();
    Shape { size: [b[2] - b[0], b[3] - b[1]], area: 0.0, outer, holes, lines: vec![] }
}

pub fn rect(w: f64, h: f64, holes: Vec<Path>) -> Shape {
    shape(poly(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]), holes)
}

pub fn at(x: f64, y: f64, deg: f64, mirrored: bool) -> RigidTransform {
    RigidTransform { translation: [x, y], rotation_radians: deg.to_radians(), mirrored }
}

/// Stil 0 kesim, 1 markalama.
pub const OPS: [Op; 2] = [Op::Cut, Op::Mark];

pub fn sheet(size: Point, items: &[(&'static Shape, RigidTransform)]) -> SheetOut<'static> {
    let item = |(shape, at): &(&'static Shape, RigidTransform)| Item { name: "p", shape, styles: &[], ops: &OPS, at: *at, row: 0, bands: [false; 4] };
    SheetOut { name: "1".into(), width: size[0], height: size[1], items: items.iter().map(item).collect(), ..Default::default() }
}

pub fn keep(s: Shape) -> &'static Shape {
    Box::leak(Box::new(s))
}

pub fn tech(p: Process, thickness: f64) -> Tech {
    let s = suggested(p, thickness);
    Tech {
        process: p,
        material: "S235JR".into(),
        thickness,
        kerf: s.kerf,
        lead: s.lead,
        speed: 3000.0,
        mark: 6000.0,
        pierce: 0.5,
        number: 0,
        pierce_height: 0.0,
        cut_height: 0.0,
        power: 100.0,
        mark_power: 20.0,
        volts: 0.0,
        amps: 0.0,
    }
}

pub fn make(sheet: &SheetOut, rules: &Rules, tech: &Tech) -> Program {
    let p = snp_cam::plan(sheet, rules, tech);
    draw(sheet, &p);
    p
}

/// `SNP_YOL` klasörüne yolun resmini yazar.
pub fn draw(sheet: &SheetOut, p: &Program) {
    let Ok(dir) = std::env::var("SNP_YOL") else { return };
    let (w, h) = (sheet.width, sheet.height);
    let m = 12.0;
    let mut s = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{} {} {} {}'><rect x='{}' y='{}' width='{}' height='{}' fill='white'/><rect width='{w}' height='{h}' fill='#eee'/>",
        -m,
        -m,
        w + 2.0 * m,
        h + 2.0 * m,
        -m,
        -m,
        w + 2.0 * m,
        h + 2.0 * m
    );
    let y = |q: Point| format!("{:.3},{:.3} ", q[0], h - q[1]);
    for i in &sheet.items {
        let a = snp_geom::Affine::placement(&i.at);
        let mut d = String::new();
        for r in std::iter::once(&i.shape.outer).chain(&i.shape.holes) {
            let q: String = r.flatten(0.05).iter().map(|q| y(a.apply(*q))).collect();
            let _ = write!(d, "M{q}Z ");
        }
        let _ = write!(s, "<path d='{d}' fill='#bcd' fill-rule='evenodd'/>");
    }
    let mut from = [0.0, 0.0];
    for (n, x) in p.steps.iter().enumerate() {
        let idle: String = std::iter::once(&from).chain(&x.via).chain([&x.start]).map(|q| y(*q)).collect();
        let _ = write!(s, "<polyline points='{idle}' fill='none' stroke='#999' stroke-width='.4' stroke-dasharray='2 1.5'/>");
        let color = match x.kind {
            Kind::Mark => "#06c",
            Kind::Inner => "#c60",
            Kind::Outer => "#c00",
            Kind::Common => "#a0a",
            Kind::Offcut => "#080",
            Kind::Skeleton => "#555",
        };
        let q: String = x.track().points(0.01).iter().map(|q| y(*q)).collect();
        let _ = write!(
            s,
            "<polyline points='{q}' fill='none' stroke='{color}' stroke-opacity='.75' stroke-width='{:.3}' stroke-linecap='round' stroke-linejoin='round'/>",
            p.kerf.max(0.3)
        );
        let _ = write!(
            s,
            "<circle cx='{:.3}' cy='{:.3}' r='{:.2}' fill='#000'/><text x='{:.3}' y='{:.3}' font-size='5'>{}</text>",
            x.start[0],
            h - x.start[1],
            (p.kerf * 0.7).max(0.7),
            x.start[0] + 1.5,
            h - x.start[1],
            n + 1
        );
        from = x.end();
    }
    s += "</svg>";
    let name = std::thread::current().name().unwrap_or("yol").replace("::", "-");
    let mut k = 1;
    while std::path::Path::new(&dir).join(format!("{name}-{k}.svg")).exists() {
        k += 1;
    }
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{k}.svg")), s).unwrap();
}
