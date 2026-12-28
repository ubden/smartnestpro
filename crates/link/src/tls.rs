//! Atölyedeki sunucuların sertifikası çoğunlukla kendinden imzalıdır. İşletim sisteminin
//! tanıdığı sertifika kabul edilir; tanımadığını kullanıcı parmak iziyle bir kez onaylar ve
//! sonra yalnız aynı sertifika geçer.
use std::sync::{Arc, Mutex, PoisonError};

use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{CryptoProvider, ring, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use sha2::{Digest, Sha256};

use crate::place::{Error, Fault, Result};

pub struct Trust {
    pin: String,
    stranger: Arc<Mutex<Option<String>>>,
}

#[derive(Debug)]
struct Verifier {
    pin: String,
    stranger: Arc<Mutex<Option<String>>>,
    system: rustls_platform_verifier::Verifier,
    provider: Arc<CryptoProvider>,
}

/// `SHA256:AB:CD…`; sunucunun kendi ekranında görünen yazım.
pub fn print(der: &[u8]) -> String {
    let hex: Vec<_> = Sha256::digest(der).iter().map(|b| format!("{b:02X}")).collect();
    format!("SHA256:{}", hex.join(":"))
}

impl Trust {
    pub fn new(pin: &str) -> Self {
        Self { pin: pin.trim().to_owned(), stranger: Arc::default() }
    }

    /// Son bağlantıda onaysız bulunan sertifikanın parmak izi.
    pub fn stranger(&self) -> Option<String> {
        self.stranger.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn config(&self) -> Result<Arc<ClientConfig>> {
        let bad = |e: rustls::Error| Error::new(Fault::Refused, e);
        // `ring` seçildi, çünkü `aws-lc-rs` bütün sistemlerde C derleyicisi ister.
        #[allow(deprecated)]
        let provider = Arc::new(ring::default_provider());
        let system = rustls_platform_verifier::Verifier::new(provider.clone()).map_err(bad)?;
        let verifier = Verifier { pin: self.pin.clone(), stranger: self.stranger.clone(), system, provider: provider.clone() };
        let config = ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().map_err(bad)?;
        Ok(Arc::new(config.dangerous().with_custom_certificate_verifier(Arc::new(verifier)).with_no_client_auth()))
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer,
        rest: &[CertificateDer],
        name: &ServerName,
        ocsp: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let print = print(cert);
        // Onaylanmış sertifika varsa yalnız o geçer: işletim sisteminin tanıdığı başka biri de olsa değişiklik görülmeli.
        let known = if self.pin.is_empty() { self.system.verify_server_cert(cert, rest, name, ocsp, now).is_ok() } else { print == self.pin };
        if known {
            return Ok(ServerCertVerified::assertion());
        }
        *self.stranger.lock().unwrap_or_else(PoisonError::into_inner) = Some(print);
        Err(rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}
