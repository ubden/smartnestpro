//! Proje: dosyalar, parçalar, plakalar, ayarlar ve son yerleşim. `.snest` tek bir SQLite
//! dosyasıdır; kaynak dosyaları ve parçaların tam geometrisini içinde taşır.
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    sync::{Arc, Mutex},
};

use anyhow::{Result, bail, ensure};
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use snp_engine::{
    Job, Layout, Margins, Metrics, Mode, Open, Part as JobPart, Placement, Polygon, Proof, Repeat, Rotations, Saw, Stock, Terms, Weave,
    remnant::{self, Rest},
    saw,
    worker::EngineKind,
};
use snp_export::Slice;
use snp_geom::{Point, parts::Shape};
use snp_host::{WEB, disk};
use snp_import::{Fix, Op, Settings, Style, Unit, Warning};

use crate::{
    cost::Quote,
    finish::{Finish, Raw, cut_shape},
    lock,
    messages::{Code, fail},
};

/// Dosya biçimi sürümü; yalnız eskiyi bozan değişiklikte artar.
const FORMAT: i64 = 1;
/// "SNPJ": SQLite dosyasının bizim olduğunu gösterir.
const APP_ID: i64 = 0x534e_504a;

/// Geometri ve dosyalar içeriklerinin özetiyle saklanır; geri alma adımları onları paylaşır.
pub type Key = String;

