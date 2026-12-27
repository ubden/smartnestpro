//! Yerleşim ve belge çıktısı. Bütün biçimler özgün eğrilerden yazılır: parça yalnız
//! döndürülüp taşınır, tutma köprüleri açık kalır. Ölçü milimetre.
use serde::{Deserialize, Serialize};
use snp_geom::{Affine, Contour, Point, RigidTransform, parts::Shape};
use snp_import::{Op, Style};

pub mod code;
pub mod dims;
pub mod drawing;
mod dxf;
pub mod frame;
pub mod label;
pub mod page;
pub mod quote;
pub mod report;
mod svg;
pub mod table;
pub mod time;

pub use dxf::dxf;
pub use svg::svg;

/// Plakaya yerleşmiş bir parça.
#[derive(Clone, Copy)]
pub struct Item<'a> {
    pub name: &'a str,
    pub shape: &'a Shape,
    pub styles: &'a [Style],
    pub ops: &'a [Op],
    pub at: RigidTransform,
    /// Kesim listesindeki satırı (sıfırdan); görüntüde bu numara yazar.
    pub row: usize,
    /// Bantlanan kenarlar: sol, alt, sağ, üst (parçanın kendi duruşunda).
    pub bands: [bool; 4],
}

#[derive(Clone, Default)]
pub struct SheetOut<'a> {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub items: Vec<Item<'a>>,
    /// Düzensiz plakanın dış hattı; boşsa dikdörtgen.
    pub outline: Vec<Point>,
    pub defects: Vec<Vec<Point>>,
    /// Program no
    pub number: String,
    /// Plaka veya artık kimliği
    pub code: String,
    /// Döküm no
    pub heat: String,
    pub remnant: bool,
    /// Bu programla kesilen plaka sayısı; 0 ve 1 aynıdır. Birden çoksa `name` hepsini söyler: `1–3, 5`.
    pub times: usize,
    /// Testere veya çubuk kesimleri, kesim sırasıyla. Doluysa parçaların şekli kesilmez.
    pub cuts: Vec<Slice>,
    /// Kalitesi düşük bölgeler: kalite ve sınır.
    pub zones: Vec<(u8, Vec<Point>)>,
    /// Kumaş deseni: x ve y yönünde yineleme boyu ve başlangıcı.
    pub weave: Option<[Point; 2]>,
    /// Son parçadan sonra harcanan boy: çubukta testere payı, topta uç payı.
    pub tail: f64,
    /// Parçaların şekli kesiliyorsa plakadan ayrılacak artıkların sınırları; testere ve çubukta yok.
    pub keep: Option<Vec<Vec<Point>>>,
    /// Takım yolundan çıkan toplamlar; yoksa parçalardan tahmin edilir.
    pub work: Option<time::Work>,
}

/// Uçtan uca bir kesim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    /// 0 kenar tıraşı, 1 ilk kesimler…
    pub stage: u8,
    pub a: Point,
    pub b: Point,
}

impl Slice {
    pub fn length(&self) -> f64 {
        snp_geom::dist(self.a, self.b)
    }
}

/// Standart çıktının katman adları.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layers {
    pub cut: String,
    pub mark: String,
    pub bend: String,
    pub ignore: String,
    pub sheet: String,
    pub defect: String,
}

impl Default for Layers {
    fn default() -> Self {
        let [cut, mark, bend, ignore, sheet, defect] = ["CUT", "MARK", "BEND", "IGNORE", "SHEET", "DEFECT"].map(String::from);
        Self { cut, mark, bend, ignore, sheet, defect }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Çizimin kendi katman ve renkleri; kapalıysa CUT / MARK / BEND.
    pub original_layers: bool,
    /// Plaka kenarı ve kusurlar da yazılır.
    pub sheet_outline: bool,
    /// Doluysa eğriler bu sapmayla (mm) yaylı/düz çoklu çizgiye çevrilir: spline okuyamayan
    /// makineler için. Boşsa her eğri özgün türüyle yazılır.
    pub polyline: Option<f64>,
    /// Eski makineler için R12 DXF; spline ve elips bu sürümde yoktur, çoklu çizgi olur.
    pub r12: bool,
    pub layers: Layers,
}

impl Default for Options {
    fn default() -> Self {
        Self { original_layers: false, sheet_outline: true, polyline: None, r12: false, layers: Layers::default() }
    }
}

#[derive(Clone, PartialEq)]
struct Layer {
    name: String,
    color: String,
    aci: Option<u8>,
}

struct Piece {
    op: Op,
    layer: Layer,
    curve: Contour,
    closed: bool,
}

fn layer(op: Op) -> Layer {
    named(op, &Layers::default())
}

fn named(op: Op, names: &Layers) -> Layer {
    let (name, color, aci) = match op {
        Op::Cut => (&names.cut, "#ff0000", 1),
        Op::Mark => (&names.mark, "#0000ff", 5),
        Op::Bend => (&names.bend, "#00ff00", 3),
        Op::Ignore => (&names.ignore, "#808080", 8),
    };
    Layer { name: clean(name), color: color.into(), aci: Some(aci) }
}

/// DXF katman adında yasak olan karakterler alt çizgi olur; boş ad "0" katmanıdır.
fn clean(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_control() || "<>/\\\":;?*|=,`".contains(c) { '_' } else { c }).take(255).collect();
    if s.is_empty() { "0".into() } else { s }
}

/// Bir parçanın plakadaki çizgileri: önce markalama, sonra delikler, en son dış hat.
/// Makineler dosya sırasıyla keser; dış hat önce kesilirse parça kayar.
fn pieces(item: &Item, options: &Options, shift: [f64; 2]) -> Vec<Piece> {
    let place = Affine::placement(&item.at).then(snp_geom::translation(shift));
    let s = item.shape;
    s.lines
        .iter()
        .chain(&s.holes)
        .chain([&s.outer])
        .flat_map(|p| {
            let op = item.ops.get(p.style).copied().unwrap_or(Op::Cut);
            let layer = match item.styles.get(p.style) {
                Some(s) if options.original_layers => Layer { name: clean(&s.layer), color: s.color.clone(), aci: s.aci },
                _ => named(op, &options.layers),
            };
            p.cut_pieces().into_iter().map(move |(c, closed)| Piece { op, layer: layer.clone(), curve: c.transformed(&place), closed })
        })
        .collect()
}
