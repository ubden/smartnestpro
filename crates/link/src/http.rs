//! Ağdan dosya alan denetleyiciler: FluidNC, grblHAL ve Duet. Yalnız dosya adresleri kullanılır;
//! komut çalıştıran adresler (`/command`, `rr_gcode` gibi) bu dosyada geçmez ve testle denetlenir.
use std::{io::Read, time::Duration};

use serde_json::Value;
use ureq::{Agent, http};

use crate::{
    Kind, Link,
    place::{Error, Fault, Found, Place, Result, patience},
};

/// Yanıt gövdesinin okunan en çok baytı.
const MOST: u64 = 256 << 20;

pub(crate) struct Web {
    agent: Agent,
    base: String,
    headers: Vec<(String, String)>,
    /// Durum okurken: kısa bekle, büyük yanıtı alma.
    brief: bool,
}

pub(crate) struct Answer {
    pub status: u16,
    pub cookie: Option<String>,
    /// `WWW-Authenticate`: sunucunun giriş sorusu.
    pub challenge: Option<String>,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body[..self.body.len().min(300)]).trim().to_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// Başarılı değilse nedeni.
    fn fault(&self) -> Error {
        let fault = match self.status {
            401 | 403 => Fault::Auth,
            404 => Fault::Missing,
            413 | 507 => Fault::Full,
            408 | 429 | 502..=504 => Fault::Busy,
            _ => Fault::Refused,
        };
        Error::new(fault, format!("HTTP {} {}", self.status, self.text()))
    }

    pub fn ok(self) -> Result<Self> {
        if (200..300).contains(&self.status) { Ok(self) } else { Err(self.fault()) }
    }
}

