//! Üretilen kodu, onu yazan post'tan bağımsız okur ve takım yoluyla karşılaştırır.
//!
//! Okuyucu bir denetleyici gibi davranır: birim, konum, ilerleme, takım durumu ve Z kalıcıdır.
//! Karşılaştırma hareket harekettir; tek bir fark dosyanın verilmesini engeller.
use std::collections::BTreeMap;
use std::f64::consts::TAU;

use serde::Serialize;
use snp_geom::{Point, dist};

use crate::{
    Kind, Process, Program, Side, Step, Tech, Track,
    path::Move,
    post::{Centre, Dialect, Dwell, Effect, Length, Units},
};

/// Yazılan değerlerin yuvarlanmasından gelen en büyük fark (mm).
const CLOSE: f64 = 0.012;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Denetleyicinin bilmediği sözcük.
    Word,
    TooLong,
    NotAscii,
    Units,
    /// Yayın iki ucu merkeze eşit uzaklıkta değil.
    Radius,
    /// Hareket yoldakinden farklı.
    Path,
    /// Kesilmesi gereken yol eksik ya da fazlası var.
    Count,
    /// Takım yanlış durumda: açıkken boşta hareket, kapalıyken kesim.
    Tool,
    Speed,
    Power,
    Pierce,
    Kerf,
    Depth,
    /// Program bitiş kodu yok veya takım açık kalıyor.
    End,
    Material,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Fault {
    /// Kod satırı (1'den); satıra bağlı değilse 0.
    pub line: usize,
    pub reason: Reason,
    pub text: String,
}

