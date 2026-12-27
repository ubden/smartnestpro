//! Dunnock bağdaştırıcısı. Tek iş parçacıklı ve belirlenimcidir; ara sonuç bildirmez.
use std::{collections::HashMap, path::Path};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use snp_host::Instant;

use crate::{Job, Layout, NestEngine, Placement, Rotations, Sheet, SolveOptions, checked};

/// Dunnock istenen boşluğun yaklaşık 0,003 mm altına inebiliyor (ölçüldü) ve sıfır boşluğu
/// kabul etmiyor; doğrulayıcı ikisini de reddederdi.
const EXTRA: f64 = 0.005;

pub struct Dunnock(snp_dunnock::Dunnock);

#[derive(Deserialize)]
struct Plan {
    strategy: String,
    sheets: Vec<PlanSheet>,
}

#[derive(Deserialize)]
struct PlanSheet {
    format_id: String,
    placements: Vec<PlanPlacement>,
}

#[derive(Deserialize)]
struct PlanPlacement {
    part_id: String,
    x_mm: f64,
    y_mm: f64,
    rotation_deg: f64,
}

/// Son plaka x boyunca sıkıştırılır, ortak ölçüt ise y boyuncadır. İş bu yüzden -90 derece
/// döndürülüp çözülür. Düzlemde dönüşler yer değiştirdiğinden parça açısı değişmez.
fn turn(p: [f64; 2]) -> [f64; 2] {
    [p[1], -p[0]]
}

fn is(x: f64, step: f64) -> bool {
    (x / step - (x / step).round()).abs() < 1e-9
}

/// Tek işte tek dönüş kümesi olabilir: bütün parçalara izinli en geniş küme.
fn step(job: &Job) -> Option<u32> {
    // Genişten dara: 90 (dört yön), 180 (iki yön), 0 (dönmez).
    let narrow = |step| [90, 180, 0].iter().position(|s| *s == step);
    let mut out = 90;
    for p in &job.parts {
        let turns: Vec<f64> = match &p.rotations {
            Rotations::Free => continue,
            Rotations::Step { degrees } if is(90.0, *degrees) => continue,
            Rotations::Step { degrees } if is(180.0, *degrees) => vec![0.0, 180.0],
            Rotations::Step { .. } => vec![0.0],
            Rotations::List { degrees } => degrees.iter().map(|d| d.rem_euclid(360.0)).collect(),
        };
        let has = |a: f64| turns.iter().any(|t| (t - a).abs() < 1e-9);
        let own = if !has(0.0) {
            return None;
        } else if !has(180.0) {
            0
        } else if has(90.0) && has(270.0) {
            90
        } else {
            180
        };
        if narrow(own) > narrow(out) {
            out = own;
        }
    }
    Some(out)
}

impl Dunnock {
    pub fn load(path: &Path) -> Result<Self> {
        Ok(Self(snp_dunnock::Dunnock::load(path)?))
    }

    /// Yalnız dikdörtgen plaka ve tek gövdeli parça.
    pub fn supports(job: &Job) -> bool {
        job.stocks.iter().all(|s| {
            let m = s.margins;
            s.outline.is_empty() && s.defects.is_empty() && [m.left, m.right, m.top, m.bottom].iter().all(|v| *v == m.left)
        }) && job.stocks.windows(2).all(|w| w[0].margins.left == w[1].margins.left)
            && job.parts.iter().all(|p| p.geometry.len() == 1)
            && step(job).is_some()
    }

