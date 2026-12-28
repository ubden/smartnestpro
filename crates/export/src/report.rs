//! Atölye belgeleri: yerleşim föyü, kesim listesi, artık föyü, plaka görüntüsü ve 1:1 çıktı.
use snp_geom::{Affine, Path, Point, area, bounds, common, parts::Shape};
use snp_import::Op;

use crate::{
    Options, SheetOut,
    code::{Matrix, qr},
    dims::{DimKind, View, simple},
    drawing::{best_scale, mass, op_pen, ratio, thumbnail},
    frame::{BLOCK, Brand, Frame, Lang, Paper, Title, cell},
    layer,
    page::{BLACK, GRAY, Page, Text, WHITE, fit, hex, pen, width},
    pieces,
    table::{Cell, Column, Kind, Table, date, number},
    time::{Pace, Work},
};

/// Belgenin ait olduğu iş.
#[derive(Clone, Debug, Default)]
pub struct Job {
    pub project: String,
    /// Belge veya program no; plakanın kendi numarası varsa o yazılır.
    pub number: String,
    pub material: String,
    pub grade: String,
    pub thickness: f64,
    pub density: f64,
    pub machine: String,
    /// Yoksa belgelerde süre yazmaz.
    pub pace: Option<Pace>,
    /// `2026-12-26`; çağıran verir.
    pub date: String,
    pub drawn_by: String,
    pub approved_by: String,
    pub brand: Brand,
    pub paper: Paper,
    pub portrait: bool,
    pub lang: Lang,
    /// Testere veya çubuk işi: parçanın şekli kesilmez, listede kesim boyu ve delme yazmaz.
    pub sawn: bool,
    /// Kumaş topu: föyde topun yalnız kullanılan boyu çizilir ve verim ona göredir.
    pub roll: bool,
}

/// Kesim listesinin bir satırı; [`crate::Item::row`] bu satırların sırasıdır.
#[derive(Clone)]
pub struct Row<'a> {
    pub shape: &'a Shape,
    pub ops: &'a [Op],
    pub name: &'a str,
    pub code: &'a str,
    pub revision: &'a str,
    pub customer: &'a str,
    pub order: &'a str,
    pub due: &'a str,
    pub next_op: &'a str,
    pub wanted: usize,
    pub placed: usize,
    /// Kesilen ölçüden farklıysa bitmiş ölçü.
    pub net: Option<[f64; 2]>,
    /// Kenar bandı: sol, alt, sağ, üst.
    pub bands: [&'a str; 4],
    /// Ön ve arka yüz işareti.
    pub faces: [&'a str; 2],
}

impl Row<'_> {
    pub fn banded(&self) -> [bool; 4] {
        self.bands.map(|b| !b.is_empty())
    }

    /// `PVC 22: sol, üst`
    pub fn band_text(&self, lang: Lang) -> String {
        let side = [lang.of("sol", "left", "links"), lang.of("alt", "bottom", "unten"), lang.of("sağ", "right", "rechts"), lang.of("üst", "top", "oben")];
        let mut names: Vec<&str> = self.bands.iter().copied().filter(|b| !b.is_empty()).collect();
        names.sort_unstable();
        names.dedup();
        let on = |n: &str| (0..4).filter(|i| self.bands[*i] == n).map(|i| side[i]).collect::<Vec<_>>().join(", ");
        names.iter().map(|n| format!("{n}: {}", on(n))).collect::<Vec<_>>().join("; ")
    }
}

/// Kenar bandı simgesi: bantlı kenarın iç tarafında kalın çizgi. Listede, etikette ve planda aynıdır.
pub(crate) fn bands(page: &mut Page, size: [f64; 2], on: [bool; 4], to: &Affine, thick: f64) {
    let ([w, h], d) = (size, thick * 0.5 / to.m[0][0].hypot(to.m[1][0]).max(1e-9));
    let lines = [[[d, 0.0], [d, h]], [[0.0, d], [w, d]], [[w - d, 0.0], [w - d, h]], [[0.0, h - d], [w, h - d]]];
    for (l, _) in lines.iter().zip(on).filter(|(_, on)| *on) {
        page.line(to.apply(l[0]), to.apply(l[1]), pen(thick).color([214, 122, 0]));
    }
}

/// Bir parçanın kesim boyu (mm) ve delme sayısı.
pub fn cutting(shape: &Shape, ops: &[Op]) -> (f64, usize) {
    let cut = |p: &&Path| ops.get(p.style).copied().unwrap_or(Op::Cut) == Op::Cut;
    shape.paths().filter(cut).fold((0.0, 0), |(l, n), p| {
        // Açık bırakılan köprüler kesilmez, boya da girmez.
        let pieces = p.cut_pieces();
        (l + pieces.iter().map(|(c, closed)| Path::new(p.style, c.clone(), *closed).length()).sum::<f64>(), n + pieces.len())
    })
}

/// Bir parçanın markalama boyu (mm).
pub fn marking(shape: &Shape, ops: &[Op]) -> f64 {
    shape.paths().filter(|p| ops.get(p.style) == Some(&Op::Mark)).map(Path::length).sum()
}

impl Job {
    /// `12 dk 30 sn`, `2 sa 05 dk`
    fn clock(&self, seconds: f64) -> String {
        let s = seconds.round().max(1.0) as u64;
        let l = |tr, en, de| self.lang.of(tr, en, de);
        match s {
            0..60 => format!("{s} {}", l("sn", "s", "s")),
            60..3600 => format!("{} {} {:02} {}", s / 60, l("dk", "min", "min"), s % 60, l("sn", "s", "s")),
            _ => format!("{} {} {:02} {}", s / 3600, l("sa", "h", "h"), s % 3600 / 60, l("dk", "min", "min")),
        }
    }
    /// Kesim hızı, sürenin yanında okunacak biçimde: `3 m/dk`.
    fn rate(&self, p: &Pace) -> String {
        let v = p.cut / 1000.0;
        format!("{} {}", self.n(v, if v.fract() < 0.05 { 0 } else { 1 }), self.lang.of("m/dk", "m/min", "m/min"))
    }
    pub fn material(&self) -> String {
        [&self.material, &self.grade].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ")
    }
    fn mass(&self, area: f64) -> Option<f64> {
        mass(area, self.thickness, self.density)
    }
    pub(crate) fn n(&self, v: f64, digits: u8) -> String {
        number(v, digits, self.lang)
    }
    fn percent(&self, v: f64) -> String {
        self.lang.percent(&self.n(v * 100.0, 1))
    }
    fn meters(&self, mm: f64) -> String {
        format!("{} m", self.n(mm / 1000.0, 2))
    }
    fn title(&self, kind: &str, number: &str, page: usize, pages: usize) -> Title {
        Title {
            owner: self.brand.company.clone(),
            number: number.into(),
            date: self.date.clone(),
            sheet: page.to_string(),
            sheets: pages.to_string(),
            title: self.project.clone(),
            approved_by: self.approved_by.clone(),
            drawn_by: self.drawn_by.clone(),
            kind: kind.into(),
            language: self.lang.code().into(),
            ..Default::default()
        }
    }
}

// ---------------------------------------------------------------- plaka görüntüsü

/// Plakanın gerçek sınırı: düzensiz artıkta dış hattı, değilse dikdörtgen.
pub(crate) fn outline(s: &SheetOut) -> Vec<Point> {
    if s.outline.len() > 2 { s.outline.clone() } else { vec![[0.0, 0.0], [s.width, 0.0], [s.width, s.height], [0.0, s.height]] }
}

