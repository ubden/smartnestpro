use std::f64::consts::TAU;

use acadrust::{
    CadDocument, DxfWriter,
    entities::{Circle, Ellipse, EntityType, Line, LwPolyline, LwVertex, Spline},
    tables::Layer as DxfLayer,
    types::{Color, DxfVersion, Vector2, Vector3},
};
use anyhow::{Context, Result};
use snp_geom::{Contour, Point, Segment};

use crate::{Layer, Options, SheetOut, clean, pieces, report::outline};

/// Plakalar arası boşluk (mm); tek dosyada yan yana dizilir.
const GAP: f64 = 100.0;

fn color(l: &Layer) -> Color {
    l.aci.map(Color::Index).unwrap_or_else(|| {
        let v = u32::from_str_radix(l.color.trim_start_matches('#'), 16).unwrap_or(0);
        // Siyah "otomatik" renktir: koyu zeminde beyaz görünür.
        if v == 0 { Color::Index(7) } else { Color::Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 } }
    })
}

fn round(s: &Segment) -> bool {
    matches!(s, Segment::Arc { radii, .. } if (radii[0] - radii[1]).abs() <= 1e-9 * radii[0].abs().max(1.0))
}

fn v(p: Point) -> Vector3 {
    Vector3::new(p[0], p[1], 0.0)
}

/// Bir çizgi: düz ve çember yayları tek çoklu çizgide; araya giren serbest eğriler kendi
/// türüyle. Hiçbir eğri yaklaşık yazılmaz.
fn exact(curve: &Contour, closed: bool) -> Vec<EntityType> {
    let simple = |s: &Segment| matches!(s, Segment::Line { .. }) || round(s);
    if let ([Segment::Arc { center, radii, sweep, .. }], true) = (&curve.segments[..], closed)
        && round(&curve.segments[0])
        && (sweep.abs() - TAU).abs() < 1e-9
    {
        return vec![EntityType::Circle(Circle::from_center_radius(v(*center), radii[0]))];
    }
    let mut out = Vec::new();
    let mut from = curve.start;
    let mut i = 0;
    let n = curve.segments.len();
    while i < n {
        let first = i;
        let start = from;
        if simple(&curve.segments[i]) {
            let mut vertices = Vec::new();
            while i < n && simple(&curve.segments[i]) {
                let s = &curve.segments[i];
                let bulge = if let Segment::Arc { sweep, .. } = s { *sweep } else { 0.0 };
                // Yarım çemberden büyük yay ikiye bölünür: tam çembere yakın kabarıklık taşar.
                if let (Segment::Arc { center, radii, rotation, start, sweep }, true) = (s, bulge.abs() > TAU / 2.0) {
                    let half = Segment::Arc { center: *center, radii: *radii, rotation: *rotation, start: *start, sweep: sweep / 2.0 };
                    vertices.push((from, bulge / 2.0));
                    vertices.push((half.end(), bulge / 2.0));
                } else {
                    vertices.push((from, bulge));
                }
                from = s.end();
                i += 1;
            }
            let whole = closed && first == 0 && i == n;
            if !whole {
                vertices.push((from, 0.0));
            }
            if vertices.len() == 2 && !whole && vertices[0].1 == 0.0 {
                out.push(EntityType::Line(Line::from_points(v(start), v(from))));
                continue;
            }
            let mut p = LwPolyline::new();
            p.vertices = vertices.into_iter().map(|(q, a)| LwVertex::with_bulge(Vector2::new(q[0], q[1]), (a / 4.0).tan())).collect();
            p.is_closed = whole;
            out.push(EntityType::LwPolyline(p));
        } else if let Segment::Arc { center, radii, rotation, start, sweep } = &curve.segments[i] {
            let (a, b) = if *sweep >= 0.0 { (*start, start + sweep) } else { (start + sweep, *start) };
            // Büyük eksen önce yazılır; oran 1'i geçemez.
            let (r, q, turn) = if radii[0] >= radii[1] { (radii[0], radii[1], 0.0) } else { (radii[1], radii[0], TAU / 4.0) };
            let (s, c) = (rotation + turn).sin_cos();
            let mut e = Ellipse::from_center_axes(v(*center), Vector3::new(r * c, r * s, 0.0), q / r);
            let full = (sweep.abs() - TAU).abs() < 1e-9;
            e.start_parameter = if full { 0.0 } else { (a - turn).rem_euclid(TAU) };
            e.end_parameter = if full { TAU } else { e.start_parameter + (b - a) };
            out.push(EntityType::Ellipse(e));
            from = curve.segments[i].end();
            i += 1;
        } else {
            // Art arda Bézier parçaları tek B-spline olur (iç düğümler üç katlı: birebir aynı eğri).
            let mut points = vec![from];
            while let Some(s) = curve.segments.get(i) {
                match s {
                    Segment::Cubic { controls, to } => points.extend([controls[0], controls[1], *to]),
                    Segment::Quad { control: c, to } => {
                        let third = |a: Point| [a[0] + 2.0 / 3.0 * (c[0] - a[0]), a[1] + 2.0 / 3.0 * (c[1] - a[1])];
                        points.extend([third(from), third(*to), *to]);
                    }
                    _ => break,
                }
                from = s.end();
                i += 1;
            }
            let spans = (points.len() - 1) / 3;
            let mut s = Spline::from_control_points(3, points.iter().map(|p| v(*p)).collect());
            s.knots = (0..=spans).flat_map(|k| vec![k as f64; if k == 0 || k == spans { 4 } else { 3 }]).collect();
            s.flags.planar = true;
            out.push(EntityType::Spline(s));
        }
    }
    out
}

