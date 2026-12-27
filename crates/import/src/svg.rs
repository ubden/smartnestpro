//! SVG yolları ve şekilleri, dönüşümler, `use`, iç içe `svg`, basit CSS. Y ekseni yukarı çevrilir.
use std::{
    collections::{BTreeMap, HashMap},
    f64::consts::TAU,
    str::FromStr,
};

use anyhow::{Context, Result, bail, ensure};
use roxmltree::{Document, Node};
use snp_geom::{Affine, Contour, Path, Point, Segment, dist};
use svgtypes::{Length, LengthUnit, PathParser, PathSegment as S, PointsParser, ViewBox};

use crate::{MAX_PATHS, Raw, Styles, Text, Unit, UnitSource, Warning, placed};

fn decode(bytes: &[u8]) -> Result<String> {
    if let Some((enc, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        return Ok(enc.decode_without_bom_handling(&bytes[skip..]).0.into_owned());
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_owned());
    }
    // `encoding="windows-1254"` gibi bildirim.
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).into_owned();
    let label = head.split("encoding=").nth(1).and_then(|s| s[1..].split(['"', '\'']).next()).unwrap_or("windows-1254");
    let enc = encoding_rs::Encoding::for_label(label.as_bytes()).context("bilinmeyen karakter kodlaması")?;
    Ok(enc.decode(bytes).0.into_owned())
}

/// CSS uzunluğunun piksel karşılığı.
fn px(l: Length, percent_of: f64) -> f64 {
    let k = match l.unit {
        LengthUnit::None | LengthUnit::Px => 1.0,
        LengthUnit::In => 96.0,
        LengthUnit::Cm => 96.0 / 2.54,
        LengthUnit::Mm => 96.0 / 25.4,
        LengthUnit::Pt => 96.0 / 72.0,
        LengthUnit::Pc => 16.0,
        LengthUnit::Em => 16.0,
        LengthUnit::Ex => 8.0,
        LengthUnit::Percent => percent_of / 100.0,
    };
    l.number * k
}

fn length(n: Node, name: &str) -> Option<Length> {
    n.attribute(name).and_then(|v| Length::from_str(v.trim()).ok())
}

/// `<style>` içindeki basit kurallar: (seçici, bildirimler).
fn css(doc: &Document) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for n in doc.descendants().filter(|n| n.has_tag_name("style") || n.tag_name().name() == "style") {
        let mut text: String = n.children().filter_map(|c| c.text()).collect();
        while let Some(a) = text.find("/*") {
            let b = text[a..].find("*/").map_or(text.len(), |b| a + b + 2);
            text.replace_range(a..b, " ");
        }
        for rule in text.split('}') {
            if let Some((sel, body)) = rule.split_once('{') {
                out.extend(sel.split(',').map(|s| (s.trim().to_owned(), body.to_owned())));
            }
        }
    }
    out
}

fn declared<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    body.split(';').filter_map(|d| d.split_once(':')).rfind(|(k, _)| k.trim() == name).map(|(_, v)| v.trim().trim_end_matches("!important").trim())
}

#[derive(Clone)]
struct Look {
    stroke: Option<String>,
    fill: Option<String>,
    color: String,
    layer: String,
    hidden: bool,
}

struct Reader<'a, 'i> {
    ids: HashMap<&'a str, Node<'a, 'i>>,
    rules: Vec<(String, String)>,
    styles: Styles,
    paths: Vec<Path>,
    texts: Vec<Text>,
    skipped: BTreeMap<String, usize>,
}

