//! Dosya okuma. İki adımdır:
//!
//! 1. [`read`] dosyayı çizim birimiyle, özgün eğriler ve stiller olarak açar ([`Raw`]).
//! 2. [`build`] ölçeği ve katman işlemlerini uygular, onarır ve parçalara ayırır.
//!
//! Kullanıcı birimi veya bir katmanı değiştirince yalnız ikinci adım yinelenir.
use std::collections::BTreeMap;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use snp_geom::{
    Affine, Path, Point, arcs, bounds,
    chain::{self, chain},
    parts::{Found, tree},
};

pub use snp_geom::chain::{Fix, FixKind};

mod dwg;
mod dxf;
mod lbrn;
mod pdf;
pub mod shape;
mod svg;
pub mod table;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub layer: String,
    /// `#rrggbb`; otomatik (siyah/beyaz) renk `#000000`.
    pub color: String,
    /// Çizimde AutoCAD renk numarası varsa.
    pub aci: Option<u8>,
    /// Kapalı veya donmuş katman.
    pub hidden: bool,
    pub count: usize,
    /// Dosya katmanın işlemini kendisi söylüyorsa (LightBurn).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<Op>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitSource {
    /// Dosyada açıkça yazıyor.
    File,
    /// `$MEASUREMENT` ipucundan veya programın alışkanlığından tahmin.
    Hint,
    /// Hiç bilgi yok; milimetre varsayıldı.
    Assumed,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Unit {
    /// Bir çizim biriminin milimetre karşılığı.
    pub mm: f64,
    pub source: UnitSource,
}

/// Kullanıcıya gösterilecek uyarı; metni arayüz dilinde kurulur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    pub detail: String,
}

