//! Plakadan artık: kesimden sonra kalan malzemenin yeniden kullanılabilir parçaları.
use anyhow::{Context, Result, ensure};
use clipper2_rust::{ClipType, Clipper64, FillRule, Paths64, Point64, PolyTree64};
use nestbolt_validator::{Footprint, job::rectangle};
use serde::{Deserialize, Serialize};

use crate::{
    Job, Layout, Polygon, RigidTransform, Units,
    terms::{put, shrunk},
};

type P = [f64; 2];
const STILL: RigidTransform = RigidTransform { translation: [0.0; 2], rotation_radians: 0.0, mirrored: false };

/// Bir artık adayı; koordinatlar plakanındır.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rest {
    /// Sol alt köşe
    pub at: P,
    pub width: f64,
    pub height: f64,
    /// Düzensizse dış hat ve delikleri; dikdörtgense boş.
    pub outline: Vec<Polygon>,
    pub area: f64,
}

/// Bir artığın göreli değeri: büyük ve kareye yakın olan, aynı alanlı ince şeritten değerlidir.
pub fn worth(width: f64, height: f64) -> f64 {
    let (w, h) = (width.max(height), width.min(height));
    h * h * (3.0 * w - h) / 12.0
}

/// Plaka ve ondan düşülecekler: kusurlar ve boşluklarıyla birlikte parçalar.
fn taken(job: &Job, layout: &Layout, sheet: &str) -> Result<(Footprint, Vec<Footprint>)> {
    let s = layout.sheets.iter().find(|s| s.id == sheet).context("plaka yok")?;
    let stock = job.stocks.iter().find(|x| x.id == s.stock_id).context("plaka ölçüsü yok")?;
    let whole = if stock.outline.is_empty() {
        Footprint::new(&rectangle(0.0, 0.0, stock.width, stock.height), Units::Mm, STILL)?
    } else {
        Footprint::from_polygons(&stock.outline, Units::Mm, STILL)?
    };
    let mut away = vec![];
    for d in &stock.defects {
        away.push(Footprint::new(d, Units::Mm, STILL)?);
    }
    for p in layout.placements.iter().filter(|p| p.sheet_id == sheet) {
        let part = job.parts.iter().find(|x| x.id == p.part_id).context("parça yok")?;
        // Parçanın deliğinde kalan küçük pullar artık sayılmaz.
        let solid: Vec<Polygon> = put(&part.geometry, &p.transform).into_iter().map(|g| Polygon { outer: g.outer, holes: vec![] }).collect();
        for g in &solid {
            away.push(Footprint::new(g, Units::Mm, STILL)?.expand(job.clearance.max(0.01))?);
        }
    }
    Ok((whole, away))
}

/// Plakadan arta kalan. Hepsi tek işlemde düşülür: sırayla düşülse her adım o ana kadarki bütün
/// sınırı yeniden işlerdi. Kesişmeler nanometre düzeyinde başka yuvarlanabilir.
fn free(job: &Job, layout: &Layout, sheet: &str) -> Result<Vec<Polygon>> {
    let (whole, taken) = taken(job, layout, sheet)?;
    let mut away = vec![];
    for f in &taken {
        away.extend(paths(f)?);
    }
    let mut engine = Clipper64::new();
    engine.add_subject(&paths(&whole)?);
    engine.add_clip(&away);
    let mut tree = PolyTree64::new();
    ensure!(engine.execute_tree(ClipType::Difference, FillRule::NonZero, &mut tree, &mut vec![]) && engine.error_code() == 0, "artık hesaplanamadı");
    let ring = |i: usize| tree.nodes[i].polygon().iter().map(|p| [p.x as f64 / SCALE, p.y as f64 / SCALE]).collect();
    let solid = (1..tree.nodes.len()).filter(|i| !tree.is_hole(*i));
    Ok(solid.map(|i| Polygon { outer: ring(i), holes: tree.nodes[i].children().iter().map(|j| ring(*j)).collect() }).collect())
}

/// Doğrulayıcının tam sayı ızgarası (1 nm).
const SCALE: f64 = 1e6;