/// Yaylar yay kalır, diğer eğriler `tolerance` içinde düz parçalara bölünür.
fn flattened(curve: &Contour, tolerance: f64) -> Contour {
    let mut out = Contour { start: curve.start, segments: vec![] };
    let mut from = curve.start;
    for s in &curve.segments {
        if matches!(s, Segment::Line { .. }) || round(s) {
            out.segments.push(s.clone());
        } else {
            let mut points = vec![];
            if s.flatten(from, tolerance, &mut points).is_err() {
                points = vec![s.end()];
            }
            out.segments.extend(points.into_iter().map(|to| Segment::Line { to }));
        }
        from = s.end();
    }
    out
}

/// Plaka sınırı ve kusurları: (katman, köşeler).
fn edges(sheet: &SheetOut, options: &Options) -> Vec<(Layer, Vec<Point>)> {
    if !options.sheet_outline {
        return vec![];
    }
    let edge = Layer { name: clean(&options.layers.sheet), color: "#808080".into(), aci: Some(8) };
    let bad = Layer { name: clean(&options.layers.defect), color: "#ff7f00".into(), aci: Some(30) };
    let defects = sheet.defects.iter().filter(|d| d.len() > 2).map(|d| (bad.clone(), d.clone()));
    std::iter::once((edge, outline(sheet))).chain(defects).collect()
}

/// AutoCAD 2000 (AC1015) metin DXF; istenirse R12. Birden çok plaka yan yana yazılır.
pub fn dxf(sheets: &[SheetOut], options: &Options) -> Result<Vec<u8>> {
    if options.r12 {
        return Ok(r12(sheets, options));
    }
    let mut doc = CadDocument::with_version(DxfVersion::AC1015);
    doc.header.insertion_units = 4;
    doc.header.measurement = 1;
    let mut known: Vec<String> = Vec::new();
    let mut add = |doc: &mut CadDocument, l: &Layer, mut e: EntityType| -> Result<()> {
        let c = color(l);
        if !known.contains(&l.name) {
            known.push(l.name.clone());
            doc.layers.add_or_replace(DxfLayer::with_color(l.name.clone(), c));
        }
        let common = e.common_mut();
        common.layer = l.name.clone();
        // Aynı katmanda birden çok renk olabilir; renk nesneye de yazılır.
        common.color = if options.original_layers { c } else { Color::ByLayer };
        doc.add_entity(e).context("DXF nesnesi eklenemedi")?;
        Ok(())
    };
    let mut x = 0.0;
    for sheet in sheets {
        for (layer, ring) in edges(sheet, options) {
            let mut p = LwPolyline::from_points(ring.iter().map(|q| Vector2::new(x + q[0], q[1])).collect());
            p.is_closed = true;
            add(&mut doc, &layer, EntityType::LwPolyline(p))?;
        }
        for piece in sheet.items.iter().flat_map(|i| pieces(i, options, [x, 0.0])) {
            let curve = options.polyline.map_or(piece.curve.clone(), |t| flattened(&piece.curve, t));
            for e in exact(&curve, piece.closed) {
                add(&mut doc, &piece.layer, e)?;
            }
        }
        x += sheet.width + GAP;
    }
    DxfWriter::new(&doc).write_to_vec().context("DXF yazılamadı")
}

