//! Dosyaları ayrı süreçte okur: bozuk bir dosya uygulamayı veya diğer dosyaları etkilemez.
use std::{
    collections::HashMap,
    io::BufRead,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use snp_import::{Built, Settings, Style, Unit, build, guess, read};

use crate::messages::{Code, fail};

/// Tek dosya için en uzun süre.
const LIMIT: Duration = Duration::from_secs(90);
const MAX_SIZE: u64 = 300 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Request {
    name: String,
    /// Boşsa birim ve işlemler tahmin edilir.
    settings: Option<Settings>,
}

#[derive(Serialize, Deserialize)]
pub struct Imported {
    pub unit: Unit,
    pub styles: Vec<Style>,
    pub settings: Settings,
    pub built: Built,
}

#[derive(Serialize, Deserialize)]
enum Reply<T> {
    Ok(Box<T>),
    Err(String),
}

#[derive(Serialize, Deserialize)]
pub struct Stroke {
    pub style: usize,
    pub closed: bool,
    pub points: Vec<f32>,
}

/// Dosya inceleme ekranı: çizimin dosyadaki hâli ve onarılmış parçalar, aynı eksende (mm).
#[derive(Serialize, Deserialize)]
pub struct Drawing {
    pub bounds: [f64; 4],
    pub raw: Vec<Stroke>,
    /// Her kopya için dış hat ve delikler.
    pub parts: Vec<Vec<Vec<f32>>>,
}

fn draw(raw: &snp_import::Raw, settings: &Settings) -> Drawing {
    let k = settings.scale;
    let paths: Vec<_> = raw.paths.iter().map(|p| p.transformed(&snp_geom::Affine { m: [[k, 0.0], [0.0, k]], ..snp_geom::Affine::IDENTITY })).collect();
    let bounds = snp_geom::bounds(paths.iter().flat_map(|p| p.flatten(1.0)));
    let tolerance = ((bounds[2] - bounds[0]).max(bounds[3] - bounds[1]) / 5000.0).clamp(0.01, 1.0);
    let flat = |p: &snp_geom::Path, at: [f64; 2]| -> Vec<f32> {
        p.flatten(tolerance).into_iter().flat_map(|q| [(q[0] + at[0]) as f32, (q[1] + at[1]) as f32]).collect()
    };
    let built = build(raw, settings);
    Drawing {
        bounds,
        raw: paths.iter().map(|p| Stroke { style: p.style, closed: p.closed, points: flat(p, [0.0; 2]) }).collect(),
        parts: built
            .parts
            .iter()
            .flat_map(|f| f.at.iter().map(|at| std::iter::once(&f.shape.outer).chain(&f.shape.holes).map(|p| flat(p, *at)).collect()))
            .collect(),
    }
}

/// Alt süreç: ilk satır istek, kalanı dosyanın kendisi. Yanıt JSON'dur.
fn answer<T: Serialize>(mut input: impl BufRead, f: impl FnOnce(snp_import::Raw, Option<Settings>) -> T) -> Vec<u8> {
    let run = || -> Result<T> {
        let mut line = String::new();
        input.read_line(&mut line)?;
        let request: Request = serde_json::from_str(&line)?;
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes)?;
        Ok(f(read(&request.name, &bytes)?, request.settings))
    };
    let reply = match run() {
        Ok(v) => Reply::Ok(Box::new(v)),
        Err(e) => Reply::Err(format!("{e:#}")),
    };
    serde_json::to_vec(&reply).unwrap_or_default()
}

fn guessed(raw: &snp_import::Raw) -> Settings {
    Settings { scale: raw.unit.mm, ops: guess(raw, raw.unit.mm), chain: Default::default() }
}

/// Alt sürecin işi: `import` dosyayı okuyup parçalarını kurar, `draw` inceleme çizimini verir.
pub fn work(mode: &str, input: impl BufRead) -> Option<Vec<u8>> {
    match mode {
        "import" => Some(imported(input)),
        "draw" => Some(answer(input, |raw, settings| draw(&raw, &settings.unwrap_or_else(|| guessed(&raw))))),
        _ => None,
    }
}