/// Yolun bir parçası olarak yazılır; `/` de kodlanır.
pub(crate) fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `\` ile de yazılabilen klasörün dolu parçaları.
fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\']).map(str::trim).filter(|p| !p.is_empty()).collect()
}

impl Web {
    pub fn new(base: String) -> Self {
        let config = Agent::config_builder()
            .http_status_as_error(false)
            // Atölyedeki cihaza vekil sunucudan gidilmez ve cihaz bizi başka adrese yollayamaz.
            .proxy(None)
            .max_redirects(0)
            .allow_non_standard_methods(true)
            .user_agent("SmartNestPro")
            .accept_encoding("identity")
            .timeout_connect(Some(Duration::from_secs(8)))
            .timeout_await_100(None)
            .build();
        Self { agent: config.into(), base, headers: vec![], brief: false }
    }

    pub fn brief(mut self) -> Self {
        self.brief = true;
        self
    }

    pub fn header(&mut self, name: &str, value: String) {
        self.headers.push((name.into(), value));
    }

    pub fn ask(&self, method: &str, path: &str, headers: &[(&str, &[u8])], body: &[u8]) -> Result<Answer> {
        let bad = |e: http::Error| Error::new(Fault::Address, e);
        let mut request = http::Request::builder().method(method).uri(format!("{}{path}", self.base));
        for (k, v) in &self.headers {
            request = request.header(k, v);
        }
        for (k, v) in headers {
            request = request.header(*k, *v);
        }
        let request = request.body(body).map_err(bad)?;
        let (wait, most) = if self.brief { (Duration::from_secs(10), 16 << 20) } else { (patience(body.len().max(1_000_000)), MOST) };
        let request = self.agent.configure_request(request).timeout_global(Some(wait)).build();
        let answer = self.agent.run(request).map_err(|e| match e {
            ureq::Error::Http(_) | ureq::Error::BadUri(_) => Error::new(Fault::Address, e),
            ureq::Error::TooManyRedirects | ureq::Error::RedirectFailed => Error::new(Fault::Refused, e),
            e => Error::new(Fault::Unreachable, e),
        })?;
        let status = answer.status().as_u16();
        let head = |name: &str| answer.headers().get(name).and_then(|c| c.to_str().ok()).map(str::to_owned);
        let (cookie, challenge) = (head("set-cookie").and_then(|c| c.split(';').next().map(str::to_owned)), head("www-authenticate"));
        let mut body = vec![];
        answer.into_body().into_reader().take(most).read_to_end(&mut body).map_err(|e| Error::new(Fault::Unreachable, e))?;
        Ok(Answer { status, cookie, challenge, body })
    }

    pub fn get(&self, path: &str) -> Result<Answer> {
        self.ask("GET", path, &[], &[])
    }
}

fn web(link: &Link) -> Result<Web> {
    let host = link.host()?;
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_owned() };
    Ok(Web::new(format!("http://{host}:{}", link.port())))
}

const BORDER: &str = "----SmartNestPro7f3a91c2";

/// Alanlar sırayla, dosya en sonda. grblHAL bölüm başlıklarını satır satır okur ve dosya adını
/// başlığın son değeri sayar; `Content-Type` ondan sonra gelmelidir.
fn form(fields: &[(&str, &str)], file: Option<(&str, &[u8])>) -> (String, Vec<u8>) {
    let mut out = vec![];
    for (name, value) in fields {
        out.extend(format!("--{BORDER}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
    }
    if let Some((name, bytes)) = file {
        out.extend(
            format!("--{BORDER}\r\nContent-Disposition: form-data; name=\"myfiles\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n")
                .bytes(),
        );
        out.extend_from_slice(bytes);
        out.extend(b"\r\n");
    }
    out.extend(format!("--{BORDER}--\r\n").bytes());
    (format!("multipart/form-data; boundary={BORDER}"), out)
}

/// İkisinin de giriş sayfası aynı alanları bekler; yanıttaki çerez oturumdur.
fn login(web: &mut Web, link: &Link, password: &str) -> Result<()> {
    if link.user.trim().is_empty() && password.is_empty() {
        return Ok(());
    }
    let user = if link.user.trim().is_empty() { "user" } else { link.user.trim() };
    let (kind, body) = if link.kind == Kind::Grblhal {
        form(&[("SUBMIT", "yes"), ("USER", user), ("PASSWORD", password)], None)
    } else {
        ("application/x-www-form-urlencoded".into(), format!("SUBMIT=yes&USER={}&PASSWORD={}", encode(user), encode(password)).into_bytes())
    };
    let a = web.ask("POST", "/login", &[("Content-Type", kind.as_bytes())], &body)?;
    match a.status {
        // Girişi kapalı derlenmiş cihazda bu sayfa yoktur; parola gerekmiyor demektir.
        404 | 405 => return Ok(()),
        200..=299 => {}
        _ => return Err(Error::new(Fault::Auth, a.text())),
    }
    if let Some(c) = a.cookie {
        web.header("Cookie", c);
    }
    Ok(())
}

/// FluidNC'nin WebDAV klasörü: kart `/sd`, denetleyicinin belleği `/flash`.
pub struct Fluidnc {
    web: Web,
    /// Kodlanmış yol, sonunda `/`.
    folder: String,
    /// `Destination` başlığını cihaz çözmeden okur; adlar olduğu gibi yazılır.
    raw: String,
}

impl Fluidnc {
    pub fn open(link: &Link, password: &str) -> Result<Self> {
        let mut web = web(link)?;
        login(&mut web, link, password)?;
        let root = if link.flash { "/flash" } else { "/sd" };
        let parts = parts(&link.path);
        let join = |parts: Vec<String>| parts.iter().fold(format!("{root}/"), |s, p| s + p + "/");
        let me = Self { folder: join(parts.iter().map(|p| encode(p)).collect()), raw: join(parts.iter().map(|p| (*p).to_owned()).collect()), web };
        me.present()?;
        Ok(me)
    }

    /// Kart takılı ve klasör yerinde mi?
    fn present(&self) -> Result<()> {
        let a = self.web.ask("PROPFIND", self.folder.trim_end_matches('/'), &[("Depth", b"0")], &[])?;
        if a.status == 503 { Err(Error::new(Fault::Missing, a.text())) } else { a.ok().map(drop) }
    }

    fn at(&self, name: &str) -> String {
        format!("{}{}", self.folder, encode(name))
    }
}

impl Place for Fluidnc {
    fn read(&mut self, name: &str) -> Result<Found> {
        let a = self.web.get(&self.at(name))?;
        if a.status == 404 { Ok(Found::No) } else { a.ok().map(|a| Found::Bytes(a.body)) }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let a = self.web.ask("PUT", &self.at(name), &[("Content-Type", b"application/octet-stream")], bytes)?;
        if a.status == 403 { Err(Error::new(Fault::Denied, a.text())) } else { a.ok().map(drop) }
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        // Cihaz "Overwrite" başlığına bakmaz; hedefin boş olduğunu çağıran denetledi.
        let to = format!("{}{to}", self.raw);
        self.web.ask("MOVE", &self.at(from), &[("Destination", to.as_bytes()), ("Overwrite", b"F")], &[])?.ok().map(drop)
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        self.web.ask("DELETE", &self.at(name), &[], &[])?.ok().map(drop)
    }
}

/// grblHAL'in web arayüzü. Yeniden adlandırma yoktur; yarım kalan yüklemeyi cihaz kendisi siler.
pub struct Grblhal {
    web: Web,
    /// Sonunda `/`, kodlanmamış.
    folder: String,
    upload: &'static str,
    flash: bool,
}

impl Grblhal {
    pub fn open(link: &Link, password: &str) -> Result<Self> {
        let mut web = web(link)?;
        login(&mut web, link, password)?;
        let folder = parts(&link.path).iter().fold("/".to_owned(), |s, p| s + p + "/");
        let mut me = Self { web, folder, upload: if link.flash { "/files" } else { "/upload" }, flash: link.flash };
        me.list()?;
        Ok(me)
    }

    /// Klasördeki dosyalar ve boyları.
    fn list(&mut self) -> Result<Vec<(String, u64)>> {
        let a = self.web.get(&format!("{}?path={}", self.upload, encode(&self.folder)))?.ok()?;
        let j = a.json();
        // Kart yoksa dizi hiç gelmez.
        let files = j["files"].as_array().ok_or_else(|| Error::new(Fault::Missing, a.text()))?;
        let size = |v: &Value| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok());
        Ok(files.iter().filter_map(|f| Some((f["name"].as_str()?.trim_start_matches('/').to_owned(), size(&f["size"])?))).collect())
    }
}

impl Place for Grblhal {
    fn read(&mut self, name: &str) -> Result<Found> {
        let Some((name, size)) = self.list()?.into_iter().find(|f| f.0.eq_ignore_ascii_case(name)) else { return Ok(Found::No) };
        if self.flash {
            return Ok(Found::Unread(Some(size)));
        }
        let path: String = parts(&self.folder).iter().map(|p| encode(p) + "/").collect();
        let a = self.web.get(&format!("/sd/{path}{}", encode(&name)))?;
        // Bazı derlemeler karttaki dosyayı indirmeye vermez; boy yine de karşılaştırılır.
        let whole = a.status == 200 && a.body.len() as u64 == size;
        Ok(if whole { Found::Bytes(a.body) } else { Found::Unread(Some(size)) })
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let path = format!("{}{name}", self.folder);
        if path.contains(['"', '\r', '\n']) {
            return Err(Error::new(Fault::Address, path));
        }
        let (kind, body) = form(&[("path", &self.folder), (&format!("{path}S"), &bytes.len().to_string())], Some((&path, bytes)));
        self.web.ask("POST", self.upload, &[("Content-Type", kind.as_bytes())], &body)?.ok().map(drop)
    }

    fn rename(&mut self, _: &str, to: &str) -> Result<()> {
        Err(Error::new(Fault::Refused, to))
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        let path = format!("{}?path={}&action=delete&filename={}", self.upload, encode(&self.folder), encode(name));
        self.web.get(&path)?.ok().map(drop)
    }

    fn direct(&self) -> bool {
        true
    }
}

/// Duet (RepRapFirmware); tek kart kipinde ve bilgisayarlı kipte aynı adresler.
pub struct Duet {
    web: Web,
    folder: String,
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0_u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 }))
}

/// Duet'te oturum açar.
pub(crate) fn greet(web: &mut Web, password: &str) -> Result<()> {
    // Cihazın parolası boşsa ne yazıldığına bakmaz; fabrika değeri "reprap"tır.
    let password = if password.is_empty() { "reprap" } else { password };
    let j = web.get(&format!("/rr_connect?password={}&sessionKey=yes", encode(password)))?.ok()?.json();
    match j["err"].as_i64() {
        Some(0) => {}
        Some(1) => return Err(Error::new(Fault::Auth, "rr_connect")),
        Some(2) => return Err(Error::new(Fault::Busy, "rr_connect")),
        _ => return Err(Error::new(Fault::Refused, "rr_connect")),
    }
    if let Some(key) = j["sessionKey"].as_u64() {
        web.header("X-Session-Key", key.to_string());
    }
    Ok(())
}

impl Duet {
    pub fn open(link: &Link, password: &str) -> Result<Self> {
        let mut web = web(link)?;
        greet(&mut web, password)?;
        let path = link.path.trim().trim_end_matches('/');
        let folder = match path {
            "" => "0:/gcodes".to_owned(),
            p if p.contains(":/") => p.to_owned(),
            p => format!("0:/{}", p.trim_start_matches('/')),
        };
        let me = Self { web, folder };
        let j = me.web.get(&format!("/rr_filelist?dir={}", encode(&me.folder)))?.ok()?.json();
        // 1: sürücü yok, 2: klasör yok.
        if j["err"].as_i64().unwrap_or(0) != 0 {
            return Err(Error::new(Fault::Missing, &me.folder));
        }
        Ok(me)
    }

    fn at(&self, name: &str) -> String {
        encode(&format!("{}/{name}", self.folder))
    }

    fn done(a: Answer, fault: Fault) -> Result<()> {
        let a = a.ok()?;
        if a.json()["err"].as_i64() == Some(0) { Ok(()) } else { Err(Error::new(fault, a.text())) }
    }
}

impl Place for Duet {
    fn read(&mut self, name: &str) -> Result<Found> {
        let a = self.web.get(&format!("/rr_download?name={}", self.at(name)))?;
        if a.status == 404 { Ok(Found::No) } else { a.ok().map(|a| Found::Bytes(a.body)) }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let path = format!("/rr_upload?name={}&crc32={:x}", self.at(name), crc32(bytes));
        Self::done(self.web.ask("POST", &path, &[("Content-Type", b"application/octet-stream")], bytes)?, Fault::Full)
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        Self::done(self.web.get(&format!("/rr_move?old={}&new={}&deleteexisting=no", self.at(from), self.at(to)))?, Fault::Refused)
    }

    fn replace(&mut self, from: &str, to: &str) -> Result<()> {
        Self::done(self.web.get(&format!("/rr_move?old={}&new={}&deleteexisting=yes", self.at(from), self.at(to)))?, Fault::Refused)
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        Self::done(self.web.get(&format!("/rr_delete?name={}", self.at(name)))?, Fault::Refused)
    }
}

impl Drop for Duet {
    fn drop(&mut self) {
        self.web.get("/rr_disconnect").ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_encoding() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(encode("0:/gcodes/a b&c.nc"), "0%3A%2Fgcodes%2Fa%20b%26c.nc");
        assert_eq!(parts("\\is//lazer/ "), ["is", "lazer"]);
    }
}
