//! Sektör kuralları: giyotin, çubuk, kumaş, deri ve tekrar eden plaka.
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use snp_engine::{
    Job, Layout, Margins, Mode, Part, Placement, Polygon, Repeat, RigidTransform, Rotations, Saw, Sheet, SolveOptions, Stock, Terms, Units, Weave, Zone,
    bar::{self, Bar, Bars},
    check, programs,
    race::{Best, Race, Tools},
    saw::{First, plans},
    worker::EngineKind,
};

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("coz{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("coz örneği derlenmemiş")
}

fn tools() -> Tools {
    Tools { dunnock: None, ..Tools::vendor() }
}

fn ring(p: &[[f64; 2]]) -> Polygon {
    Polygon { outer: p.to_vec(), holes: vec![] }
}

fn rect(w: f64, h: f64) -> Polygon {
    ring(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])
}

fn part(id: &str, g: Polygon, quantity: u32, rotations: Rotations) -> Part {
    Part { id: id.into(), quantity, geometry: vec![g], rotations, allow_mirror: false, priority: 1.0 }
}

fn turns(d: &[f64]) -> Rotations {
    Rotations::List { degrees: d.to_vec() }
}

fn stock(id: &str, width: f64, height: f64, count: Option<u32>) -> Stock {
    Stock { id: id.into(), width, height, count, margins: Margins::default(), outline: vec![], defects: vec![] }
}

fn job(parts: Vec<Part>, stocks: Vec<Stock>, clearance: f64, edge: f64) -> Job {
    Job { version: 1, name: "t".into(), units: Units::Mm, mode: Mode::All, clearance, edge_clearance: edge, parts, stocks }
}

fn run(job: &Job, terms: &Terms, seconds: f64, tools: Tools) -> (Best, Option<snp_engine::Proof>) {
    let mut race = Race::start(&worker(), tools, job.clone(), terms.clone(), SolveOptions { seconds, seed: 1, repeatable: false }).unwrap();
    while race.step(Duration::from_millis(200)) {}
    for e in &race.errors {
        eprintln!("{:?}: {}", e.0, e.1);
    }
    let bad: Vec<_> = race.errors.iter().filter(|e| e.1.contains("denetim")).collect();
    assert!(bad.is_empty(), "{bad:?}");
    let best = race.best.take().expect("sonuç yok");
    check(job, terms, &best.layout).unwrap();
    (best, race.proof)
}

/// Dolap parçaları: gövde, raf, kapak, arkalık.
fn cabinet() -> Job {
    let grain = || turns(&[0.0, 180.0]);
    let free = || turns(&[0.0, 90.0, 180.0, 270.0]);
    let parts = vec![
        part("yan", rect(720.0, 560.0), 12, grain()),
        part("alt", rect(564.0, 560.0), 6, grain()),
        part("raf", rect(562.0, 520.0), 12, free()),
        part("kapak", rect(716.0, 296.0), 12, grain()),
        part("kusak", rect(564.0, 100.0), 12, free()),
        part("cekmece", rect(500.0, 140.0), 24, free()),
    ];
    job(parts, vec![stock("sunta", 2800.0, 2070.0, None)], 4.0, 10.0)
}

fn saw(stages: u8, first: First) -> Terms {
    Terms { saw: Some(Saw { stages, first, ..Default::default() }), ..Default::default() }
}

