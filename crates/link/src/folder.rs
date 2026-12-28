//! Bu bilgisayardaki veya ağdaki klasör. Ağ girişini işletim sistemi yapar; parola sorulmaz.
use std::{fs, io, io::Write, path::PathBuf, time::Duration};

use crate::{
    Link,
    place::{Error, Fault, Found, Place, Result},
};

pub struct Folder(PathBuf);

/// Virüs tarayıcısı veya makinenin programı yeni dosyayı bir an kilitleyebilir.
fn patient<T>(mut f: impl FnMut() -> io::Result<T>) -> Result<T> {
    let mut left = 5;
    loop {
        match f().map_err(Error::from) {
            Err(e) if left > 0 && matches!(e.fault, Fault::Busy | Fault::Denied) => {
                left -= 1;
                std::thread::sleep(Duration::from_millis(120));
            }
            r => return r,
        }
    }
}

impl Folder {
    pub fn open(link: &Link) -> Result<Self> {
        let path = PathBuf::from(link.path.trim());
        if !path.is_absolute() {
            return Err(Error::new(Fault::Address, link.path.trim()));
        }
        let meta = fs::metadata(&path)?;
        if meta.is_dir() { Ok(Self(path)) } else { Err(Error::new(Fault::Missing, path.display())) }
    }
}

impl Place for Folder {
    fn read(&mut self, name: &str) -> Result<Found> {
        match fs::read(self.0.join(name)) {
            Ok(b) => Ok(Found::Bytes(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // Klasörün kendisi gittiyse "dosya yok" sayılmaz.
                fs::metadata(&self.0)?;
                Ok(Found::No)
            }
            Err(e) => match fs::metadata(self.0.join(name)) {
                Ok(m) if m.is_file() => Ok(Found::Unread(Some(m.len()))),
                _ => Err(e.into()),
            },
        }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        patient(|| {
            let mut f = fs::File::create(self.0.join(name))?;
            f.write_all(bytes)?;
            f.sync_all()
        })
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let to = self.0.join(to);
        // İşletim sistemi var olanın üstüne sessizce yazar.
        if fs::symlink_metadata(&to).is_ok() {
            return Err(Error::new(Fault::Exists, to.display()));
        }
        patient(|| fs::rename(self.0.join(from), &to))
    }

    fn replace(&mut self, from: &str, to: &str) -> Result<()> {
        patient(|| fs::rename(self.0.join(from), self.0.join(to)))
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        patient(|| fs::remove_file(self.0.join(name)))
    }
}
