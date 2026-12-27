use std::fmt::Write;

use snp_geom::{Affine, Contour, Segment};

use crate::{Options, Piece, SheetOut, clean, pieces, report::outline};

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Mikron altı basamaklar yazılır; sondaki sıfırlar yazılmaz.
pub(crate) fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

pub(crate) fn d(curve: &Contour, closed: bool) -> String {
    let p = |q: [f64; 2]| format!("{} {}", num(q[0]), num(q[1]));
    let mut out = format!("M{}", p(curve.start));
    let mut from = curve.start;
    for s in &curve.segments {
        match s {
            Segment::Line { to } => write!(out, "L{}", p(*to)),
            Segment::Quad { control, to } => write!(out, "Q{} {}", p(*control), p(*to)),
            Segment::Cubic { controls, to } => write!(out, "C{} {} {}", p(controls[0]), p(controls[1]), p(*to)),
            Segment::Arc { radii, rotation, start, sweep, center } => {
                // Yarım çembere yakın yayda uçlardaki yuvarlama merkezi kaydırır: çeyreklere bölünür.
                let n = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0);
                (1..=n as usize).try_for_each(|i| {
                    let part = Segment::Arc { center: *center, radii: *radii, rotation: *rotation, start: *start, sweep: sweep * i as f64 / n };
                    write!(out, "A{} {} {} 0 {} {}", num(radii[0]), num(radii[1]), num(rotation.to_degrees()), u8::from(*sweep > 0.0), p(part.end()))
                })
            }
        }
        .expect("String'e yazılır");
        from = s.end();
    }
    if closed && snp_geom::dist(from, curve.start) < 0.01 {
        out.push('Z');
    }
    out
}

/// Bir plaka, gerçek ölçüsünde (milimetre).
pub fn svg(sheet: &SheetOut, options: &Options) -> String {
    let (w, h) = (num(sheet.width), num(sheet.height));
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\" fill=\"none\" stroke-width=\"0.1\">\n<title>{}</title>\n",
        esc(&sheet.name)
    );
    if options.sheet_outline {
        let ring = |points: &[[f64; 2]]| points.iter().map(|p| format!("{},{}", num(p[0]), num(sheet.height - p[1]))).collect::<Vec<_>>().join(" ");
        let _ = writeln!(out, "<g id=\"{}\" stroke=\"#808080\"><polygon points=\"{}\"/></g>", esc(&clean(&options.layers.sheet)), ring(&outline(sheet)));
        if !sheet.defects.is_empty() {
            let all: String = sheet.defects.iter().map(|d| format!("<polygon points=\"{}\"/>", ring(d))).collect();
            let _ = writeln!(out, "<g id=\"{}\" stroke=\"#ff7f00\">{all}</g>", esc(&clean(&options.layers.defect)));
        }
    }
    // SVG'de y aşağı bakar.
    let flip = Affine { m: [[1.0, 0.0], [0.0, -1.0]], t: [0.0, sheet.height] };
    for item in &sheet.items {
        let _ = write!(out, "<g><title>{}</title>", esc(item.name));
        for Piece { layer, curve, closed, .. } in pieces(item, options, [0.0, 0.0]) {
            let _ = write!(out, "<path class=\"{}\" stroke=\"{}\" d=\"{}\"/>", esc(&layer.name), layer.color, d(&curve.transformed(&flip), closed));
        }
        out.push_str("</g>\n");
    }
    out + "</svg>\n"
}