/// Çokgenin içini 45 derecelik çizgilerle tarar.
fn hatch(page: &mut Page, ring: &[Point], gap: f64, line: crate::page::Pen) {
    let across = |p: Point| p[0] + p[1];
    let b = bounds(ring.iter().map(|p| [across(*p), 0.0]));
    let mut c = (b[0] / gap).ceil() * gap;
    while c < b[2] {
        let mut hits: Vec<Point> = (0..ring.len())
            .filter_map(|i| {
                let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                let (u, v) = (across(p) - c, across(q) - c);
                ((u > 0.0) != (v > 0.0)).then(|| [p[0] + (q[0] - p[0]) * u / (u - v), p[1] + (q[1] - p[1]) * u / (u - v)])
            })
            .collect();
        hits.sort_by(|p, q| p[0].total_cmp(&q[0]));
        hits.as_chunks::<2>().0.iter().for_each(|w| page.line(w[0], w[1], line));
        c += gap;
    }
}

struct Look {
    line: f64,
    fill: bool,
    /// Parça numarasının en büyük boyu; 0 ise yazılmaz.
    numbers: f64,
    /// Kesim çizgileri kırmızı (1:1 çıktıda katman rengi), değilse siyah.
    plain: bool,
}

fn picture(page: &mut Page, sheet: &SheetOut, to: &Affine, look: &Look) {
    let k = to.m[0][0].abs();
    let ring: Vec<Point> = outline(sheet).into_iter().map(|p| to.apply(p)).collect();
    if look.fill {
        page.poly(&ring, true, Some(WHITE), None);
        for item in &sheet.items {
            let place = Affine::placement(&item.at).then(*to);
            let curves = std::iter::once(&item.shape.outer).chain(&item.shape.holes).map(|c| (c.curve.transformed(&place), true)).collect();
            page.path(curves, Some([233, 238, 245]), None);
        }
    }
    for d in &sheet.defects {
        let ring: Vec<Point> = d.iter().map(|p| to.apply(*p)).collect();
        if ring.len() > 2 {
            hatch(page, &ring, 1.6, pen(0.13).color([190, 60, 40]));
            page.poly(&ring, true, None, Some(pen(0.18).color([190, 60, 40])));
        }
    }
    // Bölgenin yalnız plakada kalan kısmı; adı en üst köşesinin yanında, bölgenin içine doğru.
    let whole = outline(sheet);
    for (grade, ring) in sheet.zones.iter().flat_map(|(g, z)| common(&whole, z).into_iter().map(move |r| (g, r))) {
        let ring: Vec<Point> = ring.iter().map(|p| to.apply(*p)).collect();
        page.poly(&ring, true, None, Some(pen(0.18).color([150, 90, 160]).dash(&[1.6, 0.8])));
        let b = bounds(ring.iter().copied());
        let top = ring.iter().copied().fold([0.0, f64::MAX], |t, p| if p[1] < t[1] { p } else { t });
        let name = |x: f64| Text::new(x, b[1] + 4.6, 2.8, format!("K{grade}")).bold(true).color([150, 90, 160]);
        page.text(if top[0] * 2.0 > b[0] + b[2] { name(top[0] - 1.0).right() } else { name(top[0] + 1.0) });
    }
    if let Some([step, first]) = sheet.weave.filter(|_| look.fill) {
        for axis in 0..2 {
            let (long, across) = ([sheet.width, sheet.height][axis], [sheet.width, sheet.height][1 - axis]);
            if step[axis] * k < 0.8 {
                continue;
            }
            let mut v = first[axis].rem_euclid(step[axis]);
            while v < long {
                let end = |c: f64| to.apply(if axis == 0 { [v, c] } else { [c, v] });
                page.line(end(0.0), end(across), pen(0.09).color([150, 170, 205]));
                v += step[axis];
            }
        }
    }
    for item in &sheet.items {
        for piece in pieces(item, &Options::default(), [0.0, 0.0]) {
            let line = match (piece.op, look.plain) {
                (Op::Ignore, _) => continue,
                (op, true) => op_pen(op, look.line, look.line * 0.75),
                (op, false) => pen(look.line).color(hex(&layer(op).color).unwrap_or(BLACK)),
            };
            page.path(vec![(piece.curve.transformed(to), piece.closed)], None, Some(line));
        }
    }
    if look.numbers > 0.0 {
        for item in sheet.items.iter().filter(|i| i.bands != [false; 4]) {
            bands(page, item.shape.size, item.bands, &Affine::placement(&item.at).then(*to), 0.7);
        }
        slices(page, sheet, to);
        for item in &sheet.items {
            let (at, room) = item.shape.label();
            let label = (item.row + 1).to_string();
            let size = (room * k * 1.1).min(look.numbers).min(room * k * 1.9 / width(&label, 1.0, true));
            if size >= 0.9 {
                let q = Affine::placement(&item.at).then(*to).apply(at);
                page.text(Text::new(q[0], q[1] + size * 0.35, size, label).bold(true).center().color([30, 40, 60]));
            }
        }
    }
}

/// Testere kesimleri ve sıraları: ilk kesimler kalın, sonrakiler ince; numara kesimin başındadır.
fn slices(page: &mut Page, sheet: &SheetOut, to: &Affine) {
    let color = [20, 90, 190];
    for s in &sheet.cuts {
        let thick = if s.stage <= 1 { 0.3 } else { 0.15 };
        page.line(to.apply(s.a), to.apply(s.b), pen(thick).color(color).dash(&[2.4, 0.8]));
    }
    let mut taken: Vec<Point> = vec![];
    // Tıraş kesimleri kenarın üstündedir; numaraları yalnız kesim sırası listesinde yazar.
    for (i, s) in sheet.cuts.iter().enumerate().filter(|c| c.1.stage > 0) {
        let (a, b) = (to.apply(s.a), to.apply(s.b));
        let d = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let name = (i + 1).to_string();
        let (size, room) = (2.0, width(&name, 2.0, true) + 0.8);
        // Üst üste binen numara, kesim boyunca kaydırılır; yer yoksa yazılmaz.
        let at = (0..12).map(|n| (2.0 + 3.0 * f64::from(n)).min(d / 2.0)).map(|t| [a[0] + (b[0] - a[0]) * t / d, a[1] + (b[1] - a[1]) * t / d]);
        let mut at = at.filter(|p| taken.iter().all(|q| (q[0] - p[0]).abs() > room || (q[1] - p[1]).abs() > size + 0.6));
        if let Some(p) = at.next().filter(|_| d > room) {
            page.rect(p[0] - room / 2.0, p[1] - size * 0.65, room, size * 1.3, Some(WHITE), None);
            page.text(Text::new(p[0], p[1] + size * 0.35, size, name).bold(true).center().color(color));
            taken.push(p);
        }
    }
}

/// Makine sıfırı: sol alt köşede dolu çeyrekli daire.
fn origin(page: &mut Page, at: Point) {
    let r = 1.7;
    page.circle(at, r, Some(WHITE), Some(pen(0.25)));
    for s in [r, -r] {
        let k = s * std::f64::consts::FRAC_1_SQRT_2;
        page.poly(&[at, [at[0] + s, at[1]], [at[0] + k, at[1] - k], [at[0], at[1] - s]], true, Some(BLACK), None);
    }
}

/// Yalnız plaka: PNG görüntüsü için, kenarda küçük boşlukla.
pub fn image(sheet: &SheetOut) -> Page {
    whole(sheet, &Look { line: 0.25, fill: true, numbers: 3.4, plain: true })
}

