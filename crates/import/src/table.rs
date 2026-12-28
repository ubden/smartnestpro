//! Parça listesi: CSV, TSV, XLSX, XLS, XLSB ve ODS. Ayraç, kodlama, ondalık işareti, başlık
//! satırı ve sütunların anlamı tahmin edilir; kullanıcı eşlemeyi görür ve düzeltir.
use std::io::Cursor;

use anyhow::{Context, Result, bail, ensure};
use calamine::{Data, Reader as _, SheetVisible, open_workbook_auto_from_rs};
use serde::{Deserialize, Serialize};

const ROWS: usize = 20_000;
const COLUMNS: usize = 100;

/// Bir sütunun anlamı.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Name,
    Code,
    Quantity,
    Width,
    Height,
    Material,
    Thickness,
    File,
    Grain,
    Customer,
    Order,
    Due,
    Note,
}

/// Damar/dönüş sütunundan okunan kural.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    Free,
    Quarter,
    Grain,
    Fixed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Table {
    pub sheets: Vec<String>,
    pub sheet: usize,
    /// Ondalık işareti virgül mü (`12,5`)?
    pub comma: bool,
    pub header: Option<usize>,
    pub map: Vec<Option<Field>>,
    pub rows: Vec<Vec<String>>,
    /// Satır sınırı aşıldığı için okunmayan var.
    pub cut: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    /// Tablodaki satır numarası, 1'den.
    pub line: usize,
    pub name: String,
    pub code: String,
    pub quantity: Option<u32>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub material: String,
    pub thickness: Option<f64>,
    pub file: String,
    pub turn: Option<Turn>,
    pub customer: String,
    pub order: String,
    /// `2026-12-31`
    pub due: String,
    pub note: String,
    /// Dolu ama okunamayan hücreler.
    pub bad: Vec<Field>,
}

/// Uzun olan önce sınanır; ilk sütun kazanır.
const WORDS: &[(Field, &[&str])] = &[
    (
        Field::Quantity,
        &[
            "adet",
            "adedi",
            "miktar",
            "siparis adedi",
            "siparis miktari",
            "toplam adet",
            "parca adedi",
            "qty",
            "quantity",
            "count",
            "pcs",
            "pieces",
            "sayi",
            "stuckzahl",
            "menge",
            "anzahl",
            "anz",
            "stk",
            "stuck",
            "gesamtmenge",
        ],
    ),
    (Field::Width, &["en", "eni", "genislik", "width", "w", "x", "breite"]),
    (Field::Height, &["boy", "boyu", "uzunluk", "yukseklik", "length", "height", "l", "h", "y", "lange", "hohe"]),
    (
        Field::Thickness,
        &[
            "kalinlik",
            "kalinligi",
            "sac kalinligi",
            "malzeme kalinligi",
            "material thickness",
            "et",
            "et kalinligi",
            "kal",
            "thickness",
            "thk",
            "t",
            "dicke",
            "materialdicke",
            "material dicke",
            "blechdicke",
            "starke",
            "materialstarke",
        ],
    ),
    (
        Field::Material,
        &[
            "malzeme",
            "malzeme adi",
            "malzeme cinsi",
            "malzeme kalitesi",
            "material",
            "cins",
            "cinsi",
            "sac cinsi",
            "kalite",
            "grade",
            "werkstoff",
            "materialname",
            "gute",
            "werkstoffgute",
        ],
    ),
    (
        Field::File,
        &[
            "dosya",
            "dosya adi",
            "dosya ismi",
            "cizim dosyasi",
            "file",
            "filename",
            "file name",
            "dxf",
            "dwg",
            "drawing file",
            "datei",
            "dateiname",
            "zeichnungsdatei",
        ],
    ),
    (
        Field::Grain,
        &["damar", "damar yonu", "donus", "yon", "hadde yonu", "desen", "grain", "rotation", "rotate", "maserung", "faserrichtung", "drehung", "walzrichtung"],
    ),
    (
        Field::Due,
        &[
            "termin",
            "termin tarihi",
            "teslim",
            "teslim tarihi",
            "due",
            "due date",
            "delivery",
            "delivery date",
            "tarih",
            "liefertermin",
            "lieferdatum",
            "datum",
        ],
    ),
    (
        Field::Customer,
        &[
            "musteri",
            "musteri adi",
            "firma",
            "firma adi",
            "cari",
            "cari adi",
            "customer",
            "customer name",
            "client",
            "company",
            "kunde",
            "kundenname",
            "auftraggeber",
        ],
    ),
    (
        Field::Order,
        &[
            "siparis",
            "siparis no",
            "siparis numarasi",
            "is emri",
            "is emri no",
            "is no",
            "order",
            "order no",
            "order number",
            "work order",
            "job",
            "job no",
            "po",
            "proje",
            "proje no",
            "auftrag",
            "auftragsnummer",
            "auftragsnr",
            "auftrags nr",
            "auftrag nr",
            "bestellung",
            "bestellnummer",
            "bestellnr",
            "bestell nr",
            "projekt",
            "projekt nr",
        ],
    ),
    (
        Field::Code,
        &[
            "kod",
            "kodu",
            "parca kodu",
            "parca no",
            "parca numarasi",
            "stok kodu",
            "stok no",
            "resim no",
            "cizim no",
            "poz",
            "poz no",
            "code",
            "part no",
            "part number",
            "part code",
            "item no",
            "item code",
            "drawing no",
            "pos",
            "teilenummer",
            "teilenr",
            "teile nr",
            "artikelnummer",
            "artikelnr",
            "artikel nr",
            "zeichnungsnummer",
            "zeichnungsnr",
            "zeichnungs nr",
            "sachnummer",
        ],
    ),
    (
        Field::Name,
        &[
            "ad",
            "adi",
            "isim",
            "parca",
            "parca adi",
            "parca ismi",
            "stok adi",
            "urun",
            "urun adi",
            "tanim",
            "name",
            "part",
            "part name",
            "item",
            "title",
            "bezeichnung",
            "benennung",
            "teil",
            "teilename",
            "artikel",
        ],
    ),
    (
        Field::Note,
        &[
            "not",
            "notlar",
            "aciklama",
            "note",
            "notes",
            "remark",
            "remarks",
            "comment",
            "comments",
            "description",
            "notiz",
            "bemerkung",
            "bemerkungen",
            "anmerkung",
            "anmerkungen",
            "kommentar",
            "beschreibung",
        ],
    ),
];

