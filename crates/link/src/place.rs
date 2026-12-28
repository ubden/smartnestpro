//! Güvenli yazma: geçici adla yaz, geri oku, karşılaştır, sonra gerçek adını ver. Bağlantı
//! yarıda kesilirse makinede gerçek adla yarım dosya bulunmaz.
use std::{fmt, io, time::Duration};

use serde::{Deserialize, Serialize};

/// Gönderim neden olmadı? Arayüz her birini kendi dilinde anlatır.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    /// Cihaz kapalı, ağ yok veya adres yanlış.
    Unreachable,
    /// Kullanıcı adı veya parola kabul edilmedi.
    Auth,
    /// Sunucu kimliği daha onaylanmadı veya değişti; ayrıntı parmak izidir.
    Untrusted,
    /// Karşı taraf güvenli oturum vermiyor (imzasız veya parolasız paylaşım, şifresiz FTP).
    Insecure,
    /// Hedef klasör yok.
    Missing,
    /// Yazma izni yok.
    Denied,
    /// Yer kalmadı.
    Full,
    /// Aynı adla başka içerikli dosya var.
    Exists,
    /// Cihaz şu an dosya almıyor; örneğin eksenler hareket ediyor.
    Busy,
    /// Geri okunan dosya gönderilenle aynı değil.
    Damaged,
    /// Cihaz isteği geri çevirdi; ayrıntı kendi yanıtıdır.
    Refused,
    /// Adres eksik veya yazımı bozuk.
    Address,
    /// Yanıt alınamadı ve isteğin işlenip işlenmediği anlaşılamıyor; kendiliğinden yinelenmez.
    Unsure,
}

impl Fault {
    /// Kullanıcı bir şey yapmadan, bekleyince geçebilir mi?
    pub fn passes(self) -> bool {
        matches!(self, Self::Unreachable | Self::Busy)
    }
}

#[derive(Clone, Debug)]
pub struct Error {
    pub fault: Fault,
    /// Karşı tarafın veya işletim sisteminin yanıtı; parola hiçbir zaman geçmez.
    pub detail: String,
    /// Karşıda bizim geçici dosyamız kalmış olabilir; sonraki gönderim veya [`clean`] siler.
    pub left: bool,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(fault: Fault, detail: impl fmt::Display) -> Self {
        let detail: String = detail.to_string().chars().filter(|c| !c.is_control() || *c == '\n').take(400).collect();
        Self { fault, detail, left: false }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}: {}", self.fault, self.detail)
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::new(fault(&e), e)
    }
}

fn fault(e: &io::Error) -> Fault {
    use io::ErrorKind as K;
    if let Some(n) = e.raw_os_error().filter(|_| cfg!(windows)) {
        match n {
            // Ağ yolu, ağ adı, sürücü hazır değil, ağ ve bilgisayar ulaşılamaz, zaman aşımı.
            21 | 51 | 53 | 54 | 55 | 59 | 64 | 67 | 71 | 121 | 1222 | 1225 | 1231 | 1232 | 1236 => return Fault::Unreachable,
            // Oturum açılamadı, parola yanlış, hesap kapalı, aynı sunucuya başka adla bağlı.
            86 | 1219 | 1326..=1331 | 1907 | 1909 | 2202 => return Fault::Auth,
            // Windows parolasız, imzasız veya SMB1 isteyen paylaşımı açmıyor.
            384 | 1240 | 1265 | 1272 | -1_073_700_864..=-1_073_700_860 => return Fault::Insecure,
            39 | 112 | 1295 => return Fault::Full,
            32 | 33 => return Fault::Busy,
            _ => {}
        }
    }
    match e.kind() {
        K::NotFound => Fault::Missing,
        K::PermissionDenied | K::ReadOnlyFilesystem => Fault::Denied,
        K::StorageFull | K::QuotaExceeded | K::FileTooLarge => Fault::Full,
        K::ResourceBusy | K::ExecutableFileBusy => Fault::Busy,
        K::InvalidInput | K::InvalidFilename => Fault::Address,
        _ => Fault::Unreachable,
    }
}

/// Karşıdaki dosya.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    No,
    Bytes(Vec<u8>),
    /// Var ama içeriği okunamıyor; boyu biliniyorsa yazılı.
    Unread(Option<u64>),
}

/// Bir hedefin dosya işlemleri. Başka hiçbir istek yoktur; bkz. kitaplığın değişmez kuralı.
pub(crate) trait Place {
    fn read(&mut self, name: &str) -> Result<Found>;
    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()>;
    /// Hedef ad boştayken çağrılır.
    fn rename(&mut self, from: &str, to: &str) -> Result<()>;
    /// Yalnız kendi yazdığımız dosyalar için.
    fn remove(&mut self, name: &str) -> Result<()>;

