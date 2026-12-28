//! Ortak alışveriş biçimi: ERP'den gelen iş (`Message`) ve atölyeden dönen sonuç (`Report`).
//!
//! Aynı yapı JSON ve XML olarak yazılır; bağlayıcılar da kendi ERP'lerinin kaydını buna çevirir.
//! Biçimin belgesi `docs/ALISVERIS.md` dosyasıdır; alan adı değişirse sürüm numarası artar.
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// Biçimin adı ve ana sürümü. Yeni isteğe bağlı alan sürümü artırmaz.
pub const SCHEMA: &str = "smartnestpro.exchange/1";
const NAME: &str = "smartnestpro.exchange/";
/// Bir iletideki en çok kayıt; daha büyüğü bölünür.
const MOST: usize = 20_000;

/// Sayı, metin olarak da yazılabilir: XML'de her değer metindir.
fn number<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    match Value::deserialize(d)? {
        Value::Null => Ok(0.0),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) if s.trim().is_empty() => Ok(0.0),
        Value::String(s) => s.trim().parse().map_err(serde::de::Error::custom),
        v => Err(serde::de::Error::custom(format!("{v}: number expected"))),
    }
}

fn maybe<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    match Value::deserialize(d)? {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        v => number(v).map(Some).map_err(serde::de::Error::custom),
    }
}

/// Kimlik sayı olarak da gelebilir: `"id": 42` ile `"id": "42"` aynıdır.
fn text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    match Value::deserialize(d)? {
        Value::Null => Ok(String::new()),
        Value::String(s) => Ok(s.trim().to_owned()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        v => Err(serde::de::Error::custom(format!("{v}: text expected"))),
    }
}

fn yes<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    match Value::deserialize(d)? {
        Value::Null => Ok(false),
        Value::Bool(b) => Ok(b),
        Value::Number(n) => Ok(n.as_f64() == Some(1.0)),
        Value::String(s) if matches!(s.trim(), "true" | "1") => Ok(true),
        Value::String(s) if matches!(s.trim(), "false" | "0" | "") => Ok(false),
        v => Err(serde::de::Error::custom(format!("{v}: true or false expected"))),
    }
}

/// Malzeme yalnız kodla da yazılabilir: `"material": "SAC-3"`.
fn material<'de, D: Deserializer<'de>>(d: D) -> Result<Material, D::Error> {
    match Value::deserialize(d)? {
        Value::Null => Ok(Material::default()),
        Value::String(code) => Ok(Material { code: code.trim().to_owned(), ..Default::default() }),
        v => Material::deserialize(v).map_err(serde::de::Error::custom),
    }
}

/// ERP'den gelen ileti.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    #[serde(deserialize_with = "text")]
    pub schema: String,
    /// Aynı kimlikle ikinci kez gelen ileti işlenmez.
    #[serde(deserialize_with = "text")]
    pub id: String,
    #[serde(deserialize_with = "text")]
    pub created: String,
    pub orders: Vec<Order>,
    pub parts: Vec<Part>,
    pub stock: Vec<Sheet>,
    /// `stock` ERP'deki bütün plakalardır: listede olmayan tükenmiştir.
    #[serde(deserialize_with = "yes")]
    pub stock_complete: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    #[serde(alias = "")]
    Open,
    /// ERP'de tamamlandı veya kapandı.
    Closed,
    Cancelled,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    #[serde(deserialize_with = "text")]
    pub id: String,
    /// Ekranda görünen numara; boşsa kimlik.
    #[serde(deserialize_with = "text")]
    pub number: String,
    pub customer: Customer,
    /// `2026-12-31`
    #[serde(deserialize_with = "text")]
    pub due: String,
    #[serde(deserialize_with = "text")]
    pub note: String,
    pub state: State,
    pub lines: Vec<Line>,
    /// ERP'nin son değişiklik damgası; yalnız bağlayıcılar yazar.
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub stamp: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Customer {
    #[serde(deserialize_with = "text")]
    pub id: String,
    #[serde(deserialize_with = "text")]
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    #[serde(deserialize_with = "text")]
    pub id: String,
    /// `parts` içindeki kimlik.
    #[serde(deserialize_with = "text")]
    pub part: String,
    #[serde(deserialize_with = "number")]
    pub quantity: f64,
    /// Sipariş ilk geldiğinde başka yerde üretilmiş olan adet; kesilecekten düşülür.
    #[serde(deserialize_with = "number")]
    pub done: f64,
    #[serde(deserialize_with = "text")]
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    #[serde(deserialize_with = "text")]
    pub id: String,
    #[serde(deserialize_with = "text")]
    pub code: String,
    #[serde(deserialize_with = "text")]
    pub name: String,
    #[serde(deserialize_with = "text")]
    pub revision: String,
    /// Kesimden sonraki işlem.
    #[serde(deserialize_with = "text")]
    pub next: String,
    #[serde(deserialize_with = "material")]
    pub material: Material,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing: Option<Drawing>,
}

