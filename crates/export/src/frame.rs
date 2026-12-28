//! Resim kâğıdı: çerçeve, bölge ızgarası ve antet. Çerçeve ISO 5457'nin ölçülerindedir (sol
//! 20 mm, diğer kenarlar 10 mm), antet 180 mm genişlikte ve ISO 7200'ün alanlarıyladır.
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use snp_geom::Point;

use crate::page::{BLACK, GRAY, Image, Page, Rgb, Text, WHITE, pen, wrap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    A4,
    A3,
    A2,
    A1,
    A0,
    AnsiA,
    AnsiB,
    AnsiC,
    AnsiD,
    AnsiE,
}

impl Paper {
    pub const ALL: [Self; 10] = [Self::A4, Self::A3, Self::A2, Self::A1, Self::A0, Self::AnsiA, Self::AnsiB, Self::AnsiC, Self::AnsiD, Self::AnsiE];

    /// Kuzey Amerika kâğıdı: inç ölçüleri, dört kenarda yarım inç boşluk, ASME düzeninde antet.
    pub fn ansi(self) -> bool {
        self >= Self::AnsiA
    }

    /// Masa yazıcısının en küçük kâğıdı; dik de kullanılır.
    pub fn small(self) -> bool {
        matches!(self, Self::A4 | Self::AnsiA)
    }

    /// A3 veya B'den büyük değil.
    pub fn compact(self) -> bool {
        matches!(self, Self::A4 | Self::A3 | Self::AnsiA | Self::AnsiB)
    }

    fn name(self) -> String {
        let s = format!("{self:?}");
        s.strip_prefix("Ansi").map_or(s.clone(), |letter| format!("ANSI {letter}"))
    }

    /// Uzun ve kısa kenar.
    pub fn size(self) -> [f64; 2] {
        match self {
            Self::A4 => [297.0, 210.0],
            Self::A3 => [420.0, 297.0],
            Self::A2 => [594.0, 420.0],
            Self::A1 => [841.0, 594.0],
            Self::A0 => [1189.0, 841.0],
            Self::AnsiA => [279.4, 215.9],
            Self::AnsiB => [431.8, 279.4],
            Self::AnsiC => [558.8, 431.8],
            Self::AnsiD => [863.6, 558.8],
            Self::AnsiE => [1117.6, 863.6],
        }
    }

    /// Büyük kâğıtta kalın çizgi 0,7, küçükte 0,5 mm; ince çizgi yarısı.
    pub fn lines(self) -> (f64, f64) {
        if self.compact() { (0.5, 0.25) } else { (0.7, 0.35) }
    }

    /// Ölçü yazısının büyük harf yüksekliği 2,5 veya 3,5 mm olacak yazı boyu.
    pub fn text(self) -> f64 {
        if self.compact() { 3.6 } else { 5.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    #[default]
    Tr,
    En,
    De,
}

impl Lang {
    /// `tr`, `en`, `de`; tanınmayan yazı Türkçedir.
    pub fn new(code: &str) -> Self {
        match code {
            "en" => Self::En,
            "de" => Self::De,
            _ => Self::Tr,
        }
    }

    pub fn code(self) -> &'static str {
        self.of("tr", "en", "de")
    }

    pub fn of<'a>(self, tr: &'a str, en: &'a str, de: &'a str) -> &'a str {
        match self {
            Self::Tr => tr,
            Self::En => en,
            Self::De => de,
        }
    }

    /// `%12,5`, `12.5%`, `12,5 %`
    pub fn percent(self, number: &str) -> String {
        match self {
            Self::Tr => format!("%{number}"),
            Self::En => format!("{number}%"),
            Self::De => format!("{number} %"),
        }
    }
}

/// Firma bilgisi: antette, föylerde ve etiketlerde.
#[derive(Clone, Debug, Default)]
pub struct Brand {
    pub company: String,
    pub contact: String,
    /// Vergi, MERSİS ve sicil bilgisi: listelerin altında.
    pub legal: String,
    pub logo: Option<Arc<Image>>,
    /// Föylerin başlık çizgisi.
    pub accent: Option<Rgb>,
    /// Firmaya özel antet alanı: (ad, değer).
    pub extra: Option<(String, String)>,
}