    /// Eski dosyanın yerine geçer (kullanıcı onayladıysa). Yeni ad verilemezse eskisi geri gelir.
    fn replace(&mut self, from: &str, to: &str) -> Result<()> {
        let old = temporary(to, "BAK");
        if self.read(&old)? != Found::No {
            self.remove(&old)?;
        }
        self.rename(to, &old)?;
        if let Err(e) = self.rename(from, to) {
            self.rename(&old, to).ok();
            return Err(e);
        }
        self.remove(&old).ok();
        Ok(())
    }

    /// Yeniden adlandırma bilmeyen cihaz: gerçek adla yazılır, yarım kalanı kendisi siler.
    fn direct(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// Aynı içerik zaten oradaydı; hiçbir şey yazılmadı.
    pub same: bool,
    /// Geri okunup karşılaştırıldı.
    pub checked: bool,
}

/// Aynı hedef ad için hep aynı geçici ad: yarıda kalan denemenin artığını sonraki deneme ezer.
/// Kısa ve büyük harfli; 8+3 harften uzununu tanımayan denetleyiciler var.
pub(crate) fn temporary(name: &str, extension: &str) -> String {
    let sum = name.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    format!("SN{:06X}.{extension}", sum & 0x00ff_ffff)
}

/// Ad tek başına bir dosya adı olmalı; yol taşıyan ad başka klasöre yazdırırdı.
pub(crate) fn proper(name: &str) -> Result<()> {
    let bad = name.trim().is_empty() || name == "." || name == ".." || name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'));
    if bad { Err(Error::new(Fault::Address, name)) } else { Ok(()) }
}

fn verify(place: &mut dyn Place, name: &str, bytes: &[u8]) -> Result<bool> {
    match place.read(name)? {
        Found::Bytes(b) if b == bytes => Ok(true),
        Found::Unread(size) if size.is_none_or(|s| s == bytes.len() as u64) => Ok(false),
        Found::No => Err(Error::new(Fault::Damaged, "0")),
        Found::Bytes(b) => Err(Error::new(Fault::Damaged, format!("{} / {}", b.len(), bytes.len()))),
        Found::Unread(s) => Err(Error::new(Fault::Damaged, format!("{} / {}", s.unwrap_or(0), bytes.len()))),
    }
}

pub(crate) fn send(place: &mut dyn Place, name: &str, bytes: &[u8], overwrite: bool) -> Result<Sent> {
    proper(name)?;
    let old = place.read(name)?;
    match &old {
        Found::Bytes(b) if b == bytes => {
            // Önceki "üstüne yaz" son adımda koptuysa eski dosyanın yedeği kalmıştır.
            if overwrite && !place.direct() {
                place.remove(&temporary(name, "BAK")).ok();
            }
            return Ok(Sent { same: true, checked: true });
        }
        Found::No => {}
        _ if overwrite => {}
        Found::Bytes(b) => return Err(Error::new(Fault::Exists, b.len())),
        Found::Unread(s) => return Err(Error::new(Fault::Exists, s.map_or_else(String::new, |s| s.to_string()))),
    }
    let work = if place.direct() { name.to_owned() } else { temporary(name, "TMP") };
    let mut run = || -> Result<bool> {
        place.write(&work, bytes)?;
        let checked = verify(place, &work, bytes)?;
        if !place.direct() {
            if old == Found::No { place.rename(&work, name)? } else { place.replace(&work, name)? }
        }
        Ok(checked)
    };
    match run() {
        Ok(checked) => {
            // Önceki "üstüne yaz" denemesi adlar değişirken koptuysa eski dosya yedek adıyla kalmıştır.
            if overwrite && old == Found::No && !place.direct() {
                place.remove(&temporary(name, "BAK")).ok();
            }
            Ok(Sent { same: false, checked })
        }
        Err(mut e) => {
            // Bağlantı koptuysa silinemez; hata bunu da taşır.
            e.left = place.remove(&work).is_err();
            Err(e)
        }
    }
}

/// Bağlantıyı dener: küçük bir dosya yazar, geri okur ve siler.
pub(crate) fn test(place: &mut dyn Place) -> Result<()> {
    let name = temporary("deneme", "TMP");
    let bytes = b"SmartNestPro\r\n";
    let done = place.write(&name, bytes).and_then(|()| verify(place, &name, bytes));
    let gone = place.remove(&name);
    done?;
    gone
}

/// Büyük dosyada ve yavaş denetleyicide işin en çok sürebileceği zaman.
pub(crate) fn patience(size: usize) -> Duration {
    Duration::from_secs(60 + size as u64 / 10_000)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// Belirli bir işlemde kopan hedef.
    #[derive(Default)]
    pub struct Shelf {
        pub files: BTreeMap<String, Vec<u8>>,
        pub fail: Option<(&'static str, usize)>,
        pub gone: bool,
        pub spoil: bool,
        pub blind: bool,
        pub direct: bool,
        pub log: Vec<String>,
    }

    impl Shelf {
        fn step(&mut self, what: &'static str, name: &str) -> Result<()> {
            self.log.push(format!("{what} {name}"));
            if let Some((w, n)) = &mut self.fail
                && *w == what
            {
                *n -= 1;
                if *n == 0 {
                    self.gone = true;
                }
            }
            if self.gone { Err(Error::new(Fault::Unreachable, "koptu")) } else { Ok(()) }
        }
    }

    impl Place for Shelf {
        fn read(&mut self, name: &str) -> Result<Found> {
            self.step("read", name)?;
            Ok(match self.files.get(name) {
                None => Found::No,
                Some(b) if self.blind => Found::Unread(Some(b.len() as u64)),
                Some(b) => Found::Bytes(b.clone()),
            })
        }

        fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
            let ok = self.step("write", name);
            let end = if ok.is_ok() && !self.spoil { bytes.len() } else { bytes.len() / 2 };
            self.files.insert(name.into(), bytes[..end].into());
            ok
        }

        fn rename(&mut self, from: &str, to: &str) -> Result<()> {
            self.step("rename", to)?;
            assert!(!self.files.contains_key(to), "üstüne adlandırma: {to}");
            let b = self.files.remove(from).ok_or_else(|| Error::new(Fault::Missing, from))?;
            self.files.insert(to.into(), b);
            Ok(())
        }

        fn remove(&mut self, name: &str) -> Result<()> {
            self.step("remove", name)?;
            self.files.remove(name).map(drop).ok_or_else(|| Error::new(Fault::Missing, name))
        }

        fn direct(&self) -> bool {
            self.direct
        }
    }

    #[test]
    fn target_name_never_holds_half_a_file() {
        let old = b"G21\nM30\n".to_vec();
        for overwrite in [false, true] {
            for (what, times) in [("read", 4), ("write", 1), ("rename", 2), ("remove", 1)] {
                for n in 1..=times {
                    let mut p = Shelf { fail: Some((what, n)), ..Default::default() };
                    if overwrite {
                        p.files.insert("N-0001.nc".into(), old.clone());
                    }
                    let new = vec![b'X'; 5000];
                    let r = send(&mut p, "N-0001.nc", &new, overwrite);
                    let now = p.files.get("N-0001.nc");
                    assert!(now.is_none_or(|b| *b == new || *b == old), "{what} {n}: {:?}", p.log);
                    assert!(r.is_err() || now == Some(&new), "{what} {n}");
                    // Bağlantı gelince aynı gönderim sonuca ulaşır; geçici dosya kalmaz.
                    (p.gone, p.fail) = (false, None);
                    send(&mut p, "N-0001.nc", &new, overwrite).unwrap();
                    assert_eq!(p.files.get("N-0001.nc"), Some(&new));
                    assert_eq!(p.files.len(), 1, "{what} {n}: {:?}", p.files.keys());
                }
            }
        }
    }

    #[test]
    fn other_content_is_never_overwritten_silently() {
        let mut p = Shelf::default();
        p.files.insert("a.nc".into(), b"eski".to_vec());
        assert_eq!(send(&mut p, "a.nc", b"yeni", false).unwrap_err().fault, Fault::Exists);
        assert_eq!(p.log, ["read a.nc"]);
        assert_eq!(send(&mut p, "a.nc", b"eski", false).unwrap(), Sent { same: true, checked: true });
        assert_eq!(send(&mut p, "a.nc", b"yeni", true).unwrap(), Sent { same: false, checked: true });
        assert_eq!(p.files.into_iter().collect::<Vec<_>>(), [("a.nc".to_owned(), b"yeni".to_vec())]);
    }

    #[test]
    fn damaged_copy_does_not_get_the_real_name() {
        for direct in [false, true] {
            let mut p = Shelf { spoil: true, direct, ..Default::default() };
            assert_eq!(send(&mut p, "a.nc", b"0123456789", false).unwrap_err().fault, Fault::Damaged);
            assert!(p.files.is_empty());
        }
        let mut p = Shelf { spoil: true, blind: true, ..Default::default() };
        assert_eq!(send(&mut p, "a.nc", b"0123456789", false).unwrap_err().fault, Fault::Damaged);
        let mut p = Shelf { blind: true, ..Default::default() };
        assert_eq!(send(&mut p, "a.nc", b"0123456789", false).unwrap(), Sent { same: false, checked: false });
    }

    #[test]
    fn names_with_a_path_are_refused() {
        for name in ["../a.nc", "a/b.nc", "a\\b.nc", "C:a.nc", "", "..", "a\n.nc"] {
            assert_eq!(send(&mut Shelf::default(), name, b"x", true).unwrap_err().fault, Fault::Address, "{name}");
        }
        assert_eq!(temporary("N-0001.nc", "TMP").len(), 12);
    }

    #[test]
    fn test_leaves_nothing_behind() {
        let mut p = Shelf::default();
        test(&mut p).unwrap();
        assert!(p.files.is_empty());
    }
}
