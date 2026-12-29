//! Makinenin durumunu okur: çalışıyor mu, hangi program, yüzde kaçta, ne kadar elektrik çekiyor.
//!
//! Buradaki hiçbir istek makineyi başlatmaz, durdurmaz, ayarını değiştirmez. Her bağdaştırıcı yalnız
//! kendi dosyasının başında yazılı soruları sorar; bunu testler sahte makinelere gelen istekten denetler.
//!
//! grblHAL bilerek yoktur: ona ağdan bağlanmak kod akışını yeni bağlantıya geçirir ve süren kesimi
//! bitirir. Soru sormadan, yalnız bağlanarak bile zarar verilir.
use serde::{Deserialize, Serialize};

#[cfg(not(target_family = "wasm"))]
mod duet;
#[cfg(not(target_family = "wasm"))]
mod fluidnc;
#[cfg(not(target_family = "wasm"))]
mod linuxcnc;
#[cfg(not(target_family = "wasm"))]
mod masso;
#[cfg(not(target_family = "wasm"))]
mod mtconnect;
#[cfg(not(target_family = "wasm"))]
mod shelly;

use crate::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reader {
    #[default]
    None,
    /// Makinenin veya atölyenin MTConnect aracısı.
    Mtconnect,
    Fluidnc,
    Duet,
    /// Aynı bilgisayardaki MASSO Link üzerinden.
    Masso,
    /// `linuxcncrsh`.
    Linuxcnc,
    /// Akım ölçer: yalnız güç ve enerji; hangi plakanın kesildiğini bilemez.
    Shelly,
}

impl Reader {
    pub fn port(self) -> u16 {
        match self {
            Self::None | Self::Masso => 0,
            Self::Mtconnect => 5000,
            Self::Fluidnc => 23,
            Self::Linuxcnc => 5007,
            Self::Duet | Self::Shelly => 80,
        }
    }

    /// İki okuma arasındaki süre (sn).
    pub fn every(self) -> u64 {
        match self {
            Self::Fluidnc => 1,
            Self::Shelly => 3,
            _ => 2,
        }
    }
}

/// Durumun okunduğu yer. Parola burada durmaz; `secret` onun kasadaki adıdır.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub kind: Reader,
    pub host: String,
    /// 0: türün alışılmış kapısı.
    pub port: u16,
    /// FluidNC'nin web kapısı; cihazın gerçekten FluidNC olduğu oradan anlaşılır. 0: 80.
    pub web: u16,
    pub user: String,
    pub secret: String,
    /// MTConnect aygıtının adı, MASSO Link'teki makine kimliği veya Shelly ölçüm kanalı. Boşsa tek olan.
    pub device: String,
    /// MASSO Link'in klasörü; boşsa bilinen yerlere bakılır.
    pub path: String,
    /// Shelly: bu güçten (W) sonrası çalışıyor sayılır. 0: yalnız enerji okunur.
    pub watts: f64,
}

impl Source {
    pub fn port(&self) -> u16 {
        if self.port == 0 { self.kind.port() } else { self.port }
    }