/// Antet alanları. Zorunlu olanlar [`FIELDS`] içinde işaretlidir.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Title {
    pub owner: String,
    pub number: String,
    pub date: String,
    pub sheet: String,
    pub title: String,
    pub approved_by: String,
    pub drawn_by: String,
    pub kind: String,
    pub revision: String,
    pub sheets: String,
    pub language: String,
    pub subtitle: String,
    pub department: String,
    pub technical: String,
    pub class: String,
    pub status: String,
}

/// (alan, en çok karakter, zorunlu mu); 0 sınırsız.
pub const FIELDS: [(&str, usize, bool); 16] = [
    ("owner", 0, true),
    ("number", 16, true),
    ("date", 10, true),
    ("sheet", 4, true),
    ("title", 25, true),
    ("approved_by", 20, true),
    ("drawn_by", 20, true),
    ("kind", 30, true),
    ("revision", 2, false),
    ("sheets", 4, false),
    ("language", 4, false),
    ("subtitle", 50, false),
    ("department", 10, false),
    ("technical", 20, false),
    ("class", 0, false),
    ("status", 20, false),
];

impl Title {
    pub fn get(&self, field: &str) -> &str {
        match field {
            "owner" => &self.owner,
            "number" => &self.number,
            "date" => &self.date,
            "sheet" => &self.sheet,
            "title" => &self.title,
            "approved_by" => &self.approved_by,
            "drawn_by" => &self.drawn_by,
            "kind" => &self.kind,
            "revision" => &self.revision,
            "sheets" => &self.sheets,
            "language" => &self.language,
            "subtitle" => &self.subtitle,
            "department" => &self.department,
            "technical" => &self.technical,
            "class" => &self.class,
            "status" => &self.status,
            _ => "",
        }
    }

    /// Boş kalan zorunlu alanlar.
    pub fn missing(&self) -> Vec<&'static str> {
        FIELDS.iter().filter(|f| f.2 && self.get(f.0).trim().is_empty()).map(|f| f.0).collect()
    }
}

/// Çizim alanı ve kâğıt.
pub struct Frame {
    pub page: Page,
    /// Çerçevenin içi: `[x0, y0, x1, y1]`.
    pub inner: [f64; 4],
    pub paper: Paper,
    pub portrait: bool,
    pub lang: Lang,
    full: bool,
}

pub const BLOCK: [f64; 2] = [180.0, 40.0];

impl Frame {
    /// `full`: teknik resim çerçevesi (bölge ızgarası, kırpma işaretleri); kapalıysa sade föy.
    pub fn new(paper: Paper, portrait: bool, full: bool, lang: Lang) -> Self {
        let [long, short] = paper.size();
        let [w, h] = if portrait { [short, long] } else { [long, short] };
        let mut page = Page::new(w, h);
        let (left, edge) = if paper.ansi() { (12.7, 12.7) } else { (20.0, 10.0) };
        let inner = [left, edge, w - edge, h - edge];
        if full {
            grid(&mut page, inner, paper.small());
            for (x, y, sx, sy) in [(0.0, 0.0, 1.0, 1.0), (w, 0.0, -1.0, 1.0), (w, h, -1.0, -1.0), (0.0, h, 1.0, -1.0)] {
                let at = |a: f64, b: f64| [x + sx * a, y + sy * b];
                page.poly(&[at(0.0, 0.0), at(10.0, 0.0), at(10.0, 5.0), at(5.0, 5.0), at(5.0, 10.0), at(0.0, 10.0)], true, Some(BLACK), None);
            }
        }
        // Merkez işaretleri: ızgara kenarından çerçevenin 5 mm içine. Föyde içerideki bilgi
        // bölmesine girmez, çerçevede biter.
        let (cx, cy, k) = (w / 2.0, h / 2.0, if full { 5.0 } else { 0.0 });
        for (a, b) in [
            ([cx, edge - 5.0], [cx, edge + k]),
            ([cx, h - edge - k], [cx, h - edge + 5.0]),
            ([left - 5.0, cy], [left + k, cy]),
            ([w - edge - k, cy], [w - edge + 5.0, cy]),
        ] {
            page.line(a, b, pen(0.7));
        }
        page.rect(inner[0], inner[1], inner[2] - inner[0], inner[3] - inner[1], None, Some(pen(0.7)));
        // "ANSI C" bölge kutusuna sığmaz; geniş kenar boşluğunda ızgaranın altına yazılır.
        let below = if paper.ansi() { 8.7 } else { 3.7 };
        page.text(Text::new(inner[2] - 1.0, h - edge + below, 3.5, paper.name()).right());
        Self { page, inner, paper, portrait, lang, full }
    }

