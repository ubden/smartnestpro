//! Etiketler: rulo ve A4 tabaka, yer tutuculu satırlar, küçük resim ve kod. PDF, PNG ve ZPL.
use std::{collections::BTreeMap, fmt::Write as _};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use snp_geom::{Point, parts::Shape};
use snp_import::Op;

use crate::{
    code::{CodeKind, Matrix, encode},
    dims::View,
    drawing::thumbnail,
    page::{GRAY, Page, Text, pen},
};

/// Yer tutucular: Türkçe, İngilizce ve Almanca adı, kod içinde kullanılabilir mi. Kod yalnız kimlik
/// taşır: müşteri, firma ve parça adı koda yazılamaz.
pub const FIELDS: [(&str, &str, &str, bool); 24] = [
    ("ad", "name", "name", false),
    ("no", "code", "nummer", true),
    ("rev", "revision", "revision", true),
    ("n", "n", "n", true),
    ("toplam", "total", "gesamt", true),
    ("musteri", "customer", "kunde", false),
    ("siparis", "order", "auftrag", true),
    ("termin", "due", "termin", false),
    ("malzeme", "material", "material", false),
    ("kalinlik", "thickness", "dicke", false),
    ("plaka", "sheet", "platte", true),
    ("en", "width", "breite", false),
    ("boy", "height", "hoehe", false),
    ("agirlik", "weight", "gewicht", false),
    ("sonraki", "next", "naechster", false),
    ("firma", "company", "firma", false),
    ("tarih", "date", "datum", false),
    ("kimlik", "id", "id", true),
    ("dokum", "heat", "schmelze", false),
    ("ana", "parent", "herkunft", false),
    ("yer", "location", "ort", false),
    ("kesim", "cut", "schnitt", false),
    ("bant", "band", "kante", false),
    ("yuz", "faces", "seiten", false),
];

/// Etiketi dolduran değerler; anahtar [`FIELDS`] içindeki Türkçe addır.
#[derive(Clone, Default)]
pub struct Label<'a> {
    pub values: BTreeMap<&'static str, String>,
    pub shape: Option<(&'a Shape, &'a [Op])>,
    /// Artık etiketinde parça yerine çizilen dış hat.
    pub outline: Vec<Point>,
    /// Bantlı kenarlar: sol, alt, sağ, üst.
    pub bands: [bool; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub text: String,
    /// Yazı boyu (mm)
    pub size: f64,
    pub bold: bool,
}

impl Default for Line {
    fn default() -> Self {
        Self { text: String::new(), size: 3.0, bold: false }
    }
}

/// A4 (veya başka) tabakada etiketlerin dizilişi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub paper: [f64; 2],
    pub columns: usize,
    pub rows: usize,
    /// Sol ve üst boşluk
    pub margin: [f64; 2],
    /// Etiketler arası
    pub gap: [f64; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    /// Etiketin eni ve boyu (mm)
    pub size: [f64; 2],
    /// Boşsa rulo: her etiket ayrı sayfadır.
    pub grid: Option<Grid>,
    pub lines: Vec<Line>,
    pub code: CodeKind,
    pub code_text: String,
    pub picture: bool,
    pub border: bool,
}

impl Default for Design {
    fn default() -> Self {
        Self { size: [100.0, 50.0], grid: None, lines: vec![], code: CodeKind::Qr, code_text: "{kimlik}".into(), picture: true, border: false }
    }
}

/// Hazır ölçüler: rulolar ve yaygın A4 tabakalar.
pub fn stocks() -> Vec<([f64; 2], Option<Grid>)> {
    let sheet = |size: [f64; 2], columns: usize, rows: usize, gap: f64| {
        let paper = [210.0, 297.0];
        let used = [size[0] * columns as f64 + gap * (columns - 1) as f64, size[1] * rows as f64];
        let half = |k: usize| ((paper[k] - used[k]) / 2.0 * 100.0).round() / 100.0;
        (size, Some(Grid { paper, columns, rows, margin: [half(0), half(1)], gap: [gap, 0.0] }))
    };
    let mut out: Vec<_> = [[100.0, 50.0], [100.0, 150.0], [70.0, 40.0], [50.0, 30.0]].map(|s| (s, None)).into();
    out.extend([
        sheet([70.0, 37.0], 3, 8, 0.0),
        sheet([63.5, 38.1], 3, 7, 2.5),
        sheet([99.1, 38.1], 2, 7, 2.5),
        sheet([99.1, 67.7], 2, 4, 2.5),
        sheet([105.0, 148.5], 2, 2, 0.0),
    ]);
    out
}