pub fn read(bytes: &[u8]) -> Result<Raw> {
    let text = decode(bytes)?;
    let options = roxmltree::ParsingOptions { allow_dtd: true, nodes_limit: 5_000_000, ..Default::default() };
    let doc = Document::parse_with_options(&text, options).context("SVG açılamadı")?;
    let root = doc.root_element();
    ensure!(root.tag_name().name() == "svg", "SVG kök öğesi yok");
    let head: String = text.chars().take(2000).collect();
    let illustrator = head.contains("Adobe Illustrator");
    let view = root.attribute("viewBox").and_then(|v| ViewBox::from_str(v).ok()).filter(|v| v.w > 0.0 && v.h > 0.0);
    let (w, h) = (length(root, "width"), length(root, "height"));
    let absolute = |l: &Option<Length>| l.is_some_and(|l| matches!(l.unit, LengthUnit::In | LengthUnit::Cm | LengthUnit::Mm | LengthUnit::Pt | LengthUnit::Pc));
    let source = if absolute(&w) || absolute(&h) {
        UnitSource::File
    } else if illustrator {
        UnitSource::Hint
    } else {
        UnitSource::Assumed
    };
    // Piksel 1/96 inçtir; eski Illustrator dosyalarında 1/72 inç.
    let mm = 25.4 / if source == UnitSource::Hint { 72.0 } else { 96.0 };
    let real = |l: Option<Length>| l.filter(|l| l.unit != LengthUnit::Percent && l.number > 0.0).map(|l| px(l, 0.0));
    let k = match (view, real(w), real(h)) {
        (Some(v), Some(w), Some(h)) => (w / v.w).min(h / v.h),
        (Some(v), Some(w), None) => w / v.w,
        (Some(v), None, Some(h)) => h / v.h,
        _ => 1.0,
    };
    let mut r = Reader {
        ids: doc.descendants().filter_map(|n| n.attribute("id").map(|i| (i, n))).collect(),
        rules: css(&doc),
        styles: Styles::default(),
        paths: vec![],
        texts: vec![],
        skipped: BTreeMap::new(),
    };
    let flip = Affine { m: [[k, 0.0], [0.0, -k]], ..Affine::IDENTITY };
    let look = Look { stroke: None, fill: None, color: "#000000".into(), layer: String::new(), hidden: false };
    r.children(root, &flip, &look, 0)?;
    let mut warnings = Vec::new();
    if text.contains("clip-path=") || text.contains("mask=") {
        warnings.push(Warning::new("svg_clip", ""));
    }
    Ok(Raw { paths: r.paths, styles: r.styles.0, unit: Unit { mm, source }, texts: r.texts, skipped: r.skipped, warnings })
}

fn transform(value: Option<&str>) -> Result<Affine> {
    let Some(v) = value else { return Ok(Affine::IDENTITY) };
    let t = svgtypes::Transform::from_str(v).context("SVG dönüşümü okunamadı")?;
    Ok(Affine { m: [[t.a, t.c], [t.b, t.d]], t: [t.e, t.f] })
}

fn hex(value: &str, current: &str) -> Option<String> {
    let v = value.trim();
    match v {
        "none" | "transparent" => None,
        "currentColor" | "currentcolor" => Some(current.to_owned()),
        _ if v.starts_with("url(") => Some("#808080".into()),
        _ => svgtypes::Color::from_str(v).ok().map(|c| format!("#{:02x}{:02x}{:02x}", c.red, c.green, c.blue)),
    }
}

