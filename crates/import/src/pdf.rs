//! Vektör PDF ve PDF tabanlı Illustrator (`.ai`) dosyaları: çizilen ve doldurulan yollar.
//!
//! PDF'te ölçek yazmaz: sayfa 1:1 sayılır ama birim [`UnitSource::Assumed`] kalır. Kırpma yolu
//! ve resim geometri değildir. Sayfalar yan yana dizilir.
use std::collections::BTreeMap;

use anyhow::{Result, bail};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, Paint, SoftMask,
    font::GlyphRun,
    hayro_syntax::{
        LoadPdfError, Pdf,
        object::{Dict, String as PdfString},
    },
    interpret_page,
    kurbo::{Affine, BezPath, PathEl, Point as At, Rect, Shape},
};
use snp_geom::{Contour, Path, Point, Segment, dist};

use crate::{MAX_PATHS, Raw, Styles, Text, Unit, UnitSource, Warning};

/// Sayfalar arasındaki boşluk (pt).
const GAP: f64 = 36.0;

pub fn read(name: &str, bytes: &[u8]) -> Result<Raw> {
    let illustrator = name.to_lowercase().ends_with(".ai") || name.to_lowercase().ends_with(".eps");
    let Some(start) = bytes[..bytes.len().min(1024)].windows(5).position(|w| w == b"%PDF-") else {
        bail!(if illustrator { "ai_not_pdf" } else { "PDF başlığı yok" });
    };
    let pdf = match Pdf::new(bytes[start..].to_vec()) {
        Ok(p) => p,
        Err(LoadPdfError::Decryption(_)) => bail!("pdf_locked"),
        Err(e) => bail!("{e}"),
    };
    let mut out = Pen { styles: Styles::default(), paths: vec![], texts: vec![], skipped: BTreeMap::new(), layers: vec![], fill: None, page: Rect::ZERO };
    let cache = InterpreterCache::new();
    let mut x = 0.0;
    for page in pdf.pages().iter() {
        let unit = page.raw().get::<f64>(b"UserUnit").filter(|u| *u > 0.0 && u.is_finite()).unwrap_or(1.0);
        let (w, h) = page.render_dimensions();
        let (w, h) = (f64::from(w) * unit, f64::from(h) * unit);
        let place = Affine::translate((x, 0.0)) * Affine::scale(unit) * Affine::new(page.initial_transform(false).as_coeffs());
        out.page = Rect::new(x, 0.0, x + w, h);
        out.fill = None;
        out.layers.clear();
        let mut context = Context::new(place, out.page, &cache, pdf.xref(), InterpreterSettings::default());
        interpret_page(page, &mut context, &mut out);
        x += w + GAP;
        if out.paths.len() > MAX_PATHS {
            bail!("çizim bir milyondan fazla nesneye açılıyor");
        }
    }
    if out.paths.is_empty() {
        // PDF içeriği olmadan kaydedilmiş .ai yalnız bunu söyleyen bir yazı taşır.
        bail!(if illustrator { "ai_not_pdf" } else { "pdf_no_vector" });
    }
    let mut warnings = vec![];
    if pdf.pages().len() > 1 {
        warnings.push(Warning::new("pdf_pages", pdf.pages().len()));
    }
    Ok(Raw {
        paths: out.paths,
        styles: out.styles.0,
        unit: Unit { mm: 25.4 / 72.0, source: UnitSource::Assumed },
        texts: out.texts,
        skipped: out.skipped,
        warnings,
    })
}

struct Pen {
    styles: Styles,
    paths: Vec<Path>,
    texts: Vec<Text>,
    skipped: BTreeMap<String, usize>,
    /// İç içe işaretli içerik; yalnız isteğe bağlı katmanların adı vardır.
    layers: Vec<Option<String>>,
    /// Son doldurulan yol ve ilk çizgisinin sırası: aynı yol ardından çizilirse dolgu düşer.
    fill: Option<(BezPath, usize)>,
    page: Rect,
}

