//! Uygulama ayarları ve firma bilgisi: kullanıcının veri klasöründe `ayarlar.db`.
use std::{collections::BTreeMap, path::Path};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use snp_cam::Rules;
use snp_host::{WEB, disk};

use crate::{
    cam::Cam,
    cost::Quote,
    project::{Nest, Plate},
};

/// Arayüzün tercihleri; ilk açılış sihirbazı doldurur.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Sihirbaz bitti mi?
    pub ready: bool,
    pub language: String,
    /// `mm` veya `inch`; geometri her zaman milimetre tutulur.
    pub unit: String,
    pub machine: String,
    pub sector: String,
    pub currency: String,
    /// `system`, `light`, `dark`
    pub theme: String,
    /// Yeni projenin başlangıç değerleri.
    pub nest: Nest,
    pub plates: Vec<Plate>,
    pub paper: String,
    /// Basit görünüm: yalnız en gerekli ayarlar.
    pub simple: bool,
    /// Açılışta GitHub'a yeni sürüm sorulsun mu? `None`: kullanıcıya henüz sorulmadı.
    pub updates: Option<bool>,
    pub materials: Vec<Material>,
    pub process: Process,
    /// Yeni teklifin başlangıç değerleri.
    pub quote: Quote,
    /// Takım yolu ve makine kodu.
    pub cam: Cam,
    /// Öbür makine türlerinin kenarda bekleyen değerleri.
    pub parked: BTreeMap<String, Parked>,
}

/// Yalnız bir makine türü için doğru olan değerler: plazmanın kerf'i frezenin takım çapı olamaz.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Parked {
    pub table: Vec<Cutting>,
    pub rules: Option<Rules>,
    pub post: String,
    pub props: BTreeMap<String, Map<String, Value>>,
    pub kerf: Option<f64>,
}

impl Settings {
    /// Makine türünü değiştirir; eskisinin değerleri saklanır, yenisininkiler varsa geri gelir.
    pub fn switch(&mut self, to: &str) {
        if self.machine == to {
            return;
        }
        let mut other = self.parked.remove(to).unwrap_or_default();
        std::mem::swap(&mut self.process.table, &mut other.table);
        std::mem::swap(&mut self.cam.rules, &mut other.rules);
        std::mem::swap(&mut self.cam.post, &mut other.post);
        std::mem::swap(&mut self.cam.props, &mut other.props);
        std::mem::swap(&mut self.cam.kerf, &mut other.kerf);
        self.parked.insert(std::mem::replace(&mut self.machine, to.into()), other);
    }
}

/// Malzeme türü; hangi alanların sorulacağını ve ölçülerin anlamını belirler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Levha: plaka ölçüsü ve kalınlık.
    #[default]
    Sheet,
    /// Masif: kaba kalınlık; fire payı eklenir.
    Solid,
    /// Profil, çıta, boru: boy ve yükseklik.
    Profile,
    /// Kenar bandı: kalınlık, rulo eni; metreyle.
    Band,
    Veneer,
    /// Hırdavat: adetle.
    Hardware,
    /// Kumaş veya folyo topu: boy ve en.
    Fabric,
    Leather,
}

/// Fiyatın birimi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Per {
    #[default]
    Kg,
    M2,
    M,
    M3,
    Piece,
    Dm2,
    Lb,
    Ft2,
    Ft,
    Ft3,
}

/// Bir fiyat. Kalınlık ve ölçü boşsa malzemenin bütün plakaları içindir.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Price {
    pub value: f64,
    pub per: Per,
    pub thickness: Option<f64>,
    pub size: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    pub name: String,
    pub kind: Kind,
    /// g/cm³
    pub density: f64,
    /// Damarlı veya yönlü: parçalar varsayılan olarak dönmez.
    pub grain: bool,
    /// Bulunan kalınlıklar ve standart ölçüler (mm).
    pub thicknesses: Vec<f64>,
    pub sizes: Vec<[f64; 2]>,
    pub prices: Vec<Price>,
    /// Hurdanın kilogram fiyatı.
    pub scrap: f64,
    /// Masifte kaba ölçü payı: boy, en, kalınlık (mm).
    pub spare: [f64; 3],
}

