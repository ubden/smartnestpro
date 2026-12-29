//! Dosyayı atölyedeki yerine ulaştırır: ağ klasörü, FTP, SFTP, makine denetleyicisi, etiket yazıcısı.
//! Atölye ekranını da yerel ağda sunar ([`serve`]).
//!
//! Makinenin durumunu da okur ([`watch`]).
//!
//! Değişmez kural: makineye yalnız dosya gönderilir, dosya ve durum okunur. Makineyi başlatan, durduran, eksen
//! oynatan veya G-kodu satırı çalıştıran hiçbir istek bu kitaplıkta yoktur ve eklenmez.
mod name;

#[cfg(not(target_family = "wasm"))]
pub mod cert;
#[cfg(not(target_family = "wasm"))]
pub mod erp;
#[cfg(not(target_family = "wasm"))]
mod folder;
#[cfg(not(target_family = "wasm"))]
mod ftp;
#[cfg(not(target_family = "wasm"))]
mod http;
#[cfg(not(target_family = "wasm"))]
pub mod masso;
#[cfg_attr(target_family = "wasm", allow(dead_code))]
mod place;
#[cfg(not(target_family = "wasm"))]
pub mod serve;
#[cfg(not(target_family = "wasm"))]
mod sftp;
#[cfg(not(target_family = "wasm"))]
pub mod sign;
#[cfg(not(target_family = "wasm"))]
mod tls;
#[cfg(not(target_family = "wasm"))]
pub use tls::print;
#[cfg(not(target_family = "wasm"))]
pub mod vault;
pub mod watch;

pub use name::{Case, Naming, SHORTEST, Values, plain};
pub use place::{Error, Fault, Found, Result, Sent};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Bu bilgisayardaki veya ağdaki klasör; girişi işletim sistemi yapar.
    #[default]
    Folder,
    Ftp,
    /// FTP, bağlandıktan sonra şifrelenir (AUTH TLS).
    Ftps,
    /// FTP, baştan şifreli (genellikle 990).
    FtpsImplicit,
    Sftp,
    Fluidnc,
    Grblhal,
    Duet,
    /// Aynı bilgisayardaki MASSO Link üzerinden.
    Masso,
    /// Ağ yazıcısı: bayt olduğu gibi gönderilir (genellikle 9100).
    Raw,
}

impl Kind {
    /// Kendi ağ geçidi olmayan türlerde 0.
    pub fn port(self) -> u16 {
        match self {
            Self::Folder | Self::Masso => 0,
            Self::Ftp | Self::Ftps => 21,
            Self::FtpsImplicit => 990,
            Self::Sftp => 22,
            Self::Fluidnc | Self::Grblhal | Self::Duet => 80,
            Self::Raw => 9100,
        }
    }
}

/// Bir makineye veya ortağa giden yol. Parola burada durmaz; `secret` onun kasadaki adıdır.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub kind: Kind,
    pub host: String,
    /// 0: türün alışılmış kapısı.
    pub port: u16,
    pub user: String,
    /// Dosyanın konacağı klasör.
    pub path: String,
    pub secret: String,
    /// SFTP özel anahtar dosyası; doluysa `secret` onun parolasıdır.
    pub key: String,
    /// Kullanıcının onayladığı sunucu kimliği (SHA-256 parmak izi).
    pub pin: String,
    /// MASSO Link'teki makine kimliği.
    pub machine: String,
    /// Kart yerine denetleyicinin kendi belleği (FluidNC, grblHAL).
    pub flash: bool,
}

impl Link {
    pub fn port(&self) -> u16 {
        if self.port == 0 { self.kind.port() } else { self.port }
    }

    /// Adresi yazılmış mı?
    pub fn ready(&self) -> bool {
        match self.kind {
            Kind::Folder => !self.path.trim().is_empty(),
            Kind::Masso => !self.machine.trim().is_empty(),
            _ => !self.host.trim().is_empty(),
        }
    }

    /// Adres yalnız bilgisayar adı veya IP'dir; yapıştırılan `http://…/` sadeleşir.
    pub fn host(&self) -> Result<&str> {
        address(&self.host)
    }
}

fn address(typed: &str) -> Result<&str> {
    let h = typed.trim();
    let h = h.split_once("://").map_or(h, |x| x.1).trim_end_matches('/').trim_matches(['[', ']']);
    let ok = !h.is_empty() && h.chars().all(|c| c.is_alphanumeric() || "-._:%".contains(c)) && (!h.contains(':') || h.parse::<std::net::Ipv6Addr>().is_ok());
    if ok { Ok(h) } else { Err(Error::new(Fault::Address, h)) }
}

#[cfg(not(target_family = "wasm"))]
mod run {
    use std::{io::Write, net::Shutdown, path::Path};

    use crate::{Error, Fault, Found, Kind, Link, Result, Sent, folder::Folder, ftp, http, masso, place, place::Place, sftp::Sftp};