/// Karşılaştırma için sade metin: küçük harf, Türkçe ve Almanca harfler Latin karşılığı, tek boşluk.
pub fn fold(s: &str) -> String {
    let plain: String = s
        .chars()
        .flat_map(|c| match c {
            'İ' | 'I' | 'ı' => 'i'.to_lowercase(),
            _ => c.to_lowercase(),
        })
        .map(|c| match c {
            'ş' => 's',
            'ğ' => 'g',
            'ü' | 'û' => 'u',
            'ö' => 'o',
            'ç' => 'c',
            'â' | 'ä' => 'a',
            'î' => 'i',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

const UNITS: &[(&str, f64)] = &[("mm", 1.0), ("cm", 10.0), ("inch", 25.4), ("inc", 25.4), ("zoll", 25.4), ("in", 25.4), ("m", 1000.0), ("\"", 25.4)];

/// Başlıktaki birim sözcüğü (`En (cm)`) ve birimsiz başlık.
fn heading(s: &str) -> (String, f64) {
    let words: Vec<String> = fold(s).split(' ').map(str::to_owned).collect();
    let unit = |w: &String| UNITS.iter().find(|u| u.0 == w).map(|u| u.1);
    if words.len() > 1
        && let Some(k) = words.last().and_then(unit)
    {
        return (words[..words.len() - 1].join(" "), k);
    }
    (words.join(" "), 1.0)
}

/// Başlık satırından sütun anlamları; her anlam bir kez kullanılır.
fn guess(header: &[String]) -> Vec<Option<Field>> {
    let mut found: Vec<(usize, usize, Field)> = Vec::new();
    for (i, h) in header.iter().enumerate() {
        let h = format!(" {} ", heading(h).0);
        for (field, words) in WORDS {
            if *field == Field::Order && h.contains(" tarih") {
                continue; // "Sipariş tarihi" sipariş numarası değildir
            }
            let score = words.iter().filter(|w| h.contains(&format!(" {w} "))).map(|w| if h.trim() == *w { 1000 } else { w.len() }).max();
            // Tek harfli sözcük yalnız tam başlıktır.
            found.extend(score.filter(|s| *s > 1).map(|s| (s, i, *field)));
        }
    }
    found.sort_by_key(|(score, i, _)| (std::cmp::Reverse(*score), *i));
    let mut out = vec![None; header.len()];
    for (_, i, field) in found {
        if out[i].is_none() && !out.contains(&Some(field)) {
            out[i] = Some(field);
        }
    }
    out
}

/// Başlıksız tabloda içerikten tahmin: ilk yazı ad, sayılar adet ve ölçü.
fn guess_plain(rows: &[Vec<String>], comma: bool) -> Vec<Option<Field>> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = vec![None; columns];
    let values = |c: usize| -> Vec<&str> { rows.iter().take(200).filter_map(|r| r.get(c)).map(|v| v.trim()).filter(|v| !v.is_empty()).collect() };
    let numeric: Vec<(usize, bool, f64)> = (0..columns)
        .filter_map(|c| {
            let v: Vec<f64> = values(c).iter().map(|v| number(v, comma)).collect::<Option<_>>()?;
            (!v.is_empty()).then(|| (c, v.iter().all(|x| x.fract() == 0.0), v.iter().copied().fold(0.0, f64::max)))
        })
        .collect();
    if let Some(c) = (0..columns).find(|c| !values(*c).is_empty() && numeric.iter().all(|n| n.0 != *c)) {
        out[c] = Some(Field::Name);
    }
    let quantity = if numeric.len() == 2 { None } else { numeric.iter().filter(|n| n.1).min_by(|a, b| a.2.total_cmp(&b.2)).map(|n| n.0) };
    if let Some(c) = quantity {
        out[c] = Some(Field::Quantity);
    }
    if numeric.len() > 1 {
        for (n, field) in numeric.iter().filter(|n| Some(n.0) != quantity).zip([Field::Width, Field::Height]) {
            out[n.0] = Some(field);
        }
    }
    out
}

/// `12,5` · `1.234,56` · `1,234.5` · `100 mm` · `2"`; sonuç mm (birimsizse olduğu gibi).
pub fn number(s: &str, comma: bool) -> Option<f64> {
    let s = s.trim().to_lowercase();
    let end = s.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | '\u{a0}' | ' '))).unwrap_or(s.len());
    let (digits, unit) = (s[..end].trim(), s[end..].trim());
    let k = if unit.is_empty() { 1.0 } else { UNITS.iter().find(|u| u.0 == unit)?.1 };
    let (thousand, decimal) = if comma { ('.', ',') } else { (',', '.') };
    let mut plain: String = digits.chars().filter(|c| !matches!(c, '\u{a0}' | ' ')).collect();
    // İki işaret de varsa sondaki ondalıktır; tek işaret tablonun alışkanlığına göre okunur.
    match (plain.rfind(thousand), plain.rfind(decimal)) {
        (Some(a), Some(b)) if a > b => plain = plain.replace(decimal, "").replace(thousand, "."),
        (Some(a), None) if plain.len() - a != 4 && plain.matches(thousand).count() == 1 => plain = plain.replace(thousand, "."),
        _ => plain = plain.replace(thousand, "").replace(decimal, "."),
    }
    plain.parse::<f64>().ok().map(|v| v * k).filter(|v| v.is_finite())
}

