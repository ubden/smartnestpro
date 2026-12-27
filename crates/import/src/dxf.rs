use std::{collections::BTreeMap, f64::consts::TAU, io::Cursor};

use acadrust::{
    CadDocument, DxfReader,
    entities::EntityType as E,
    types::{Color, Vector3},
};
use anyhow::{Context, Result, ensure};
use snp_geom::{
    Affine, Contour, Path, Point, Segment, dist,
    nurbs::{Nurbs, through_points},
};

use crate::{MAX_PATHS, Raw, Styles, Text, Unit, UnitSource, Warning, placed};

/// Okuyucudan bağımsız tarama: model uzayındaki nesne sayısı ve ölçü sistemi ipucu.
/// Kütüphanenin sessizce atladığı nesneyi yakalar. İkili DXF'te sayı yoktur.
pub(crate) struct Scan {
    pub count: Option<usize>,
    pub measurement: Option<bool>,
}

fn scan(bytes: &[u8]) -> Scan {
    let mut out = Scan { count: None, measurement: None };
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return out;
    }
    let mut lines = bytes.split(|b| *b == b'\n').map(<[u8]>::trim_ascii);
    let (mut inside, mut section, mut measure, mut n, mut open) = (false, false, false, 0, false);
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        match code {
            b"0" => {
                n += usize::from(open);
                if inside && value == b"ENDSEC" {
                    out.count = Some(n);
                    return out;
                }
                open = inside && !matches!(value, b"VERTEX" | b"SEQEND" | b"ATTRIB");
                section = value == b"SECTION";
            }
            b"2" if section => {
                inside = value == b"ENTITIES";
                section = false;
            }
            b"9" => measure = value == b"$MEASUREMENT",
            b"70" if measure => {
                out.measurement = Some(value == b"1");
                measure = false;
            }
            b"67" if open && value == b"1" => open = false,
            _ => {}
        }
    }
    out.count = inside.then_some(n + usize::from(open));
    out
}

fn unit(code: i16, scan: &Scan) -> Unit {
    let mm = match code {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        4 => 1.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1_000_000.0,
        8 => 25.4e-6,
        9 => 0.0254,
        10 => 914.4,
        13 => 0.001,
        14 => 100.0,
        15 => 10_000.0,
        16 => 100_000.0,
        _ => {
            return match scan.measurement {
                Some(metric) => Unit { mm: if metric { 1.0 } else { 25.4 }, source: UnitSource::Hint },
                None => Unit { mm: 1.0, source: UnitSource::Assumed },
            };
        }
    };
    Unit { mm, source: UnitSource::File }
}

pub fn read(bytes: &[u8]) -> Result<Raw> {
    let scan = scan(bytes);
    let mut warnings = Vec::new();
    let open = || DxfReader::from_reader(Cursor::new(bytes.to_vec())).context("DXF açılamadı");
    let doc = match open()?.read() {
        Ok(d) => d,
        Err(e) => {
            warnings.push(Warning::new("recovered", e.to_string().chars().take(160).collect::<String>()));
            open()?.recover().context("DXF bozuk, kurtarılamadı")?.document
        }
    };
    convert(&doc, &scan, warnings)
}

/// DXF ve DWG'nin ortak yolu: belgeden eğrilere.
pub(crate) fn convert(doc: &CadDocument, scan: &Scan, mut warnings: Vec<Warning>) -> Result<Raw> {
    let mut model: Vec<&E> = doc.model_space_entities().collect();
    if model.is_empty() {
        // Bazı eski dosyalarda model uzayının adı farklıdır: hiçbir INSERT'in
        // kullanmadığı, düzeni olan en kalabalık blok alınır.
        let used: Vec<String> = doc.entities().filter_map(|e| if let E::Insert(i) = e { Some(i.block_name.to_lowercase()) } else { None }).collect();
        let best = doc
            .block_records
            .iter()
            .filter(|b| b.name.starts_with('*') && !b.name.to_lowercase().starts_with("*paper"))
            .filter(|b| !used.contains(&b.name.to_lowercase()))
            .max_by_key(|b| b.entity_handles.len());
        if let Some(b) = best.filter(|b| !b.entity_handles.is_empty()) {
            warnings.push(Warning::new("model_space_guessed", &b.name));
            model = doc.entities_in_block(&b.name).collect();
        }
    }
    if let Some(n) = scan.count
        && n != model.len()
    {
        warnings.push(Warning::new("count_mismatch", format!("{} / {n}", model.len())));
    }
    let mut out = Reader { doc, styles: Styles::default(), paths: vec![], texts: vec![], skipped: BTreeMap::new(), budget: MAX_PATHS, empty: 0, loose: 0 };
    let root = Inherit { layer: "0".into(), color: Color::Index(7) };
    for e in model {
        out.entity(e, &Affine::IDENTITY, &root, 0)?;
    }
    if out.empty > 0 {
        warnings.push(Warning::new("zero_length", out.empty));
    }
    if out.loose > 0 {
        warnings.push(Warning::new("spline_guess", out.loose));
    }
    Ok(Raw { paths: out.paths, styles: out.styles.0, unit: unit(doc.header.insertion_units, scan), texts: out.texts, skipped: out.skipped, warnings })
}

