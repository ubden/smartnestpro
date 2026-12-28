//! ERP bağlantıları: sipariş, çizim ve stok okur; kesilen, bozulan ve kullanılanı yazar.
//!
//! Değişmez kurallar:
//! - Yazan her istek bir **adımdır** ([`Steps`]). Biten adım hemen kaydedilir; yarıda kalan ileti
//!   yeniden denenince kaldığı yerden sürer ve aynı kayıt ERP'de ikinci kez açılmaz.
//! - Deneme kipinde hiçbir yazma isteği gitmez; ne yazılacağı adım adım gösterilir.
//! - ERP'nin kendi alanları (sipariş, adet, termin) hiçbir zaman değiştirilmez.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod doc;
mod erpnext;
mod folder;
mod fulcrum;
mod odoo;
mod web;

pub use doc::{Bad, Event, Message, Report};
pub use folder::{Bin, Folders, Format, Found};

use crate::{Error, Fault, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Klasörde JSON, XML ve CSV.
    #[default]
    Folder,
    /// ERP bizim yerel adresimize bağlanır.
    Rest,
    Erpnext,
    Odoo,
    Fulcrum,
}

impl Kind {
    /// Bizim çağırdığımız bir API mi?
    pub fn calls(self) -> bool {
        !matches!(self, Self::Folder | Self::Rest)
    }

    /// Bu ERP hangi olayları alır? Yerleşimi ayrı bir kayıt olarak tutmayana yayım bildirilmez.
    pub fn wants(self, e: Event) -> bool {
        match self {
            Self::Folder | Self::Rest | Self::Fulcrum => true,
            Self::Erpnext | Self::Odoo => matches!(e, Event::Cut | Event::Undone),
        }
    }
}

/// Bir ERP'ye giden yol. Anahtar burada durmaz; `secret` onun kasadaki adıdır.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub kind: Kind,
    /// `https://erp.ornek.com`
    pub url: String,
    /// ERPNext'te API anahtarı (API Key).
    pub user: String,
    /// Odoo'da veritabanı adı; tek veritabanı varsa boş kalabilir.
    pub database: String,
    pub secret: String,
    /// Yalnız bu şirketin kayıtları.
    pub company: String,
    /// Plakaların ürün grubu (ERPNext) veya ürün kategorisi (Odoo). Boşsa stok okunmaz.
    pub group: String,
    /// Kesimin ERP'deki işlem adı; doluysa yalnız bu işlemi olan siparişler gelir.
    pub operation: String,
    /// Yalnız bu depodaki plakalar.
    pub warehouse: String,
    /// Plaka stoğu da okunsun.
    pub stock: bool,
    /// Kayıt taslak bırakılmaz, ERP'de kesinleştirilir.
    pub submit: bool,
    /// Alışveriş klasörü.
    pub folder: String,
    pub format: Format,
    /// Bu bilgisayarın saat dilimi (UTC'den saniye farkı); ERP'nin aynı dilimde olduğu varsayılır.
    #[serde(skip)]
    pub zone: i64,
}

/// Bağlantının daha önce okudukları: değişmeyen kayıt ve çizim yeniden istenmez.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// Açık siparişler: kimlik → damga.
    pub orders: BTreeMap<String, String>,
    /// Açık siparişlerin satır kimlikleri.
    pub lines: BTreeMap<String, Vec<String>>,
    /// Parça → çizimin damgası.
    pub drawings: BTreeMap<String, String>,
    /// Eşlenmiş malzeme kodları.
    pub materials: BTreeSet<String>,
    /// ERP'de taslak bıraktığımız kayıtlar: ileti → adımların sonucu.
    pub drafts: BTreeMap<String, BTreeMap<String, Value>>,
}

/// Okunanlar.
#[derive(Clone, Debug, Default)]
pub struct Intake {
    pub message: Message,
    /// ERP'de hâlâ taslak duran iletiler: stoktan daha düşülmediler.
    pub drafts: BTreeSet<String>,
    /// Çizimi okunamayan parça ve nedeni.
    pub lost: Vec<(String, String)>,
}

/// "Bağlantıyı dene" sonucu.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Hello {
    /// Hangi kullanıcıyla.
    pub user: String,
    pub version: String,
    /// Görülen açık sipariş ve plaka kaydı.
    pub orders: usize,
    pub sheets: Option<usize>,
}