/// Atölye ekranı için: telefonda da okunsun diye çizgi kalın, numara büyük.
pub fn board(sheet: &SheetOut) -> Page {
    whole(sheet, &Look { line: 0.5, fill: true, numbers: 8.0, plain: true })
}

fn whole(sheet: &SheetOut, look: &Look) -> Page {
    let long = sheet.width.max(sheet.height).max(1.0);
    // 300 mm'lik bir resme küçültülür: çizgi kalınlığı plaka ölçüsünden bağımsız kalır.
    let k = 300.0 / long;
    let pad = 4.0;
    let mut p = Page::new(sheet.width * k + 2.0 * pad, sheet.height * k + 2.0 * pad);
    let to = Affine { m: [[k, 0.0], [0.0, -k]], t: [pad, pad + sheet.height * k] };
    picture(&mut p, sheet, &to, look);
    let ring: Vec<Point> = outline(sheet).into_iter().map(|q| to.apply(q)).collect();
    p.poly(&ring, true, None, Some(pen(0.5)));
    p
}

/// Gerçek ölçüde (1:1), çerçevesiz; plotter ve baskı için.
pub fn full_size(sheet: &SheetOut) -> Page {
    let mut p = Page::new(sheet.width, sheet.height);
    let to = Affine { m: [[1.0, 0.0], [0.0, -1.0]], t: [0.0, sheet.height] };
    picture(&mut p, sheet, &to, &Look { line: 0.1, fill: false, numbers: 0.0, plain: false });
    if sheet.outline.len() > 2 {
        let ring: Vec<Point> = sheet.outline.iter().map(|q| to.apply(*q)).collect();
        p.poly(&ring, true, None, Some(pen(0.1).color([128; 3])));
    }
    p
}

// ---------------------------------------------------------------- yerleşim föyü

/// Alt alta "ad … değer" satırları; boş değerler atlanır. Bittiği yeri döndürür.
fn facts(p: &mut Page, [x, y]: Point, w: f64, all: &[(&str, String)]) -> f64 {
    let mut at = y;
    for (name, value) in all.iter().filter(|f| !f.1.is_empty()) {
        let label = width(name, 2.4, false).min(w * 0.55);
        p.text(Text::new(x, at + 3.3, 2.4, name).color(GRAY).within(w * 0.55));
        p.text(Text::new(x + w, at + 3.3, 2.8, value).bold(true).right().within(w - label - 2.0));
        p.line([x, at + 4.7], [x + w, at + 4.7], pen(0.1).color([200; 3]));
        at += 4.9;
    }
    at
}

/// Plakadaki parçalar: numara, ad, adet. Sığmayanların sayısı son satırda yazar.
fn counts(p: &mut Page, [x, y, x1, y1]: [f64; 4], sheet: &SheetOut, rows: &[Row], lang: Lang) {
    let l = |tr, en, de| lang.of(tr, en, de);
    let mut all: Vec<(usize, usize)> = Vec::new();
    for i in &sheet.items {
        match all.iter_mut().find(|c| c.0 == i.row) {
            Some(c) => c.1 += 1,
            None => all.push((i.row, 1)),
        }
    }
    all.sort_unstable();
    p.text(Text::new(x + 5.0, y + 3.3, 2.4, l("No", "No.", "Nr.")).color(GRAY).right());
    p.text(Text::new(x + 7.0, y + 3.3, 2.4, l("Parça", "Part", "Teil")).color(GRAY));
    p.text(Text::new(x1, y + 3.3, 2.4, l("Adet", "Qty", "Menge")).color(GRAY).right());
    p.line([x, y + 4.6], [x1, y + 4.6], pen(0.25));
    let room = ((y1 - y - 5.0) / 4.4).max(0.0) as usize;
    let shown = if all.len() > room { room.saturating_sub(1) } else { all.len() };
    for (j, (row, n)) in all.iter().take(shown).enumerate() {
        let at = y + 8.4 + j as f64 * 4.4;
        let r = &rows[*row];
        let name = if r.code.is_empty() || r.code == r.name { r.name.to_owned() } else { format!("{} · {}", r.code, r.name) };
        p.text(Text::new(x + 5.0, at, 2.7, (row + 1).to_string()).bold(true).right());
        p.text(Text::new(x + 7.0, at, 2.7, fit(&name, 2.7, false, x1 - x - 17.0)));
        p.text(Text::new(x1, at, 2.7, n.to_string()).bold(true).right());
    }
    if all.len() > shown {
        let more = format!("+{} {}", all.len() - shown, l("çeşit daha, bkz. kesim listesi", "more, see cut list", "weitere, siehe Schnittliste"));
        p.text(Text::new(x + 7.0, y + 8.4 + shown as f64 * 4.4, 2.4, more).color(GRAY).within(x1 - x - 7.0));
    }
}

/// Parçaların kapladığı dikdörtgenin alanı.
fn used_box(sheet: &SheetOut) -> f64 {
    let b = bounds(sheet.items.iter().flat_map(|i| {
        let b = i.shape.outer.transformed(&Affine::placement(&i.at)).bounds();
        [[b[0], b[1]], [b[2], b[3]]]
    }));
    if sheet.items.is_empty() { 0.0 } else { (b[2] - b[0]) * (b[3] - b[1]) }
}

/// Plakanın kodu: program no varsa o, yoksa iş adı ve plaka sırası.
fn plate_id(job: &Job, sheet: &SheetOut, i: usize) -> String {
    match (sheet.number.is_empty(), job.number.is_empty()) {
        (false, _) => sheet.number.clone(),
        (true, false) => format!("{}/{}", job.number, i + 1),
        (true, true) => format!("{}/{}", job.project, i + 1),
    }
}

/// Aynı ölçüde, aynı parçaları aynı yere koyan plakalar tek programla kesilir.
pub fn program(sheet: &SheetOut) -> Vec<[i64; 5]> {
    let r = |v: f64| (v * 100.0).round() as i64;
    let mut all: Vec<_> = sheet
        .items
        .iter()
        .map(|i| {
            let at = &i.at;
            let turn = r(at.rotation_radians.to_degrees().rem_euclid(360.0)) % 36_000;
            [i.row as i64, r(at.translation[0]), r(at.translation[1]), turn, at.mirrored as i64]
        })
        .collect();
    all.sort_unstable();
    all.push([-1, r(sheet.width), r(sheet.height), 0, 0]);
    all
}

