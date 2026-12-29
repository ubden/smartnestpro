//! MASSO: dosyayı aynı bilgisayarda açık duran MASSO Link gönderir. Kapısı ve anahtarı her
//! açılışta `api.json` dosyasına yeniden yazılır; ikisi de saklanmaz.
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    Link,
    http::Web,
    place::{Error, Fault, Result, Sent, patience, proper},
};

/// MASSO Link'te kayıtlı makine.
#[derive(Clone, Debug, Serialize)]
pub struct Machine {
    pub id: String,
    pub name: String,
    pub online: bool,
}

/// Kullanıcı `api.json` dosyasını veya klasörünü göstermediyse belgelerdeki yerler.
fn settings(link: &Link) -> Result<Value> {
    let own = link.path.trim();
    let home = std::env::home_dir().unwrap_or_default();
    let places = if own.is_empty() {
        vec![PathBuf::from("C:/MASSO Link"), home.join("MASSO Link"), home.join("Library/Application Support/MASSO Link")]
    } else {
        vec![PathBuf::from(own)]
    };
    for p in &places {
        let file = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) { p.clone() } else { p.join("api.json") };
        if let Ok(text) = fs::read_to_string(file) {
            return serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Error::new(Fault::Refused, e));
        }
    }
    // Dosya, MASSO Link kapanınca silinir.
    Err(Error::new(Fault::Unreachable, "MASSO Link: api.json"))
}

fn open(link: &Link) -> Result<Web> {
    let j = settings(link)?;
    let (Some(port), Some(token)) = (j["port"].as_u64(), j["token"].as_str()) else { return Err(Error::new(Fault::Refused, "api.json")) };
    let mut web = Web::new(format!("http://127.0.0.1:{port}/v1"));
    web.header("Authorization", format!("Bearer {token}"));
    web.header("X-Masso-Client", "SmartNestPro".into());
    Ok(web)
}

fn named(id: &str, detail: &Value) -> Error {
    let fault = match id {
        "machine_offline" | "transfer_error" | "too_many_clients" => Fault::Unreachable,
        "machine_busy" | "queue_full" | "too_many_requests" => Fault::Busy,
        "machine_not_found" | "no_usb_drive" => Fault::Missing,
        "pin_needed" | "pin_required" | "unauthorized" => Fault::Auth,
        "usb_write_error" => Fault::Full,
        _ => Fault::Refused,
    };
    Error::new(fault, format!("{id}: {}", detail["message"].as_str().unwrap_or_default()))
}

fn ask(web: &Web, method: &str, path: &str, body: &[u8]) -> Result<Value> {
    let a = web.ask(method, path, &[("Content-Type", b"application/json")], body)?;
    let j = a.json();
    match j["error"].as_str().filter(|_| a.status >= 400) {
        Some(id) => Err(named(id, &j)),
        None => a.ok().map(|_| j),
    }
}

pub fn machines(link: &Link) -> Result<Vec<Machine>> {
    let j = ask(&open(link)?, "GET", "/machines", b"")?;
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let list = j.as_array().or_else(|| j["machines"].as_array()).cloned().unwrap_or_default();
    Ok(list.iter().map(|m| Machine { id: text(&m["id"]), name: text(&m["name"]), online: m["connection"] != "offline" }).collect())
}

/// Makinenin canlı durumu; MASSO Link'in verdiği gibi.
pub(crate) fn status(link: &Link) -> Result<Value> {
    ask(&open(link)?, "GET", &format!("/machines/{}/status", machine(link)?), b"")
}

pub(crate) fn test(link: &Link) -> Result<()> {
    let known = machines(link)?.iter().any(|m| m.id == link.machine.trim());
    if known { Ok(()) } else { Err(Error::new(Fault::Missing, link.machine.trim())) }
}

/// Kimlik adresin parçası olur; yalnız harf ve rakam beklenir.
fn machine(link: &Link) -> Result<&str> {
    let id = link.machine.trim();
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) { Ok(id) } else { Err(Error::new(Fault::Address, id)) }
}

/// MASSO Link dosyayı bu bilgisayardan kendisi okur; gönderim bitince geçici kopya silinir.
struct Copy(PathBuf);

impl Drop for Copy {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

pub(crate) fn send(link: &Link, name: &str, bytes: &[u8], overwrite: bool, work: &Path) -> Result<Sent> {
    proper(name)?;
    let (web, id) = (open(link)?, machine(link)?);
    let folder = link.user.trim();
    // Makinedeki dosya geri okunamıyor; daha önce gönderilmiş aynı ad varsa üstüne yazmadan sorulur.
    let sent = ask(&web, "GET", &format!("/machines/{id}/sent"), b"")?;
    let same = |s: &&Value| {
        let there = s["folder"].as_str().unwrap_or_default().trim_matches(['/', '\\']);
        s["file"].as_str().is_some_and(|f| f.eq_ignore_ascii_case(name)) && there.eq_ignore_ascii_case(folder.trim_matches(['/', '\\']))
    };
    if !overwrite && let Some(old) = sent.as_array().and_then(|a| a.iter().find(same)) {
        return Err(Error::new(Fault::Exists, old["size"].as_u64().map_or_else(String::new, |s| s.to_string())));
    }
    let copy = Copy(work.join(format!("masso-{}-{:08x}", std::process::id(), bytes.len())));
    fs::create_dir_all(&copy.0)?;
    let file = copy.0.join(name);
    fs::write(&file, bytes)?;
    let mut body = json!({ "path": file, "ifBusy": "fail" });
    if !folder.is_empty() {
        body["folder"] = folder.into();
    }
    let mut now = ask(&web, "POST", &format!("/machines/{id}/files"), body.to_string().as_bytes())?;
    let transfer = now["id"].as_str().unwrap_or_default().to_owned();
    if transfer.is_empty() || !transfer.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
        return Err(Error::new(Fault::Refused, "transfer"));
    }
    let start = Instant::now();
    loop {
        match now["state"].as_str().unwrap_or_default() {
            "done" => return Ok(Sent { same: false, checked: false }),
            "failed" => return Err(named(now["error"]["error"].as_str().unwrap_or("transfer_error"), &now["error"])),
            "cancelled" => return Err(Error::new(Fault::Refused, "cancelled")),
            _ => {}
        }
        let queued = now["state"] == "queued" && start.elapsed() > Duration::from_secs(60);
        if queued || start.elapsed() > patience(bytes.len()) * 4 {
            ask(&web, "DELETE", &format!("/transfers/{transfer}"), b"").ok();
            return Err(Error::new(Fault::Busy, "timeout"));
        }
        std::thread::sleep(Duration::from_millis(if start.elapsed().as_secs() < 3 { 200 } else { 1000 }));
        now = ask(&web, "GET", &format!("/transfers/{transfer}"), b"")?;
    }
}
