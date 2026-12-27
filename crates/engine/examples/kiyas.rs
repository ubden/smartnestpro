//! Kıyas aracı: bizim aramamızı kaydeder ve başka motorun yerleşimlerini aynı ölçüyle ölçer.
//!
//! - `kiyas coz <is.json> <saniye> <tohum>`: bulunan her iyileşme için bir satır `{t, layout}`
//! - `kiyas olc <is.json> <yerlesimler.jsonl> [pay]`: her satırı denetler, `{t, malzeme, plaka, tam}` yazar;
//!   denetimden geçmeyen satırda `hata` olur. `pay` (mm) istenen boşluktan düşülür.
use std::{io::BufRead, path::Path, time::Duration};

use serde_json::{Value, json};
use snp_engine::{
    Job, Layout, SolveOptions, checked,
    race::{Race, Tools},
    worker,
};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--worker") {
        worker::solve();
        return Ok(());
    }
    let mut job: Job = serde_json::from_str(&std::fs::read_to_string(&args[1])?)?;
    if args[0] == "coz" {
        let options = SolveOptions { seconds: args[2].parse()?, seed: args[3].parse()?, repeatable: false };
        let mut race = Race::start(&std::env::current_exe()?, Tools { saw: None, ..Tools::vendor() }, job, Default::default(), options)?;
        let mut last = -1.0;
        while race.step(Duration::from_millis(20)) {
            if let Some(b) = race.best.as_ref().filter(|b| b.seconds != last) {
                last = b.seconds;
                println!("{}", json!({ "t": b.seconds, "motor": b.engine, "layout": b.layout }));
            }
        }
        return Ok(());
    }
    let slack = args.get(3).map_or(Ok(0.0), |v| v.parse::<f64>())?;
    job.clearance = (job.clearance - slack).max(0.0);
    job.edge_clearance = (job.edge_clearance - slack).max(0.0);
    for line in std::io::BufReader::new(std::fs::File::open(Path::new(&args[2]))?).lines() {
        let v: Value = serde_json::from_str(&line?)?;
        let layout: Layout = serde_json::from_value(v["layout"].clone())?;
        println!(
            "{}",
            match checked(&job, &layout) {
                Ok(m) =>
                    json!({ "t": v["t"], "motor": v["motor"], "malzeme": m.normalized_material, "plaka": m.sheets_used, "tam": m.placed_parts == m.requested_parts }),
                Err(e) => json!({ "t": v["t"], "hata": format!("{e:#}") }),
            }
        );
    }
    Ok(())
}
