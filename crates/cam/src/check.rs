//! Yolun parçalara karşı bağımsız denetimi. Yolu üreten koda güvenmez: yalnız parçaların
//! özgün eğrilerine ve bitmiş yola bakar.
use snp_export::SheetOut;
use snp_geom::{Affine, Point, dist, inside, parts::Shape};
use snp_import::Op;

use crate::{
    Issue, Kind, Program, Rules, Step, Tech, Track,
    field::{Field, Outline, dense},
    lead::{plate, to_edge},
    note,
    plan::{CORNER, hosts, outlines},
};

/// Yol, parçaya en çok bu kadar girebilir veya sınırından bu kadar uzak kalabilir (mm).
pub const TOLERANCE: f64 = 0.03;

/// Sorunları `program.problems` listesine ekler.
pub fn check(sheet: &SheetOut, rules: &Rules, tech: &Tech, program: &mut Program) {
    let field = Field::new(outlines(&sheet.items, 0.002));
    let ring = plate(sheet);
    let half = tech.kerf / 2.0;
    let mut found = std::mem::take(&mut program.problems);
    let open = |s: &Step| sheet.items.get(s.part.unwrap_or(usize::MAX)).is_some_and(|i| !i.shape.lines.is_empty());

    // 1. Kesen yol hiçbir parçanın malzemesine giremez, plakadan ve makineden taşamaz.
    for s in &program.steps {
        let mut t = s.track();
        t.moves.extend(s.over.iter().copied());
        let points = dense(&t.points(0.002), 0.5);
        let limit = rules.area;
        let past = |p: &Point| {
            (limit[0] > 0.0 && p[0].max(sheet.width - p[0]) > limit[0] + 0.01) || (limit[1] > 0.0 && p[1].max(sheet.height - p[1]) > limit[1] + 0.01)
        };
        if let Some(p) = points.iter().chain(&s.via).find(|p| past(p)) {
            note(&mut found, Issue::Machine, s.part, *p, 0.0);
        }
        // Plakanın köşesine dayanmış parçada yolun sivri köşesi yarım kerf'ten biraz uzaktadır.
        let out = |p: &&Point| !inside(**p, &ring) && to_edge(**p, &ring) > half * CORNER + TOLERANCE;
        if let Some(p) = points.iter().find(out) {
            note(&mut found, Issue::Plate, s.part, *p, to_edge(*p, &ring));
        }
        if !s.cuts() {
            continue;
        }
        // Açık kesim çizgisi bilerek kendi parçasının içindedir; deliğindeki veya yanındaki
        // başka bir parçaya ise giremez.
        let own = s.part.filter(|_| s.kind == Kind::Inner && open(s) && is_line(sheet, s));
        let of = |i: usize| own != Some(i);
        let need = half - TOLERANCE;
        let deep = |p: &Point| {
            let c = field.clearance_of(*p, half + 1.0, of);
            if need > 0.0 && c < need {
                Some(half - c)
            } else if c > TOLERANCE && field.solid_of(*p, of).is_some() {
                Some(half + c.min(half + 1.0))
            } else {
                None
            }
        };
        if let Some((p, size)) = points.iter().find_map(|p| deep(p).map(|d| (*p, d))) {
            note(&mut found, Issue::Gouge, s.part, p, size);
        }
    }

    // 2. Her kesim sınırı baştan sona kesilmiş olmalı; yalnız köprüler ve dar köşeler kalabilir.
    let cut: Vec<Outline> = program.steps.iter().filter(|s| s.cuts()).map(|s| Outline::new(s.track().points(0.002), vec![])).collect();
    let mut cuts: Vec<Outline> = vec![];
    for o in cut {
        // Dizin kapalı çokgen bekler; açık yol geri dönüşüyle kapanır, kiriş eklenmez.
        let back: Vec<Point> = o.outer.iter().rev().skip(1).copied().collect();
        cuts.push(Outline::new(o.outer.into_iter().chain(back).collect(), vec![]));
    }
    let paths = Field::new(cuts);
    let known: Vec<usize> = found.iter().filter(|p| matches!(p.issue, Issue::Narrow | Issue::Neck)).flat_map(|p| p.parts.clone()).collect();
    let joint = if rules.joints.count == 0 {
        0.0
    } else if rules.joints.width > 0.0 {
        rules.joints.width
    } else {
        crate::suggested(tech.process, tech.thickness).joint.max(0.3)
    };
    let allowed = (6.0 * tech.kerf).max(joint) + 0.3;
    for (i, item) in sheet.items.iter().enumerate() {
        let a = Affine::placement(&item.at);
        for c in boundaries(item.shape, item.ops) {
            let points = dense(&c.into_iter().map(|p| a.apply(p)).collect::<Vec<_>>(), 0.5);
            let (mut run, mut worst, mut at) = (0.0, 0.0, points[0]);
            for w in points.windows(2) {
                let far = half * 1.06 + TOLERANCE;
                run = if paths.clearance(w[1], far) > far { run + dist(w[0], w[1]) } else { 0.0 };
                if run > worst {
                    (worst, at) = (run, w[1]);
                }
            }
            // Kerf'ten dar yer ayrıca bildirilmiştir; aynı parçada ikinci kez durdurmaz.
            if known.contains(&i) {
                continue;
            }
            if worst > allowed {
                note(&mut found, Issue::Missed, Some(i), at, worst);
            } else if worst > joint + 1.0 {
                note(&mut found, Issue::Corner, Some(i), at, worst);
            }
        }
    }

    // 3. Parça, içi ve deliğindeki parçalar bitmeden düşemez.
    let n = sheet.items.len();
    let (mut inside_last, mut first_drop, mut done) = (vec![None; n], vec![None; n], vec![None; n]);
    for (k, s) in program.steps.iter().enumerate() {
        for p in s.parts().filter(|p| *p < n) {
            match s.kind {
                Kind::Mark | Kind::Inner => {
                    inside_last[p] = Some(k);
                }
                Kind::Outer | Kind::Common => {
                    first_drop[p].get_or_insert(k);
                }
                _ => continue,
            }
            done[p] = Some(k);
        }
    }
    for i in 0..n {
        if let (Some(a), Some(b)) = (inside_last[i], first_drop[i])
            && a > b
        {
            note(&mut found, Issue::Order, Some(i), program.steps[b].start, 0.0);
        }
    }
    for (i, h) in hosts(&field).iter().enumerate() {
        let Some((host, hole)) = *h else { continue };
        // Deliğin kendi kesimi: başlangıcı bu deliğin içinde olan iç kesim.
        let own = |s: &Step| s.kind == Kind::Inner && s.part == Some(host) && inside(s.start, &field.parts[host].holes[hole]);
        let falls = program.steps.iter().position(own).or(first_drop[host]);
        if let (Some(a), Some(b)) = (done[i], falls)
            && a > b
        {
            note(&mut found, Issue::Order, Some(i), program.steps[b].start, 0.0);
        }
    }
    program.problems = found;
}