/// FNV-1a, 128 bit. Güvenlik için değil, aynı içeriği tanımak için.
pub fn key(bytes: &[u8]) -> Key {
    let h =
        bytes.iter().fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| (h ^ u128::from(*b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013B));
    format!("{h:032x}")
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Rotation {
    /// Her açı.
    #[default]
    Free,
    /// 90 derecenin katları.
    Quarter,
    /// Damar/desen yönü korunur: 0 ve 180 derece.
    Grain,
    /// Çizimdeki gibi.
    Fixed,
    List {
        degrees: Vec<f64>,
    },
}

impl Rotation {
    fn job(&self) -> Rotations {
        match self {
            Self::Free => Rotations::Free,
            Self::Quarter => Rotations::Step { degrees: 90.0 },
            Self::Grain => Rotations::List { degrees: vec![0.0, 180.0] },
            Self::Fixed => Rotations::List { degrees: vec![0.0] },
            Self::List { degrees } => Rotations::List { degrees: degrees.clone() },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub rotation: Rotation,
    pub mirror: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct File {
    pub id: u32,
    pub name: String,
    pub data: Key,
    pub settings: Settings,
    pub unit: Unit,
    pub styles: Vec<Style>,
    pub fixes: Vec<Fix>,
    pub warnings: Vec<Warning>,
    pub size: [f64; 2],
    /// Kullanıcı ölçüyü gördü ve onayladı.
    pub confirmed: bool,
    /// Kütüphaneden gelen tek parça: çizimdeki sırası. Boşsa çizimin bütün parçaları alınır.
    #[serde(default)]
    pub only: Option<usize>,
    /// Katman işlemleri müşterinin alışkanlığından önerildi.
    #[serde(default)]
    pub habit: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Part {
    pub id: u32,
    pub file: u32,
    pub name: String,
    pub quantity: u32,
    pub shape: Key,
    /// Boşsa proje varsayılanı geçerlidir.
    pub rule: Option<Rule>,
    /// Büyük olan önce yerleşir; 0 olağan.
    #[serde(default)]
    pub priority: i32,
    /// Dolgu parçası: yalnız boşluğa girer, yeni plaka açmaz.
    #[serde(default)]
    pub filler: bool,
    /// Sığdığı kadar: adet yazılmaz, plakaya sığan en çok kopya konur.
    #[serde(default)]
    pub most: bool,
    /// Dosyadaki sırası; dosyadan parça silinse de değişmez.
    #[serde(default)]
    pub nth: Option<usize>,
    #[serde(default)]
    pub tag: Tag,
    /// Kenar bandı, dikiş payı, katta kesim, kalite, desen noktası.
    #[serde(default, skip_serializing_if = "Finish::plain")]
    pub finish: Finish,
    /// Net şekilden farklıysa kesilecek şekil.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<Raw>,
}

impl Part {
    /// Kesilecek şekil.
    pub fn cut(&self) -> &Key {
        self.raw.as_ref().map_or(&self.shape, |r| &r.shape)
    }

    /// Desende eşlenen nokta, kesilecek şeklin koordinatında.
    fn point(&self) -> Option<Point> {
        self.raw.as_ref().map_or(self.finish.point, |r| r.point)
    }
}

/// Parçanın iş bilgileri: yerleşimi etkilemez, listelerde ve belgelerde görünür.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tag {
    /// Parça no
    pub code: String,
    pub revision: String,
    pub customer: String,
    /// Sipariş veya iş emri no
    pub order: String,
    /// `2026-12-31`
    pub due: String,
    /// Sonraki işlem: büküm, boya…
    pub next_op: String,
    pub note: String,
    /// Kütüphanedeki parça.
    pub item: Option<i64>,
    /// Sipariş satırı.
    pub line: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plate {
    pub id: u32,
    pub name: String,
    pub width: f64,
    pub height: f64,
    /// Boşsa sınırsız.
    pub count: Option<u32>,
    /// Stok kaydı; elle yazılan ölçüde boş.
    pub stock: Option<i64>,
    /// Artık: önce bunlar kullanılır.
    pub remnant: bool,
    /// Plaka veya artık kimliği (etiketteki kod).
    pub code: String,
    /// Döküm no
    pub heat: String,
    /// Bir plakanın maliyeti, firmanın para biriminde.
    pub cost: Option<f64>,
    /// Makine tutucuları için ek kenar payı: sol, alt, sağ, üst (mm).
    pub margins: [f64; 4],
    /// Düzensiz artığın dış hattı; boşsa dikdörtgen.
    pub outline: Vec<Point>,
    /// Kusurlu veya yasak bölgeler.
    pub defects: Vec<Vec<Point>>,
    /// Kalitesi düşük bölgeler (deri); işaretsiz yer 1. kalitedir.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<Zone>,
    /// Kumaşın çizgi veya ekose deseni.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weave: Option<Weave>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub grade: u8,
    pub shape: Vec<Point>,
}

/// Malzeme nasıl kesilir?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Lazer, plazma, freze, bıçak: her şekil.
    #[default]
    Shape,
    /// Panel testeresi veya makas: yalnız uçtan uca kesim.
    Saw,
    /// Çubuk, profil, boru: plakanın eni boy, yüksekliği profildir.
    Bar,
    /// Kumaş topu veya folyo rulosu: açık uç x yönündedir.
    Roll,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Nest {
    pub gap: f64,
    pub edge: f64,
    pub seconds: f64,
    pub seed: u64,
    pub repeatable: bool,
    pub rule: Rule,
    /// Kusurlu bölge payı; boşsa kenar payı.
    pub defect: Option<f64>,
    /// Uygun artıklar tükenmeden yeni plaka açılmaz.
    pub remnants_first: bool,
    /// Bu verime (yüzde) ulaşınca arama durur.
    pub target: Option<f64>,
    pub group: Grouping,
    pub method: Method,
    pub saw: Saw,
    /// Testerede parçalar listedeki sırayla çıkar.
    pub ordered: bool,
    /// Aynı yerleşimin yinelenmesi: az program veya üst üste kesim.
    pub repeat: Repeat,
}

impl Nest {
    /// Kenar payı: x ve y yönünde. Çubukta yalnız uçlarda vardır.
    pub fn edges(&self) -> [f64; 2] {
        [self.edge, if self.method == Method::Bar { 0.0 } else { self.edge }]
    }

    /// Testere ve çubukta parça yalnız dik açılarda durur.
    fn turns(&self, r: &Rotation) -> Rotation {
        if *r == Rotation::Free && matches!(self.method, Method::Saw | Method::Bar) { Rotation::Quarter } else { r.clone() }
    }

    /// 0.5 sürümünde olmayan kurallar; hiçbiri kullanılmıyorsa boş.
    fn extra(&self) -> Option<serde_json::Value> {
        let saw = (self.method == Method::Saw).then_some((self.saw, self.ordered));
        (self.method != Method::Shape || self.repeat != Repeat::Off).then(|| serde_json::json!([self.method, saw, self.repeat]))
    }
}

/// Birlikte kalması istenen parçalar ayrı plakalara gider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grouping {
    #[default]
    None,
    Order,
    Customer,
}

impl Default for Nest {
    fn default() -> Self {
        Self {
            gap: 5.0,
            edge: 10.0,
            seconds: 20.0,
            seed: 1,
            repeatable: false,
            rule: Rule::default(),
            defect: None,
            remnants_first: true,
            target: None,
            group: Grouping::None,
            method: Method::Shape,
            saw: Saw::default(),
            ordered: false,
            repeat: Repeat::Off,
        }
    }
}

/// Yerleşimin hesaplandığı andaki parça: proje sonradan değişse de sonuç çizilebilir.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Used {
    pub id: u32,
    pub name: String,
    pub quantity: u32,
    pub shape: Key,
    pub styles: Vec<Style>,
    pub ops: Vec<Op>,
    #[serde(default)]
    pub tag: Tag,
    /// Kabul edilen kalite ve desende eşlenen nokta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<Point>,
}

/// Yayımlanmış plaka: atölyeye verildi, artık değişmez. Aranan yerleşim yalnız kalanı kapsar.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Released {
    pub id: u32,
    /// Program no
    pub number: String,
    pub date: String,
    pub plate: Plate,
    pub parts: Vec<Used>,
    pub placements: Vec<Placement>,
    /// Kesildiyse kesim kaydı.
    #[serde(default)]
    pub cut: Option<i64>,
    /// Atölye veritabanındaki program kaydı.
    #[serde(default)]
    pub program: Option<i64>,
    /// Yayımlandığı andaki ayarlar: kesim yöntemi, boşluk.
    #[serde(default)]
    pub nest: Option<Nest>,
    /// Kesimde bozulan adet: parça numarası ve kaç tane. Atölye kaydından gelir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scrapped: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outcome {
    pub engine: EngineKind,
    pub seconds: f64,
    pub layout: Layout,
    pub metrics: Metrics,
    pub parts: Vec<Used>,
    pub plates: Vec<Plate>,
    /// Hangi girdiyle hesaplandığı; proje değişince sonuç "eski" olur.
    pub input: Key,
    pub blocked: Vec<Blocked>,
    /// Sabit parçalar: (parça, kopya).
    #[serde(default)]
    pub pinned: Vec<(u32, u32)>,
    /// Elle değiştirildi.
    #[serde(default)]
    pub manual: bool,
    /// Plakadan elle çıkarılan kopyalar: (parça, kopya).
    #[serde(default)]
    pub taken: Vec<(u32, u32)>,
    /// Hesaplandığı andaki boşluklar.
    #[serde(default)]
    pub nest: Option<Nest>,
    /// Çubukta: sonuç kanıtlı en iyi mi?
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<Proof>,
}

/// Yan yana karşılaştırılan seçenek: kendi ayarı, plakaları ve sonucu.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scenario {
    pub id: u32,
    pub name: String,
    pub nest: Nest,
    pub plates: Vec<Plate>,
    pub result: Option<Arc<Outcome>>,
    pub stats: Option<Stats>,
}

/// Bir yerleşimin karşılaştırma ölçüleri (mm, mm², sn, kg).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub sheets: usize,
    pub placed: usize,
    pub wanted: usize,
    /// Parça alanı / kullanılan plakaların tam alanı.
    pub share: f64,
    /// Parça alanı / kalan uç düşülmüş malzeme.
    pub utilization: f64,
    pub cut: f64,
    pub pierces: usize,
    pub seconds: f64,
    /// Yeniden kullanılabilir artık: alanı ve parasal değeri.
    pub remnant: f64,
    pub remnant_value: Option<f64>,
    pub cost: Option<f64>,
    /// Farklı yerleşim (program) sayısı.
    pub programs: usize,
}

/// Adlandırılmış sürüm: projenin o anki hâli.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub id: u32,
    pub name: String,
    pub date: String,
    pub project: Arc<Project>,
}

/// Yerleşmeyen parça ve nedeni.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Missing {
    pub part: u32,
    pub count: u32,
    pub reason: Reason,
    pub need: Option<[f64; 2]>,
    /// Plaka çevrilse sığardı.
    pub turned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Hiçbir plakaya sığmıyor.
    Size,
    /// İzinli açılarda sığmıyor, dönebilse sığar.
    Angle,
    Stock,
    Time,
    /// Dolgu parçasına boşluk kalmadı.
    Space,
    Manual,
}

/// Motorlara verilecek iş; `fine` son denetimdeki ince çokgenlerdir.
pub struct Work {
    pub job: Job,
    pub fine: Job,
    pub terms: Terms,
    pub pinned: Vec<(u32, u32)>,
}

