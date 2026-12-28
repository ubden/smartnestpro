//! Parolalar işletim sisteminin kasasında durur: Windows Kimlik Bilgisi Yöneticisi, macOS
//! Anahtar Zinciri, Linux Secret Service. Kasası olmayan Linux'ta yalnız program açıkken bellekte
//! kalır; dosyaya hiçbir zaman yazılmaz.
use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

const SERVICE: &str = "SmartNestPro";

static MEMORY: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn memory() -> MutexGuard<'static, BTreeMap<String, String>> {
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Testler gerçek kasaya dokunmaz.
fn entry(name: &str) -> Option<keyring::v1::Entry> {
    if std::env::var_os("SNP_KASA").is_some_and(|v| v == "bellek") {
        return None;
    }
    keyring::v1::Entry::new(SERVICE, name).ok()
}

/// Parolayı saklar; `false`: kasa yok, program kapanınca unutulacak.
pub fn set(name: &str, secret: &str) -> bool {
    let kept = entry(name).is_some_and(|e| e.set_password(secret).is_ok());
    if kept {
        memory().remove(name);
    } else {
        memory().insert(name.into(), secret.into());
    }
    kept
}

pub fn get(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    memory().get(name).cloned().or_else(|| entry(name)?.get_password().ok())
}

pub fn remove(name: &str) {
    if name.is_empty() {
        return;
    }
    memory().remove(name);
    if let Some(e) = entry(name) {
        e.delete_credential().ok();
    }
}

#[cfg(test)]
mod tests {
    /// Elle: `SNP_KASA=gercek cargo test -p snp-link -- --ignored gercek_kasa`. İşletim sisteminin
    /// kasasına bir deneme kaydı yazar, okur ve siler.
    #[test]
    #[ignore]
    fn gercek_kasa() {
        let (name, secret) = (format!("deneme-{}", std::process::id()), "Çöp ğüş ß 123");
        let (kept, here) = (super::set(&name, secret), super::memory().contains_key(&name));
        let found = super::get(&name);
        super::remove(&name);
        assert!(kept && !here, "kasa yok");
        assert_eq!(found.as_deref(), Some(secret));
        assert_eq!(super::get(&name), None);
    }
}
