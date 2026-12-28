//! Paketin imzası. Biçim OpenSSH'ınkidir: ortak, SmartNestPro olmadan da Windows, macOS ve
//! Linux'ta hazır bulunan `ssh-keygen` ile denetler.
use russh::keys::{Algorithm, HashAlg, PrivateKey, ssh_key::LineEnding};

use crate::Signed;

const SPACE: &str = "smartnestpro";

/// Yeni özel anahtar; yalnız kasada saklanır.
pub fn create() -> String {
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("Ed25519 anahtarı üretilir");
    key.to_openssh(LineEnding::LF).map(|k| k.to_string()).unwrap_or_default()
}

pub fn sign(key: &str, bytes: &[u8]) -> Option<Signed> {
    let key = PrivateKey::from_openssh(key).ok()?;
    let signature = key.sign(SPACE, HashAlg::Sha512, bytes).ok()?.to_pem(LineEnding::LF).ok()?;
    let public = key.public_key();
    Some(Signed { signature, key: public.to_openssh().ok()? + "\n", print: public.fingerprint(HashAlg::Sha256).to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_is_checked_by_openssh_rules() {
        let key = create();
        let s = sign(&key, b"ozet").unwrap();
        let public = russh::keys::PublicKey::from_openssh(s.key.trim()).unwrap();
        let sig: russh::keys::ssh_key::SshSig = s.signature.parse().unwrap();
        public.verify(SPACE, b"ozet", &sig).unwrap();
        assert!(public.verify(SPACE, b"baska", &sig).is_err());
        assert!(s.print.starts_with("SHA256:"));
        // Windows Kimlik Bilgisi Yöneticisi 1280 harften uzununu almaz.
        assert!(key.len() < 1200, "{}", key.len());
        assert!(sign("bozuk", b"").is_none());
    }
}
