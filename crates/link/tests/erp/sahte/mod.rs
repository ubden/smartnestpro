//! Sahte ERP sunucuları. Uygulama testleri de bunları kullanır.
//!
//! Sunucu istenen istekte bağlantıyı yanıtsız kapatabilir: ya isteği işlemeden ya da işledikten sonra.
//! İkincisi, yanıtı yolda kaybolan (zaman aşımına uğrayan) istektir.
#![allow(dead_code)]
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serde_json::{Value, json};

pub mod erpnext;
pub mod fulcrum;
pub mod odoo;

/// Formun yazı alanları.
pub type Fields = Vec<(String, String)>;
/// Alan, dosya adı ve içerik.
pub type Upload = (String, String, Vec<u8>);

pub struct Req {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub struct Rep(pub u16, pub &'static str, pub Vec<u8>);

impl Rep {
    pub fn json(status: u16, v: &Value) -> Self {
        Self(status, "application/json", v.to_string().into_bytes())
    }

    pub fn ok(v: &Value) -> Self {
        Self::json(200, v)
    }
}

impl Req {
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|h| h.0 == name).map_or("", |h| &h.1)
    }

    pub fn arg(&self, name: &str) -> &str {
        self.query.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map_or("", |h| &h.1)
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// `multipart/form-data` alanları ve tek dosya: (alan, dosya adı, içerik).
    pub fn form(&self) -> (Fields, Upload) {
        let border = self.header("content-type").split("boundary=").nth(1).expect("multipart sınırı").to_owned();
        let (mut fields, mut file) = (vec![], (String::new(), String::new(), vec![]));
        for part in split(&self.body, format!("--{border}").as_bytes()) {
            let Some(at) = find(part, b"\r\n\r\n") else { continue };
            let head = String::from_utf8_lossy(&part[..at]).into_owned();
            let own = |k: &str| head.split(&format!("{k}=\"")).nth(1).and_then(|s| s.split('"').next()).map(str::to_owned);
            let body = &part[at + 4..part.len() - 2];
            let name = own(" name").expect("alan adı");
            match own("filename") {
                Some(f) => file = (name, f, body.to_vec()),
                None => fields.push((name, String::from_utf8_lossy(body).into_owned())),
            }
        }
        (fields, file)
    }
}

fn find(a: &[u8], b: &[u8]) -> Option<usize> {
    a.windows(b.len()).position(|w| w == b)
}

fn split<'a>(mut a: &'a [u8], by: &[u8]) -> Vec<&'a [u8]> {
    let mut out = vec![];
    while let Some(at) = find(a, by) {
        out.push(&a[..at]);
        a = &a[at + by.len()..];
    }
    out
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Kaçıncı istek yanıtsız kalsın? `true`: istek işlendikten sonra.
type Cut = Option<(usize, bool)>;

/// Bir sahte ERP: kayıtları ve kuralları.
pub trait Erp: Send + Sync + 'static {
    fn answer(&self, r: &Req) -> Rep;
}

#[derive(Default)]
struct Wire {
    /// `YÖNTEM /yol` satırları.
    log: Vec<String>,
    /// Test sunucusunun kuralını çiğneyen istek; test sonunda patlar.
    broken: Vec<String>,
    cut: Cut,
}

pub struct Server<E> {
    pub erp: Arc<E>,
    pub url: String,
    wire: Arc<Mutex<Wire>>,
}

impl<E: Erp> Server<E> {
    pub fn start(erp: E) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (erp, wire) = (Arc::new(erp), Arc::new(Mutex::new(Wire::default())));
        let (own, seen) = (erp.clone(), wire.clone());
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let (own, seen) = (own.clone(), seen.clone());
                std::thread::spawn(move || serve(s, &*own, &seen));
            }
        });
        Self { erp, url, wire }
    }

    /// Bundan sonraki `n`. istek (0'dan sayılır) yanıtsız kapanır.
    pub fn cut(&self, n: usize, after: bool) {
        lock(&self.wire).cut = Some((n, after));
    }

    /// Kesme gerçekleşti mi? Bekleyen kesme de kaldırılır.
    pub fn was_cut(&self) -> bool {
        lock(&self.wire).cut.take().is_none()
    }

    /// Şimdiye kadarki istekler; liste boşalır.
    pub fn log(&self) -> Vec<String> {
        let mut w = lock(&self.wire);
        assert!(w.broken.is_empty(), "{:#?}", w.broken);
        std::mem::take(&mut w.log)
    }
}

fn serve<E: Erp>(mut s: TcpStream, erp: &E, wire: &Mutex<Wire>) {
    s.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let Some(r) = read(&mut s) else { return };
    let cut = {
        let mut w = lock(wire);
        w.log.push(format!("{} {}", r.method, r.path));
        match w.cut {
            Some((0, after)) => {
                w.cut = None;
                Some(after)
            }
            Some((n, after)) => {
                w.cut = Some((n - 1, after));
                None
            }
            None => None,
        }
    };
    if cut == Some(false) {
        return;
    }
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| erp.answer(&r)));
    let Rep(status, kind, body) = done.unwrap_or_else(|e| {
        let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_default();
        lock(wire).broken.push(format!("{} {}: {why}\n{}", r.method, r.path, String::from_utf8_lossy(&r.body)));
        Rep::json(500, &json!({ "message": "sahte sunucu" }))
    });
    if cut.is_some() {
        return;
    }
    // Tek yazma: iki parça hâlinde gidince her istek gecikmeli onayı bekliyor.
    let mut all = format!("HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
    all.extend(body);
    s.write_all(&all).ok();
}

fn read(s: &mut TcpStream) -> Option<Req> {
    let mut all = vec![];
    let mut buffer = [0; 16 << 10];
    let mut more = |all: &mut Vec<u8>| match s.read(&mut buffer) {
        Ok(n) if n > 0 => {
            all.extend_from_slice(&buffer[..n]);
            Some(())
        }
        _ => None,
    };
    let at = loop {
        match find(&all, b"\r\n\r\n") {
            Some(at) => break at,
            None => more(&mut all)?,
        }
    };
    let head = String::from_utf8(all[..at].to_vec()).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.to_lowercase(), v.trim().to_owned())).collect();
    let length: usize = headers.iter().find(|h| h.0 == "content-length").and_then(|h| h.1.parse().ok()).unwrap_or(0);
    while all.len() < at + 4 + length {
        more(&mut all)?;
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (plain(k), plain(v))).collect();
    Some(Req { method, path: plain(path), query, headers, body: all[at + 4..at + 4 + length].to_vec() })
}

fn plain(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() + 1 => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

pub fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