#[test]
fn testere_kesimleri_plakayi_uctan_uca_boler() {
    let j = cabinet();
    for (stages, first) in [(2, First::Length), (3, First::Any), (0, First::Width)] {
        let terms = saw(stages, first);
        let (best, _) = run(&j, &terms, 2.0, tools());
        assert_eq!(best.metrics.placed_parts, best.metrics.requested_parts);
        let rule = terms.saw.unwrap();
        for (plan, sheet) in plans(&j, &terms, &rule, &best.layout).unwrap().iter().zip(&best.layout.sheets) {
            // Her kesimi kendi uçlarından geçen doğru olarak uygula: hiçbir parçanın içinden geçmemeli
            // ve uçları plaka kenarına ya da daha önce yapılmış bir kesime dayanmalı.
            let mut done: Vec<(u8, f64, f64, f64)> = vec![(0, 0.0, 0.0, 2070.0), (0, 2800.0, 0.0, 2070.0), (1, 0.0, 0.0, 2800.0), (1, 2070.0, 0.0, 2800.0)];
            for c in &plan.cuts {
                for end in [c.from, c.to] {
                    let on =
                        done.iter().any(|d| d.0 != c.axis && [0.0, 4.0].iter().any(|k| (d.1 + k - end).abs() < 1e-6) && d.2 <= c.at + 4.1 && d.3 >= c.at - 0.1);
                    assert!(on, "kesim havada kalıyor: {c:?}");
                }
                done.push((c.axis, c.at, c.from, c.to));
                for p in best.layout.placements.iter().filter(|p| p.sheet_id == sheet.id) {
                    let g = &j.parts.iter().find(|x| x.id == p.part_id).unwrap().geometry[0].outer;
                    let (s, k) = p.transform.rotation_radians.sin_cos();
                    let q: Vec<[f64; 2]> =
                        g.iter().map(|q| [q[0] * k - q[1] * s + p.transform.translation[0], q[0] * s + q[1] * k + p.transform.translation[1]]).collect();
                    let span = |a: usize| (q.iter().map(|q| q[a]).fold(f64::MAX, f64::min), q.iter().map(|q| q[a]).fold(f64::MIN, f64::max));
                    let (a, o) = (span(c.axis as usize), span(1 - c.axis as usize));
                    let through = a.0 < c.at + 4.0 - 1e-6 && a.1 > c.at + 1e-6 && o.0 < c.to - 1e-6 && o.1 > c.from + 1e-6;
                    assert!(!through, "kesim parçadan geçiyor: {c:?} {}", p.part_id);
                }
            }
            assert!(stages == 0 || plan.stages <= stages + 1);
        }
    }
}

#[test]
fn kendi_testere_aramamiz_tek_basina_yeter() {
    let j = cabinet();
    let terms = saw(3, First::Any);
    let (own, _) = run(&j, &terms, 2.0, Tools::default());
    assert_eq!(own.engine, EngineKind::Guillotine);
    assert_eq!(own.metrics.placed_parts, own.metrics.requested_parts);
    let area: f64 = 12.0 * 720.0 * 560.0 + 6.0 * 564.0 * 560.0 + 12.0 * 562.0 * 520.0 + 12.0 * 716.0 * 296.0 + 12.0 * 564.0 * 100.0 + 24.0 * 500.0 * 140.0;
    let least = (area / (2780.0 * 2050.0)).ceil() as usize;
    assert!(own.metrics.sheets_used <= least + 1, "{} plaka, alt sınır {least}", own.metrics.sheets_used);
}

#[test]
fn ucdan_uca_kesilemeyen_yerlesim_reddedilir() {
    // Fırıldak: dört dikdörtgen ortadaki boşluğun çevresinde döner, hiçbir kesim plakayı boydan boya geçemez.
    let j = job(vec![part("a", rect(60.0, 38.0), 4, turns(&[0.0, 90.0]))], vec![stock("p", 100.0, 100.0, None)], 1.0, 0.0);
    let put = |x: f64, y: f64, r: f64, i: u32| Placement {
        part_id: "a".into(),
        copy_index: i,
        sheet_id: "s1".into(),
        transform: RigidTransform { translation: [x, y], rotation_radians: f64::to_radians(r), mirrored: false },
    };
    let placements = vec![put(0.0, 0.0, 0.0, 0), put(100.0, 0.0, 90.0, 1), put(38.0, 40.0, 90.0, 2), put(40.0, 62.0, 0.0, 3)];
    let l = Layout { version: 1, units: Units::Mm, sheets: vec![Sheet { id: "s1".into(), stock_id: "p".into() }], placements };
    check(&j, &Terms::default(), &l).unwrap();
    let e = format!("{:#}", check(&j, &saw(0, First::Any), &l).unwrap_err());
    assert!(e.contains("uçtan uca"), "{e}");
}

