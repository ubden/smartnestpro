//! Yerleşimden takım yolu.
use std::collections::HashMap;

use snp_export::{Item, SheetOut};
use snp_geom::{Affine, Corner, Path, Point, dist, inside, offsets, parts::Shape};
use snp_import::Op;

use crate::{
    Issue, Kind, Problem, Process, Program, Rules, Side, Step, Tech, Track,
    common::{self, rest},
    field::{Field, Outline},
    lead::{Finder, plate},
    note,
    order::{Group, arrange},
    path::{Move, TINY},
    scrap, suggested,
};

/// Denetim ve giriş aramasında kullanılan çokgenlerin sapması (mm).
pub(crate) const FINE: f64 = 0.005;

/// Yolun sivri köşesi, parçanın köşesinden en çok yarım kerf'in bu katı kadar uzaklaşır: dik açı sivri kalır.
pub(crate) const CORNER: f64 = 1.5;

/// Kapalı bir sınırın takım merkez yolu, parçanın kendi duruşunda.
#[derive(Clone)]
struct Ring {
    hole: bool,
    track: Track,
    /// Parçanın gerçek sınırı; yol ondan bire bir çıktıysa.
    raw: Option<Track>,
    /// Çizimde bırakılmış tutma köprülerinin uçları.
    bridges: Vec<[Point; 2]>,
}

#[derive(Clone, Default)]
struct Ready {
    rings: Vec<Ring>,
    open: Vec<Track>,
    marks: Vec<Track>,
    issues: Vec<(Issue, Point, f64)>,
}

/// Kapalı eğrinin takım merkez yolları.
fn rings(p: &Path, hole: bool, kerf: f64, corner: Corner, out: &mut Ready) {
    let raw = Track::of(&p.curve, true);
    let starts: Vec<Point> = std::iter::once(p.curve.start).chain(p.curve.segments.iter().map(|s| s.end())).collect();
    let bridges: Vec<[Point; 2]> = p.bridges.iter().map(|i| [starts[*i], starts[*i + 1]]).collect();
    if kerf <= 0.0 {
        return out.rings.push(Ring { hole, track: raw.clone(), raw: Some(raw), bridges });
    }
    let by = if hole { -kerf / 2.0 } else { kerf / 2.0 };
    if let Some((c, r)) = raw.circle() {
        // Daire daire kalır: denetleyiciye tek yay gider.
        if r + by < TINY {
            return out.issues.push((Issue::Narrow, c, r * 2.0));
        }
        let k = (r + by) / r;
        let s = [c[0] + (raw.start[0] - c[0]) * k, c[1] + (raw.start[1] - c[1]) * k];
        let Move::Arc { sweep, .. } = raw.moves[0] else { return };
        let track = Track::new(s, vec![Move::Arc { to: s, center: c, sweep }]);
        return out.rings.push(Ring { hole, track, raw: Some(raw), bridges });
    }
    let made: Vec<Track> = offsets(p, by, corner).iter().map(|q| Track::of(&q.curve, true).smooth()).filter(|t| t.length() > kerf.max(0.2)).collect();
    if made.is_empty() {
        let b = p.bounds();
        return out.issues.push((Issue::Narrow, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], (b[2] - b[0]).min(b[3] - b[1])));
    }
    // Takımın ulaşamadığı kesintisiz bölüm: köşede birkaç kerf olağandır, fazlası dar bir ağızdır.
    let points = crate::field::dense(&raw.points(0.02), 0.5);
    let (mut run, mut worst, mut at) = (0.0, 0.0, points[0]);
    for w in points.windows(2) {
        let near = made.iter().map(|t| t.nearest(w[1]).1).fold(f64::INFINITY, f64::min);
        run = if near > kerf * 0.53 + 0.03 { run + dist(w[0], w[1]) } else { 0.0 };
        if run > worst {
            (worst, at) = (run, w[1]);
        }
    }
    if worst > 6.0 * kerf {
        out.issues.push((Issue::Neck, at, worst));
    }
    // Denetleyicinin kerf telafisi, takımın hiç ulaşamadığı kenarda (dar yarık, küçük basamak)
    // parçaya girer veya alarm verir: her kenarın bir yerine ulaşılıyorsa gerçek sınır yazılabilir.
    let reach = |p: Point| made.iter().any(|t| t.nearest(p).1 <= kerf * 0.53 + 0.03);
    let whole = made.len() == 1 && raw.each().all(|(from, m)| [0.1, 0.3, 0.5, 0.7, 0.9].iter().any(|t| reach(m.at(from, *t))));
    for (i, track) in made.into_iter().enumerate() {
        // Dışa kaydırılan hattın içinde kalan halka, ağzı kapanmış bir girintinin içidir.
        let hole = hole || i > 0;
        out.rings.push(Ring { hole, track, raw: whole.then(|| raw.clone()), bridges: if i == 0 { bridges.clone() } else { vec![] } });
    }
}