fn fault<T>(line: usize, reason: Reason, text: impl Into<String>) -> Result<T, Fault> {
    Err(Fault { line, reason, text: text.into() })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Feed {
    /// mm/dk
    Value(f64),
    /// Denetleyicideki malzemeden.
    Table,
    None,
}

/// Okunan bir XY hareketi (mm).
#[derive(Clone, Debug)]
pub struct Motion {
    pub line: usize,
    pub rapid: bool,
    pub from: Option<Point>,
    pub to: Move,
    pub tool: Option<Effect>,
    pub power: f64,
    pub z: Option<f64>,
    pub feed: Feed,
    /// M67 ile verilen hız oranı.
    pub rate: f64,
    pub side: Side,
    /// Kerf telafisinin numarası (`D`).
    pub offset: Option<f64>,
    /// Takım açıldıktan sonra, bu hareketten önce beklenen süre (sn).
    pub dwell: f64,
    /// Takımın kaçıncı açılışı.
    pub strike: usize,
}

#[derive(Debug, Default)]
pub struct Listing {
    pub motions: Vec<Motion>,
    pub strikes: usize,
    pub material: Option<u32>,
    /// Denetleyiciye yazılan kerf (mm).
    pub kerf: Option<f64>,
    /// QtPlasmaC geçici malzemesi; uzunluklar mm.
    pub table: BTreeMap<String, f64>,
    /// Malzemeye inişler: satır ve ilerleme.
    pub plunges: Vec<(usize, Feed)>,
}

type Word = (char, f64);

/// Açıklamaları atar, sözcüklere ayırır. `F#<…>` tek sözcüktür ve sayısı NaN'dır.
fn words(line: &str, n: usize) -> Result<(Vec<Word>, Vec<String>), Fault> {
    let mut out = vec![];
    let mut notes = vec![];
    let mut c = line.chars().peekable();
    while let Some(ch) = c.next() {
        match ch {
            ' ' | '\t' | '%' => {}
            ';' => break,
            '(' => {
                let text: String = c.by_ref().take_while(|x| *x != ')').collect();
                notes.push(text);
            }
            'A'..='Z' | '$' => {
                if c.peek() == Some(&'#') {
                    let name: String = c.by_ref().take_while(|x| *x != '>').collect();
                    if name != "#<_hal[plasmac.cut-feed-rate]" || ch != 'F' {
                        return fault(n, Reason::Word, format!("{ch}{name}>"));
                    }
                    out.push((ch, f64::NAN));
                    continue;
                }
                let mut s = String::new();
                while let Some(x) = c.next_if(|x| x.is_ascii_digit() || matches!(x, '.' | '-' | '+')) {
                    s.push(x);
                }
                match s.parse::<f64>() {
                    Ok(v) => out.push((ch, v)),
                    Err(_) => return fault(n, Reason::Word, format!("{ch}{s}")),
                }
            }
            _ => return fault(n, Reason::Word, ch.to_string()),
        }
    }
    Ok((out, notes))
}

/// "M07", "M7" ve "G01", "G1" aynı koddur.
fn same_code(code: &str, w: Word) -> bool {
    let mut c = code.chars();
    c.next() == Some(w.0) && c.as_str().parse::<f64>().is_ok_and(|v| (v - w.1).abs() < 1e-9)
}

pub fn read(code: &str, d: &Dialect) -> Result<Listing, Fault> {
    let mut out = Listing::default();
    let (mut scale, mut motion, mut at): (Option<f64>, Option<u8>, Option<Point>) = (None, None, None);
    let (mut z, mut feed, mut rate, mut side) = (None::<f64>, Feed::None, 1.0, Side::None);
    let (mut tool, mut held, mut power, mut dwell) = (None::<Effect>, None::<Effect>, 0.0, 0.0);
    // Takılı takım, kaydırması uygulandı mı, konum yeni kaydırmayla verildi mi.
    let (mut loaded, mut applied, mut placed) = (None::<f64>, true, true);
    // Seçilen malzemenin yüklenmesi beklendi mi; telafinin numarası.
    let (mut waited, mut offset) = (true, None);
    let mut centre = d.centre;
    let mut ended = 0;
    for (i, line) in code.lines().enumerate() {
        let n = i + 1;
        if !line.is_ascii() || line.chars().any(|c| c.is_ascii_control() && c != '\t') {
            return fault(n, Reason::NotAscii, line);
        }
        if d.limit > 0 && line.len() > d.limit {
            return fault(n, Reason::TooLong, line.len().to_string());
        }
        let (words, notes) = words(line, n)?;
        for t in notes.iter().filter(|t| t.starts_with("o=")) {
            let Some(k) = scale else { return fault(n, Reason::Units, line) };
            let unit = |key: &str| if matches!(key, "kw" | "ph" | "ch" | "fr") { k } else { 1.0 };
            let pair = |p: &str| p.trim().split_once('=').and_then(|(k, v)| Some((k.to_string(), v.parse::<f64>().ok()? * unit(k))));
            out.table = t.split(',').filter_map(pair).collect();
        }
        if words.is_empty() {
            continue;
        }
        if ended > 0 {
            return fault(n, Reason::End, line);
        }
        for w in words.iter().filter(|w| matches!(w.0, 'G' | 'M' | 'T')) {
            if !d.allowed.iter().any(|a| same_code(a, *w)) {
                return fault(n, Reason::Word, format!("{}{}", w.0, w.1));
            }
        }
        let get = |c: char| words.iter().find(|w| w.0 == c).map(|w| w.1);
        let has = |c: char, v: f64| words.iter().any(|w| w.0 == c && (w.1 - v).abs() < 1e-9);
        let only: Vec<char> = words.iter().map(|w| w.0).filter(|c| !matches!(c, 'G' | 'M')).collect();
        if let Some(bad) =
            only.iter().find(|c| !matches!(c, 'X' | 'Y' | 'Z' | 'I' | 'J' | 'F' | 'S' | 'P' | 'Q' | 'L' | 'E' | 'H' | 'D' | 'T' | 'N' | 'O' | '$'))
        {
            return fault(n, Reason::Word, bad.to_string());
        }
        if has('G', 20.0) {
            scale = Some(25.4);
        }
        if has('G', 21.0) {
            scale = Some(1.0);
        }
        if has('G', 90.1) {
            centre = Centre::Absolute;
        }
        if has('G', 91.1) {
            centre = Centre::Incremental;
        }
        if has('G', 40.0) {
            side = Side::None;
        }
        if has('G', 41.0) || has('G', 42.0) {
            side = if has('G', 41.0) { Side::Left } else { Side::Right };
            offset = get('D');
            if d.kerf && out.kerf.is_none() {
                return fault(n, Reason::Kerf, line);
            }
        }
        if has('M', 6.0) {
            (loaded, applied, placed) = (get('T'), d.length.is_none(), false);
        }
        if has('G', 49.0) && loaded.is_some() {
            (applied, placed) = (d.length.is_none(), false);
        }
        for v in 0..4u8 {
            if has('G', f64::from(v)) {
                motion = Some(v);
            }
        }
        if let Some(f) = get('F') {
            feed = match (f.is_nan(), out.table.get("fr"), scale) {
                (true, Some(fr), _) => Feed::Value(*fr),
                (true, ..) => Feed::Table,
                (_, _, Some(k)) => Feed::Value(f * k),
                _ => return fault(n, Reason::Units, line),
            };
        }
        if let Some(s) = get('S') {
            power = s;
        }
        if has('G', 4.0) {
            dwell += match d.dwell {
                Some(Dwell::Millis) => get('P').unwrap_or(0.0) / 1000.0,
                _ => get('P').unwrap_or(0.0),
            };
        }
        if has('M', 190.0) {
            out.material = get('P').map(|p| p as u32);
            // Yeni malzemenin değerleri yüklenene kadar eski ilerleme okunur.
            (waited, feed) = (false, Feed::None);
        }
        if has('M', 66.0) && has('P', 3.0) && has('L', 3.0) {
            waited = true;
        }
        // Hız oranı: E3 kanalı, Q yüzdesi; 0 tam hızdır.
        if (has('M', 67.0) || has('M', 68.0)) && has('E', 3.0) {
            rate = match get('Q') {
                Some(q) if (10.0..=100.0).contains(&q) => q / 100.0,
                Some(0.0) => 1.0,
                _ => return fault(n, Reason::Speed, line),
            };
        }
        // Takımı açıp kapatan kod: tanımdaki sözcüklerin hepsi satırda olmalı.
        let hits = |k: &str| k.split(' ').all(|c| words.iter().any(|w| same_code(c, *w)));
        let effect = d.effects.iter().filter(|(k, _)| hits(k)).max_by_key(|(k, _)| k.len()).map(|(_, e)| *e);
        match effect {
            Some(Effect::Off) => {
                // Malzemenin içinde duran frezeye levha saplanır.
                if tool == Some(Effect::Spindle) && z.is_some_and(|z| z < 0.0) {
                    return fault(n, Reason::Depth, line);
                }
                tool = None;
                held = None;
            }
            Some(Effect::Idle) => held = tool.take(),
            // Kapatmadan önce geri verilir; arada hareket olursa takım açık sayılır.
            Some(Effect::Resume) => tool = held.take(),
            Some(e) => {
                let fits = get('$').is_none_or(|k| k == loaded.unwrap_or(0.0));
                if tool.is_some() || !fits || (e != Effect::Spindle && !(applied && placed)) {
                    return fault(n, Reason::Tool, line);
                }
                if e == Effect::Cut && !waited {
                    return fault(n, Reason::Material, line);
                }
                tool = Some(e);
                out.strikes += 1;
                dwell = 0.0;
            }
            None => {}
        }
        if has('M', 2.0) || has('M', 30.0) {
            ended = n;
        }
        if has('G', 43.0) {
            let Some(h) = get('H') else {
                // G43 X: kerf değeri, hareket değildir.
                let (Some(x), Some(k)) = (get('X'), scale) else { return fault(n, Reason::Kerf, line) };
                out.kerf = Some(x * k);
                continue;
            };
            let right = match d.length {
                Some(Length::Tool) => loaded == Some(h),
                Some(Length::Loaded) => h == 0.0,
                None => false,
            };
            if !right {
                return fault(n, Reason::Tool, line);
            }
            applied = true;
        }
        let (x, y) = (get('X'), get('Y'));
        if let Some(v) = get('Z') {
            let Some(k) = scale else { return fault(n, Reason::Units, line) };
            let v = v * k;
            // Hızlı hareketle malzemeye inilmez; inerken mil dönüyor olmalı.
            let ready = motion == Some(1) && tool == Some(Effect::Spindle) && placed;
            if !applied || v < 0.0 && !ready || x.is_some() || y.is_some() {
                return fault(n, Reason::Depth, line);
            }
            z = Some(v);
            if v < 0.0 {
                out.strikes += 1;
                out.plunges.push((n, feed));
            }
        }
        if x.is_none() && y.is_none() {
            if get('I').is_some() || get('J').is_some() {
                return fault(n, Reason::Path, line);
            }
            continue;
        }
        let (Some(k), Some(m)) = (scale, motion) else { return fault(n, Reason::Units, line) };
        let to = match (x, y, at) {
            (Some(x), Some(y), _) => [x * k, y * k],
            (x, y, Some(p)) => [x.map_or(p[0], |x| x * k), y.map_or(p[1], |y| y * k)],
            _ => return fault(n, Reason::Path, line),
        };
        let step = if m < 2 {
            Move::Line { to }
        } else {
            let Some(from) = at else { return fault(n, Reason::Path, line) };
            let (Some(i), Some(j)) = (get('I'), get('J')) else { return fault(n, Reason::Radius, line) };
            let c = if centre == Centre::Absolute { [i * k, j * k] } else { [from[0] + i * k, from[1] + j * k] };
            let (a, b) = (dist(from, c), dist(to, c));
            // GRBL ve LinuxCNC'nin kabul sınırından daha sıkı.
            if a < 1e-6 || (a - b).abs() > (0.004f64).max(a * 5e-4).min(0.02) {
                return fault(n, Reason::Radius, line);
            }
            let ang = |p: Point| (p[1] - c[1]).atan2(p[0] - c[0]);
            let turn = (ang(to) - ang(from)).rem_euclid(TAU);
            let sweep = match (m, dist(from, to) < 1e-9) {
                (3, true) => TAU,
                (_, true) => -TAU,
                (3, _) => turn,
                _ => turn - TAU,
            };
            Move::Arc { to, center: c, sweep }
        };
        if m > 0 && feed == Feed::None {
            return fault(n, Reason::Speed, line);
        }
        // Kaydırma değişince yalnız iki ekseni de veren hızlı hareket takımı yerine getirir.
        placed = placed || (m == 0 && applied && x.is_some() && y.is_some());
        if m > 0 && !placed {
            return fault(n, Reason::Tool, line);
        }
        out.motions.push(Motion { line: n, rapid: m == 0, from: at, to: step, tool, power, z, feed, rate, side, offset, dwell, strike: out.strikes });
        at = Some(to);
    }
    let end_ok = |l: &str| words(l, 0).is_ok_and(|(w, _)| w.iter().any(|w| same_code(&d.end, *w)));
    if ended == 0 || tool.is_some() || z.is_some_and(|z| z < 0.0) || !code.lines().nth(ended - 1).is_some_and(end_ok) {
        return fault(ended, Reason::End, d.end.clone());
    }
    Ok(out)
}

/// Karşılaştırmanın bilmesi gerekenler.
pub struct Wanted<'a> {
    pub program: &'a Program,
    pub tech: &'a Tech,
    pub safe: f64,
    /// Dalma hızı (mm/dk).
    pub plunge: f64,
    pub units: Units,
}