#[test]
fn testerede_istif_sirasi_ve_en_kucuk_serit_tutulur() {
    let mut terms = saw(3, First::Length);
    terms.saw = Some(Saw { strip: 250.0, ..terms.saw.unwrap() });
    let j = cabinet();
    terms.stacks = j.parts.iter().enumerate().map(|(i, p)| (p.id.clone(), (0, i as u32))).collect();
    let (best, _) = run(&j, &terms, 2.0, tools());
    assert_eq!(best.metrics.placed_parts, best.metrics.requested_parts);
    let mut last = 0;
    for plan in plans(&j, &terms, &terms.saw.unwrap(), &best.layout).unwrap() {
        for i in plan.parts {
            let rank = terms.stacks[&best.layout.placements[i].part_id].1;
            assert!(rank >= last);
            last = rank;
        }
    }
}

#[test]
fn cubukta_bilinen_en_iyi_sonuc_bulunur_ve_kanitlanir() {
    // Ders kitabı örneği (Winston): 17 inçlik ekmekten 25×3, 20×5, 15×9 → en az 46 ekmek... iki kez: sayılar birimsizdir.
    let bars = |items: &[(i64, u32)], room: i64| Bars { items: items.to_vec(), stocks: vec![Bar { room, cost: 1.0, count: u32::MAX }], unit: 1.0 };
    // Gilmore-Gomory klasik örneği (Chvátal): 100 inçlik toptan 97×45, 610×36, 395×31, 211×14 → 453 top.
    let a = bar::cut(&bars(&[(45, 97), (36, 610), (31, 395), (14, 211)], 100), 1, &|| false, &mut |_| {});
    assert_eq!((a.cost as i64, a.proven()), (453, true));
    // Küçük işlerde bütün seçenekler elle taranarak bulunan sonuçla aynı olmalı.
    let mut seed = 7u64;
    let mut roll = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for _ in 0..60 {
        let mut items: Vec<(i64, u32)> = (0..3 + roll(2)).map(|_| (15 + roll(50) as i64, 1 + roll(3) as u32)).collect();
        items.sort_by(|a, b| b.cmp(a));
        items.dedup_by_key(|i| i.0);
        let flat: Vec<i64> = items.iter().flat_map(|i| std::iter::repeat_n(i.0, i.1 as usize)).collect();
        fn least(flat: &[i64], open: &mut Vec<i64>, best: &mut usize) {
            if open.len() >= *best {
                return;
            }
            let Some((first, rest)) = flat.split_first() else {
                *best = open.len();
                return;
            };
            for i in 0..open.len() {
                if open[i] >= *first {
                    open[i] -= first;
                    least(rest, open, best);
                    open[i] += first;
                }
            }
            open.push(100 - first);
            least(rest, open, best);
            open.pop();
        }
        let mut best = flat.len() + 1;
        least(&flat, &mut vec![], &mut best);
        let a = bar::cut(&bars(&items, 100), 1, &|| false, &mut |_| {});
        assert_eq!((a.cost as usize, a.proven(), a.missing), (best, true, 0), "{items:?}");
    }
}

