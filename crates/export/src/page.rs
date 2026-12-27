//! Soyut sayfa: ölçüler milimetre, sıfır noktası sol üst, y aşağı. Yerleşim kodu yalnız
//! buraya çizer; PDF, SVG (etkileşimli önizleme) ve PNG aynı listeden çıkar.
use std::{
    collections::BTreeSet,
    f64::consts::PI,
    fmt::Write as _,
    sync::{Arc, LazyLock},
};

use anyhow::{Context, Result, anyhow, ensure};
use krilla::{
    Document,
    color::rgb,
    geom::{PathBuilder, Point as P, Size, Transform},
    image::Image as PdfImage,
    metadata::Metadata,
    page::PageSettings,
    paint::{Fill, FillRule, Stroke, StrokeDash},
    text::{Font, GlyphId, KrillaGlyph},
};
use snp_geom::{Affine, Contour, Point, Segment};
use tiny_skia as sk;
use ttf_parser::Face;

use crate::svg::{d, esc, num};

/// Bir milimetrede kaç PDF noktası var.
const PT: f32 = 72.0 / 25.4;
/// PDF sayfası 14 400 noktayı (5080 mm) geçemez.
pub const MAX_PAGE: f64 = 5080.0;

const REGULAR: &[u8] = include_bytes!("../assets/IBMPlexSans-Regular.otf");
const BOLD: &[u8] = include_bytes!("../assets/IBMPlexSans-SemiBold.otf");
static FACES: LazyLock<[Face<'static>; 2]> = LazyLock::new(|| [REGULAR, BOLD].map(|b| Face::parse(b, 0).expect("gömülü yazı tipi")));

pub type Rgb = [u8; 3];
pub const BLACK: Rgb = [0; 3];
pub const WHITE: Rgb = [255; 3];
pub const GRAY: Rgb = [90; 3];

pub fn hex(c: &str) -> Option<Rgb> {
    let c = c.strip_prefix('#').filter(|c| c.len() == 6)?;
    let v = u32::from_str_radix(c, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub width: f64,
    pub color: Rgb,
    /// Çizgi ve boşluk uzunlukları; boşsa sürekli.
    pub dash: &'static [f64],
}

pub const fn pen(width: f64) -> Pen {
    Pen { width, color: BLACK, dash: &[] }
}

impl Pen {
    pub const fn color(self, color: Rgb) -> Self {
        Self { color, ..self }
    }
    pub const fn dash(self, dash: &'static [f64]) -> Self {
        Self { dash, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Tek satır yazı. `at` taban çizgisindedir; `turn` derece, saat yönünün tersine.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub at: Point,
    pub size: f64,
    pub bold: bool,
    pub align: Align,
    pub turn: f64,
    pub color: Rgb,
    pub text: String,
}

impl Text {
    pub fn new(x: f64, y: f64, size: f64, text: impl AsRef<str>) -> Self {
        let text = text.as_ref().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        Self { at: [x, y], size, bold: false, align: Align::Left, turn: 0.0, color: BLACK, text }
    }
    pub fn bold(self, bold: bool) -> Self {
        Self { bold, ..self }
    }
    pub fn center(self) -> Self {
        Self { align: Align::Center, ..self }
    }
    pub fn right(self) -> Self {
        Self { align: Align::Right, ..self }
    }
    pub fn turn(self, turn: f64) -> Self {
        Self { turn, ..self }
    }
    pub fn color(self, color: Rgb) -> Self {
        Self { color, ..self }
    }
    /// Sığmayan yazı önce küçülür (en çok 0,6 katına), yine sığmazsa üç noktayla kesilir.
    pub fn within(self, room: f64) -> Self {
        let least = self.size * 0.6;
        self.within_from(room, least)
    }
    /// `within` gibi, ama yazı `least` boyundan küçülmez; sığmayan kısalır.
    pub fn within_from(self, room: f64, least: f64) -> Self {
        let size = (self.size * room / width(&self.text, self.size, self.bold).max(1e-6)).clamp(least.min(self.size), self.size);
        Self { text: fit(&self.text, size, self.bold, room), size, ..self }
    }
    fn width(&self) -> f64 {
        width(&self.text, self.size, self.bold)
    }
    /// Hizalamadan sonraki başlangıç, yazının kendi eksenlerinde.
    fn shift(&self) -> f64 {
        match self.align {
            Align::Left => 0.0,
            Align::Center => -self.width() / 2.0,
            Align::Right => -self.width(),
        }
    }
    /// Yazının kapladığı kutu `[x0, y0, x1, y1]`, inen harfler dahil.
    pub fn bounds(&self) -> [f64; 4] {
        let (s, c) = self.turn.to_radians().sin_cos();
        let (x0, x1) = (self.shift(), self.shift() + self.width());
        let (up, down) = (-0.74 * self.size, 0.2 * self.size);
        snp_geom::bounds([[x0, up], [x1, up], [x1, down], [x0, down]].map(|[x, y]| [self.at[0] + x * c + y * s, self.at[1] - x * s + y * c]))
    }
}

fn glyph(face: &Face, c: char) -> ttf_parser::GlyphId {
    face.glyph_index(c).unwrap_or_default()
}

fn advance(face: &Face, c: char) -> f64 {
    f64::from(face.glyph_hor_advance(glyph(face, c)).unwrap_or(600)) / f64::from(face.units_per_em())
}

/// Yazının milimetre genişliği.
pub fn width(text: &str, size: f64, bold: bool) -> f64 {
    let face = &FACES[usize::from(bold)];
    text.chars().map(|c| advance(face, c)).sum::<f64>() * size
}

/// Sığmayan yazıyı üç noktayla keser.
pub fn fit(text: &str, size: f64, bold: bool, room: f64) -> String {
    if width(text, size, bold) <= room + 1e-6 {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    while !out.is_empty() && width(&out, size, bold) + width("…", size, bold) > room {
        out.pop();
    }
    out.trim_end().to_owned() + "…"
}

/// Yazıyı `room` genişliğinde satırlara böler. Tek başına sığmayan sözcük de bölünür (parça
/// numarası eksik okunmasın): önce tire, eğik çizgi, nokta sonrasından, yoksa sığdığı yerden.
pub fn wrap(text: &str, size: f64, bold: bool, room: f64) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut now = String::new();
        for word in line.split_whitespace() {
            let longer = if now.is_empty() { word.to_owned() } else { format!("{now} {word}") };
            if width(&longer, size, bold) <= room {
                now = longer;
            } else {
                if !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                }
                let mut word = word;
                while width(word, size, bold) > room {
                    let ends = || word.char_indices().skip(1).map(|(i, _)| i).take_while(|i| width(&word[..*i], size, bold) <= room);
                    let cut = ends().filter(|i| word[..*i].ends_with(['-', '/', '_', '.'])).last().or_else(|| ends().last());
                    let Some(cut) = cut.or_else(|| word.char_indices().nth(1).map(|c| c.0)) else { break };
                    out.push(word[..cut].to_owned());
                    word = &word[cut..];
                }
                now = word.to_owned();
            }
        }
        out.push(now);
    }
    out
}

/// Logo gibi hazır resim; PNG'den okunur.
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    rgba: Vec<u8>,
    png: Vec<u8>,
}

impl Image {
    pub fn png(bytes: &[u8]) -> Result<Self> {
        // Başlıktaki ölçü önce okunur: küçük bir dosya belleği dolduracak kadar büyük resim tanımlayabilir.
        let side = |at: usize| bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
        let (w, h) = side(16).zip(side(20)).context("PNG okunamadı")?;
        ensure!((1..=8000).contains(&w) && (1..=8000).contains(&h), "resim en çok 8000 × 8000 nokta olabilir");
        let map = sk::Pixmap::decode_png(bytes).map_err(|e| anyhow!("PNG okunamadı: {e}"))?;
        let rgba = map.pixels().iter().map(|p| p.demultiply()).flat_map(|c| [c.red(), c.green(), c.blue(), c.alpha()]).collect();
        Ok(Self { width: map.width(), height: map.height(), rgba, png: bytes.to_vec() })
    }

    /// Kutuya oranı bozulmadan sığan ölçü.
    pub fn inside(&self, w: f64, h: f64) -> [f64; 2] {
        let k = (w / f64::from(self.width)).min(h / f64::from(self.height));
        [f64::from(self.width) * k, f64::from(self.height) * k]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// Tek boyamada çizilen eğriler: (eğri, kapalı mı). Dolgu çift/tek kuralıyladır.
    Path {
        curves: Vec<(Contour, bool)>,
        fill: Option<Rgb>,
        pen: Option<Pen>,
    },
    Text(Text),
    Image {
        at: Point,
        size: [f64; 2],
        image: Arc<Image>,
    },
    /// SVG'de `data-id` taşıyan grup; diğer çıktılarda iz bırakmaz.
    Open(String),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub width: f64,
    pub height: f64,
    pub marks: Vec<Mark>,
}

fn contour(points: &[Point]) -> Contour {
    Contour { start: points[0], segments: points[1..].iter().map(|p| Segment::Line { to: *p }).collect() }
}

impl Page {
    pub fn new(width: f64, height: f64) -> Self {
        Self { width, height, marks: Vec::new() }
    }

    pub fn path(&mut self, curves: Vec<(Contour, bool)>, fill: Option<Rgb>, pen: Option<Pen>) {
        if !curves.is_empty() {
            self.marks.push(Mark::Path { curves, fill, pen });
        }
    }

    pub fn line(&mut self, a: Point, b: Point, pen: Pen) {
        self.path(vec![(contour(&[a, b]), false)], None, Some(pen));
    }

    pub fn poly(&mut self, points: &[Point], closed: bool, fill: Option<Rgb>, pen: Option<Pen>) {
        if points.len() > 1 {
            let mut c = contour(points);
            if closed {
                c.segments.push(Segment::Line { to: points[0] });
            }
            self.path(vec![(c, closed)], fill, pen);
        }
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Option<Rgb>, pen: Option<Pen>) {
        self.poly(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true, fill, pen);
    }

    pub fn circle(&mut self, center: Point, r: f64, fill: Option<Rgb>, pen: Option<Pen>) {
        self.path(vec![(circle(center, r), true)], fill, pen);
    }

    pub fn text(&mut self, t: Text) {
        if !t.text.trim().is_empty() {
            self.marks.push(Mark::Text(t));
        }
    }

    pub fn image(&mut self, at: Point, size: [f64; 2], image: &Arc<Image>) {
        self.marks.push(Mark::Image { at, size, image: image.clone() });
    }

    /// Kare modüllü kod (QR, DataMatrix) veya çubuk kod; bitişik modüller tek dikdörtgendir.
    pub fn modules(&mut self, x: f64, y: f64, cell: [f64; 2], rows: usize, columns: usize, dark: impl Fn(usize, usize) -> bool) {
        let mut curves = Vec::new();
        for r in 0..rows {
            let mut c = 0;
            while c < columns {
                let from = c;
                while c < columns && dark(r, c) {
                    c += 1;
                }
                if c > from {
                    let (x0, x1) = (x + from as f64 * cell[0], x + c as f64 * cell[0]);
                    let (y0, y1) = (y + r as f64 * cell[1], y + (r + 1) as f64 * cell[1]);
                    curves.push((contour(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]]), true));
                }
                c += 1;
            }
        }
        self.path(curves, Some(BLACK), None);
    }

    pub fn group(&mut self, id: impl Into<String>, draw: impl FnOnce(&mut Self)) {
        self.marks.push(Mark::Open(id.into()));
        draw(self);
        self.marks.push(Mark::Close);
    }

    pub fn texts(&self) -> impl Iterator<Item = &Text> {
        self.marks.iter().filter_map(|m| if let Mark::Text(t) = m { Some(t) } else { None })
    }

    /// Bu sayfayı başka bir sayfanın içine, `at` noktasına koyar (A4 tabakadaki etiketler gibi).
    pub fn place(&mut self, other: Page, at: Point) {
        let move_by = Affine { t: at, ..Affine::IDENTITY };
        self.marks.extend(other.marks.into_iter().map(|m| match m {
            Mark::Path { curves, fill, pen } => Mark::Path { curves: curves.into_iter().map(|(c, z)| (c.transformed(&move_by), z)).collect(), fill, pen },
            Mark::Text(t) => Mark::Text(Text { at: move_by.apply(t.at), ..t }),
            Mark::Image { at, size, image } => Mark::Image { at: move_by.apply(at), size, image },
            m => m,
        }));
    }

    /// Etkileşimli önizleme. Yazılar eğridir: yazı tipi kurulu olmasa da baskıyla aynı görünür.
    pub fn svg(&self) -> String {
        let color = |c: Rgb| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let mut used = BTreeSet::new();
        let mut body = String::new();
        for m in &self.marks {
            let _ = match m {
                Mark::Open(id) => write!(body, "<g data-id=\"{}\">", esc(id)),
                Mark::Close => write!(body, "</g>"),
                Mark::Image { at, size, image } => write!(
                    body,
                    "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" href=\"data:image/png;base64,{}\"/>",
                    num(at[0]),
                    num(at[1]),
                    num(size[0]),
                    num(size[1]),
                    base64(&image.png)
                ),
                Mark::Path { curves, fill, pen } => {
                    let _ = write!(body, "<path d=\"{}\"", curves.iter().map(|(c, z)| d(c, *z)).collect::<String>());
                    if let Some(f) = fill {
                        let _ = write!(body, " fill=\"{}\" fill-rule=\"evenodd\"", color(*f));
                    }
                    if let Some(p) = pen {
                        let _ = write!(body, " stroke=\"{}\" stroke-width=\"{}\"", color(p.color), num(p.width));
                        if !p.dash.is_empty() {
                            let _ = write!(body, " stroke-dasharray=\"{}\"", p.dash.iter().map(|v| num(*v)).collect::<Vec<_>>().join(" "));
                        }
                    }
                    write!(body, "/>")
                }
                Mark::Text(t) => {
                    let face = &FACES[usize::from(t.bold)];
                    let upm = f64::from(face.units_per_em());
                    let k = t.size / upm;
                    let _ = write!(
                        body,
                        "<g fill=\"{}\" transform=\"translate({} {}) rotate({}) scale({k:.7} {:.7})\">",
                        color(t.color),
                        num(t.at[0]),
                        num(t.at[1]),
                        num(-t.turn),
                        -k
                    );
                    let mut x = t.shift() / k;
                    for c in t.text.chars() {
                        if !c.is_whitespace() {
                            used.insert((t.bold, c));
                            let _ = write!(body, "<use href=\"#{}{}\" x=\"{}\"/>", if t.bold { 'b' } else { 'r' }, u32::from(c), x.round());
                        }
                        x += advance(face, c) * upm;
                    }
                    write!(body, "</g>")
                }
            };
        }
        let mut defs = String::new();
        for (bold, c) in used {
            let mut o = SvgOutline(String::new());
            let face = &FACES[usize::from(bold)];
            face.outline_glyph(glyph(face, c), &mut o);
            let _ = write!(defs, "<path id=\"{}{}\" d=\"{}\"/>", if bold { 'b' } else { 'r' }, u32::from(c), o.0);
        }
        let (w, h) = (num(self.width), num(self.height));
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\" fill=\"none\"><defs>{defs}</defs><rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>{body}</svg>"
        )
    }

    /// `per_mm`: milimetre başına nokta. Çok büyük sayfada kendiliğinden küçülür.
    pub fn png(&self, per_mm: f64) -> Result<Vec<u8>> {
        let limit = (80e6 / (self.width * self.height).max(1.0)).sqrt();
        self.raster(per_mm.min(limit))?.encode_png().map_err(|e| anyhow!("PNG yazılamadı: {e}"))
    }

    pub(crate) fn raster(&self, k: f64) -> Result<sk::Pixmap> {
        let side = |v: f64| (v * k).round().max(1.0) as u32;
        let mut map = sk::Pixmap::new(side(self.width), side(self.height)).context("resim ölçüsü")?;
        map.fill(sk::Color::WHITE);
        let to = sk::Transform::from_scale(k as f32, k as f32);
        let paint = |c: Rgb| {
            let mut p = sk::Paint::default();
            p.set_color_rgba8(c[0], c[1], c[2], 255);
            p
        };
        for m in &self.marks {
            match m {
                Mark::Path { curves, fill, pen } => {
                    let mut b = sk::PathBuilder::new();
                    curves.iter().for_each(|(c, z)| {
                        trace(c, *z, &mut |s| match s {
                            Step::Move([x, y]) => b.move_to(x, y),
                            Step::Line([x, y]) => b.line_to(x, y),
                            Step::Quad([[a, c], [x, y]]) => b.quad_to(a, c, x, y),
                            Step::Cubic([[a, c], [d, e], [x, y]]) => b.cubic_to(a, c, d, e, x, y),
                            Step::Close => b.close(),
                        })
                    });
                    let Some(path) = b.finish() else { continue };
                    if let Some(f) = fill {
                        map.fill_path(&path, &paint(*f), sk::FillRule::EvenOdd, to, None);
                    }
                    if let Some(p) = pen {
                        let dash = sk::StrokeDash::new(p.dash.iter().map(|v| *v as f32).collect(), 0.0);
                        let stroke = sk::Stroke { width: p.width as f32, dash, ..Default::default() };
                        map.stroke_path(&path, &paint(p.color), &stroke, to, None);
                    }
                }
                Mark::Text(t) => {
                    let face = &FACES[usize::from(t.bold)];
                    let unit = (t.size / f64::from(face.units_per_em())) as f32;
                    let mut x = t.shift() as f32;
                    let base = sk::Transform::from_rotate(-t.turn as f32).post_translate(t.at[0] as f32, t.at[1] as f32).post_concat(to);
                    for c in t.text.chars() {
                        let mut o = SkOutline(sk::PathBuilder::new());
                        face.outline_glyph(glyph(face, c), &mut o);
                        if let Some(path) = o.0.finish() {
                            let at = base.pre_translate(x, 0.0).pre_scale(unit, -unit);
                            map.fill_path(&path, &paint(t.color), sk::FillRule::Winding, at, None);
                        }
                        x += (advance(face, c) * t.size) as f32;
                    }
                }
                Mark::Image { at, size, image } => {
                    let source = sk::Pixmap::decode_png(&image.png).map_err(|e| anyhow!("resim: {e}"))?;
                    let scale =
                        to.pre_translate(at[0] as f32, at[1] as f32).pre_scale(size[0] as f32 / image.width as f32, size[1] as f32 / image.height as f32);
                    let paint = sk::PixmapPaint { quality: sk::FilterQuality::Bicubic, ..Default::default() };
                    map.draw_pixmap(0, 0, source.as_ref(), &paint, scale, None);
                }
                Mark::Open(_) | Mark::Close => {}
            }
        }
        Ok(map)
    }
}