fn ready(shape: &Shape, ops: &[Op], kerf: f64, corner: Corner) -> Ready {
    let mut out = Ready::default();
    let op = |p: &Path| ops.get(p.style).copied().unwrap_or(Op::Cut);
    let pieces = |p: &Path| p.cut_pieces().into_iter().map(|(c, closed)| Track::of(&c, closed)).filter(|t| t.length() > TINY).collect::<Vec<_>>();
    for p in &shape.lines {
        match op(p) {
            Op::Mark => out.marks.extend(pieces(p)),
            // Parçanın içinde kalan kapalı veya açık kesim çizgisi: malzeme iki yanında kalır, kaydırılmaz.
            Op::Cut => {
                for t in pieces(p) {
                    out.issues.push((Issue::Open, t.start, t.length()));
                    out.open.push(t);
                }
            }
            Op::Bend | Op::Ignore => {}
        }
    }
    for (p, hole) in shape.holes.iter().map(|h| (h, true)).chain([(&shape.outer, false)]) {
        match op(p) {
            Op::Cut => rings(p, hole, kerf, corner, &mut out),
            Op::Mark => out.marks.extend(pieces(p)),
            Op::Bend | Op::Ignore => {}
        }
    }
    out
}

impl Track {
    pub(crate) fn placed(&self, a: &Affine, mirrored: bool) -> Track {
        let turn = if mirrored { -1.0 } else { 1.0 };
        let moves = self.moves.iter().map(|m| match *m {
            Move::Line { to } => Move::Line { to: a.apply(to) },
            Move::Arc { to, center, sweep } => Move::Arc { to: a.apply(to), center: a.apply(center), sweep: sweep * turn },
        });
        Track::new(a.apply(self.start), moves.collect())
    }
}

/// Plakadaki parçaların sınırları; takım yolunun yaylarından değil, özgün eğriden.
pub(crate) fn outlines(items: &[Item], tolerance: f64) -> Vec<Outline> {
    let one = |i: &Item| {
        let a = Affine::placement(&i.at);
        let ring = |p: &Path| p.flatten(tolerance).into_iter().map(|q| a.apply(q)).collect::<Vec<_>>();
        Outline::new(ring(&i.shape.outer), i.shape.holes.iter().map(ring).collect())
    };
    items.iter().map(one).collect()
}

/// Her parçanın içinde durduğu delik: (parça, delik).
pub(crate) fn hosts(field: &Field) -> Vec<Option<(usize, usize)>> {
    let parts = &field.parts;
    let host = |i: usize| {
        let q = parts[i].outer[0];
        let holds = |j: usize| parts[j].holes.iter().position(|h| inside(q, h)).map(|h| (j, h));
        // İç içe birden çok delik varsa en küçüğü en yakınıdır.
        (0..parts.len()).filter(|j| *j != i && !parts[*j].holes.is_empty()).filter_map(holds).min_by(|a, b| {
            let size = |x: &(usize, usize)| snp_geom::area(&parts[x.0].holes[x.1]).abs();
            size(a).total_cmp(&size(b))
        })
    };
    (0..parts.len()).map(host).collect()
}

struct Maker<'a> {
    finder: Finder<'a>,
    rules: &'a Rules,
    tech: &'a Tech,
    lead: f64,
    joint: f64,
    problems: Vec<Problem>,
    joints: usize,
}