/// Okunan kod, takım yolunun aynısı mı?
pub fn compare(l: &Listing, d: &Dialect, w: &Wanted) -> Result<(), Fault> {
    let mut m = l.motions.iter().peekable();
    let mut at: Option<Point> = None;
    let spins = d.effects.values().any(|e| *e == Effect::Spindle);
    let near = |a: Point, b: Point| dist(a, b) <= CLOSE;
    let up = |x: &Motion| !spins || x.z.is_some_and(|z| (z - w.safe).abs() < CLOSE);
    values(l, d, w)?;
    let last_line = l.motions.last().map_or(0, |m| m.line);
    let mut strikes = 0;
    for s in &w.program.steps {
        let depths: Vec<Option<f64>> =
            if s.passes.is_empty() { vec![if spins { Some(-w.tech.thickness) } else { None }] } else { s.passes.iter().map(|z| Some(*z)).collect() };
        for (k, z) in depths.iter().enumerate() {
            // 1. Boşta gidiş: aynı duraklar, takım kapalı, Z yukarıda.
            let hops: Vec<Point> = if k == 0 { s.via.iter().copied().chain([s.start]).collect() } else { vec![s.start] };
            for h in hops {
                let Some(x) = m.next_if(|x| x.rapid && near(x.to.to(), h)) else {
                    let line = m.peek().map_or(last_line, |x| x.line);
                    // Zaten orada olunan durak yazılmamış olabilir.
                    if at.is_some_and(|a| near(a, h)) {
                        continue;
                    }
                    return fault(line, Reason::Path, format!("{:.3} {:.3}", h[0], h[1]));
                };
                if (!spins && x.tool.is_some()) || !up(x) {
                    return fault(x.line, Reason::Tool, "G0");
                }
                at = Some(x.to.to());
            }
            // 2. Kesim.
            strikes += 1;
            let first = m.peek().map_or(last_line, |x| x.line);
            let cut = |x: &Motion| -> Result<(), Fault> {
                let tool = match (x.tool, s.kind) {
                    // Markalama çizgisi kesim kafasıyla asla gidilmez: parçayı boydan boya keser.
                    (Some(Effect::Mark), Kind::Mark) => true,
                    (Some(Effect::Cut), kind) => kind != Kind::Mark,
                    (Some(Effect::Beam | Effect::Spindle), _) => true,
                    _ => false,
                };
                if !tool || x.rapid {
                    return fault(x.line, Reason::Tool, "");
                }
                if x.strike != strikes + usize::from(spins) {
                    return fault(x.line, Reason::Count, "");
                }
                if let (Some(max), Some(Effect::Beam)) = (d.power, x.tool) {
                    let want = if s.kind == Kind::Mark { w.tech.mark_power } else { w.tech.power } / 100.0 * max;
                    if (x.power - want).abs() > 0.51 || x.power <= 0.0 {
                        return fault(x.line, Reason::Power, format!("{} {want:.0}", x.power));
                    }
                }
                if x.tool == Some(Effect::Spindle) && w.tech.process == Process::Router {
                    // Duran veya devri başka olan frezeyle kesilmez.
                    if x.power <= 0.0 || d.rpm.is_some_and(|r| (x.power - r).abs() > 0.51) {
                        return fault(x.line, Reason::Power, format!("S{}", x.power));
                    }
                }
                if spins && !x.z.zip(*z).is_some_and(|(a, b)| (a - b).abs() < CLOSE) {
                    return fault(x.line, Reason::Depth, "");
                }
                if x.side != s.side || (s.side != Side::None && x.offset != d.offset) {
                    return fault(x.line, Reason::Kerf, "");
                }
                if d.dwell.is_some() && s.cuts() && (x.dwell - w.tech.pierce).abs() > 0.011 {
                    return fault(x.line, Reason::Pierce, format!("{}", x.dwell));
                }
                Ok(())
            };
            for (list, rate, on) in [(&s.lead, 1.0, true), (&s.path, s.rate, true), (&s.out, s.rate, true), (&s.over, s.rate, false)] {
                if !on && !d.over {
                    continue;
                }
                let start = at.unwrap_or(s.start);
                follow(&mut m, start, list, |x| {
                    if on {
                        cut(x)?;
                    } else if x.tool.is_some() || x.rapid {
                        return fault(x.line, Reason::Tool, "");
                    }
                    speed(x, s, rate, w)
                })?;
                if let Some(p) = list.last() {
                    at = Some(p.to());
                }
            }
            if s.path.is_empty() {
                return fault(first, Reason::Count, "");
            }
        }
    }
    // 3. Sonda yalnız boşta park hareketi olabilir.
    for x in m {
        if !x.rapid || (!spins && x.tool.is_some()) {
            return fault(x.line, Reason::Count, "");
        }
        if !up(x) {
            return fault(x.line, Reason::Depth, "");
        }
    }
    if l.strikes != strikes + usize::from(spins) {
        return fault(0, Reason::Count, format!("{} {strikes}", l.strikes));
    }
    Ok(())
}

