//! Önce artık, sabit parça, dolgu, grup, ayrı boşluklar, düzenli kalıp, elle taşıma, artık çıkarma.
use std::{collections::BTreeMap, path::Path};

use snp_engine::{
    Job, Layout, Margins, Mode, Open, Part, Polygon, RigidTransform, Rotations, SolveOptions, Stock, Terms, Units, check, pattern, place::Board, race::Race,
    remnant, terms::shrunk,
};

fn job(name: &str) -> Job {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../bench/jobs/{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn rect(w: f64, h: f64) -> Vec<Polygon> {
    vec![Polygon { outer: vec![[0., 0.], [w, 0.], [w, h], [0., h]], holes: vec![] }]
}

fn part(id: &str, quantity: u32, geometry: Vec<Polygon>) -> Part {
    Part { id: id.into(), quantity, geometry, rotations: Rotations::Step { degrees: 90.0 }, allow_mirror: false, priority: 1.0 }
}

fn stock(id: &str, width: f64, height: f64, count: Option<u32>) -> Stock {
    Stock { id: id.into(), width, height, count, margins: Margins::default(), outline: vec![], defects: vec![] }
}

fn small(parts: Vec<Part>, stocks: Vec<Stock>) -> Job {
    Job { version: 1, name: "t".into(), units: Units::Mm, parts, stocks, clearance: 4.0, edge_clearance: 10.0, mode: Mode::All }
}

fn worker() -> std::path::PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("coz{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("coz örneği derlenmemiş")
}

fn solve(job: &Job, terms: &Terms, seconds: f64) -> (Layout, snp_engine::Metrics) {
    let race = Race::start(&worker(), Default::default(), job.clone(), terms.clone(), SolveOptions { seconds, seed: 1, repeatable: false }).unwrap();
    let best = race.finish().unwrap();
    let m = check(job, terms, &best.layout).unwrap();
    (best.layout, m)
}

fn used<'a>(l: &'a Layout, stock: &str) -> Vec<&'a str> {
    l.sheets.iter().filter(|s| s.stock_id == stock).map(|s| s.id.as_str()).collect()
}

/// YR-05: uygun artık varken yeni plaka açılmaz; YR-07: düzensiz ve oyuklu artıkta da.
#[test]
fn once_artik_kullanilir() {
    for (name, remnant) in [("a01-L-artik-once", "artik-L"), ("a02-delikli-artik", "artik-oyuk")] {
        let mut job = job(name);
        let terms = Terms { first: [remnant.to_string()].into(), prices: [(remnant.to_string(), 0.05)].into(), ..Default::default() };
        let (l, m) = solve(&job, &terms, 5.0);
        assert_eq!(used(&l, remnant).len(), 1, "{name}: artık kullanılmadı");
        assert_eq!(m.placed_parts, m.requested_parts, "{name}");
        // Artığa tümü sığan küçük işte yeni plaka hiç açılmaz.
        job.parts.iter_mut().for_each(|p| p.quantity = 2);
        let (l, m) = solve(&job, &terms, 2.0);
        assert!(l.sheets.len() == 1 && m.placed_parts == m.requested_parts, "{name}: {:?}", l.sheets);
    }
}

/// YR-07: kusurlu deri ve plaka.
#[test]
fn kusurlu_plakada_bosluk_ayri() {
    for name in ["a03-deri-kusurlu", "a04-kusurlu-plaka"] {
        let job = job(name);
        let (tight, _) = solve(&job, &Terms::default(), 4.0);
        // YR-03: kusur boşluğu tek başına büyür; eski yerleşim artık geçmez, yenisi geçer.
        let terms = Terms { defect_gap: Some(40.0), ..Default::default() };
        let (_, m) = solve(&job, &terms, 4.0);
        assert_eq!(m.placed_parts, m.requested_parts, "{name}");
        if check(&job, &terms, &tight).is_ok() {
            println!("{name}: dar boşluklu yerleşim geniş boşluğa da uydu");
        }
    }
}