/// ERP'nin malzeme kaydı. Kod eşleme tablosundan çevrilir; malzeme ve kalınlık doğrudan da yazılabilir.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    #[serde(deserialize_with = "text")]
    pub code: String,
    #[serde(deserialize_with = "text")]
    pub name: String,
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub material: String,
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub grade: String,
    /// Milimetre.
    #[serde(deserialize_with = "number", skip_serializing_if = "zero")]
    pub thickness: f64,
}

fn zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Drawing {
    #[serde(deserialize_with = "text")]
    pub name: String,
    /// Klasör alışverişinde, iletinin yanındaki dosya.
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// base64
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub data: String,
    /// Dosyanın ERP'deki damgası. Damga değişmediyse içerik yeniden istenmez.
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub stamp: String,
    #[serde(skip)]
    pub bytes: Option<Vec<u8>>,
}

/// ERP'deki plaka stoğu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    #[serde(deserialize_with = "text")]
    pub id: String,
    #[serde(deserialize_with = "text")]
    pub code: String,
    #[serde(deserialize_with = "material")]
    pub material: Material,
    /// Döküm (parti) numarası.
    #[serde(deserialize_with = "text")]
    pub heat: String,
    /// `unit` biriminde miktar.
    #[serde(deserialize_with = "number")]
    pub count: f64,
    /// ERP'nin yazdığı birim: boşsa plaka; `kg` ve `m2` eşleme tablosuyla plakaya çevrilir.
    #[serde(deserialize_with = "text")]
    pub unit: String,
    #[serde(deserialize_with = "number")]
    pub width: f64,
    #[serde(deserialize_with = "number")]
    pub height: f64,
    /// Bir birimin fiyatı.
    #[serde(deserialize_with = "maybe")]
    pub cost: Option<f64>,
    #[serde(deserialize_with = "text")]
    pub location: String,
}

/// Atölyede ne oldu?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// Yerleşim kesime yayımlandı.
    #[default]
    Released,
    /// Yayım geri alındı.
    Cancelled,
    Cut,
    /// "Kesildi" geri alındı.
    Undone,
}

/// Atölyeden ERP'ye giden sonuç; bir plaka, bir ileti.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub schema: String,
    pub id: String,
    pub created: String,
    pub kind: Event,
    /// Geri alınan iletinin kimliği.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of: String,
    pub program: Program,
    pub sheet: Used,
    pub parts: Vec<Cut>,
    pub remnants: Vec<Rest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Attached>,
    /// Aynı projenin yayımdaki bütün plakaları; yerleşimi tek seferde isteyen ERP'ler için.
    #[serde(skip)]
    pub nest: Vec<Report>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Program {
    pub number: String,
    pub project: String,
    pub material: String,
    pub grade: String,
    pub thickness: f64,
    pub machine: String,
    /// `2026-12-31T14:30:00Z`; ölçülmediyse boş.
    pub started: String,
    pub ended: String,
    /// Ölçülen kesim süresi, duruşlar hariç (sn).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// Hesaplanan süre (sn).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated: Option<f64>,
}