impl<'a, 'i: 'a> Reader<'a, 'i> {
    fn property(&self, n: Node<'a, 'i>, name: &str) -> Option<String> {
        if let Some(v) = n.attribute("style").and_then(|s| declared(s, name)) {
            return Some(v.to_owned());
        }
        let classes: Vec<&str> = n.attribute("class").unwrap_or("").split_whitespace().collect();
        let tag = n.tag_name().name();
        let weight = |sel: &str| match sel.split_at_checked(1) {
            Some(("#", id)) if n.attribute("id") == Some(id) => 3,
            Some((".", c)) if classes.contains(&c) => 2,
            _ if sel == tag || sel.strip_prefix(tag).and_then(|s| s.strip_prefix('.')).is_some_and(|c| classes.contains(&c)) => 1,
            _ if sel == "*" => 1,
            _ => 0,
        };
        let mut best: Option<(i32, &str)> = None;
        for (sel, body) in &self.rules {
            let w = weight(sel);
            if w > 0
                && best.is_none_or(|b| w >= b.0)
                && let Some(v) = declared(body, name)
            {
                best = Some((w, v));
            }
        }
        best.map(|b| b.1).or_else(|| n.attribute(name)).map(str::to_owned)
    }

    fn look(&self, n: Node<'a, 'i>, up: &Look) -> Look {
        let mut l = up.clone();
        let get = |name: &str| self.property(n, name).filter(|v| v != "inherit");
        if let Some(c) = get("color").and_then(|c| hex(&c, &up.color)) {
            l.color = c;
        }
        if let Some(s) = get("stroke") {
            l.stroke = hex(&s, &l.color);
        }
        if let Some(f) = get("fill") {
            l.fill = Some(hex(&f, &l.color).unwrap_or_else(|| "none".into()));
        }
        l.hidden |= get("display").is_some_and(|v| v == "none");
        if let Some(v) = get("visibility") {
            l.hidden = v != "visible" && (l.hidden || v == "hidden" || v == "collapse");
        }
        let ink = "http://www.inkscape.org/namespaces/inkscape";
        if n.tag_name().name() == "g" {
            if n.attribute((ink, "groupmode")) == Some("layer") {
                l.layer = n.attribute((ink, "label")).or(n.attribute("id")).unwrap_or("").to_owned();
            } else if up.layer.is_empty() && n.parent_element().is_some_and(|p| p.tag_name().name() == "svg") {
                l.layer = n.attribute("id").unwrap_or("").to_owned();
            }
        }
        l
    }

    fn children(&mut self, n: Node<'a, 'i>, xf: &Affine, look: &Look, depth: usize) -> Result<()> {
        for c in n.children().filter(Node::is_element) {
            self.node(c, xf, look, depth + 1)?;
        }
        Ok(())
    }

    fn node(&mut self, n: Node<'a, 'i>, xf: &Affine, up: &Look, depth: usize) -> Result<()> {
        ensure!(depth < 256, "SVG çok derin iç içe");
        let name = n.tag_name().name();
        if n.tag_name().namespace().is_some_and(|ns| ns != "http://www.w3.org/2000/svg") {
            return Ok(());
        }
        match name {
            "defs" | "symbol" | "clipPath" | "mask" | "marker" | "pattern" | "style" | "metadata" | "title" | "desc" | "script" | "linearGradient"
            | "radialGradient" | "filter" | "animate" | "animateTransform" | "set" => return Ok(()),
            "text" | "image" | "foreignObject" | "flowRoot" => {
                if name == "text" {
                    let value = n.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect::<String>();
                    let at = |a| length(n, a).map_or(0.0, |l| px(l, 0.0));
                    let own = transform(n.attribute("transform"))?.then(*xf);
                    self.texts.push(Text { value, at: own.apply([at("x"), at("y")]) });
                }
                *self.skipped.entry(name.to_uppercase()).or_default() += 1;
                return Ok(());
            }
            _ => {}
        }
        let look = self.look(n, up);
        let own = transform(n.attribute("transform"))?.then(*xf);
        match name {
            "g" | "a" => return self.children(n, &own, &look, depth),
            "switch" => {
                return n
                    .children()
                    .filter(Node::is_element)
                    .find(|c| c.tag_name().name() != "foreignObject")
                    .map_or(Ok(()), |c| self.node(c, &own, &look, depth + 1));
            }
            "svg" => return self.nested(n, n, &own, &look, depth),
            "use" => {
                let link = n.attribute(("http://www.w3.org/1999/xlink", "href")).or(n.attribute("href")).unwrap_or("");
                let Some(&target) = link.strip_prefix('#').and_then(|id| self.ids.get(id)) else {
                    *self.skipped.entry("USE".into()).or_default() += 1;
                    return Ok(());
                };
                let at = |a| length(n, a).map_or(0.0, |l| px(l, 0.0));
                let own = snp_geom::translation([at("x"), at("y")]).then(own);
                return match target.tag_name().name() {
                    "symbol" | "svg" => self.nested(target, n, &own, &look, depth),
                    _ => self.node(target, &own, &look, depth + 1),
                };
            }
            _ => {}
        }
        let shapes = shape(n)?;
        if shapes.is_empty() {
            return Ok(());
        }
        ensure!(self.paths.len() + shapes.len() <= MAX_PATHS, "çizim bir milyondan fazla nesneye açılıyor");
        // Çizgi rengi yoksa dolgu rengi; ikisi de yoksa öğe görünmez.
        let fill = look.fill.clone().unwrap_or_else(|| "#000000".into());
        let (color, hidden) = match (&look.stroke, fill.as_str()) {
            (Some(s), _) => (s.clone(), look.hidden),
            (None, "none") => ("#000000".into(), true),
            (None, f) => (f.to_owned(), look.hidden),
        };
        for (curve, closed) in shapes {
            let style = self.styles.id(&look.layer, color.clone(), None, hidden);
            self.styles.0[style].hidden &= hidden;
            self.paths.push(placed(&Path::new(style, curve, closed), &own));
        }
        Ok(())
    }

    /// `viewBox` taşıyan iç `svg` veya `symbol`; ölçüyü `size` öğesi verebilir.
    fn nested(&mut self, n: Node<'a, 'i>, size: Node<'a, 'i>, xf: &Affine, look: &Look, depth: usize) -> Result<()> {
        let get = |a: &str| length(size, a).or(length(n, a)).filter(|l| l.unit != LengthUnit::Percent).map(|l| px(l, 0.0));
        let shift = if n == size { [get("x").unwrap_or(0.0), get("y").unwrap_or(0.0)] } else { [0.0; 2] };
        let mut own = Affine::IDENTITY;
        if let Some(v) = n.attribute("viewBox").and_then(|v| ViewBox::from_str(v).ok()).filter(|v| v.w > 0.0 && v.h > 0.0) {
            let (w, h) = (get("width").unwrap_or(v.w), get("height").unwrap_or(v.h));
            let (kx, ky) = (w / v.w, h / v.h);
            let k = kx.min(ky);
            let stretch = n.attribute("preserveAspectRatio").is_some_and(|p| p.trim().starts_with("none"));
            let (kx, ky) = if stretch { (kx, ky) } else { (k, k) };
            own = Affine { m: [[kx, 0.0], [0.0, ky]], t: [(w - v.w * kx) / 2.0 - v.x * kx, (h - v.h * ky) / 2.0 - v.y * ky] };
        }
        self.children(n, &own.then(snp_geom::translation(shift)).then(*xf), look, depth)
    }
}