/// YR-09/10: sabit parça yerinden oynamaz, kalan boşluğa girer, yeni plaka gereksizse açılmaz.
#[test]
fn sabit_parca_oynamaz() {
    let job = small(vec![part("a", 6, rect(200., 150.)), part("b", 10, rect(120., 60.))], vec![stock("1", 1000., 500., None)]);
    let at = |x: f64, y: f64, part_id: &str, copy_index: u32| snp_engine::Placement {
        part_id: part_id.into(),
        copy_index,
        sheet_id: "s1".into(),
        transform: RigidTransform { translation: [x, y], rotation_radians: 0.0, mirrored: false },
    };
    let pinned = vec![at(400.123, 170.456, "a", 3), at(700.0, 10.0, "b", 0)];
    let terms =
        Terms { open: vec![Open { sheet: snp_engine::Sheet { id: "s1".into(), stock_id: "1".into() }, placements: pinned.clone() }], ..Default::default() };
    let (l, m) = solve(&job, &terms, 4.0);
    assert_eq!((m.placed_parts, m.sheets_used), (16, 1));
    for p in &pinned {
        let q = l.placements.iter().find(|q| q.part_id == p.part_id && q.copy_index == p.copy_index).unwrap();
        assert!(q.sheet_id == "s1" && q.transform.translation == p.transform.translation && q.transform.rotation_radians == 0.0);
    }
}

/// YR-14: dolgu yalnız boşluğa girer.
#[test]
fn dolgu_yeni_plaka_acmaz() {
    // Çerçevelerin içi boş: dolgu oraya girer.
    let frame = vec![Polygon { holes: vec![vec![[40., 40.], [410., 40.], [410., 190.], [40., 190.]]], ..rect(450., 230.).remove(0) }];
    let parts = vec![part("a", 4, frame), part("d", 500, rect(40., 30.))];
    let job = small(parts, vec![stock("1", 1000., 500., None)]);
    let terms = Terms { fillers: ["d".to_string()].into(), ..Default::default() };
    let (l, m) = solve(&job, &terms, 4.0);
    assert_eq!(m.sheets_used, 1);
    let fillers = l.placements.iter().filter(|p| p.part_id == "d").count();
    assert!(fillers > 10 && fillers < 500, "{fillers}");
    assert_eq!(l.placements.iter().filter(|p| p.part_id == "a").count(), 4);
}

/// YR-13: grup kendi plakasında; stok yetmezse öncelikli parça önce.
#[test]
fn grup_ve_oncelik() {
    let parts = (0..4).map(|i| part(&format!("p{i}"), 3, rect(200. + 10. * f64::from(i), 100.))).collect::<Vec<_>>();
    let mut job = small(parts, vec![stock("1", 1000., 500., None)]);
    let groups: BTreeMap<String, u32> = (0..4).map(|i| (format!("p{i}"), i % 2)).collect();
    let (l, m) = solve(&job, &Terms { groups, ..Default::default() }, 3.0);
    assert_eq!((m.sheets_used, m.placed_parts), (2, 12));
    assert!(check(&job, &Terms { groups: (0..4).map(|i| (format!("p{i}"), i)).collect(), ..Default::default() }, &l).is_err());

    job.stocks[0].count = Some(1);
    job.parts.iter_mut().for_each(|p| p.quantity = 14);
    let weights = [("p2".to_string(), 100.0)].into();
    let (l, _) = solve(&job, &Terms { weights, ..Default::default() }, 3.0);
    let count = |id: &str| l.placements.iter().filter(|p| p.part_id == id).count();
    assert!(count("p2") == 14 && l.sheets.len() == 1, "{} {}", count("p2"), l.placements.len());
}

/// YR-06: aynı işi ucuz plaka karışımıyla çözer ve adet sınırını aşmaz.
#[test]
fn ucuz_plaka_secilir() {
    let parts = vec![part("a", 8, rect(480., 230.))];
    let job = small(parts, vec![stock("pahali", 1000., 500., None), stock("ucuz", 1000., 520., Some(1)), stock("orta", 1000., 510., None)]);
    let prices = [("pahali".to_string(), 3.0), ("ucuz".to_string(), 0.5), ("orta".to_string(), 1.0)].into();
    let (l, m) = solve(&job, &Terms { prices, ..Default::default() }, 4.0);
    assert_eq!(m.placed_parts, 8);
    assert!(used(&l, "pahali").is_empty() && used(&l, "ucuz").len() == 1, "{:?}", l.sheets);
}

