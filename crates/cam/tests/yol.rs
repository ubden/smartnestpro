//! Takım yolu: kerf, giriş, sıra, köprü, ortak kesim, artık ve iskelet.
mod ortak;

use ortak::*;
use snp_cam::{Grid, Issue, Joints, Kind, Move, Process, Program, Rules, Style, Track};
use snp_geom::{Contour, Path, Point, Segment, dist, inside, segment_distance};

fn issues(p: &Program) -> Vec<Issue> {
    p.problems.iter().map(|x| x.issue).collect()
}

fn clean(p: &Program) {
    assert!(!p.stopped(), "{:?}", p.problems);
}

/// Yolun, çokgene en yakın ve en uzak noktası.
fn away(t: &Track, ring: &[Point]) -> (f64, f64) {
    let to = |p: &Point| (0..ring.len()).map(|i| segment_distance(*p, ring[i], ring[(i + 1) % ring.len()])).fold(f64::MAX, f64::min);
    t.points(0.001).iter().map(to).fold((f64::MAX, 0.0), |m, d| (m.0.min(d), m.1.max(d)))
}

#[test]
fn kerf_yari_disarida_delikte_iceride() {
    let s = sheet([200.0, 150.0], &[(keep(rect(100.0, 60.0, vec![circle([50.0, 30.0], 12.0)])), at(20.0, 20.0, 0.0, false))]);
    for reverse in [false, true] {
        let rules = Rules { reverse, ..Rules::of(Process::Laser) };
        let p = make(&s, &rules, &tech(Process::Laser, 3.0));
        clean(&p);
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        assert_eq!(p.steps.iter().map(|s| s.kind).collect::<Vec<_>>(), [Kind::Inner, Kind::Outer]);
        let (hole, outer) = (&p.steps[0], &p.steps[1]);
        // Delik tek yaydır ve yarıçapı yarım kerf küçüktür.
        let [Move::Arc { center, sweep, .. }] = hole.path[..] else { panic!("{:?}", hole.path) };
        let r = dist(hole.track().end(), center);
        assert!((r - 11.925).abs() < 1e-9 && dist(center, [70.0, 50.0]) < 1e-9);
        assert_eq!(sweep > 0.0, !reverse, "delik saat yönünün tersine döner");
        // Dış hat 100,15 × 60,15: takım parçanın dışında.
        let path = Track::new(outer.lead.last().unwrap().to(), outer.path.clone());
        assert!((path.length() - 2.0 * 160.3).abs() < 1e-4, "{}", path.length());
        assert_eq!(path.area() < 0.0, !reverse, "dış hat saat yönünde döner");
        // Giriş fireden gelir: delikte deliğin içinden, dış hatta parçanın dışından.
        assert!(dist(hole.start, [70.0, 50.0]) < 11.0);
        assert!(outer.start[0] < 20.0 || outer.start[1] < 20.0);
        assert!((Track::new(outer.start, outer.lead.clone()).length() - 2.0).abs() < 1e-9);
    }
}

#[test]
fn aynali_ve_donuk_kopyada_da_kerf_dogru_tarafta() {
    let l = keep(shape(poly(&[[0.0, 0.0], [80.0, 0.0], [80.0, 25.0], [30.0, 25.0], [30.0, 70.0], [0.0, 70.0]]), vec![circle([15.0, 15.0], 6.0)]));
    let s = sheet([400.0, 300.0], &[(l, at(20.0, 20.0, 0.0, false)), (l, at(250.0, 50.0, 33.0, true)), (l, at(300.0, 260.0, 197.0, false))]);
    for (process, thickness) in [(Process::Laser, 2.0), (Process::Plasma, 6.0), (Process::Waterjet, 10.0), (Process::Router, 18.0)] {
        for style in [Style::Line, Style::Arc, Style::Hook] {
            let t = tech(process, thickness);
            let p = make(&s, &Rules { lead: style, lead_out: 1.5, ..Rules::of(process) }, &t);
            clean(&p);
            assert_eq!(p.steps.len(), 6);
            for x in p.steps.iter().filter(|x| x.kind == Kind::Outer) {
                let a = snp_geom::Affine::placement(&s.items[x.part.unwrap()].at);
                let ring: Vec<Point> = l.outer.flatten(0.001).iter().map(|q| a.apply(*q)).collect();
                let path = Track::new(x.lead.last().unwrap().to(), x.path.clone());
                let (low, _) = away(&path, &ring);
                assert!((low - t.kerf / 2.0).abs() < 0.012, "{process:?} {style:?}: {low}");
                assert!(!inside(path.start, &ring) && !inside(x.start, &ring));
            }
        }
    }
}