impl Maker<'_> {
    fn blank(&self, kind: Kind, part: Option<usize>) -> Step {
        let t = self.tech;
        let speed = if kind == Kind::Mark { t.mark } else { t.speed };
        let passes = if !matches!(t.process, Process::Router | Process::Knife) {
            vec![]
        } else if kind == Kind::Mark {
            vec![-self.rules.depth.mark]
        } else {
            let deep = t.thickness + self.rules.depth.through;
            let one = if self.rules.depth.step > 0.0 && t.process == Process::Router { self.rules.depth.step } else { deep };
            let n = (deep / one - 1e-6).ceil().max(1.0) as usize;
            (1..=n).map(|i| -(deep * i as f64 / n as f64)).collect()
        };
        Step {
            kind,
            part,
            also: vec![],
            via: vec![],
            start: [0.0; 2],
            lead: vec![],
            path: vec![],
            out: vec![],
            over: vec![],
            closed: false,
            speed,
            rate: 1.0,
            side: Side::None,
            passes,
            raw: None,
        }
    }

    fn line(&self, kind: Kind, part: Option<usize>, t: Track) -> Step {
        let closed = dist(t.start, t.end()) < 1e-6;
        Step { start: t.start, path: t.moves, closed, ..self.blank(kind, part) }
    }

    /// Kapalı bir sınır: giriş, dolaşma, kapanış.
    fn ring(&mut self, part: usize, r: &Ring) -> Vec<Step> {
        let kind = if r.hole { Kind::Inner } else { Kind::Outer };
        if !r.bridges.is_empty() {
            let half = self.tech.kerf / 2.0;
            let l = r.track.length();
            let gaps: Vec<[f64; 2]> = r
                .bridges
                .iter()
                .flat_map(|b| {
                    let (x, y) = (r.track.nearest(b[0]).0, r.track.nearest(b[1]).0);
                    let (x, y) = if (y - x).abs() <= l / 2.0 { (x.min(y), x.max(y)) } else { (x.max(y), x.min(y) + l) };
                    // Yolun başından geçen köprü iki aralıktır.
                    let (x, y) = (x - half, y + half);
                    [[x.max(0.0), y.min(l)], [0.0, y - l], [x + l, l]]
                })
                .filter(|g| g[1] > g[0] + 1e-9)
                .collect();
            self.joints += r.bridges.len();
            return self.pieces(kind, part, &rest(&r.track, &gaps, TINY));
        }
        let small = &self.rules.small;
        if let (true, Some((c, radius)), Process::Plasma) = (r.hole, r.track.circle(), self.tech.process) {
            let d = radius * 2.0 + self.tech.kerf;
            if d < 1.5 * self.tech.thickness - 1e-6 {
                note(&mut self.problems, Issue::TinyHole, Some(part), c, d);
            }
            if small.on && d <= small.diameter + 1e-6 {
                return vec![self.small(part, r, radius)];
            }
        }
        let entry = if self.rules.lead == crate::Style::None || self.lead <= 0.0 { None } else { self.finder.enter(&r.track, r.hole, self.lead) };
        let (s, lead) = match entry {
            Some(e) => {
                if e.scale < 0.99 {
                    note(&mut self.problems, Issue::ShortLead, Some(part), e.lead.start, self.lead * e.scale);
                }
                (e.s, e.lead)
            }
            None => {
                let s = self.finder.quiet(&r.track, r.hole);
                let p = r.track.at(s).0;
                if self.rules.lead != crate::Style::None && self.lead > 0.0 {
                    note(&mut self.problems, Issue::NoLead, Some(part), p, 0.0);
                }
                (s, Track::new(p, vec![]))
            }
        };
        let track = r.track.rotated(s);
        if let Some(gaps) = self.cuts(part, r.hole, &track) {
            let mut list = rest(&track, &gaps, TINY);
            // Yolun başındaki parça girişi bulunandır; öbürleri kendi girişini arar.
            let first = list.iter().position(|t| dist(t.start, track.start) < 1e-6).unwrap_or(0);
            list.rotate_left(first);
            let head = list.remove(0);
            let mut out = vec![Step { start: lead.start, lead: lead.moves, path: head.moves, ..self.blank(kind, Some(part)) }];
            out.extend(self.pieces(kind, part, &list));
            return out;
        }
        let l = track.length();
        let corner = (track.at(l - 1e-6).1, track.at(1e-6).1);
        let sharp = corner.0[0] * corner.1[0] + corner.0[1] * corner.1[1] < 0.94;
        let mut out = if self.rules.overlap > 0.0 { track.slice(0.0, self.rules.overlap.min(l / 2.0)).moves } else { vec![] };
        let round = r.track.circle().map_or(f64::INFINITY, |c| c.1);
        if self.rules.lead_out > 0.0 && !lead.moves.is_empty() && self.rules.lead_out <= round / 2.0 {
            let (p, t) = if out.is_empty() {
                (track.end(), corner.0)
            } else {
                (track.at(self.rules.overlap.min(l / 2.0)).0, track.at(self.rules.overlap.min(l / 2.0)).1)
            };
            out.extend(self.finder.leave(p, t, sharp && self.rules.overlap <= 0.0, self.rules.lead_out));
        }
        // Denetleyici kerf verecekse aynı kesimin gerçek sınırdaki hâli de saklanır.
        let raw = r.raw.as_ref().map(|raw| {
            let s = raw.nearest(track.start).0;
            raw.rotated(s)
        });
        vec![Step { start: lead.start, lead: lead.moves, path: track.moves, out, closed: true, raw, ..self.blank(kind, Some(part)) }]
    }

    /// Küçük yuvarlak delik: merkezden dik giriş, tek tur, torç kapalı kısa devam.
    fn small(&mut self, part: usize, r: &Ring, radius: f64) -> Step {
        let l = self.lead.max(self.tech.kerf).min(radius);
        let ring = r.track.length();
        let tries = [225.0, 45.0, 135.0, 315.0].map(|d: f64| {
            let (c, _) = r.track.circle().unwrap_or(([0.0; 2], 0.0));
            let p = [c[0] + radius * d.to_radians().cos(), c[1] + radius * d.to_radians().sin()];
            let k = 1.0 - l / radius;
            (r.track.nearest(p).0, Track::new([c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k], vec![Move::Line { to: p }]))
        });
        let (s, lead) = tries.iter().find(|t| self.finder.clear(&t.1, false)).cloned().unwrap_or_else(|| tries[0].clone());
        let track = r.track.rotated(s);
        let over = track.slice(0.0, self.rules.small.over.min(ring / 2.0)).moves;
        // Girişin ucu yolun başına bire bir bağlanır.
        let lead_moves = vec![Move::Line { to: track.start }];
        Step {
            start: lead.start,
            lead: lead_moves,
            path: track.moves,
            over,
            closed: true,
            rate: self.rules.small.speed.clamp(0.1, 1.0),
            ..self.blank(Kind::Inner, Some(part))
        }
    }

    /// Köprü veya ortak kesimle bölünmüş yolun açık parçaları.
    fn pieces(&mut self, kind: Kind, part: usize, list: &[Track]) -> Vec<Step> {
        let mut out = vec![];
        for t in list {
            let lead = if self.rules.lead == crate::Style::None || self.lead <= 0.0 {
                None
            } else {
                [1.0, 0.6, 0.35].iter().find_map(|k| self.finder.at(t, 0.0, false, None, self.lead * k))
            };
            let (start, moves) = lead.map_or((t.start, vec![]), |l| (l.start, l.moves));
            out.push(Step { start, lead: moves, path: t.moves.clone(), ..self.blank(kind, Some(part)) });
        }
        out
    }

    /// Mikro bağlantıların yoldaki aralıkları; biri hep kapanışta kalır, ek delme istemez.
    fn cuts(&mut self, part: usize, hole: bool, track: &Track) -> Option<Vec<[f64; 2]>> {
        let j = &self.rules.joints;
        if j.count == 0 || hole {
            return None;
        }
        let b = self.finder.field.parts[part].bounds;
        if j.below > 0.0 && (b[2] - b[0]).max(b[3] - b[1]) >= j.below {
            return None;
        }
        let (l, gap) = (track.length(), self.joint + self.tech.kerf);
        if gap * j.count as f64 > l / 4.0 {
            note(&mut self.problems, Issue::Joint, Some(part), track.start, self.joint);
            return None;
        }
        // Köprü düz kenarın ortasına yakın dursun; köşede ve yayda taşlaması zordur.
        let mut flat: Vec<[f64; 2]> = vec![];
        let mut s = 0.0;
        for (from, m) in track.each() {
            let long = m.length(from);
            if matches!(m, Move::Line { .. }) && long > gap * 2.0 {
                flat.push([s + gap / 2.0, s + long - gap * 1.5]);
            }
            s += long;
        }
        let mut out = vec![[l - gap, l]];
        for k in 1..j.count {
            let want = l * k as f64 / j.count as f64 - gap / 2.0;
            let near = flat.iter().map(|f| want.clamp(f[0], f[1])).min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()));
            let at = near.filter(|a| (a - want).abs() < l / (4.0 * j.count as f64)).unwrap_or(want);
            out.push([at, at + gap]);
        }
        self.joints += j.count;
        Some(out)
    }
}