/// Her plakaya bir föy.
pub fn nest(sheets: &[SheetOut], rows: &[Row], job: &Job) -> Vec<Page> {
    let l = |tr, en, de| job.lang.of(tr, en, de);
    let programs: Vec<_> = sheets.iter().map(program).collect();
    let portrait = job.portrait && job.paper.small();
    let mut out = Vec::new();
    for (i, whole_sheet) in sheets.iter().enumerate() {
        let mut frame = Frame::new(job.paper, portrait, false, job.lang);
        let inner = frame.inner;
        let mut marker = None;
        if job.roll && whole_sheet.outline.len() < 3 {
            let end = end(whole_sheet) + whole_sheet.tail;
            marker = (!whole_sheet.items.is_empty() && end < whole_sheet.width).then(|| SheetOut { width: end, ..whole_sheet.clone() });
        }
        let sheet = marker.as_ref().unwrap_or(whole_sheet);
        let ring = outline(sheet);
        let whole = area(&ring).abs();
        let net: f64 = sheet.items.iter().map(|x| x.shape.area).sum();
        let lengths: Vec<f64> = sheet.cuts.iter().map(crate::Slice::length).collect();
        let done = sheet.work.unwrap_or_else(|| job.pace.unwrap_or_default().sheet(&sheet.items, &lengths));
        let Work { cut, mark, pierces, .. } = done;
        let kg = |a: f64| job.mass(a).map_or_else(String::new, |m| format!("{} kg", job.n(m, 2)));
        let same = programs.iter().filter(|x| **x == programs[i]).count().max(sheet.times);
        let plates: usize = sheets.iter().map(|s| s.times.max(1)).sum();
        let work = [(cut, l("kesme", "cutting", "Schneiden")), (mark, l("markalama", "marking", "Markieren"))];
        let work = work.iter().filter(|w| w.0 > 0.0).map(|w| w.1).collect::<Vec<_>>().join(", ");
        let time = job.pace.map(|p| (p, p.seconds(&done)));
        let time_name = time.map_or_else(String::new, |(p, _)| format!("{}, {}", l("Tahmini süre", "Estimated time", "Geschätzte Zeit"), job.rate(&p)));
        let id = plate_id(job, sheet, i);

        // Bilgi bölmesi: yatayda sağda, dikeyde antetin üstünde.
        let panel_width = if portrait { inner[2] - inner[0] } else { 64.0 + if !job.paper.compact() { 16.0 } else { 0.0 } };
        let block = inner[3] - BLOCK[1];
        let panel = if portrait { [inner[0], block - 72.0, inner[2], block] } else { [inner[2] - panel_width, inner[1], inner[2], block] };
        let free = if portrait { [inner[0], inner[1], inner[2], panel[1]] } else { [inner[0], inner[1], panel[0], block] };
        let area = [free[0] + 11.0, free[1] + 11.0, free[2] - 5.0, free[3] - 5.0];
        let k = best_scale([sheet.width, sheet.height], [area[2] - area[0], area[3] - area[1]]);
        let (w, h) = (sheet.width * k, sheet.height * k);
        let at = [area[0] + (area[2] - area[0] - w) / 2.0, area[1] + (area[3] - area[1] - h) / 2.0 + h];
        let view = View { scale: k, origin: at, size: [sheet.width, sheet.height] };
        let to = view.affine();
        let facts_list = [
            (l("Program no", "Program no.", "Programm-Nr."), if sheet.number.is_empty() { job.number.clone() } else { sheet.number.clone() }),
            (
                l("Plaka", "Sheet", "Platte"),
                if sheet.times > 1 {
                    format!("{} / {plates}", sheet.name)
                } else {
                    format!("{} / {plates}", if plates > sheets.len() { sheet.name.clone() } else { (i + 1).to_string() })
                },
            ),
            (l("Plaka ölçüsü", "Sheet size", "Plattenmaß"), format!("{} × {}", job.n(whole_sheet.width, 1), job.n(sheet.height, 1))),
            (l("Kullanılan boy", "Length used", "Verbrauchte Länge"), if marker.is_some() { job.meters(sheet.width) } else { String::new() }),
            (l("Malzeme", "Material", "Material"), job.material()),
            (l("Kalınlık", "Thickness", "Dicke"), if job.thickness > 0.0 { format!("{} mm", job.n(job.thickness, 2)) } else { String::new() }),
            (if sheet.remnant { l("Artık kimliği", "Remnant ID", "Rest-Nr.") } else { l("Plaka kimliği", "Sheet ID", "Platten-Nr.") }, sheet.code.clone()),
            (l("Döküm no", "Heat no.", "Schmelze Nr."), sheet.heat.clone()),
            (l("Makine", "Machine", "Maschine"), [job.machine.as_str(), &work].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ")),
            (l("Parça", "Parts", "Teile"), sheet.items.len().to_string()),
            (l("Verim", "Utilisation", "Ausnutzung"), job.percent(net / whole.max(1.0))),
            (l("Verim, dolu dikdörtgende", "Utilisation, used rectangle", "Ausnutzung, belegtes Rechteck"), job.percent(net / used_box(sheet).max(1.0))),
            (l("Kesim boyu", "Cut length", "Schnittlänge"), job.meters(cut)),
            (if sheet.cuts.is_empty() { l("Delme", "Pierces", "Einstiche") } else { l("Kesim sayısı", "Cuts", "Schnitte") }, pierces.to_string()),
            (&time_name, time.map_or_else(String::new, |(_, s)| job.clock(s))),
            (l("Tekrar", "Repeats", "Wiederholungen"), if same > 1 { format!("{same}×") } else { String::new() }),
            (l("Parça ağırlığı", "Parts weight", "Teilegewicht"), kg(net)),
            (l("Plaka ağırlığı", "Sheet weight", "Plattengewicht"), kg(whole)),
            (l("Ölçek", "Scale", "Maßstab"), ratio(k)),
        ];

        let p = &mut frame.page;
        picture(p, sheet, &to, &Look { line: 0.18, fill: true, numbers: 3.4, plain: true });
        let ring: Vec<Point> = ring.into_iter().map(|q| to.apply(q)).collect();
        p.poly(&ring, true, None, Some(pen(0.5)));
        if sheet.outline.len() > 2 {
            let b = view.bounds();
            p.rect(b[0], b[1], w, h, None, Some(pen(0.13).dash(&[2.0, 1.0])));
        }
        simple(p, &view, DimKind::Top, 5.0, 3.0, job.lang);
        simple(p, &view, DimKind::Left, 5.0, 3.0, job.lang);
        origin(p, at);

        let code = qr(&id).ok();
        let (left, right) = (panel[0] + 3.0, panel[2] - 3.0);
        if portrait {
            p.line([panel[0], panel[1]], [panel[2], panel[1]], pen(0.35));
            let middle = panel[0] + 62.0;
            facts(p, [left, panel[1] + 1.5], middle - left - 3.0, &facts_list[..15]);
            p.line([middle, panel[1]], [middle, panel[3]], pen(0.18));
            counts(p, [middle + 2.0, panel[1] + 1.5, right - 30.0, panel[3] - 1.0], sheet, rows, job.lang);
            let end = facts(p, [right - 26.0, panel[1] + 1.5], 26.0, &facts_list[15..]);
            stamp(p, code.as_ref(), &id, [right - 26.0, end + 5.0, 26.0]);
        } else {
            p.line([panel[0], panel[1]], [panel[0], panel[3]], pen(0.35));
            let y = facts(p, [left, panel[1] + 1.5], right - left, &facts_list);
            counts(p, [left, y + 3.0, right, panel[3] - 1.0], sheet, rows, job.lang);
            // Antetin solu: kod ve atölyede elle doldurulan alanlar.
            stamp(p, code.as_ref(), &id, [inner[0] + 3.0, block + 4.0, 26.0]);
            let x = inner[0] + 34.0;
            let w = inner[2] - BLOCK[0] - x;
            if w > 30.0 {
                for (j, name) in
                    [l("Operatör", "Operator", "Bediener"), l("Başlama", "Start", "Beginn"), l("Bitiş", "End", "Ende"), l("Kontrol", "Inspection", "Prüfung")]
                        .into_iter()
                        .enumerate()
                {
                    cell(p, [x, block + 10.0 * j as f64, w, 10.0], name, "", 3.0);
                }
            }
            p.line([inner[0], block], [inner[2] - BLOCK[0], block], pen(0.35));
        }
        let title = job.title(l("Yerleşim föyü", "Nesting sheet", "Nestingblatt"), &id, i + 1, sheets.len());
        frame.title(&title, &job.brand);
        out.push(frame.page);
    }
    out
}

/// Testere kesimleri, kesim sırasıyla: hangi kademe, hangi yönde, nerede, ne boyda.
pub fn slice_table(sheets: &[SheetOut], job: &Job) -> Table {
    let l = |tr: &'static str, en: &'static str, de: &'static str| job.lang.of(tr, en, de);
    let c = |tr, en, de, kind| Column::new(l(tr, en, de), kind);
    let columns = vec![
        c("Plaka", "Sheet", "Platte", Kind::Text),
        c("Sıra", "Order", "Folge", Kind::Integer),
        c("Kademe", "Stage", "Stufe", Kind::Text),
        c("Yön", "Direction", "Richtung", Kind::Text),
        c("Konum (mm)", "Position (mm)", "Position (mm)", Kind::Number(2)),
        c("Kesim boyu (mm)", "Cut length (mm)", "Schnittlänge (mm)", Kind::Number(1)),
    ];
    let mut rows = vec![];
    for s in sheets {
        let name = if s.number.is_empty() { s.name.clone() } else { s.number.clone() };
        let name = if s.times > 1 { format!("{name} ({}×)", s.times) } else { name };
        for (i, k) in s.cuts.iter().enumerate() {
            let across = (k.a[0] - k.b[0]).abs() < (k.a[1] - k.b[1]).abs();
            rows.push(vec![
                name.as_str().into(),
                (i + 1).into(),
                if k.stage == 0 { l("tıraş", "trim", "Besäumen").into() } else { k.stage.to_string().into() },
                if across { l("enine", "crosswise", "quer") } else { l("boyuna", "lengthwise", "längs") }.into(),
                ((if across { k.a[0] } else { k.a[1] } * 100.0).round() / 100.0).into(),
                ((k.length() * 10.0).round() / 10.0).into(),
            ]);
        }
    }
    Table { title: l("Kesim sırası", "Cutting order", "Schnittfolge").into(), columns, rows }
}

/// Yerleşimin x yönünde vardığı yer.
fn end(s: &SheetOut) -> f64 {
    s.items.iter().map(|x| x.shape.outer.transformed(&Affine::placement(&x.at)).bounds()[2]).fold(0.0, f64::max)
}

/// Çubuğun yeniden kullanılabilecek ucu.
fn rest(s: &SheetOut) -> f64 {
    (s.width - end(s) - s.tail).max(0.0)
}

/// Çubuk planı: her satır aynı kesilen çubuklar, parça boyları ve kalan uç.
pub fn bars(sheets: &[SheetOut], rows: &[Row], job: &Job) -> Vec<Page> {
    let l = |tr, en, de| job.lang.of(tr, en, de);
    let longest = sheets.iter().map(|s| s.width).fold(1.0, f64::max);
    let total: usize = sheets.iter().map(|s| s.times.max(1)).sum();
    const ROW: f64 = 17.0;
    let mut out: Vec<Page> = vec![];
    let probe = Frame::new(job.paper, false, false, job.lang);
    let per = (((probe.inner[3] - BLOCK[1] - probe.inner[1] - 10.0) / ROW) as usize).max(1);
    let pages = sheets.len().div_ceil(per).max(1);
    for (n, chunk) in sheets.chunks(per).enumerate() {
        let mut frame = Frame::new(job.paper, false, false, job.lang);
        let inner = frame.inner;
        let p = &mut frame.page;
        let (x0, x1) = (inner[0] + 40.0, inner[2] - 6.0);
        let k = (x1 - x0) / longest;
        let mut y = inner[1] + 8.0;
        for s in chunk {
            let name = if s.number.is_empty() { s.name.clone() } else { s.number.clone() };
            let head = if s.times > 1 { format!("{}×", s.times) } else { "1×".into() };
            p.text(Text::new(inner[0] + 3.0, y + 5.2, 4.4, head).bold(true));
            p.text(Text::new(inner[0] + 15.0, y + 2.6, 2.4, l("Çubuk", "Bar", "Stange")).color(GRAY));
            p.text(Text::new(inner[0] + 15.0, y + 6.0, 2.9, name).bold(true).within(23.0));
            p.text(
                Text::new(
                    inner[0] + 3.0,
                    y + 9.6,
                    2.5,
                    [format!("{} mm", job.n(s.width, 1)), s.code.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                )
                .color(GRAY)
                .within(36.0),
            );
            let tall = 7.0;
            p.rect(x0, y, s.width * k, tall, Some([246, 246, 246]), Some(pen(0.18).color(GRAY)));
            let mut items: Vec<([f64; 4], usize)> = s.items.iter().map(|i| (i.shape.outer.transformed(&Affine::placement(&i.at)).bounds(), i.row)).collect();
            items.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
            for (b, row) in items {
                let (a, w) = (x0 + b[0] * k, (b[2] - b[0]) * k);
                p.rect(a, y, w, tall, Some([233, 238, 245]), Some(pen(0.25)));
                p.text(Text::new(a + w / 2.0, y + 3.3, 2.9, (row + 1).to_string()).bold(true).center().within(w - 0.6));
                p.text(Text::new(a + w / 2.0, y + 6.2, 2.3, job.n(b[2] - b[0], 1)).center().within(w - 0.6));
            }
            let rest = rest(s);
            if rest * k > 9.0 {
                p.text(
                    Text::new(x0 + (s.width - rest / 2.0) * k, y + 4.4, 2.3, format!("{} {}", l("kalan", "left", "Rest"), job.n(rest, 1)))
                        .center()
                        .color(GRAY)
                        .within(rest * k - 1.0),
                );
            }
            // Numaraların karşılığı.
            let mut names: Vec<usize> = s.items.iter().map(|i| i.row).collect();
            names.sort_unstable();
            names.dedup();
            let names = names
                .iter()
                .map(|r| format!("{} {}", r + 1, if rows[*r].code.is_empty() { rows[*r].name } else { rows[*r].code }))
                .collect::<Vec<_>>()
                .join("   ");
            p.text(Text::new(x0, y + 10.6, 2.5, names).within(x1 - x0));
            y += ROW;
            p.line([inner[0], y - 3.0], [inner[2], y - 3.0], pen(0.1).color([200; 3]));
        }
        let net: f64 = sheets.iter().map(|s| s.items.iter().map(|i| i.shape.size[0].max(i.shape.size[1])).sum::<f64>() * s.times.max(1) as f64).sum();
        let whole: f64 = sheets.iter().map(|s| s.width * s.times.max(1) as f64).sum();
        let spare = sheets.iter().map(rest).fold(0.0, f64::max);
        let block = inner[3] - BLOCK[1];
        let all = [
            (l("Çubuk", "Bars", "Stangen"), total.to_string()),
            (l("Toplam boy", "Total length", "Gesamtlänge"), job.meters(whole)),
            (l("Parça boyu", "Parts length", "Teilelänge"), job.meters(net)),
            (l("Verim", "Utilisation", "Ausnutzung"), job.percent(net / whole.max(1.0))),
            (
                l("Verim, en uzun kalan hariç", "Utilisation, longest leftover excluded", "Ausnutzung ohne längsten Rest"),
                job.percent(net / (whole - spare).max(1.0)),
            ),
            (l("Malzeme", "Material", "Material"), job.material()),
        ];
        facts(p, [inner[0] + 3.0, block + 6.0], (inner[2] - BLOCK[0] - inner[0] - 8.0).min(90.0), &all);
        p.line([inner[0], block], [inner[2] - BLOCK[0], block], pen(0.35));
        let title = job.title(
            l("Çubuk kesim planı", "Bar cutting plan", "Schnittplan für Stangen"),
            if job.number.is_empty() { &job.project } else { &job.number },
            n + 1,
            pages,
        );
        frame.title(&title, &job.brand);
        out.push(frame.page);
    }
    out
}

/// QR ve altında okunur hâli: `[x, y, kenar]`.
fn stamp(p: &mut Page, code: Option<&Matrix>, text: &str, [x, y, side]: [f64; 3]) {
    if let Some(m) = code {
        m.draw(p, x, y, [side, side]);
    }
    p.text(Text::new(x + side / 2.0, y + side + 3.6, 2.6, text).center().within(side + 4.0));
}

// ---------------------------------------------------------------- listeler

/// Kesim listesinin tablosu; `thumbs` çizilirken ilk sütun küçük resme ayrılır.
pub fn cut_table(rows: &[Row], job: &Job) -> Table {
    let l = |tr: &'static str, en: &'static str, de: &'static str| job.lang.of(tr, en, de);
    let c = |tr, en, de, kind| Column::new(l(tr, en, de), kind);
    // Satırlarda bir parçanın, toplamda istenen adedin değeri.
    let wanted = l("İstenen", "Wanted", "Soll");
    let columns = vec![
        c("No", "No.", "Nr.", Kind::Integer),
        c("Parça no", "Part number", "Teilenummer", Kind::Text),
        c("Rev.", "Rev.", "Rev.", Kind::Text),
        c("Ad", "Name", "Name", Kind::Text),
        c("Müşteri", "Customer", "Kunde", Kind::Text),
        c("İş emri", "Work order", "Arbeitsauftrag", Kind::Text),
        c("Termin", "Due", "Termin", Kind::Date),
        c("İstenen", "Wanted", "Soll", Kind::Integer).sum(),
        c("Yerleşen", "Nested", "Gelegt", Kind::Integer).sum(),
        c("Kalan", "Left", "Offen", Kind::Integer).sum(),
        c("En (mm)", "Width (mm)", "Breite (mm)", Kind::Number(2)),
        c("Boy (mm)", "Height (mm)", "Höhe (mm)", Kind::Number(2)),
        c("Net en (mm)", "Finished width (mm)", "Fertigbreite (mm)", Kind::Number(2)),
        c("Net boy (mm)", "Finished height (mm)", "Fertighöhe (mm)", Kind::Number(2)),
        c("Kenar bandı", "Edge band", "Kantenband", Kind::Text),
        c("Yüz", "Faces", "Seiten", Kind::Text),
        c("Ağırlık (kg)", "Weight (kg)", "Gewicht (kg)", Kind::Number(3)).sum_by(wanted),
        c("Kesim (m)", "Cut (m)", "Schnitt (m)", Kind::Number(3)).sum_by(wanted),
        c("Delme", "Pierces", "Einstiche", Kind::Integer).sum_by(wanted),
        c("Tahmini süre (dk)", "Est. time (min)", "Gesch. Zeit (min)", Kind::Number(2)).sum_by(wanted),
        c("Sonraki işlem", "Next operation", "Nächster Arbeitsgang", Kind::Text),
    ];
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let rows = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let (cut, pierces) = cutting(r.shape, r.ops);
            vec![
                (i + 1).into(),
                r.code.into(),
                r.revision.into(),
                r.name.into(),
                r.customer.into(),
                r.order.into(),
                r.due.into(),
                r.wanted.into(),
                r.placed.into(),
                r.wanted.saturating_sub(r.placed).into(),
                round(r.shape.size[0]).into(),
                round(r.shape.size[1]).into(),
                r.net.map(|n| round(n[0])).into(),
                r.net.map(|n| round(n[1])).into(),
                r.band_text(job.lang).into(),
                r.faces.iter().filter(|f| !f.is_empty()).copied().collect::<Vec<_>>().join(" / ").into(),
                job.mass(r.shape.area).map(round).into(),
                (!job.sawn).then(|| round(cut / 1000.0)).into(),
                (!job.sawn).then_some(pierces).into(),
                job.pace.filter(|_| !job.sawn).map(|p| round(p.seconds(&p.part(r.shape, r.ops)) / 60.0)).into(),
                Cell::from(r.next_op),
            ]
        })
        .collect();
    Table { title: l("Kesim listesi", "Cut list", "Schnittliste").into(), columns, rows }.without_empty()
}