fn imported(input: impl BufRead) -> Vec<u8> {
    answer(input, |raw, settings| {
        let settings = settings.unwrap_or_else(|| guessed(&raw));
        let built = build(&raw, &settings);
        Imported { unit: raw.unit, styles: raw.styles, settings, built }
    })
}

/// Kendi yazdığımız küçük tarif (`.sekil`) için ayrı süreç gerekmez.
pub fn here(name: &str, bytes: &[u8]) -> Result<Imported> {
    let raw = read(name, bytes)?;
    let settings = guessed(&raw);
    let built = build(&raw, &settings);
    Ok(Imported { unit: raw.unit, styles: raw.styles, settings, built })
}

pub fn import(exe: &Path, name: &str, bytes: &[u8], settings: Option<Settings>) -> Result<Imported> {
    ask(exe, "import", name, bytes, settings)
}

pub fn drawing(exe: &Path, name: &str, bytes: &[u8], settings: Settings) -> Result<Drawing> {
    ask(exe, "draw", name, bytes, Some(settings))
}

fn ask<T: for<'a> Deserialize<'a>>(exe: &Path, mode: &str, name: &str, bytes: &[u8], settings: Option<Settings>) -> Result<T> {
    let mut header = serde_json::to_vec(&Request { name: name.into(), settings })?;
    header.push(b'\n');
    let out = snp_host::run::ask(exe, mode, &header, bytes, LIMIT).context("alt süreç başlatılamadı")?;
    let out = out.ok_or_else(|| fail(Code::FileSlow, &[]))?;
    match serde_json::from_slice(&out).map_err(|_| fail(Code::FileBroken, &[]))? {
        Reply::Ok(v) => Ok(*v),
        Reply::Err(e) => bail!(match e.as_str() {
            "ai_not_pdf" => fail(Code::AiNotPdf, &[]),
            "pdf_locked" => fail(Code::PdfLocked, &[]),
            "pdf_no_vector" => fail(Code::PdfNoVector, &[]),
            _ => fail(Code::FileUnread, &[&e]),
        }),
    }
}

/// Bir iş listesini çekirdek sayısı kadar iş parçacığıyla yapar; sonuç sırası korunur.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = snp_host::cores().min(items.len());
    if threads < 2 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let work = || {
            let mut own = Vec::new();
            while let Some(i) = Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < items.len()) {
                own.push((i, f(&items[i])));
            }
            own
        };
        let handles: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    out.sort_by_key(|r| r.0);
    out.into_iter().map(|r| r.1).collect()
}

/// Klasör taranırken alınan çizim türleri; ölçüsü en güvenilir olan önce.
pub const KNOWN: [&str; 8] = ["dxf", "dwg", "svg", "lbrn2", "lbrn", "ai", "pdf", "sekil"];