/// Yeni aramada eldeki yerleşimden ne korunur?
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// Yalnız sabitlenenler.
    Pinned,
    /// Yerleşmiş her parça; yalnız eksikler aranır.
    All,
}

/// Aramaya hiç girmeyen parça.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blocked {
    pub part: u32,
    /// Parçanın sığabileceği en küçük kutu.
    pub need: [f64; 2],
    /// Plaka 90 derece çevrilse sığardı.
    pub turned: bool,
    /// Serbest dönebilse sığardı.
    #[serde(default)]
    pub angle: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Project {
    /// Atölye veritabanı projeyi bununla tanır.
    #[serde(default)]
    pub uid: String,
    pub name: String,
    #[serde(default)]
    pub customer: Option<i64>,
    pub material: String,
    #[serde(default)]
    pub grade: String,
    /// Kalınlık (mm); 0 bilinmiyor.
    #[serde(default)]
    pub thickness: f64,
    /// Yoğunluk (g/cm³); 0 bilinmiyor, ağırlık yazılmaz.
    #[serde(default)]
    pub density: f64,
    #[serde(default)]
    pub released: Vec<Released>,
    pub files: Vec<File>,
    pub parts: Vec<Part>,
    pub plates: Vec<Plate>,
    pub nest: Nest,
    pub result: Option<Outcome>,
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
    #[serde(default)]
    pub versions: Vec<Version>,
    /// Teknik resim düzenlemeleri: parça → ölçüler ve antet.
    #[serde(default)]
    pub drawings: BTreeMap<u32, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<Quote>,
    #[serde(default)]
    pub next: u32,
    #[serde(skip)]
    pub shapes: BTreeMap<Key, Arc<Shape>>,
    #[serde(skip)]
    pub data: BTreeMap<Key, Arc<Vec<u8>>>,
}

impl Project {
    pub fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    pub fn file(&self, id: u32) -> Result<&File> {
        self.files.iter().find(|f| f.id == id).ok_or_else(|| fail(Code::NotFound, &[]))
    }

    pub fn shape(&self, key: &str) -> Result<&Arc<Shape>> {
        self.shapes.get(key).ok_or_else(|| fail(Code::NotFound, &[]))
    }

    fn rule<'a>(&'a self, p: &'a Part) -> &'a Rule {
        p.rule.as_ref().unwrap_or(&self.nest.rule)
    }

    /// Yayımlanmış plakalardaki adet; bunlar artık aranmaz.
    /// Yayımlanan plakalardaki adet; kesimde bozulanlar sayılmaz.
    pub fn released(&self, part: u32) -> u32 {
        let id = part.to_string();
        let bad: u32 = self.released.iter().flat_map(|r| &r.scrapped).filter(|b| b.0 == part).map(|b| b.1).sum();
        (self.released.iter().flat_map(|r| &r.placements).filter(|p| p.part_id == id).count() as u32).saturating_sub(bad)
    }

    /// Daha yerleştirilecek adet. "Sığdığı kadar" parçada üst sınırdır.
    pub fn wanted(&self, p: &Part) -> u32 {
        if !p.most {
            return p.quantity.saturating_sub(self.released(p.id));
        }
        let area = |p: &Part| self.shapes.get(p.cut()).map_or(1.0, |s| s.area.max(1.0));
        let plate = self.plates.iter().map(|p| p.width * p.height).fold(0.0, f64::max);
        let main: f64 = self.parts.iter().filter(|x| !x.most && !x.filler).map(|x| area(x) * f64::from(self.wanted(x))).sum();
        let sheets = if main > 0.0 { (main / (0.5 * plate)).ceil() + 1.0 } else { 1.0 };
        (plate * sheets / area(p)).clamp(1.0, 3000.0) as u32
    }

    /// Sonucu etkileyen her şey; süre ve tohum etkilemez.
    pub fn input(&self) -> Key {
        self.input_of(&self.nest, &self.plates)
    }

    pub fn input_of(&self, nest: &Nest, plates: &[Plate]) -> Key {
        let on: Vec<_> = self.parts.iter().filter(|p| p.most || self.wanted(p) > 0).collect();
        let parts: Vec<_> = on.iter().map(|p| (p.id, if p.most { 0 } else { self.wanted(p) }, p.cut(), p.rule.as_ref().unwrap_or(&nest.rule))).collect();
        let sizes: Vec<_> = plates.iter().map(|p| (p.id, p.width, p.height, p.count)).collect();
        // Aynı parçada katmanın işlemi değişirse çıktı da değişir.
        let ops: Vec<_> = self.files.iter().map(|f| (f.id, &f.settings.ops)).collect();
        let base = serde_json::to_vec(&(parts, sizes, ops, nest.gap, nest.edge)).unwrap_or_default();
        // Yeni kurallar kullanılmıyorsa özet 0.1 sürümündekiyle aynıdır; eski sonuç "eski" görünmez.
        let special: Vec<_> = on.iter().filter(|p| p.most || p.filler || p.priority != 0).map(|p| (p.id, p.most, p.filler, p.priority)).collect();
        let shaped: Vec<_> = plates
            .iter()
            .filter(|p| p.remnant || p.margins != [0.0; 4] || !p.outline.is_empty() || !p.defects.is_empty())
            .map(|p| (p.id, p.remnant, p.margins, &p.outline, &p.defects))
            .collect();
        let groups: Vec<_> = if nest.group == Grouping::None { vec![] } else { on.iter().map(|p| group(nest.group, p)).collect() };
        let mut all = base;
        if !(special.is_empty() && shaped.is_empty() && groups.is_empty() && nest.defect.is_none()) {
            let first = nest.remnants_first && plates.iter().any(|p| p.remnant);
            all.extend(serde_json::to_vec(&(special, shaped, groups, nest.defect, first)).unwrap_or_default());
        }
        let marked: Vec<_> = on.iter().filter(|p| p.finish.grade.is_some() || p.finish.point.is_some()).map(|p| (p.id, p.finish.grade, p.point())).collect();
        let woven: Vec<_> = plates.iter().filter(|p| !p.zones.is_empty() || p.weave.is_some()).map(|p| (p.id, &p.zones, &p.weave)).collect();
        let extra = nest.extra();
        if !marked.is_empty() || !woven.is_empty() || extra.is_some() {
            all.extend(serde_json::to_vec(&(marked, woven, extra)).unwrap_or_default());
        }
        key(&all)
    }