pub fn circle(center: Point, r: f64) -> Contour {
    Contour { start: [center[0] + r, center[1]], segments: vec![Segment::Arc { center, radii: [r, r], rotation: 0.0, start: 0.0, sweep: 2.0 * PI }] }
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let v = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        (0..4).for_each(|i| out.push(if i <= c.len() { T[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' }));
    }
    out
}

struct SvgOutline(String);

impl ttf_parser::OutlineBuilder for SvgOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "M{x} {y}");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "L{x} {y}");
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let _ = write!(self.0, "Q{a} {b} {x} {y}");
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let _ = write!(self.0, "C{a} {b} {c} {d} {x} {y}");
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}

struct SkOutline(sk::PathBuilder);

impl ttf_parser::OutlineBuilder for SkOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

enum Step {
    Move([f32; 2]),
    Line([f32; 2]),
    Quad([[f32; 2]; 2]),
    Cubic([[f32; 2]; 3]),
    Close,
}

/// Eğriyi çizim adımlarına çevirir; yaylar 22,5 derecelik küp Bézier'lere bölünür (sapma 1e-7·r).
fn trace(curve: &Contour, closed: bool, out: &mut impl FnMut(Step)) {
    let f = |q: Point| [q[0] as f32, q[1] as f32];
    out(Step::Move(f(curve.start)));
    for s in &curve.segments {
        match s {
            Segment::Line { to } => out(Step::Line(f(*to))),
            Segment::Quad { control, to } => out(Step::Quad([f(*control), f(*to)])),
            Segment::Cubic { controls, to } => out(Step::Cubic([f(controls[0]), f(controls[1]), f(*to)])),
            Segment::Arc { center, radii, rotation, start, sweep } => {
                let n = (sweep.abs() / (PI / 8.0)).ceil().max(1.0);
                let step = sweep / n;
                let k = 4.0 / 3.0 * (step / 4.0).tan();
                let (rs, rc) = rotation.sin_cos();
                let at = |u: f64, v: f64| f([center[0] + rc * u * radii[0] - rs * v * radii[1], center[1] + rs * u * radii[0] + rc * v * radii[1]]);
                for i in 0..n as usize {
                    let (s0, c0) = (start + step * i as f64).sin_cos();
                    let (s1, c1) = (start + step * (i + 1) as f64).sin_cos();
                    out(Step::Cubic([at(c0 - k * s0, s0 + k * c0), at(c1 + k * s1, s1 - k * c1), at(c1, s1)]));
                }
            }
        }
    }
    if closed {
        out(Step::Close);
    }
}

