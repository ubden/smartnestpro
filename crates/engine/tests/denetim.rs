//! Hızlı denetim ile `nestbolt-validator` aynı kararı veriyor mu?
use std::path::Path;

use snp_engine::{
    Dunnock, Job, Layout, NestEngine, Nestbolt, SolveOptions,
    check::{checked, reference},
    race::Tools,
};

/// Tekrarlanabilir küçük rastgele sayı üreteci (xorshift).
struct Random(u64);
impl Random {
    fn next(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn same(job: &Job, layout: &Layout, what: &str) -> bool {
    match (checked(job, layout), reference(job, layout)) {
        (Ok(a), Ok(b)) => {
            let near = |x: f64, y: f64| (x - y).abs() <= 1e-3 + 1e-7 * y.abs();
            assert!(
                (a.sheets_used, a.placed_parts, a.requested_parts) == (b.sheets_used, b.placed_parts, b.requested_parts)
                    && near(a.placed_area, b.placed_area)
                    && near(a.full_stock_area, b.full_stock_area)
                    && near(a.material_area, b.material_area)
                    && near(a.utilization, b.utilization)
                    && near(a.last_sheet_used_height, b.last_sheet_used_height),
                "{what}: {a:?} {b:?}"
            );
            true
        }
        (Err(_), Err(_)) => false,
        (a, b) => panic!("{what}: hızlı {a:?}, başvuru {b:?}"),
    }
}

/// Halka, L, üçgen, delikli levha: iç içe girebilen, delik içine düşebilen küçük parçalar.
#[test]
fn rastgele_yerlesimlerde_ayni_karar() {
    let circle = |r: f64| (0..36).map(|i| (f64::from(i) * 10.0).to_radians()).map(|a| [r * a.cos(), r * a.sin()]).collect::<Vec<_>>();
    let shapes = serde_json::json!([
        { "outer": circle(60.0), "holes": [circle(48.0)] },
        { "outer": circle(14.0), "holes": [] },
        { "outer": [[0, 0], [90, 0], [90, 25], [25, 25], [25, 70], [0, 70]], "holes": [] },
        { "outer": [[0, 0], [40, 0], [0, 55]], "holes": [] },
        { "outer": [[0, 0], [120, 0], [120, 80], [0, 80]], "holes": [[[10, 10], [110, 10], [110, 70], [10, 70]]] },
    ]);
    let mut job: Job =
        serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/jobs/m05-tekrar-L.json")).unwrap()).unwrap();
    let part = job.parts[0].clone();
    job.parts = shapes
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, g)| snp_engine::Part {
            id: format!("p{i}"),
            quantity: 9,
            geometry: vec![serde_json::from_value(g.clone()).unwrap()],
            rotations: snp_engine::Rotations::Free,
            ..part.clone()
        })
        .collect();
    (job.clearance, job.edge_clearance, job.stocks[0].width, job.stocks[0].height) = (2.0, 5.0, 420.0, 300.0);
    let mut r = Random(20261226);
    let (mut good, mut bad) = (0, 0);
    for n in 0..1500 {
        let count = r.next(2.0, 5.0) as u32;
        let placements: Vec<_> = (0..count)
            .map(|c| {
                serde_json::json!({
                    "part_id": format!("p{}", r.next(0.0, 5.0) as usize), "copy_index": c, "sheet_id": "a",
                    "transform": { "translation": [r.next(20.0, 400.0), r.next(20.0, 280.0)], "rotation_radians": r.next(0.0, std::f64::consts::TAU), "mirrored": false }
                })
            })
            .collect();
        let layout: Layout = serde_json::from_value(
            serde_json::json!({ "version": 1, "units": "mm", "sheets": [{ "id": "a", "stock_id": job.stocks[0].id }], "placements": placements }),
        )
        .unwrap();
        if same(&job, &layout, &format!("{n}")) { good += 1 } else { bad += 1 }
    }
    assert!(good > 100 && bad > 100, "geçerli {good}, geçersiz {bad}");
}

/// Motorların tam boşlukta bıraktığı gerçek sonuçlar ve bunların çok az bozulmuş hâlleri.
#[test]
fn motor_sonuclarinda_ayni_karar() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dll = Tools::vendor().dunnock;
    let options = SolveOptions { seconds: 1.0, seed: 1, repeatable: false };
    let one = |name: &str, seed: u64| {
        let mut r = Random(seed);
        let mut broken = 0;
        let job: Job = serde_json::from_str(&std::fs::read_to_string(root.join(format!("bench/jobs/{name}.json"))).unwrap()).unwrap();
        let mut layouts = vec![];
        Nestbolt.solve(&job, options, &mut |l| layouts.push(l)).ok();
        if let Some(d) = &dll {
            Dunnock::load(d).unwrap().solve(&job, options, &mut |l| layouts.push(l)).ok();
        }
        let l = layouts.pop().expect("motor sonuç vermedi");
        assert!(same(&job, &l, name));
        for k in 0..6 {
            let mut m = l.clone();
            let i = r.next(0.0, m.placements.len() as f64) as usize;
            let step = [0.001, 0.05, 2.0][k % 3];
            m.placements[i].transform.translation[k / 3] += r.next(-step, step);
            broken += u32::from(!same(&job, &m, &format!("{name} {k}")));
        }
        broken
    };
    let names = ["m03-flans-pul", "m05-tekrar-L", "m08-cok-cesit-serbest", "w03-kasa-parca"];
    let broken: u32 = std::thread::scope(|s| {
        let one = &one;
        let all: Vec<_> = names.iter().zip(7..).map(|(n, seed)| s.spawn(move || one(n, seed))).collect();
        all.into_iter().map(|t| t.join().unwrap()).sum()
    });
    assert!(broken > 5, "{broken}");
}