    /// `preset`: 0 hızlı, 1 dengeli, 2 kapsamlı; `search` kapalıysa yalnız ilk yerleşim.
    fn nest(&self, job: &Job, preset: u8, seed: u64, search: bool) -> Result<Layout> {
        let step = step(job).context("dönüş kümesi desteklenmiyor")?;
        // Yalnız serbest dönen işte parça önce en küçük kutusuna doğrultulabilir.
        let straighten = job.parts.iter().all(|p| matches!(p.rotations, Rotations::Free));
        let edge = job.stocks.first().map_or(0.0, |s| s.margins.left) + job.edge_clearance.max(0.0);
        let mut b: Vec<u8> = b"PNC1".to_vec();
        let f = |b: &mut Vec<u8>, v: f64| b.extend(v.to_le_bytes());
        let n = |b: &mut Vec<u8>, v: usize| b.extend((v as u32).to_le_bytes());
        let ring = |b: &mut Vec<u8>, r: &[[f64; 2]]| {
            n(b, r.len());
            r.iter().flat_map(|p| turn(*p)).for_each(|v| f(b, v));
        };
        n(&mut b, 6);
        f(&mut b, job.clearance + EXTRA);
        f(&mut b, edge);
        n(&mut b, step as usize);
        f(&mut b, 0.0);
        f(&mut b, 1.0);
        b.push(0);
        [0.0, 0.0].iter().for_each(|v| f(&mut b, *v));
        b.extend([u8::from(straighten && step == 90), u8::from(search), preset]);
        b.extend(seed.to_le_bytes());
        n(&mut b, job.stocks.len());
        for (i, s) in job.stocks.iter().enumerate() {
            let id = i.to_string();
            n(&mut b, id.len());
            b.extend(id.as_bytes());
            f(&mut b, s.height);
            f(&mut b, s.width);
            b.push(1);
            b.extend(i64::from(s.count.unwrap_or(0)).to_le_bytes());
        }
        n(&mut b, job.parts.len());
        for (i, p) in job.parts.iter().enumerate() {
            let id = i.to_string();
            n(&mut b, id.len());
            b.extend(id.as_bytes());
            n(&mut b, p.quantity as usize);
            b.push(0);
            b.extend(0i32.to_le_bytes());
            let g = &p.geometry[0];
            ring(&mut b, &g.outer);
            n(&mut b, g.holes.len());
            g.holes.iter().for_each(|h| ring(&mut b, h));
        }
        let plans: Vec<Plan> = serde_json::from_str(&self.0.compute(&b)?).context("Dunnock çıktısı okunamadı")?;
        let limited = job.stocks.iter().any(|s| s.count.is_some());
        let plan = plans.iter().find(|p| limited && p.strategy == "stock").or(plans.first()).context("Dunnock plan üretmedi")?;
        let mut copies: HashMap<usize, u32> = HashMap::new();
        let mut left: Vec<u32> = job.stocks.iter().map(|s| s.count.unwrap_or(u32::MAX)).collect();
        let mut out = Layout { version: 1, units: job.units, sheets: vec![], placements: vec![] };
        for sheet in &plan.sheets {
            let k: usize = sheet.format_id.parse()?;
            // Stoktan fazla plaka istenmişse fazlası yok sayılır; parçalar yerleşmemiş kalır.
            if left[k] == 0 {
                continue;
            }
            left[k] -= 1;
            let id = format!("s{}", out.sheets.len());
            for p in &sheet.placements {
                let i: usize = p.part_id.parse()?;
                let (s, c) = p.rotation_deg.to_radians().sin_cos();
                let low = job.parts[i].geometry[0]
                    .outer
                    .iter()
                    .map(|q| turn(*q))
                    .fold([f64::INFINITY; 2], |m, q| [m[0].min(c * q[0] - s * q[1]), m[1].min(s * q[0] + c * q[1])]);
                let copy = copies.entry(i).or_default();
                out.placements.push(Placement {
                    part_id: job.parts[i].id.clone(),
                    copy_index: *copy,
                    sheet_id: id.clone(),
                    transform: nestbolt_validator::RigidTransform {
                        translation: [job.stocks[k].width - (p.y_mm - low[1]), p.x_mm - low[0]],
                        rotation_radians: p.rotation_deg.to_radians(),
                        mirrored: false,
                    },
                });
                *copy += 1;
            }
            out.sheets.push(Sheet { id, stock_id: job.stocks[k].id.clone() });
        }
        Ok(out)
    }
}