#[test]
fn dar_aralikta_giris_kisalir_ve_parcaya_degmez() {
    let a = keep(rect(60.0, 40.0, vec![]));
    // Aralık 2,5 mm: 8 mm giriş kenardan sığmaz.
    let items: Vec<_> = (0..12).map(|i| (a, at(10.0 + f64::from(i % 4) * 62.5, 10.0 + f64::from(i / 4) * 42.5, 0.0, false))).collect();
    let s = sheet([280.0, 150.0], &items);
    let mut t = tech(Process::Laser, 3.0);
    t.lead = 8.0;
    // Köşeden girişte yol, parçaların arasındaki koridorun boyunca uzanır: kısalma gerekmez.
    let corner = make(&s, &Rules::of(Process::Laser), &t);
    clean(&corner);
    assert!(corner.problems.is_empty(), "{:?}", corner.problems);
    // 0,6 mm aralıkta hiçbir yönden 8 mm sığmaz: giriş kısalır, söylenir, yine de değmez.
    let items: Vec<_> = (0..12).map(|i| (a, at(10.0 + f64::from(i % 4) * 60.6, 10.0 + f64::from(i / 4) * 40.6, 0.0, false))).collect();
    let p = make(&sheet([280.0, 150.0], &items), &Rules::of(Process::Laser), &t);
    clean(&p);
    let short = p.problems.iter().find(|x| x.issue == Issue::ShortLead).expect("uyarı yok");
    assert!(short.count >= 2 && !short.stops, "{short:?}");
}

#[test]
fn sivri_kose_komsuya_degecekse_yuvarlanir() {
    // 45 derece dönük kare: sağ köşesi x = 120.
    let square = keep(rect(60.0, 60.0, vec![]));
    let wall = keep(rect(40.0, 150.0, vec![]));
    let (rules, t) = (Rules::of(Process::Router), tech(Process::Router, 18.0));
    let half = 60.0 * std::f64::consts::FRAC_1_SQRT_2;
    let far = |wall_at: f64| {
        let p = make(&sheet([400.0, 200.0], &[(square, at(120.0 - half, 50.0, 45.0, false)), (wall, at(wall_at, 20.0, 0.0, false))]), &rules, &t);
        clean(&p);
        let own = p.steps.iter().find(|s| s.part == Some(0)).unwrap();
        Track::new(own.lead.last().unwrap().to(), own.path.clone()).points(0.001).iter().map(|p| p[0]).fold(0.0, f64::max)
    };
    // Takım 6 mm. Yanında yer varken dik köşe sivri kalır.
    assert!((far(200.0) - 120.0 - 3.0 * 2f64.sqrt()).abs() < 0.01, "{}", far(200.0));
    // Aralık tam takım çapı: köşe yuvarlak dönülür, komşuya değmez.
    assert!((far(126.0) - 123.0).abs() < 0.01, "{}", far(126.0));
}

#[test]
fn cok_buyuk_yaricapli_yay_yanlis_uyari_vermez() {
    // Yaka kalıbı: kenarı 3,6 m yarıçaplı bir yay. Seyrek örneklenirse sapma sanılır.
    let side = Segment::Arc { center: [-3600.0, 200.0], radii: [3700.0; 2], rotation: 0.0, start: -0.05, sweep: 0.1 };
    let (low, high) = (200.0 - 3700.0 * 0.05f64.sin(), 200.0 + 3700.0 * 0.05f64.sin());
    let x = -3600.0 + 3700.0 * 0.05f64.cos();
    let line = |to: Point| Segment::Line { to };
    let ring = Path::new(0, Contour { start: [x, low], segments: vec![side, line([0.0, high]), line([0.0, low]), line([x, low])] }, true);
    let s = sheet([300.0, 500.0], &[(keep(shape(ring, vec![])), at(50.0, 50.0, 0.0, false))]);
    for process in [Process::Knife, Process::Laser] {
        let p = make(&s, &Rules::of(process), &tech(process, 1.0));
        assert!(p.problems.is_empty(), "{:?}", p.problems);
    }
}