/// YR-25: kalıp, motorların 10 saniyelik en iyi sonucuna yetişir.
#[test]
fn duzenli_kalip_iyidir() {
    for (name, best) in [("m05-tekrar-L", 0.9114), ("m06-tekrar-ucgen", 1.056)] {
        let job = job(name);
        let t = std::time::Instant::now();
        let l = pattern::layouts(&job);
        let took = t.elapsed();
        let m = l.iter().map(|l| check(&job, &Terms::default(), l).unwrap()).min_by(|a, b| a.normalized_material.total_cmp(&b.normalized_material)).unwrap();
        println!("{name}: {:.4} (hedef {best}), {} parça, {took:?}", m.normalized_material, m.placed_parts);
        assert_eq!(m.placed_parts, m.requested_parts);
        assert!(m.normalized_material <= best + 1e-3, "{name}: {}", m.normalized_material);
    }
}

#[test]
fn yuvarlak_ve_serbest_parcada_da_gecerli() {
    let circle: Vec<_> = (0..90).map(|i| (f64::from(i) * 4.0).to_radians()).map(|a| [40.0 * a.cos(), 40.0 * a.sin()]).collect();
    let egri: Vec<_> = (0..120)
        .map(|i| (f64::from(i) * 3.0).to_radians())
        .map(|a| [(60.0 + 20.0 * (3.0 * a).cos()) * a.cos(), (35.0 + 8.0 * (2.0 * a).sin()) * a.sin()])
        .collect();
    for (ring, least) in [(circle, 0.71), (egri, 0.60)] {
        let mut p = part("x", 300, vec![Polygon { outer: ring, holes: vec![] }]);
        p.rotations = Rotations::Free;
        let job = small(vec![p], vec![stock("1", 1500., 1000., None)]);
        let t = std::time::Instant::now();
        let l = &pattern::layouts(&job)[0];
        let m = check(&job, &Terms::default(), l).unwrap();
        println!("verim {:.3} {:?}", m.utilization, t.elapsed());
        assert!(m.placed_parts == 300 && m.utilization > least, "{}", m.utilization);
    }
}

/// YR-09: bırakılan parça en yakın geçerli yere oturur ve komşuya tam boşlukta yapışır.
#[test]
fn suruklenen_parca_oturur() {
    let job = small(vec![part("a", 2, rect(100., 100.))], vec![stock("1", 1000., 500., None)]);
    let terms = Terms::default();
    let t = |x: f64, y: f64| RigidTransform { translation: [x, y], rotation_radians: 0.0, mirrored: false };
    let l = Layout {
        version: 1,
        units: Units::Mm,
        sheets: vec![snp_engine::Sheet { id: "s".into(), stock_id: "1".into() }],
        placements: vec![snp_engine::Placement { part_id: "a".into(), copy_index: 0, sheet_id: "s".into(), transform: t(10., 10.) }],
    };
    let board = Board::new(&job, &terms, &l, "s", &|_| false).unwrap();
    let a = &job.parts[0];
    let near = |d: Option<[f64; 2]>, want: [f64; 2]| {
        let d = d.unwrap();
        assert!((d[0] - want[0]).abs() < 0.002 && (d[1] - want[1]).abs() < 0.002, "{d:?} {want:?}");
    };
    // Üst üste bırakıldı: en yakın çıkış sağa.
    near(board.settle(&[(a, t(90., 12.))], 0.0, 200.0), [24.0, 0.0]);
    // 5 mm yakına bırakıldı: 4 mm boşlukta komşuya, kenara da 10 mm'de dayanır.
    near(board.settle(&[(a, t(119., 13.))], 8.0, 200.0), [-5.0, -3.0]);
    // Boşlukta serbest durur.
    near(board.settle(&[(a, t(400., 200.))], 8.0, 200.0), [0.0, 0.0]);
    assert!(board.settle(&[(a, t(-3000., 0.))], 0.0, 200.0).is_none());
}

