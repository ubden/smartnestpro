//! Bir projede hazırlık, arama ve denetim sürelerini ölçer:
//! `cargo run --release -p snp-app --example olc -- is.snest 5 [tohum] [boşluk farkı] [iş.json]`
use std::{
    path::Path,
    time::{Duration, Instant},
};

use snp_app::{
    Tools,
    project::{self, Keep, Work},
    worker,
};
use snp_engine::{SolveOptions, check, race::Race};

fn main() -> anyhow::Result<()> {
    if worker() {
        return Ok(());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let project = project::open(Path::new(&args[0]))?;
    let t = Instant::now();
    let blocked = project.blocked();
    println!("sığma denetimi  {:?}", t.elapsed());
    let t = Instant::now();
    let Work { mut job, fine, terms, .. } = project.work(&blocked, Keep::Pinned)?;
    println!("arama çokgeni   {:?}  köşe {:?}", t.elapsed(), job.parts.iter().map(|p| p.geometry[0].outer.len()).collect::<Vec<_>>());
    println!("ince çokgen     köşe {:?}", fine.parts.iter().map(|p| p.geometry[0].outer.len()).collect::<Vec<_>>());
    if let Some(p) = args.get(4) {
        return Ok(std::fs::write(p, serde_json::to_string(&job)?)?); // tek motorla denemek için
    }
    let tools = Tools::vendor();
    // İsteğe bağlı: tohum ve arama boşluğunun değişimi (mm).
    let seed = args.get(2).map_or(Ok(1), |v| v.parse())?;
    job.clearance += args.get(3).map_or(Ok(0.0), |v| v.parse::<f64>())?;
    let mut race =
        Race::start(&std::env::current_exe()?, tools, job.clone(), terms.clone(), SolveOptions { seconds: args[1].parse()?, seed, repeatable: false })?;
    let mut last = f64::NAN;
    while race.step(Duration::from_millis(50)) {
        let Some(b) = race.best.clone().filter(|b| b.seconds != last) else { continue };
        last = b.seconds;
        let t = Instant::now();
        check(&job, &terms, &b.layout)?;
        let coarse = t.elapsed();
        let t = Instant::now();
        check(&fine, &terms, &b.layout)?;
        println!(
            "{:6.2} sn {:?} {}/{} parça, {:.4} m², plaka {}, denetim {coarse:?} + ince {:?}",
            b.seconds,
            b.engine,
            b.metrics.placed_parts,
            b.metrics.requested_parts,
            b.metrics.material_area / 1e6,
            b.metrics.sheets_used,
            t.elapsed()
        );
    }
    println!("hatalar {:?}", race.errors);
    Ok(())
}