    /// Antet; sol üst köşesini döndürür.
    pub fn title(&mut self, t: &Title, brand: &Brand) -> Point {
        if self.paper.ansi() {
            return self.asme(t, brand);
        }
        let (x, y) = (self.inner[2] - BLOCK[0], self.inner[3] - BLOCK[1]);
        let (p, l) = (&mut self.page, self.lang);
        p.rect(x, y, BLOCK[0], BLOCK[1], Some(WHITE), None);
        // Firma: logo solda, ad ve iletişim sağında.
        cell(p, [x, y, 60.0, 22.0], l.of("Firma", "Legal owner", "Firma"), "", 3.0);
        let mut left = x + 1.5;
        if let Some(logo) = &brand.logo {
            let size = logo.inside(if t.owner.is_empty() { 57.0 } else { 22.0 }, 16.5);
            p.image([left, y + 4.0 + (16.5 - size[1]) / 2.0], size, logo);
            left += size[0] + 2.0;
        }
        let room = x + 58.8 - left;
        let name = wrap(&t.owner, 3.6, true, room);
        let contact: Vec<String> = wrap(&brand.contact, 2.1, false, room).iter().map(|s| s.trim_end_matches([' ', '·']).to_owned()).collect();
        let mut at = y + 7.4;
        for line in name.iter().take(2) {
            p.text(Text::new(left, at, 3.6, line).bold(true).within(room));
            at += 4.2;
        }
        for line in contact.iter().take(((y + 21.6 - at) / 2.7 + 1.0).max(0.0) as usize) {
            p.text(Text::new(left, at - 0.4, 2.1, line).color(GRAY).within(room));
            at += 2.7;
        }
        let page = if t.sheets.is_empty() { t.sheet.clone() } else { format!("{} / {}", t.sheet, t.sheets) };
        let date = crate::table::date(&t.date, l);
        let extra = brand.extra.clone().unwrap_or_default();
        cell(p, [x + 60.0, y, 75.0, 13.0], l.of("Başlık", "Title", "Titel"), &t.title, 5.0);
        cell(p, [x + 60.0, y + 13.0, 75.0, 9.0], l.of("Ek başlık", "Supplementary title", "Zusätzlicher Titel"), &t.subtitle, 3.0);
        cell(
            p,
            [x + 135.0, y, 45.0, 13.0],
            if self.full { l.of("Resim no", "Drawing no.", "Zeichnungs-Nr.") } else { l.of("Belge no", "Document no.", "Dokument-Nr.") },
            &t.number,
            5.0,
        );
        cell(p, [x + 135.0, y + 13.0, 13.0, 9.0], l.of("Rev.", "Rev.", "Rev."), &t.revision, 3.4);
        cell(p, [x + 148.0, y + 13.0, 32.0, 9.0], l.of("Yayın tarihi", "Date of issue", "Ausgabedatum"), &date, 3.4);
        cell(p, [x, y + 22.0, 30.0, 9.0], l.of("Çizen", "Creator", "Erstellt durch"), &t.drawn_by, 3.0);
        cell(p, [x + 30.0, y + 22.0, 30.0, 9.0], l.of("Onaylayan", "Approval person", "Genehmigt von"), &t.approved_by, 3.0);
        cell(p, [x + 60.0, y + 22.0, 45.0, 9.0], l.of("Belge türü", "Document type", "Dokumentenart"), &t.kind, 3.0);
        cell(p, [x + 105.0, y + 22.0, 30.0, 9.0], l.of("Durum", "Document status", "Dokumentenstatus"), &t.status, 3.0);
        cell(p, [x + 135.0, y + 22.0, 13.0, 9.0], l.of("Dil", "Lang.", "Spr."), &t.language, 3.0);
        cell(p, [x + 148.0, y + 22.0, 32.0, 9.0], l.of("Sayfa", "Sheet", "Blatt"), &page, 3.4);
        cell(p, [x, y + 31.0, 30.0, 9.0], l.of("Bölüm", "Department", "Abteilung"), &t.department, 3.0);
        cell(p, [x + 30.0, y + 31.0, 30.0, 9.0], l.of("Teknik sorumlu", "Technical reference", "Technische Referenz"), &t.technical, 3.0);
        cell(
            p,
            [x + 60.0, y + 31.0, 75.0, 9.0],
            l.of("Sınıf / anahtar sözcük", "Classification / key words", "Klassifikation / Schlüsselwörter"),
            &t.class,
            3.0,
        );
        cell(p, [x + 135.0, y + 31.0, 45.0, 9.0], &extra.0, &extra.1, 3.0);
        p.rect(x, y, BLOCK[0], BLOCK[1], None, Some(pen(0.7)));
        [x, y]
    }
}