fn paths(f: &Footprint) -> Result<Paths64> {
    let ring = |r: &Vec<P>| r.iter().map(|p| Point64::new((p[0] * SCALE).round() as i64, (p[1] * SCALE).round() as i64)).collect();
    Ok(f.polygons()?.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes)).map(ring).collect())
}

/// Gerçek şekilli artıklar: `size` mm'den dar uzantılar temizlenmiş, en değerlisi önde.
pub fn shapes(job: &Job, layout: &Layout, sheet: &str, size: f64) -> Result<Vec<Rest>> {
    // Bu şekil stoğa yazılır: sırayla düşülür ki köşeleri önceki sürümlerdekiyle aynı kalsın.
    let (whole, taken) = taken(job, layout, sheet)?;
    let mut left = whole;
    for f in &taken {
        let Some(l) = left.subtract(f)? else { return Ok(vec![]) };
        left = l;
    }
    let mut out = vec![];
    for piece in left.polygons()? {
        let whole = Footprint::new(&piece, Units::Mm, STILL)?;
        // Aşındır, geri büyüt: ince diller kopar, kalan gövdenin kenarı yerinde kalır.
        for core in shrunk(std::slice::from_ref(&piece), size / 2.0).unwrap_or_default() {
            let grown = Footprint::new(&core, Units::Mm, STILL)?.expand(size / 2.0)?;
            let Some(mut body) = grown.intersection(&whole)? else { continue };
            for c in corners(&whole, &piece, size / 2.0)? {
                if body.intersection(&c)?.is_some() {
                    body = body.union(&c)?;
                }
            }
            for p in body.polygons()? {
                let [x0, y0, x1, y1] = Footprint::new(&p, Units::Mm, STILL)?.bounds();
                let shift = |r: Vec<P>| -> Vec<P> { tidy(r.into_iter().map(|q| [q[0] - x0, q[1] - y0]).collect()) };
                let holes: Vec<_> = p.holes.into_iter().map(shift).filter(|h| h.len() > 2).collect();
                let p = Polygon { outer: shift(p.outer), holes };
                let area = crate::stage::area(std::slice::from_ref(&p));
                if x1 - x0 >= size && y1 - y0 >= size {
                    let boxed = (area - (x1 - x0) * (y1 - y0)).abs() < 1.0;
                    out.push(Rest { at: [x0, y0], width: x1 - x0, height: y1 - y0, outline: if boxed { vec![] } else { vec![p] }, area });
                }
            }
        }
    }
    out.sort_by(|a, b| worth_of(b).total_cmp(&worth_of(a)));
    Ok(out)
}

/// Aşındırıp büyütmek dik köşeleri de yuvarlar. Sacın gerçekten dik ve dolu olan köşeleri kare parça olarak geri verilir.
fn corners(whole: &Footprint, piece: &Polygon, r: f64) -> Result<Vec<Footprint>> {
    let ring = tidy(piece.outer.clone());
    let n = ring.len();
    let mut out = vec![];
    for i in 0..n {
        let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        let (u, v) = ([a[0] - b[0], a[1] - b[1]], [c[0] - b[0], c[1] - b[1]]);
        let flat = |d: P| d[0].abs() < 1e-3 || d[1].abs() < 1e-3;
        let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
        if !flat(u) || !flat(v) || lu < r || lv < r || (u[0] * v[0] + u[1] * v[1]).abs() > 1e-3 * lu * lv {
            continue;
        }
        let far = [b[0] + r * (u[0] / lu + v[0] / lv), b[1] + r * (u[1] / lu + v[1] / lv)];
        let square = Footprint::new(&rectangle(b[0].min(far[0]), b[1].min(far[1]), r, r), Units::Mm, STILL)?;
        if let Some(part) = whole.intersection(&square)?
            && (crate::stage::area(&part.polygons()?) - r * r).abs() < 0.01 * r
        {
            out.push(part);
        }
    }
    Ok(out)
}

