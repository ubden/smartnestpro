//! Uygulamanın kendi dosyaları. Tarayıcıda gerçek dosya sistemi yoktur; adlar bellekteki bir
//! listeye yazılır, kalıcı olması gerekenleri sayfa tarayıcının kendi deposuna koyar.
use std::{io, path::Path};

#[cfg(not(target_family = "wasm"))]
mod place {
    use super::*;

    pub fn read(path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    pub fn remove(path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    pub fn is_file(path: &Path) -> bool {
        path.is_file()
    }

    pub fn create_dir(path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }
}

#[cfg(target_family = "wasm")]
mod place {
    use super::*;
    use std::{
        collections::BTreeMap,
        path::PathBuf,
        sync::{Mutex, MutexGuard, PoisonError},
    };

    static FILES: Mutex<BTreeMap<PathBuf, Vec<u8>>> = Mutex::new(BTreeMap::new());

    fn files() -> MutexGuard<'static, BTreeMap<PathBuf, Vec<u8>>> {
        FILES.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn missing() -> io::Error {
        io::ErrorKind::NotFound.into()
    }

    pub fn read(path: &Path) -> io::Result<Vec<u8>> {
        files().get(path).cloned().ok_or_else(missing)
    }

    pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
        files().insert(path.into(), bytes.into());
        Ok(())
    }

    pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
        let mut all = files();
        let bytes = all.remove(from).ok_or_else(missing)?;
        all.insert(to.into(), bytes);
        Ok(())
    }

    pub fn remove(path: &Path) -> io::Result<()> {
        files().remove(path).map(drop).ok_or_else(missing)
    }

    pub fn is_file(path: &Path) -> bool {
        files().contains_key(path)
    }

    pub fn create_dir(_: &Path) -> io::Result<()> {
        Ok(())
    }
}

pub use place::{create_dir, is_file, read, remove, rename, write};

/// Önce yanına yazılır, sonra yer değiştirilir: yarım kalan kayıt eski dosyayı bozmaz.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = beside(path);
    let done = write(&temp, bytes).and_then(|()| rename(&temp, path));
    done.inspect_err(|_| drop(remove(&temp)))
}

/// Aynı klasörde, bu sürece özgü geçici ad.
pub fn beside(path: &Path) -> std::path::PathBuf {
    path.with_file_name(format!(".{}.{}.tmp", path.file_name().unwrap_or_default().to_string_lossy(), crate::pid()))
}
