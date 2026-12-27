//! Giyotin aramalarını yan yana dener: `testere <saniye> [tohum…]`.
use std::path::PathBuf;

use snp_engine::{
    Job, Margins, Mode, Part, Polygon, Rotations, Saw, SolveOptions, Stock, Terms, Units,
    race::{Race, Tools},
    worker,
};

fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--worker") {
        worker::solve();
        return Ok(());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seconds = args.first().map_or(Ok(5.0), |s| s.parse())?;
    let saw = Tools::vendor().saw.expect("PackingSolver yok");
    let mut wins = [0; 3];
    for seed in args.iter().skip(1).map(|s| s.parse::<u64>()).collect::<Result<Vec<_>, _>>()? {
        let mut r = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut roll = |a: u64, b: u64| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            a + r % (b - a + 1)
        };
        let parts = (0..roll(8, 25))
            .map(|i| {
                let (w, h) = (roll(15, 110) as f64 * 10.0, roll(8, 60) as f64 * 10.0);
                let turn = if roll(0, 1) == 0 { vec![0.0, 180.0] } else { vec![0.0, 90.0, 180.0, 270.0] };
                Part {
                    id: format!("p{i}"),
                    quantity: roll(2, 14) as u32,
                    geometry: vec![Polygon { outer: vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], holes: vec![] }],
                    rotations: Rotations::List { degrees: turn },
                    allow_mirror: false,
                    priority: 1.0,
                }
            })
            .collect();
        let stock = Stock { id: "s".into(), width: 2800.0, height: 2070.0, count: None, margins: Margins::default(), outline: vec![], defects: vec![] };
        let job = Job { version: 1, name: "t".into(), units: Units::Mm, mode: Mode::All, clearance: 4.0, edge_clearance: 10.0, parts, stocks: vec![stock] };
        let terms = Terms { saw: Some(Saw::default()), ..Default::default() };
        let options = SolveOptions { seconds, seed: 1, repeatable: false };
        let own = Race::start(&std::env::current_exe()?, Tools::default(), job.clone(), terms.clone(), options)?.finish()?;
        let both = Race::start(&std::env::current_exe()?, Tools { dunnock: None, saw: Some(saw.clone()) }, job, terms, options)?.finish()?;
        let show = |b: &snp_engine::race::Best| {
            format!(
                "{} plaka, doluluk %{:.2}, {} kesim ({:?}, {:.1} sn)",
                b.metrics.sheets_used,
                b.metrics.utilization * 100.0,
                b.metrics.cuts,
                b.engine,
                b.seconds
            )
        };
        println!("{seed}: {} parça | kendi: {} | ikisi: {}", own.metrics.requested_parts, show(&own), show(&both));
        wins[usize::from(both.metrics.cost < own.metrics.cost * 0.9999) + usize::from(own.metrics.cost < both.metrics.cost * 0.9999) * 2] += 1;
    }
    println!("eşit {}, iki motor daha iyi {}, yalnız kendi daha iyi {}", wins[0], wins[1], wins[2]);
    Ok(())
}
