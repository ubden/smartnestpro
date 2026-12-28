//! ERP'lere giden istekler: yalnız kullanıcının yazdığı adrese, yönlendirme izlenmeden.
use std::{io::Read, net::IpAddr, sync::Arc, time::Duration};

use serde_json::Value;
use ureq::{
    Agent, http,
    tls::{RootCerts, TlsConfig},
};

use crate::place::{Error, Fault, Result};

/// Bir yanıtın okunan en çok baytı; çizimler dahil.
const MOST: u64 = 64 << 20;
const CONNECT: Duration = Duration::from_secs(10);
const WHOLE: Duration = Duration::from_secs(60);

pub struct Web {
    agent: Agent,
    base: String,
    headers: Vec<(&'static str, String)>,
}

pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Şifresiz bağlantı yalnız yerel ağda: anahtar internette okunabilir.
fn near(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => !host.contains('.') || [".local", ".lan", ".internal", ".localhost", ".test"].iter().any(|e| host.to_ascii_lowercase().ends_with(e)),
    }
}

/// Yazılan adresin düzgün hâli: `erp.ornek.com/` → `https://erp.ornek.com`.
pub fn base(typed: &str) -> Result<String> {
    let bad = || Error::new(Fault::Address, typed);
    let t = typed.trim();
    let full = if t.contains("://") { t.to_owned() } else { format!("https://{t}") };
    let full = full.trim_end_matches('/').to_owned();
    let uri: http::Uri = full.parse().map_err(|_| bad())?;
    let host = uri.host().filter(|h| !h.is_empty()).ok_or_else(bad)?;
    // Adrese yazılan parola günlüğe ve ekrana da geçer.
    if uri.authority().is_none_or(|a| a.as_str().contains('@')) || uri.query().is_some() {
        return Err(bad());
    }
    match uri.scheme_str() {
        Some("https") => Ok(full),
        Some("http") if near(host) => Ok(full),
        Some("http") => Err(Error::new(Fault::Insecure, host)),
        _ => Err(bad()),
    }
}

impl Web {
    pub fn new(url: &str) -> Result<Self> {
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).unversioned_rustls_crypto_provider(provider).build();
        let base = base(url)?;
        let own = base.parse::<http::Uri>().ok().and_then(|u| u.host().map(near)).unwrap_or(false);
        let mut config = Agent::config_builder()
            .http_status_as_error(false)
            // Yönlendirilen istek anahtarı başka adrese taşırdı.
            .max_redirects(0)
            .tls_config(tls)
            .user_agent("SmartNestPro")
            .timeout_connect(Some(CONNECT))
            .timeout_global(Some(WHOLE));
        if own {
            config = config.proxy(None);
        }
        Ok(Self { agent: config.build().into(), base, headers: vec![("Accept", "application/json".into())] })
    }

    pub fn header(&mut self, name: &'static str, value: String) {
        self.headers.push((name, value));
    }

    pub fn ask(&self, method: &str, path: &str, kind: &str, body: &[u8]) -> Result<Answer> {
        let mut request = http::Request::builder().method(method).uri(format!("{}{path}", self.base));
        for (k, v) in &self.headers {
            request = request.header(*k, v);
        }
        if !kind.is_empty() {
            request = request.header("Content-Type", kind);
        }
        // Başlığa sığmayan karakter anahtarın yanlış yapıştırıldığını gösterir.
        let request = request.body(body).map_err(|_| Error::new(Fault::Auth, ""))?;
        let answer = self.agent.run(request).map_err(|e| match e {
            ureq::Error::Http(_) | ureq::Error::BadUri(_) => Error::new(Fault::Address, &self.base),
            ureq::Error::Rustls(e) => Error::new(Fault::Insecure, e),
            ureq::Error::Tls(e) => Error::new(Fault::Insecure, e),
            // Sertifika hatası rustls'ten giriş-çıkış hatası olarak da gelir.
            ureq::Error::Io(e) if e.get_ref().is_some_and(|e| e.is::<rustls::Error>()) => Error::new(Fault::Insecure, e),
            e => Error::new(Fault::Unreachable, e),
        })?;
        let status = answer.status().as_u16();
        if (300..400).contains(&status) {
            let to = answer.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or_default().to_owned();
            return Err(Error::new(Fault::Address, format!("HTTP {status} → {to}")));
        }
        let mut body = vec![];
        answer.into_body().into_reader().take(MOST + 1).read_to_end(&mut body).map_err(|e| Error::new(Fault::Unreachable, e))?;
        if body.len() as u64 > MOST {
            return Err(Error::new(Fault::Full, format!("{} MB", MOST >> 20)));
        }
        Ok(Answer { status, body })
    }

    pub fn json(&self, method: &str, path: &str, body: &Value) -> Result<Answer> {
        if body.is_null() { self.ask(method, path, "", &[]) } else { self.ask(method, path, "application/json", body.to_string().as_bytes()) }
    }

    /// `multipart/form-data` ile bir dosya ve alanlar.
    pub fn upload(&self, path: &str, fields: &[(&str, &str)], file: (&str, &str, &str, &[u8])) -> Result<Answer> {
        // Sınır rastgeledir: dosyanın içinde geçemez.
        let border = format!("snp{}", hex(&crate::serve::random::<16>()));
        let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>().replace('"', "%22");
        let mut body = vec![];
        for (name, value) in fields {
            body.extend(format!("--{border}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{value}\r\n", clean(name)).bytes());
        }
        let (field, name, kind, bytes) = file;
        let head = format!("--{border}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{}\"\r\nContent-Type: {kind}\r\n\r\n", clean(name));
        body.extend(head.bytes());
        body.extend_from_slice(bytes);
        body.extend(format!("\r\n--{border}--\r\n").bytes());
        self.ask("POST", path, &format!("multipart/form-data; boundary={border}"), &body)
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

impl Answer {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn value(&self) -> Result<Value> {
        // Giriş sayfası veya bakım sayfası da 200 döner; o bir API yanıtı değildir.
        serde_json::from_slice(&self.body).map_err(|_| Error::new(Fault::Damaged, self.short()))
    }

    /// Yanıtın okunur başı; HTML ise yalnız metni.
    pub fn short(&self) -> String {
        let s = String::from_utf8_lossy(&self.body[..self.body.len().min(4000)]).into_owned();
        let s = plain(&s);
        format!("HTTP {} {}", self.status, s.chars().take(200).collect::<String>()).trim().to_owned()
    }

    /// Başarısız yanıtın nedeni; `say` ERP'nin kendi iletisini gövdeden çıkarır.
    pub fn fault(&self, say: impl Fn(&Value) -> Option<String>) -> Error {
        let fault = match self.status {
            401 => Fault::Auth,
            403 => Fault::Denied,
            404 => Fault::Missing,
            408 | 429 | 502..=504 => Fault::Busy,
            _ => Fault::Refused,
        };
        let own = serde_json::from_slice(&self.body).ok().and_then(|v| say(&v)).map(|s| plain(&s)).filter(|s| !s.is_empty());
        Error::new(fault, own.unwrap_or_else(|| self.short()))
    }
}

/// HTML etiketlerini ve satır sonlarını atar.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                out.push(' ');
            }
            c if !inside => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `data`daki metin; `null` ve başka türler boş sayılır.
pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

pub fn real(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).unwrap_or(0.0)
}

/// Tarihin günü: `2026-12-31T00:00:00Z` ve `2026-12-31 08:00:00` → `2026-12-31`.
pub fn day(v: &Value) -> String {
    v.as_str().and_then(|s| s.get(..10)).filter(|d| super::doc::dated(d)).unwrap_or_default().to_owned()
}

/// UTC yazılmış bir anın bu bilgisayardaki günü. Saatsiz yazılan (gece yarısı) gün kaymaz.
pub fn local_day(v: &Value, zone: i64) -> String {
    match v.as_str().and_then(moment) {
        Some(t) if t.rem_euclid(86_400) != 0 => stamp(t + zone)[..10].to_owned(),
        _ => day(v),
    }
}

/// `2026-12-31T14:30:00Z` veya `2026-12-31 14:30:00` → saniye.
pub fn moment(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    // Howard Hinnant'ın gün sayımı.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let (yoe, mp) = (y - era * 400, (m + 9) % 12);
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + d - 1;
    Some((era * 146_097 + doe - 719_468) * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?)
}

/// Saniye → `2026-12-31 14:30:00`.
pub fn stamp(t: i64) -> String {
    let (days, rest) = (t.div_euclid(86_400) + 719_468, t.rem_euclid(86_400));
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

/// Dosyanın kimliği değil, yalnız adı.
pub fn leaf(s: &str) -> String {
    s.rsplit(['/', '\\']).next().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn addresses() {
        let fault = |s: &str| base(s).unwrap_err().fault;
        assert_eq!(base(" erp.ornek.com/ ").unwrap(), "https://erp.ornek.com");
        assert_eq!(base("https://ornek.com:8443/erp/").unwrap(), "https://ornek.com:8443/erp");
        for near in ["http://192.168.1.20:8080", "http://erpnext:8000", "http://localhost:8069", "http://sunucu.local", "http://[::1]:80"] {
            assert_eq!(base(near).unwrap(), near);
        }
        assert_eq!(fault("http://erp.ornek.com"), Fault::Insecure);
        assert_eq!(fault("http://8.8.8.8"), Fault::Insecure);
        for bad in ["", "https://", "ftp://erp.ornek.com", "https://ali:gizli@erp.ornek.com", "https://erp.ornek.com/?a=1", "a b"] {
            assert_eq!(fault(bad), Fault::Address, "{bad}");
        }
    }

    #[test]
    fn times() {
        for (s, t) in [("1970-01-01T00:00:00Z", 0), ("2000-02-29T12:00:01Z", 951_825_601), ("2026-12-31T23:59:59Z", 1_798_761_599)] {
            assert_eq!(moment(s), Some(t));
            assert_eq!(stamp(t), s.replace('T', " ").replace('Z', ""));
        }
        assert_eq!((moment(""), moment("dün")), (None, None));
        assert_eq!(local_day(&json!("2026-12-30 21:00:00"), 10_800), "2026-12-31");
        assert_eq!(local_day(&json!("2026-12-31T00:00:00Z"), -18_000), "2026-12-31");
    }

    #[test]
    fn plain_text() {
        assert_eq!(plain("<b>Row 1:</b> Qty &lt; 0<br>Item&nbsp;X"), "Row 1: Qty < 0 Item X");
        assert_eq!((day(&json!("2026-12-31 08:00:00")), day(&json!(false)), day(&json!("bugün")).as_str()), ("2026-12-31".into(), String::new(), ""));
    }
}