/// Bir plakanın takım yolu. `sheet.keep`: ayrılacak artıkların sınırı.
pub fn plan(sheet: &SheetOut, rules: &Rules, tech: &Tech) -> Program {
    let keep: &[Vec<Point>] = sheet.keep.as_deref().unwrap_or_default();
    let field = Field::new(outlines(&sheet.items, FINE));
    let finder = Finder::new(&field, rules, tech.kerf, sheet);
    let advice = suggested(tech.process, tech.thickness);
    let lead = if rules.lead_in > 0.0 { rules.lead_in } else { tech.lead };
    let joint = if rules.joints.width > 0.0 { rules.joints.width } else { advice.joint.max(0.3) };
    let mut m = Maker { finder, rules, tech, lead, joint, problems: vec![], joints: 0 };

    // Aynı parçanın kopyaları tek kez hazırlanır.
    let mut known: HashMap<(*const Shape, *const Op, bool), Ready> = HashMap::new();
    let mut marks: Vec<Step> = vec![];
    let mut inner: Vec<Vec<Step>> = vec![vec![]; sheet.items.len()];
    let mut outer: Vec<Option<Ring>> = vec![None; sheet.items.len()];
    let mut skipped = 0;
    for (i, item) in sheet.items.iter().enumerate() {
        let mut get = |round: bool| {
            let corner = if round { Corner::Round } else { Corner::Sharp(CORNER) };
            known.entry((std::ptr::from_ref(item.shape), item.ops.as_ptr(), round)).or_insert_with(|| ready(item.shape, item.ops, tech.kerf, corner)).clone()
        };
        let a = Affine::placement(&item.at);
        // Yolun sivri köşesi parçadan yarım kerf'ten uzağa taşar; orada komşu varsa köşe yuvarlak dönülür.
        let half = tech.kerf / 2.0;
        let near = |p: Point| field.clearance(a.apply(p), half) < half - 0.01;
        let mut r = get(false);
        if half > 0.0 && r.rings.iter().any(|g| g.track.each().any(|(_, m)| near(m.to()))) {
            r = get(true);
        }
        let put = |t: &Track| t.placed(&a, item.at.mirrored);
        for (issue, at, size) in &r.issues {
            note(&mut m.problems, *issue, Some(i), a.apply(*at), *size);
        }
        if rules.marks {
            marks.extend(r.marks.iter().map(|t| m.line(Kind::Mark, Some(i), put(t))));
        } else {
            skipped += r.marks.len();
        }
        for t in &r.open {
            let s = m.line(Kind::Inner, Some(i), put(t));
            inner[i].push(s);
        }
        for ring in &r.rings {
            // Fire solda kalsın: dış hat saat yönünde, delik tersine.
            let way = |t: Track| if (t.area() > 0.0) == (ring.hole != rules.reverse) { t } else { t.reversed() };
            let ring = Ring {
                hole: ring.hole,
                track: way(put(&ring.track)),
                raw: ring.raw.as_ref().map(|t| way(put(t))),
                bridges: ring.bridges.iter().map(|b| b.map(|p| a.apply(p))).collect(),
            };
            if ring.hole {
                let made = m.ring(i, &ring);
                inner[i].extend(made);
            } else {
                outer[i] = Some(ring);
            }
        }
    }
    if skipped > 0 {
        note(&mut m.problems, Issue::NoMarks, None, [0.0; 2], skipped as f64);
    }

    // Ortak kenarlar: yalnız köprüsüz, tek parça dış hatlar.
    let join = rules.common && rules.joints.count == 0;
    let tracks: Vec<Option<&Track>> = outer.iter().map(|r| r.as_ref().filter(|r| join && r.bridges.is_empty()).map(|r| &r.track)).collect();
    let shared = if join { common::find(&tracks) } else { vec![] };
    if rules.common && shared.is_empty() {
        note(&mut m.problems, Issue::NoCommon, None, [0.0; 2], 0.0);
    }
    let lines = common::lines(&shared, tech.kerf);
    let total: f64 = lines.iter().map(|l| dist(l.0, l.1)).sum();
    let mut root: Vec<usize> = (0..outer.len()).collect();
    fn top(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for l in &lines {
        for w in l.2.windows(2) {
            let (a, b) = (top(&mut root, w[0]), top(&mut root, w[1]));
            root[a.max(b)] = a.min(b);
        }
    }
    let mut joined: HashMap<usize, Vec<Step>> = HashMap::new();
    for (a, b, owners) in &lines {
        let t = Track::new(*a, vec![Move::Line { to: *b }]);
        // Hangi ucun önü boşsa oradan girilir.
        let (t, lead) = match m.finder.extend(&t, lead.max(tech.kerf)) {
            Some(l) => (t, Some(l)),
            None => {
                let back = t.reversed();
                let l = m.finder.extend(&back, lead.max(tech.kerf));
                if l.is_some() { (back, l) } else { (t, None) }
            }
        };
        let mut s = m.line(Kind::Common, Some(owners[0]), t);
        s.also = owners[1..].to_vec();
        if let Some(l) = lead {
            (s.start, s.lead) = (l.start, l.moves);
        }
        let g = top(&mut root, owners[0]);
        joined.entry(g).or_default().push(s);
    }

    let hosted = hosts(&field);
    let mut children: Vec<Vec<usize>> = vec![vec![]; outer.len()];
    hosted.iter().enumerate().for_each(|(i, h)| h.iter().for_each(|h| children[h.0].push(i)));
    // Delikteki parça, deliğin sahibinden önce biter.
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..outer.len() {
        members.entry(top(&mut root, i)).or_default().push(i);
    }
    let mut stages: HashMap<usize, Vec<Vec<Step>>> = HashMap::new();
    for (g, list) in &members {
        let mut last: Vec<Step> = vec![];
        for &i in list {
            let Some(r) = &outer[i] else { continue };
            let gaps: Vec<[f64; 2]> = shared.iter().flat_map(|s| s.owners).filter(|o| o.0 == i).map(|o| o.1).collect();
            if gaps.is_empty() {
                last.extend(m.ring(i, r));
            } else {
                // Kalan parçalar ortak kesimin bittiği yerden başlar; yeni giriş açılmaz.
                last.extend(rest(&r.track, &gaps, TINY * 5.0).into_iter().map(|t| m.line(Kind::Outer, Some(i), t)));
            }
        }
        let first: Vec<Step> = list.iter().flat_map(|i| std::mem::take(&mut inner[*i])).collect();
        stages.insert(*g, [first, joined.remove(g).unwrap_or_default(), last].into_iter().filter(|s| !s.is_empty()).collect());
    }
    let mut groups = vec![];
    let mut taken = vec![false; outer.len()];
    // Kök gruptan başlayıp önce içindekileri dizer.
    fn gather(
        i: usize,
        root: &mut [usize],
        members: &HashMap<usize, Vec<usize>>,
        children: &[Vec<usize>],
        stages: &mut HashMap<usize, Vec<Vec<Step>>>,
        taken: &mut [bool],
        out: &mut Group,
    ) {
        let g = top(root, i);
        if std::mem::replace(&mut taken[g], true) {
            return;
        }
        for &p in &members[&g] {
            for &c in &children[p] {
                gather(c, root, members, children, stages, taken, out);
            }
        }
        out.stages.extend(stages.remove(&g).unwrap_or_default());
    }
    for i in 0..outer.len() {
        let g = top(&mut root, i);
        if members[&g].iter().all(|p| hosted[*p].is_none()) {
            let mut group = Group::default();
            gather(i, &mut root, &members, &children, &mut stages, &mut taken, &mut group);
            if !group.stages.is_empty() {
                groups.push(group);
            }
        }
    }
    // Ortak kesimle birbirine bağlanmış iç içe parçalar kalırsa yine de kesilir; sırayı denetim bildirir.
    let mut others: Vec<usize> = stages.keys().copied().collect();
    others.sort_unstable();
    groups.extend(others.iter().filter_map(|g| stages.remove(g)).filter(|s| !s.is_empty()).map(|stages| Group { stages }));

    let ring = plate(sheet);
    let away: Vec<Step> =
        if rules.offcut { keep.iter().flat_map(|k| scrap::offcut(k, &ring, tech.kerf)).map(|t| m.line(Kind::Offcut, None, t)).collect() } else { vec![] };
    let kept: &[Vec<Point>] = if rules.offcut { keep } else { &[] };
    let bones: Vec<Step> = if rules.skeleton.on {
        scrap::skeleton(&field, &ring, [sheet.width, sheet.height], tech.kerf, &rules.skeleton, kept)
            .into_iter()
            .map(|t| m.line(Kind::Skeleton, None, t))
            .collect()
    } else {
        vec![]
    };
    let mut problems = m.problems;
    let joints = m.joints;
    match tech.process {
        Process::Knife => {}
        _ if tech.kerf > 0.0 => {}
        Process::Laser => note(&mut problems, Issue::NoKerf, None, [0.0; 2], 0.0),
        _ => note(&mut problems, Issue::NoTool, None, [0.0; 2], 0.0),
    }
    if tech.speed <= 0.0 || (tech.mark <= 0.0 && !marks.is_empty()) {
        note(&mut problems, Issue::NoSpeed, None, [0.0; 2], 0.0);
    }
    let steps = arrange(marks, groups, vec![away, bones], &field, rules, &mut problems);
    let mut out = Program { size: [sheet.width, sheet.height], kerf: tech.kerf, steps, problems, shared: total, joints };
    crate::check::check(sheet, rules, tech, &mut out);
    out.problems.sort_by_key(|p| !p.stops);
    out
}

impl Program {
    /// Kerf'i denetleyici verecekse yazılacak program: tek parça kapalı kesimler parçanın
    /// gerçek sınırından gider, bölünmüş olanlar hesaplanmış yolda kalır.
    pub fn nominal(&self, rules: &Rules) -> Program {
        let side = if rules.reverse { Side::Right } else { Side::Left };
        let step = |s: &Step| {
            let Some(raw) = s.raw.as_ref().filter(|_| !s.lead.is_empty() && self.kerf > 0.0) else { return s.clone() };
            let join = s.lead.last().map_or(s.start, Move::to);
            let by = [raw.start[0] - join[0], raw.start[1] - join[1]];
            let p = |q: Point| [q[0] + by[0], q[1] + by[1]];
            let shift = |m: &Move| match *m {
                Move::Line { to } => Move::Line { to: p(to) },
                Move::Arc { to, center, sweep } => Move::Arc { to: p(to), center: p(center), sweep },
            };
            Step {
                start: p(s.start),
                lead: s.lead.iter().map(shift).collect(),
                path: raw.moves.clone(),
                out: s.out.iter().map(shift).collect(),
                over: vec![],
                side,
                raw: None,
                ..s.clone()
            }
        };
        Program { steps: self.steps.iter().map(step).collect(), ..self.clone() }
    }
}