    fn open(link: &Link, password: &str) -> Result<Box<dyn Place>> {
        Ok(match link.kind {
            Kind::Folder => Box::new(Folder::open(link)?),
            Kind::Ftp | Kind::Ftps | Kind::FtpsImplicit => Box::new(ftp::Ftp::open(link, password)?),
            Kind::Sftp => Box::new(Sftp::open(link, password)?),
            Kind::Fluidnc => Box::new(http::Fluidnc::open(link, password)?),
            Kind::Grblhal => Box::new(http::Grblhal::open(link, password)?),
            Kind::Duet => Box::new(http::Duet::open(link, password)?),
            Kind::Masso | Kind::Raw => return Err(Error::new(Fault::Refused, "")),
        })
    }

    /// Dosyayı hedefe koyar. `overwrite` yalnız kullanıcı "üstüne yaz" dediyse; `work`: MASSO için
    /// geçici kopyanın yeri.
    pub fn send(link: &Link, password: &str, name: &str, bytes: &[u8], overwrite: bool, work: &Path) -> Result<Sent> {
        match link.kind {
            Kind::Masso => masso::send(link, name, bytes, overwrite, work),
            Kind::Raw => {
                let mut s = ftp::reach(link.host()?, link.port())?;
                // Yarıda koptuysa etiketlerin bir bölümü basılmış olabilir; kendiliğinden yinelenmez.
                s.write_all(bytes).and_then(|()| s.flush()).and_then(|()| s.shutdown(Shutdown::Write)).map_err(|e| Error::new(Fault::Refused, e))?;
                Ok(Sent { same: false, checked: false })
            }
            _ => place::send(&mut *open(link, password)?, name, bytes, overwrite),
        }
    }

    /// Bağlantıyı dener: yazılabilir yerlerde küçük bir dosya yazıp siler, yazıcıya yalnız bağlanır.
    pub fn test(link: &Link, password: &str) -> Result<()> {
        match link.kind {
            Kind::Masso => masso::test(link),
            Kind::Raw => ftp::reach(link.host()?, link.port()).map(drop),
            _ => place::test(&mut *open(link, password)?),
        }
    }

    /// Gönderilmiş dosyanın karşıdaki hâli; hiçbir şey yazılmaz.
    pub fn look(link: &Link, password: &str, name: &str) -> Result<Found> {
        place::proper(name)?;
        if matches!(link.kind, Kind::Masso | Kind::Raw) { Ok(Found::Unread(None)) } else { open(link, password)?.read(name) }
    }

    /// Yarıda kalıp vazgeçilen gönderimin geçici dosyasını siler.
    pub fn clean(link: &Link, password: &str, name: &str) -> Result<()> {
        if matches!(link.kind, Kind::Masso | Kind::Raw) {
            return Ok(());
        }
        let mut p = open(link, password)?;
        if p.direct() { Ok(()) } else { p.remove(&place::temporary(name, "TMP")) }
    }
}

#[cfg(not(target_family = "wasm"))]
pub use run::{clean, look, send, test};

/// Tarayıcıdaki demoda ağ bağlantısı yoktur; aynı adlar derlensin diye boş karşılıkları.
#[cfg(target_family = "wasm")]
mod none {
    use std::path::Path;

    use crate::{Error, Fault, Found, Link, Result, Sent};

    fn no<T>() -> Result<T> {
        Err(Error::new(Fault::Refused, ""))
    }

    pub fn send(_: &Link, _: &str, _: &str, _: &[u8], _: bool, _: &Path) -> Result<Sent> {
        no()
    }

    pub fn test(_: &Link, _: &str) -> Result<()> {
        no()
    }

    pub fn look(_: &Link, _: &str, _: &str) -> Result<Found> {
        no()
    }

    pub fn clean(_: &Link, _: &str, _: &str) -> Result<()> {
        no()
    }

    pub mod masso {
        pub fn machines(_: &crate::Link) -> crate::Result<Vec<()>> {
            super::no()
        }
    }

    pub mod sign {
        pub fn create() -> String {
            String::new()
        }

        pub fn sign(_: &str, _: &[u8]) -> Option<super::super::Signed> {
            None
        }
    }

    pub mod vault {
        pub fn set(_: &str, _: &str) -> bool {
            false
        }

        pub fn get(_: &str) -> Option<String> {
            None
        }

        pub fn remove(_: &str) {}
    }
}

#[cfg(target_family = "wasm")]
pub use none::{clean, look, masso, send, sign, test, vault};

/// Paketin özet listesine atılan imza.
pub struct Signed {
    /// OpenSSH biçiminde; `ssh-keygen -Y` ile denetlenir.
    pub signature: String,
    pub key: String,
    /// Ortağa telefonla okunabilecek parmak izi.
    pub print: String,
}
