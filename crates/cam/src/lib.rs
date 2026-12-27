//! Yerleşimden makineye: tarafsız takım yolu, denetimi, post'lar ve geri okuma.
//!
//! Akış: [`plan`] (kerf, giriş, sıra) → [`check`] (yolu parçalarla karşılaştıran ayrı
//! denetim) → [`post`] (korumalı alanda çalışan JavaScript) → [`read`] (üretilen kodu
//! yeniden yola çevirip karşılaştırır). Biri tutmazsa dosya verilmez.
use serde::{Deserialize, Serialize};
use snp_export::time::{Pace, Work, run};
use snp_geom::{Point, dist, stretches};

pub mod check;
mod common;
mod field;
mod lead;
mod order;
pub mod path;
mod plan;
pub mod post;
pub mod read;
mod scrap;
pub mod table;

pub use path::{Move, Track};
pub use plan::plan;

/// Kesimin türü; varsayılanları ve bazı kuralları belirler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Process {
    #[default]
    Laser,
    Plasma,
    Waterjet,
    Router,
    Knife,
}

impl Process {
    /// Testere, makas ve çubuk makineleri için takım yolu yoktur.
    pub fn of(machine: &str) -> Option<Self> {
        Some(match machine {
            "laser" => Self::Laser,
            "plasma" => Self::Plasma,
            "waterjet" => Self::Waterjet,
            "router" => Self::Router,
            "knife" => Self::Knife,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    None,
    #[default]
    Line,
    Arc,
    /// Düz iner, yayla döner: delme izi parçadan uzakta kalır.
    Hook,
}

/// Dış hatta girişin yeri.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Begin {
    #[default]
    Corner,
    Edge,
}

/// Programın sıfırı plakanın hangi köşesinde?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

/// Küçük yuvarlak delik paketi. Sayılar QtPlasmaC belgesinden (9.24–9.25).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Small {
    pub on: bool,
    /// Bu çapa kadar (mm).
    pub diameter: f64,
    /// Kesim hızının oranı.
    pub speed: f64,
    /// Torç kapandıktan sonra aynı yayda gidilen boy (mm).
    pub over: f64,
}

impl Default for Small {
    fn default() -> Self {
        Self { on: false, diameter: 32.0, speed: 0.6, over: 4.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Joints {
    /// Parça başına köprü; 0 ise yok.
    pub count: usize,
    /// Malzemede kalan genişlik (mm); 0 ise kalınlığa göre öneri.
    pub width: f64,
    /// Yalnız uzun kenarı bundan kısa parçalara; 0 ise hepsine.
    pub below: f64,
}

/// İskeletin kesilip parçalanması.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub on: bool,
    pub x: f64,
    pub y: f64,
}

impl Default for Grid {
    fn default() -> Self {
        Self { on: false, x: 1000.0, y: 750.0 }
    }
}

/// Freze için derinlikler (mm). Yüzey sıfırdır, aşağısı eksi.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Depth {
    pub safe: f64,
    /// Bir pasoda inilen; 0 ise tek paso.
    pub step: f64,
    /// Levhanın altına taşan.
    pub through: f64,
    /// Markalama derinliği.
    pub mark: f64,
    /// Dalma hızı (mm/dk).
    pub plunge: f64,
}

impl Default for Depth {
    fn default() -> Self {
        Self { safe: 15.0, step: 0.0, through: 0.2, mark: 0.5, plunge: 1000.0 }
    }
}

/// Takım yolunun kuralları; makineye aittir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub lead: Style,
    pub begin: Begin,
    /// Çizgi girişin kenarla açısı (derece).
    pub angle: f64,
    /// Giriş boyu (mm); 0 ise kesim tablosu veya öneri.
    pub lead_in: f64,
    pub lead_out: f64,
    /// Kapanıştan sonra takım açıkken gidilen fazlalık (mm).
    pub overlap: f64,
    /// Dış hat saat yönünün tersine, delik saat yönünde.
    pub reverse: bool,
    pub small: Small,
    pub joints: Joints,
    /// Markalama yapılır; kapalıysa markalama çizgileri yazılmaz.
    pub marks: bool,
    /// Art arda kesilen parçalar arasındaki en az uzaklık (mm); 0 ise yalnız en kısa yol.
    pub spread: f64,
    /// Boşta giderken kesilmiş parçanın üstünden geçmez.
    pub avoid: bool,
    pub common: bool,
    pub skeleton: Grid,
    /// Artık, programın sonunda ayrılır.
    pub offcut: bool,
    /// Makinenin kesebildiği alan (mm); 0 ise sınır bilinmiyor.
    pub area: Point,
    pub origin: Origin,
    /// Kerf'i denetleyici verir (G41/G42).
    pub controller: bool,
    pub depth: Depth,
}

impl Default for Rules {
    fn default() -> Self {
        Self::of(Process::Laser)
    }
}

impl Rules {
    pub fn of(p: Process) -> Self {
        let base = Self {
            lead: Style::Line,
            begin: Begin::Corner,
            angle: 60.0,
            lead_in: 0.0,
            lead_out: 0.0,
            overlap: 0.0,
            reverse: false,
            small: Small::default(),
            joints: Joints::default(),
            marks: true,
            spread: 0.0,
            avoid: true,
            common: false,
            skeleton: Grid::default(),
            offcut: false,
            area: [0.0; 2],
            origin: Origin::BottomLeft,
            controller: false,
            depth: Depth::default(),
        };
        match p {
            Process::Laser | Process::Waterjet => base,
            Process::Plasma => Self { lead: Style::Arc, small: Small { on: true, ..Small::default() }, ..base },
            Process::Router => Self { lead: Style::Arc, begin: Begin::Edge, avoid: false, ..base },
            // Bıçakta kerf ve giriş yoktur; kapanış fazlalığı ucu ayırır.
            Process::Knife => Self { lead: Style::None, avoid: false, overlap: 1.0, ..base },
        }
    }
}

/// Kaynaktan gelen başlangıç değerleri; kullanıcının tablosu her zaman öndedir.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Suggested {
    pub kerf: f64,
    /// Kaynağın verdiği aralık (mm).
    pub range: Point,
    pub lead: f64,
    pub joint: f64,
    pub source: &'static str,
}