/// Denetleyiciye bırakılan değerler: malzeme, kerf ve dalma hızı.
fn values(l: &Listing, d: &Dialect, w: &Wanted) -> Result<(), Fault> {
    let t = w.tech;
    if d.allowed.iter().any(|a| same_code(a, ('M', 190.0))) {
        let number = (t.number > 0).then_some(t.number);
        if l.material != number {
            return fault(0, Reason::Material, format!("{:?} {}", l.material, t.number));
        }
        // Numarası yoksa ve yükseklikleri biliniyorsa geçici malzeme yazılmış olmalı.
        if number.is_none() && t.pierce_height > 0.0 && t.cut_height > 0.0 && t.speed > 0.0 {
            let all = [
                ("kw", t.kerf, CLOSE),
                ("ph", t.pierce_height, CLOSE),
                ("ch", t.cut_height, CLOSE),
                ("pd", t.pierce, 0.011),
                ("fr", t.speed, t.speed * 0.006 + 1.5),
                ("ca", t.amps, 0.51),
                ("cv", t.volts, 0.51),
            ];
            for (key, want, by) in all {
                let got = l.table.get(key).copied();
                if (want > 0.0 || got.is_some()) && got.is_none_or(|v| (v - want).abs() > by) {
                    return fault(0, Reason::Material, format!("{key} {got:?} {want}"));
                }
            }
        }
    }
    let sides = w.program.steps.iter().any(|s| s.side != Side::None);
    if d.kerf && sides && l.kerf.is_none_or(|k| (k - t.kerf).abs() > CLOSE) {
        return fault(0, Reason::Kerf, format!("{:?} {}", l.kerf, t.kerf));
    }
    for (line, feed) in &l.plunges {
        if !matches!(feed, Feed::Value(f) if (f - w.plunge).abs() <= (w.plunge * 0.006).max(if w.units == Units::Inch { 1.5 } else { 0.11 })) {
            return fault(*line, Reason::Speed, format!("{feed:?} {:.1}", w.plunge));
        }
    }
    Ok(())
}

