//! Genel tablo: kesim listesi, stok ve sipariş özetleri aynı tablodan XLSX, CSV ve PDF olur.
use anyhow::{Context, Result};
use rust_xlsxwriter::{Color, DocProperties, ExcelDateTime, Format, FormatAlign, FormatBorder, Formula, Workbook};
use serde::{Deserialize, Serialize};

use crate::frame::Lang;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Text,
    Integer,
    /// Virgülden sonraki basamak sayısı.
    Number(u8),
    /// Hücre `2026-12-31` biçiminde yazıdır; tabloda gerçek tarih olur.
    Date,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    /// Alta toplam satırı yazılır.
    pub sum: bool,
    /// Toplanırken çarpılacak adet sütununun adı: parça başına değerlerde.
    pub by: Option<String>,
}

impl Column {
    pub fn new(name: impl Into<String>, kind: Kind) -> Self {
        Self { name: name.into(), kind, sum: false, by: None }
    }
    pub fn sum(self) -> Self {
        Self { sum: true, ..self }
    }
    pub fn sum_by(self, quantity: impl Into<String>) -> Self {
        Self { sum: true, by: Some(quantity.into()), ..self }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Empty,
    Number(f64),
    Text(String),
}

impl From<&str> for Cell {
    fn from(v: &str) -> Self {
        if v.is_empty() { Self::Empty } else { Self::Text(v.into()) }
    }
}
impl From<String> for Cell {
    fn from(v: String) -> Self {
        v.as_str().into()
    }
}
impl From<f64> for Cell {
    fn from(v: f64) -> Self {
        if v.is_finite() { Self::Number(v) } else { Self::Empty }
    }
}
impl From<usize> for Cell {
    fn from(v: usize) -> Self {
        Self::Number(v as f64)
    }
}
impl<T: Into<Cell>> From<Option<T>> for Cell {
    fn from(v: Option<T>) -> Self {
        v.map_or(Self::Empty, Into::into)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Table {
    pub title: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
}

/// Sondaki gereksiz sıfırlar olmadan, dilin ondalık ayracıyla.
pub fn number(v: f64, digits: u8, lang: Lang) -> String {
    let s = format!("{v:.*}", usize::from(digits));
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    let s = if s == "-0" { "0" } else { s };
    if lang == Lang::En { s.to_owned() } else { s.replace('.', ",") }
}

/// `2026-12-31` → `31.12.2026`; İngilizcede ISO biçimi kalır. Tanınmayan yazı değişmez.
pub fn date(v: &str, lang: Lang) -> String {
    match (split_date(v), lang) {
        (Some((y, m, d)), Lang::Tr | Lang::De) => format!("{d:02}.{m:02}.{y}"),
        _ => v.to_owned(),
    }
}

fn split_date(v: &str) -> Option<(u16, u8, u8)> {
    let mut p = v.split('-');
    let out = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    (p.next().is_none() && (1900..=9999).contains(&out.0) && (1..=12).contains(&out.1) && (1..=31).contains(&out.2)).then_some(out)
}

impl Table {
    /// Hücrenin okunur yazısı (PDF ve CSV).
    pub fn show(&self, row: usize, column: usize, lang: Lang) -> String {
        let kind = self.columns[column].kind;
        match self.rows[row].get(column) {
            Some(Cell::Number(v)) => number(*v, if let Kind::Number(n) = kind { n } else { 0 }, lang),
            Some(Cell::Text(t)) if kind == Kind::Date => date(t, lang),
            Some(Cell::Text(t)) => t.clone(),
            _ => String::new(),
        }
    }

    pub fn total(&self, column: usize) -> Option<f64> {
        let get = |r: &[Cell], c: usize| if let Some(Cell::Number(v)) = r.get(c) { *v } else { 0.0 };
        let by = self.quantity(column);
        self.columns[column].sum.then(|| self.rows.iter().map(|r| get(r, column) * by.map_or(1.0, |b| get(r, b))).sum())
    }

    fn quantity(&self, column: usize) -> Option<usize> {
        let by = self.columns[column].by.as_ref()?;
        self.columns.iter().position(|c| c.name == *by)
    }

    /// Bütün hücreleri boş sütunları atar.
    pub fn without_empty(mut self) -> Self {
        let keep: Vec<bool> = (0..self.columns.len()).map(|c| self.rows.iter().any(|r| r.get(c).is_some_and(|v| *v != Cell::Empty))).collect();
        let mut k = keep.iter();
        self.columns.retain(|_| *k.next().unwrap_or(&true));
        for r in &mut self.rows {
            let mut k = keep.iter();
            r.retain(|_| *k.next().unwrap_or(&true));
        }
        self
    }

    /// Başında BOM olan UTF-8. Türkçede ve Almancada ayraç `;`, ondalık `,`: o dildeki Excel çift tıkla doğru açar.
    pub fn csv(&self, lang: Lang) -> Vec<u8> {
        let split = if lang == Lang::En { ',' } else { ';' };
        let quote = |s: &str| if s.contains([split, '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_owned() };
        let split = split.to_string();
        let mut out = String::from("\u{feff}");
        out += &(self.columns.iter().map(|c| quote(&harmless(&c.name))).collect::<Vec<_>>().join(&split) + "\r\n");
        for (i, r) in self.rows.iter().enumerate() {
            let cell = |c: usize| match r.get(c) {
                Some(Cell::Text(_)) => quote(&harmless(&self.show(i, c, lang))),
                _ => self.show(i, c, lang),
            };
            out += &((0..self.columns.len()).map(cell).collect::<Vec<_>>().join(&split) + "\r\n");
        }
        out.into_bytes()
    }
}

/// Excel `=`, `@`, `+`, `-` ile başlayan yazıyı formül sayar; dışarıdan gelen ad komut çalıştırmasın.
fn harmless(s: &str) -> String {
    let plain = |s: &str| s.chars().all(|c| c.is_ascii_digit() || " .,()/-".contains(c));
    let risky = match s.chars().next() {
        Some('=' | '@' | '\t' | '\r') => true,
        Some('+' | '-') => !plain(&s[1..]),
        _ => false,
    };
    if risky { format!("'{s}") } else { s.to_owned() }
}

/// Her tablo bir çalışma sayfası olur. Yazılar yazı olarak kaydedilir; formül çalışmaz.
pub fn xlsx(tables: &[Table], author: &str, lang: Lang) -> Result<Vec<u8>> {
    let mut book = Workbook::new();
    let title = tables.first().map_or("", |t| t.title.as_str());
    book.set_properties(&DocProperties::new().set_title(title).set_author(author).set_comment("SmartNestPro"));
    let line = Color::RGB(0xC8CDD3);
    let head = Format::new().set_bold().set_background_color(Color::RGB(0xE8ECF1)).set_border_bottom(FormatBorder::Thin).set_border_bottom_color(line);
    let mut names: Vec<String> = Vec::new();
    for t in tables {
        let sheet = book.add_worksheet();
        let mut name: String = t.title.chars().filter(|c| !"[]:*?/\\'".contains(*c) && !c.is_control()).take(28).collect();
        if name.trim().is_empty() {
            name = "Tablo".into();
        }
        let same = names.iter().filter(|n| n.to_lowercase() == name.to_lowercase()).count();
        names.push(name.clone());
        sheet.set_name(if same > 0 { format!("{name} {}", same + 1) } else { name })?;
        for (c, col) in t.columns.iter().enumerate() {
            let c = u16::try_from(c).context("çok fazla sütun")?;
            let number = match col.kind {
                Kind::Integer => "#,##0".to_owned(),
                Kind::Number(0) => "#,##0".to_owned(),
                Kind::Number(n) => format!("#,##0.{}", "0".repeat(n.into())),
                Kind::Date => if lang == Lang::En { "yyyy-mm-dd" } else { "dd.mm.yyyy" }.to_owned(),
                Kind::Text => "@".to_owned(),
            };
            let body = Format::new().set_num_format(&number);
            let align = if matches!(col.kind, Kind::Integer | Kind::Number(_)) { FormatAlign::Right } else { FormatAlign::Left };
            sheet.write_string_with_format(0, c, &col.name, &head.clone().set_align(align))?;
            for (r, row) in t.rows.iter().enumerate() {
                let r = u32::try_from(r + 1).context("çok fazla satır")?;
                match row.get(usize::from(c)) {
                    Some(Cell::Number(v)) => drop(sheet.write_number_with_format(r, c, *v, &body)?),
                    Some(Cell::Text(v)) => match split_date(v).filter(|_| col.kind == Kind::Date).and_then(|(y, m, d)| ExcelDateTime::from_ymd(y, m, d).ok()) {
                        Some(d) => drop(sheet.write_datetime_with_format(r, c, &d, &body)?),
                        None => drop(sheet.write_string_with_format(r, c, v, &body)?),
                    },
                    _ => {}
                }
            }
            if let Some(total) = t.total(c.into()).filter(|_| !t.rows.is_empty()) {
                let r = t.rows.len() as u32 + 1;
                let range = |c: u16| {
                    let letters = rust_xlsxwriter::utility::column_number_to_name(c);
                    format!("{letters}2:{letters}{r}")
                };
                let formula = match t.quantity(c.into()) {
                    Some(by) => format!("=SUMPRODUCT({},{})", range(by as u16), range(c)),
                    None => format!("=SUM({})", range(c)),
                };
                let sum = Formula::new(formula).set_result(total.to_string());
                sheet.write_formula_with_format(r, c, sum, &body.set_bold().set_border_top(FormatBorder::Thin).set_border_top_color(line))?;
            }
        }
        if !t.columns.is_empty() {
            sheet.autofilter(0, 0, t.rows.len() as u32, t.columns.len() as u16 - 1)?;
        }
        sheet.set_freeze_panes(1, 0)?.autofit().set_landscape().set_repeat_rows(0, 0)?;
        sheet.set_paper_size(9).set_print_fit_to_pages(1, 0);
    }
    book.save_to_buffer().context("XLSX yazılamadı")
}