#[test]
fn kerften_dar_aralik_ve_ters_taraf_durdurulur() {
    let a = keep(rect(60.0, 40.0, vec![]));
    let s = sheet([200.0, 80.0], &[(a, at(10.0, 10.0, 0.0, false)), (a, at(71.0, 10.0, 0.0, false))]);
    // Aralık 1 mm, plazma kerf'i 1,5 mm.
    let p = make(&s, &Rules::of(Process::Plasma), &tech(Process::Plasma, 6.0));
    assert!(p.stopped() && issues(&p).contains(&Issue::Gouge));
    // Yolu elle parçanın içine kaydır: denetim, üreten koddan bağımsız olarak yakalar.
    let one = sheet([200.0, 80.0], &[(a, at(10.0, 10.0, 0.0, false))]);
    let (rules, t) = (Rules::of(Process::Laser), tech(Process::Laser, 3.0));
    let mut bad = make(&one, &rules, &t);
    clean(&bad);
    let good = bad.steps[0].clone();
    let shift = |m: &Move| if let Move::Line { to } = *m { Move::Line { to: [to[0] + 0.2, to[1]] } } else { *m };
    bad.steps[0].path = good.path.iter().map(shift).collect();
    bad.problems.clear();
    snp_cam::check::check(&one, &rules, &t, &mut bad);
    assert!(issues(&bad).contains(&Issue::Gouge), "{:?}", bad.problems);
    // Yarım bırakılan kontur.
    let mut half = bad.clone();
    half.steps[0] = good;
    half.steps[0].path.pop();
    half.problems.clear();
    snp_cam::check::check(&one, &rules, &t, &mut half);
    assert!(issues(&half).contains(&Issue::Missed), "{:?}", half.problems);
}

#[test]
fn delikteki_parca_once_kesilir() {
    let ring = keep(shape(circle([100.0, 100.0], 100.0), vec![circle([100.0, 100.0], 70.0)]));
    let small = keep(rect(60.0, 50.0, vec![circle([20.0, 20.0], 8.0)]));
    let s = sheet([260.0, 260.0], &[(ring, at(20.0, 20.0, 0.0, false)), (small, at(90.0, 95.0, 0.0, false))]);
    let (rules, t) = (Rules::of(Process::Laser), tech(Process::Laser, 3.0));
    let p = make(&s, &rules, &t);
    clean(&p);
    let order: Vec<_> = p.steps.iter().map(|x| (x.part.unwrap(), x.kind)).collect();
    assert_eq!(order, [(1, Kind::Inner), (1, Kind::Outer), (0, Kind::Inner), (0, Kind::Outer)]);
    // Sıra bozulursa denetim durdurur.
    for (a, b) in [(0, 1), (1, 2), (2, 3)] {
        let mut bad = p.clone();
        bad.steps.swap(a, b);
        bad.problems.clear();
        snp_cam::check::check(&s, &rules, &t, &mut bad);
        assert!(issues(&bad).contains(&Issue::Order), "{a} {b}: {:?}", bad.problems);
    }
}