/// ERP'de yapılan işin türü; arayüz kendi dilinde yazar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    /// Üretim hareketi (Stock Entry).
    Entry,
    EntryDelete,
    /// Kaydı kesinleştirme.
    Submit,
    /// Kesin kaydı iptal.
    Revoke,
    JobCard,
    /// Üretilen adet.
    Quantity,
    /// Kullanılan malzeme.
    Material,
    Note,
    Attach,
    WorkOrder,
    Nest,
    Pick,
    Remnants,
    Complete,
    /// Klasöre yazılan dosya.
    File,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub key: String,
    pub what: What,
    /// ERP'deki kayıt: `MFG-WO-2026-00012`.
    pub target: String,
    /// Gönderilen içerik.
    pub body: Value,
}

type Save<'a> = dyn FnMut(&BTreeMap<String, Value>) + 'a;

/// Bir iletinin adımları. `done` her adımdan sonra kaydedilir.
pub struct Steps<'a> {
    /// Deneme kipi: hiçbir yazma isteği gitmez.
    pub dry: bool,
    pub done: BTreeMap<String, Value>,
    /// Geri alınan iletinin adımları.
    pub before: BTreeMap<String, Value>,
    pub log: Vec<Step>,
    save: &'a mut Save<'a>,
}

impl<'a> Steps<'a> {
    pub fn new(dry: bool, done: BTreeMap<String, Value>, before: BTreeMap<String, Value>, save: &'a mut Save<'a>) -> Self {
        Self { dry, done, before, log: vec![], save }
    }

    fn keep(&mut self, key: &str, v: Value) {
        self.done.insert(key.into(), v);
        (self.save)(&self.done);
    }

    /// Adım daha önce bittiyse sonucu; bitmediyse yapar ve kaydeder. Deneme kipinde yalnız not edilir.
    pub fn once(&mut self, key: &str, what: What, target: &str, body: Value, run: impl FnOnce(&Value) -> Result<Value>) -> Result<Value> {
        if let Some(v) = self.done.get(key) {
            return Ok(v.clone());
        }
        let step = Step { key: key.into(), what, target: target.into(), body };
        if self.dry {
            self.log.push(step);
            return Ok(Value::Null);
        }
        let v = run(&step.body)?;
        self.log.push(step);
        self.keep(key, v.clone());
        Ok(v)
    }

    /// Yinelenince iki kez sayan istek için: önce ERP'nin o anki hâli (`before`) kaydedilir, sonra istek
    /// gider. Yanıt kaybolursa sonraki denemede `check` ERP'ye bakar; o da bilemezse adım
    /// [`Fault::Unsure`] ile durur ve kendiliğinden yinelenmez.
    pub fn risky(
        &mut self,
        (key, what, target): (&str, What, &str),
        body: Value,
        before: impl FnOnce() -> Result<Value>,
        check: impl Fn(&Value) -> Result<Seen>,
        run: impl FnOnce(&Value) -> Result<Value>,
    ) -> Result<Value> {
        if let Some(v) = self.done.get(key) {
            return Ok(v.clone());
        }
        let mark = format!("~{key}");
        if self.dry {
            self.log.push(Step { key: key.into(), what, target: target.into(), body });
            return Ok(Value::Null);
        }
        let old = match self.done.get(&mark).cloned() {
            Some(old) => {
                match check(&old)? {
                    Seen::Done(v) => {
                        self.keep(key, v.clone());
                        return Ok(v);
                    }
                    Seen::Same | Seen::Partly => {}
                    Seen::Other => return Err(Error::new(Fault::Unsure, target)),
                }
                old
            }
            None => {
                let now = before()?;
                self.keep(&mark, now.clone());
                now
            }
        };
        match run(&body) {
            Ok(v) => {
                self.log.push(Step { key: key.into(), what, target: target.into(), body });
                self.keep(key, v.clone());
                Ok(v)
            }
            Err(e) => {
                // ERP geri çevirdi ve hiçbir şey değişmedi: sonraki deneme o günkü hâlden başlar.
                if !matches!(e.fault, Fault::Unreachable | Fault::Busy) && matches!(check(&old), Ok(Seen::Same)) {
                    self.done.remove(&mark);
                    (self.save)(&self.done);
                }
                Err(e)
            }
        }
    }