pub fn cut_list(rows: &[Row], job: &Job) -> Vec<Page> {
    let table = cut_table(rows, job);
    table_pages(
        &table,
        job,
        Some((13.0, &|p: &mut Page, i: usize, at: [f64; 4]| {
            let to = thumbnail(p, rows[i].shape, rows[i].ops, at, 0.13);
            bands(p, rows[i].shape.size, rows[i].banded(), &to, 0.6);
        })),
    )
}

type Picture<'a> = (f64, &'a dyn Fn(&mut Page, usize, [f64; 4]));

/// Listelerdeki en küçük yazı: 7 punto.
const SMALL: f64 = 2.5;

/// Her tablo için ortak liste sayfası: firma başlığı, iş bilgisi, sayfalara bölünen tablo.
/// `picture`: ilk sütundan sonra çizilecek küçük resmin satır yüksekliği ve çizimi.
pub fn table_pages(table: &Table, job: &Job, picture: Option<Picture>) -> Vec<Page> {
    let l = |tr, en, de| job.lang.of(tr, en, de);
    let [long, short] = job.paper.size();
    let [pw, ph] = if job.portrait { [short, long] } else { [long, short] };
    let (x0, x1, top, bottom) = (15.0, pw - 10.0, 10.0, ph - 12.0);
    let accent = job.brand.accent.unwrap_or(BLACK);
    let number_kind = |c: usize| matches!(table.columns[c].kind, Kind::Integer | Kind::Number(_));

    // Sütun genişliği içeriğe göre; sığmazsa önce yazı küçülür, sonra yazı sütunları daralıp
    // satır kırar.
    let texts: Vec<Vec<String>> = (0..table.rows.len()).map(|r| (0..table.columns.len()).map(|c| table.show(r, c, job.lang)).collect()).collect();
    let measure = |body: f64, by_word: bool| -> Vec<f64> {
        let wide = |s: &str| if by_word { s.split(' ').map(|w| width(w, body, false)).fold(0.0, f64::max) } else { width(s, body, false) };
        (0..table.columns.len())
            .map(|c| {
                let head = table.columns[c].name.split(' ').map(|w| width(w, SMALL, true)).fold(0.0, f64::max);
                let total = table.total(c).map_or(0.0, |v| width(&job.n(v, 3), body, true));
                texts.iter().map(|r| wide(&r[c])).fold(head.max(total), f64::max) + body
            })
            .collect()
    };
    // Sığan en büyük yazı; hiçbiri 7 puntodan (2,47 mm) küçük değildir.
    let (mut body, mut thumb, mut widths) = (0.0, 0.0, vec![]);
    for (size, side) in [(3.2, 20.0), (2.8, 20.0), (SMALL, 16.0)] {
        (body, thumb, widths) = (size, if picture.is_some() { side } else { 0.0 }, measure(size, false));
        if widths.iter().sum::<f64>() <= x1 - x0 - thumb {
            break;
        }
    }
    let room = x1 - x0 - thumb;
    let total: f64 = widths.iter().sum();
    let tight = total > room;
    if total > room {
        let flexible = |c: usize| table.columns[c].kind == Kind::Text;
        let fixed: f64 = (0..widths.len()).filter(|c| !flexible(*c)).map(|c| widths[c]).sum();
        // Her sütuna önce en uzun sözcüğü kadar yer; kalan, isteyenlere eşit dağılır. Sözcükler
        // de sığmıyorsa en geniş sütundan başlayarak ortak bir üst sınıra kırpılır.
        let mut left = (room - fixed).max(20.0);
        let least = measure(body, true);
        let words: f64 = (0..widths.len()).filter(|c| flexible(*c)).map(|c| least[c]).sum();
        let base = if words < left { least } else { vec![0.0; widths.len()] };
        (0..widths.len()).filter(|c| flexible(*c)).for_each(|c| {
            widths[c] -= base[c];
            left -= base[c];
        });
        let mut order: Vec<usize> = (0..widths.len()).filter(|c| flexible(*c)).collect();
        order.sort_by(|a, b| widths[*a].total_cmp(&widths[*b]));
        let (mut rest, mut n) = (left, order.len() as f64);
        for c in order {
            widths[c] = widths[c].min(rest / n);
            rest -= widths[c];
            n -= 1.0;
            widths[c] += base[c];
        }
    } else {
        // Tablo sayfaya yayılır; boşluk uzun yazılı sütunlara (ad, müşteri) gider.
        let text = |c: usize| table.columns[c].kind == Kind::Text;
        let any = (0..widths.len()).any(text);
        let share: Vec<f64> = widths.iter().enumerate().map(|(c, w)| if any && !text(c) { 0.0 } else { w * w }).collect();
        let all: f64 = share.iter().sum();
        widths.iter_mut().zip(share).for_each(|(w, s)| *w += (room - total) * s / all);
    }

    let row = picture.as_ref().map_or(if tight { 7.6 } else { 6.2 }, |p| p.0);
    let (head, pad) = (8.0, body / 2.0);
    let first = top + 27.0;
    let per = ((bottom - first - head - row) / row).max(1.0) as usize;
    let count = table.rows.len().div_ceil(per).max(1);
    let end = x0 + thumb + widths.iter().sum::<f64>();
    let mut out = Vec::new();
    for n in 0..count {
        let mut p = Page::new(pw, ph);
        // Başlık: logo ve firma solda, belge adı sağda.
        let mut left = x0;
        if let Some(logo) = &job.brand.logo {
            let size = logo.inside(40.0, 13.0);
            p.image([x0, top + (13.0 - size[1]) / 2.0], size, logo);
            left += size[0] + 3.0;
        }
        p.text(Text::new(left, top + 5.5, 4.4, &job.brand.company).bold(true).within_from(pw * 0.5 - left, SMALL));
        p.text(Text::new(left, top + 10.0, SMALL, &job.brand.contact).color(GRAY).within_from(pw * 0.6 - left, SMALL));
        p.text(Text::new(x1, top + 5.5, 5.2, &table.title).bold(true).right().within_from(pw * 0.42, SMALL));
        p.text(Text::new(x1, top + 10.0, 2.6, format!("{} {} / {count}", l("Sayfa", "Page", "Seite"), n + 1)).color(GRAY).right());
        p.rect(x0, top + 14.5, x1 - x0, 0.8, Some(accent), None);
        let facts = [
            (l("Proje", "Project", "Projekt"), job.project.clone()),
            (l("Belge no", "Document no.", "Dokument-Nr."), job.number.clone()),
            (
                l("Malzeme", "Material", "Material"),
                [job.material(), if job.thickness > 0.0 { format!("{} mm", job.n(job.thickness, 2)) } else { String::new() }]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
            ),
            (
                l("Süre tahmini", "Time estimate", "Zeitschätzung"),
                job.pace.map_or_else(String::new, |p| {
                    format!(
                        "{}, {} {} {}",
                        job.rate(&p),
                        if job.sawn { l("kesim başına", "per cut", "je Schnitt") } else { l("delme", "pierce", "Einstechen") },
                        job.n(p.pierce, 1),
                        l("sn", "s", "s")
                    )
                }),
            ),
            (l("Tarih", "Date", "Datum"), date(&job.date, job.lang)),
            (l("Hazırlayan", "Prepared by", "Erstellt von"), job.drawn_by.clone()),
        ];
        let shown: Vec<_> = facts.into_iter().filter(|f| !f.1.is_empty()).collect();
        for (i, (name, value)) in shown.iter().enumerate() {
            let w = (x1 - x0) / shown.len() as f64;
            let x = x0 + w * i as f64;
            p.text(Text::new(x, top + 19.0, SMALL, name).color(GRAY));
            p.text(Text::new(x, top + 23.2, 3.1, value).bold(true).within_from(w - 3.0, SMALL));
        }
        // Tablo başlığı iki satıra kadar.
        p.rect(x0, first, end - x0, head, Some([236, 239, 243]), None);
        let mut x = x0;
        for (c, w) in widths.iter().enumerate() {
            let lines = crate::page::wrap(&table.columns[c].name, SMALL, true, w - body * 0.8);
            for (i, line) in lines.iter().take(2).enumerate() {
                let y = first + if lines.len() > 1 { 3.4 + 3.0 * i as f64 } else { 5.0 };
                let t = if number_kind(c) { Text::new(x + w - pad, y, SMALL, line).right() } else { Text::new(x + pad, y, SMALL, line) };
                p.text(t.bold(true));
            }
            x += w + if c == 0 { thumb } else { 0.0 };
        }
        p.line([x0, first + head], [end, first + head], pen(0.35));
        let from = n * per;
        let rows = from..(from + per).min(table.rows.len());
        let last = rows.end == table.rows.len();
        let mut y = first + head;
        for r in rows {
            let mut x = x0;
            for (c, w) in widths.iter().enumerate() {
                let base = y + row / 2.0 + 1.0;
                if number_kind(c) {
                    p.text(Text::new(x + w - pad, base, body, &texts[r][c]).right().within_from(w - pad, SMALL));
                } else {
                    let most = ((row - 0.8) / (body * 1.25)) as usize;
                    let mut lines = crate::page::wrap(&texts[r][c], body, false, w - body * 0.8);
                    if lines.len() > most {
                        let rest = lines.split_off(most - 1).join(" ");
                        lines.push(fit(&rest, body, false, w - body * 0.8));
                    }
                    let up = (lines.len() as f64 - 1.0) * body * 0.6;
                    for (i, line) in lines.iter().enumerate() {
                        p.text(Text::new(x + pad, base - up + i as f64 * body * 1.2, body, line));
                    }
                }
                x += w;
                if c == 0
                    && let Some((_, draw)) = &picture
                {
                    draw(&mut p, r, [x + 1.0, y + 1.0, thumb - 2.0, row - 2.0]);
                    x += thumb;
                }
            }
            y += row;
            p.line([x0, y], [end, y], pen(0.1).color([190; 3]));
        }
        if last && (0..widths.len()).any(|c| table.total(c).is_some()) {
            let mut x = x0;
            p.line([x0, y], [end, y], pen(0.35));
            for (c, w) in widths.iter().enumerate() {
                if let Some(v) = table.total(c) {
                    let digits = if let Kind::Number(d) = table.columns[c].kind { d } else { 0 };
                    p.text(Text::new(x + w - pad, y + 4.4, body, job.n(v, digits)).bold(true).right());
                } else if c == 0 {
                    // Satırlar parça başına, toplam istenen adedin tamamıdır; ayrım yazıda görünür.
                    let weighted = table.columns.iter().any(|c| c.by.is_some());
                    p.text(
                        Text::new(
                            x + pad,
                            y + 4.4,
                            body,
                            if weighted { l("Toplam (× adet)", "Total (× quantity)", "Gesamt (× Stückzahl)") } else { l("Toplam", "Total", "Gesamt") },
                        )
                        .bold(true),
                    );
                }
                x += w + if c == 0 { thumb } else { 0.0 };
            }
        }
        p.text(Text::new(x0, ph - 6.0, SMALL, &job.brand.legal).color(GRAY).within_from((x1 - x0) * 0.72, SMALL));
        p.text(Text::new(x1, ph - 6.0, SMALL, "SmartNestPro · Powered by Ubden®").color([140; 3]).right());
        out.push(p);
    }
    out
}