/// R12 (AC1009): LINE, ARC, CIRCLE ve POLYLINE. Spline ve elips bu sürümde yoktur, yaylı/düz
/// çoklu çizgi olur. Katman adları bu sürümün izin verdiği harflere çevrilir.
fn r12(sheets: &[SheetOut], options: &Options) -> Vec<u8> {
    let name = |l: &Layer| -> String {
        let s: String =
            l.name.chars().flat_map(|c| plain(c).to_uppercase()).map(|c| if c.is_ascii_alphanumeric() || "$-_".contains(c) { c } else { '_' }).collect();
        s.chars().take(31).collect()
    };
    let mut layers: Vec<(String, u8)> = Vec::new();
    let mut body = String::new();
    let mut add = |l: &Layer, curve: &Contour, closed: bool| {
        let n = name(l);
        let c = l.aci.unwrap_or(7);
        if !layers.iter().any(|x| x.0 == n) {
            layers.push((n.clone(), c));
        }
        for e in exact(&flattened(curve, options.polyline.unwrap_or(0.005)), closed) {
            let head = |kind: &str| format!("0\n{kind}\n8\n{n}\n62\n{c}\n");
            match e {
                EntityType::Circle(c) => body += &format!("{}10\n{:.6}\n20\n{:.6}\n40\n{:.6}\n", head("CIRCLE"), c.center.x, c.center.y, c.radius),
                EntityType::Line(q) => body += &format!("{}10\n{:.6}\n20\n{:.6}\n11\n{:.6}\n21\n{:.6}\n", head("LINE"), q.start.x, q.start.y, q.end.x, q.end.y),
                EntityType::LwPolyline(p) => {
                    body += &format!("{}66\n1\n10\n0.0\n20\n0.0\n30\n0.0\n70\n{}\n", head("POLYLINE"), u8::from(p.is_closed));
                    for v in &p.vertices {
                        body += &format!("{}10\n{:.6}\n20\n{:.6}\n", head("VERTEX"), v.location.x, v.location.y);
                        if v.bulge != 0.0 {
                            body += &format!("42\n{:.9}\n", v.bulge);
                        }
                    }
                    body += &head("SEQEND");
                }
                _ => {}
            }
        }
    };
    let mut x = 0.0;
    for sheet in sheets {
        for (layer, ring) in edges(sheet, options) {
            let to = |q: &Point| [x + q[0], q[1]];
            let segments = ring[1..].iter().chain([&ring[0]]).map(|q| Segment::Line { to: to(q) }).collect();
            add(&layer, &Contour { start: to(&ring[0]), segments }, true);
        }
        for piece in sheet.items.iter().flat_map(|i| pieces(i, options, [x, 0.0])) {
            add(&piece.layer, &piece.curve, piece.closed);
        }
        x += sheet.width + GAP;
    }
    let table: String = layers.iter().map(|(n, c)| format!("0\nLAYER\n2\n{n}\n70\n0\n62\n{c}\n6\nCONTINUOUS\n")).collect();
    let high = sheets.iter().map(|s| s.height).fold(0.0, f64::max);
    // $INSUNITS R12'de yoktur; okuyanların çoğu yine de tanır ve ölçüyü milimetre sayar.
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n9\n$MEASUREMENT\n70\n1\n9\n$EXTMIN\n10\n0.0\n20\n0.0\n30\n0.0\n9\n$EXTMAX\n10\n{:.6}\n20\n{high:.6}\n30\n0.0\n0\nENDSEC\n\
         0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n1\n0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0\n0\nENDTAB\n\
         0\nTABLE\n2\nLAYER\n70\n{}\n{table}0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n",
        x - GAP,
        layers.len()
    )
    .into_bytes()
}

/// Türkçe harfin ASCII karşılığı.
fn plain(c: char) -> char {
    "çğıöşüÇĞİÖŞÜâîûÂÎÛ".chars().zip("cgiosuCGIOSUaiuAIU".chars()).find(|x| x.0 == c).map_or(c, |x| x.1)
}