    /// Bir sayıyı `add` kadar değiştirir. Yeni değer önce hesaplanıp kaydedilir ve öyle yazılır; istek
    /// yinelense de ikinci kez eklenmez.
    pub fn shift(
        &mut self,
        at: (&str, What, &str),
        (add, unit): (f64, &str),
        now: impl Fn() -> Result<f64>,
        write: impl Fn(f64) -> Result<()>,
    ) -> Result<Value> {
        let key = at.0;
        if let Some(v) = self.done.get(key) {
            return Ok(v.clone());
        }
        let plan = match self.done.get(&format!("~{key}")) {
            Some(v) => v.clone(),
            None => {
                let from = now()?;
                serde_json::json!({ "from": rounded(from), "to": rounded((from + add).max(0.0)), "add": rounded(add), "unit": unit })
            }
        };
        let (from, to) = (web::real(&plan["from"]), web::real(&plan["to"]));
        // ERP iki basamağa yuvarlayabilir (Odoo: 1,838 kg → 1,84).
        let same = |a: f64, b: f64| (a - b).abs() < 6e-3;
        let check = |_: &Value| {
            Ok(match now()? {
                v if same(v, from) => Seen::Same,
                v if same(v, to) => Seen::Partly,
                _ => Seen::Other,
            })
        };
        self.risky(at, plan.clone(), || Ok(plan.clone()), check, |_| write(to).map(|()| plan.clone()))
    }
}

/// Yanıtı alınamayan isteğin ERP'deki izi.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    Done(Value),
    /// Hiçbir şey değişmemiş.
    Same,
    /// Bir bölümü yazılmış; aynı istek yeniden gönderilebilir.
    Partly,
    /// Başka bir değer var: ne olduğu bilinemez.
    Other,
}

/// Gönderimin sonucu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sent {
    /// ERP'de açılan veya değişen kayıtlar.
    pub names: Vec<String>,
    /// Kayıt ERP'de taslak duruyor, orada onaylanacak.
    pub draft: bool,
    /// ERP'de elle bitirilecek kayıtlar.
    pub manual: Vec<Manual>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manual {
    pub name: String,
    pub why: Why,
}

/// Kayıt neden elle bitirilmeli?
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Sağlam parça çıkmadı; ERP sıfır adetlik üretim kabul etmiyor.
    NoGood,
    /// Kayıt kesinleşmiş; geri alma orada yapılır.
    Posted,
    /// ERP başka bir döküm (parti) ayırdı.
    Lot,
    /// ERP onay penceresi açıyor (eksik adet, farklı tüketim).
    Confirm,
    /// ERP'nin arayüzünde adet eksiltilemiyor.
    Undo,
    /// Kesimi başlamış yerleşim değiştirilemiyor.
    Nest,
    /// Plaka birden çok iş emrine yayılıyor.
    Split,
}

impl Sent {
    fn by_hand(&mut self, name: impl Into<String>, why: Why) {
        self.manual.push(Manual { name: name.into(), why });
    }
}

impl Intake {
    /// ERP'nin kabul edilemeyen kayıtları (kesirli adet, boş kimlik) ayıklanır; biri yüzünden ötekiler durmaz.
    fn tidy(mut self) -> Self {
        let lost = &mut self.lost;
        let mut keep = |name: &str, what: &'static str, ok: bool| {
            if !ok {
                lost.push((name.to_owned(), what.to_owned()));
            }
            ok
        };
        for o in &mut self.message.orders {
            let number = o.number.clone();
            o.lines
                .retain(|l| keep(&number, "quantity", doc::whole(l.quantity) && (1.0..=1e6).contains(&l.quantity) && !l.id.is_empty() && !l.part.is_empty()));
            o.lines.iter_mut().for_each(|l| l.done = l.done.floor().max(0.0));
        }
        self.message.orders.retain(|o| o.state != doc::State::Open || !o.lines.is_empty());
        self.message.stock.retain(|s| keep(&s.code, "count", s.count.is_finite() && (0.0..=1e9).contains(&s.count)));
        self
    }
}

/// Bir ERP'nin çevirmeni.
pub trait Site {
    /// Yalnız okur.
    fn hello(&mut self) -> Result<Hello>;
    fn fetch(&mut self, known: &Known) -> Result<Intake>;
    fn send(&mut self, r: &Report, steps: &mut Steps) -> Result<Sent>;
}

/// Yeni ve değişen kayıtlar.
pub fn fetch(site: &mut dyn Site, known: &Known) -> Result<Intake> {
    site.fetch(known).map(Intake::tidy)
}