impl NestEngine for Dunnock {
    fn name(&self) -> &'static str {
        "Dunnock 2.0.0"
    }

    fn accepts(&self, job: &Job) -> bool {
        Self::supports(job)
    }

    fn solve(&self, job: &Job, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
        ensure!(Self::supports(job), "bu iş Dunnock'a uygun değil");
        let start = Instant::now();
        let mut good = 0;
        let mut reason = String::new();
        let mut run = |preset, seed, search| -> Result<f64> {
            let t = Instant::now();
            let layout = self.nest(job, preset, seed, search)?;
            match checked(job, &layout) {
                Ok(_) => {
                    good += 1;
                    found(layout);
                }
                Err(e) => reason = e.to_string(),
            }
            Ok(t.elapsed().as_secs_f64())
        };
        run(0, options.seed, false)?;
        let fast = run(0, options.seed, true)?;
        if options.repeatable {
            run(1, options.seed, true)?;
        } else {
            // Hazır ayarların iş miktarı yaklaşık 1:10:60'tır. Süreç, süre dolunca
            // dışarıdan kapatılır; yine de bitmeyecek arama başlatılmaz.
            let mut seed = options.seed;
            let left = |t: &Instant| options.seconds - t.elapsed().as_secs_f64();
            for (preset, cost) in [(2, 75.0), (1, 12.0)] {
                if fast * cost < left(&start) {
                    run(preset, seed, true)?;
                }
            }
            while fast * 1.2 < left(&start) && seed < options.seed + 1000 {
                seed += 1;
                run(0, seed, true)?;
            }
        }
        ensure!(good > 0, "Dunnock geçerli yerleşim bulamadı: {reason}");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, Part, Stock, better};
    use nestbolt_validator::{Units, job::rectangle};

    pub fn job(turns: &[Rotations]) -> Job {
        let part = |(i, r): (usize, &Rotations)| Part {
            id: format!("p{i}"),
            quantity: 6,
            geometry: vec![rectangle(0.0, 0.0, 300.0 + 10.0 * i as f64, 90.0)],
            rotations: r.clone(),
            allow_mirror: false,
            priority: 1.0,
        };
        Job {
            version: 1,
            name: "t".into(),
            units: Units::Mm,
            parts: turns.iter().enumerate().map(part).collect(),
            stocks: vec![Stock { id: "a".into(), width: 1000.0, height: 700.0, count: None, margins: Default::default(), outline: vec![], defects: vec![] }],
            clearance: 5.0,
            edge_clearance: 10.0,
            mode: Mode::All,
        }
    }

    fn library() -> std::path::PathBuf {
        crate::race::Tools::vendor().dunnock.expect("önce: node tools/paket/motor.mjs dunnock")
    }

    #[test]
    fn donus_kumesi_en_dar_olandir() {
        let list = |d: &[f64]| Rotations::List { degrees: d.to_vec() };
        assert_eq!(step(&job(&[Rotations::Free, list(&[0., 180.])])), Some(180));
        assert_eq!(step(&job(&[list(&[0.]), Rotations::Step { degrees: 90.0 }])), Some(0));
        assert_eq!(step(&job(&[Rotations::Step { degrees: 45.0 }])), Some(90));
        assert_eq!(step(&job(&[list(&[90.])])), None);
    }

    #[test]
    fn her_donus_kumesinde_denetimden_gecer_ve_yinelenir() {
        let d = Dunnock::load(&library()).unwrap();
        for turns in
            [vec![Rotations::Free; 2], vec![Rotations::List { degrees: vec![0., 180.] }; 2], vec![Rotations::List { degrees: vec![0.] }, Rotations::Free]]
        {
            let job = job(&turns);
            let (a, b) = (d.nest(&job, 0, 3, true).unwrap(), d.nest(&job, 0, 3, true).unwrap());
            let m = checked(&job, &a).unwrap();
            assert_eq!((m.placed_parts, m.sheets_used), (12, 1));
            assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
            assert!(!better(&m, &m));
        }
    }

    #[test]
    fn sinirli_stokta_kalan_parca_yerlesmemis_sayilir() {
        let d = Dunnock::load(&library()).unwrap();
        let mut job = job(&[Rotations::Free]);
        job.parts[0].quantity = 40;
        job.stocks[0].count = Some(1);
        let m = checked(&job, &d.nest(&job, 0, 0, true).unwrap()).unwrap();
        assert!(m.sheets_used == 1 && m.placed_parts > 10 && m.placed_parts < 40, "{m:?}");
    }
}