#[test]
fn plazmada_kucuk_delik_paketi() {
    let part = keep(rect(200.0, 120.0, vec![circle([40.0, 60.0], 10.0), circle([100.0, 60.0], 4.0), circle([160.0, 60.0], 25.0)]));
    let s = sheet([260.0, 160.0], &[(part, at(20.0, 20.0, 0.0, false))]);
    let t = tech(Process::Plasma, 6.0);
    let p = make(&s, &Rules::of(Process::Plasma), &t);
    clean(&p);
    let find = |c: Point| p.steps.iter().find(|x| x.kind == Kind::Inner && dist(x.start, [c[0] + 20.0, c[1] + 20.0]) < 24.0).unwrap();
    let ten = find([40.0, 60.0]);
    assert_eq!((ten.rate, ten.path.len(), ten.lead.len(), ten.out.len()), (0.6, 1, 1, 0));
    // Fazla kesim aynı dairede, kapalı torçla 4 mm.
    let over = Track::new(ten.track().end(), ten.over.clone());
    assert!((over.length() - 4.0).abs() < 1e-9);
    let [Move::Arc { center, .. }] = ten.path[..] else { panic!() };
    assert!((dist(over.end(), center) - 9.25).abs() < 1e-9);
    // Dik giriş: başlangıç, bağlantı noktası ve merkez aynı doğrudadır.
    let join = ten.lead[0].to();
    let (u, v) = ([join[0] - ten.start[0], join[1] - ten.start[1]], [join[0] - center[0], join[1] - center[1]]);
    assert!((u[0] * v[1] - u[1] * v[0]).abs() < 1e-6);
    // 50 mm delik pakete girmez, 8 mm delik 1,5 × 6 = 9 mm'den küçüktür.
    assert_eq!(find([160.0, 60.0]).rate, 1.0);
    let tiny = p.problems.iter().find(|x| x.issue == Issue::TinyHole).expect("uyarı yok");
    assert_eq!((tiny.count, tiny.stops), (1, false));
    assert!((tiny.size - 8.0).abs() < 1e-9);
}

#[test]
fn kerften_dar_delik_soylenir_dar_bogaz_soylenir() {
    let slot = poly(&[[20.0, 20.0], [50.0, 20.0], [50.0, 22.0], [80.0, 22.0], [80.0, 40.0], [20.0, 40.0]]);
    let neck = poly(&[
        [100.0, 20.0],
        [120.0, 20.0],
        [120.0, 29.0],
        [150.0, 29.0],
        [150.0, 20.0],
        [170.0, 20.0],
        [170.0, 40.0],
        [150.0, 40.0],
        [150.0, 30.0],
        [120.0, 30.0],
        [120.0, 40.0],
        [100.0, 40.0],
    ]);
    let part = keep(rect(200.0, 60.0, vec![circle([10.0, 10.0], 0.5), slot, neck]));
    let s = sheet([240.0, 100.0], &[(part, at(20.0, 20.0, 0.0, false))]);
    let p = make(&s, &Rules::of(Process::Plasma), &tech(Process::Plasma, 6.0));
    clean(&p);
    assert!(issues(&p).contains(&Issue::Narrow) && issues(&p).contains(&Issue::Neck), "{:?}", p.problems);
    // İkiye bölünen delik iki ayrı kesimdir: 1 dar delik düşer, 1 + 2 + dış hat kalır.
    assert_eq!(p.steps.len(), 4);
}

#[test]
fn mikro_baglanti_istenen_genislikte_kalir() {
    let part = keep(shape(round(120.0, 80.0, 10.0), vec![]));
    let s = sheet([200.0, 140.0], &[(part, at(30.0, 30.0, 0.0, false))]);
    let t = tech(Process::Laser, 3.0);
    for count in [1, 2, 4] {
        let rules = Rules { joints: Joints { count, width: 0.5, below: 0.0 }, ..Rules::of(Process::Laser) };
        let p = make(&s, &rules, &t);
        clean(&p);
        assert_eq!((p.steps.len(), p.joints), (count, count));
        // Kesilen boy, tam konturdan her köprüde köprü + kerf kadar kısadır.
        let whole = 2.0 * (100.0 + 60.0) + std::f64::consts::TAU * 10.075;
        let cut: f64 = p.steps.iter().map(|x| Track::new([0.0; 2], x.path.clone()).moves.len() as f64 * 0.0 + track(x).length()).sum();
        assert!((whole - cut - count as f64 * 0.65).abs() < 0.02, "{count}: {whole} {cut}");
        // Komşu iki kesimin uçları arasında tam köprü + kerf kalır.
        let ends: Vec<(Point, Point)> = p.steps.iter().map(|x| (track(x).start, track(x).end())).collect();
        for (_, e) in &ends {
            let near = ends.iter().map(|(a, _)| dist(*a, *e)).fold(f64::MAX, f64::min);
            assert!((near - 0.65).abs() < 0.01, "{near}");
        }
    }
    let small = Rules { joints: Joints { count: 2, width: 0.5, below: 100.0 }, ..Rules::of(Process::Laser) };
    assert_eq!(make(&s, &small, &t).joints, 0, "büyük parçaya köprü bırakılmaz");
}

