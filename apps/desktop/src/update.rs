//! GitHub'daki son sürüm: sorma, indirme, özetini doğrulama ve kurulumu başlatma.
//!
//! Yalnız kullanıcı izin verdiyse veya kendisi istediyse çağrılır. İstekte sürüm, dosya veya
//! firma bilgisi yoktur. İndirilen dosya GitHub'ın bildirdiği SHA-256 özetine uymazsa silinir.
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

const LATEST: &str = "https://api.github.com/repos/ubden/smartnestpro/releases/latest";
/// Kurulum yalnız bu adresin altından indirilir.
const FILES: &str = "https://github.com/ubden/smartnestpro/releases/download/";
/// Kurulum dosyasının akla yatkın en büyük boyu.
const MOST: u64 = 600 << 20;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Release {
    pub version: String,
    /// Bu bilgisayardakinden yeni mi?
    pub newer: bool,
    pub notes: String,
    /// Uygulama kendisi indirip kurabiliyorsa dosyanın boyu (bayt).
    pub size: Option<u64>,
    #[serde(skip)]
    pub file: Option<File>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// Arayüzün metne çevirdiği hata adı ve ayrıntısı.
#[derive(Debug, Serialize)]
pub struct Failed {
    code: &'static str,
    detail: String,
}

pub fn failed(code: &'static str, detail: impl ToString) -> Failed {
    Failed { code, detail: detail.to_string() }
}

/// `1.2.3`; ön sürüm (`-beta`) aynı numaralı sürümden eskidir.
fn number(v: &str) -> Option<([u64; 3], bool)> {
    let v = v.trim().trim_start_matches('v');
    let v = v.split_once('+').map_or(v, |(v, _)| v);
    let (core, pre) = v.split_once('-').map_or((v, false), |(c, _)| (c, true));
    let mut parts = core.split('.').map(|x| x.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some((out, !pre))
}

fn newer(there: &str, here: &str) -> bool {
    number(there).zip(number(here)).is_some_and(|(a, b)| a > b)
}

/// Microsoft Store'dan mı kuruldu? Onu Store günceller; uygulama GitHub'a sormaz.
pub fn from_store() -> bool {
    std::env::current_exe().is_ok_and(|e| store_folder(&e))
}

/// Store paketinin kökünde, programın yanında bildirim dosyası durur.
fn store_folder(exe: &Path) -> bool {
    cfg!(windows) && exe.with_file_name("AppxManifest.xml").is_file()
}

/// Yalnız kurulmuş Windows uygulaması kendini günceller; kurulumsuz kopyada ve diğer sistemlerde indirme sayfası açılır.
fn wanted(version: &str) -> Option<String> {
    let installed = std::env::current_exe().is_ok_and(|e| e.with_file_name("uninstall.exe").is_file());
    (cfg!(all(windows, target_arch = "x86_64")) && installed).then(|| format!("SmartNestPro_{version}_x64-setup.exe"))
}

fn read(body: &str, here: &str, wanted: Option<&str>) -> Option<Release> {
    let v: Value = serde_json::from_str(body).ok()?;
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_owned();
    number(&version)?;
    let file = v["assets"].as_array().into_iter().flatten().find(|a| wanted.is_some_and(|w| a["name"] == w)).and_then(|a| {
        let url = a["browser_download_url"].as_str()?;
        let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?;
        let size = a["size"].as_u64()?;
        let sound = url.starts_with(FILES) && sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()) && (1..=MOST).contains(&size);
        sound.then(|| File { name: a["name"].as_str().unwrap_or_default().into(), url: url.into(), size, sha256: sha256.to_ascii_lowercase() })
    });
    let notes = v["body"].as_str().unwrap_or_default().chars().take(6000).collect();
    Some(Release { newer: newer(&version, here), size: file.as_ref().map(|f| f.size), version, notes, file })
}

fn agent(limit: Duration) -> ureq::Agent {
    // İkinci çağrıda zaten kuruludur. `ring` seçildi, çünkü `aws-lc-rs` bütün sistemlerde C derleyicisi ister;
    // kuantum sonrası anahtar değişimi yoktur, indirilen dosya zaten özetiyle denetlenir.
    #[allow(deprecated)]
    rustls::crypto::ring::default_provider().install_default().ok();
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().https_only(true).tls_config(tls).user_agent("SmartNestPro").timeout_global(Some(limit)).build().into()
}

/// Son sürüm. `None`: henüz yayımlanmış sürüm yok.
pub fn latest() -> Result<Option<Release>, Failed> {
    latest_for(env!("CARGO_PKG_VERSION"))
}

fn latest_for(here: &str) -> Result<Option<Release>, Failed> {
    let mut r = match agent(Duration::from_secs(20)).get(LATEST).header("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(failed("offline", e)),
    };
    let body = r.body_mut().with_config().limit(4 << 20).read_to_string().map_err(|e| failed("offline", e))?;
    let version = serde_json::from_str::<Value>(&body).ok().and_then(|v| Some(v["tag_name"].as_str()?.trim_start_matches('v').to_owned())).unwrap_or_default();
    read(&body, here, wanted(&version).as_deref()).map(Some).ok_or_else(|| failed("unreadable", "tag_name"))
}

/// Akışı dosyaya yazar; boy veya özet tutmuyorsa dosyayı siler.
fn store(from: &mut dyn Read, file: &File, to: &Path, step: &mut dyn FnMut(f64)) -> Result<(), Failed> {
    let mut write = || -> Result<(), Failed> {
        let mut out = std::fs::File::create(to).map_err(|e| failed("disk", e))?;
        let (mut hash, mut done, mut told, mut buffer) = (Sha256::new(), 0_u64, 0_u64, vec![0; 1 << 16]);
        loop {
            let n = from.read(&mut buffer).map_err(|e| failed("offline", e))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > file.size {
                return Err(failed("damaged", format!("> {} B", file.size)));
            }
            hash.update(&buffer[..n]);
            out.write_all(&buffer[..n]).map_err(|e| failed("disk", e))?;
            if done * 100 / file.size > told {
                told = done * 100 / file.size;
                step(told as f64 / 100.0);
            }
        }
        out.sync_all().map_err(|e| failed("disk", e))?;
        let found = hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>();
        if done != file.size || found != file.sha256 {
            return Err(failed("damaged", format!("{done} B, sha256 {found}")));
        }
        Ok(())
    };
    write().inspect_err(|_| drop(std::fs::remove_file(to)))
}

/// İndirir ve doğrular; kurulum dosyasının yolunu döndürür.
pub fn fetch(file: &File, step: &mut dyn FnMut(f64)) -> Result<PathBuf, Failed> {
    let dir = std::env::temp_dir().join("SmartNestPro-guncelleme");
    std::fs::create_dir_all(&dir).map_err(|e| failed("disk", e))?;
    let mut r = agent(Duration::from_secs(1800)).get(&file.url).call().map_err(|e| failed("offline", e))?;
    let to = dir.join(&file.name);
    store(&mut r.body_mut().with_config().limit(file.size + 1).reader(), file, &to, step)?;
    Ok(to)
}

/// Kurulumu bekleyip uygulamayı açan komut. `/P` yalnız ilerlemeyi gösterir, `/UPDATE` silinmiş kısayolları geri getirmez.
///
/// Kurulumun kendi `/R` (yeniden aç) anahtarı kullanılmaz: her Windows'ta çalışmıyor ve kurulum
/// yarıda kalırsa uygulama kapalı kalıyordu. Böyle, eski sürüm de olsa her durumda geri açılır.
fn line(setup: &Path, app: &Path) -> String {
    format!(r#"/D /S /C "start "" /wait "{}" /P /UPDATE & start "" "{}"""#, setup.display(), app.display())
}

/// Kurulumu başlatır; bitince `app` açılır.
#[cfg(windows)]
pub fn install(setup: &Path, app: &Path) -> Result<(), Failed> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let shell = std::env::var_os("SystemRoot").map_or("cmd.exe".into(), |r| Path::new(&r).join(r"System32\cmd.exe"));
    std::process::Command::new(shell).raw_arg(line(setup, app)).creation_flags(NO_WINDOW).spawn().map(drop).map_err(|e| failed("disk", e))
}

/// Öteki sistemlerde paket yöneticisi veya indirme sayfası kullanılır (bkz. `wanted`).
#[cfg(not(windows))]
pub fn install(setup: &Path, app: &Path) -> Result<(), Failed> {
    Err(failed("disk", line(setup, app)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "SmartNestPro_1.1.0_x64-setup.exe";

    fn body(url: &str, digest: &str) -> String {
        serde_json::json!({ "tag_name": "v1.1.0", "body": "Yenilikler", "assets": [
            { "name": "SmartNestPro_1.1.0_amd64.deb", "size": 5, "browser_download_url": format!("{FILES}v1.1.0/x.deb"), "digest": digest },
            { "name": NAME, "size": 3, "browser_download_url": url, "digest": digest },
        ] })
        .to_string()
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(newer("v1.10.0", "1.9.9") && newer("1.0.0", "1.0.0-beta.2") && newer("2.0.0", "1.99.99"));
        assert!(!newer("1.0.0", "1.0.0") && !newer("1.0.0-rc.1", "1.0.0") && !newer("0.9.0", "1.0.0") && !newer("yeni", "1.0.0") && !newer("1.0", "0.9.0"));
    }

    #[test]
    fn only_our_own_checked_file_is_offered() {
        let (good, sha) = (format!("{FILES}v1.1.0/{NAME}"), format!("sha256:{}", "ab".repeat(32)));
        let r = read(&body(&good, &sha), "1.0.0", Some(NAME)).unwrap();
        assert!(r.newer && r.size == Some(3) && r.file.unwrap().name == NAME && r.notes == "Yenilikler");
        // Özeti olmayan, başka yerden gelen veya bu sisteme ait olmayan dosya kurulmaz; sürüm yine bildirilir.
        for (url, digest, name) in [
            (good.as_str(), "", Some(NAME)),
            (good.as_str(), "sha256:12", Some(NAME)),
            ("https://github.com/baska/depo/releases/download/v1.1.0/x.exe", sha.as_str(), Some(NAME)),
            (good.as_str(), sha.as_str(), None),
        ] {
            let r = read(&body(url, digest), "1.0.0", name).unwrap();
            assert!(r.newer && r.file.is_none() && r.size.is_none(), "{url} {digest}");
        }
        assert!(read("{}", "1.0.0", None).is_none() && read("<html>", "1.0.0", None).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_store_package_is_recognised() {
        let dir = std::env::temp_dir().join(format!("snp store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("smartnestpro.exe");
        assert!(!store_folder(&exe));
        std::fs::write(dir.join("AppxManifest.xml"), "<Package/>").unwrap();
        assert!(store_folder(&exe));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn the_app_opens_again_after_setup() {
        let dir = std::env::temp_dir().join(format!("snp guncelleme-{}", std::process::id()));
        let odd = dir.join("kur & aç");
        std::fs::create_dir_all(&odd).unwrap();
        // Kurulum yerine bu test programının kopyası: `/P /UPDATE` adlı test olmadığı için hemen biter.
        let (setup, app, seen) = (odd.join("kur.exe"), dir.join("uygulama.cmd"), dir.join("acildi.txt"));
        std::fs::copy(std::env::current_exe().unwrap(), &setup).unwrap();
        // Tek satır: klasör silinince `cmd` ikinci satırı okuyamaz ve açık kalırdı.
        std::fs::write(&app, "@echo acildi>\"%~dp0acildi.txt\"&exit\r\n").unwrap();
        install(&setup, &app).unwrap();
        let opened = (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            seen.is_file()
        });
        assert!(opened);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Elle: `SNP_KURULUM=…-setup.exe SNP_UYGULAMA=…\smartnestpro.exe cargo test -p smartnestpro -- --ignored gercek`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn gercek_kurulum() {
        let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
        install(&path("SNP_KURULUM"), &path("SNP_UYGULAMA")).unwrap();
    }

    /// Elle: yayımlanan sürümü GitHub'dan sorar, indirir, doğrular ve kurar. Test programı, kurulu eski
    /// sürümün klasörüne kopyalanıp oradan `--ignored gercek_guncelleme --nocapture` ile çalıştırılır.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn gercek_guncelleme() {
        let r = latest_for("0.9.0").unwrap().unwrap();
        println!("{} yeni={} boy={:?}", r.version, r.newer, r.size);
        assert!(r.newer);
        let setup = fetch(&r.file.unwrap(), &mut |_| ()).unwrap();
        println!("indi ve özeti tuttu: {}", setup.display());
        install(&setup, &std::env::current_exe().unwrap().with_file_name("smartnestpro.exe")).unwrap();
    }

    #[test]
    fn a_damaged_download_is_deleted() {
        let dir = std::env::temp_dir().join(format!("snp-guncelleme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join("kur.exe");
        let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned();
        let file = File { name: "kur.exe".into(), url: String::new(), size: 3, sha256 };
        let mut last = 0.0;
        store(&mut &b"abc"[..], &file, &to, &mut |f| last = f).unwrap();
        assert!(last == 1.0 && std::fs::read(&to).unwrap() == b"abc");
        for bad in [&b"abd"[..], b"ab", b"abcd", b""] {
            assert_eq!(store(&mut &*bad, &file, &to, &mut |_| ()).unwrap_err().code, "damaged");
            assert!(!to.exists());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