#[derive(Clone)]
struct Inherit {
    layer: String,
    color: Color,
}

/// MTEXT biçim kodlarını (`{\fArial;…}`, `\H2x;`, `\P`) atar, ilk satırı bırakır.
fn plain(value: &str) -> String {
    let mut out = String::new();
    let mut it = value.chars();
    while let Some(c) = it.next() {
        match c {
            '{' | '}' => {}
            '\\' => match it.next() {
                Some(e @ ('\\' | '{' | '}')) => out.push(e),
                Some('P' | 'N' | 'X') => break,
                Some('~') => out.push(' '),
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k') | None => {}
                Some(_) => drop(it.by_ref().find(|c| *c == ';')),
            },
            c => out.push(c),
        }
    }
    out
}

struct Reader<'a> {
    doc: &'a CadDocument,
    styles: Styles,
    paths: Vec<Path>,
    texts: Vec<Text>,
    skipped: BTreeMap<String, usize>,
    budget: usize,
    empty: usize,
    loose: usize,
}

/// Geçiş noktalarından en çok bu kadar (çizim birimi) ayrılan eğri yeniden kurulabilir.
const LOOSE: f64 = 1e-3;

fn xy(v: Vector3) -> Point {
    [v.x, v.y]
}

/// Nesne koordinatlarından dünyaya (DXF "arbitrary axis"), XY düzlemine izdüşümle.
/// `z`: nesnenin kendi düzlemindeki yüksekliği; eğik düzlemde konumu kaydırır.
fn ocs(n: Vector3, z: f64) -> Affine {
    let l = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
    if l < 1e-12 || (n.x.abs() < 1e-12 && n.y.abs() < 1e-12 && n.z > 0.0) {
        return Affine::IDENTITY;
    }
    let n = [n.x / l, n.y / l, n.z / l];
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let near_z = n[0].abs() < 1.0 / 64.0 && n[1].abs() < 1.0 / 64.0;
    let ax = cross(if near_z { [0., 1., 0.] } else { [0., 0., 1.] }, n);
    let k = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
    let ax = ax.map(|v| v / k);
    let ay = cross(n, ax);
    Affine { m: [[ax[0], ay[0]], [ax[1], ay[1]]], t: [n[0] * z, n[1] * z] }
}

fn bulge(from: Point, to: Point, b: f64) -> Segment {
    let d = dist(from, to);
    if b.abs() < 1e-9 || d == 0.0 {
        return Segment::Line { to };
    }
    let sweep = 4.0 * b.atan();
    // Merkez, kirişin ortasından kirişe dik yönde.
    let h = (1.0 - b * b) / (4.0 * b);
    let center = [(from[0] + to[0]) / 2.0 - (to[1] - from[1]) * h, (from[1] + to[1]) / 2.0 + (to[0] - from[0]) * h];
    let r = dist(center, from);
    let start = (from[1] - center[1]).atan2(from[0] - center[0]);
    Segment::Arc { center, radii: [r, r], rotation: 0.0, start, sweep }
}

fn polyline(v: &[(Point, f64)], closed: bool) -> Option<(Contour, bool)> {
    if v.len() < 2 {
        return None;
    }
    let n = if closed { v.len() } else { v.len() - 1 };
    let segments =
        (0..n).map(|i| (v[i], v[(i + 1) % v.len()].0)).filter(|((p, _), q)| dist(*p, *q) > 0.0).map(|((p, b), q)| bulge(p, q, b)).collect::<Vec<_>>();
    (!segments.is_empty()).then(|| (Contour { start: v[0].0, segments }, closed))
}

