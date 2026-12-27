//! Giriş ve çıkış: takım parçaya fire tarafından, hiçbir şeye değmeden yaklaşır.
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use snp_export::SheetOut;
use snp_geom::{Point, inside, segment_distance};

use crate::{
    Begin, Rules, Style, Track,
    field::{Field, dense},
    path::{Move, step, turn},
};

/// Çokgen denetiminde hoş görülen sapma (mm).
pub const SLACK: f64 = 0.02;

pub struct Finder<'a> {
    pub field: &'a Field,
    pub rules: &'a Rules,
    pub kerf: f64,
    plate: Vec<Point>,
    defects: &'a [Vec<Point>],
}

/// Bulunan giriş: yolun başlayacağı yer (mm), giriş yolu ve istenen boyun oranı.
pub struct Entry {
    pub s: f64,
    pub lead: Track,
    pub scale: f64,
}

impl<'a> Finder<'a> {
    pub fn new(field: &'a Field, rules: &'a Rules, kerf: f64, sheet: &'a SheetOut) -> Self {
        Self { field, rules, kerf, plate: plate(sheet), defects: &sheet.defects }
    }

    /// Fire, gidişin solunda (+1) veya sağında (−1).
    pub fn waste(&self) -> f64 {
        if self.rules.reverse { -1.0 } else { 1.0 }
    }

    fn normal(&self, t: Point) -> Point {
        [-t[1] * self.waste(), t[0] * self.waste()]
    }

    /// `p` noktasına `t` yönünde bağlanan giriş.
    fn shape(&self, p: Point, t: Point, l: f64, style: Style, angle: f64) -> Track {
        let (n, w) = (self.normal(t), self.waste());
        let arc = |r: f64| {
            let c = step(p, n, r);
            (turn(p, c, -w * FRAC_PI_2), Move::Arc { to: p, center: c, sweep: w * FRAC_PI_2 })
        };
        match style {
            // Çeyrek yay; başladığı yer bağlandığı noktadan `l` uzakta.
            Style::Arc => {
                let (a, m) = arc(l * FRAC_PI_4.sin());
                Track::new(a, vec![m])
            }
            Style::Hook => {
                let (a, m) = arc(l * 0.35);
                Track::new(step(a, n, l * 0.65), vec![Move::Line { to: a }, m])
            }
            _ => {
                let a = angle.to_radians();
                Track::new(step(step(p, t, -l * a.cos()), n, l * a.sin()), vec![Move::Line { to: p }])
            }
        }
    }

    /// Yol bütün parçalardan yarım kerf uzakta mı? `pierce`: başı delmedir, daha geniş yer ister.
    pub fn clear(&self, t: &Track, pierce: bool) -> bool {
        let half = self.kerf / 2.0;
        if !self.on_plate(t.start) || !self.on_plate(t.end()) {
            return false;
        }
        if pierce {
            let need = half + (half).min(t.length() * 0.4);
            if self.field.clearance(t.start, need) < need - SLACK {
                return false;
            }
        }
        let points = dense(&t.points(0.005), 0.4);
        let need = half - SLACK;
        if need > 0.0 && points.iter().any(|p| self.field.clearance(*p, need) < need) {
            return false;
        }
        // Kerf sıfırsa bağlantı noktası sınırın üstündedir; son adım ona değmeden biter.
        let last = points.len() - 2;
        points.windows(2).enumerate().all(|(i, w)| {
            let b = if i == last { [w[0][0] + (w[1][0] - w[0][0]) * 0.95, w[0][1] + (w[1][1] - w[0][1]) * 0.95] } else { w[1] };
            self.field.crossed(w[0], b, false, |_| true).is_empty()
        })
    }

    pub fn on_plate(&self, p: Point) -> bool {
        inside(p, &self.plate) && !self.defects.iter().any(|d| inside(p, d))
    }