fn arc(center: Point, r: Point, start: f64, sweep: f64) -> Segment {
    Segment::Arc { center, radii: r, rotation: 0.0, start, sweep }
}

fn shape(n: Node) -> Result<Vec<(Contour, bool)>> {
    let v = |a: &str| length(n, a).map_or(0.0, |l| px(l, 0.0));
    let one = |start: Point, segments: Vec<Segment>, closed: bool| Ok(vec![(Contour { start, segments }, closed)]);
    match n.tag_name().name() {
        "path" => path(n.attribute("d").unwrap_or("")),
        "line" => {
            let (a, b) = ([v("x1"), v("y1")], [v("x2"), v("y2")]);
            if dist(a, b) == 0.0 { Ok(vec![]) } else { one(a, vec![Segment::Line { to: b }], false) }
        }
        "circle" if v("r") > 0.0 => one([v("cx") + v("r"), v("cy")], vec![arc([v("cx"), v("cy")], [v("r"); 2], 0.0, TAU)], true),
        "ellipse" if v("rx") > 0.0 && v("ry") > 0.0 => one([v("cx") + v("rx"), v("cy")], vec![arc([v("cx"), v("cy")], [v("rx"), v("ry")], 0.0, TAU)], true),
        "rect" if v("width") > 0.0 && v("height") > 0.0 => {
            let (x, y, w, h) = (v("x"), v("y"), v("width"), v("height"));
            let (rx, ry) = (length(n, "rx").map(|l| px(l, 0.0)), length(n, "ry").map(|l| px(l, 0.0)));
            let rx1 = rx.or(ry).unwrap_or(0.0).clamp(0.0, w / 2.0);
            let ry1 = ry.or(rx).unwrap_or(0.0).clamp(0.0, h / 2.0);
            let line = |a: Point, b: Point| (dist(a, b) > 1e-12).then_some(Segment::Line { to: b });
            if rx1 == 0.0 || ry1 == 0.0 {
                let p = [[x + w, y], [x + w, y + h], [x, y + h], [x, y]];
                return one([x, y], p.map(|to| Segment::Line { to }).to_vec(), true);
            }
            let q = TAU / 4.0;
            let r = [rx1, ry1];
            let s = [
                line([x + rx1, y], [x + w - rx1, y]),
                Some(arc([x + w - rx1, y + ry1], r, -q, q)),
                line([x + w, y + ry1], [x + w, y + h - ry1]),
                Some(arc([x + w - rx1, y + h - ry1], r, 0.0, q)),
                line([x + w - rx1, y + h], [x + rx1, y + h]),
                Some(arc([x + rx1, y + h - ry1], r, q, q)),
                line([x, y + h - ry1], [x, y + ry1]),
                Some(arc([x + rx1, y + ry1], r, 2.0 * q, q)),
            ];
            one([x + rx1, y], s.into_iter().flatten().collect(), true)
        }
        k @ ("polyline" | "polygon") => {
            let p: Vec<Point> = PointsParser::from(n.attribute("points").unwrap_or("")).map(|(x, y)| [x, y]).collect();
            if p.len() < 2 {
                return Ok(vec![]);
            }
            let closed = k == "polygon";
            let next = p.iter().skip(1).chain(p.first().filter(|_| closed));
            let segments = p.iter().zip(next).filter(|(a, b)| dist(**a, **b) > 0.0).map(|(_, b)| Segment::Line { to: *b }).collect::<Vec<_>>();
            if segments.is_empty() { Ok(vec![]) } else { one(p[0], segments, closed) }
        }
        _ => Ok(vec![]),
    }
}