/// Düzensiz artığın değeri doluluk oranıyla düşer.
pub fn worth_of(r: &Rest) -> f64 {
    worth(r.width, r.height) * (r.area / (r.width * r.height)).clamp(0.0, 1.0)
}

/// Yuvarlak köşelerin yüzlerce noktası atılır; kayıp yüzde bir milimetreyi geçmez.
fn tidy(mut r: Vec<P>) -> Vec<P> {
    let mut i = 0;
    while r.len() > 3 && i < r.len() {
        let n = r.len();
        let (a, b, c) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
        let l = (c[0] - a[0]).hypot(c[1] - a[1]);
        let away = ((c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])).abs() / l.max(1e-9);
        if away < 0.005 {
            {
                r.remove(i);
            }
        } else {
            i += 1
        }
    }
    r
}

/// En değerli boş dikdörtgenler; her biri öncekinin dışında kalan yerden seçilir.
pub fn rectangles(job: &Job, layout: &Layout, sheet: &str, size: f64, most: usize) -> Result<Vec<Rest>> {
    const N: usize = 400;
    let polygons = free(job, layout, sheet)?;
    if polygons.is_empty() {
        return Ok(vec![]);
    }
    let [x0, y0, x1, y1] = polygons
        .iter()
        .flat_map(|p| &p.outer)
        .fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    let cell = ((x1 - x0).max(y1 - y0) / N as f64).max(0.5);
    let (nx, ny) = (((x1 - x0) / cell).ceil() as usize, ((y1 - y0) / cell).ceil() as usize);
    // Boş alanın her satırdaki aralıkları: bir hücre ancak alt, orta ve üst çizgisi doluysa sayılır.
    let lines: Vec<(P, P)> = polygons
        .iter()
        .flat_map(|p| std::iter::once(&p.outer).chain(&p.holes))
        .flat_map(|r| r.iter().copied().zip(r.iter().copied().cycle().skip(1)))
        .collect();
    let mut grid = vec![true; nx * ny];
    let mut close = |x: f64, y: f64| {
        let (i, j) = (((x - x0) / cell).floor(), ((y - y0) / cell).floor());
        if i >= 0.0 && j >= 0.0 && (i as usize) < nx && (j as usize) < ny {
            grid[j as usize * nx + i as usize] = false;
        }
    };
    // Kenarların geçtiği hücreler kapanır; hücre sınırındaki düz kenar içeriyi kapatmaz.
    for (a, b) in &lines {
        let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / (cell * 0.45)).ceil().max(1.0);
        // İçerisi kenarın solundadır (dış hat saat yönünün tersine) ya da değildir; iki yanına da bakılır.
        for k in 0..=steps as usize {
            let t = k as f64 / steps;
            close(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
        }
    }
    for j in 0..ny {
        // Satırın ortasını kesen kenarların kesiştiği yerler.
        let y = y0 + (j as f64 + 0.5) * cell;
        let across: Vec<f64> = lines.iter().filter(|(a, b)| (a[1] > y) != (b[1] > y)).map(|(a, b)| (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]).collect();
        let inside = |x: f64| across.iter().filter(|v| x < **v).count() % 2 == 1;
        // Kapalı hücrelerin arasındaki her aralık tümüyle içeride ya da dışarıdadır.
        let mut i = 0;
        while i < nx {
            if !grid[j * nx + i] {
                i += 1;
                continue;
            }
            let end = (i..nx).find(|k| !grid[j * nx + k]).unwrap_or(nx);
            if !inside(x0 + (i as f64 + 0.5) * cell) {
                grid[j * nx + i..j * nx + end].fill(false);
            }
            i = end;
        }
    }
    // Bir dikdörtgenin içinden kenar geçiyor mu? Değmek geçmek değildir. Ararken pay yarısıdır:
    // bulunan sınır yuvarlanınca son denetimden yine geçsin.
    const TOUCH: f64 = 1e-4;
    let clear = |r: [f64; 4], e: f64| {
        !lines.iter().any(|(a, b)| {
            let (mut t0, mut t1) = (0.0f64, 1.0f64);
            for k in 0..2 {
                let (lo, hi, d) = (r[k] + e, r[k + 2] - e, b[k] - a[k]);
                if d.abs() < 1e-12 {
                    if a[k] <= lo || a[k] >= hi {
                        return false;
                    }
                } else {
                    let (p, q) = ((lo - a[k]) / d, (hi - a[k]) / d);
                    t0 = t0.max(p.min(q));
                    t1 = t1.min(p.max(q));
                }
            }
            t0 < t1
        })
    };
    let mut out: Vec<Rest> = vec![];
    while out.len() < most {
        // Yığınla en büyük dikdörtgen; ölçüt alan değil değerdir.
        let mut tall = vec![0usize; nx + 1];
        let mut best: Option<(f64, [usize; 4])> = None;
        for j in 0..ny {
            for i in 0..nx {
                tall[i] = if grid[j * nx + i] { tall[i] + 1 } else { 0 };
            }
            let mut stack: Vec<(usize, usize)> = vec![];
            for (i, &h) in tall.iter().enumerate() {
                let mut from = i;
                while let Some(&(s, top)) = stack.last().filter(|(_, top)| *top > h) {
                    stack.pop();
                    from = s;
                    let v = worth((i - s) as f64, top as f64);
                    if best.is_none_or(|b| v > b.0) {
                        best = Some((v, [s, j + 1 - top, i, j + 1]));
                    }
                }
                if h > 0 && stack.last().is_none_or(|(_, top)| *top < h) {
                    stack.push((from, h));
                }
            }
        }
        let Some((_, [a, b, c, d])) = best else { break };
        let mut r = [x0 + a as f64 * cell, y0 + b as f64 * cell, (x0 + c as f64 * cell).min(x1), (y0 + d as f64 * cell).min(y1)];
        // Örnekleme, bir hücrenin yalnız köşesini kesen ucu kaçırabilir; o zaman biraz içeriden başlanır.
        if let Some(q) = [0.0, 0.25, 0.5, 1.0]
            .map(|k| [r[0] + k * cell, r[1] + k * cell, r[2] - k * cell, r[3] - k * cell])
            .into_iter()
            .find(|q| q[0] < q[2] && q[1] < q[3] && clear(*q, TOUCH / 2.0))
        {
            r = q;
        }
        // Izgaranın yuttuğu payı geri al.
        for k in [0, 1, 2, 3] {
            let (mut good, mut bad) = (0.0, cell * 2.5);
            for _ in 0..24 {
                let mid: f64 = (good + bad) / 2.0;
                let mut q = r;
                q[k] += if k < 2 { -mid } else { mid };
                let within = q[0] >= x0 - 1e-6 && q[1] >= y0 - 1e-6 && q[2] <= x1 + 1e-6 && q[3] <= y1 + 1e-6;
                if within && clear(q, TOUCH / 2.0) { good = mid } else { bad = mid }
            }
            r[k] += if k < 2 { -good } else { good };
        }
        for j in b..d {
            grid[j * nx + a..j * nx + c].fill(false);
        }
        // İçeri doğru yuvarlanır: etikette yazan ölçü gerçek boşluktan büyük olamaz.
        let (up, down) = (|v: f64| ((v - TOUCH / 10.0) * 1e3).ceil() / 1e3 + 0.0, |v: f64| ((v + TOUCH / 10.0) * 1e3).floor() / 1e3 + 0.0);
        let r = [up(r[0]), up(r[1]), down(r[2]), down(r[3])];
        let (w, h) = (((r[2] - r[0]) * 1e3).round() / 1e3, ((r[3] - r[1]) * 1e3).round() / 1e3);
        if w.min(h) < size {
            break;
        }
        let clash = out.iter().any(|o| r[0] < o.at[0] + o.width - 1e-6 && r[2] > o.at[0] + 1e-6 && r[1] < o.at[1] + o.height - 1e-6 && r[3] > o.at[1] + 1e-6);
        if clear(r, TOUCH) && !clash {
            out.push(Rest { at: [r[0], r[1]], width: w, height: h, outline: vec![], area: w * h });
        }
    }
    Ok(out)
}