/// Malzeme kalınlığına göre öneri.
pub fn suggested(p: Process, thickness: f64) -> Suggested {
    let s = |kerf, range, lead, joint, source| Suggested { kerf, range, lead, joint, source };
    const LAPAS: &str = "lapas.io";
    match p {
        Process::Laser if thickness <= 3.0 => s(0.15, [0.1, 0.2], 2.0, 0.4, LAPAS),
        Process::Laser if thickness <= 10.0 => s(0.3, [0.2, 0.4], 3.0, 0.9, LAPAS),
        Process::Laser => s(0.45, [0.4, 0.5], 5.0, 1.5, LAPAS),
        Process::Plasma => s(1.5, [1.0, 2.0], 5.0, 3.0, LAPAS),
        Process::Waterjet => s(1.0, [0.76, 1.27], 3.0, 2.0, "defusco.com"),
        // Frezede kerf takım çapıdır; değer yalnız sık kullanılan bir çaptır.
        Process::Router => s(6.0, [3.0, 12.0], 6.0, 6.0, ""),
        Process::Knife => s(0.0, [0.0, 0.0], 0.0, 0.0, ""),
    }
}

/// Bir malzeme ve kalınlıkta kullanılan değerler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tech {
    pub process: Process,
    pub material: String,
    pub thickness: f64,
    pub kerf: f64,
    pub lead: f64,
    /// mm/dk
    pub speed: f64,
    pub mark: f64,
    /// Delme (sn).
    pub pierce: f64,
    /// Denetleyicideki malzeme numarası; 0 ise yok.
    pub number: u32,
    pub pierce_height: f64,
    pub cut_height: f64,
    /// Kesim ve markalama gücü (%); lazerde.
    pub power: f64,
    pub mark_power: f64,
    pub volts: f64,
    pub amps: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mark,
    Inner,
    Outer,
    /// İki parçanın ortak kenarı.
    Common,
    /// Artığı ayıran çizgi.
    Offcut,
    Skeleton,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    None,
    Left,
    Right,
}