fn path(d: &str) -> Result<Vec<(Contour, bool)>> {
    let mut out: Vec<(Contour, bool)> = Vec::new();
    let (mut p, mut start, mut current): (Point, Point, Vec<Segment>) = ([0.0; 2], [0.0; 2], vec![]);
    // Yumuşak devam eden eğrinin yansıtılacak kolu.
    let (mut cubic, mut quad): (Option<Point>, Option<Point>) = (None, None);
    let mut first = true;
    let mut flush = |start: Point, s: &mut Vec<Segment>, closed: bool| {
        if !s.is_empty() {
            out.push((Contour { start, segments: std::mem::take(s) }, closed));
        }
    };
    for seg in PathParser::from(d) {
        // Bozuk komuttan sonrası çizilmez (SVG kuralı); eldeki korunur.
        let Ok(seg) = seg else { break };
        if first && !matches!(seg, S::MoveTo { .. }) {
            bail!("SVG yolu M ile başlamıyor");
        }
        first = false;
        let at = |abs: bool, x: f64, y: f64| if abs { [x, y] } else { [p[0] + x, p[1] + y] };
        let mirror = |c: Option<Point>| c.map_or(p, |c| [2.0 * p[0] - c[0], 2.0 * p[1] - c[1]]);
        let (mut c1, mut q1) = (None, None);
        let to = match seg {
            S::MoveTo { abs, x, y } => {
                let to = at(abs, x, y);
                flush(start, &mut current, false);
                start = to;
                to
            }
            S::ClosePath { .. } => {
                if dist(p, start) > 0.0 && !current.is_empty() {
                    current.push(Segment::Line { to: start });
                }
                flush(start, &mut current, true);
                start
            }
            S::LineTo { .. } | S::HorizontalLineTo { .. } | S::VerticalLineTo { .. } => {
                let to = match seg {
                    S::LineTo { abs, x, y } => at(abs, x, y),
                    S::HorizontalLineTo { abs, x } => [if abs { x } else { p[0] + x }, p[1]],
                    S::VerticalLineTo { abs, y } => [p[0], if abs { y } else { p[1] + y }],
                    _ => p,
                };
                if dist(p, to) > 0.0 {
                    current.push(Segment::Line { to });
                }
                to
            }
            S::CurveTo { abs, x1, y1, x2, y2, x, y } => {
                let (a, b, to) = (at(abs, x1, y1), at(abs, x2, y2), at(abs, x, y));
                current.push(Segment::Cubic { controls: [a, b], to });
                c1 = Some(b);
                to
            }
            S::SmoothCurveTo { abs, x2, y2, x, y } => {
                let (b, to) = (at(abs, x2, y2), at(abs, x, y));
                current.push(Segment::Cubic { controls: [mirror(cubic), b], to });
                c1 = Some(b);
                to
            }
            S::Quadratic { abs, x1, y1, x, y } => {
                let (c, to) = (at(abs, x1, y1), at(abs, x, y));
                current.push(Segment::Quad { control: c, to });
                q1 = Some(c);
                to
            }
            S::SmoothQuadratic { abs, x, y } => {
                let (c, to) = (mirror(quad), at(abs, x, y));
                current.push(Segment::Quad { control: c, to });
                q1 = Some(c);
                to
            }
            S::EllipticalArc { abs, rx, ry, x_axis_rotation, large_arc, sweep, x, y } => {
                let to = at(abs, x, y);
                if dist(p, to) > 0.0 {
                    current.push(endpoint_arc(p, [rx, ry], x_axis_rotation, large_arc, sweep, to));
                }
                to
            }
        };
        p = to;
        (cubic, quad) = (c1, q1);
    }
    flush(start, &mut current, false);
    Ok(out)
}