/// Tablonun ondalık alışkanlığı; üç basamaklı tek grup (`1.200`) kararsızdır, sayılmaz.
fn comma_decimal<'a>(cells: impl Iterator<Item = &'a str>, fallback: bool) -> bool {
    let (mut comma, mut point) = (0, 0);
    for s in cells {
        let s = s.trim();
        let digits = s.chars().filter(char::is_ascii_digit).count();
        if digits == 0 || !s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')) {
            continue;
        }
        let (a, b) = (s.rfind(','), s.rfind('.'));
        let tail = |i: usize| s.len() - i - 1;
        match (a, b) {
            (Some(i), None) if tail(i) != 3 && s.matches(',').count() == 1 => comma += 1,
            (None, Some(i)) if tail(i) != 3 && s.matches('.').count() == 1 => point += 1,
            (Some(i), Some(j)) => *(if i > j { &mut comma } else { &mut point }) += 1,
            _ => {}
        }
    }
    if comma == point { fallback } else { comma > point }
}

/// `31.12.2026` · `31/12/26` · `2026-12-31` → `2026-12-31`.
pub fn date(s: &str) -> Option<String> {
    let s = s.split([' ', 'T']).next()?;
    let n: Vec<u32> = s.split(['.', '/', '-']).map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let [a, b, c] = n[..] else { return None };
    let (y, m, d) = if a > 31 {
        (a, b, c)
    } else if b > 12 {
        (c, a, b)
    } else {
        (c, b, a)
    };
    let y = if y < 100 { y + 2000 } else { y };
    ((1..=12).contains(&m) && (1..=31).contains(&d) && (1990..2200).contains(&y)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

fn turn(s: &str) -> Option<Turn> {
    let f = fold(s);
    let has = |words: &[&str]| f.split(' ').any(|w| words.contains(&w));
    if has(&["serbest", "free", "any", "frei"]) {
        Some(Turn::Free)
    } else if has(&["sabit", "fixed", "donmez", "none", "fest", "keine"]) {
        Some(Turn::Fixed)
    } else if has(&["90"]) {
        Some(Turn::Quarter)
    } else if has(&[
        "180", "damar", "damarli", "var", "evet", "yes", "x", "1", "boyuna", "enine", "dikey", "yatay", "grain", "true", "ja", "langs", "quer", "maserung",
    ]) {
        Some(Turn::Grain)
    } else {
        None
    }
}

fn decode(bytes: &[u8]) -> String {
    use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, WINDOWS_1254};
    if let Some((enc, skip)) = Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[skip..]).0.into_owned();
    }
    // BOM'suz UTF-16: her ikinci bayt sıfır.
    let head = &bytes[..bytes.len().min(400)];
    let zeros = |odd: usize| head.iter().skip(odd).step_by(2).filter(|b| **b == 0).count() * 4 > head.len();
    match (zeros(0), zeros(1)) {
        (false, true) => UTF_16LE.decode_without_bom_handling(bytes).0.into_owned(),
        (true, false) => UTF_16BE.decode_without_bom_handling(bytes).0.into_owned(),
        _ => String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| WINDOWS_1254.decode_without_bom_handling(bytes).0.into_owned()),
    }
}

