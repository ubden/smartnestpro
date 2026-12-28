//! Atölye ekranının sertifikası. Yerel adrese hiçbir kurum sertifika vermez; program bir kök
//! üretir, ekranların bağlandığı sertifikayı onunla imzalar. Kökü telefona kurmak isteğe
//! bağlıdır; kurulsa bile yalnız bu bilgisayarın adına ve ağına geçerli sertifika imzalayabilir.
use std::net::{IpAddr, Ipv4Addr};

use rand::RngExt;
use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DnType, ExtendedKeyUsagePurpose, GeneralSubtree, IsCa, Issuer, KeyPair, KeyUsagePurpose, NameConstraints,
    SerialNumber, date_time_ymd,
};
use serde::{Deserialize, Serialize};

use crate::place::{Error, Fault, Result};

const DAY: u64 = 86_400;
/// Apple, kurulan bir kökün imzaladığı sertifikaya en çok 825 gün tanıyor.
const LEAF: u64 = 800 * DAY;
const ROOT: u64 = 3650 * DAY;
/// Bitmesine bu kadar kalınca yenilenir.
const EARLY: u64 = 30 * DAY;

/// Gizli olmayan bölüm: sertifikalar ve neyi kapsadıkları. Özel anahtarlar ayrı tutulur.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Identity {
    root: String,
    root_end: u64,
    /// Kökün izin verdiği adlar ve ağlar.
    covers: Vec<String>,
    leaf: String,
    leaf_end: u64,
    names: Vec<String>,
}

/// Sunucunun kullandığı sertifika ve anahtarı (DER).
pub struct Pair {
    pub leaf: Vec<u8>,
    pub root: Vec<u8>,
    pub key: Vec<u8>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = s.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect();
    let digits = digits.filter(|d| d.len().is_multiple_of(2) && !d.is_empty())?;
    Some(digits.chunks(2).map(|p| p[0] << 4 | p[1]).collect())
}

/// IPv4 adresinin ağı (`192.168.1.0`), adın kendisi. Yönlendirici adresi değiştirse de kök geçerli kalır.
fn cover(name: &str) -> String {
    name.parse::<Ipv4Addr>().map_or_else(|_| name.to_owned(), |ip| Ipv4Addr::new(ip.octets()[0], ip.octets()[1], ip.octets()[2], 0).to_string())
}

fn bad(e: impl std::fmt::Display) -> Error {
    Error::new(Fault::Refused, e)
}

fn root(covers: &[String], now: u64) -> Result<CertificateParams> {
    let mut p = base("SmartNestPro (atölye ekranı)", now, ROOT);
    p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let permitted_subtrees = covers
        .iter()
        .map(|c| match c.parse::<IpAddr>() {
            Ok(ip) => GeneralSubtree::IpAddress(CidrSubnet::from_addr_prefix(ip, 24)),
            Err(_) => GeneralSubtree::DnsName(c.clone()),
        })
        .collect();
    p.name_constraints = Some(NameConstraints { permitted_subtrees, excluded_subtrees: vec![] });
    Ok(p)
}

fn base(name: &str, now: u64, life: u64) -> CertificateParams {
    let mut p = CertificateParams::default();
    p.distinguished_name.push(DnType::CommonName, name);
    // Telefonun saati biraz geri olabilir.
    p.not_before = date_time_ymd(1970, 1, 1) + std::time::Duration::from_secs(now.saturating_sub(DAY));
    p.not_after = date_time_ymd(1970, 1, 1) + std::time::Duration::from_secs(now + life);
    p.serial_number = Some(SerialNumber::from(rand::rng().random::<u64>() >> 1));
    p
}

