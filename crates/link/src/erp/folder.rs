//! Alışveriş klasörü: ERP `gelen`e yazar, biz `giden`e. İşlenen ileti `bitti`ye, okunamayan
//! `hata`ya taşınır. Hiçbir dosya silinmez ve üstüne yazılmaz.
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde::{Deserialize, Serialize};

use super::Report;
use crate::{Error, Fault, Result};

/// Okunan en büyük ileti ve çizim.
const MOST: u64 = 64 << 20;
/// Dosya bu kadar süredir değişmediyse yazımı bitmiş sayılır.
const STILL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    Json,
    Xml,
    Csv,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Xml => "xml",
            Self::Csv => "csv",
        }
    }

    pub fn write(self, r: &Report) -> Vec<u8> {
        match self {
            Self::Json => r.json(),
            Self::Xml => r.xml(),
            Self::Csv => r.csv(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bin {
    In,
    Out,
    Done,
    Bad,
}

/// Klasörlerin üç dildeki adları.
const NAMES: [[&str; 3]; 4] = [["gelen", "in", "eingang"], ["giden", "out", "ausgang"], ["bitti", "done", "fertig"], ["hata", "error", "fehler"]];

/// `gelen`de bekleyen bir ileti.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
}

pub struct Folders {
    dirs: [PathBuf; 4],
}

/// Hatanın ayrıntısı hangi klasör veya dosya olduğudur.
fn at(p: &Path, e: io::Error) -> Error {
    Error { detail: p.display().to_string(), ..e.into() }
}

impl Folders {
    /// Var olan alt klasör hangi dilde olursa olsun kullanılır; yoksa `language` sırasındaki adla açılır.
    pub fn open(root: &str, language: usize) -> Result<Self> {
        let root = Path::new(root.trim());
        if !root.is_absolute() {
            return Err(Error::new(Fault::Address, root.display()));
        }
        fs::read_dir(root).map_err(|e| at(root, e))?;
        let mut dirs: [PathBuf; 4] = Default::default();
        for (dir, names) in dirs.iter_mut().zip(NAMES) {
            *dir = match names.iter().map(|n| root.join(n)).find(|p| p.is_dir()) {
                Some(p) => p,
                None => {
                    let p = root.join(names[language.min(2)]);
                    fs::create_dir(&p).map_err(|e| at(&p, e))?;
                    p
                }
            };
        }
        Ok(Self { dirs })
    }

    pub fn at(&self, bin: Bin) -> &Path {
        &self.dirs[bin as usize]
    }

    /// İşlenmeyi bekleyen iletiler, eskiden yeniye. Hâlâ yazılan dosya sonraki bakışa kalır.
    pub fn waiting(&self) -> Result<Vec<Found>> {
        let dir = self.at(Bin::In);
        let mut out = vec![];
        for e in fs::read_dir(dir).map_err(|e| at(dir, e))? {
            let Ok(e) = e else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let kind = Path::new(&name).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !["json", "xml", "csv", "xlsx"].contains(&kind.as_str()) || name.starts_with(['.', '~']) {
                continue;
            }
            // Bağlantı (kısayol) izlenmez: klasörün dışındaki dosya okunmasın.
            let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
            let written = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let still = match SystemTime::now().duration_since(written) {
                Ok(d) => d >= STILL,
                // NAS'ın saati ileri olabilir: süre ölçülemez, boyun değişip değişmediğine bakılır.
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(300));
                    fs::symlink_metadata(e.path()).is_ok_and(|m| m.len() == meta.len() && m.modified().ok() == Some(written))
                }
            };
            if meta.is_file() && still {
                out.push((written, Found { path: e.path(), name }));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        Ok(out.into_iter().map(|x| x.1).collect())
    }

    pub fn read(&self, f: &Found) -> Result<Vec<u8>> {
        load(&f.path)
    }

    /// İletide adı geçen çizim: yalnız `gelen` klasörünün içinden.
    pub fn drawing(&self, file: &str) -> Result<Vec<u8>> {
        load(&self.inside(file)?)
    }

    fn inside(&self, file: &str) -> Result<PathBuf> {
        let bad = || Error::new(Fault::Address, file);
        let parts: Vec<&str> = file.split(['/', '\\']).collect();
        // `..`, sürücü adı, ağ yolu ve Windows'un ek akışları klasörün dışına çıkarır.
        if parts.iter().any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains(':') || p.chars().any(char::is_control)) {
            return Err(bad());
        }
        let root = self.at(Bin::In);
        let path = parts.iter().fold(root.to_path_buf(), |d, p| d.join(p));
        let (real, home) = (fs::canonicalize(&path).map_err(|_| Error::new(Fault::Missing, file))?, fs::canonicalize(root)?);
        if real.starts_with(home) { Ok(real) } else { Err(bad()) }
    }

    /// İşlenen ileti ve yanındaki çizimler taşınır. Alt klasördeki çizim ortak sayılır, yerinde kalır.
    pub fn finish(&self, f: &Found, drawings: &[String], bin: Bin, why: Option<&str>) -> Result<()> {
        let to = free(self.at(bin), &f.name);
        fs::rename(&f.path, &to)?;
        if let Some(why) = why {
            let note = free(self.at(bin), &format!("{}.txt", to.file_name().unwrap_or_default().to_string_lossy()));
            fs::write(note, format!("\u{feff}{}\r\n", why.replace('\n', "\r\n")))?;
        }
        for d in drawings.iter().filter(|d| !d.contains(['/', '\\'])) {
            if let Ok(from) = self.inside(d) {
                fs::rename(from, free(self.at(bin), d)).ok();
            }
        }
        Ok(())
    }

    /// `giden`e yazar: önce geçici ad, sonra gerçek ad; ERP yarım dosya görmez. Dosya zaten oradaysa
    /// (önceki deneme yarıda kaldıysa) yeniden yazılmaz.
    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<PathBuf> {
        let dir = self.at(Bin::Out);
        let to = dir.join(name);
        if fs::read(&to).is_ok_and(|b| b == bytes) {
            return Ok(to);
        }
        if to.exists() {
            return Err(Error::new(Fault::Exists, name));
        }
        let part = dir.join(format!(".{name}.snp"));
        let done = fs::write(&part, bytes).and_then(|()| fs::rename(&part, &to));
        if done.is_err() {
            fs::remove_file(&part).ok();
        }
        done.map_err(|e| at(&to, e))?;
        Ok(to)
    }

    /// Bekleyen iletiyi geri alır: ERP daha okumadıysa dosya `bitti`ye gider.
    pub fn withdraw(&self, name: &str) -> bool {
        let from = self.at(Bin::Out).join(name);
        from.is_file() && fs::rename(&from, free(self.at(Bin::Done), name)).is_ok()
    }
}

fn load(p: &Path) -> Result<Vec<u8>> {
    let size = fs::metadata(p)?.len();
    if size > MOST {
        return Err(Error::new(Fault::Full, format!("{} MB", size >> 20)));
    }
    Ok(fs::read(p)?)
}

/// Aynı ad varsa sayı eklenir.
fn free(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = name.rsplit_once('.').map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    (2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("snp-klasor-{}-{name}", std::process::id()));
        fs::remove_dir_all(&p).ok();
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn old(p: &Path, text: &str) {
        fs::write(p, text).unwrap();
        fs::File::options().write(true).open(p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(9)).unwrap();
    }

    #[test]
    fn folders_keep_their_language() {
        let r = root("dil");
        fs::create_dir(r.join("eingang")).unwrap();
        let f = Folders::open(r.to_str().unwrap(), 0).unwrap();
        assert_eq!((f.at(Bin::In), f.at(Bin::Out), f.at(Bin::Bad)), (&*r.join("eingang"), &*r.join("giden"), &*r.join("hata")));
        // Var olmayan veya tam olmayan yol açılmaz, oluşturulmaz.
        assert_eq!(Folders::open(r.join("yok").to_str().unwrap(), 0).err().unwrap().fault, Fault::Missing);
        assert_eq!(Folders::open("alisveris", 0).err().unwrap().fault, Fault::Address);
        fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn drawings_stay_inside() {
        let r = root("yol");
        let f = Folders::open(r.to_str().unwrap(), 0).unwrap();
        old(&r.join("sir.txt"), "x");
        old(&r.join("gelen/a.dxf"), "a");
        fs::create_dir(r.join("gelen/ortak")).unwrap();
        old(&r.join("gelen/ortak/b.dxf"), "b");
        assert_eq!((f.drawing("a.dxf").unwrap(), f.drawing("ortak\\b.dxf").unwrap()), (b"a".to_vec(), b"b".to_vec()));
        let outside = r.join("sir.txt").to_string_lossy().into_owned();
        for bad in ["../sir.txt", "..\\sir.txt", "ortak/../../sir.txt", "/sir.txt", "\\\\sunucu\\x", "C:sir.txt", "a.dxf:gizli", "./a.dxf", "", &outside] {
            assert_eq!(f.drawing(bad).unwrap_err().fault, Fault::Address, "{bad}");
        }
        assert_eq!(f.drawing("yok.dxf").unwrap_err().fault, Fault::Missing);
        fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn nothing_is_overwritten_or_deleted() {
        let r = root("tasi");
        let f = Folders::open(r.to_str().unwrap(), 0).unwrap();
        for (i, text) in ["ilk", "ikinci"].iter().enumerate() {
            old(&r.join("gelen/is.json"), text);
            old(&r.join("gelen/a.dxf"), "a");
            let w = f.waiting().unwrap();
            assert_eq!(w.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["is.json"]);
            f.finish(&w[0], &["a.dxf".into()], if i == 0 { Bin::Done } else { Bin::Bad }, (i == 1).then_some("neden")).unwrap();
        }
        old(&r.join("gelen/is.json"), "üçüncü");
        f.finish(&f.waiting().unwrap()[0], &[], Bin::Done, None).unwrap();
        let read = |p: &str| fs::read_to_string(r.join(p)).unwrap();
        assert_eq!(
            (read("bitti/is.json"), read("bitti/is (2).json"), read("hata/is.json"), read("bitti/a.dxf")),
            ("ilk".into(), "üçüncü".into(), "ikinci".into(), "a".into())
        );
        assert!(read("hata/is.json.txt").contains("neden"));
        // Hâlâ yazılan, geçici ve başka türden dosyalar beklenir.
        fs::write(r.join("gelen/yeni.json"), "{").unwrap();
        for n in ["~is.json", ".is.json", "is.txt"] {
            old(&r.join("gelen").join(n), "x");
        }
        assert!(f.waiting().unwrap().is_empty());

        // Aynı ileti yeniden yazılmaz; aynı adla başka içerik üstüne yazılmaz.
        f.write("cut-1.json", b"1").unwrap();
        f.write("cut-1.json", b"1").unwrap();
        assert_eq!(f.write("cut-1.json", b"2").unwrap_err().fault, Fault::Exists);
        assert_eq!(fs::read_dir(r.join("giden")).unwrap().count(), 1);
        assert!(f.withdraw("cut-1.json") && !f.withdraw("cut-1.json"));
        assert_eq!(read("bitti/cut-1.json"), "1");
        fs::remove_dir_all(r).unwrap();
    }
}