/// Kesim tablosunun bir satırı: bir malzeme ve kalınlıkta ölçülmüş veya bilinen değerler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cutting {
    pub material: String,
    pub thickness: f64,
    /// mm/dk
    pub speed: f64,
    /// sn
    pub pierce: f64,
    /// Saatlik gaz tutarı; 0 ise genel değer.
    pub gas: f64,
    /// Ölçülen sürenin hesaplanana oranı.
    pub factor: f64,
    /// Kesik genişliği ve giriş boyu (mm). Buradan aşağıda 0, "yazılmadı" demektir.
    pub kerf: f64,
    pub lead: f64,
    /// Denetleyicideki malzeme numarası.
    pub number: u32,
    /// Torç yüksekliği (mm), gerilim ve akım.
    pub pierce_height: f64,
    pub cut_height: f64,
    pub volts: f64,
    pub amps: f64,
    /// Lazer gücü (%).
    pub power: f64,
}

impl Default for Cutting {
    fn default() -> Self {
        Self {
            material: String::new(),
            thickness: 0.0,
            speed: 0.0,
            pierce: 0.0,
            gas: 0.0,
            factor: 1.0,
            kerf: 0.0,
            lead: 0.0,
            number: 0,
            pierce_height: 0.0,
            cut_height: 0.0,
            volts: 0.0,
            amps: 0.0,
            power: 0.0,
        }
    }
}

/// Karşılaştırmada kullanılan kaba süre ve maliyet değerleri.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Process {
    /// Kesim ve markalama hızı (mm/dk).
    pub speed: f64,
    pub mark: f64,
    /// Bir delme (sn).
    pub pierce: f64,
    /// Boşta hareket hızı (mm/dk).
    pub rapid: f64,
    /// Makine saat ücreti.
    pub hourly: f64,
    /// Artığın, aynı alandaki yeni plakaya göre değeri (0–1).
    pub credit: f64,
    /// Bundan dar kalan parça artık sayılmaz (mm).
    pub remnant: f64,
    /// İvme (mm/s²); 0 ise hesaba katılmaz.
    pub accel: f64,
    /// Kesimler arasında kafanın kalkıp inmesi (sn).
    pub head: f64,
    /// Bir plakanın yüklenmesi (sn).
    pub load: f64,
    /// Ölçülen sürenin hesaplanana oranı; kesim tablosunda satırı olmayan malzemede.
    pub factor: f64,
    /// Saatlik: operatör, gaz, sarf.
    pub operator: f64,
    pub gas: f64,
    pub wear: f64,
    /// Makinenin çektiği güç (kW) ve kilovatsaat fiyatı.
    pub power: f64,
    pub energy: f64,
    /// Kesim metresi ve delme (testerede kesim) başına.
    pub per_metre: f64,
    pub per_pierce: f64,
    /// Parti başına hazırlık tutarı.
    pub setup: f64,
    /// Kenar bandında her kenara eklenen fazlalık (mm).
    pub band_spare: f64,
    pub table: Vec<Cutting>,
}

impl Process {
    /// Kesim tablosunda bu malzeme ve kalınlığın satırı.
    pub fn row(&self, material: &str, thickness: f64) -> Option<&Cutting> {
        let same = |r: &&Cutting| r.material.trim().to_lowercase() == material.trim().to_lowercase() && (r.thickness - thickness).abs() < 0.005;
        self.table.iter().find(same)
    }

    /// Ölçülen süreye göre bulunan düzeltme katsayısı; bu malzemenin satırı yoksa açılır.
    pub fn learn(&mut self, material: &str, thickness: f64, factor: f64) {
        if self.row(material, thickness).is_none() {
            let (speed, pierce) = (self.speed, self.pierce);
            self.table.push(Cutting { material: material.trim().to_owned(), thickness, speed, pierce, ..Default::default() });
        }
        let own = |r: &&mut Cutting| r.material.trim().to_lowercase() == material.trim().to_lowercase() && (r.thickness - thickness).abs() < 0.005;
        self.table.iter_mut().find(own).into_iter().for_each(|r| r.factor = factor);
    }

    pub fn pace(&self, material: &str, thickness: f64) -> snp_export::time::Pace {
        let row = self.row(material, thickness);
        let pick = |v: Option<f64>, other: f64| v.filter(|v| *v > 0.0).unwrap_or(other);
        snp_export::time::Pace {
            cut: pick(row.map(|r| r.speed), self.speed),
            mark: self.mark,
            rapid: self.rapid,
            accel: self.accel,
            pierce: pick(row.map(|r| r.pierce), self.pierce),
            head: self.head,
            factor: pick(row.map(|r| r.factor), pick(Some(self.factor), 1.0)),
        }
    }