/// Bir yazının yer tutucularını denetler; tanınmayan veya kodda yasak olanı döndürür.
pub fn unknown(text: &str, code: bool) -> Option<String> {
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        let tail = &rest[i + 1..];
        let Some(j) = tail.find('}') else { return Some(rest[i..].to_owned()) };
        let name = tail[..j].trim();
        if !FIELDS.iter().any(|f| [f.0, f.1, f.2].contains(&name) && (f.3 || !code)) {
            return Some(format!("{{{name}}}"));
        }
        rest = &tail[j + 1..];
    }
    None
}

/// Yer tutucuları doldurur. Bütün yer tutucuları boş kalan satır boş döner: etikette
/// "Müşteri:" gibi yarım satır kalmaz.
fn filled(text: &str, values: &BTreeMap<&'static str, String>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    let (mut asked, mut given, mut gap) = (false, false, false);
    while let Some((i, j)) = rest.find('{').and_then(|i| rest[i..].find('}').map(|j| (i, i + j))) {
        out += &rest[..i];
        let name = rest[i + 1..j].trim();
        let value = FIELDS.iter().find(|f| [f.0, f.1, f.2].contains(&name)).and_then(|f| values.get(f.0)).map_or("", String::as_str);
        asked = true;
        given |= !value.is_empty();
        gap |= value.is_empty();
        out += value;
        rest = &rest[j + 1..];
    }
    out += rest;
    if asked && !given {
        return String::new();
    }
    // Boş alanın yanındaki ayırıcı da düşer: "Çelik · " yerine "Çelik".
    if gap { out.trim_matches([' ', '·', '-', '–', '/', '|', ',']).to_owned() } else { out.trim().to_owned() }
}

struct Code {
    text: String,
    matrix: Matrix,
    /// Modüllerin kaplayacağı kutu `[x, y, en, boy]`.
    at: [f64; 4],
}