    /// Kapalı yolda girişe uygun yerler, tercih sırasıyla: (yer, köşe mi).
    fn spots(&self, track: &Track, hole: bool) -> Vec<(f64, bool)> {
        let l = track.length();
        if let Some((c, _)) = track.circle() {
            // Eksen üstünde başlamaz; delik algılayan denetleyiciler I ve J'yi ikisi de dolu ister.
            let from = (track.start[1] - c[1]).atan2(track.start[0] - c[0]);
            let sign = if track.area() > 0.0 { 1.0 } else { -1.0 };
            let turn = |deg: f64| ((deg.to_radians() - from) * sign).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * l;
            return [225.0, 45.0, 135.0, 315.0, 200.0, 250.0, 290.0, 340.0, 20.0, 70.0, 110.0, 160.0].map(|d| (turn(d), false)).to_vec();
        }
        let n = track.moves.len();
        let mut corners: Vec<(f64, Point)> = vec![];
        let mut middles: Vec<(f64, f64)> = vec![];
        let mut s = 0.0;
        for (i, (from, m)) in track.each().enumerate() {
            let long = m.length(from);
            let before = if i == 0 { n - 1 } else { i - 1 };
            let prev = track.moves[before];
            let prev_from = if before == 0 { track.start } else { track.moves[before - 1].to() };
            let (a, b) = (prev.heading(prev_from, 1.0), m.heading(from, 0.0));
            let turn = (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
            // Parçanın dışa bakan köşesi: takım fireden uzağa döner.
            if turn * self.waste() < -20f64.to_radians() {
                corners.push((s, from));
            }
            middles.push((s + long / 2.0, long));
            s += long;
        }
        // Sol alttaki köşeden başlanır; benzer parçalar aynı yerden girilir.
        corners.sort_by(|a, b| (a.1[0] + a.1[1]).total_cmp(&(b.1[0] + b.1[1])));
        middles.sort_by(|a, b| b.1.total_cmp(&a.1));
        let corners = corners.into_iter().take(8).map(|c| (c.0, true));
        let even = (0..8).map(|i| (l * (f64::from(i) + 0.35) / 8.0, false));
        let middles = middles.into_iter().take(6).map(|m| (m.0, false)).chain(even);
        match (hole, self.rules.begin) {
            (true, _) => middles.collect(),
            (_, Begin::Corner) => corners.chain(middles).collect(),
            (_, Begin::Edge) => middles.chain(corners).collect(),
        }
    }

    /// Kapalı yola en iyi giriş. Sığmazsa kısaltılır; hiç sığmazsa boş döner.
    pub fn enter(&self, track: &Track, hole: bool, want: f64) -> Option<Entry> {
        let spots = self.spots(track, hole);
        let ring = track.circle();
        for scale in [1.0, 0.7, 0.45, 0.3] {
            let l = want * scale;
            if l < (self.kerf * 0.6).max(0.4) {
                break;
            }
            for &(s, corner) in &spots {
                if let Some(lead) = self.at(track, s, corner, ring.map(|r| r.1), l) {
                    return Some(Entry { s, lead, scale });
                }
            }
        }
        None
    }

    /// Girişsiz kesimin başlayacağı yer.
    pub fn quiet(&self, track: &Track, hole: bool) -> f64 {
        self.spots(track, hole).first().map_or(0.0, |s| s.0)
    }

    /// Yolun belli bir yerine `l` boyunda giriş.
    pub fn at(&self, track: &Track, s: f64, corner: bool, radius: Option<f64>, l: f64) -> Option<Track> {
        let (p, t) = track.at(s + 1e-7);
        if corner {
            // Köşede giriş, ilk kenarın geriye uzantısıdır: köşede iz kalmaz. Hizalı dizilişte
            // uzantı komşunun kenarına yapışır; küçük bir açı onu koridorun ortasına alır.
            return [0.0, 8.0, 16.0, 30.0, 45.0].iter().map(|a| self.shape(p, t, l, Style::Line, *a)).find(|x| self.clear(x, true));
        }
        let line = |a: f64| (Style::Line, a);
        let first = match self.rules.lead {
            // Denetleyici telafiyi giriş boyunca açar; bunun için giriş düz çizgi olmalı.
            _ if self.rules.controller => line(self.rules.angle.clamp(5.0, 90.0)),
            Style::Line => line(self.rules.angle.clamp(5.0, 90.0)),
            other => (other, 0.0),
        };
        let small = radius.is_some_and(|r| l > r / 2.0);
        // Çapın dörtte birinden uzun giriş yalnız dik olur ve merkezi geçmez.
        let l = radius.map_or(l, |r| l.min(r));
        let ways: &[(Style, f64)] = if small { &[line(90.0)] } else { &[first, line(45.0), line(25.0), line(90.0)] };
        ways.iter().map(|w| self.shape(p, t, l, w.0, w.1)).find(|x| self.clear(x, true))
    }

    /// Kapanış noktasından fireye çıkış.
    pub fn leave(&self, p: Point, t: Point, corner: bool, want: f64) -> Vec<Move> {
        let (n, w) = (self.normal(t), self.waste());
        for l in [want, want / 2.0] {
            let a = if corner { 0.0 } else { self.rules.angle.clamp(5.0, 90.0).to_radians() };
            let m = if !corner && self.rules.lead == Style::Arc {
                let c = step(p, n, l * FRAC_PI_4.sin());
                Move::Arc { to: turn(p, c, w * FRAC_PI_2), center: c, sweep: w * FRAC_PI_2 }
            } else {
                Move::Line { to: step(step(p, t, l * a.cos()), n, l * a.sin()) }
            };
            if l > 0.05 && self.clear(&Track::new(p, vec![m]).reversed(), false) {
                return vec![m];
            }
        }
        vec![]
    }

    /// Düz yolun başını, önü boşsa geriye uzatır.
    pub fn extend(&self, track: &Track, l: f64) -> Option<Track> {
        let (p, t) = track.at(0.0);
        [1.0, 0.6, 0.35].iter().map(|k| Track::new(step(p, t, -l * k), vec![Move::Line { to: p }])).find(|x| self.clear(x, true))
    }
}

pub fn plate(sheet: &SheetOut) -> Vec<Point> {
    if sheet.outline.len() > 2 {
        return sheet.outline.clone();
    }
    let (w, h) = (sheet.width, sheet.height);
    vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
}

/// Noktanın plaka kenarına uzaklığı.
pub fn to_edge(p: Point, plate: &[Point]) -> f64 {
    (0..plate.len()).map(|i| segment_distance(p, plate[i], plate[(i + 1) % plate.len()])).fold(f64::INFINITY, f64::min)
}