/// Sınırlı sayıda ikinci boyla da kanıt yanlış olmamalı: bütün seçenekler taranarak karşılaştırılır.
#[test]
fn sinirli_artikla_kanit_dogrudur() {
    let mut seed = 11u64;
    let mut roll = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    // Açık çubuklar: kalan boy. `spare`: kalan artık sayısı.
    fn least(flat: &[i64], open: &mut Vec<i64>, spare: u32, short: (i64, f64), cost: f64, best: &mut f64) {
        if cost >= *best - 1e-9 {
            return;
        }
        let Some((first, rest)) = flat.split_first() else {
            *best = cost;
            return;
        };
        for i in 0..open.len() {
            if open[i] >= *first {
                open[i] -= first;
                least(rest, open, spare, short, cost, best);
                open[i] += first;
            }
        }
        for (room, price, left) in [(100, 100.0, spare), (short.0, short.1, spare.wrapping_sub(1))] {
            if room >= *first && (room == 100 || spare > 0) {
                open.push(room - first);
                least(rest, open, left, short, cost + price, best);
                open.pop();
            }
        }
    }
    let mut proven = 0;
    for _ in 0..80 {
        let mut items: Vec<(i64, u32)> = (0..3 + roll(2)).map(|_| (12 + roll(45) as i64, 1 + roll(3) as u32)).collect();
        items.sort_by(|a, b| b.cmp(a));
        items.dedup_by_key(|i| i.0);
        let flat: Vec<i64> = items.iter().flat_map(|i| std::iter::repeat_n(i.0, i.1 as usize)).collect();
        let short = (40 + roll(40) as i64, [3.0, 45.0, 90.0, 130.0][roll(4) as usize]);
        let count = 1 + roll(2) as u32;
        let mut best = 1e9;
        least(&flat, &mut vec![], count, short, 0.0, &mut best);
        let stocks = vec![Bar { room: 100, cost: 100.0, count: u32::MAX }, Bar { room: short.0, cost: short.1, count }];
        let a = bar::cut(&Bars { items: items.clone(), stocks, unit: 1.0 }, 1, &|| false, &mut |_| {});
        assert!(a.bound <= best + 1e-6, "yanlış sınır {} > {best}: {items:?} {short:?} {count}", a.bound);
        assert!(a.missing == 0 && (a.cost - best).abs() < 1e-6, "{} ≠ {best}: {items:?} {short:?} {count}", a.cost);
        proven += u32::from(a.proven());
    }
    assert_eq!(proven, 80);
}

#[test]
fn cubuk_isi_plaka_gibi_cozulur() {
    // 6 m profil, 3 mm testere, iki uçta 10 mm. Artık boylar önce kullanılır.
    let free = || turns(&[0.0]);
    let parts = vec![part("dikme", rect(2400.0, 40.0), 6, free()), part("kayit", rect(1150.0, 40.0), 9, free()), part("takoz", rect(300.0, 40.0), 14, free())];
    let mut j = job(parts, vec![stock("boy", 6000.0, 40.0, None), stock("artik", 1500.0, 40.0, Some(2))], 3.0, 0.0);
    for s in &mut j.stocks {
        s.margins = Margins { left: 10.0, right: 10.0, ..Default::default() };
    }
    let mut terms = Terms { bar: true, ..Default::default() };
    let (best, proof) = run(&j, &terms, 3.0, Tools::default());
    assert_eq!(best.metrics.placed_parts, 29);
    assert!(proof.unwrap().proven);
    // Kalan ucun başlangıcı elle: uç payı 10 + her parçanın boyu ve arkasındaki 3 mm testere payı.
    let rest = best.metrics.rest.unwrap();
    let last = &best.layout.sheets[best.metrics.last_sheet];
    let room = j.stocks.iter().find(|s| s.id == last.stock_id).unwrap().width;
    let long = |p: &&Placement| [2400.0, 1150.0, 300.0][["dikme", "kayit", "takoz"].iter().position(|n| *n == p.part_id).unwrap()];
    let used: f64 = best.layout.placements.iter().filter(|p| p.sheet_id == last.id).map(|p| long(&p) + 3.0).sum();
    assert!((rest[0] - used - 10.0).abs() < 0.01 && (rest[0] + rest[2] - room).abs() < 1e-6, "{rest:?} {used}");
    // Toplam boy 6·2400 + 9·1150 + 14·300 = 28 950 mm; beş boydan azına sığmaz.
    assert!(best.metrics.full_stock_area >= 28_950.0 * 40.0);
    terms.first = ["artik".to_string()].into();
    let (best, proof) = run(&j, &terms, 3.0, Tools::default());
    assert_eq!((best.metrics.placed_parts, proof.unwrap().proven), (29, true));
    assert_eq!(best.layout.sheets.iter().filter(|s| s.stock_id == "artik").count(), 2);
}