/// Yazı, resim ve kodun yeri. Kod ayrı döner: ZPL onu yazıcının kendi komutuyla basar.
/// `line`: küçük resmin çizgisi; yazıcı noktasından ince çizgi basılmaz.
fn compose(l: &Label, d: &Design, line: f64) -> Result<(Page, Option<Code>)> {
    let [w, h] = d.size;
    let mut p = Page::new(w, h);
    let pad = (w.min(h) * 0.05).clamp(1.2, 3.0);
    if d.border {
        p.rect(0.3, 0.3, w - 0.6, h - 0.6, None, Some(pen(0.2)));
    }
    let text = filled(&d.code_text, &l.values);
    let matrix = if text.is_empty() { None } else { encode(d.code, &text)? };
    let has_picture = d.picture && (l.shape.is_some() || l.outline.len() > 2);
    let (iw, ih) = (w - 2.0 * pad, h - 2.0 * pad);
    let mut words = [pad, pad, iw, ih];
    let mut picture = None;
    let mut code = None;
    if d.code == CodeKind::Code128 {
        if let Some(m) = matrix {
            // Çubuk kod altta, boydan boya; altında okunur hâli.
            let high = (h * 0.2).clamp(6.0, 18.0);
            let module = ((iw - 2.0) / (m.columns as f64 + 2.0 * Matrix::quiet(d.code))).min(0.5);
            let wide = module * m.columns as f64;
            let y = h - pad - high - 2.8;
            p.text(Text::new(w / 2.0, h - pad - 0.2, 2.4, &text).center().within(iw));
            code = Some(Code { at: [(w - wide) / 2.0, y, wide, high], text, matrix: m });
            words[3] = y - pad - 1.0;
        }
        if has_picture {
            let side = (iw * 0.34).min(words[3]);
            picture = Some([w - pad - side, pad, side, words[3]]);
            words[2] = iw - side - 2.0;
        }
    } else if w >= 1.25 * h {
        let column = ih.min(iw * 0.36);
        let mut bottom = ih;
        if let Some(m) = matrix {
            let side = if has_picture { column.min(ih * 0.56) } else { column };
            code = Some(square(m, text, d.code, [w - pad - side, h - pad - side, side]));
            bottom = ih - side - 1.5;
        }
        if has_picture {
            picture = Some([w - pad - column, pad, column, bottom]);
        }
        if code.is_some() || picture.is_some() {
            words[2] = iw - column - 2.0;
        }
    } else {
        // Dik etiket: yazı üstte, altta resim ve kod yan yana.
        let both = has_picture && matrix.is_some();
        let low = (ih * 0.42).min(if both { (iw - 3.0) / 2.0 } else { iw });
        if let Some(m) = matrix {
            let side = low.min(iw * if both { 0.5 } else { 0.7 });
            let x = if both { w - pad - side } else { (w - side) / 2.0 };
            code = Some(square(m, text, d.code, [x, h - pad - side, side]));
        }
        if has_picture {
            picture = Some([pad, h - pad - low, if both { iw - low - 3.0 } else { iw }, low]);
        }
        if code.is_some() || has_picture {
            words[3] = ih - low - 2.0;
        }
    }
    if let Some(at) = picture {
        match l.shape {
            Some((shape, ops)) => {
                let to = thumbnail(&mut p, shape, ops, at, line);
                crate::report::bands(&mut p, shape.size, l.bands, &to, 0.7);
            }
            None => {
                let b = snp_geom::bounds(l.outline.iter().copied());
                let size = [b[2] - b[0], b[3] - b[1]];
                let k = (at[2] / size[0].max(1e-6)).min(at[3] / size[1].max(1e-6));
                let origin = [at[0] + (at[2] - size[0] * k) / 2.0 - b[0] * k, at[1] + (at[3] + size[1] * k) / 2.0 + b[1] * k];
                let v = View { scale: k, origin, size };
                let ring: Vec<Point> = l.outline.iter().map(|q| v.at(*q)).collect();
                p.poly(&ring, true, None, Some(pen(0.25)));
            }
        }
    }
    // Numarası olmayan parça adıyla anılır; ad aynı etikette ikinci kez yazılmaz.
    let of = |k: &str| l.values.get(k).map(String::as_str).unwrap_or_default().trim().to_owned();
    let (mut values, name) = (l.values.clone(), of("ad"));
    let unnamed = of("no").is_empty() && !name.is_empty();
    if unnamed {
        values.insert("no", name.clone());
    }
    let mut said = false;
    let mut lines: Vec<(String, f64, bool)> = Vec::new();
    for x in &d.lines {
        let text = filled(&x.text, &values);
        if text.is_empty() || (said && text == name) {
            continue;
        }
        said |= unnamed && text.contains(&name);
        lines.push((text, x.size.clamp(1.0, 60.0), x.bold));
    }
    const LEAD: f64 = 1.28;
    let tall: f64 = lines.iter().map(|x| x.1 * LEAD).sum();
    let k = (words[3] / tall.max(1e-6)).min(1.0);
    let mut y = words[1];
    for (text, size, bold) in lines {
        // 1,4 mm'den küçük yazı okunmaz; sığmayan son satırlar yazılmaz.
        let size = (size * k).max(1.4);
        if y + size > words[1] + words[3] + 0.3 {
            break;
        }
        p.text(Text::new(words[0], y + size * 0.86, size, text).bold(bold).within(words[2]));
        y += size * LEAD;
    }
    Ok((p, code))
}

fn square(matrix: Matrix, text: String, kind: CodeKind, [x, y, side]: [f64; 3]) -> Code {
    let q = Matrix::quiet(kind);
    let n = matrix.columns.max(matrix.rows) as f64;
    let module = side / (n + 2.0 * q);
    let size = [module * matrix.columns as f64, module * matrix.rows as f64];
    Code { at: [x + (side - size[0]) / 2.0, y + (side - size[1]) / 2.0, size[0], size[1]], text, matrix }
}

/// Tek etiketin sayfası.
pub fn single(l: &Label, d: &Design) -> Result<Page> {
    let (mut p, code) = compose(l, d, 0.2)?;
    if let Some(c) = code {
        c.matrix.draw(&mut p, c.at[0], c.at[1], [c.at[2], c.at[3]]);
    }
    Ok(p)
}

/// Bütün etiketler. `start`: tabakadaki ilk boş etiketin sırası (1'den); ruloda etkisizdir.
pub fn pages(labels: &[Label], d: &Design, start: usize) -> Result<Vec<Page>> {
    let Some(g) = d.grid.filter(|g| g.columns > 0 && g.rows > 0) else {
        return labels.iter().map(|l| single(l, d)).collect();
    };
    let per = g.columns * g.rows;
    let skip = start.max(1) - 1;
    let mut out = Vec::new();
    for (i, l) in labels.iter().enumerate() {
        let at = i + skip % per;
        if i == 0 || at.is_multiple_of(per) {
            out.push(Page::new(g.paper[0], g.paper[1]));
        }
        let (column, row) = (at % per % g.columns, at % per / g.columns);
        let x = g.margin[0] + column as f64 * (d.size[0] + g.gap[0]);
        let y = g.margin[1] + row as f64 * (d.size[1] + g.gap[1]);
        out.last_mut().context("sayfa")?.place(single(l, d)?, [x, y]);
    }
    Ok(out)
}