impl Frame {
    /// ASME düzeninde antet: firma üstte, başlık altında; altta boyut, resim no ve revizyon.
    /// Dış ölçüsü ISO antetiyle aynıdır, çizim alanı değişmez.
    fn asme(&mut self, t: &Title, brand: &Brand) -> Point {
        let (x, y) = (self.inner[2] - BLOCK[0], self.inner[3] - BLOCK[1]);
        let size = self.paper.name().replace("ANSI ", "");
        let (p, l) = (&mut self.page, self.lang);
        p.rect(x, y, BLOCK[0], BLOCK[1], Some(WHITE), None);
        let date = crate::table::date(&t.date, l);
        let page = if t.sheets.is_empty() { t.sheet.clone() } else { format!("{} / {}", t.sheet, t.sheets) };
        // Sol: hazırlayan ve onaylayan, adları ve tarihleriyle.
        cell(p, [x, y, 60.0, 8.0], l.of("Çizen", "Drawn", "Erstellt"), &t.drawn_by, 3.0);
        cell(p, [x, y + 8.0, 60.0, 8.0], l.of("Teknik sorumlu", "Checked", "Geprüft"), &t.technical, 3.0);
        cell(p, [x, y + 16.0, 60.0, 8.0], l.of("Onaylayan", "Approved", "Genehmigt"), &t.approved_by, 3.0);
        cell(p, [x, y + 24.0, 30.0, 8.0], l.of("Tarih", "Date", "Datum"), &date, 3.0);
        cell(p, [x + 30.0, y + 24.0, 30.0, 8.0], l.of("Durum", "Status", "Status"), &t.status, 3.0);
        cell(p, [x, y + 32.0, 60.0, 8.0], l.of("Belge türü", "Document type", "Dokumentenart"), &t.kind, 3.0);
        // Sağ üst: firma.
        p.rect(x + 60.0, y, 120.0, 13.0, None, Some(pen(0.25)));
        let mut left = x + 62.0;
        if let Some(logo) = &brand.logo {
            let size = logo.inside(26.0, 10.0);
            p.image([left, y + (13.0 - size[1]) / 2.0], size, logo);
            left += size[0] + 2.5;
        }
        p.text(Text::new(left, y + 5.6, 4.0, &t.owner).bold(true).within(x + 178.0 - left));
        p.text(Text::new(left, y + 10.4, 2.1, &brand.contact).color(GRAY).within(x + 178.0 - left));
        let title = [t.title.as_str(), t.subtitle.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        cell(p, [x + 60.0, y + 13.0, 120.0, 11.0], l.of("Başlık", "Title", "Titel"), &title, 4.6);
        cell(p, [x + 60.0, y + 24.0, 12.0, 8.0], l.of("Boyut", "Size", "Format"), &size, 3.8);
        // CAGE kodu yalnız kullanan firmada: ek antet alanı.
        let extra = brand.extra.clone().unwrap_or_default();
        cell(p, [x + 72.0, y + 24.0, 30.0, 8.0], if extra.0.is_empty() { "CAGE" } else { &extra.0 }, &extra.1, 3.0);
        cell(
            p,
            [x + 102.0, y + 24.0, 64.0, 8.0],
            if self.full { l.of("Resim no", "Dwg no.", "Zeichn.-Nr.") } else { l.of("Belge no", "Document no.", "Dokument-Nr.") },
            &t.number,
            4.0,
        );
        cell(p, [x + 166.0, y + 24.0, 14.0, 8.0], l.of("Rev.", "Rev", "Rev."), &t.revision, 3.8);
        cell(p, [x + 60.0, y + 32.0, 42.0, 8.0], l.of("Bölüm", "Department", "Abteilung"), &t.department, 3.0);
        cell(p, [x + 102.0, y + 32.0, 50.0, 8.0], l.of("Sınıf", "Classification", "Klassifikation"), &t.class, 3.0);
        cell(p, [x + 152.0, y + 32.0, 28.0, 8.0], l.of("Sayfa", "Sheet", "Blatt"), &page, 3.4);
        p.rect(x, y, BLOCK[0], BLOCK[1], None, Some(pen(0.7)));
        [x, y]
    }
}

/// Başlığı üstte küçük, değeri altta olan kutu: `[x, y, en, boy]`.
pub fn cell(p: &mut Page, [x, y, w, h]: [f64; 4], label: &str, value: &str, size: f64) {
    p.rect(x, y, w, h, None, Some(pen(0.25)));
    p.text(Text::new(x + 1.2, y + 2.7, 2.0, label).color(GRAY).within(w - 2.0));
    p.text(Text::new(x + 1.2, y + h - 1.9, size, value).bold(size > 3.2).within(w - 2.4));
}

/// 50 mm'lik alanlar merkez işaretlerinden başlar; kalan pay uç alanlara kalır. Harfler
/// yukarıdan aşağıya (I ve O yok), sayılar soldan sağa. A4'te yalnız üst ve sağ kenarda.
fn grid(p: &mut Page, [x0, y0, x1, y1]: [f64; 4], small: bool) {
    let (w, h) = (p.width, p.height);
    let thin = pen(0.35);
    let marks = |side: f64| {
        // Alan sayısı çifttir (A0: 24 × 16 … A4: 6 × 4).
        let half = (side / 100.0).round() as i32 - 1;
        let mut at: Vec<f64> = (-half..=half).map(|k| side / 2.0 + 50.0 * f64::from(k)).collect();
        at.insert(0, 0.0);
        at.push(side);
        at
    };
    let letters: Vec<char> = ('A'..='Z').filter(|c| !matches!(c, 'I' | 'O')).collect();
    let (top, left, right, bottom) = (y0 - 5.0, x0 - 5.0, x1 + 5.0, y1 + 5.0);
    if small {
        p.poly(&[[x0, top], [right, top], [right, y1]], false, None, Some(thin));
    } else {
        p.rect(left, top, right - left, bottom - top, None, Some(thin));
    }
    let columns = marks(w);
    for (i, pair) in columns.windows(2).enumerate() {
        let (a, b) = (pair[0].max(x0), pair[1].min(x1));
        let mut edges = vec![(top, y0)];
        if !small {
            edges.push((y1, bottom));
        }
        for (e0, e1) in edges {
            p.text(Text::new((a + b) / 2.0, e1 - 1.3, 3.5, (i + 1).to_string()).center());
            // Orta çizgi zaten merkez işaretidir.
            if i > 0 && (pair[0] - w / 2.0).abs() > 1.0 {
                p.line([pair[0], e0], [pair[0], e1], thin);
            }
        }
    }
    for (i, pair) in marks(h).windows(2).enumerate() {
        let (a, b) = (pair[0].max(y0), pair[1].min(y1));
        let mut edges = vec![(x1, right)];
        if !small {
            edges.push((left, x0));
        }
        for (e0, e1) in edges {
            p.text(Text::new((e0 + e1) / 2.0, (a + b) / 2.0 + 1.25, 3.5, letters[i % letters.len()].to_string()).center());
            if i > 0 && (pair[0] - h / 2.0).abs() > 1.0 {
                p.line([e0, pair[0]], [e1, pair[0]], thin);
            }
        }
    }
}