/// Gömlek benzeri kalıplar: ön, arka, kol, yaka.
fn shirt(rotations: &Rotations) -> Vec<Part> {
    let front = ring(&[[0.0, 0.0], [700.0, 0.0], [700.0, 200.0], [560.0, 260.0], [460.0, 240.0], [0.0, 280.0]]);
    let back = ring(&[[0.0, 0.0], [720.0, 0.0], [720.0, 480.0], [580.0, 520.0], [0.0, 520.0]]);
    let sleeve = ring(&[[0.0, 60.0], [420.0, 0.0], [560.0, 210.0], [420.0, 420.0], [0.0, 360.0]]);
    vec![
        part("on", front, 6, rotations.clone()),
        part("arka", back, 3, rotations.clone()),
        part("kol", sleeve, 6, rotations.clone()),
        part("yaka", rect(420.0, 80.0), 6, rotations.clone()),
    ]
}

#[test]
fn tek_yonlu_kumasta_ters_donus_cikmaz_ve_top_boyu_kisalir() {
    let j = job(shirt(&turns(&[0.0])), vec![stock("top", 20_000.0, 1500.0, Some(1))], 2.5, 5.0);
    let terms = Terms { long: true, ..Default::default() };
    let (best, _) = run(&j, &terms, 3.0, Tools::default());
    assert_eq!(best.metrics.placed_parts, 21);
    assert!(
        best.layout.placements.iter().all(|p| p
            .transform
            .rotation_radians
            .to_degrees()
            .rem_euclid(360.0)
            .min(360.0 - p.transform.rotation_radians.to_degrees().rem_euclid(360.0))
            < 1e-6
            && !p.transform.mirrored)
    );
    let used = best.metrics.rest.unwrap()[0];
    let area = best.metrics.placed_area;
    assert!(area / (used * 1500.0) > 0.72, "kullanılan boy {used:.0} mm, doluluk {:.3}", area / (used * 1500.0));
}

#[test]
fn ekose_kumasta_esleme_noktalari_ayni_yere_gelir() {
    let j = job(shirt(&turns(&[0.0, 180.0])), vec![stock("top", 20_000.0, 1500.0, Some(1))], 2.5, 5.0);
    let weave = Weave { step: [80.0, 60.0], offset: [12.0, 7.0] };
    let points: BTreeMap<_, _> = [("on", [0.0, 0.0]), ("arka", [0.0, 0.0]), ("kol", [210.0, 210.0])].map(|(k, p)| (k.to_string(), p)).into();
    let terms = Terms { long: true, weaves: [("top".to_string(), weave)].into(), points, ..Default::default() };
    let (best, _) = run(&j, &terms, 3.0, Tools::default());
    assert_eq!(best.metrics.placed_parts, 21);
    for p in best.layout.placements.iter().filter(|p| terms.points.contains_key(&p.part_id)) {
        let q = terms.points[&p.part_id];
        let (s, c) = p.transform.rotation_radians.sin_cos();
        let at = [q[0] * c - q[1] * s + p.transform.translation[0], q[0] * s + q[1] * c + p.transform.translation[1]];
        assert!(weave.off(at) < 0.25, "{} {at:?}", p.part_id);
    }
    assert!(best.metrics.placed_area / (best.metrics.rest.unwrap()[0] * 1500.0) > 0.6);
    // Yarım adım kaymış aynı yerleşim reddedilir.
    let mut bad = best.layout.clone();
    bad.placements.iter_mut().for_each(|p| p.transform.translation[0] += 40.0);
    assert!(check(&j, &terms, &bad).is_err());
}