/// Örnek görünümde etiket sınırları; baskıya girmez.
pub fn guides(page: &mut Page, d: &Design) {
    let Some(g) = d.grid else { return };
    for i in 0..g.columns * g.rows {
        let x = g.margin[0] + (i % g.columns) as f64 * (d.size[0] + g.gap[0]);
        let y = g.margin[1] + (i / g.columns) as f64 * (d.size[1] + g.gap[1]);
        page.rect(x, y, d.size[0], d.size[1], None, Some(pen(0.1).color(GRAY).dash(&[1.0, 1.0])));
    }
}

/// Zebra yazıcı dili. Yazı ve resim bitmap gider: yazıcıda Türkçe harfli yazı tipi olmasa da
/// doğru basılır. Kodu yazıcı kendi noktalarıyla çizer. `dots`: milimetrede nokta (8 veya 12).
pub fn zpl(labels: &[Label], d: &Design, dots: usize) -> Result<String> {
    let k = dots as f64;
    let mut out = String::new();
    for l in labels {
        let (page, code) = compose(l, d, 2.4 / k)?;
        let map = page.raster(k)?;
        let (w, h) = (map.width() as usize, map.height() as usize);
        let _ = write!(out, "^XA^CI28^PW{w}^LL{h}^LH0,0");
        let row = w.div_ceil(8);
        let mut bits = vec![0u8; row * h];
        for (i, px) in map.pixels().iter().enumerate() {
            if u32::from(px.red()) * 3 + u32::from(px.green()) * 6 + u32::from(px.blue()) < 1400 {
                bits[i / w * row + i % w / 8] |= 0x80 >> (i % w % 8);
            }
        }
        let _ = write!(out, "^FO0,0^GFA,{0},{0},{row},{1}^FS", bits.len(), packed(&bits, row));
        if let Some(c) = code {
            let [x, y, cw, ch] = c.at.map(|v| (v * k).round() as usize);
            let module = (cw / c.matrix.columns).max(1);
            let data = escaped(&c.text);
            // Kalan pay iki yana eşit bölünür.
            let left = x + cw.saturating_sub(module * c.matrix.columns) / 2;
            let _ = match d.code {
                CodeKind::Qr => write!(out, "^FO{left},{y}^BQN,2,{}^FH_^FDMA,{data}^FS", module.clamp(1, 10)),
                CodeKind::DataMatrix => write!(out, "^FO{left},{y}^BXN,{module},200^FH_^FD{data}^FS"),
                CodeKind::Code128 => write!(out, "^BY{},3,{ch}^FO{left},{y}^BCN,{ch},N,N,N,A^FH_^FD{data}^FS", module.min(10)),
                CodeKind::None => Ok(()),
            };
        }
        out += "^XZ\n";
    }
    Ok(out)
}

/// ZPL'in özel karakterleri ve ASCII dışı baytlar `_XX` olur.
fn escaped(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_graphic() && !b"^~_\\".contains(&b) || b == b' ' {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "_{b:02X}");
        }
        out
    })
}

/// `^GF` için onaltılık veri, ZPL'in yineleme sıkıştırmasıyla: `G`–`Y` 1–19, `g`–`z` 20–400,
/// `,` satırın kalanı beyaz, `!` siyah, `:` önceki satırın aynısı.
fn packed(bits: &[u8], row: usize) -> String {
    let mut out = String::new();
    let mut before: Option<&[u8]> = None;
    for line in bits.chunks(row) {
        if before == Some(line) {
            out.push(':');
            continue;
        }
        before = Some(line);
        let hex: Vec<u8> = line.iter().flat_map(|b| [b >> 4, b & 15]).collect();
        let mut i = 0;
        while i < hex.len() {
            let v = hex[i];
            let mut n = hex[i..].iter().take_while(|x| **x == v).count();
            if i + n == hex.len() && (v == 0 || v == 15) {
                out.push(if v == 0 { ',' } else { '!' });
                break;
            }
            i += n;
            while n > 0 {
                let part = n.min(419);
                n -= part;
                if part >= 20 {
                    out.push(char::from(b'g' + (part / 20 - 1) as u8));
                }
                if part % 20 > 0 && part > 1 {
                    out.push(char::from(b'G' + (part % 20 - 1) as u8));
                }
                out.push(char::from_digit(v.into(), 16).unwrap_or('0').to_ascii_uppercase());
            }
        }
    }
    out
}