    /// Negatif veya sonsuz olmaması gereken bütün sayılar.
    pub fn numbers(&self) -> impl Iterator<Item = f64> + '_ {
        let own = [
            self.speed,
            self.mark,
            self.pierce,
            self.rapid,
            self.hourly,
            self.credit,
            self.remnant,
            self.accel,
            self.head,
            self.load,
            self.factor,
            self.operator,
            self.gas,
            self.wear,
            self.power,
            self.energy,
            self.per_metre,
            self.per_pierce,
            self.setup,
            self.band_spare,
        ];
        own.into_iter().chain(
            self.table
                .iter()
                .flat_map(|r| [r.thickness, r.speed, r.pierce, r.gas, r.factor, r.kerf, r.lead, r.pierce_height, r.cut_height, r.volts, r.amps, r.power]),
        )
    }
}

impl Default for Process {
    fn default() -> Self {
        Self {
            speed: 3000.0,
            mark: 6000.0,
            pierce: 0.8,
            rapid: 30_000.0,
            hourly: 0.0,
            credit: 0.5,
            remnant: 200.0,
            accel: 2000.0,
            head: 0.3,
            load: 60.0,
            factor: 1.0,
            operator: 0.0,
            gas: 0.0,
            wear: 0.0,
            power: 0.0,
            energy: 0.0,
            per_metre: 0.0,
            per_pierce: 0.0,
            setup: 0.0,
            band_spare: 50.0,
            table: vec![],
        }
    }
}

/// Sektör seçilmeden önceki malzeme listesi.
pub fn starters(lang: snp_export::frame::Lang) -> Vec<Material> {
    let list = [
        (("Çelik S235JR", "Steel S235JR", "Stahl S235JR"), 7.85),
        (("Çelik S355", "Steel S355", "Stahl S355"), 7.85),
        (("DKP sac", "Cold rolled steel", "Stahl DC01, kaltgewalzt"), 7.85),
        (("Galvaniz sac", "Galvanised steel", "Stahl, verzinkt"), 7.85),
        (("Paslanmaz 304", "Stainless 304", "Edelstahl 1.4301 (304)"), 7.9),
        (("Paslanmaz 316", "Stainless 316", "Edelstahl 1.4401 (316)"), 7.98),
        (("Alüminyum 5754", "Aluminium 5754", "Aluminium 5754"), 2.67),
        (("Alüminyum 1050", "Aluminium 1050", "Aluminium 1050"), 2.71),
        (("Bakır", "Copper", "Kupfer"), 8.94),
        (("Pirinç", "Brass", "Messing"), 8.5),
        (("MDF", "MDF", "MDF"), 0.75),
        (("Sunta", "Chipboard", "Spanplatte"), 0.65),
        (("Kontrplak", "Plywood", "Sperrholz"), 0.6),
        (("Pleksi (PMMA)", "Acrylic", "Acrylglas"), 1.19),
        (("Dekota (PVC köpük)", "PVC foam board", "PVC-Hartschaumplatte"), 0.55),
        (("Kompozit panel", "Composite panel", "Verbundplatte"), 1.4),
        (("Polikarbonat", "Polycarbonate", "Polycarbonat"), 1.2),
    ];
    list.map(|((tr, en, de), density)| Material { name: lang.of(tr, en, de).into(), density, ..Default::default() }).to_vec()
}