pub fn known(path: &Path) -> bool {
    path.extension().is_some_and(|e| KNOWN.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// Klasörlerin içindeki çizimler ([`KNOWN`]); tek tek verilen dosya türüne bakılmadan alınır.
/// Klasörde aynı adla birkaç biçim varsa (`kapak.dxf`, `kapak.pdf`) yalnız biri alınır.
pub fn expand(paths: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        let rank = |p: &Path| p.extension().and_then(|e| KNOWN.iter().position(|k| e.eq_ignore_ascii_case(k)));
        let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_lowercase());
        let mut best: HashMap<Option<String>, usize> = HashMap::new();
        for p in entries.iter().map(std::fs::DirEntry::path) {
            if let Some(r) = rank(&p) {
                best.entry(stem(&p)).and_modify(|b| *b = r.min(*b)).or_insert(r);
            }
        }
        for e in entries {
            // Bağlantılar izlenmez: döngüye girebilir.
            match e.file_type() {
                Ok(t) if t.is_dir() && depth > 0 => walk(&e.path(), depth - 1, out),
                Ok(t) if t.is_file() && known(&e.path()) && best.get(&stem(&e.path())).copied() == rank(&e.path()) && out.len() < 2000 => out.push(e.path()),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() { walk(p, 6, &mut out) } else { out.push(p.clone()) }
    }
    out
}

pub fn load(path: &Path) -> Result<Vec<u8>> {
    let missing = |_| fail(Code::FileMissing, &[&path.display()]);
    let size = std::fs::metadata(path).map_err(missing)?.len();
    ensure!(size <= MAX_SIZE, fail(Code::FileTooBig, &[&path.display(), &(size >> 20)]));
    std::fs::read(path).map_err(missing)
}

/// `Sol yan_4x.dxf`, `parca (12 adet).dxf`, `flanş x3.dxf` → ad ve adet.
pub fn name_and_count(file: &str) -> (String, Option<u32>) {
    let stem = Path::new(file).file_stem().map_or_else(|| file.to_owned(), |s| s.to_string_lossy().into_owned());
    let trimmed = stem.trim_end_matches([')', ']']);
    let split = trimmed.rfind(|c: char| c.is_whitespace() || "_-([".contains(c));
    let found = split.and_then(|i| {
        let (name, last) = (trimmed[..i].trim_end_matches([' ', '_', '-', '(', '[']), trimmed[i..].trim_start_matches([' ', '_', '-', '(', '[']));
        let last = last.to_lowercase();
        // `12 adet` iki sözcüktür; bir önceki sözcüğe de bakılır.
        if last == "adet" || last == "pcs" {
            let j = name.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |j| j + name[j..].chars().next().map_or(1, char::len_utf8));
            let n = name[j..].parse().ok()?;
            return Some((name[..j].trim_end_matches([' ', '_', '-', '(', '[']).to_owned(), n));
        }
        let digits = last.strip_prefix('x').or_else(|| last.strip_suffix('x')).or_else(|| last.strip_suffix("adet")).or_else(|| last.strip_suffix("pcs"))?;
        Some((name.to_owned(), digits.parse().ok()?))
    });
    match found {
        Some((name, n)) if !name.is_empty() && (1..=10_000).contains(&n) => (name, Some(n)),
        _ => (stem, None),
    }
}

#[cfg(test)]
mod tests {
    use super::{expand, name_and_count};

    #[test]
    fn klasorde_ayni_ad_bir_kez_alinir() {
        let dir = std::env::temp_dir().join(format!("snp-klasor-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("alt")).unwrap();
        for f in ["a.pdf", "A.dxf", "b.pdf", "c.dwg", "c.svg", "d.txt", "liste.csv", "alt/a.pdf"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        let mut found: Vec<_> = expand(std::slice::from_ref(&dir)).iter().map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/")).collect();
        found.sort();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(found, ["A.dxf", "alt/a.pdf", "b.pdf", "c.dwg"]);
    }

    #[test]
    fn dosya_adindan_adet() {
        let f = |s: &str| name_and_count(s);
        assert_eq!(f("Sol yan_4x.dxf"), ("Sol yan".into(), Some(4)));
        assert_eq!(f("parça (12 adet).dxf"), ("parça".into(), Some(12)));
        assert_eq!(f("flanş x3.svg"), ("flanş".into(), Some(3)));
        assert_eq!(f("kapak-8adet.dxf"), ("kapak".into(), Some(8)));
        assert_eq!(f("DN50 PN16.dxf"), ("DN50 PN16".into(), None));
        assert_eq!(f("100x200.dxf"), ("100x200".into(), None));
        assert_eq!(f("plaka 100x200.dxf"), ("plaka 100x200".into(), None));
        assert_eq!(f("rev 2.dxf"), ("rev 2".into(), None));
    }
}