pub fn open(setup: &Setup, secret: &str) -> Result<Box<dyn Site>> {
    Ok(match setup.kind {
        Kind::Erpnext => Box::new(erpnext::Erpnext::open(setup, secret)?),
        Kind::Odoo => Box::new(odoo::Odoo::open(setup, secret)?),
        Kind::Fulcrum => Box::new(fulcrum::Fulcrum::open(setup, secret)?),
        Kind::Folder | Kind::Rest => return Err(Error::new(Fault::Address, "")),
    })
}

/// ERP'nin yazdığı birim bizim hesaplayabildiğimiz hangisi?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Sheet,
    Kg,
    M2,
}

/// Metindeki HTML işaretleri: ERP notu HTML olarak saklar.
fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>")
}

impl Unit {
    /// Tanınmayan birimde yok: plaka başına miktar eşleme tablosuna elle yazılır.
    pub fn of(s: &str) -> Option<Self> {
        let s: String = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        Some(match s.as_str() {
            "" | "sheet" | "sheets" | "plaka" | "platte" | "platten" | "tafel" | "nos" | "no" | "unit" | "units" | "piece" | "pieces" | "pcs" | "adet"
            | "ad" | "stk" | "stück" | "ea" | "each" => Self::Sheet,
            "kg" | "kgs" | "kilogram" | "kilograms" | "kilogramm" | "kilo" => Self::Kg,
            "m2" | "m²" | "sqm" | "qm" | "squaremeter" | "squaremeters" | "squaremetre" | "metrekare" | "quadratmeter" => Self::M2,
            _ => return None,
        })
    }
}

/// ERP'de kaydın bizim olduğunu gösteren işaret; yarıda kalan gönderim bununla bulunur.
fn marker(r: &Report) -> String {
    format!("SNP:{}", r.id)
}

/// Kayda yazılan okunur not. ERP kullanıcısının dili bilinmez; alan adları İngilizcedir.
fn note(r: &Report, lines: &[&doc::Cut]) -> String {
    let (p, s) = (&r.program, &r.sheet);
    let mut out = format!("SmartNestPro {} ({})", p.number, p.project);
    if !p.machine.is_empty() {
        out += &format!(", {}", p.machine);
    }
    out += &format!("\nSheet: {} {}x{} mm", s.code, s.width, s.height);
    if !s.heat.is_empty() {
        out += &format!(", heat {}", s.heat);
    }
    out += &format!(", yield {:.1} %", s.r#yield * 100.0);
    for l in lines {
        out += &format!("\n{}: good {}, scrap {}", if l.code.is_empty() { &l.name } else { &l.code }, l.good, l.scrap);
        if !l.reason.is_empty() {
            out += &format!(" ({})", l.reason);
        }
    }
    if s.kg > 0.0 {
        out += &format!("\nMaterial used, whole sheet: {:.2} kg", s.kg);
    }
    for x in &r.remnants {
        out += &format!("\nRemnant: {} {}x{} mm", x.code, x.width.round(), x.height.round());
    }
    if let Some(t) = p.seconds.or(p.estimated) {
        out += &format!("\nTime: {:.0} min{}", (t / 60.0).max(1.0), if p.seconds.is_some() { "" } else { " (estimated)" });
    }
    out + &format!("\n{}", marker(r))
}

fn rounded(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Raporun satırları ERP'nin siparişine göre; ERP'den gelmeyen satırlar dışarıda kalır.
fn by_order(r: &Report) -> BTreeMap<&str, Vec<&doc::Cut>> {
    let mut out: BTreeMap<&str, Vec<&doc::Cut>> = BTreeMap::new();
    for p in r.parts.iter().filter(|p| !p.order.is_empty()) {
        out.entry(p.order.as_str()).or_default().push(p);
    }
    out
}

/// Dosya adında veya adında çizim uzantısı var mı?
fn drawn(name: &str) -> bool {
    let n = name.to_lowercase();
    [".dxf", ".dwg", ".svg"].iter().any(|e| n.ends_with(e))
}

/// Birden çok çizimde önce DXF, sonra SVG; DWG son çare.
fn rank(name: &str) -> u8 {
    let n = name.to_lowercase();
    if n.ends_with(".dxf") {
        0
    } else if n.ends_with(".svg") {
        1
    } else {
        2
    }
}