fn speed(x: &Motion, s: &Step, rate: f64, w: &Wanted) -> Result<(), Fault> {
    let ok = match x.feed {
        Feed::Value(f) if f <= 0.0 => false,
        Feed::Value(f) => (f * x.rate - s.speed * rate).abs() <= (s.speed * 0.006).max(if w.units == Units::Inch { 1.5 } else { 0.11 }),
        // Hız denetleyicideki malzemeden: yalnız oran denetlenebilir. Markalama hızı kesiminki olamaz.
        Feed::Table => (x.rate - rate).abs() < 0.006 && s.kind != Kind::Mark,
        Feed::None => false,
    };
    if ok { Ok(()) } else { fault(x.line, Reason::Speed, format!("{:?} {:.1}", x.feed, s.speed * rate)) }
}

/// Beklenen hareketleri sırayla izler; bir hareket birkaç parçaya bölünmüş olabilir.
fn follow<'a>(
    m: &mut std::iter::Peekable<impl Iterator<Item = &'a Motion>>,
    start: Point,
    list: &[Move],
    check: impl Fn(&Motion) -> Result<(), Fault>,
) -> Result<(), Fault> {
    let mut from = start;
    for want in list {
        let long = want.length(from);
        let mut got = Track::new(m.peek().and_then(|x| x.from).unwrap_or(from), vec![]);
        loop {
            let Some(x) = m.next() else { return fault(0, Reason::Count, "") };
            check(x)?;
            got.moves.push(x.to);
            let l = got.length();
            if l > long + CLOSE * 4.0 {
                return fault(x.line, Reason::Path, format!("{:.3} {:.3}", x.to.to()[0], x.to.to()[1]));
            }
            if dist(x.to.to(), want.to()) <= CLOSE && l > long - CLOSE * 4.0 {
                break;
            }
        }
        let line = m.peek().map_or(0, |x| x.line.saturating_sub(1));
        let l = got.length();
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (a, b) = (want.at(from, t), got.at(l * t).0);
            if dist(a, b) > CLOSE * 1.5 {
                return fault(line, Reason::Path, format!("{:.3} {:.3}", b[0], b[1]));
            }
        }
        from = want.to();
    }
    Ok(())
}