// ---------------------------------------------------------------- artık föyü

/// Bir artık. Ölçüler mm, alan mm², ağırlık kg.
#[derive(Clone, Debug, Default)]
pub struct RemnantInfo {
    pub code: String,
    /// Kesildiği plaka
    pub parent: String,
    pub material: String,
    pub grade: String,
    pub thickness: f64,
    pub heat: String,
    /// Boşsa dikdörtgen.
    pub outline: Vec<Point>,
    pub width: f64,
    pub height: f64,
    pub area: f64,
    /// İçine sığan en büyük dikdörtgen; bilinmiyorsa sıfır.
    pub usable: [f64; 2],
    pub weight: Option<f64>,
    /// Para birimiyle yazılmış değer.
    pub value: String,
    pub location: String,
    pub date: String,
}

pub fn remnant(r: &RemnantInfo, job: &Job) -> Page {
    let l = |tr, en, de| job.lang.of(tr, en, de);
    let portrait = job.portrait && job.paper.small();
    let mut frame = Frame::new(job.paper, portrait, false, job.lang);
    let inner = frame.inner;
    let block = inner[3] - BLOCK[1];
    let panel = if portrait { [inner[0], block - 62.0, inner[2], block] } else { [inner[2] - 70.0, inner[1], inner[2], block] };
    let free = if portrait { [inner[0], inner[1], inner[2], panel[1]] } else { [inner[0], inner[1], panel[0], block] };
    let area = [free[0] + 14.0, free[1] + 12.0, free[2] - 12.0, free[3] - 12.0];
    let k = best_scale([r.width, r.height], [area[2] - area[0], area[3] - area[1]]);
    let (w, h) = (r.width * k, r.height * k);
    let view = View { scale: k, origin: [area[0] + (area[2] - area[0] - w) / 2.0, area[1] + (area[3] - area[1] - h) / 2.0 + h], size: [r.width, r.height] };
    let rect = [[0.0, 0.0], [r.width, 0.0], [r.width, r.height], [0.0, r.height]];
    let ring = if r.outline.len() > 2 { r.outline.clone() } else { rect.to_vec() };
    let p = &mut frame.page;
    let on: Vec<Point> = ring.iter().map(|q| view.at(*q)).collect();
    p.poly(&on, true, Some([244, 246, 249]), Some(pen(0.5)));
    if let Some([x, y]) = usable_at(&ring, r.usable) {
        let a = view.at([x, y + r.usable[1]]);
        p.rect(a[0], a[1], r.usable[0] * k, r.usable[1] * k, None, Some(pen(0.25).dash(&[3.0, 1.2])));
        let text = format!("{} {} × {}", l("Kullanılabilir", "Usable", "Nutzbar"), job.n(r.usable[0], 1), job.n(r.usable[1], 1));
        p.text(Text::new(a[0] + r.usable[0] * k / 2.0, a[1] + r.usable[1] * k / 2.0 + 1.2, 3.2, text).center().within(r.usable[0] * k - 3.0));
    }
    simple(p, &view, DimKind::Top, 7.0, 3.4, job.lang);
    simple(p, &view, DimKind::Left, 7.0, 3.4, job.lang);
    let material = [r.material.as_str(), r.grade.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let all = [
        (l("Artık kimliği", "Remnant ID", "Rest-Nr."), r.code.clone()),
        (l("Ana plaka", "Parent sheet", "Ursprungsplatte"), r.parent.clone()),
        (l("Malzeme", "Material", "Material"), material),
        (l("Kalınlık", "Thickness", "Dicke"), if r.thickness > 0.0 { format!("{} mm", job.n(r.thickness, 2)) } else { String::new() }),
        (l("Döküm no", "Heat no.", "Schmelze Nr."), r.heat.clone()),
        (l("Dış ölçü", "Overall size", "Außenmaß"), format!("{} × {}", job.n(r.width, 1), job.n(r.height, 1))),
        (l("Alan", "Area", "Fläche"), format!("{} m²", job.n(r.area / 1e6, 3))),
        (l("Ağırlık", "Weight", "Gewicht"), r.weight.map_or_else(String::new, |v| format!("{} kg", job.n(v, 2)))),
        (l("Değer", "Value", "Wert"), r.value.clone()),
        (l("Yeri", "Location", "Lagerort"), r.location.clone()),
        (l("Tarih", "Date", "Datum"), date(&r.date, job.lang)),
        (l("Ölçek", "Scale", "Maßstab"), ratio(k)),
    ];
    let code = qr(&r.code).ok();
    if portrait {
        p.line([panel[0], panel[1]], [panel[2], panel[1]], pen(0.35));
        facts(p, [panel[0] + 3.0, panel[1] + 1.5], 110.0, &all);
        stamp(p, code.as_ref(), &r.code, [panel[2] - 50.0, panel[1] + 6.0, 42.0]);
    } else {
        p.line([panel[0], panel[1]], [panel[0], panel[3]], pen(0.35));
        let y = facts(p, [panel[0] + 3.0, panel[1] + 1.5], 64.0, &all);
        let side = (panel[3] - y - 12.0).clamp(20.0, 46.0);
        stamp(p, code.as_ref(), &r.code, [(panel[0] + panel[2] - side) / 2.0, y + 5.0, side]);
    }
    let title = Title {
        title: l("Artık plaka", "Remnant", "Reststück").into(),
        date: if job.date.is_empty() { r.date.clone() } else { job.date.clone() },
        ..job.title(l("Artık föyü", "Remnant sheet", "Restblatt"), &r.code, 1, 1)
    };
    frame.title(&title, &job.brand);
    frame.page
}

/// Verilen ölçüdeki dikdörtgenin çokgenin içinde durduğu bir yer (sol alt köşesi).
fn usable_at(ring: &[Point], [w, h]: [f64; 2]) -> Option<Point> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let e = 0.01 * w.min(h).min(10.0);
    let fits = |[x, y]: Point| {
        let corners = [[x + e, y + e], [x + w - e, y + e], [x + w - e, y + h - e], [x + e, y + h - e]];
        // Köşeler içeride ve çokgenin hiçbir köşesi dikdörtgenin içinde değil.
        corners.iter().all(|c| snp_geom::inside(*c, ring)) && !ring.iter().any(|q| q[0] > x + e && q[0] < x + w - e && q[1] > y + e && q[1] < y + h - e)
    };
    let b = bounds(ring.iter().copied());
    let side = |k: usize, size: f64| {
        ring.iter().flat_map(move |q| [q[k], q[k] - size]).filter(move |v| *v >= b[k] - 1e-6 && v + size <= b[k + 2] + 1e-6).collect::<Vec<_>>()
    };
    let (xs, ys) = (side(0, w), side(1, h));
    xs.iter().flat_map(|x| ys.iter().map(move |y| [*x, *y])).find(|p| fits(*p))
}