/// Bir delme ile başlayıp takımın kalkmasıyla biten kesim.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub kind: Kind,
    /// Plakadaki parçanın sırası.
    pub part: Option<usize>,
    /// Ortak kesimin sınırı olduğu öbür parçalar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<usize>,
    /// Boşta gidilen yolun ara noktaları; son nokta `start`'tır ve burada yazmaz.
    pub via: Vec<Point>,
    pub start: Point,
    pub lead: Vec<Move>,
    pub path: Vec<Move>,
    /// Kapanış fazlalığı ve çıkış.
    pub out: Vec<Move>,
    /// Takım kapalıyken aynı yolda gidilen boy.
    pub over: Vec<Move>,
    pub closed: bool,
    /// mm/dk
    pub speed: f64,
    /// Küçük delikte girişten sonraki hızın oranı; başka yerde 1.
    pub rate: f64,
    pub side: Side,
    /// Paso derinlikleri (mm, eksi); freze değilse boş.
    pub passes: Vec<f64>,
    /// Aynı kesimin parçanın gerçek sınırındaki hâli: kerf'i denetleyici verecekse bu yazılır.
    #[serde(skip)]
    pub raw: Option<Track>,
}

impl Step {
    /// Takımın kestiği yol.
    pub fn track(&self) -> Track {
        Track::new(self.start, [&self.lead, &self.path, &self.out].into_iter().flatten().copied().collect())
    }

    /// Kesimin ve kapalı devamın bittiği yer.
    pub fn end(&self) -> Point {
        [&self.over, &self.out, &self.path, &self.lead].into_iter().find_map(|m| m.last()).map_or(self.start, Move::to)
    }

    pub fn cuts(&self) -> bool {
        self.kind != Kind::Mark
    }

    /// Bu kesimin ayırdığı parçalar.
    pub fn parts(&self) -> impl Iterator<Item = usize> + '_ {
        self.part.into_iter().chain(self.also.iter().copied())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    // Dosya verilmez:
    /// Yol bir parçanın malzemesine giriyor.
    Gouge,
    /// Bir sınır kesilmeden kalıyor.
    Missed,
    /// Parça, içi bitmeden düşüyor.
    Order,
    /// Yol makinenin alanından taşıyor.
    Machine,
    /// Yol plakanın dışında.
    Plate,
    NoSpeed,
    /// Takım çapı (frezede) veya kerf (plazma, su jeti) sıfır: bütün parçalar küçük çıkar.
    NoTool,
    // Uyarılır:
    /// Kerf'ten dar delik kesilmedi.
    Narrow,
    /// Takımın giremediği dar bölge.
    Neck,
    /// Takım iç köşeye tam giremiyor: köşe yuvarlak kalır.
    Corner,
    /// Açık kesim çizgisi: çizginin üstünden kesilir.
    Open,
    ShortLead,
    NoLead,
    /// Delik çapı kalınlığın 1,5 katından küçük.
    TinyHole,
    /// Köprü boya sığmadı.
    Joint,
    /// Boşta geçiş kesilmiş parçanın üstünden.
    Over,
    /// Markalama yazılmadı.
    NoMarks,
    /// Lazerde kerf sıfır: yol çizginin tam üstünden gider.
    NoKerf,
    /// Ortak kesim seçili ama ortak kenar yok.
    NoCommon,
}

impl Issue {
    pub fn stops(self) -> bool {
        matches!(self, Self::Gouge | Self::Missed | Self::Order | Self::Machine | Self::Plate | Self::NoSpeed | Self::NoTool)
    }
}

/// Aynı türden sorunlar tek satırdır.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub issue: Issue,
    pub stops: bool,
    pub count: usize,
    /// İlk görüldüğü yer ve en büyük ölçüsü (mm).
    pub at: Point,
    pub size: f64,
    pub parts: Vec<usize>,
}

pub(crate) fn note(list: &mut Vec<Problem>, issue: Issue, part: Option<usize>, at: Point, size: f64) {
    let i = list.iter().position(|p| p.issue == issue).unwrap_or_else(|| {
        list.push(Problem { issue, stops: issue.stops(), count: 0, at, size, parts: vec![] });
        list.len() - 1
    });
    let p = &mut list[i];
    p.count += 1;
    p.size = p.size.max(size);
    if let Some(k) = part
        && !p.parts.contains(&k)
    {
        p.parts.push(k);
    }
}