/// Kullanılan plaka.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    /// ERP'nin stok kimliği; plaka ERP'den gelmediyse boş.
    pub id: String,
    pub code: String,
    pub heat: String,
    pub width: f64,
    pub height: f64,
    /// Plakanın parçaya dönüşen payı, 0–1.
    pub r#yield: f64,
    /// Stoktan düşen tam plaka: 1; saklanan bir artık kesildiyse 0.
    pub sheets: f64,
    /// Kullanılan alan ve ağırlık; saklanan artık düşülmüştür. Yoğunluğu bilinmeyen malzemede `kg` 0'dır.
    pub m2: f64,
    pub kg: f64,
    /// Eşleme tablosunda elle yazılan birim ve o birimdeki miktar.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(skip_serializing_if = "zero")]
    pub used: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cut {
    /// ERP'nin sipariş, satır ve parça kimlikleri; parça ERP'den gelmediyse boş.
    pub order: String,
    pub line: String,
    pub part: String,
    pub number: String,
    pub code: String,
    pub name: String,
    /// Sağlam çıkan ve bozulan adet.
    pub good: u32,
    pub scrap: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// Bir parçanın alanı (mm²).
    pub area: f64,
    /// Plakadaki parça alanı içindeki payı, 0–1.
    pub share: f64,
    /// Siparişin istediği malzemenin ERP'deki kodu.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub material: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rest {
    pub code: String,
    pub width: f64,
    pub height: f64,
    /// mm²
    pub area: f64,
    /// Dikdörtgen değilse köşeleri (mm).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<[f64; 2]>,
    pub heat: String,
    pub location: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attached {
    pub name: String,
    /// base64; klasörde dosya iletinin yanındadır ve burası boştur.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub data: String,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

/// İleti neden okunamadı? Arayüz kendi dilinde anlatır.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bad {
    /// JSON veya XML bozuk ya da alan türü yanlış; ayrıntı okuyucunun yanıtı.
    Broken(String),
    /// `schema` yok veya başka bir biçim.
    Foreign(String),
    /// Daha yeni ana sürüm.
    Newer(String),
    /// Zorunlu alan boş: hangi kayıt, hangi alan.
    Empty(String, &'static str),
    /// Değer kabul edilemez: hangi kayıt, hangi alan, yazan.
    Value(String, &'static str, String),
    /// Aynı kimlik iki kez geçiyor.
    Twice(String),
}

impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Bad {}

/// XML'de liste olan kapsayıcılar.
const LISTS: [&str; 4] = ["orders", "lines", "parts", "stock"];

fn of_xml(node: roxmltree::Node) -> Value {
    let mut map = Map::new();
    for a in node.attributes() {
        map.insert(a.name().to_owned(), Value::from(a.value()));
    }
    let children: Vec<_> = node.children().filter(roxmltree::Node::is_element).collect();
    if children.is_empty() && map.is_empty() {
        return Value::from(node.text().unwrap_or_default().trim());
    }
    for c in children {
        let name = c.tag_name().name();
        let v = if LISTS.contains(&name) { c.children().filter(roxmltree::Node::is_element).map(of_xml).collect() } else { of_xml(c) };
        map.insert(name.to_owned(), v);
    }
    Value::Object(map)
}

impl Message {
    /// JSON veya XML ileti; biçim ilk karakterden anlaşılır.
    pub fn read(bytes: &[u8]) -> Result<Self, Bad> {
        let broken = |e: &dyn fmt::Display| Bad::Broken(e.to_string());
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let source = std::str::from_utf8(bytes).map_err(|_| Bad::Broken("UTF-8".into()))?;
        let value = if source.trim_start().starts_with('<') {
            // Belge türü bildirimi okunmaz: kendini çoğaltan varlıklar ve dış dosya yoktur.
            let doc = roxmltree::Document::parse(source).map_err(|e| broken(&e))?;
            of_xml(doc.root_element())
        } else {
            serde_json::from_str(source).map_err(|e| broken(&e))?
        };
        if !value.is_object() {
            return Err(Bad::Foreign(String::new()));
        }
        // Sürüm önce bakılır: yeni sürümün alanları "bozuk" diye anlatılmasın.
        let schema = value["schema"].as_str().unwrap_or_default().trim().to_owned();
        match schema.strip_prefix(NAME).and_then(|v| v.split('.').next()?.parse::<u32>().ok()) {
            None | Some(0) => return Err(Bad::Foreign(schema)),
            Some(1) => {}
            Some(_) => return Err(Bad::Newer(schema)),
        }
        let m: Self = serde_json::from_value(value).map_err(|e| broken(&e))?;
        m.check()?;
        Ok(m)
    }

    /// Kimlikler dolu ve tek, adetler tam sayı, tarih `2026-12-31` biçiminde mi?
    pub fn check(&self) -> Result<(), Bad> {
        fn once<'a>(kind: &str, ids: impl Iterator<Item = &'a str>) -> Result<(), Bad> {
            let mut seen = std::collections::HashSet::new();
            for id in ids {
                if id.is_empty() {
                    return Err(Bad::Empty(kind.into(), "id"));
                }
                if !seen.insert(id) {
                    return Err(Bad::Twice(format!("{kind} {id}")));
                }
            }
            Ok(())
        }
        for (what, n) in [("orders", self.orders.len()), ("parts", self.parts.len()), ("stock", self.stock.len())] {
            if n > MOST {
                return Err(Bad::Value(what.into(), "count", n.to_string()));
            }
        }
        once("order", self.orders.iter().map(|o| o.id.as_str()))?;
        once("part", self.parts.iter().map(|p| p.id.as_str()))?;
        once("sheet", self.stock.iter().map(|s| s.id.as_str()))?;
        for o in &self.orders {
            let at = format!("order {}", o.id);
            once(&format!("{at} line"), o.lines.iter().map(|l| l.id.as_str()))?;
            if !o.due.is_empty() && !dated(&o.due) {
                return Err(Bad::Value(at, "due", o.due.clone()));
            }
            for l in &o.lines {
                let at = format!("{at} line {}", l.id);
                if l.part.is_empty() {
                    return Err(Bad::Empty(at, "part"));
                }
                if !(whole(l.quantity) && (1.0..=1e6).contains(&l.quantity)) {
                    return Err(Bad::Value(at, "quantity", l.quantity.to_string()));
                }
                if !(whole(l.done) && l.done >= 0.0) {
                    return Err(Bad::Value(at, "done", l.done.to_string()));
                }
            }
        }
        for p in &self.parts {
            if !(p.material.thickness.is_finite() && (0.0..=1000.0).contains(&p.material.thickness)) {
                return Err(Bad::Value(format!("part {}", p.id), "thickness", p.material.thickness.to_string()));
            }
        }
        for s in &self.stock {
            let at = format!("sheet {}", s.id);
            for (name, v, most) in [("count", s.count, 1e9), ("width", s.width, 1e5), ("height", s.height, 1e5), ("thickness", s.material.thickness, 1e3)] {
                if !(v.is_finite() && (0.0..=most).contains(&v)) {
                    return Err(Bad::Value(at, name, v.to_string()));
                }
            }
        }
        Ok(())
    }
}

pub fn whole(v: f64) -> bool {
    v.is_finite() && (v - v.round()).abs() < 1e-6
}

/// `2026-12-31`; gün ayın içinde mi diye de bakılır.
pub fn dated(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || b.iter().enumerate().any(|(i, c)| i != 4 && i != 7 && !c.is_ascii_digit()) {
        return false;
    }
    let (y, m, d): (u32, u32, u32) = (s[..4].parse().unwrap_or(0), s[5..7].parse().unwrap_or(0), s[8..].parse().unwrap_or(0));
    let last = match m {
        2 => 28 + u32::from(y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400))),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    y >= 1970 && (1..=last).contains(&d)
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' => out += "&#10;",
            '\t' => out += "&#9;",
            // XML 1.0'da yeri olmayan denetim karakterleri.
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Listenin bir ögesinin XML adı.
fn single(list: &str) -> &str {
    match list {
        "parts" => "part",
        "remnants" => "remnant",
        l => l,
    }
}

fn to_xml(out: &mut String, name: &str, v: &Value, depth: usize) {
    let pad = "  ".repeat(depth);
    let Value::Object(map) = v else { return };
    *out += &format!("{pad}<{name}");
    let mut inner = String::new();
    for (k, v) in map {
        match v {
            Value::Null => {}
            Value::String(s) => *out += &format!(" {k}=\"{}\"", escape(s)),
            Value::Number(_) | Value::Bool(_) => *out += &format!(" {k}=\"{v}\""),
            Value::Object(_) => to_xml(&mut inner, k, v, depth + 1),
            Value::Array(list) if k == "outline" => {
                let points: Vec<String> = list.iter().map(|p| format!("{},{}", p[0], p[1])).collect();
                *out += &format!(" {k}=\"{}\"", points.join(" "));
            }
            Value::Array(list) => {
                inner += &format!("{pad}  <{k}>\n");
                list.iter().for_each(|v| to_xml(&mut inner, single(k), v, depth + 2));
                inner += &format!("{pad}  </{k}>\n");
            }
        }
    }
    *out += &if inner.is_empty() { "/>\n".to_owned() } else { format!(">\n{inner}{pad}</{name}>\n") };
}

const COLUMNS: [&str; 31] = [
    "schema",
    "id",
    "created",
    "kind",
    "of",
    "type",
    "program",
    "project",
    "machine",
    "started",
    "ended",
    "seconds",
    "sheet",
    "heat",
    "material",
    "grade",
    "thickness",
    "width",
    "height",
    "sheets",
    "m2",
    "kg",
    "order",
    "line",
    "part",
    "number",
    "code",
    "name",
    "good",
    "scrap",
    "reason",
];

impl Report {
    /// Kullanılan malzemeden `share` payına düşen, ERP'nin biriminde. Birim çevrilemiyorsa yok.
    pub fn amount(&self, unit: &str, share: f64) -> Option<f64> {
        let s = &self.sheet;
        let own = !unit.trim().is_empty() && unit.trim().to_lowercase() == s.unit.trim().to_lowercase();
        let all = match super::Unit::of(unit) {
            _ if own => s.used,
            Some(super::Unit::Sheet) => s.sheets,
            Some(super::Unit::Kg) => s.kg,
            Some(super::Unit::M2) => s.m2,
            None => 0.0,
        };
        (all > 0.0).then_some(all * share)
    }

    pub fn json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    pub fn xml(&self) -> Vec<u8> {
        let mut out = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n".to_owned();
        to_xml(&mut out, "message", &serde_json::to_value(self).unwrap_or_default(), 0);
        out.into_bytes()
    }

    /// Her parça ve artık bir satır (`type`: `part`, `remnant`); ayraç `;`, ondalık `.`.
    pub fn csv(&self) -> Vec<u8> {
        let v = serde_json::to_value(self).unwrap_or_default();
        let cell = |v: &Value| match v {
            Value::Null => String::new(),
            Value::String(s) => {
                if s.contains([';', '"', '\n', '\r']) {
                    format!("\"{}\"", s.replace('"', "\"\""))
                } else {
                    s.clone()
                }
            }
            v => v.to_string(),
        };
        // Hesap tablosu serbest metni formül saymasın; kimliklere dokunulmaz, eşleşme bozulur.
        let free = |v: &Value| match v.as_str() {
            Some(s) if s.starts_with(['=', '+', '-', '@', '\t', '\r']) => cell(&Value::from(format!("'{s}"))),
            _ => cell(v),
        };
        let mut out = COLUMNS.join(";") + "\r\n";
        let (program, sheet) = (&v["program"], &v["sheet"]);
        let mut row = |kind: &str, own: &Value| {
            let cells: Vec<String> = COLUMNS
                .iter()
                .map(|c| match *c {
                    "type" => kind.to_owned(),
                    "program" => cell(&program["number"]),
                    "project" | "machine" => free(&program[*c]),
                    "started" | "ended" | "seconds" | "grade" | "thickness" => cell(&program[*c]),
                    "sheet" if own.is_null() || kind == "part" => cell(&sheet["code"]),
                    "sheet" => String::new(),
                    "heat" => cell(&sheet["heat"]),
                    "material" => cell(own.get("material").filter(|m| m.as_str().is_some_and(|m| !m.is_empty())).unwrap_or(&program["material"])),
                    "width" | "height" => cell(if kind == "remnant" { &own[*c] } else { &sheet[*c] }),
                    "sheets" | "m2" | "kg" if kind == "part" => {
                        let part = own["share"].as_f64().unwrap_or(0.0) * sheet[*c].as_f64().unwrap_or(0.0);
                        ((part * 1e4).round() / 1e4).to_string()
                    }
                    "sheets" | "m2" | "kg" => String::new(),
                    "name" => free(&own[*c]),
                    "order" | "line" | "part" | "number" | "code" | "good" | "scrap" | "reason" => cell(&own[*c]),
                    _ => cell(&v[*c]),
                })
                .collect();
            out += &(cells.join(";") + "\r\n");
        };
        v["parts"].as_array().into_iter().flatten().for_each(|p| row("part", p));
        v["remnants"].as_array().into_iter().flatten().for_each(|r| row("remnant", r));
        out.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{ "schema": "smartnestpro.exchange/1", "id": "42", "created": "2026-12-29T08:00:00Z",
        "orders": [{ "id": 7, "number": "IE-7", "customer": { "id": "M1", "name": "Çelik & Oğlu" }, "due": "2027-01-15",
            "lines": [{ "id": "1", "part": "P1", "quantity": 12 }, { "id": "2", "part": "P2", "quantity": "3", "done": "1" }] }],
        "parts": [{ "id": "P1", "code": "FL-100", "name": "Flanş", "revision": "B", "material": "SAC-3", "drawing": { "name": "a.dxf", "file": "a.dxf" } },
            { "id": "P2", "code": "BR-1", "name": "Braket", "material": { "material": "Çelik", "grade": "S235", "thickness": 3 } }],
        "stock": [{ "id": "S1", "code": "SAC-3", "material": "SAC-3", "heat": "H9", "count": 4, "width": 3000, "height": 1500, "cost": 90.5 }] }"#;
    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
        <message schema="smartnestpro.exchange/1" id="42" created="2026-12-29T08:00:00Z">
          <orders><order id="7" number="IE-7" due="2027-01-15"><customer id="M1"><name>Çelik &amp; Oğlu</name></customer>
            <lines><line id="1" part="P1" quantity="12"/><line id="2"><part>P2</part><quantity>3</quantity><done>1</done></line></lines></order></orders>
          <parts><part id="P1" code="FL-100" name="Flanş" revision="B" material="SAC-3"><drawing name="a.dxf" file="a.dxf"/></part>
            <part id="P2" code="BR-1" name="Braket"><material material="Çelik" grade="S235" thickness="3"/></part></parts>
          <stock><sheet id="S1" code="SAC-3" material="SAC-3" heat="H9" count="4" width="3000" height="1500" cost="90.5"/></stock>
        </message>"#;

    #[test]
    fn json_and_xml_say_the_same() {
        let m = Message::read(JSON.as_bytes()).unwrap();
        assert_eq!(m, Message::read(format!("\u{feff}{XML}").as_bytes()).unwrap());
        assert_eq!((m.orders[0].id.as_str(), m.orders[0].lines[1].quantity, m.orders[0].state), ("7", 3.0, State::Open));
        assert_eq!((m.parts[0].material.code.as_str(), m.parts[1].material.thickness, m.stock[0].cost), ("SAC-3", 3.0, Some(90.5)));
        assert_eq!(m.orders[0].customer.name, "Çelik & Oğlu");
    }

    #[test]
    fn broken_messages_say_why() {
        let with = |from: &str, to: &str| Message::read(JSON.replace(from, to).as_bytes()).unwrap_err();
        assert!(matches!(with("{ \"schema\"", "{ x"), Bad::Broken(_)));
        assert_eq!(with("exchange/1", "exchange/2"), Bad::Newer("smartnestpro.exchange/2".into()));
        assert_eq!(with("smartnestpro.exchange/1", "başka"), Bad::Foreign("başka".into()));
        assert_eq!(with("\"id\": 7", "\"id\": \"\""), Bad::Empty("order".into(), "id"));
        assert_eq!(with("\"quantity\": 12", "\"quantity\": 1.5"), Bad::Value("order 7 line 1".into(), "quantity", "1.5".into()));
        assert_eq!(with("\"id\": \"2\"", "\"id\": \"1\""), Bad::Twice("order 7 line 1".into()));
        assert_eq!(with("2027-01-15", "2027-02-29"), Bad::Value("order 7".into(), "due", "2027-02-29".into()));
        assert!(matches!(with("\"count\": 4", "\"count\": -4"), Bad::Value(_, "count", _)));
        // Varlık bildirimi olan XML hiç açılmaz.
        let bomb = "<!DOCTYPE m [<!ENTITY a \"aaaa\">]><message schema=\"smartnestpro.exchange/1\" id=\"&a;\"/>";
        assert!(matches!(Message::read(bomb.as_bytes()), Err(Bad::Broken(_))));
    }

    #[test]
    fn dates() {
        assert!(dated("2028-02-29") && dated("2026-12-31"));
        assert!(!dated("2026-13-01") && !dated("2026-02-30") && !dated("31.12.2026") && !dated("2026-1-05") && !dated("2026-01-0ş"));
    }

    #[test]
    fn a_report_in_three_formats() {
        let r = Report {
            schema: SCHEMA.into(),
            id: "u1".into(),
            kind: Event::Cut,
            program: Program { number: "N-1".into(), project: "Kapak <b> & \"x\"".into(), thickness: 3.0, seconds: Some(61.0), ..Default::default() },
            sheet: Used { code: "P-1".into(), sheets: 1.0, kg: 25.0, ..Default::default() },
            parts: vec![Cut { order: "7".into(), line: "1".into(), name: "=1+1;x".into(), good: 9, scrap: 1, share: 0.5, ..Default::default() }],
            remnants: vec![Rest { code: "A-1".into(), width: 400.0, height: 300.0, outline: vec![[0.0, 0.0], [400.0, 0.0]], ..Default::default() }],
            ..Default::default()
        };
        let back: Report = serde_json::from_slice(&r.json()).unwrap();
        assert_eq!(back, r);
        let xml = String::from_utf8(r.xml()).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let part = doc.descendants().find(|n| n.has_tag_name("part")).unwrap();
        assert_eq!(
            (part.attribute("good"), doc.descendants().find(|n| n.has_tag_name("program")).unwrap().attribute("project")),
            (Some("9"), Some("Kapak <b> & \"x\""))
        );
        assert!(xml.contains("outline=\"0.0,0.0 400.0,0.0\""), "{xml}");
        let csv = String::from_utf8(r.csv()).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[1].contains(";cut;") && lines[1].contains(";0.5;0;12.5;7;1;") && lines[1].contains(";\"'=1+1;x\";9;1;"), "{csv}");
        assert_eq!((r.amount("Kg", 0.5), r.amount("Nos", 0.5), r.amount("m²", 1.0), r.amount("Tabaka", 1.0)), (Some(12.5), Some(0.5), None, None));
        assert!(lines[2].contains(";remnant;") && lines[2].contains(";400.0;300.0;"), "{csv}");
    }
}