    /// Okunacak yer yazılmış mı?
    pub fn ready(&self) -> bool {
        match self.kind {
            Reader::None => false,
            Reader::Masso => !self.device.trim().is_empty(),
            _ => !self.host.trim().is_empty(),
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn base(&self, port: u16) -> Result<String> {
        let host = crate::address(&self.host)?;
        Ok(if host.contains(':') { format!("http://[{host}]:{port}") } else { format!("http://{host}:{port}") })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Kaynak da bilmiyor: makine kapalı veya aracı makineye ulaşamıyor.
    #[default]
    Unknown,
    Idle,
    Running,
    /// Program yarıda bekliyor: besleme durduruldu, takım isteniyor, kapı açık.
    Paused,
    Fault,
}

/// Bir okumada görülen.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Reading {
    pub state: State,
    /// Çalışan, boşta ise en son çalışan veya yüklü duran program; klasörü atılmış dosya adı.
    pub program: String,
    pub line: Option<u64>,
    /// Dosyanın ne kadarı okundu (0–100).
    pub percent: Option<f64>,
    /// Program sonuna kadar gitti mi? Kaynak bunu söyleyemiyorsa yok.
    pub finished: Option<bool>,
    /// Makinenin kendi arıza yazısı.
    pub fault: String,
    pub watts: Option<f64>,
    /// Sayacın toplamı (Wh); cihaz sıfırlanırsa küçülebilir.
    pub energy: Option<f64>,
}

/// Aracının veya ölçerin tanıdığı makine, kanal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// Açık okuma yolu.
pub trait Watch: Send {
    fn read(&mut self) -> Result<Reading>;

    /// Kullanıcının seçebileceği makineler; seçim gerekmiyorsa boş.
    fn devices(&mut self) -> Result<Vec<Device>> {
        Ok(vec![])
    }
}

/// `/sd/isler/N-0001.nc` → `N-0001.nc`.
pub fn leaf(path: &str) -> &str {
    path.trim().rsplit(['/', '\\', ':']).next().unwrap_or_default().trim()
}

/// "Bitti" bilgisini söylemeyen denetleyicide son görülenden çıkarır: dosya sonuna kadar okunmuş ve
/// makine çalışırken boşa geçmişse program bitmiştir. Bekleme veya arızadan boşa geçiş bitiş sayılmaz.
#[cfg_attr(target_family = "wasm", allow(dead_code))]
#[derive(Default)]
struct Ending {
    program: String,
    percent: f64,
    before: State,
    finished: Option<bool>,
}

#[cfg_attr(target_family = "wasm", allow(dead_code))]
impl Ending {
    /// Bu orandan sonrası dosyanın sonudur; okuma aralığında son satırlar kaçabilir.
    const FULL: f64 = 99.0;

    fn step(&mut self, mut r: Reading) -> Reading {
        match r.state {
            State::Running | State::Paused => {
                if r.program.is_empty() {
                    // Dosya bitti, son hareketler sürüyor; yüzde artık gelmez.
                    if self.finished.is_none() && self.before != State::Idle && self.before != State::Unknown {
                        r.program.clone_from(&self.program);
                        r.percent = r.percent.or((!self.program.is_empty()).then_some(self.percent));
                    }
                } else {
                    self.program.clone_from(&r.program);
                }
                self.percent = r.percent.unwrap_or(0.0);
                self.finished = None;
            }
            State::Idle if self.before == State::Running => {
                self.finished = (self.percent >= Self::FULL).then_some(true);
            }
            _ => {}
        }
        if r.state == State::Idle {
            if r.program.is_empty() {
                r.program.clone_from(&self.program);
            }
            // Bu arada başka dosya yüklenmişse bitiş ona ait değildir.
            r.finished = self.finished.filter(|_| r.program == self.program);
        }
        if r.state != State::Unknown {
            self.before = r.state;
        }
        r
    }
}

#[cfg(not(target_family = "wasm"))]
pub fn open(source: &Source, password: &str) -> Result<Box<dyn Watch>> {
    Ok(match source.kind {
        Reader::None => return Err(crate::Error::new(crate::Fault::Address, "")),
        Reader::Mtconnect => Box::new(mtconnect::Agent::open(source)?),
        Reader::Fluidnc => Box::new(fluidnc::Fluidnc::open(source)?),
        Reader::Duet => Box::new(duet::Duet::open(source, password)?),
        Reader::Masso => Box::new(masso::Masso::open(source)?),
        Reader::Linuxcnc => Box::new(linuxcnc::Linuxcnc::open(source, password)?),
        Reader::Shelly => Box::new(shelly::Shelly::open(source, password)?),
    })
}

#[cfg(target_family = "wasm")]
pub fn open(_: &Source, _: &str) -> Result<Box<dyn Watch>> {
    Err(crate::Error::new(crate::Fault::Refused, ""))
}

/// Bir kez okur; seçilmesi gereken makine varsa durum "bilinmiyor", liste dolu döner.
pub fn test(source: &Source, password: &str) -> Result<(Reading, Vec<Device>)> {
    let mut w = open(source, password)?;
    let devices = w.devices()?;
    if source.device.trim().is_empty() {
        match &devices[..] {
            // MASSO makineyi hep kimliğiyle ister.
            [one] if source.kind == Reader::Masso => w = open(&Source { device: one.id.clone(), ..source.clone() }, password)?,
            // Ölçerde seçim yapılmadıysa toplam okunur.
            [_, _, ..] if source.kind != Reader::Shelly => return Ok((Reading::default(), devices)),
            _ => {}
        }
    }
    Ok((w.read()?, devices))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(state: State, program: &str, percent: Option<f64>) -> Reading {
        Reading { state, program: program.into(), percent, ..Default::default() }
    }

    #[test]
    fn leaf_names() {
        assert_eq!(leaf("/sd/isler/N-0001.nc"), "N-0001.nc");
        assert_eq!(leaf("0:/gcodes/N-0001.nc"), "N-0001.nc");
        assert_eq!(leaf("C:\\işler\\Çöp kovası.nc "), "Çöp kovası.nc");
        assert_eq!(leaf(""), "");
    }

    #[test]
    fn end_is_told_from_the_last_sight() {
        // Dosya bitince ad ve yüzde kesilir, makine biraz daha çalışır, sonra boşa geçer.
        let mut e = Ending::default();
        e.step(seen(State::Running, "a.nc", Some(40.0)));
        e.step(seen(State::Running, "a.nc", Some(99.6)));
        assert_eq!(e.step(seen(State::Running, "", None)).program, "a.nc");
        let r = e.step(seen(State::Idle, "", None));
        assert_eq!((r.program.as_str(), r.finished), ("a.nc", Some(true)));
        // Boşta kaldıkça aynı şey söylenir; yeni programla unutulur.
        assert_eq!(e.step(seen(State::Idle, "", None)).finished, Some(true));
        assert_eq!(e.step(seen(State::Running, "b.nc", Some(0.0))).finished, None);
        // Yarıda boşa geçti.
        assert_eq!(e.step(seen(State::Idle, "", None)).finished, None);
    }

    #[test]
    fn stopped_programs_are_not_finished() {
        for middle in [State::Paused, State::Fault] {
            let mut e = Ending::default();
            e.step(seen(State::Running, "a.nc", Some(99.9)));
            e.step(seen(middle, "a.nc", Some(99.9)));
            assert_eq!(e.step(seen(State::Idle, "", None)).finished, None, "{middle:?}");
        }
        // Bekledi, sürdü, bitti.
        let mut e = Ending::default();
        e.step(seen(State::Running, "a.nc", Some(50.0)));
        e.step(seen(State::Paused, "a.nc", Some(50.0)));
        e.step(seen(State::Running, "a.nc", Some(100.0)));
        assert_eq!(e.step(seen(State::Idle, "a.nc", Some(0.0))).finished, Some(true));
        // Bitince başka dosya yüklendi.
        assert_eq!(e.step(seen(State::Idle, "b.nc", Some(0.0))).finished, None);
        // Hiç çalışırken görülmeyen dosya bitmiş sayılmaz.
        assert_eq!(Ending::default().step(seen(State::Idle, "a.nc", Some(100.0))).finished, None);
    }
}