    pub fn stale(&self) -> bool {
        self.result.as_ref().is_some_and(|r| r.input != self.input())
    }

    /// Kesilecek şekilleri net şekillerden ve işlemlerden yeniler.
    pub fn reshape(&mut self) -> Result<()> {
        for i in 0..self.parts.len() {
            let p = &self.parts[i];
            if !p.finish.shapes() {
                self.parts[i].raw = None;
                continue;
            }
            let from = key(&serde_json::to_vec(&(&p.shape, &p.finish))?);
            if p.raw.as_ref().is_some_and(|r| r.from == from && self.shapes.contains_key(&r.shape)) {
                continue;
            }
            let (shape, point) = cut_shape(&p.name, self.shape(&p.shape)?, &p.finish)?;
            let k = key(&serde_json::to_vec(&shape)?);
            self.shapes.entry(k.clone()).or_insert_with(|| Arc::new(shape));
            self.parts[i].raw = Some(Raw { from, shape: k, point });
        }
        Ok(())
    }

    /// Yayımlanmış plakalar düşülmüş hâliyle kullanılabilir plakalar.
    fn stocks(&self, plates: &[Plate]) -> Vec<Stock> {
        let out = |p: &Plate| self.released.iter().filter(|r| r.plate.id == p.id).count() as u32;
        plates.iter().map(|p| Stock { count: p.count.map(|c| c.saturating_sub(out(p))), ..stock(p, &self.nest) }).filter(|s| s.count != Some(0)).collect()
    }

    /// Her parçayı her plakada tek başına dener; hiçbirine sığmayanları döndürür.
    pub fn blocked(&self) -> Vec<Blocked> {
        let e = if self.nest.method == Method::Bar { 0.0 } else { 2.0 * self.nest.edge };
        let edges = self.nest.edges().map(|v| 2.0 * v);
        let plates: Vec<_> = self
            .stocks(&self.plates)
            .iter()
            .map(|s| [s.width - s.margins.left - s.margins.right - e, s.height - s.margins.top - s.margins.bottom - e])
            .collect();
        self.parts
            .iter()
            .filter(|p| self.wanted(p) > 0)
            .filter_map(|p| {
                let shape = self.shapes.get(p.cut())?;
                let hull = hull(&shape.outer.flatten(0.05));
                let fits = |rotation: &Rotation, plate: [f64; 2]| spare(&hull, rotation, plate) >= -1e-6;
                let rotation = &self.nest.turns(&self.rule(p).rotation);
                if plates.iter().any(|q| fits(rotation, *q)) {
                    return None;
                }
                let free = *rotation != Rotation::Free && plates.iter().any(|q| fits(&self.nest.turns(&Rotation::Free), *q));
                Some(Blocked {
                    part: p.id,
                    need: {
                        let [w, h] = smallest(&hull, rotation);
                        // Çubukta uzun kenar boy yönündedir.
                        let [w, h] = if self.nest.method == Method::Bar { [w.max(h), w.min(h)] } else { [w, h] };
                        [w + edges[0], h + edges[1]]
                    },
                    turned: plates.iter().any(|q| fits(rotation, [q[1], q[0]])),
                    angle: free,
                })
            })
            .collect()
    }

    /// Yerleşmeyen her parça ve nedeni (YR-08).
    pub fn missing(&self) -> Vec<Missing> {
        let mut out: Vec<Missing> = self
            .blocked()
            .into_iter()
            .map(|b| {
                let part = self.parts.iter().find(|p| p.id == b.part);
                Missing {
                    part: b.part,
                    count: part.map_or(0, |p| if p.most { 0 } else { self.wanted(p) }),
                    reason: if b.angle { Reason::Angle } else { Reason::Size },
                    need: Some(b.need),
                    turned: b.turned,
                }
            })
            .collect();
        let Some(r) = self.result.as_ref().filter(|_| !self.stale()) else { return out };
        let stocks = self.stocks(&self.plates);
        let total: Option<u32> = stocks.iter().map(|s| s.count).sum();
        for p in self.parts.iter().filter(|p| !p.most) {
            let id = p.id.to_string();
            let placed = r.layout.placements.iter().filter(|x| x.part_id == id).count() as u32;
            let count = self.wanted(p).saturating_sub(placed);
            if count == 0 || out.iter().any(|m| m.part == p.id) {
                continue;
            }
            let reason = if r.taken.iter().filter(|(part, _)| *part == p.id).count() as u32 >= count {
                Reason::Manual
            } else if p.filler {
                Reason::Space
            } else if total.is_some_and(|t| r.layout.sheets.len() as u32 >= t) {
                Reason::Stock
            } else {
                Reason::Time
            };
            out.push(Missing { part: p.id, count, reason, need: None, turned: false });
        }
        out
    }

    fn job_parts(&self, parts: &mut dyn Iterator<Item = (u32, u32, &Key, Rotations, bool)>, fine: bool) -> Result<Vec<JobPart>> {
        parts
            .map(|(id, quantity, shape, rotations, allow_mirror)| {
                let shape = self.shape(shape)?;
                let geometry = if fine { shape.fine()?.polygons()? } else { shape.nesting()? };
                Ok(JobPart { id: id.to_string(), quantity, geometry, rotations, allow_mirror, priority: 1.0 })
            })
            .collect()
    }

    fn job_of(&self, parts: Vec<JobPart>, stocks: Vec<Stock>, nest: &Nest) -> Job {
        Job {
            version: 1,
            name: "is".into(),
            units: snp_engine::Units::Mm,
            parts,
            stocks,
            clearance: nest.gap,
            edge_clearance: nest.edges()[1],
            mode: Mode::All,
        }
    }

    pub fn work(&self, blocked: &[Blocked], keep: Keep) -> Result<Work> {
        let stocks = self.stocks(&self.plates);
        ensure!(!stocks.is_empty(), fail(Code::NoPlate, &[]));
        let on: Vec<(&Part, u32)> = self.parts.iter().map(|p| (p, self.wanted(p))).filter(|p| p.1 > 0).collect();
        ensure!(!on.is_empty(), fail(if self.released.is_empty() { Code::NoParts } else { Code::AllReleased }, &[]));
        let on: Vec<_> = on.into_iter().filter(|(p, _)| blocked.iter().all(|b| b.part != p.id)).collect();
        ensure!(!on.is_empty(), fail(Code::NothingFits, &[]));
        let total: u64 = on.iter().map(|p| u64::from(p.1)).sum();
        ensure!(total <= 10_000, fail(Code::TooMany, &[&total]));
        let list = |fine| {
            self.job_parts(
                &mut on.iter().map(|(p, n)| {
                    let rule = self.rule(p);
                    (p.id, *n, p.cut(), rule.rotation.job(), rule.mirror)
                }),
                fine,
            )
        };
        let (open, pinned) = self.open(&on, keep);
        let terms = self.terms(&on, open);
        let job = self.job_of(list(false)?, stocks.clone(), &self.nest);
        if !terms.open.is_empty() {
            snp_engine::check(&job, &terms, &terms.start(&job)).map_err(|e| e.context(fail(Code::PinsClash, &[])))?;
        }
        Ok(Work { fine: self.job_of(list(true)?, stocks, &self.nest), job, terms, pinned })
    }