/// RFC 4180: tırnak içinde ayraç, satır sonu ve çift tırnak olabilir.
fn split(text: &str, by: char, limit: usize) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if quoted => cell.push(c),
            c if c == by => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                if rows.len() >= limit {
                    return rows;
                }
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn separator(text: &str) -> char {
    // Ondalık virgüllü listede virgül de düzenli görünür; bu yüzden en son sınanır.
    [';', '\t', '|', ',']
        .into_iter()
        .find(|&by| {
            let sizes: Vec<usize> = split(text, by, 40).iter().filter(|r| r.len() > 1 || !r[0].trim().is_empty()).map(Vec::len).collect();
            let wide = sizes.iter().filter(|n| **n > 1).count();
            wide > 0 && wide * 2 >= sizes.len()
        })
        .unwrap_or(',')
}

/// `sheet` boşsa ilk görünür ve dolu sayfa.
pub fn read(name: &str, bytes: &[u8], sheet: Option<usize>) -> Result<Table> {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    let book = bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    let mut out = if book {
        workbook(bytes, sheet)?
    } else {
        ensure!(!matches!(ext.as_str(), "xlsx" | "xls" | "xlsb" | "ods") || !bytes.contains(&0), "çalışma kitabı açılamadı");
        let text = decode(bytes);
        // Excel'in kendi ayraç bildirimi: `sep=;`
        let (by, text) = match text.strip_prefix("sep=").and_then(|t| Some((t.chars().next()?, t.split_once('\n')?.1))) {
            Some((by, rest)) => (by, rest),
            None => (if ext == "tsv" { '\t' } else { separator(&text) }, text.as_str()),
        };
        let mut rows = split(text, by, ROWS + 1);
        let cut = rows.len() > ROWS;
        rows.truncate(ROWS);
        rows.iter_mut().for_each(|r| r.truncate(COLUMNS));
        let comma = comma_decimal(rows.iter().flatten().map(String::as_str), by != ',');
        Table { sheets: vec![], sheet: 0, comma, header: None, map: vec![], rows, cut }
    };
    ensure!(out.rows.iter().flatten().any(|c| !c.trim().is_empty()), "table_empty");
    let score = |r: &[String]| guess(r).iter().flatten().count();
    let best = out.rows.iter().take(30).enumerate().max_by_key(|(i, r)| (score(r), std::cmp::Reverse(*i))).map(|(i, r)| (i, score(r)));
    out.header = best.filter(|b| b.1 >= 2 || b.1 == 1 && out.rows[b.0].iter().filter(|c| !c.trim().is_empty()).count() == 1).map(|b| b.0);
    out.map = out.guessed(out.header);
    Ok(out)
}