/// Sayfaları tek PDF'e yazar. Yazı tipi gömülür; yazılar seçilip aranabilir.
pub fn pdf(pages: &[Page], title: &str, turkish: bool) -> Result<Vec<u8>> {
    let font = |b: &'static [u8]| Font::new(b.to_vec().into(), 0).context("yazı tipi açılamadı");
    let fonts = [font(REGULAR)?, font(BOLD)?];
    let mut doc = Document::new();
    doc.set_metadata(Metadata::new().title(title.to_owned()).creator("SmartNestPro".into()).language(if turkish { "tr" } else { "en" }.into()));
    let color = |c: Rgb| rgb::Color::new(c[0], c[1], c[2]);
    let mut images: Vec<(*const Image, PdfImage)> = Vec::new();
    for sheet in pages {
        ensure!(sheet.width.max(sheet.height) <= MAX_PAGE, "PDF sayfası en çok 5080 mm olabilir");
        let mut page = doc.start_page_with(PageSettings::from_wh(sheet.width as f32 * PT, sheet.height as f32 * PT).context("sayfa ölçüsü")?);
        let mut s = page.surface();
        s.push_transform(&Transform::from_scale(PT, PT));
        for m in &sheet.marks {
            match m {
                Mark::Path { curves, fill, pen } => {
                    let mut b = PathBuilder::new();
                    curves.iter().for_each(|(c, z)| {
                        trace(c, *z, &mut |s| match s {
                            Step::Move([x, y]) => b.move_to(x, y),
                            Step::Line([x, y]) => b.line_to(x, y),
                            Step::Quad([[a, c], [x, y]]) => b.quad_to(a, c, x, y),
                            Step::Cubic([[a, c], [d, e], [x, y]]) => b.cubic_to(a, c, d, e, x, y),
                            Step::Close => b.close(),
                        })
                    });
                    let Some(path) = b.finish() else { continue };
                    s.set_fill(fill.map(|c| Fill { paint: color(c).into(), rule: FillRule::EvenOdd, ..Default::default() }));
                    s.set_stroke(pen.map(|p| Stroke {
                        paint: color(p.color).into(),
                        width: p.width as f32,
                        dash: (!p.dash.is_empty()).then(|| StrokeDash { array: p.dash.iter().map(|v| *v as f32).collect(), offset: 0.0 }),
                        ..Default::default()
                    }));
                    s.draw_path(&path);
                }
                Mark::Text(t) => {
                    s.set_stroke(None);
                    s.set_fill(Some(Fill { paint: color(t.color).into(), ..Default::default() }));
                    let face = &FACES[usize::from(t.bold)];
                    let glyphs: Vec<_> = t
                        .text
                        .char_indices()
                        .map(|(i, c)| {
                            KrillaGlyph::new(GlyphId::new(glyph(face, c).0.into()), advance(face, c) as f32, 0.0, 0.0, 0.0, i..i + c.len_utf8(), None)
                        })
                        .collect();
                    let (x, y) = (t.at[0] as f32, t.at[1] as f32);
                    if t.turn != 0.0 {
                        s.push_transform(&Transform::from_rotate_at(-t.turn as f32, x, y));
                    }
                    s.draw_glyphs(P::from_xy(x + t.shift() as f32, y), &glyphs, fonts[usize::from(t.bold)].clone(), &t.text, t.size as f32, false);
                    if t.turn != 0.0 {
                        s.pop();
                    }
                }
                Mark::Image { at, size, image } => {
                    let key = Arc::as_ptr(image);
                    let ready = match images.iter().find(|i| i.0 == key) {
                        Some(i) => i.1.clone(),
                        None => {
                            let made = PdfImage::from_rgba8(image.rgba.clone(), image.width, image.height);
                            images.push((key, made.clone()));
                            made
                        }
                    };
                    s.push_transform(&Transform::from_translate(at[0] as f32, at[1] as f32));
                    s.draw_image(ready, Size::from_wh(size[0] as f32, size[1] as f32).context("resim ölçüsü")?);
                    s.pop();
                }
                Mark::Open(_) | Mark::Close => {}
            }
        }
        s.pop();
        s.finish();
        page.finish();
    }
    doc.finish().map_err(|e| anyhow!("PDF yazılamadı: {e:?}"))
}