    /// Korunan yerleşimler: şekli, plakası ve adedi hâlâ geçerli olanlar.
    fn open(&self, on: &[(&Part, u32)], keep: Keep) -> (Vec<Open>, Vec<(u32, u32)>) {
        let Some(r) = &self.result else { return (vec![], vec![]) };
        let mut pinned = vec![];
        let mut open: Vec<Open> = vec![];
        for sheet in &r.layout.sheets {
            let same = |a: &Plate, b: &Plate| {
                (a.width, a.height, a.margins, &a.outline, &a.defects, &a.zones, &a.weave)
                    == (b.width, b.height, b.margins, &b.outline, &b.defects, &b.zones, &b.weave)
            };
            let old = r.plates.iter().find(|p| p.id.to_string() == sheet.stock_id);
            let Some(old) = old.filter(|o| self.plates.iter().any(|p| p.id == o.id && same(o, p))) else { continue };
            let room = self.stocks(std::slice::from_ref(old)).first().map_or(0, |s| s.count.unwrap_or(u32::MAX));
            if open.iter().filter(|o| o.sheet.stock_id == sheet.stock_id).count() as u32 >= room {
                continue;
            }
            let mut placements = vec![];
            for p in r.layout.placements.iter().filter(|p| p.sheet_id == sheet.id) {
                let Ok(id) = p.part_id.parse::<u32>() else { continue };
                let key = (id, p.copy_index);
                let pin = r.pinned.contains(&key);
                let valid = on.iter().any(|(x, n)| x.id == id && p.copy_index < *n && r.parts.iter().any(|u| u.id == id && u.shape == *x.cut()));
                if valid && (pin || keep == Keep::All) {
                    placements.push(p.clone());
                    if pin {
                        pinned.push(key);
                    }
                }
            }
            if !placements.is_empty() {
                open.push(Open { sheet: sheet.clone(), placements });
            }
        }
        (open, pinned)
    }

    fn terms(&self, on: &[(&Part, u32)], open: Vec<Open>) -> Terms {
        let usable: Vec<&Plate> = self.plates.iter().filter(|p| p.count != Some(0)).collect();
        // Birim alan maliyeti; yazılmayan ortalamadan sayılır.
        let rate = |p: &Plate| p.cost.filter(|c| *c > 0.0).map(|c| c / (p.width * p.height));
        let known: Vec<f64> = usable.iter().filter_map(|p| rate(p)).collect();
        let mean = if known.is_empty() { 1.0 } else { known.iter().sum::<f64>() / known.len() as f64 };
        let first = |p: &Plate| p.remnant && self.nest.remnants_first;
        let price = |p: &Plate| (rate(p).unwrap_or(mean) / mean) * if first(p) { 0.05 } else { 1.0 };
        let mut prices: BTreeMap<String, f64> = usable.iter().map(|p| (p.id.to_string(), price(p))).collect();
        if prices.values().all(|v| (v - 1.0).abs() < 1e-6) || prices.len() == 1 {
            prices.clear();
        }
        let mut groups = BTreeMap::new();
        let mut names: Vec<&str> = vec![];
        for (p, _) in on.iter().filter(|(p, _)| !p.filler && !p.most) {
            let name = group(self.nest.group, p);
            if !name.is_empty() {
                let i = names.iter().position(|n| *n == name).unwrap_or_else(|| {
                    names.push(name);
                    names.len() - 1
                });
                groups.insert(p.id.to_string(), i as u32);
            }
        }
        // Öncelik yalnız stok sınırlıysa kimin dışarıda kalacağını belirler.
        let weights = if usable.iter().all(|p| p.count.is_some()) { self.weights(on.iter().map(|p| p.0)) } else { BTreeMap::new() };
        Terms {
            defect_gap: self.nest.defect,
            prices,
            first: usable.iter().filter(|p| first(p)).map(|p| p.id.to_string()).collect(),
            open,
            fillers: on.iter().filter(|(p, _)| p.filler || p.most).map(|(p, _)| p.id.to_string()).collect(),
            groups,
            weights,
            ..self.kind(
                &self.nest,
                &self.plates,
                &on.iter().map(|(p, _)| (p.id, p.finish.grade, p.point())).collect::<Vec<_>>(),
                on.iter().map(|(p, _)| p.id).collect(),
            )
        }
    }

    /// Kesim yönteminin, desenin ve kalite bölgelerinin kuralları; `order` listedeki sıradır.
    fn kind(&self, nest: &Nest, plates: &[Plate], marks: &[(u32, Option<u8>, Option<Point>)], order: Vec<u32>) -> Terms {
        let saw = (nest.method == Method::Saw).then_some(nest.saw);
        let ring = |r: &Vec<Point>| Polygon { outer: r.clone(), holes: vec![] };
        let zones = plates.iter().filter(|p| !p.zones.is_empty());
        Terms {
            saw,
            bar: nest.method == Method::Bar,
            long: nest.method == Method::Roll,
            stacks: if saw.is_some() && nest.ordered {
                order.iter().enumerate().map(|(i, id)| (id.to_string(), (0, i as u32))).collect()
            } else {
                BTreeMap::new()
            },
            repeat: nest.repeat,
            zones: zones.map(|p| (p.id.to_string(), p.zones.iter().map(|z| snp_engine::Zone { grade: z.grade, shape: ring(&z.shape) }).collect())).collect(),
            grades: marks.iter().filter_map(|m| Some((m.0.to_string(), m.1?))).collect(),
            weaves: plates.iter().filter_map(|p| Some((p.id.to_string(), p.weave.filter(|w| w.step != [0.0; 2])?))).collect(),
            points: marks.iter().filter_map(|m| Some((m.0.to_string(), m.2?))).collect(),
            ..Default::default()
        }
    }