impl Warning {
    fn new(code: &str, detail: impl ToString) -> Self {
        Self { code: code.into(), detail: detail.to_string() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Text {
    pub value: String,
    pub at: Point,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Raw {
    pub paths: Vec<Path>,
    pub styles: Vec<Style>,
    pub unit: Unit,
    pub texts: Vec<Text>,
    /// Geometriye çevrilmeyen nesneler: tür → adet.
    pub skipped: BTreeMap<String, usize>,
    pub warnings: Vec<Warning>,
}

#[derive(Default)]
struct Styles(Vec<Style>);

impl Styles {
    fn id(&mut self, layer: &str, color: String, aci: Option<u8>, hidden: bool) -> usize {
        let found = self.0.iter().position(|s| s.layer == layer && s.color == color);
        let i = found.unwrap_or_else(|| {
            self.0.push(Style { layer: layer.into(), color, aci, hidden, count: 0, op: None });
            self.0.len() - 1
        });
        self.0[i].count += 1;
        i
    }
}

/// Bir dosyada açılabilecek en çok nesne; iç içe blok bombasına karşı.
const MAX_PATHS: usize = 1_000_000;

pub fn read(name: &str, bytes: &[u8]) -> Result<Raw> {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    let mut raw = match ext.as_str() {
        "dxf" => dxf::read(bytes)?,
        "dwg" => dwg::read(bytes)?,
        "svg" => svg::read(bytes)?,
        "pdf" | "ai" | "eps" => pdf::read(name, bytes)?,
        "lbrn" | "lbrn2" => lbrn::read(bytes)?,
        "sekil" => shape::read(bytes)?,
        _ if head.contains("<svg") => svg::read(bytes)?,
        _ if head.starts_with("ac10") => dwg::read(bytes)?,
        _ if head.contains("%pdf-") => pdf::read(name, bytes)?,
        _ if head.contains("<lightburnproject") => lbrn::read(bytes)?,
        _ if head.starts_with("autocad binary dxf") || head.contains("section") => dxf::read(bytes)?,
        _ => bail!("desteklenmeyen dosya türü: .{ext}"),
    };
    let finite = |p: &Path| p.flatten(1.0).iter().flatten().all(|v| v.is_finite() && v.abs() < 1e9);
    let before = raw.paths.len();
    raw.paths.retain(finite);
    if raw.paths.len() < before {
        raw.warnings.push(Warning::new("bad_numbers", before - raw.paths.len()));
    }
    Ok(raw)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Cut,
    Mark,
    Bend,
    Ignore,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    /// Bir çizim biriminin milimetre karşılığı.
    pub scale: f64,
    /// Stil sırasına göre işlem.
    pub ops: Vec<Op>,
    #[serde(default)]
    pub chain: chain::Options,
}

/// Çizimde parçanın içine yazılmış ad ve adet (`KAPAK,4`, `KAPAK x4`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub quantity: Option<u32>,
}

/// `AD,ADET` · `AD;ADET` · `AD x4` · `4 x AD` · yalnız `AD`.
pub fn label(text: &str) -> Option<Label> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 80 || t.contains('\n') {
        return None;
    }
    let count = |s: &str| s.trim().trim_end_matches("adet").trim().parse::<u32>().ok().filter(|n| (1..=10_000).contains(n));
    if let Some((name, n)) = t.rsplit_once([',', ';']).and_then(|(a, b)| Some((a.trim(), count(b)?)))
        && !name.is_empty()
    {
        return Some(Label { name: name.into(), quantity: Some(n) });
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if let [name @ .., last] = &words[..]
        && !name.is_empty()
        && let Some(n) = last.strip_prefix(['x', 'X', '×']).and_then(count)
    {
        return Some(Label { name: name.join(" "), quantity: Some(n) });
    }
    if let [n, x, name @ ..] = &words[..]
        && matches!(*x, "x" | "X" | "×")
        && !name.is_empty()
        && let Some(n) = count(n)
    {
        return Some(Label { name: name.join(" "), quantity: Some(n) });
    }
    Some(Label { name: t.into(), quantity: None })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Built {
    pub parts: Vec<Found>,
    /// Parça sırasıyla; içinde yazı yoksa boş.
    pub labels: Vec<Option<Label>>,
    pub fixes: Vec<Fix>,
    pub warnings: Vec<Warning>,
    /// Bütün çizimin ölçüsü (mm), yok sayılan stiller hariç.
    pub size: [f64; 2],
}

const CUT: &[&str] = &["cut", "kes", "outline", "profile", "contour", "kontur", "dış hat", "dis hat"];
const MARK: &[&str] = &["mark", "engrav", "etch", "scribe", "score", "yazı", "yazi", "text", "kazı", "kazi", "dim", "ölçü", "olcu"];
const BEND: &[&str] = &["bend", "bük", "buk", "fold", "kat"];
const SKIP: &[&str] = &["sheet", "plaka", "levha", "frame", "çerçeve", "cerceve", "border", "defpoints", "construction", "yardımcı"];

fn named(layer: &str) -> Option<Op> {
    let l = layer.to_lowercase();
    let word = |w: &&&str| match w.len() {
        ..=3 => l.split(|c: char| !c.is_alphanumeric()).any(|x| x == **w),
        _ => l.contains(**w),
    };
    [(SKIP, Op::Ignore), (BEND, Op::Bend), (MARK, Op::Mark), (CUT, Op::Cut)].into_iter().find(|(words, _)| words.iter().any(|w| word(&w))).map(|x| x.1)
}

fn covers(a: &[f64; 4], b: &[f64; 4], slack: f64) -> bool {
    a[0] <= b[0] + slack && a[1] <= b[1] + slack && a[2] >= b[2] - slack && a[3] >= b[3] - slack
}

/// Her stil için işlem tahmini. Kullanıcıya her zaman tahmin olarak gösterilir.
pub fn guess(raw: &Raw, scale: f64) -> Vec<Op> {
    let mut ops: Vec<Option<Op>> = raw.styles.iter().map(|s| if s.hidden { Some(Op::Ignore) } else { s.op.or_else(|| named(&s.layer)) }).collect();
    struct Seen {
        closed: usize,
        bounds: [f64; 4],
        /// Tek kapalı çizginin, kutusuna oranla alanı.
        single: Option<f64>,
    }
    let seen: Vec<Seen> = (0..raw.styles.len())
        .map(|i| {
            let paths = scaled(raw, scale, |s| s == i);
            let flat: Vec<Vec<Point>> = paths.iter().map(|p| p.flatten(0.05)).collect();
            let b = bounds(flat.iter().flatten().copied());
            let done = chain(paths, &chain::Options::default(), &mut vec![]);
            let closed: Vec<f64> =
                done.iter().filter(|p| p.closed).map(|p| snp_geom::area(&p.flatten(0.05)).abs() / ((b[2] - b[0]) * (b[3] - b[1])).max(1e-9)).collect();
            let single = closed.first().copied().filter(|_| closed.len() == 1 && done.len() == 1);
            Seen { closed: closed.len(), bounds: b, single }
        })
        .collect();
    let live = |ops: &[Option<Op>]| -> Vec<usize> { (0..ops.len()).filter(|&i| ops[i].is_none() && raw.styles[i].count > 0).collect() };
    // Her şeyi çevreleyen tek dikdörtgen: plaka veya sayfa çerçevesi.
    let rest = live(&ops);
    for &i in &rest {
        let others: Vec<usize> = rest.iter().copied().filter(|&j| j != i).collect();
        // Elle konmuş etiket kutuları çerçeveden biraz taşabilir.
        let b = seen[i].bounds;
        let slack = 0.01 * (b[2] - b[0]).max(b[3] - b[1]);
        if seen[i].single.is_some_and(|fill| fill > 0.9)
            && others.iter().any(|&j| seen[j].closed > 0)
            && others.iter().all(|&j| covers(&b, &seen[j].bounds, slack))
        {
            ops[i] = Some(Op::Ignore);
        }
    }
    let rest = live(&ops);
    let named_cut = ops.contains(&Some(Op::Cut));
    // Lazerde yerleşik alışkanlık: kırmızı keser, diğer renkler kazır.
    let red = rest.iter().copied().find(|&i| raw.styles[i].color == "#ff0000" && seen[i].closed > 0);
    let red = red.filter(|&r| {
        let all = rest.iter().filter(|&&j| j != r).map(|&j| seen[j].bounds);
        let slack = 0.1 * (seen[r].bounds[2] - seen[r].bounds[0]).max(seen[r].bounds[3] - seen[r].bounds[1]);
        all.into_iter().all(|b| covers(&seen[r].bounds, &b, slack))
    });
    for &i in &rest {
        ops[i] = Some(match red {
            _ if named_cut => Op::Mark,
            Some(r) if i != r => Op::Mark,
            None if seen[i].closed == 0 && rest.iter().any(|&j| seen[j].closed > 0) => Op::Mark,
            _ => Op::Cut,
        });
    }
    ops.into_iter().map(|o| o.unwrap_or(Op::Ignore)).collect()
}

fn scaled(raw: &Raw, scale: f64, keep: impl Fn(usize) -> bool) -> Vec<Path> {
    let a = Affine::scale(scale);
    raw.paths.iter().filter(|p| keep(p.style)).map(|p| p.transformed(&a)).collect()
}

pub fn build(raw: &Raw, settings: &Settings) -> Built {
    let op = |s: usize| settings.ops.get(s).copied().unwrap_or(Op::Cut);
    let mut fixes = Vec::new();
    let recover = |mut paths: Vec<Path>, fixes: &mut Vec<Fix>| {
        if settings.chain.arcs {
            paths.iter_mut().for_each(|p| arcs::recover(p, &settings.chain, fixes));
        }
        paths
    };
    let cuts = chain(scaled(raw, settings.scale, |s| op(s) == Op::Cut), &settings.chain, &mut fixes);
    let (closed, mut lines): (Vec<Path>, Vec<Path>) = recover(cuts, &mut fixes).into_iter().partition(|p| p.closed);
    let open_cuts = lines.len();
    // Markalama çizgisinin açık olması kusur değildir; yalnız kopyalar bildirilir.
    let exact = chain::Options { close: 0.0, bridge: 0.0, undo: settings.chain.undo.clone(), ..Default::default() };
    for s in (0..raw.styles.len()).filter(|&s| matches!(op(s), Op::Mark | Op::Bend)) {
        let mut own = Vec::new();
        let marks = chain(scaled(raw, settings.scale, |x| x == s), &exact, &mut own);
        fixes.extend(own.into_iter().filter(|f| f.kind == FixKind::Duplicate));
        lines.extend(recover(marks, &mut fixes));
    }
    let b = bounds(closed.iter().chain(&lines).map(Path::bounds).flat_map(|b| [[b[0], b[1]], [b[2], b[3]]]));
    let size = if b[0].is_finite() { [b[2] - b[0], b[3] - b[1]] } else { [0.0; 2] };
    let mut t = tree(closed, lines);
    let mut warnings = raw.warnings.clone();
    let loose_cuts = t.loose.iter().filter(|p| op(p.style) == Op::Cut).count();
    if loose_cuts > 0 {
        warnings.push(Warning::new("open_cuts", loose_cuts));
    }
    if open_cuts > loose_cuts {
        warnings.push(Warning::new("inner_cuts", open_cuts - loose_cuts));
    }
    if t.loose.len() > loose_cuts {
        warnings.push(Warning::new("loose_marks", t.loose.len() - loose_cuts));
    }
    // Kendini kesen dış hat yerleştirilemez; sessizce düşmez, bildirilir.
    let before = t.parts.len();
    t.parts.retain(|p| p.shape.nesting().is_ok());
    if t.parts.len() < before {
        warnings.push(Warning::new("self_crossing", before - t.parts.len()));
    }
    // Yazı, içinde durduğu parçanındır; adetli yazı önceliklidir.
    let outer: Vec<_> = t.parts.iter().map(|p| p.shape.outer.flatten(0.1)).collect();
    let labels = t
        .parts
        .iter()
        .zip(&outer)
        .map(|(p, ring)| {
            let mine = raw.texts.iter().filter(|x| {
                let q = x.at.map(|v| v * settings.scale);
                p.at.iter().any(|a| snp_geom::inside([q[0] - a[0], q[1] - a[1]], ring))
            });
            mine.filter_map(|x| label(&x.value)).max_by_key(|l| l.quantity.is_some())
        })
        .collect();
    for (kind, n) in &raw.skipped {
        warnings.push(Warning::new("skipped", format!("{kind} {n}")));
    }
    Built { parts: t.parts, labels, fixes, warnings, size }
}

/// Eksen uzunlukları eşit olmayan dönüşümde yay artık elips yayıdır ve eksenleri
/// değişir; böyle yaylar önce kübiğe çevrilir (sapma yarıçapın 1e-7'sinden küçük).
fn placed(path: &Path, a: &Affine) -> Path {
    let (x, y) = ([a.m[0][0], a.m[1][0]], [a.m[0][1], a.m[1][1]]);
    let (lx, ly) = (x[0].hypot(x[1]), y[0].hypot(y[1]));
    let similar = lx > 0.0 && (lx - ly).abs() <= 1e-9 * lx.max(ly) && (x[0] * y[0] + x[1] * y[1]).abs() <= 1e-9 * lx * ly;
    if similar {
        return path.transformed(a);
    }
    use snp_geom::Segment;
    let mut out = path.clone();
    out.curve.segments = path
        .curve
        .segments
        .iter()
        .flat_map(|s| match s {
            Segment::Arc { center, radii, rotation, start, sweep } => {
                let n = (sweep.abs() / (std::f64::consts::PI / 8.0)).ceil().max(1.0);
                let step = sweep / n;
                let k = 4.0 / 3.0 * (step / 4.0).tan();
                let (rs, rc) = rotation.sin_cos();
                let at = |u: f64, v: f64| {
                    let (u, v) = (u * radii[0], v * radii[1]);
                    [center[0] + rc * u - rs * v, center[1] + rs * u + rc * v]
                };
                (0..n as usize)
                    .map(|i| {
                        let (s0, c0) = (start + step * i as f64).sin_cos();
                        let (s1, c1) = (start + step * (i + 1) as f64).sin_cos();
                        Segment::Cubic { controls: [at(c0 - k * s0, s0 + k * c0), at(c1 + k * s1, s1 - k * c1)], to: at(c1, s1) }
                    })
                    .collect()
            }
            s => vec![s.clone()],
        })
        .collect();
    out.transformed(a)
}

#[cfg(test)]
mod tests {
    use super::label;

    #[test]
    fn parca_yazisindan_ad_ve_adet() {
        let l = |t: &str| label(t).map(|l| (l.name, l.quantity));
        assert_eq!(l("KAPAK,4"), Some(("KAPAK".into(), Some(4))));
        assert_eq!(l(" Sol yan ; 12 adet"), Some(("Sol yan".into(), Some(12))));
        assert_eq!(l("Raf x3"), Some(("Raf".into(), Some(3))));
        assert_eq!(l("2 x Ön kapak"), Some(("Ön kapak".into(), Some(2))));
        assert_eq!(l("M8, 0"), Some(("M8, 0".into(), None)));
        assert_eq!(l("12"), Some(("12".into(), None)));
        assert_eq!(l("  "), None);
    }
}
