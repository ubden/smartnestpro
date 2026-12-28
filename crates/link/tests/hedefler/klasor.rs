use std::{fs, path::Path};

use snp_link::{Fault, Kind, Link, send, test};

use crate::{stranger, work};

fn folder(path: &Path) -> Link {
    Link { kind: Kind::Folder, path: path.to_string_lossy().into_owned(), ..Default::default() }
}

fn contract(path: &Path) {
    let link = folder(path);
    let put = |name: &str, bytes: &[u8], over: bool| send(&link, "", name, bytes, over, &work());
    let names = || fs::read_dir(path).unwrap().count();
    test(&link, "").unwrap();
    assert_eq!(names(), 0);
    let name = "N-0001 Şanlıurfa çöp kovası.dxf";
    assert!(put(name, b"bir", false).unwrap().checked);
    assert!(put(name, b"bir", false).unwrap().same);
    assert_eq!(put(name, b"iki", false).unwrap_err().fault, Fault::Exists);
    assert_eq!(fs::read(path.join(name)).unwrap(), b"bir");
    put(name, b"iki", true).unwrap();
    assert_eq!(fs::read(path.join(name)).unwrap(), b"iki");
    assert_eq!(names(), 1);
}

#[test]
fn local_folder() {
    let dir = work().join("klasör");
    fs::create_dir_all(&dir).unwrap();
    contract(&dir);
    fs::remove_dir_all(&dir).unwrap();
}

/// Ağ yolu: bu bilgisayarın yönetim paylaşımı. Paylaşım kapalıysa (bazı CI makineleri) atlanır.
#[cfg(windows)]
#[test]
fn network_folder() {
    let dir = work().join("ag");
    fs::create_dir_all(&dir).unwrap();
    let text = dir.to_string_lossy().into_owned();
    let unc = format!("\\\\localhost\\{}$\\{}", &text[..1], &text[3..]);
    if fs::metadata(&unc).is_err() {
        eprintln!("ağ paylaşımı yok, atlandı: {unc}");
        return;
    }
    contract(Path::new(&unc));
    stranger(&folder(Path::new(&format!("\\\\localhost\\olmayan-paylasim-{}\\x", std::process::id()))), "", Fault::Unreachable);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wrong_folders() {
    stranger(&folder(Path::new("goreli/yol")), "", Fault::Address);
    stranger(&folder(Path::new("")), "", Fault::Address);
    stranger(&folder(&work().join("yok-boyle-klasor")), "", Fault::Missing);
    let file = work().join("dosya.txt");
    fs::create_dir_all(work()).unwrap();
    fs::write(&file, b"x").unwrap();
    stranger(&folder(&file), "", Fault::Missing);
}

/// Makinenin programı dosyayı açık tutuyorsa eski dosya yerinde kalır ve geçici dosya silinir.
#[cfg(windows)]
#[test]
fn file_open_elsewhere() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = work().join("kilitli");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.nc"), b"eski").unwrap();
    // Okumaya izin verir, silmeye ve adlandırmaya vermez.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("a.nc")).unwrap();
    let e = send(&folder(&dir), "", "a.nc", b"yeni", true, &work()).unwrap_err();
    assert!(matches!(e.fault, Fault::Busy | Fault::Denied), "{e}");
    assert!(!e.left);
    drop(held);
    assert_eq!(fs::read(dir.join("a.nc")).unwrap(), b"eski");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    send(&folder(&dir), "", "a.nc", b"yeni", true, &work()).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}