/// PDF metni: UTF-16, UTF-8 (BOM ile) veya tek bayt.
fn text(bytes: &[u8]) -> String {
    match encoding_rs::Encoding::for_bom(bytes) {
        Some((enc, skip)) => enc.decode_without_bom_handling(&bytes[skip..]).0.into_owned(),
        None => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// Yolun alt parçaları; `fill` ise açık kalan da kapalı sayılır.
fn contours(path: &BezPath, fill: bool) -> Vec<(Contour, bool)> {
    let p = |a: At| -> Point { [a.x, a.y] };
    let mut out: Vec<(Contour, bool)> = Vec::new();
    let mut start = [0.0; 2];
    let mut open = false;
    for e in path.elements() {
        let segment = match *e {
            PathEl::MoveTo(a) => {
                (start, open) = (p(a), false);
                continue;
            }
            PathEl::LineTo(to) => Segment::Line { to: p(to) },
            PathEl::QuadTo(c, to) => Segment::Quad { control: p(c), to: p(to) },
            PathEl::CurveTo(a, b, to) => Segment::Cubic { controls: [p(a), p(b)], to: p(to) },
            PathEl::ClosePath => {
                if let Some((c, closed)) = out.last_mut().filter(|_| open) {
                    *closed = true;
                    start = c.start;
                }
                open = false;
                continue;
            }
        };
        if !open {
            out.push((Contour { start, segments: vec![] }, false));
            open = true;
        }
        let c = &mut out.last_mut().expect("az önce eklendi").0;
        let from = c.segments.last().map_or(c.start, Segment::end);
        if dist(from, segment.end()) > 0.0 || !matches!(segment, Segment::Line { .. }) {
            c.segments.push(segment);
        }
    }
    out.retain(|(c, _)| !c.segments.is_empty());
    for (c, closed) in &mut out {
        *closed |= fill;
        let end = c.segments.last().map_or(c.start, Segment::end);
        if *closed && dist(end, c.start) > 0.0 {
            c.segments.push(Segment::Line { to: c.start });
        }
    }
    out
}

impl Pen {
    fn skip(&mut self, kind: &str) {
        *self.skipped.entry(kind.into()).or_default() += 1;
    }

    fn draw(&mut self, path: &BezPath, paint: &Paint, fill: bool) {
        // Sayfayı boydan boya kaplayan dolgu zemindir.
        let b = path.bounding_box();
        if fill && b.x0 <= self.page.x0 + 1.0 && b.y0 <= self.page.y0 + 1.0 && b.x1 >= self.page.x1 - 1.0 && b.y1 >= self.page.y1 - 1.0 {
            return self.skip("BACKGROUND");
        }
        if !fill && let Some((_, from)) = self.fill.take_if(|(p, _)| p == path) {
            for p in self.paths.drain(from..) {
                self.styles.0[p.style].count -= 1;
            }
        }
        let color = match paint {
            Paint::Color(c) => {
                let [r, g, b, _] = c.to_rgba().to_rgba8();
                format!("#{r:02x}{g:02x}{b:02x}")
            }
            Paint::Pattern(_) => "#808080".into(),
        };
        let layer = self.layers.iter().rev().flatten().next().cloned().unwrap_or_else(|| "PDF".into());
        if self.paths.len() > MAX_PATHS {
            return;
        }
        let from = self.paths.len();
        for (curve, closed) in contours(path, fill) {
            let style = self.styles.id(&layer, color.clone(), None, false);
            self.paths.push(Path::new(style, curve, closed));
        }
        self.fill = fill.then(|| (path.clone(), from));
    }
}

impl<'a> Device<'a> for Pen {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        let path = props.transform * path.clone();
        match mode {
            DrawMode::Fill(_) => self.draw(&path, &props.paint, true),
            DrawMode::Stroke(_) => self.draw(&path, &props.paint, false),
            DrawMode::FillAndStroke(..) => self.draw(&path, &props.paint, true),
            DrawMode::Invisible => {}
        }
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        self.skip("TEXT");
        use hayro_interpret::hayro_cmap::BfString;
        let value: String = run
            .glyphs()
            .iter()
            .filter_map(|g| g.as_unicode())
            .map(|u| match u {
                BfString::Char(c) => c.to_string(),
                BfString::String(s) => s,
            })
            .collect();
        if let Some(g) = run.glyphs().first() {
            let at = props.transform * g.transform() * At::ZERO;
            self.texts.push(Text { value, at: [at.x, at.y] });
        }
    }

    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.skip("IMAGE");
    }

    fn begin_marked_content(&mut self, tag: &[u8], properties: Option<&Dict<'_>>) {
        let name = properties.filter(|_| tag == b"OC").and_then(|d| d.get::<PdfString>(b"Name")).map(|s| text(s.as_bytes()));
        self.layers.push(name);
    }

    fn end_marked_content(&mut self) {
        self.layers.pop();
    }

    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