fn workbook(bytes: &[u8], sheet: Option<usize>) -> Result<Table> {
    let mut book = open_workbook_auto_from_rs(Cursor::new(bytes)).ok().context("çalışma kitabı açılamadı; parolalı olabilir")?;
    let sheets = book.sheet_names();
    let visible: Vec<bool> = book.sheets_metadata().iter().map(|s| s.visible == SheetVisible::Visible).collect();
    let mut order: Vec<usize> = (0..sheets.len()).collect();
    order.sort_by_key(|&i| !visible.get(i).copied().unwrap_or(true));
    let wanted = sheet.map_or(order, |s| vec![s]);
    for i in wanted {
        let Some(Ok(range)) = book.worksheet_range_at(i) else { continue };
        if range.is_empty() && sheet.is_none() {
            continue;
        }
        let above = range.start().map_or(0, |s| s.0 as usize).min(1000);
        // Sayı hücresi tablonun ondalık işaretiyle yazılır ki yazı hücreleriyle aynı okunsun.
        let comma = comma_decimal(range.rows().take(ROWS).flatten().filter_map(|c| if let Data::String(s) = c { Some(s.as_str()) } else { None }), false);
        let cell = |c: &Data| match c {
            Data::Empty | Data::Error(_) => String::new(),
            Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_owned(),
            Data::Int(v) => v.to_string(),
            Data::Bool(v) => if *v { "1" } else { "0" }.to_owned(),
            Data::Float(v) => {
                // 0,1 + 0,2 gibi hesap artıkları görünmesin.
                let v = format!("{}", (v * 1e6).round() / 1e6);
                if comma { v.replace('.', ",") } else { v }
            }
            Data::DateTime(d) => {
                let (y, m, d, ..) = d.to_ymd_hms_milli();
                format!("{y:04}-{m:02}-{d:02}")
            }
        };
        let mut rows = vec![vec![]; above];
        rows.extend(range.rows().take(ROWS).map(|r| r.iter().take(COLUMNS).map(cell).collect::<Vec<_>>()));
        return Ok(Table { sheets, sheet: i, comma, header: None, map: vec![], rows, cut: range.get_size().0 > ROWS });
    }
    bail!("table_empty")
}