/// Kesilecek sınırlar, parçanın kendi duruşunda; tutma köprüleri çıkarılmış.
fn boundaries(shape: &Shape, ops: &[Op]) -> Vec<Vec<Point>> {
    let cut = |p: &&snp_geom::Path| ops.get(p.style).copied().unwrap_or(Op::Cut) == Op::Cut;
    let points = |(c, closed): (snp_geom::Contour, bool)| {
        let mut p = snp_geom::Path::new(0, c, closed).flatten(0.005);
        if closed {
            p.push(p[0]);
        }
        p
    };
    shape
        .paths()
        .filter(cut)
        .flat_map(|p| p.cut_pieces())
        .map(points)
        .filter(|p| p.len() > 1 && p.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() > 0.05)
        .collect()
}

/// Kesim, parçanın içindeki bir çizginin kendisi mi?
fn is_line(sheet: &SheetOut, s: &Step) -> bool {
    let Some(item) = s.part.and_then(|p| sheet.items.get(p)) else { return false };
    let a = Affine::placement(&item.at);
    item.shape.lines.iter().flat_map(|p| p.cut_pieces()).any(|(c, closed)| {
        let t = Track::of(&c, closed);
        dist(a.apply(t.start), s.start) < 0.01 && (t.length() - s.track().length()).abs() < 0.05
    })
}