/// SVG uç noktalı yayını merkezli yaya çevirir (SVG 1.1, F.6.5–F.6.6).
/// Nestbolt'un `svg_arc` işlevinden uyarlandı (MIT, bkz. THIRD_PARTY_NOTICES.md).
fn endpoint_arc(from: Point, r: Point, phi: f64, large: bool, sweep: bool, to: Point) -> Segment {
    let (mut rx, mut ry) = (r[0].abs(), r[1].abs());
    if rx == 0.0 || ry == 0.0 {
        return Segment::Line { to };
    }
    let phi = phi.to_radians();
    let (s, c) = phi.sin_cos();
    let (dx, dy) = ((from[0] - to[0]) / 2.0, (from[1] - to[1]) / 2.0);
    let (x1, y1) = (c * dx + s * dy, -s * dx + c * dy);
    let lambda = (x1 / rx).powi(2) + (y1 / ry).powi(2);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let den = (rx * y1).powi(2) + (ry * x1).powi(2);
    let k = (((rx * ry).powi(2) - den) / den).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let center = [c * cx - s * cy + (from[0] + to[0]) / 2.0, s * cx + c * cy + (from[1] + to[1]) / 2.0];
    let start = ((y1 - cy) / ry).atan2((x1 - cx) / rx);
    let end = ((-y1 - cy) / ry).atan2((-x1 - cx) / rx);
    let mut delta = end - start;
    if sweep && delta < 0.0 {
        delta += TAU;
    } else if !sweep && delta > 0.0 {
        delta -= TAU;
    }
    Segment::Arc { center, radii: [rx, ry], rotation: phi, start, sweep: delta }
}

#[cfg(test)]
mod tests {
    use crate::{Settings, UnitSource, build, guess, read};

    fn sizes(svg: &str) -> (Vec<(f64, f64, usize, usize)>, UnitSource) {
        let raw = read("a.svg", svg.as_bytes()).unwrap();
        let s = Settings { scale: raw.unit.mm, ops: guess(&raw, raw.unit.mm), chain: Default::default() };
        let r = |v: f64| (v * 1000.0).round() / 1000.0;
        (build(&raw, &s).parts.iter().map(|p| (r(p.shape.size[0]), r(p.shape.size[1]), p.shape.holes.len(), p.at.len())).collect(), raw.unit.source)
    }

    #[test]
    fn milimetre_olcu_use_ve_donusum() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="200mm" height="100mm" viewBox="0 0 2000 1000">
            <defs><g id="p"><rect width="400" height="200" rx="20"/><circle cx="100" cy="100" r="50"/></g></defs>
            <use xlink:href="#p"/><use href="#p" x="500"/><g transform="translate(0 500) scale(2 1)"><path d="M0 0h100v100h-100z"/></g></svg>"##;
        let (p, unit) = sizes(svg);
        assert_eq!((p, unit), (vec![(40.0, 20.0, 1, 2), (20.0, 10.0, 0, 1)], UnitSource::File));
    }

    #[test]
    fn birimsiz_dosya_96_dpi_illustrator_72_dpi() {
        let body = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><path d="M0,0 A48,48 0 0 1 96,0 A48 48 0 0 1 0 0"/></svg>"#;
        let (p, unit) = sizes(body);
        assert!((p[0].0 - 25.4).abs() < 0.01 && unit == UnitSource::Assumed);
        let (p, unit) = sizes(&format!("<!-- Generator: Adobe Illustrator 24.0 -->{body}"));
        assert!((p[0].0 - 33.867).abs() < 0.01 && unit == UnitSource::Hint);
    }

    #[test]
    fn css_rengi_isleme_donusur() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" viewBox="0 0 50 50"><style>.a{fill:none;stroke:#f00} .b{fill:none;stroke:#000}</style>
            <rect class="a" width="50" height="50"/><rect class="b" x="5" y="5" width="9" height="9"/><rect class="a" x="20" y="20" width="9" height="9"/></svg>"#;
        assert_eq!(sizes(svg).0, vec![(50.0, 50.0, 1, 1)]);
    }
}
