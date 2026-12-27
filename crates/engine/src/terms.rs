//! Nestbolt iş biçiminde karşılığı olmayan kurallar: ayrı boşluklar, maliyet, önce artık,
//! sabit parçalar, dolgu parçaları ve gruplar.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use nestbolt_validator::{Footprint, Polygon, RigidTransform, Units, job::rectangle};
use serde::{Deserialize, Serialize};

use crate::{Job, Layout, Placement, Repeat, Saw, Sheet, Stock, Weave};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Terms {
    /// Kusurlu bölgeye bırakılacak boşluk; boşsa kenar payı.
    pub defect_gap: Option<f64>,
    /// Plaka kimliği → mm² başına göreli maliyet; yazılmayan 1'dir.
    pub prices: BTreeMap<String, f64>,
    /// Yenisi açılmadan önce tüketilecek plakalar (artıklar).
    pub first: BTreeSet<String>,
    /// Üzerinde sabit parça olan plakalar; parçalar yerinden oynamaz.
    pub open: Vec<Open>,
    /// Yalnız boşluğa giren, yeni plaka açmayan parçalar.
    pub fillers: BTreeSet<String>,
    /// Parça → grup: her grup kendi plakalarında kalır.
    pub groups: BTreeMap<String, u32>,
    /// Parça → ağırlık: stok yetmezse büyük olan önce yerleşir. Yazılmayan 1'dir.
    pub weights: BTreeMap<String, f64>,
    /// Uçtan uca testere veya makas kesimi.
    pub saw: Option<Saw>,
    /// Çubuk, profil, boru: plakanın eni çubuğun boyudur.
    pub bar: bool,
    /// Testerede parça → (yığın, sıra): yığının parçaları bu sırayla kesilir.
    pub stacks: BTreeMap<String, (u32, u32)>,
    /// Top veya rulo: açık uç x yönündedir, kullanılan boy kısaltılır.
    pub long: bool,
    pub repeat: Repeat,
    /// Plaka kimliği → düşük kaliteli bölgeler (deri).
    pub zones: BTreeMap<String, Vec<Zone>>,
    /// Parça → kabul ettiği en düşük kalite; yazılmayan her bölgeye girer. 1 en iyisidir.
    pub grades: BTreeMap<String, u8>,
    /// Plaka kimliği → kumaş deseni.
    pub weaves: BTreeMap<String, Weave>,
    /// Desende eşlenen parça → eşleme noktası (parçanın kendi koordinatında).
    pub points: BTreeMap<String, [f64; 2]>,
}

/// Plakanın kalitesi düşük bir bölgesi. İşaretsiz yer 1. kalitedir; sayı büyüdükçe kalite düşer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Zone {
    pub grade: u8,
    pub shape: Polygon,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Open {
    pub sheet: Sheet,
    pub placements: Vec<Placement>,
}

impl Terms {
    pub fn price(&self, stock: &str) -> f64 {
        self.prices.get(stock).copied().unwrap_or(1.0)
    }

    pub fn weight(&self, part: &str) -> f64 {
        self.weights.get(part).copied().unwrap_or(1.0)
    }

    pub fn defect_gap(&self, job: &Job) -> f64 {
        self.defect_gap.unwrap_or(job.edge_clearance)
    }

    /// Tek bir arama yetiyor mu, yoksa iş aşamalara mı bölünmeli?
    pub fn staged(&self) -> bool {
        !(self.first.is_empty()
            && self.open.is_empty()
            && self.fillers.is_empty()
            && self.groups.is_empty()
            && self.prices.is_empty()
            && self.weights.is_empty()
            && self.zones.is_empty()
            && self.repeat == Repeat::Off)
    }

    /// Kalitesi `grade`den düşük bölgeler, engel olarak.
    pub(crate) fn walls(&self, stock: &str, grade: u8) -> Result<Vec<Polygon>> {
        let zones = self.zones.get(stock).into_iter().flatten().filter(|z| z.grade > grade);
        Ok(zones.map(|z| grown(&z.shape, 0.05)).collect::<Result<Vec<_>>>()?.concat())
    }