impl Table {
    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }

    pub fn guessed(&self, header: Option<usize>) -> Vec<Option<Field>> {
        let mut map = match header.and_then(|h| self.rows.get(h)) {
            Some(h) => guess(h),
            None => guess_plain(&self.rows, self.comma),
        };
        map.resize(self.columns(), None);
        map
    }

    /// Aynı düzendeki listeyi tanıyan imza: sade başlıklar.
    pub fn signature(&self, header: Option<usize>) -> String {
        match header.and_then(|h| self.rows.get(h)) {
            Some(h) => h.iter().map(|c| fold(c)).collect::<Vec<_>>().join("|"),
            None => format!("#{}", self.columns()),
        }
    }

    /// Eşlemeye göre dolu satırlar. Adı, kodu, dosyası ve ölçüsü olmayan satır (ara toplam) atlanır.
    pub fn read_rows(&self, header: Option<usize>, map: &[Option<Field>]) -> Vec<Row> {
        let scale: Vec<f64> = (0..map.len()).map(|i| header.and_then(|h| self.rows.get(h)?.get(i)).map_or(1.0, |h| heading(h).1)).collect();
        let from = header.map_or(0, |h| h + 1);
        let mut out = Vec::new();
        for (i, cells) in self.rows.iter().enumerate().skip(from) {
            let mut r = Row { line: i + 1, ..Default::default() };
            for (c, field) in map.iter().enumerate() {
                let (Some(field), Some(v)) = (field, cells.get(c).map(|v| v.trim()).filter(|v| !v.is_empty())) else { continue };
                let text = || v.split_whitespace().collect::<Vec<_>>().join(" ");
                let set = |to: &mut String, value: String| {
                    *to = value;
                    !to.is_empty()
                };
                let measure = |to: &mut Option<f64>| {
                    *to = number(v, self.comma).map(|x| x * scale[c]).filter(|x| *x > 0.0);
                    to.is_some()
                };
                let ok = match field {
                    Field::Name => set(&mut r.name, text()),
                    Field::Code => set(&mut r.code, text()),
                    Field::Material => set(&mut r.material, text()),
                    Field::File => set(&mut r.file, text()),
                    Field::Customer => set(&mut r.customer, text()),
                    Field::Order => set(&mut r.order, text()),
                    Field::Note => set(&mut r.note, text()),
                    Field::Quantity => {
                        let v = v.to_lowercase();
                        let v = v.trim_end_matches(|c: char| c.is_alphabetic() || c == '.' || c == ' ');
                        r.quantity = number(v, self.comma).filter(|n| n.fract() == 0.0 && (0.0..=10_000.0).contains(n)).map(|n| n as u32);
                        r.quantity.is_some()
                    }
                    Field::Width => measure(&mut r.width),
                    Field::Height => measure(&mut r.height),
                    Field::Thickness => measure(&mut r.thickness),
                    Field::Due => set(&mut r.due, date(v).unwrap_or_default()),
                    Field::Grain => {
                        // Anlaşılmayan dönüş yazısı proje varsayılanıdır.
                        r.turn = turn(v);
                        true
                    }
                };
                if !ok {
                    r.bad.push(*field);
                }
            }
            let named = !r.name.is_empty() || !r.code.is_empty() || !r.file.is_empty();
            let sized = r.width.is_some() && r.height.is_some();
            let total = r.code.is_empty()
                && r.file.is_empty()
                && !sized
                && matches!(fold(&r.name).as_str(), "toplam" | "genel toplam" | "ara toplam" | "total" | "subtotal");
            if (named || sized) && !total {
                out.push(r);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Field as F;

    fn rows(t: &Table) -> Vec<Row> {
        t.read_rows(t.header, &t.map)
    }

    /// Türkçe Excel'in "CSV olarak kaydet" çıktısı: noktalı virgül, windows-1254, ondalık virgül.
    #[test]
    fn turkce_excel_csv() {
        let text = "PARÇA LİSTESİ;;;;;;;\r\n\r\nSıra No;Parça Adı;Adet;En (mm);Boy (mm);Malzeme;Kalınlık;Termin Tarihi\r\n\
                    1;Sol yan;4;1.250,5;600;DKP;2;31.12.2026\r\n2;\"Ön; kapak\";2;400;300,25;DKP;1,5;5.1.27\r\n;TOPLAM;6;;;;;\r\n";
        let bytes = encoding_rs::WINDOWS_1254.encode(text).0.into_owned();
        let t = read("liste.csv", &bytes, None).unwrap();
        assert!(t.comma && t.header == Some(2));
        assert_eq!(t.map, [None, Some(F::Name), Some(F::Quantity), Some(F::Width), Some(F::Height), Some(F::Material), Some(F::Thickness), Some(F::Due)]);
        let r = rows(&t);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].line, r[0].name.as_str(), r[0].quantity, r[0].width, r[0].height), (4, "Sol yan", Some(4), Some(1250.5), Some(600.0)));
        assert_eq!((r[1].name.as_str(), r[1].height, r[1].thickness, r[1].due.as_str()), ("Ön; kapak", Some(300.25), Some(1.5), "2027-01-05"));
        assert_eq!(r[0].due, "2026-12-31");
    }

    #[test]
    fn ingilizce_utf16_ve_utf8() {
        let text = "Part No\tDescription\tQty\tWidth (in)\tLength (in)\tFile\tGrain\nA-1\tCover\t3\t1,200.5\t2\ta 1.dxf\tyes\nB-2\t\t1\t4\"\t2 mm\t\tfree\n";
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let bom: Vec<u8> = [0xFF, 0xFE].into_iter().chain(utf16.clone()).collect();
        for bytes in [utf16, bom, text.as_bytes().to_vec(), [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat()] {
            let t = read("list.txt", &bytes, None).unwrap();
            assert_eq!(t.map, [F::Code, F::Note, F::Quantity, F::Width, F::Height, F::File, F::Grain].map(Some));
            let r = rows(&t);
            assert_eq!((r[0].code.as_str(), r[0].quantity, r[0].file.as_str(), r[0].turn), ("A-1", Some(3), "a 1.dxf", Some(Turn::Grain)));
            assert!((r[0].width.unwrap() - 1200.5 * 25.4).abs() < 1e-6 && r[1].turn == Some(Turn::Free));
        }
    }

    #[test]
    fn almanca_excel_csv() {
        let text = "Teile-Nr.;Benennung;Stückzahl;Länge (mm);Breite (mm);Werkstoff;Blechdicke;Kunde;Auftrags-Nr.;Liefertermin;Bemerkung\r\nP-1;Träger;12;1.250,5;300;S235JR;3;Müller;A-7;31.12.2026;entgraten\r\n";
        let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(text);
        let t = read("liste.csv", &bytes, None).unwrap();
        use Field::*;
        let want = [Code, Name, Quantity, Height, Width, Material, Thickness, Customer, Order, Due, Note];
        assert_eq!(t.map, want.map(Some));
        let r = &t.read_rows(t.header, &t.map)[0];
        assert_eq!((r.name.as_str(), r.quantity, r.height, r.width, r.thickness), ("Träger", Some(12), Some(1250.5), Some(300.0), Some(3.0)));
        assert_eq!((r.customer.as_str(), r.order.as_str(), r.due.as_str()), ("Müller", "A-7", "2026-12-31"));
    }

    #[test]
    fn basliksiz_liste_ve_okunamayan_hucre() {
        let t = read("a.csv", b"KAPAK,4,200,300.5\nRAF,12,400,250\n", None).unwrap();
        assert_eq!((t.header, &t.map[..]), (None, &[F::Name, F::Quantity, F::Width, F::Height].map(Some)[..]));
        assert_eq!(rows(&t)[0].height, Some(300.5));
        let t = read("a.csv", "Ad;Adet;En;Boy\nX;iki;10;-5\n".as_bytes(), None).unwrap();
        assert_eq!(rows(&t)[0].bad, [F::Quantity, F::Height]);
        assert!(read("a.csv", b"\n\n;;\n", None).is_err());
    }

    #[test]
    fn sayi_bicimleri() {
        let n = |s, comma| number(s, comma);
        assert_eq!((n("1.234,56", true), n("1,234.56", false), n("1.200", true), n("1.200", false)), (Some(1234.56), Some(1234.56), Some(1200.0), Some(1.2)));
        assert_eq!((n("12.5", true), n("12,5", false), n("10 cm", true), n("2\"", false)), (Some(12.5), Some(12.5), Some(100.0), Some(50.8)));
        assert_eq!((n("3 elma", true), n("", true), n("1 250,5 mm", true)), (None, None, Some(1250.5)));
        assert_eq!((date("5/13/2026"), date("2026-02-30x"), date("31.12.2026")), (Some("2026-05-13".into()), None, Some("2026-12-31".into())));
    }

    #[test]
    fn imza_ayni_duzeni_tanir() {
        let a = read("a.csv", "Parça Adı;ADET\nX;1\n".as_bytes(), None).unwrap();
        let b = read("b.csv", "PARÇA ADI;Adet\nY;5\n".as_bytes(), None).unwrap();
        assert_eq!(a.signature(a.header), b.signature(b.header));
    }
}