#[test]
fn deride_secici_parca_dusuk_bolgeye_girmez() {
    let hide = ring(&[[0.0, 300.0], [400.0, 0.0], [1700.0, 50.0], [2200.0, 400.0], [2100.0, 1100.0], [1500.0, 1400.0], [500.0, 1350.0], [50.0, 1000.0]]);
    let mut s = stock("deri", 2200.0, 1400.0, Some(2));
    s.outline = vec![hide];
    let zone = |grade, x0: f64, y0: f64, x1: f64, y1: f64| Zone { grade, shape: ring(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]]) };
    let zones = vec![zone(2, 0.0, 0.0, 2200.0, 420.0), zone(3, 1500.0, 900.0, 2200.0, 1400.0)];
    let any = || Rotations::Step { degrees: 90.0 };
    let sole = ring(&[[0.0, 40.0], [120.0, 0.0], [280.0, 30.0], [300.0, 90.0], [120.0, 110.0], [0.0, 90.0]]);
    let j = job(vec![part("vamp", rect(320.0, 240.0), 8, any()), part("dil", rect(180.0, 90.0), 12, any()), part("astar", sole, 30, any())], vec![s], 3.0, 5.0);
    let terms = Terms { zones: [("deri".to_string(), zones)].into(), grades: [("vamp".to_string(), 1), ("dil".to_string(), 2)].into(), ..Default::default() };
    let (best, _) = run(&j, &terms, 4.0, Tools::default());
    assert_eq!(best.metrics.placed_parts, 50);
    // Kuralsız yerleşimde seçici parça bölgeye taşınınca denetim yakalar.
    let mut bad = best.layout.clone();
    let i = bad.placements.iter().position(|p| p.part_id == "vamp").unwrap();
    bad.placements = vec![Placement {
        transform: RigidTransform { translation: [900.0, 100.0], rotation_radians: 0.0, mirrored: false },
        copy_index: 0,
        ..bad.placements[i].clone()
    }];
    bad.sheets.truncate(1);
    bad.placements[0].sheet_id = bad.sheets[0].id.clone();
    assert!(format!("{:#}", check(&j, &terms, &bad).unwrap_err()).contains("kaliteli bölgede"));
}

#[test]
fn katli_kesimde_plakalar_ayni_kalan_adet_ayri_cikar() {
    let l = ring(&[[0.0, 0.0], [300.0, 0.0], [300.0, 100.0], [100.0, 100.0], [100.0, 300.0], [0.0, 300.0]]);
    let j = job(
        vec![part("L", l, 50, Rotations::Step { degrees: 90.0 }), part("k", rect(150.0, 90.0), 33, Rotations::Step { degrees: 90.0 })],
        vec![stock("p", 1500.0, 1000.0, None)],
        3.0,
        5.0,
    );
    let (best, _) = run(&j, &Terms { repeat: Repeat::Times(4), ..Default::default() }, 3.0, Tools::default());
    assert_eq!(best.metrics.placed_parts, 83);
    let groups = programs(&best.layout);
    let four: usize = groups.iter().filter(|g| g.len() % 4 == 0).map(|g| g.len()).sum();
    assert!(four >= 4, "{groups:?}");
    let (plain, _) = run(&j, &Terms::default(), 3.0, Tools::default());
    let (auto, _) = run(&j, &Terms { repeat: Repeat::Auto, ..Default::default() }, 4.0, Tools::default());
    assert_eq!(auto.metrics.placed_parts, 83);
    assert!(auto.metrics.sheets_used <= plain.metrics.sheets_used + 1);
    assert!(programs(&auto.layout).len() <= programs(&plain.layout).len());
}