impl Reader<'_> {
    fn style(&mut self, e: &E, inherit: &Inherit) -> (usize, Inherit) {
        let c = e.common();
        let layer = if c.layer == "0" || c.layer.is_empty() { inherit.layer.clone() } else { c.layer.clone() };
        let table = self.doc.layers.get(&layer);
        let color = match c.color {
            Color::ByBlock => inherit.color,
            Color::ByLayer | Color::None => table.map_or(Color::Index(7), |l| l.color),
            x => x,
        };
        let aci = color.index().filter(|i| (1..=255).contains(i)).map(|i| i as u8);
        let hex = match (aci, color.rgb()) {
            (Some(7), _) | (_, None) => "#000000".into(),
            (_, Some((r, g, b))) => format!("#{r:02x}{g:02x}{b:02x}"),
        };
        let hidden = table.is_some_and(|l| !l.is_visible());
        let own = Inherit { layer: layer.clone(), color };
        // INSERT'in kendisi çizgi değildir; stil sayacını artırmaz.
        if matches!(e, E::Insert(_)) {
            return (0, own);
        }
        (self.styles.id(&layer, hex, aci, hidden), own)
    }

    fn entity(&mut self, e: &E, xf: &Affine, inherit: &Inherit, depth: usize) -> Result<()> {
        if e.common().invisible {
            return Ok(());
        }
        let circle = |c: Vector3, r: f64, start: f64, sweep: f64| {
            let c = xy(c);
            let arc = Segment::Arc { center: c, radii: [r, r], rotation: 0.0, start, sweep };
            Contour { start: [c[0] + r * start.cos(), c[1] + r * start.sin()], segments: vec![arc] }
        };
        let curve: Option<(Contour, bool)> = match e {
            E::Line(l) => {
                let (a, b) = (xy(l.start), xy(l.end));
                (dist(a, b) > 0.0).then(|| (Contour { start: a, segments: vec![Segment::Line { to: b }] }, false))
            }
            E::Circle(c) => (c.radius > 0.0).then(|| (circle(c.center, c.radius, 0.0, TAU), true)),
            E::Arc(a) => {
                let s = (a.end_angle - a.start_angle).rem_euclid(TAU);
                let full = !(1e-9..=TAU - 1e-9).contains(&s);
                (a.radius > 0.0).then(|| (circle(a.center, a.radius, a.start_angle, if full { TAU } else { s }), full))
            }
            E::Ellipse(el) => {
                let (u, n) = (el.major_axis, el.normal);
                let k = el.minor_axis_ratio / (n.x * n.x + n.y * n.y + n.z * n.z).sqrt().max(1e-12);
                let minor = [(n.y * u.z - n.z * u.y) * k, (n.z * u.x - n.x * u.z) * k];
                let s = (el.end_parameter - el.start_parameter).rem_euclid(TAU);
                let full = !(1e-9..=TAU - 1e-9).contains(&s);
                let sweep = if full { TAU } else { s };
                if n.x.abs() < 1e-9 && n.y.abs() < 1e-9 {
                    // Düzlemde: tam elips yayı. Ters normal yalnız yönü çevirir.
                    let r = u.x.hypot(u.y);
                    let sign = if n.z < 0.0 { -1.0 } else { 1.0 };
                    let start = sign * el.start_parameter;
                    let (rs, rc) = (u.y / r.max(1e-300), u.x / r.max(1e-300));
                    let radii = [r, r * el.minor_axis_ratio.abs()];
                    let (x, y) = (radii[0] * start.cos(), radii[1] * start.sin());
                    let c = xy(el.center);
                    let arc = Segment::Arc { center: c, radii, rotation: rs.atan2(rc), start, sweep: sign * sweep };
                    (r > 0.0).then(|| (Contour { start: [c[0] + rc * x - rs * y, c[1] + rs * x + rc * y], segments: vec![arc] }, full))
                } else {
                    let plane = Affine { m: [[u.x, minor[0]], [u.y, minor[1]]], t: xy(el.center) };
                    let unit = circle(Vector3::new(0.0, 0.0, 0.0), 1.0, el.start_parameter, sweep);
                    Some((placed(&Path::new(0, unit, full), &plane).curve, full))
                }
            }
            E::LwPolyline(p) => polyline(&p.vertices.iter().map(|v| ([v.location.x, v.location.y], v.bulge)).collect::<Vec<_>>(), p.is_closed),
            E::Polyline2D(p) => polyline(
                // Eğri uydurulmuş çizgide çerçeve noktaları (16) çizilmez.
                &p.vertices.iter().filter(|v| v.flags.bits() & 16 == 0).map(|v| (xy(v.location), v.bulge)).collect::<Vec<_>>(),
                p.flags.is_closed(),
            ),
            E::Polyline(p) => polyline(&p.vertices.iter().map(|v| (xy(v.location), 0.0)).collect::<Vec<_>>(), p.flags.is_closed()),
            E::Polyline3D(p) => polyline(&p.vertices.iter().map(|v| (xy(v.position), 0.0)).collect::<Vec<_>>(), p.is_closed()),
            E::Spline(s) => {
                let n = Nurbs {
                    degree: s.degree.max(0) as usize,
                    knots: s.knots.clone(),
                    points: s.control_points.iter().map(|p| xy(*p)).collect(),
                    weights: if s.flags.rational || s.weights.len() == s.control_points.len() { s.weights.clone() } else { vec![] },
                };
                let tangent = |t: Vector3| Some(xy(t));
                let curve = n.to_contour().or_else(|| {
                    let p: Vec<Point> = s.fit_points.iter().map(|p| xy(*p)).collect();
                    let power = [1.0, 0.5, 0.0].get(s.knot_parameterization as usize).copied().unwrap_or(1.0);
                    self.loose += usize::from(p.len() > 2 && s.fit_tolerance > LOOSE);
                    through_points(&p, [tangent(s.begin_tangent), tangent(s.end_tangent)], power, s.flags.closed)
                });
                if curve.is_none() {
                    *self.skipped.entry("SPLINE".into()).or_default() += 1;
                }
                curve.map(|c| {
                    let end = c.segments.last().map_or(c.start, Segment::end);
                    let closed = dist(c.start, end) < 1e-9;
                    (c, closed)
                })
            }
            E::Insert(i) => {
                ensure!(depth < 32, "bloklar 32 düzeyden derin iç içe");
                let own = self.style(e, inherit).1;
                let Some(block) = self.doc.block_records.get(&i.block_name) else {
                    *self.skipped.entry("INSERT".into()).or_default() += 1;
                    return Ok(());
                };
                let (s, c) = i.rotation.sin_cos();
                let base = xy(block.base_point);
                let members: Vec<E> = self.doc.entities_in_block(&i.block_name).cloned().collect();
                for row in 0..i.row_count.max(1) {
                    for col in 0..i.column_count.max(1) {
                        let (dx, dy) = (f64::from(col) * i.column_spacing, f64::from(row) * i.row_spacing);
                        let m = [[c * i.x_scale(), -s * i.y_scale()], [s * i.x_scale(), c * i.y_scale()]];
                        let at = [i.insert_point.x + c * dx - s * dy, i.insert_point.y + s * dx + c * dy];
                        let t = [at[0] - m[0][0] * base[0] - m[0][1] * base[1], at[1] - m[1][0] * base[0] - m[1][1] * base[1]];
                        let place = Affine { m, t }.then(ocs(i.normal, i.insert_point.z)).then(*xf);
                        for member in &members {
                            self.entity(member, &place, &own, depth + 1)?;
                        }
                    }
                }
                return Ok(());
            }
            E::Text(t) => {
                self.texts.push(Text { value: t.value.clone(), at: xf.apply(xy(t.insertion_point)) });
                *self.skipped.entry("TEXT".into()).or_default() += 1;
                None
            }
            E::MText(t) => {
                self.texts.push(Text { value: plain(&t.value), at: xf.apply(xy(t.insertion_point)) });
                *self.skipped.entry("MTEXT".into()).or_default() += 1;
                None
            }
            E::Block(_) | E::BlockEnd(_) | E::Seqend(_) | E::AttributeDefinition(_) | E::Viewport(_) => None,
            other => {
                *self.skipped.entry(other.as_entity().entity_type().to_string()).or_default() += 1;
                None
            }
        };
        let Some((curve, closed)) = curve else {
            // Boyu sıfır olan nesne çizilemez ama sessizce de düşmez.
            let empty =
                matches!(e, E::Line(_) | E::Circle(_) | E::Arc(_) | E::Ellipse(_) | E::LwPolyline(_) | E::Polyline2D(_) | E::Polyline(_) | E::Polyline3D(_));
            self.empty += usize::from(empty);
            return Ok(());
        };
        self.budget = self.budget.checked_sub(1).context("çizim bir milyondan fazla nesneye açılıyor")?;
        let plane = match e {
            E::Circle(x) => ocs(x.normal, x.center.z),
            E::Arc(x) => ocs(x.normal, x.center.z),
            E::LwPolyline(x) => ocs(x.normal, x.elevation),
            E::Polyline2D(x) => ocs(x.normal, x.elevation),
            _ => Affine::IDENTITY,
        };
        let style = self.style(e, inherit).0;
        self.paths.push(placed(&Path::new(style, curve, closed), &plane.then(*xf)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mtext_kodlari_atilir() {
        assert_eq!(super::plain(r"{\fArial|b0|i0;\H2.5x;KAPAK,4}\Pikinci satır"), "KAPAK,4");
        assert_eq!(super::plain(r"A\~B \\ \{1\}"), r"A B \ {1}");
    }
}
