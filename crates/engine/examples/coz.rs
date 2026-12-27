//! Bir işi iki motorla çözer: `cargo run --release -p snp-engine --example coz -- <is.json> <saniye> [tohum]`
use std::{path::Path, time::Duration};

use snp_engine::{
    Job, SolveOptions,
    race::{Race, Tools},
    worker,
};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--worker") {
        worker::solve();
        return Ok(());
    }
    let job: Job = serde_json::from_str(&std::fs::read_to_string(&args[0])?)?;
    let options = SolveOptions { seconds: args[1].parse()?, seed: args.get(2).map_or(Ok(0), |s| s.parse())?, repeatable: args.get(3).is_some() };
    let mut race = Race::start(&std::env::current_exe()?, Tools { saw: None, ..Tools::vendor() }, job, Default::default(), options)?;
    let mut last = -1.0;
    while race.step(Duration::from_millis(100)) {
        if let Some(b) = race.best.as_ref().filter(|b| b.seconds != last) {
            last = b.seconds;
            println!(
                "{:6.2} sn  {:?}  plaka {}  parça {}/{}  malzeme {:.4}  verim %{:.1}",
                b.seconds,
                b.engine,
                b.metrics.sheets_used,
                b.metrics.placed_parts,
                b.metrics.requested_parts,
                b.metrics.normalized_material,
                b.metrics.utilization * 100.0
            );
        }
    }
    println!("bitti {:.2} sn, hatalar {:?}", race.elapsed(), race.errors);
    Ok(())
}