impl Settings {
    pub fn lang(&self) -> snp_export::frame::Lang {
        snp_export::frame::Lang::new(&self.language)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ready: false,
            language: "tr".into(),
            unit: "mm".into(),
            machine: "laser".into(),
            sector: "metal".into(),
            currency: "TRY".into(),
            theme: "system".into(),
            nest: Nest::default(),
            plates: vec![Plate { id: 1, width: 3000.0, height: 1500.0, ..Default::default() }],
            paper: "a4".into(),
            simple: true,
            updates: None,
            materials: starters(snp_export::frame::Lang::Tr),
            process: Process::default(),
            quote: Quote::default(),
            cam: Cam::default(),
            parked: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Company {
    pub name: String,
    pub address: String,
    pub phone: String,
    pub email: String,
    pub tax_office: String,
    pub tax_no: String,
    pub drawn_by: String,
    pub approved_by: String,
    /// MERSİS no
    pub mersis: String,
    /// Ticaret sicil no
    pub registry: String,
    /// Antet ve föy başlığındaki logo: base64 PNG.
    pub logo: String,
    /// Föylerin başlık çizgisi, `#rrggbb`.
    pub accent: String,
    /// Antetin firmaya özel alanı.
    pub extra_name: String,
    pub extra_value: String,
    /// Belge numarası kalıbı: `TR-{yil}-{0000}`. Boşsa `{yil}-{000}`.
    pub number_pattern: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recent {
    pub path: String,
    pub name: String,
}

pub struct Db(Connection);

/// Yükseltmeden önce veritabanının kopyası: `ayarlar.yedek-2.db`.
fn keep(db: &Connection, path: &Path, version: i64) -> Result<()> {
    let copy = path.with_extension(format!("yedek-{version}.db"));
    let temp = disk::beside(&copy);
    disk::remove(&temp).ok();
    db.execute("VACUUM INTO ?1", [temp.to_string_lossy()])?;
    disk::rename(&temp, &copy)?;
    Ok(())
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let db = if WEB {
            // Önceki oturumun ayarlarını sayfa tarayıcının deposundan geri koymuş olabilir.
            let mut db = Connection::open_in_memory()?;
            if let Ok(bytes) = disk::read(path) {
                db.deserialize_read_exact("main", bytes.as_slice(), bytes.len(), false)?;
            }
            db
        } else {
            let db = Connection::open(path).with_context(|| format!("Ayarlar açılamadı: {}", path.display()))?;
            db.pragma_update(None, "journal_mode", "WAL")?;
            db
        };
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        // Eski sürüme dönülebilsin ve yarım kalan yükseltme veriyi götürmesin.
        if !WEB && (1..6).contains(&version) {
            keep(&db, path, version).with_context(|| format!("Ayarların yedeği alınamadı: {}", path.display()))?;
        }
        if version < 1 {
            db.execute_batch(
                "BEGIN;
                CREATE TABLE setting(key TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;
                CREATE TABLE recent(path TEXT PRIMARY KEY, name TEXT NOT NULL, opened INTEGER NOT NULL) STRICT;
                PRAGMA user_version = 1;
                COMMIT;",
            )?;
        }
        if version < 2 {
            db.execute_batch(crate::shop::SCHEMA)?;
        }
        if version < 3 {
            db.execute_batch(crate::machines::SCHEMA)?;
        }
        if version < 4 {
            db.execute_batch(crate::floor::SCHEMA)?;
        }
        if version < 5 {
            db.execute_batch(crate::erp::SCHEMA)?;
        }
        if version < 6 {
            db.execute_batch(crate::watch::SCHEMA)?;
        }
        db.pragma_update(None, "foreign_keys", "ON")?;
        Ok(Self(db))
    }

    /// Veritabanının tamamı ve kaç kez değiştiği; tarayıcı bunu saklar.
    pub fn image(&mut self) -> Result<Vec<u8>> {
        Ok(self.0.serialize("main")?.to_vec())
    }

    pub fn changes(&self) -> u64 {
        self.0.total_changes()
    }

    pub(crate) fn sql(&self) -> &Connection {
        &self.0
    }

    pub fn get<T: Default + for<'a> Deserialize<'a>>(&self, key: &str) -> T {
        let json: Option<String> = self.0.query_row("SELECT json FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten();
        json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    pub fn set(&self, key: &str, value: &impl Serialize) -> Result<()> {
        self.0.execute("INSERT INTO setting VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET json = excluded.json", [key, &serde_json::to_string(value)?])?;
        Ok(())
    }

    pub fn opened(&self, path: &Path, name: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO recent VALUES (?1, ?2, (SELECT coalesce(max(opened), 0) + 1 FROM recent))
             ON CONFLICT(path) DO UPDATE SET name = excluded.name, opened = excluded.opened",
            [&path.to_string_lossy(), name],
        )?;
        self.0.execute("DELETE FROM recent WHERE path NOT IN (SELECT path FROM recent ORDER BY opened DESC LIMIT 12)", [])?;
        Ok(())
    }

    /// Silinmiş veya taşınmış projeler listede çıkmaz.
    pub fn recent(&self) -> Result<Vec<Recent>> {
        let mut q = self.0.prepare("SELECT path, name FROM recent ORDER BY opened DESC")?;
        let rows = q.query_map([], |r| Ok(Recent { path: r.get(0)?, name: r.get(1)? }))?;
        Ok(rows.filter_map(Result::ok).filter(|r| disk::is_file(Path::new(&r.path))).collect())
    }
}
