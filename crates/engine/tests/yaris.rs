//! Ayrı süreçte iki motor. Test süreci kendini `--worker` ile çağıramaz; örnek program kullanılır.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use snp_engine::{
    Job, Mode, NestEngine, Nestbolt, SolveOptions, checked,
    race::{Race, Tools},
    worker::EngineKind,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn job(name: &str) -> Job {
    serde_json::from_str(&std::fs::read_to_string(root().join(format!("bench/jobs/{name}.json"))).unwrap()).unwrap()
}

/// `cargo test` örnekleri de derler; yolu test programının yanındaki `examples` klasörüdür.
fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("coz{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("coz örneği derlenmemiş")
}

fn options(seconds: f64) -> SolveOptions {
    SolveOptions { seconds, seed: 1, repeatable: false }
}

#[test]
fn en_iyi_sonuc_denetimden_gecer() {
    let job = job("w03-kasa-parca");
    let best = Race::start(&worker(), Tools { saw: None, ..Tools::vendor() }, job.clone(), Default::default(), options(4.0))
        .unwrap()
        .finish()
        .unwrap();
    let wanted: u32 = job.parts.iter().map(|p| p.quantity).sum();
    assert_eq!(checked(&job, &best.layout).unwrap().placed_parts, wanted as usize);
}

#[test]
fn iptal_hemen_durur_ve_son_sonucu_korur() {
    let mut race = Race::start(&worker(), Default::default(), job("m09-500-parca"), Default::default(), options(60.0)).unwrap();
    while race.best.is_none() {
        assert!(race.step(Duration::from_millis(50)));
    }
    let t = Instant::now();
    race.stop();
    assert!(t.elapsed() < Duration::from_millis(200), "{:?}", t.elapsed());
    assert!(race.best.is_some() && !race.step(Duration::ZERO));
}

#[test]
fn bir_motor_cokse_de_digeri_surer() {
    let job = job("m05-tekrar-L");
    let race = Race::start(&worker(), Tools { dunnock: Some(root().join("yok.dll")), saw: None }, job, Default::default(), options(4.0)).unwrap();
    assert_eq!(race.finish().unwrap().engine, EngineKind::Nestbolt);
}

#[test]
fn cakisan_yerlesim_reddedilir() {
    let job = job("w03-kasa-parca");
    let mut last = None;
    Nestbolt.solve(&job, options(5.0), &mut |l| last = Some(l)).unwrap();
    let mut l = last.unwrap();
    assert!(checked(&job, &l).is_ok());
    let first = l.placements[0].clone();
    let other = l.placements.iter_mut().skip(1).find(|p| p.part_id == first.part_id).unwrap();
    other.sheet_id = first.sheet_id.clone();
    other.transform = first.transform;
    assert!(checked(&job, &l).is_err());
}

#[test]
fn sinirli_stokta_sigdigi_kadari_yerlesir() {
    let mut job = job("m05-tekrar-L");
    job.stocks[0].count = Some(1);
    job.parts.iter_mut().for_each(|p| p.quantity *= 2);
    let mut last = None;
    Nestbolt.solve(&job, options(4.0), &mut |l| last = Some(l)).unwrap();
    let m = checked(&job, &last.unwrap()).unwrap();
    assert!(m.sheets_used == 1 && m.placed_parts > 50 && job.mode == Mode::All);
}

/// Yuvarlak, delikli parçalar ve gerekenin çok altında, iki ölçülü stok: süre kısa olsa da
/// her motor sığdığı kadarını vermeli.
#[test]
fn stok_yetmezse_yine_sonuc_cikar() {
    let mut job = job("m03-flans-pul");
    job.parts.iter_mut().for_each(|p| p.quantity *= 3);
    let small = snp_engine::Stock { id: "küçük".into(), width: job.stocks[0].width * 0.7, count: Some(1), ..job.stocks[0].clone() };
    job.stocks[0].count = Some(1);
    job.stocks.truncate(1);
    job.stocks.push(small);
    for library in [Tools::vendor().dunnock, None] {
        let best = Race::start(&worker(), Tools { dunnock: library, saw: None }, job.clone(), Default::default(), options(4.0)).unwrap().finish().unwrap();
        assert!(best.metrics.sheets_used == 2 && best.metrics.placed_parts < best.metrics.requested_parts, "{:?}", best.metrics);
    }
}

/// Bütün çekirdekleri dolu bir bilgisayarda tek motorla bile ilk sonuç gelir.
#[test]
fn mesgul_bilgisayarda_ilk_sonuc_gelir() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let stop = Arc::new(AtomicBool::new(false));
    let burners: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get()))
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    std::hint::spin_loop()
                }
            })
        })
        .collect();
    let mut race = Race::start(&worker(), Default::default(), job("m05-tekrar-L"), Default::default(), options(10.0)).unwrap();
    while race.best.is_none() && race.elapsed() < 10.0 {
        race.step(Duration::from_millis(50));
    }
    stop.store(true, Ordering::Relaxed);
    burners.into_iter().for_each(|b| b.join().unwrap());
    assert!(race.best.is_some(), "{:?}", race.errors);
}