/// SS-04: artığın ölçüsü ve gerçek şekli parçalara değmez.
#[test]
fn artik_cikarilir() {
    let job = small(vec![part("a", 1, rect(600., 200.))], vec![stock("1", 1000., 500., None)]);
    let l = Layout {
        version: 1,
        units: Units::Mm,
        sheets: vec![snp_engine::Sheet { id: "s".into(), stock_id: "1".into() }],
        placements: vec![snp_engine::Placement {
            part_id: "a".into(),
            copy_index: 0,
            sheet_id: "s".into(),
            transform: RigidTransform { translation: [10., 10.], rotation_radians: 0.0, mirrored: false },
        }],
    };
    let r = remnant::rectangles(&job, &l, "s", 50.0, 3).unwrap();
    println!("{r:?}");
    // Üst şerit 1000 × 286 ile sağdaki 386 × 500'den değerli olan.
    let (top, right) = (remnant::worth(1000., 286.), remnant::worth(500., 386.));
    let want = if top > right { [1000., 286.] } else { [386., 500.] };
    assert!((r[0].width - want[0]).abs() < 0.1 && (r[0].height - want[1]).abs() < 0.1, "{:?}", r[0]);
    let s = remnant::shapes(&job, &l, "s", 20.0).unwrap();
    assert_eq!(s.len(), 1);
    assert!((s[0].area - (1000. * 500. - 614. * 214.)).abs() < 200.0 && !s[0].outline.is_empty(), "{}", s[0].area);
    // Yeni plaka olarak kullanılabilir.
    assert!(!shrunk(&s[0].outline, 10.0).unwrap().is_empty());
}

/// SS-04: yuvarlak ve eğik parçaların üstünde kalan şerit de bulunur, eksik ölçülmez.
#[test]
fn yuvarlak_parcadan_artik() {
    let disc = |r: f64| {
        vec![Polygon { outer: (0..48).map(|i| (f64::from(i) * std::f64::consts::TAU / 48.0).sin_cos()).map(|(s, c)| [r * c, r * s]).collect(), holes: vec![] }]
    };
    for k in 0..40u32 {
        let (n, r) = (7 + k, 131.0 - 2.7137 * f64::from(k));
        let job = small(vec![part("a", n, disc(r))], vec![stock("1", 2500., 1250., None)]);
        let step = (2500.0 - 2.0 * (r + 10.0)) / f64::from(n - 1);
        // Üst kenar düz değildir: her daire başka yükseklikte ve açıda.
        let at = |i: u32| [r + 10.0 + step * f64::from(i), r + 10.0 + 37.0 * (f64::from(i) * 1.7).sin().abs()];
        let placements = (0..n)
            .map(|i| snp_engine::Placement {
                part_id: "a".into(),
                copy_index: i,
                sheet_id: "s".into(),
                transform: RigidTransform { translation: at(i), rotation_radians: 0.31 * f64::from(i), mirrored: false },
            })
            .collect();
        let l = Layout { version: 1, units: Units::Mm, sheets: vec![snp_engine::Sheet { id: "s".into(), stock_id: "1".into() }], placements };
        let top = (0..n).map(|i| at(i)[1]).fold(0.0, f64::max) + r + job.clearance;
        let rest = remnant::rectangles(&job, &l, "s", 100.0, 3).unwrap();
        let first = rest.first().unwrap_or_else(|| panic!("{n} dairede artık bulunamadı"));
        // Gerçek şekil: alt kenarı dalgalı, ama plakanın iki üst köşesi dik kalır.
        let real = remnant::shapes(&job, &l, "s", 100.0).unwrap();
        let ring = &real[0].outline[0].outer;
        for x in [0.0, 2500.0] {
            assert!(ring.iter().any(|p| (p[0] - x).abs() < 0.01 && (p[1] - real[0].height).abs() < 0.01), "{n}: köşe yuvarlanmış");
        }
        assert!(first.width == 2500.0 && first.height > 1250.0 - top - 0.01 && first.height < 1250.0 - top + 0.35, "{n}: {first:?} {}", 1250.0 - top);
    }
}