/// Girişsiz kesim.
fn track(x: &snp_cam::Step) -> Track {
    Track::new(x.lead.last().map_or(x.start, Move::to), x.path.clone())
}

#[test]
fn cizimdeki_kopru_acik_kalir() {
    // Üst kenarın ortasında 2 mm köprü.
    let mut outer = poly(&[[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [31.0, 40.0], [29.0, 40.0], [0.0, 40.0]]);
    outer.bridges = vec![3];
    let part = keep(shape(outer, vec![]));
    let s = sheet([120.0, 90.0], &[(part, at(20.0, 20.0, 0.0, false))]);
    let p = make(&s, &Rules::of(Process::Laser), &tech(Process::Laser, 3.0));
    clean(&p);
    assert_eq!((p.steps.len(), p.joints), (1, 1));
    let t = track(&p.steps[0]);
    // Uçlar 2 mm + kerf aralıklı.
    assert!((dist(t.start, t.end()) - 2.15).abs() < 1e-6, "{}", dist(t.start, t.end()));
}

#[test]
fn ortak_kesim_kenari_bir_kez_keser() {
    let a = keep(rect(80.0, 50.0, vec![circle([40.0, 25.0], 8.0)]));
    let k = 0.15;
    let items: Vec<_> = (0..6).map(|i| (a, at(20.0 + f64::from(i % 3) * (80.0 + k), 20.0 + f64::from(i / 3) * (50.0 + k), 0.0, false))).collect();
    let s = sheet([300.0, 160.0], &items);
    let t = tech(Process::Laser, 3.0);
    let rules = Rules { common: true, ..Rules::of(Process::Laser) };
    let p = make(&s, &rules, &t);
    clean(&p);
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    // Üç uzun çizgi: bir yatay (3 parça), iki dikey (2'şer parça).
    let lines: Vec<f64> = p.steps.iter().filter(|x| x.kind == Kind::Common).map(|x| track(x).length()).collect();
    assert_eq!(lines.len(), 3);
    assert!((p.shared - (240.45 + 2.0 * 100.3)).abs() < 1e-3, "{}", p.shared);
    // Toplam: çevre ve ortak çizgiler; ortak kenar iki kez sayılmaz.
    let outer: f64 = p.steps.iter().filter(|x| x.kind == Kind::Outer).map(|x| track(x).length()).sum();
    assert!((outer - 2.0 * (240.45 + 100.3)).abs() < 1e-2, "{outer}");
    // Önce delikler, sonra ortak çizgiler, en son kalan kenarlar.
    let rank = |k: Kind| [Kind::Inner, Kind::Common, Kind::Outer].iter().position(|x| *x == k).unwrap();
    assert!(p.steps.windows(2).all(|w| rank(w[0].kind) <= rank(w[1].kind)));
    // Aralık kerf'ten farklıysa ortak kesim yapılmaz ve söylenir.
    let far = sheet([300.0, 160.0], &[(a, at(20.0, 20.0, 0.0, false)), (a, at(103.0, 20.0, 0.0, false))]);
    let q = make(&far, &rules, &t);
    clean(&q);
    assert_eq!((q.shared, issues(&q).contains(&Issue::NoCommon)), (0.0, true));
}

#[test]
fn kesilmis_parcanin_ustunden_gecilmez() {
    let a = keep(rect(50.0, 50.0, vec![]));
    let items: Vec<_> = (0..25).map(|i| (a, at(10.0 + f64::from(i % 5) * 56.0, 10.0 + f64::from(i / 5) * 56.0, 0.0, false))).collect();
    let s = sheet([300.0, 300.0], &items);
    let t = tech(Process::Laser, 3.0);
    let crossings = |p: &Program| {
        let mut done: Vec<usize> = vec![];
        let mut from = [0.0, 0.0];
        let mut n = 0;
        for x in &p.steps {
            let route: Vec<Point> = std::iter::once(from).chain(x.via.iter().copied()).chain([x.start]).collect();
            for w in route.windows(2) {
                n += (1..200)
                    .map(|i| f64::from(i) / 200.0)
                    .map(|k| [w[0][0] + (w[1][0] - w[0][0]) * k, w[0][1] + (w[1][1] - w[0][1]) * k])
                    .filter(|q| {
                        done.iter().any(|d| {
                            let o = s.items[*d].at.translation;
                            q[0] > o[0] && q[0] < o[0] + 50.0 && q[1] > o[1] && q[1] < o[1] + 50.0
                        })
                    })
                    .count();
            }
            from = x.end();
            done.push(x.part.unwrap());
        }
        n
    };
    let p = make(&s, &Rules::of(Process::Laser), &t);
    clean(&p);
    assert_eq!((p.steps.len(), crossings(&p), issues(&p).contains(&Issue::Over)), (25, 0, false));
    // Isı dağıtma: art arda gelen parçalar istenen kadar uzak.
    let q = make(&s, &Rules { spread: 100.0, ..Rules::of(Process::Laser) }, &t);
    clean(&q);
    assert_eq!(crossings(&q), 0);
    let far = q.steps.windows(2).filter(|w| dist(w[0].start, w[1].start) > 90.0).count();
    assert!(far > 18, "{far}");
}

#[test]
fn artik_ve_iskelet_en_sonda_ve_parcadan_uzakta() {
    let a = keep(rect(300.0, 200.0, vec![]));
    let items: Vec<_> = (0..6).map(|i| (a, at(20.0 + f64::from(i % 3) * 310.0, 20.0 + f64::from(i / 3) * 210.0, 0.0, false))).collect();
    let mut s = sheet([2000.0, 1000.0], &items);
    let rules = Rules { offcut: true, skeleton: Grid { on: true, x: 500.0, y: 400.0 }, ..Rules::of(Process::Laser) };
    // Sağdaki artık plakanın üç kenarına dayanır: tek dikey çizgi yeter.
    let keep = vec![vec![[960.0, 0.0], [2000.0, 0.0], [2000.0, 1000.0], [960.0, 1000.0]]];
    s.keep = Some(keep);
    let p = make(&s, &rules, &tech(Process::Laser, 3.0));
    clean(&p);
    let kinds: Vec<Kind> = p.steps.iter().map(|x| x.kind).collect();
    let first = kinds.iter().position(|k| *k == Kind::Offcut).unwrap();
    assert!(kinds[..first].iter().all(|k| *k == Kind::Outer) && kinds[first + 1..].iter().all(|k| *k == Kind::Skeleton));
    let cut = track(&p.steps[first]);
    assert!((cut.length() - 1000.0).abs() < 1e-6 && (cut.start[0] - 959.925).abs() < 1e-3, "{cut:?}");
    assert!(p.steps[first + 1..].iter().flat_map(|x| x.track().points(1.0)).all(|q| q[0] < 959.9), "iskelet kesimi artığa girmez");
    assert!(kinds.len() > first + 2);
}

#[test]
fn makine_alani_ve_hiz_denetlenir() {
    let a = keep(rect(100.0, 60.0, vec![]));
    let s = sheet([500.0, 200.0], &[(a, at(390.0, 20.0, 0.0, false))]);
    let t = tech(Process::Laser, 3.0);
    let p = make(&s, &Rules { area: [400.0, 300.0], ..Rules::of(Process::Laser) }, &t);
    assert!(p.stopped() && issues(&p).contains(&Issue::Machine));
    let q = make(&s, &Rules::of(Process::Laser), &snp_cam::Tech { speed: 0.0, ..t });
    assert!(q.stopped() && issues(&q).contains(&Issue::NoSpeed));
    // Çapı yazılmamış freze her parçayı yarıçapı kadar küçük keser; lazerde yalnız uyarılır.
    let thin = |p: Process| make(&s, &Rules::of(p), &snp_cam::Tech { kerf: 0.0, ..tech(p, 6.0) });
    for p in [Process::Router, Process::Plasma, Process::Waterjet] {
        assert!(thin(p).stopped() && issues(&thin(p)).contains(&Issue::NoTool), "{p:?}");
    }
    assert!(!thin(Process::Laser).stopped() && issues(&thin(Process::Laser)).contains(&Issue::NoKerf));
}

/// Parçanın deliğinden geçen açık kesim çizgisi, o deliğe yerleşmiş parçayı kesemez.
#[test]
fn acik_cizgi_baska_parcayi_kesemez() {
    let mut a = rect(200.0, 120.0, vec![poly(&[[40.0, 20.0], [160.0, 20.0], [160.0, 100.0], [40.0, 100.0]])]);
    a.lines = vec![Path::new(0, Contour { start: [30.0, 60.0], segments: vec![Segment::Line { to: [170.0, 60.0] }] }, false)];
    let (a, b) = (keep(a), keep(rect(50.0, 30.0, vec![])));
    let t = tech(Process::Laser, 3.0);
    let plan = |y: f64| make(&sheet([260.0, 180.0], &[(a, at(20.0, 20.0, 0.0, false)), (b, at(80.0, y, 0.0, false))]), &Rules::of(Process::Laser), &t);
    // Çizginin üstünde duran parça kesilirdi; yanında duran kesilmez.
    assert!(plan(65.0).stopped() && issues(&plan(65.0)).contains(&Issue::Gouge));
    assert!(!plan(45.0).stopped(), "{:?}", plan(45.0).problems);
}

/// Dört yanı ortak kesilen parçanın kendi dış kesimi yoktur ama o da düşer.
#[test]
fn ortak_kesimin_ortasindaki_parca_da_kesilmis_sayilir() {
    let a = keep(rect(60.0, 60.0, vec![]));
    let k = 0.15;
    let items: Vec<_> = (0..9).map(|i| (a, at(20.0 + f64::from(i % 3) * (60.0 + k), 20.0 + f64::from(i / 3) * (60.0 + k), 0.0, false))).collect();
    let s = sheet([260.0, 260.0], &items);
    let p = make(&s, &Rules { common: true, ..Rules::of(Process::Laser) }, &tech(Process::Laser, 3.0));
    clean(&p);
    let last = |i: usize| p.steps.iter().rposition(|x| x.parts().any(|q| q == i));
    assert!((0..9).all(|i| last(i).is_some()), "{:?}", (0..9).map(last).collect::<Vec<_>>());
    // Ortadaki parça bittikten sonra üstünden geçen boş yol ya dolaşır ya bildirilir.
    let (done, o) = (last(4).unwrap(), items[4].1.translation);
    let over = p.steps.windows(2).enumerate().filter(|(i, w)| {
        let route: Vec<Point> = std::iter::once(w[0].end()).chain(w[1].via.iter().copied()).chain([w[1].start]).collect();
        *i >= done
            && route.windows(2).any(|r| {
                (1..200).map(|i| f64::from(i) / 200.0).any(|k| {
                    let q = [r[0][0] + (r[1][0] - r[0][0]) * k, r[0][1] + (r[1][1] - r[0][1]) * k];
                    q[0] > o[0] + 0.1 && q[0] < o[0] + 59.9 && q[1] > o[1] + 0.1 && q[1] < o[1] + 59.9
                })
            })
    });
    assert!(over.count() == 0 || issues(&p).contains(&Issue::Over));
}

#[test]
fn elips_ve_yaylar_yay_olarak_kalir() {
    let e = keep(shape(ellipse([60.0, 40.0], 60.0, 40.0), vec![ellipse([60.0, 40.0], 20.0, 10.0)]));
    let r = keep(shape(round(100.0, 60.0, 12.0), vec![]));
    let s = sheet([300.0, 120.0], &[(e, at(10.0, 10.0, 0.0, false)), (r, at(150.0, 20.0, 15.0, false))]);
    let p = make(&s, &Rules::of(Process::Laser), &tech(Process::Laser, 3.0));
    clean(&p);
    let moves = |i: usize, k: Kind| p.steps.iter().find(|x| x.part == Some(i) && x.kind == k).unwrap().path.clone();
    assert!(moves(0, Kind::Outer).len() < 60, "{}", moves(0, Kind::Outer).len());
    // Dört kenar, dört köşe; başlangıç bir kenarı bölebilir.
    let m = moves(1, Kind::Outer);
    assert!(m.len() <= 9, "{m:?}");
    let radii: Vec<f64> = {
        let t = Track::new(p.steps.iter().find(|x| x.part == Some(1)).map(|x| track(x).start).unwrap(), m);
        t.each().filter_map(|(from, m)| if let Move::Arc { center, .. } = m { Some(dist(from, *center)) } else { None }).collect()
    };
    assert_eq!(radii.len(), 4);
    assert!(radii.iter().all(|r| (r - 12.075).abs() < 0.02), "{radii:?}");
}

#[test]
fn bicakta_kerf_yok_kapanis_fazlaligi_var() {
    let r = keep(shape(round(100.0, 60.0, 12.0), vec![circle([50.0, 30.0], 5.0)]));
    let s = sheet([200.0, 120.0], &[(r, at(20.0, 20.0, 0.0, false))]);
    let p = make(&s, &Rules::of(Process::Knife), &tech(Process::Knife, 1.0));
    clean(&p);
    for x in &p.steps {
        assert!(x.lead.is_empty() && (Track::new(x.path.last().unwrap().to(), x.out.clone()).length() - 1.0).abs() < 1e-9);
    }
}

#[test]
fn frezede_pasolar_ve_acik_cizgi() {
    let mut a = rect(100.0, 60.0, vec![]);
    let slit = Path::new(0, snp_geom::Contour { start: [20.0, 30.0], segments: vec![snp_geom::Segment::Line { to: [80.0, 30.0] }] }, false);
    let mark = Path::new(1, snp_geom::Contour { start: [10.0, 10.0], segments: vec![snp_geom::Segment::Line { to: [30.0, 10.0] }] }, false);
    a.lines = vec![slit, mark];
    let s = sheet([200.0, 120.0], &[(keep(a), at(40.0, 30.0, 0.0, false))]);
    let mut rules = Rules::of(Process::Router);
    rules.depth.step = 6.0;
    let p = make(&s, &rules, &tech(Process::Router, 18.0));
    clean(&p);
    assert_eq!(p.steps.iter().map(|x| x.kind).collect::<Vec<_>>(), [Kind::Mark, Kind::Inner, Kind::Outer]);
    // 18 + 0,2 mm, en çok 6 mm paso: dört paso.
    let depth: Vec<f64> = p.steps[2].passes.iter().map(|z| (z * 1000.0).round() / 1000.0).collect();
    assert_eq!(depth, [-4.55, -9.1, -13.65, -18.2]);
    assert_eq!(p.steps[0].passes, [-0.5]);
    assert!(issues(&p).contains(&Issue::Open));
    // Markalama kafası yoksa çizgi yazılmaz ve söylenir.
    let q = make(&s, &Rules { marks: false, ..rules }, &tech(Process::Router, 18.0));
    assert!(q.steps.iter().all(|x| x.kind != Kind::Mark) && issues(&q).contains(&Issue::NoMarks));
}

#[test]
fn takimin_giremedigi_ic_kose_uyari_verir() {
    // Kare pencere: 6 mm frezede köşeler R3 kalır, 0,15 mm lazerde kalan görünmez.
    let window = poly(&[[30.0, 20.0], [70.0, 20.0], [70.0, 60.0], [30.0, 60.0]]);
    let s = sheet([200.0, 150.0], &[(keep(rect(100.0, 80.0, vec![window])), at(20.0, 20.0, 0.0, false))]);
    let p = make(&s, &Rules::of(Process::Router), &tech(Process::Router, 18.0));
    clean(&p);
    let x = p.problems.iter().find(|x| x.issue == Issue::Corner).expect("uyarı yok");
    // Duvarda köşenin iki yanında 3 − √(3,21² − 3²) mm ulaşılmadan kalır.
    assert!((3.0..5.0).contains(&x.size), "{}", x.size);
    assert!(make(&s, &Rules::of(Process::Laser), &tech(Process::Laser, 3.0)).problems.is_empty());
}