    /// Önce öncelik, sonra termin: her basamak bir öncekini ezer. Hepsi eşitse boş.
    pub fn weights<'a>(&self, parts: impl Iterator<Item = &'a Part>) -> BTreeMap<String, f64> {
        let parts: Vec<&Part> = parts.collect();
        let mut dues: Vec<&str> = parts.iter().map(|p| p.tag.due.as_str()).filter(|d| !d.is_empty()).collect();
        dues.sort_unstable();
        dues.dedup();
        let weight = |p: &Part| {
            let late = dues.iter().position(|d| *d == p.tag.due).map_or(0.0, |i| (dues.len() - i) as f64 / dues.len() as f64);
            10f64.powi(p.priority.clamp(-3, 3)) * (1.0 + 4.0 * late)
        };
        let all: BTreeMap<String, f64> = parts.iter().map(|p| (p.id.to_string(), weight(p))).collect();
        if all.values().all(|w| Some(w) == all.values().next()) { BTreeMap::new() } else { all }
    }

    /// Eldeki sonucun kendi işi: elle taşıma ve artık hesabı bununla yapılır.
    pub fn work_of(&self, r: &Outcome, fine: bool) -> Result<(Job, Terms)> {
        let nest = r.nest.as_ref().unwrap_or(&self.nest);
        let rule = |id: u32| self.parts.iter().find(|p| p.id == id).map(|p| self.rule(p));
        let parts = self.job_parts(
            &mut r.parts.iter().map(|u| {
                let rule = rule(u.id);
                (u.id, u32::MAX, &u.shape, rule.map_or(Rotations::Free, |r| r.rotation.job()), rule.is_none_or(|r| r.mirror))
            }),
            fine,
        )?;
        let stocks = r.plates.iter().map(|p| Stock { count: None, ..stock(p, nest) }).collect();
        let marks: Vec<_> = r.parts.iter().map(|u| (u.id, u.grade, u.point)).collect();
        // Sonradan elle taşınan plakada kat sayısı aranmaz.
        let rules = Terms { repeat: Repeat::Off, ..self.kind(nest, &r.plates, &marks, r.parts.iter().map(|u| u.id).collect()) };
        Ok((self.job_of(parts, stocks, nest), Terms { defect_gap: nest.defect, ..rules }))
    }

    /// Her plakanın kesim planı; testere işi değilse boş.
    pub fn plans(&self, nest: &Nest, job: &Job, terms: &Terms, layout: &Layout) -> Result<Vec<saw::Plan>> {
        if nest.method != Method::Saw {
            return Ok(vec![]);
        }
        saw::plans(job, terms, &nest.saw, layout).map_err(|e| fail(Code::Invalid, &[&format!("{e:#}")]))
    }

    #[allow(clippy::too_many_arguments)]
    /// Bir plakadan kalan, yeniden kullanılabilir parçalar; en değerli önce. `size`: en küçük kenar.
    pub fn rests(&self, nest: &Nest, job: &Job, terms: &Terms, layout: &Layout, sheet: &str, size: f64, most: usize) -> Result<Vec<Rest>> {
        let rect = |at: Point, width: f64, height: f64| Rest { at, width, height, outline: vec![], area: width * height };
        let own = |id: &str| layout.sheets.iter().find(|s| s.id == id).and_then(|s| job.stocks.iter().find(|x| x.id == s.stock_id));
        let mut one = layout.clone();
        one.sheets.retain(|s| s.id == sheet);
        one.placements.retain(|p| p.sheet_id == sheet);
        match nest.method {
            Method::Shape => {
                // Artık aramak pahalıdır; aynı plaka aynı parçalarla yeniden aranmaz.
                static KNOWN: Mutex<BTreeMap<Key, Vec<Rest>>> = Mutex::new(BTreeMap::new());
                let mut on: Vec<_> = one.placements.iter().map(|p| &p.part_id).collect();
                on.sort_unstable();
                on.dedup();
                let shapes: Vec<_> = job.parts.iter().filter(|x| on.contains(&&x.id)).map(|x| (&x.id, &x.geometry)).collect();
                let places: Vec<_> = one.placements.iter().map(|p| (&p.part_id, &p.transform)).collect();
                let key = key(&serde_json::to_vec(&(own(sheet), job.clearance, size, most, places, shapes))?);
                if let Some(r) = lock(&KNOWN).get(&key) {
                    return Ok(r.clone());
                }
                let rests = remnant::rectangles(job, layout, sheet, size, most)?;
                let mut known = lock(&KNOWN);
                if known.len() > 200 {
                    known.clear();
                }
                known.insert(key, rests.clone());
                Ok(rests)
            }
            Method::Saw => {
                // Yığın sırası plakalar arasıdır; tek plakada aranmaz.
                let alone = Terms { stacks: BTreeMap::new(), ..terms.clone() };
                let plan = self.plans(nest, job, &alone, &one)?.into_iter().next().unwrap_or_default();
                let mut out: Vec<Rest> = plan.rests.iter().filter(|r| r[2].min(r[3]) >= size - 1e-6).map(|r| rect([r[0], r[1]], r[2], r[3])).collect();
                out.sort_by(|a, b| remnant::worth_of(b).total_cmp(&remnant::worth_of(a)));
                out.truncate(most);
                Ok(out)
            }
            // Çubukta ve topta kalan tek parçadır: son parçadan uca kadar, tam enle.
            Method::Bar | Method::Roll => {
                let stock = own(sheet).ok_or_else(|| fail(Code::NotFound, &[]))?;
                let tail = if nest.method == Method::Bar { job.clearance } else { job.edge_clearance + stock.margins.right };
                let end = self.reach(job, &one) + tail;
                let left = stock.width - end;
                Ok(if left >= size - 1e-6 { vec![rect([end, 0.0], left, stock.height)] } else { vec![] })
            }
        }
    }

    /// Her plakanın uçtan uca kesimleri, sırasıyla; serbest kesimde boş.
    pub fn slices(&self, nest: &Nest, job: &Job, terms: &Terms, layout: &Layout) -> Result<Vec<Vec<Slice>>> {
        if nest.method == Method::Saw {
            let line = |c: &saw::Cut| {
                let (a, b) = if c.axis == 0 { ([c.at, c.from], [c.at, c.to]) } else { ([c.from, c.at], [c.to, c.at]) };
                Slice { stage: c.stage, a, b }
            };
            return Ok(self.plans(nest, job, terms, layout)?.iter().map(|p| p.cuts.iter().map(line).collect()).collect());
        }
        let bar = |sheet: &snp_engine::Sheet| -> Option<Vec<Slice>> {
            let stock = job.stocks.iter().find(|x| x.id == sheet.stock_id)?;
            let at = |stage, x| Slice { stage, a: [x, 0.0], b: [x, stock.height] };
            let mut out = if nest.edge > 0.0 { vec![at(0, stock.margins.left)] } else { vec![] };
            let mut ends: Vec<f64> = layout
                .placements
                .iter()
                .filter(|p| p.sheet_id == sheet.id)
                .filter_map(|p| Some(snp_engine::terms::put(&job.parts.iter().find(|x| x.id == p.part_id)?.geometry, &p.transform)))
                .map(|g| g.iter().flat_map(|g| &g.outer).map(|q| q[0]).fold(0.0, f64::max))
                // Çubuğun ucuna dayanan son parçanın arkası kesilmez.
                .filter(|x| stock.width - x > 0.01)
                .collect();
            ends.sort_by(f64::total_cmp);
            out.extend(ends.into_iter().map(|x| at(1, x)));
            Some(out)
        };
        Ok(layout.sheets.iter().map(|s| if nest.method == Method::Bar { bar(s).unwrap_or_default() } else { vec![] }).collect())
    }

    /// Son parçadan sonra harcanan boy: çubukta testere payı, topta uç payı.
    pub fn tail(nest: &Nest, plate: &Plate) -> f64 {
        match nest.method {
            Method::Bar => nest.gap,
            Method::Roll => nest.edge + plate.margins[2],
            _ => 0.0,
        }
    }

    /// Yerleşimin x yönünde vardığı yer.
    pub fn reach(&self, job: &Job, layout: &Layout) -> f64 {
        let parts = layout.placements.iter().filter_map(|p| Some((job.parts.iter().find(|x| x.id == p.part_id)?, p)));
        parts.flat_map(|(x, p)| snp_engine::terms::put(&x.geometry, &p.transform)).flat_map(|g| g.outer).map(|q| q[0]).fold(0.0, f64::max)
    }

    /// Dışa aktarmadan önceki son denetim: gerçek eğriler, sonucun kendi boşlukları.
    pub fn verify(&self, r: &Outcome) -> Result<()> {
        let (job, terms) = self.work_of(r, true)?;
        snp_engine::check(&job, &terms, &r.layout).map_err(|e| fail(Code::Invalid, &[&e]))?;
        Ok(())
    }

    /// Yayımlanmış bir plakanın tek plakalık işi ve yerleşimi.
    pub fn work_released(&self, r: &Released) -> Result<(Job, Terms, Layout)> {
        let nest = r.nest.as_ref().unwrap_or(&self.nest);
        let parts = self.job_parts(&mut r.parts.iter().map(|u| (u.id, u32::MAX, &u.shape, Rotations::Free, true)), false)?;
        let mut layout = Layout { version: 1, units: snp_engine::Units::Mm, sheets: vec![], placements: r.placements.clone() };
        let id = r.placements.first().map_or_else(|| "s1".to_string(), |p| p.sheet_id.clone());
        layout.sheets.push(snp_engine::Sheet { id, stock_id: r.plate.id.to_string() });
        let marks: Vec<_> = r.parts.iter().map(|u| (u.id, u.grade, u.point)).collect();
        let terms = Terms { repeat: Repeat::Off, ..self.kind(&Nest { ordered: false, ..nest.clone() }, std::slice::from_ref(&r.plate), &marks, vec![]) };
        Ok((self.job_of(parts, vec![Stock { count: None, ..stock(&r.plate, nest) }], nest), Terms { defect_gap: nest.defect, ..terms }, layout))
    }

    pub fn used(&self) -> Vec<Used> {
        self.parts
            .iter()
            .filter(|p| self.wanted(p) > 0)
            .filter_map(|p| {
                let f = self.file(p.file).ok()?;
                Some(Used {
                    id: p.id,
                    name: p.name.clone(),
                    quantity: self.wanted(p),
                    shape: p.cut().clone(),
                    styles: f.styles.clone(),
                    ops: f.settings.ops.clone(),
                    tag: p.tag.clone(),
                    grade: p.finish.grade,
                    point: p.point(),
                })
            })
            .collect()
    }

    fn keys<'a>(&'a self, shapes: &mut HashSet<&'a Key>, data: &mut HashSet<&'a Key>) {
        shapes.extend(self.parts.iter().flat_map(|p| [&p.shape, p.cut()]));
        let results = self.result.iter().chain(self.scenarios.iter().filter_map(|s| s.result.as_deref()));
        shapes.extend(results.flat_map(|r| &r.parts).chain(self.released.iter().flat_map(|r| &r.parts)).map(|p| &p.shape));
        data.extend(self.files.iter().map(|f| &f.data));
        self.versions.iter().for_each(|v| v.project.keys(shapes, data));
    }

    /// Artık kullanılmayan geometri ve dosyaları atar.
    pub fn prune(&mut self) {
        let (mut shapes, mut data) = (HashSet::new(), HashSet::new());
        self.keys(&mut shapes, &mut data);
        let own = |k: HashSet<&Key>| k.into_iter().cloned().collect::<HashSet<Key>>();
        let (shapes, data) = (own(shapes), own(data));
        self.shapes.retain(|k, _| shapes.contains(k));
        self.data.retain(|k, _| data.contains(k));
    }
}