    pub(crate) fn grade(&self, part: &str) -> u8 {
        self.grades.get(part).copied().unwrap_or(u8::MAX)
    }

    /// Sabit parçalarla başlayan boş yerleşim.
    pub fn start(&self, job: &Job) -> Layout {
        Layout {
            version: 1,
            units: job.units,
            sheets: self.open.iter().map(|o| o.sheet.clone()).collect(),
            placements: self.open.iter().flat_map(|o| o.placements.iter().cloned()).collect(),
        }
    }
}

const STILL: RigidTransform = RigidTransform { translation: [0.0; 2], rotation_radians: 0.0, mirrored: false };

pub(crate) fn grown(p: &Polygon, by: f64) -> Result<Vec<Polygon>> {
    if by < 1e-9 {
        return Ok(vec![p.clone()]);
    }
    Footprint::new(p, Units::Mm, STILL)?.expand(by)?.polygons()
}

/// Dış hattı `by` kadar içeri alır.
pub fn shrunk(outline: &[Polygon], by: f64) -> Result<Vec<Polygon>> {
    if by < 1e-9 {
        return Ok(outline.to_vec());
    }
    let body = Footprint::from_polygons(outline, Units::Mm, STILL)?;
    let [x0, y0, x1, y1] = body.bounds();
    let m = by + 10.0;
    let around = Footprint::new(&rectangle(x0 - m, y0 - m, x1 - x0 + 2.0 * m, y1 - y0 + 2.0 * m), Units::Mm, STILL)?;
    let outside = around.subtract(&body)?.context("dış hat boş")?.expand(by)?;
    body.subtract(&outside)?.map_or(Ok(vec![]), |f| f.polygons())
}

/// Bir parçanın plakadaki çokgenleri.
pub fn put(geometry: &[Polygon], t: &RigidTransform) -> Vec<Polygon> {
    let (sin, cos) = t.rotation_radians.sin_cos();
    let ring = |r: &Vec<[f64; 2]>| -> Vec<[f64; 2]> {
        r.iter()
            .map(|&[x, y]| {
                let x = if t.mirrored { -x } else { x };
                [x * cos - y * sin + t.translation[0], x * sin + y * cos + t.translation[1]]
            })
            .collect()
    };
    geometry.iter().map(|g| Polygon { outer: ring(&g.outer), holes: g.holes.iter().map(ring).collect() }).collect()
}

/// Motorlar kenar ile kusur için tek boşluk bilir. Ortak boşluk en küçüğüdür; büyük olanların
/// farkı plakanın şekline işlenir. `taken`: plaka kimliği → üzerindeki yerleşmiş parçalar.
pub fn plain(job: &Job, terms: &Terms, taken: &BTreeMap<String, Vec<Polygon>>) -> Result<Job> {
    let (edge, defect) = (job.edge_clearance, terms.defect_gap(job));
    let mut base = edge;
    if job.stocks.iter().any(|s| !s.defects.is_empty()) {
        base = base.min(defect);
    }
    if !taken.is_empty() {
        base = base.min(job.clearance);
    }
    let stocks = job
        .stocks
        .iter()
        .map(|s| {
            let mut s: Stock = s.clone();
            if s.outline.is_empty() {
                for v in [&mut s.margins.left, &mut s.margins.right, &mut s.margins.top, &mut s.margins.bottom] {
                    *v += edge - base;
                }
            } else {
                s.outline = shrunk(&s.outline, edge - base)?;
            }
            s.defects = s.defects.iter().map(|d| grown(d, defect - base)).collect::<Result<Vec<_>>>()?.concat();
            // Yaylar çokgenle büyütülür; küçük pay kirişin içeride kalmasını karşılar.
            for p in taken.get(&s.id).into_iter().flatten() {
                s.defects.extend(grown(p, job.clearance - base + 0.02)?);
            }
            Ok(s)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Job { stocks, edge_clearance: base, ..job.clone() })
}