impl Identity {
    /// Bu adlara uyan sertifikayı verir; uyuyorsa eskisini, uymuyorsa veya bitiyorsa yenisini.
    /// `keys`: kasadaki özel anahtarlar. Değiştiyse yenileri de döner.
    pub fn fit(&mut self, names: &[String], keys: Option<&str>, now: u64) -> Result<(Pair, Option<String>)> {
        let known = keys.and_then(|k| {
            let (a, b) = k.split_once('.')?;
            Some((KeyPair::try_from(unhex(a)?).ok()?, KeyPair::try_from(unhex(b)?).ok()?))
        });
        let kept = known.filter(|_| !self.root.is_empty() && self.root_end > now + LEAF && names.iter().all(|n| self.covers.contains(&cover(n))));
        let fresh = kept.is_none();
        let (root_key, leaf_key) = match kept {
            Some(k) => k,
            None => (KeyPair::generate().map_err(bad)?, KeyPair::generate().map_err(bad)?),
        };
        if fresh {
            let mut covers: Vec<String> = names.iter().map(|n| cover(n)).collect();
            covers.sort();
            covers.dedup();
            let made = root(&covers, now)?.self_signed(&root_key).map_err(bad)?;
            *self = Self { root: hex(made.der()), root_end: now + ROOT, covers, ..Self::default() };
        }
        if self.leaf.is_empty() || self.leaf_end < now + EARLY || names.iter().any(|n| !self.names.contains(n)) {
            let mut p = base(names.first().map_or("SmartNestPro", String::as_str), now, LEAF);
            p.subject_alt_names = CertificateParams::new(names.to_vec()).map_err(bad)?.subject_alt_names;
            p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
            p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
            p.use_authority_key_identifier_extension = true;
            // Yalnız kökün adı ve anahtar kimliği okunur; geçerlilik tarihi önemsizdir.
            let made = p.signed_by(&leaf_key, &Issuer::new(root(&self.covers, now)?, &root_key)).map_err(bad)?;
            (self.leaf, self.leaf_end, self.names) = (hex(made.der()), now + LEAF, names.to_vec());
        }
        let der = |s: &str| unhex(s).ok_or_else(|| bad("sertifika okunamadı"));
        let pair = Pair { leaf: der(&self.leaf)?, root: der(&self.root)?, key: leaf_key.serialize_der() };
        Ok((pair, fresh.then(|| format!("{}.{}", hex(&root_key.serialize_der()), hex(&leaf_key.serialize_der())))))
    }

    /// Telefona kurulabilen kök sertifika (DER).
    pub fn root(&self) -> Option<Vec<u8>> {
        unhex(&self.root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn sertifika_yalniz_gerekince_yenilenir() {
        let now = 1_800_000_000;
        let mut id = Identity::default();
        let (a, keys) = id.fit(&names(&["192.168.1.20", "atolye", "atolye.local"]), None, now).unwrap();
        let keys = keys.unwrap();
        // Windows Kimlik Bilgisi Yöneticisi 1280 harften uzununu almaz.
        assert!(keys.len() < 1200, "{}", keys.len());
        let (b, none) = id.fit(&names(&["192.168.1.20", "atolye", "atolye.local"]), Some(&keys), now + DAY).unwrap();
        assert!(none.is_none() && a.leaf == b.leaf && a.root == b.root);
        // Yönlendirici başka adres verdi: telefona kurulan kök geçerli kalır.
        let (c, none) = id.fit(&names(&["192.168.1.77", "atolye", "atolye.local"]), Some(&keys), now + DAY).unwrap();
        assert!(none.is_none() && c.root == a.root && c.leaf != a.leaf && c.key == a.key);
        // Başka ağ: kök de yenilenir.
        let (d, new) = id.fit(&names(&["10.0.0.5", "atolye"]), Some(&keys), now + DAY).unwrap();
        assert!(new.is_some() && d.root != a.root && d.key != a.key);
        // Süresi bitmeden yenilenir; kasa kaybolduysa her şey baştan.
        let keys = new.unwrap();
        let (e, none) = id.fit(&names(&["10.0.0.5", "atolye"]), Some(&keys), now + 780 * DAY).unwrap();
        assert!(none.is_none() && e.root == d.root && e.leaf != d.leaf);
        assert!(id.fit(&names(&["10.0.0.5"]), None, now).unwrap().1.is_some());
    }

    #[test]
    fn bozuk_onaltilik() {
        assert_eq!(unhex("0aFf"), Some(vec![10, 255]));
        for s in ["", "0", "zz", "0aü"] {
            assert_eq!(unhex(s), None);
        }
    }
}