fn group(by: Grouping, p: &Part) -> &str {
    match by {
        Grouping::None => "",
        Grouping::Order => &p.tag.order,
        Grouping::Customer => &p.tag.customer,
    }
}

/// Projeyi atölye veritabanında tanıtan kimlik.
pub fn uid() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let time = snp_host::SystemTime::now().duration_since(snp_host::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    key(format!("{time} {} {n}", snp_host::pid()).as_bytes())
}

/// Plakanın motordaki karşılığı.
pub fn stock(p: &Plate, nest: &Nest) -> Stock {
    let ring = |r: &Vec<Point>| Polygon { outer: r.clone(), holes: vec![] };
    let [mut left, bottom, mut right, top] = p.margins;
    if nest.method == Method::Bar {
        left += nest.edge;
        right += nest.edge;
    }
    Stock {
        id: p.id.to_string(),
        width: p.width,
        height: p.height,
        count: p.count,
        margins: Margins { left, right, bottom, top },
        outline: if p.outline.is_empty() { vec![] } else { vec![ring(&p.outline)] },
        defects: p.defects.iter().map(ring).collect(),
    }
}

fn hull(points: &[Point]) -> Vec<Point> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    let half = |it: &mut dyn Iterator<Item = Point>| {
        let mut h: Vec<Point> = Vec::new();
        for q in it {
            while let [.., a, b] = h[..]
                && (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) <= 0.0
            {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

fn turned(hull: &[Point], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    let b = hull.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
        let (x, y) = (c * p[0] - s * p[1], s * p[0] + c * p[1]);
        [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    });
    [b[2] - b[0], b[3] - b[1]]
}

/// İzinli açılarda `cost` değerinin en küçüğü ve açısı. Serbest dönüşte dışbükey kabuğun
/// kenar açıları da denenir: en küçük kutu bir kenara yaslanır.
fn search(hull: &[Point], rotation: &Rotation, cost: impl Fn([f64; 2]) -> f64) -> (f64, f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    let at = |a: f64| (cost(turned(hull, a)), a);
    let least = |angles: &mut dyn Iterator<Item = f64>| angles.map(at).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap_or((f64::INFINITY, 0.0));
    match rotation {
        Rotation::Free => {
            let edges = (0..hull.len()).flat_map(|i| {
                let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
                let t = -(b[1] - a[1]).atan2(b[0] - a[0]);
                [t, t + FRAC_PI_2]
            });
            const N: usize = 720;
            let mut best = least(&mut edges.chain((0..N).map(|i| i as f64 * PI / N as f64)));
            let mut span = PI / N as f64;
            while span > 1e-9 {
                let next = least(&mut (-4..=4).map(|i| best.1 + span * f64::from(i) / 4.0));
                best = if next.0 < best.0 { next } else { best };
                span /= 4.0;
            }
            best
        }
        Rotation::Quarter => least(&mut [0.0, FRAC_PI_2].into_iter()),
        Rotation::Grain | Rotation::Fixed => at(0.0),
        Rotation::List { degrees } => least(&mut degrees.iter().map(|d| d.to_radians())),
    }
}

/// En iyi açıda kalan pay; eksi ise sığmaz.
fn spare(hull: &[Point], rotation: &Rotation, plate: [f64; 2]) -> f64 {
    -search(hull, rotation, |s| (s[0] - plate[0]).max(s[1] - plate[1])).0
}

fn smallest(hull: &[Point], rotation: &Rotation) -> [f64; 2] {
    turned(hull, search(hull, rotation, |s| s[0] * s[1]).1)
}

const SCHEMA: &str = "
CREATE TABLE doc  (key TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;
CREATE TABLE file (key TEXT PRIMARY KEY, bytes BLOB NOT NULL) STRICT;
CREATE TABLE shape(key TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;
";

fn fill(db: &mut Connection, project: &Project) -> Result<()> {
    db.pragma_update(None, "journal_mode", "OFF")?;
    db.pragma_update(None, "application_id", APP_ID)?;
    db.pragma_update(None, "user_version", FORMAT)?;
    let tx = db.transaction()?;
    tx.execute_batch(SCHEMA)?;
    tx.execute("INSERT INTO doc VALUES ('project', ?1)", [serde_json::to_string(project)?])?;
    for (k, v) in &project.data {
        tx.execute("INSERT INTO file VALUES (?1, ?2)", params![k, v.as_slice()])?;
    }
    for (k, v) in &project.shapes {
        tx.execute("INSERT INTO shape VALUES (?1, ?2)", params![k, serde_json::to_string(&**v)?])?;
    }
    tx.commit()?;
    Ok(())
}

/// Önce yanına yazılır, sonra yer değiştirilir: yarım kalan kayıt eski dosyayı bozmaz.
pub fn save(project: &Project, path: &Path) -> Result<()> {
    let temp = disk::beside(path);
    let write = || -> Result<()> {
        if disk::is_file(&temp) {
            disk::remove(&temp)?;
        }
        if WEB {
            let mut db = Connection::open_in_memory()?;
            fill(&mut db, project)?;
            disk::write(&temp, &db.serialize("main")?)?;
        } else {
            let mut db = Connection::open(&temp)?;
            fill(&mut db, project)?;
            db.close().map_err(|e| e.1)?;
            std::fs::File::options().write(true).open(&temp)?.sync_all()?;
        }
        disk::rename(&temp, path)?;
        Ok(())
    };
    write().inspect_err(|_| drop(disk::remove(&temp))).map_err(|e| e.context(fail(Code::SaveFailed, &[&path.display()])))
}

fn read_only(path: &Path) -> Result<Connection> {
    if !WEB {
        return Ok(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?);
    }
    let bytes = disk::read(path)?;
    let mut db = Connection::open_in_memory()?;
    db.deserialize_read_exact("main", bytes.as_slice(), bytes.len(), true)?;
    Ok(db)
}

pub fn open(path: &Path) -> Result<Project> {
    let bad = || fail(Code::OpenFailed, &[&path.display()]);
    let db = read_only(path).map_err(|_| bad())?;
    let number = |name: &str| db.pragma_query_value(None, name, |r| r.get::<_, i64>(0)).map_err(|_| bad());
    ensure!(number("application_id")? == APP_ID, bad());
    let version = number("user_version")?;
    if version > FORMAT {
        bail!(fail(Code::Newer, &[]));
    }
    let json: String = db.query_row("SELECT json FROM doc WHERE key = 'project'", [], |r| r.get(0)).map_err(|_| bad())?;
    let mut project: Project = serde_json::from_str(&json).map_err(|_| bad())?;
    let mut q = db.prepare("SELECT key, bytes FROM file")?;
    for row in q.query_map([], |r| Ok((r.get::<_, Key>(0)?, r.get::<_, Vec<u8>>(1)?)))? {
        let (k, v) = row.map_err(|_| bad())?;
        project.data.insert(k, Arc::new(v));
    }
    let mut q = db.prepare("SELECT key, json FROM shape")?;
    for row in q.query_map([], |r| Ok((r.get::<_, Key>(0)?, r.get::<_, String>(1)?)))? {
        let (k, v) = row.map_err(|_| bad())?;
        project.shapes.insert(k, Arc::new(serde_json::from_str(&v).map_err(|_| bad())?));
    }
    let known: HashSet<_> = project.files.iter().map(|f| f.id).collect();
    if project.uid.is_empty() {
        project.uid = uid();
    }
    ensure!(project.parts.iter().all(|p| known.contains(&p.file) && project.shapes.contains_key(&p.shape) && project.shapes.contains_key(p.cut())), bad());
    Ok(project)
}
