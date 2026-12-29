//! Her hedef türü sahte bir sunucuyla aynı sözleşmeden geçer: dosya bütün ulaşır, başka içerik
//! sessizce ezilmez, yarıda kopan gönderim makinede gerçek adla yarım dosya bırakmaz.
mod ftp;
mod http;
mod izle;
mod klasor;
mod masso;
mod sftp;

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use snp_link::{Fault, Kind, Link, Sent, clean, send, test};

#[derive(Default)]
pub struct State {
    pub files: BTreeMap<String, Vec<u8>>,
    pub log: Vec<String>,
    /// Yüklemenin ortasında bağlantı kopar; sonra hiçbir bağlantı kabul edilmez.
    pub cut: bool,
    pub gone: bool,
    pub full: bool,
}

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<State>>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn names(&self) -> Vec<String> {
        self.lock().files.keys().cloned().collect()
    }
}

pub const PASSWORD: &str = "dogru-parola";

pub fn work() -> PathBuf {
    std::env::temp_dir().join(format!("snp-link-{}", std::process::id()))
}

fn put(link: &Link, name: &str, bytes: &[u8], overwrite: bool) -> snp_link::Result<Sent> {
    send(link, PASSWORD, name, bytes, overwrite, &work())
}

/// `at`: sunucudaki tam ad.
pub fn contract(link: &Link, state: &Shared, at: impl Fn(&str) -> String, name: &str) {
    let long: Vec<u8> = (0..300_000_u32).map(|i| if i % 40 == 39 { b'\n' } else { b'A' + (i % 23) as u8 }).collect();
    let kind = link.kind;

    test(link, PASSWORD).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
    assert_eq!(state.names(), Vec::<String>::new(), "{kind:?}: deneme iz bıraktı");

    let sent = put(link, name, &long, false).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
    assert_eq!(sent, Sent { same: false, checked: true }, "{kind:?}");
    assert_eq!(state.lock().files.get(&at(name)), Some(&long), "{kind:?}: {:?}", state.names());
    assert_eq!(state.names().len(), 1);

    assert!(put(link, name, &long, false).unwrap().same, "{kind:?}");
    let e = put(link, name, b"G21\nM30\n", false).unwrap_err();
    assert_eq!(e.fault, Fault::Exists, "{kind:?}: {e}");
    assert_eq!(state.lock().files.get(&at(name)), Some(&long));
    assert!(!put(link, name, b"G21\nM30\n", true).unwrap().same);
    assert_eq!(state.lock().files.get(&at(name)).map(Vec::as_slice), Some(b"G21\nM30\n".as_slice()), "{kind:?}");
    assert_eq!(state.names(), [at(name)], "{kind:?}");

    // Bağlantı yüklemenin ortasında kopar.
    let other = "N-0002.nc";
    state.lock().cut = true;
    let e = put(link, other, &long, false).unwrap_err();
    assert!(e.fault.passes(), "{kind:?}: {e}");
    assert!(!state.names().contains(&at(other)), "{kind:?}: yarım dosya gerçek adla duruyor");
    let e = put(link, other, &long, false).unwrap_err();
    assert_eq!(e.fault, Fault::Unreachable, "{kind:?}: {e}");
    {
        let mut s = state.lock();
        (s.cut, s.gone) = (false, false);
    }
    if e.left || state.names().len() > 1 {
        clean(link, PASSWORD, other).ok();
        assert_eq!(state.names(), [at(name)], "{kind:?}: vazgeçilen gönderimin artığı");
    }
    put(link, other, &long, false).unwrap();
    assert_eq!(state.names().len(), 2, "{kind:?}: {:?}", state.names());

    // Yer kalmadı.
    state.lock().full = true;
    let e = put(link, "N-0003.nc", &long, false).unwrap_err();
    assert_eq!(e.fault, Fault::Full, "{kind:?}: {e}");
    state.lock().full = false;
    assert_eq!(state.names().len(), 2, "{kind:?}: {:?}", state.names());

    let forbidden = ["/command", "rr_gcode", "/machine/code", "cyclestart", "feedhold", "restart", "SITE"];
    for line in &state.lock().log {
        assert!(!forbidden.iter().any(|f| line.contains(f)), "{kind:?}: {line}");
    }
}

pub fn stranger(link: &Link, password: &str, fault: Fault) {
    let e = test(link, password).unwrap_err();
    assert_eq!(e.fault, fault, "{:?}: {e}", link.kind);
    assert!(!e.detail.contains(password) || password.is_empty(), "parola hata iletisine geçti: {e}");
}

/// Makineyi çalıştıran adresler kaynak kodda da bulunmaz.
#[test]
fn source_has_no_machine_commands() {
    let mut left = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
    let mut read = 0;
    while let Some(path) = left.pop() {
        if path.is_dir() {
            left.extend(std::fs::read_dir(&path).unwrap().map(|f| f.unwrap().path()));
            continue;
        }
        read += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for word in ["/command", "gcode?", "rr_gcode", "/machine/code", "cyclestart", "feedhold", "/restart", "/load", "/drop"] {
                assert!(!line.contains(word), "{}: {line}", path.display());
            }
            // Durum okuyanlarda ayar değiştiren, röle açan, GRBL'i sürdüren, durduran veya sıfırlayan söz de yoktur.
            let watching = path.components().any(|c| c.as_os_str() == "watch");
            for word in ["Switch.", "/relay", "/light", "\"set ", "set {", "b\"~", "b\"!", "\\x18", "\\x8", "\\x9", "$", "POST", "PUT"] {
                assert!(!watching || !line.contains(word), "{}: {line}", path.display());
            }
        }
    }
    assert!(read > 10, "yalnız {read} dosya tarandı");
}

#[test]
fn unreachable_and_bad_addresses() {
    // Kapalı bir kapı: önce bağlanıp bırakılır, sonra kimse dinlemez.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    for kind in [Kind::Ftp, Kind::Ftps, Kind::FtpsImplicit, Kind::Sftp, Kind::Fluidnc, Kind::Grblhal, Kind::Duet, Kind::Raw] {
        let link = Link { kind, host: "127.0.0.1".into(), port, ..Default::default() };
        stranger(&link, "gizli-parola", Fault::Unreachable);
        for host in ["", "a b", "x/../y", "kullanici@sunucu"] {
            stranger(&Link { host: host.into(), ..link.clone() }, "gizli-parola", Fault::Address);
        }
    }
    assert_eq!(Link { host: " http://192.168.1.20/ ".into(), ..Default::default() }.host().unwrap(), "192.168.1.20");
    assert_eq!(Link { host: "[fe80::1]".into(), ..Default::default() }.host().unwrap(), "fe80::1");
}