/// Bir plakanın takım yolu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub size: Point,
    pub kerf: f64,
    pub steps: Vec<Step>,
    pub problems: Vec<Problem>,
    /// Ortak kesilen boy (mm) ve kalan köprü sayısı.
    pub shared: f64,
    pub joints: usize,
}

impl Program {
    pub fn stopped(&self) -> bool {
        self.problems.iter().any(|p| p.stops)
    }

    /// Bir kesimin boş yolu, delmesi ve kesmesi (sn, düzeltme katsayısından önce).
    pub fn times(&self, pace: &Pace) -> Vec<[f64; 3]> {
        let mut at = [0.0, 0.0];
        let one = |s: &Step| {
            let mut idle = 0.0;
            let mut from = at;
            for p in s.via.iter().chain([&s.start]) {
                let d = dist(from, *p);
                idle += if d > 1e-9 { run(d, pace.rapid, pace.accel) } else { 0.0 };
                from = *p;
            }
            at = s.end();
            let n = s.passes.len().max(1) as f64;
            let back = dist(at, s.start);
            // Her pasoda takım kalkıp başa döner.
            if n > 1.0 && back > 1e-9 {
                idle += run(back, pace.rapid, pace.accel) * (n - 1.0);
            }
            let cut = |t: &Track, speed: f64| stretches(&t.contour()).iter().map(|l| run(*l, speed, pace.accel)).sum::<f64>();
            let pierce = if s.cuts() { pace.pierce * n } else { 0.0 };
            let time = if s.rate == 1.0 {
                cut(&s.track(), s.speed)
            } else {
                let slow = Track::new(s.lead.last().map_or(s.start, Move::to), [&s.path, &s.out, &s.over].into_iter().flatten().copied().collect());
                cut(&Track::new(s.start, s.lead.clone()), s.speed) + cut(&slow, s.speed * s.rate)
            };
            [idle, pierce + pace.head * n, time * n]
        };
        self.steps.iter().map(one).collect()
    }

    /// Süre ve maliyetin kullandığı toplamlar.
    pub fn work(&self, pace: &Pace) -> Work {
        let mut w = Work::default();
        let mut at = [0.0, 0.0];
        for (s, t) in self.steps.iter().zip(self.times(pace)) {
            let track = s.track();
            let n = s.passes.len().max(1);
            for p in s.via.iter().chain([&s.start]) {
                w.idle += dist(at, *p);
                at = *p;
            }
            at = s.end();
            w.idle_time += t[0];
            w.lifts += 1;
            if s.cuts() {
                w.pierces += n;
                w.stretches += stretches(&track.contour()).len() * n;
                w.cut += track.length() * n as f64;
                w.cut_time += t[2];
            } else {
                w.mark += track.length() * n as f64;
                w.mark_time += t[2];
            }
        }
        w
    }

    /// Koordinatları programın sıfırına taşır.
    pub fn shifted(&self, origin: Origin) -> Program {
        let [w, h] = self.size;
        let by = match origin {
            Origin::BottomLeft => return self.clone(),
            Origin::BottomRight => [-w, 0.0],
            Origin::TopLeft => [0.0, -h],
            Origin::TopRight => [-w, -h],
        };
        let p = |q: Point| [q[0] + by[0], q[1] + by[1]];
        let m = |m: &Move| match *m {
            Move::Line { to } => Move::Line { to: p(to) },
            Move::Arc { to, center, sweep } => Move::Arc { to: p(to), center: p(center), sweep },
        };
        let all = |v: &[Move]| v.iter().map(m).collect::<Vec<_>>();
        let step = |s: &Step| Step {
            via: s.via.iter().map(|q| p(*q)).collect(),
            start: p(s.start),
            raw: None,
            lead: all(&s.lead),
            path: all(&s.path),
            out: all(&s.out),
            over: all(&s.over),
            ..s.clone()
        };
        Program { steps: self.steps.iter().map(step).collect(), ..self.clone() }
    }
}
