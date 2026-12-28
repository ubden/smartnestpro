//! Atölye ekranının yerel sunucusu: telefon, tablet ve duvar televizyonu buraya bağlanır.
//!
//! Yalnız HTTPS konuşur, yalnız yerel ağdan gelen bağlantıyı kabul eder ve yalnız kendi adıyla
//! çağrılınca yanıt verir. Dosya sunmaz: ne döneceğine adresi değil, verilen işlev karar verir.
use std::{
    borrow::Cow,
    collections::HashMap,
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use rustls::{ServerConfig, ServerConnection, StreamOwned, crypto::ring, pki_types::PrivatePkcs8KeyDer, version};

use crate::{
    cert::Pair,
    place::{Error, Fault, Result},
};

const HEAD: usize = 16 * 1024;
const BODY: usize = 64 * 1024;
/// Aynı anda açık bağlantı: toplam ve tek adresten.
const MOST: usize = 96;
const EACH: usize = 24;
/// Bir isteğin tamamı bu sürede gelmeli; boşta duran bağlantı bu kadar beklenir.
const WHOLE: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(20);

pub struct Request {
    pub method: String,
    /// Yalnız yol; soru işaretinden sonrası kullanılmaz.
    pub path: String,
    pub peer: IpAddr,
    /// TLS ile mi geldi? Şifresiz istek yalnız bu bilgisayardan ve izin verildiyse kabul edilir.
    pub secure: bool,
    /// Çağrıldığı ad ve kapı; izinli olduğu denetlenmiştir.
    pub host: String,
    headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?.split(';').filter_map(|c| c.trim().split_once('=')).find(|(n, _)| *n == name).map(|(_, v)| v)
    }
}

pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Cow<'static, [u8]>,
}

impl Reply {
    pub fn new(status: u16, kind: &'static str, body: impl Into<Cow<'static, [u8]>>) -> Self {
        Self { status, kind, headers: vec![], body: body.into() }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

type Handler = dyn Fn(&Request) -> Reply + Send + Sync;

struct Shared {
    config: Arc<ServerConfig>,
    /// İzin verilen `Host` değerleri, küçük harfle.
    hosts: Vec<String>,
    rules: Rules,
    gate: Box<dyn Fn(&Request) -> bool + Send + Sync>,
    handler: Box<Handler>,
    open: Mutex<HashMap<IpAddr, usize>>,
    stop: AtomicBool,
}

/// Çalışan sunucu; bırakılınca kapanır ve kapısını boşaltır.
pub struct Server {
    port: u16,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// `names`: bu bilgisayarın adları ve adresleri, tercih edilen başta. `port` 0 ise boş bir kapı bulunur.
pub fn serve(port: u16, names: &[String], pair: Pair, handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Result<Server> {
    open(port, names, pair, &Rules::default(), |_| false, handler)
}

/// Sunucunun sınırları.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// Ağdan bağlanılamaz, yalnız bu bilgisayardaki programlar ulaşır.
    pub own: bool,
    /// Bu bilgisayardan gelen istek şifresiz de olabilir.
    pub plain: bool,
    /// En büyük istek (bayt) ve bir isteğin en uzun süresi.
    pub body: usize,
    pub whole: Duration,
}

impl Default for Rules {
    fn default() -> Self {
        Self { own: false, plain: false, body: BODY, whole: WHOLE }
    }
}

/// `gate`: 64 KB'tan büyük isteğin gövdesi okunmadan önce başlıklarına bakılır; anahtarı olmayan
/// bilgisayarın belleğini dolduramaz.
pub fn open(
    port: u16,
    names: &[String],
    pair: Pair,
    rules: &Rules,
    gate: impl Fn(&Request) -> bool + Send + Sync + 'static,
    handler: impl Fn(&Request) -> Reply + Send + Sync + 'static,
) -> Result<Server> {
    let bad = |e: rustls::Error| Error::new(Fault::Refused, e);
    #[allow(deprecated)]
    let provider = Arc::new(ring::default_provider());
    let chain = vec![pair.leaf.into(), pair.root.into()];
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&version::TLS13, &version::TLS12])
        .and_then(|b| b.with_no_client_auth().with_single_cert(chain, PrivatePkcs8KeyDer::from(pair.key).into()));
    let mut config = config.map_err(bad)?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    // Testler ve geliştirme sunucusu ağa açılmaz.
    let own = rules.own || std::env::var_os("SNP_EKRAN").is_some_and(|v| v == "yerel");
    let listener = TcpListener::bind((if own { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }, port)).map_err(|e| Error::new(Fault::Refused, e))?;
    let port = listener.local_addr().map_err(|e| Error::new(Fault::Refused, e))?.port();
    let hosts = names.iter().map(|n| if port == 443 { n.to_lowercase() } else { format!("{}:{port}", n.to_lowercase()) }).collect();
    let shared = Arc::new(Shared {
        config: Arc::new(config),
        hosts,
        rules: *rules,
        gate: Box::new(gate),
        handler: Box::new(handler),
        open: Mutex::default(),
        stop: AtomicBool::new(false),
    });
    let own = shared.clone();
    let thread = std::thread::spawn(move || accept(&listener, &own));
    Ok(Server { port, shared, thread: Some(thread) })
}

impl Server {
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        // Bekleyen `accept` ancak yeni bir bağlantıyla uyanır.
        let woken = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_secs(1)).is_ok();
        if let Some(t) = self.thread.take().filter(|_| woken) {
            t.join().ok();
        }
    }
}

/// Yerel ağdan mı? İnternetten veya başka bir ağdan gelen bağlantı hiç konuşulmadan kapanır.
fn near(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback(),
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::Acquire) {
            return;
        }
        let Ok(stream) = stream else {
            // Dosya sınırı dolmuş olabilir; boşa dönülmesin.
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let Ok(peer) = stream.peer_addr().map(|a| a.ip()) else { continue };
        if !near(peer) || !enter(shared, peer) {
            stream.shutdown(Shutdown::Both).ok();
            continue;
        }
        let own = shared.clone();
        let started = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
            // Bir istekteki hata yalnız o bağlantıyı düşürmeli; yer her durumda boşalır.
            let _left = Leave(&own, peer);
            talk(stream, peer, &own).ok();
        });
        if started.is_err() {
            leave(shared, peer);
        }
    }
}

struct Leave<'a>(&'a Shared, IpAddr);

impl Drop for Leave<'_> {
    fn drop(&mut self) {
        leave(self.0, self.1);
    }
}

fn enter(shared: &Shared, peer: IpAddr) -> bool {
    let mut open = shared.open.lock().unwrap_or_else(PoisonError::into_inner);
    if open.values().sum::<usize>() >= MOST || open.get(&peer).is_some_and(|n| *n >= EACH) {
        return false;
    }
    *open.entry(peer).or_default() += 1;
    true
}

fn leave(shared: &Shared, peer: IpAddr) {
    let mut open = shared.open.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(n) = open.get_mut(&peer) {
        *n -= 1;
        if *n == 0 {
            open.remove(&peer);
        }
    }
}

/// Okuma süresi baytlar arasına değil, isteğin tamamına konur: damla damla gelen istek yer tutmaz.
struct Timed {
    stream: TcpStream,
    end: Instant,
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn talk(stream: TcpStream, peer: IpAddr, shared: &Shared) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let whole = shared.rules.whole;
    stream.set_write_timeout(Some(whole))?;
    stream.set_read_timeout(Some(WHOLE))?;
    let mut first = [0];
    if stream.peek(&mut first)? == 0 {
        return Ok(());
    }
    let mut timed = Timed { stream, end: Instant::now() + whole };
    if first[0] != 0x16 {
        return if shared.rules.plain && peer.is_loopback() {
            answer(&mut timed, (peer, false), shared, |s| s, |_| Ok(()))
        } else {
            plain(timed.stream, shared)
        };
    }
    let connection = ServerConnection::new(shared.config.clone()).map_err(io::Error::other)?;
    let mut s = StreamOwned::new(connection, timed);
    answer(
        &mut s,
        (peer, true),
        shared,
        |s| &mut s.sock,
        |s| {
            s.conn.send_close_notify();
            s.flush()
        },
    )
}

/// Bağlantı açık kaldıkça istekleri sırayla yanıtlar.
fn answer<S: Read + Write>(
    s: &mut S,
    peer: (IpAddr, bool),
    shared: &Shared,
    sock: impl Fn(&mut S) -> &mut Timed,
    bye: impl Fn(&mut S) -> io::Result<()>,
) -> io::Result<()> {
    let whole = shared.rules.whole;
    let mut buffer = vec![];
    loop {
        // Önce ilk bayt beklenir; süre istek başlayınca işler.
        if buffer.is_empty() {
            sock(s).end = Instant::now() + IDLE;
            let mut chunk = [0; 4096];
            let n = s.read(&mut chunk)?;
            if n == 0 {
                return Ok(());
            }
            buffer.extend_from_slice(&chunk[..n]);
        }
        sock(s).end = Instant::now() + whole;
        let (reply, keep) = match read(s, &mut buffer, peer, shared) {
            Ok(Some((request, keep))) => {
                if shared.stop.load(Ordering::Acquire) {
                    return Ok(());
                }
                let reply = (shared.handler)(&request);
                (reply, keep)
            }
            Ok(None) => return Ok(()),
            Err(status) => (Reply::new(status, "text/plain; charset=utf-8", b"".as_slice()), false),
        };
        write(s, &reply, keep)?;
        if !keep {
            bye(s)?;
            let s = sock(s);
            // Okunmamış veri kaldıysa kapatmak yanıtı da düşürür; karşı tarafın kapatması kısaca beklenir.
            s.stream.shutdown(Shutdown::Write).ok();
            s.end = Instant::now() + Duration::from_secs(1);
            let mut rest = [0; 4096];
            while s.read(&mut rest).is_ok_and(|n| n > 0) {}
            return Ok(());
        }
    }
}

/// Adresi `http://` ile yazana doğrusu gösterilir; içerik verilmez.
fn plain(mut stream: TcpStream, shared: &Shared) -> io::Result<()> {
    let mut skip = [0; 2048];
    if stream.read(&mut skip)? == 0 {
        return Ok(());
    }
    let to = shared.hosts.first().map(String::as_str).unwrap_or_default();
    write!(stream, "HTTP/1.1 307 Temporary Redirect\r\nLocation: https://{to}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    stream.shutdown(Shutdown::Write)
}

/// Bir isteği okur; `Err` dönülecek durum kodudur. `buffer`da sonraki isteğin başı kalabilir.
fn read(s: &mut impl Read, buffer: &mut Vec<u8>, (peer, secure): (IpAddr, bool), shared: &Shared) -> std::result::Result<Option<(Request, bool)>, u16> {
    let more = |s: &mut dyn Read, buffer: &mut Vec<u8>| -> Option<()> {
        let mut chunk = [0; 4096];
        let n = s.read(&mut chunk).ok().filter(|n| *n > 0)?;
        buffer.extend_from_slice(&chunk[..n]);
        Some(())
    };
    let (mut request, length, keep, used) = loop {
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut r = httparse::Request::new(&mut headers);
        match r.parse(buffer) {
            Ok(httparse::Status::Complete(used)) => break head(&r, (peer, secure), shared).map(|(q, length, keep)| (q, length, keep, used))?,
            Ok(httparse::Status::Partial) if buffer.len() >= HEAD => return Err(431),
            Ok(httparse::Status::Partial) => {
                if more(s, buffer).is_none() {
                    return Ok(None);
                }
            }
            Err(httparse::Error::TooManyHeaders) => return Err(431),
            Err(_) => return Err(400),
        }
    };
    while buffer.len() < used + length {
        if more(s, buffer).is_none() {
            return Ok(None);
        }
    }
    request.body = buffer[used..used + length].to_vec();
    buffer.drain(..used + length);
    Ok(Some((request, keep)))
}

fn head(r: &httparse::Request, (peer, secure): (IpAddr, bool), shared: &Shared) -> std::result::Result<(Request, usize, bool), u16> {
    let mut headers: HashMap<String, String> = HashMap::new();
    for h in r.headers.iter() {
        let (name, value) = (h.name.to_ascii_lowercase(), std::str::from_utf8(h.value).map_err(|_| 400u16)?);
        // İki kez yazılan başlık iki ayrı okunabilir; bağlantının sınırı bulanıklaşmasın.
        if headers.insert(name.clone(), value.trim().to_owned()).is_some()
            && matches!(name.as_str(), "host" | "content-length" | "origin" | "cookie" | "authorization")
        {
            return Err(400);
        }
    }
    if headers.contains_key("transfer-encoding") {
        return Err(411);
    }
    let length = match headers.get("content-length") {
        None => 0,
        Some(v) if v.bytes().all(|b| b.is_ascii_digit()) => v.parse::<usize>().map_err(|_| 413u16)?,
        Some(_) => return Err(400),
    };
    if length > shared.rules.body {
        return Err(413);
    }
    // Başka bir sitenin adı bu bilgisayara yönlendirilmiş olabilir (DNS rebinding).
    let host = headers.get("host").map(|h| h.to_ascii_lowercase()).filter(|h| shared.hosts.contains(h)).ok_or(421u16)?;
    let old = r.version == Some(0);
    let keep = match headers.get("connection").map(|c| c.to_ascii_lowercase()) {
        Some(c) if c.contains("close") => false,
        Some(c) if c.contains("keep-alive") => true,
        _ => !old,
    };
    let path = r.path.unwrap_or_default().split('?').next().unwrap_or_default().to_owned();
    let request = Request { method: r.method.unwrap_or_default().to_owned(), path, peer, secure, host, headers, body: vec![] };
    if length > BODY && !(shared.gate)(&request) {
        return Err(401);
    }
    Ok((request, length, keep))
}

fn write(s: &mut impl Write, r: &Reply, keep: bool) -> io::Result<()> {
    let reason = match r.status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        422 => "Unprocessable Content",
        421 => "Misdirected Request",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\n", r.status, r.kind, r.body.len());
    for (name, value) in &r.headers {
        // Satır sonu taşıyan değer başlık ekleyebilir.
        if value.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            head += &format!("{name}: {value}\r\n");
        }
    }
    head += "X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nCross-Origin-Resource-Policy: same-origin\r\n";
    head += if keep { "Connection: keep-alive\r\n\r\n" } else { "Connection: close\r\n\r\n" };
    s.write_all(head.as_bytes())?;
    s.write_all(&r.body)?;
    s.flush()
}

/// Bu bilgisayarın yerel ağdaki adresleri; dışarı çıkışta kullanılan başta. Hiçbir şey gönderilmez:
/// UDP'de `connect` yalnız hangi arayüzün kullanılacağını seçer.
pub fn addresses() -> Vec<Ipv4Addr> {
    let route = |to: [u8; 4]| {
        let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        s.connect((Ipv4Addr::from(to), 9)).ok()?;
        match s.local_addr().ok()? {
            SocketAddr::V4(a) => Some(*a.ip()),
            SocketAddr::V6(_) => None,
        }
    };
    let mut out: Vec<Ipv4Addr> = vec![];
    for ip in [[192, 0, 2, 1], [192, 168, 255, 254], [10, 255, 255, 254], [172, 31, 255, 254]].into_iter().filter_map(route) {
        if (ip.is_private() || ip.is_link_local()) && !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

/// Bilgisayarın ağdaki adı, alan adı olmadan.
pub fn computer() -> Option<String> {
    let name = std::env::var("COMPUTERNAME").ok().or_else(|| {
        if cfg!(windows) {
            return None;
        }
        String::from_utf8(std::process::Command::new("hostname").output().ok()?.stdout).ok()
    })?;
    let name = name.trim().split('.').next().unwrap_or_default().to_lowercase();
    let good = !name.is_empty() && name.len() <= 63 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && !name.starts_with('-');
    (good && name != "localhost").then_some(name)
}

/// Adın karşılığı olan bütün yerel adresler; ad sunucusunu bekleyebilir.
pub fn all() -> Vec<Ipv4Addr> {
    let mut out = addresses();
    let found = computer().and_then(|n| (n.as_str(), 0).to_socket_addrs().ok()).into_iter().flatten();
    for a in found {
        if let IpAddr::V4(ip) = a.ip()
            && (ip.is_private() || ip.is_link_local())
            && !out.contains(&ip)
        {
            out.push(ip);
        }
    }
    out
}

/// İşletim sisteminin rastgele kaynağından anahtar.
pub fn random<const N: usize>() -> [u8; N] {
    rand::random()
}

/// Windows Güvenlik Duvarı bu programa gelen bağlantıyı engelliyor mu? Yalnız kurallar okunur.
/// Engelleme varsa `Some(true)`, izin varsa `Some(false)`, kural yoksa veya bilinemiyorsa `None`.
#[cfg(windows)]
pub fn walled(exe: &std::path::Path) -> Option<bool> {
    use std::os::windows::process::CommandExt;
    const KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
    // 0x0800_0000: siyah pencere açılmasın.
    let out = std::process::Command::new("reg").args(["query", KEY]).creation_flags(0x0800_0000).output().ok()?;
    rule(&String::from_utf8_lossy(&out.stdout), &exe.to_string_lossy())
}

#[cfg(not(windows))]
pub fn walled(_: &std::path::Path) -> Option<bool> {
    None
}

/// Engel izinden önce gelir. Çıktının harf kodlaması belli değildir, ASCII dışı harfler karşılaştırılmaz.
#[cfg(any(windows, test))]
fn rule(rules: &str, exe: &str) -> Option<bool> {
    let plain = |s: &str| s.chars().filter(char::is_ascii).collect::<String>().to_ascii_lowercase();
    let own = format!("|app={}|", plain(exe));
    let mut found = None;
    for line in rules.lines().map(plain).filter(|l| l.contains(&own) && l.contains("|active=true|") && l.contains("|dir=in|")) {
        if line.contains("|action=block|") {
            return Some(true);
        }
        found = Some(false);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yalniz_yerel_ag() {
        for ip in ["127.0.0.1", "192.168.1.5", "10.1.2.3", "172.20.0.1", "169.254.3.4", "::1"] {
            assert!(near(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "172.32.0.1", "192.169.0.1", "100.64.0.1", "2001:db8::1", "::ffff:192.168.1.5"] {
            assert!(!near(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn guvenlik_duvari_kurali() {
        let exe = r"C:\Program Files\SmartNestPro\smartnestpro.exe";
        let line = |action: &str, active: &str, app: &str| {
            format!("    {{A}}    REG_SZ    v2.31|Action={action}|Active={active}|Dir=In|Protocol=6|App={app}|Name=x|\r\n")
        };
        assert_eq!(rule(&line("Allow", "TRUE", r"C:\baska.exe"), exe), None);
        assert_eq!(rule(&line("Allow", "TRUE", exe), exe), Some(false));
        assert_eq!(rule(&(line("Allow", "TRUE", exe) + &line("Block", "TRUE", &exe.to_uppercase())), exe), Some(true));
        assert_eq!(rule(&line("Block", "FALSE", exe), exe), None);
        // Klasör adındaki harfler başka kodlamayla gelir.
        assert_eq!(rule(&line("Block", "TRUE", "C:\\\u{fffd}retim\\a.exe"), "C:\\Üretim\\a.exe"), Some(true));
    }

    /// Şifresiz bir istek gönderir, durum satırındaki sayıyı döndürür.
    fn ask(port: u16, head: &str, body: usize) -> u16 {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "POST / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{head}Content-Length: {body}\r\n\r\n").unwrap();
        s.write_all(&vec![b'x'; body]).ok();
        let mut all = vec![];
        s.read_to_end(&mut all).ok();
        String::from_utf8_lossy(&all).split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0)
    }

    #[test]
    fn buyuk_istek_once_anahtar_ister() {
        let names = ["127.0.0.1".to_owned()];
        let open = |rules: &Rules| {
            let (pair, _) = crate::cert::Identity::default().fit(&names, None, 1_800_000_000).unwrap();
            let gate = |r: &Request| r.header("authorization") == Some("Bearer a");
            super::open(0, &names, pair, rules, gate, |r| Reply::new(if r.secure { 500 } else { 200 }, "text/plain", r.body.len().to_string().into_bytes()))
                .unwrap()
        };
        let s = open(&Rules { own: true, plain: true, body: 200_000, whole: WHOLE });
        let key = "Authorization: Bearer a\r\n";
        assert_eq!((ask(s.port(), "", 10), ask(s.port(), "", BODY + 1), ask(s.port(), key, BODY + 1), ask(s.port(), key, 200_001)), (200, 401, 200, 413));
        // İki kez yazılan anahtarın hangisinin sayılacağı belirsizdir.
        assert_eq!(ask(s.port(), "Authorization: Bearer b\r\nAuthorization: Bearer a\r\n", 1), 400);
        // Şifresiz istek yalnız izin verilen sunucuda yanıtlanır; öbürü tarayıcıyı https'e yollar.
        let s = open(&Rules { own: true, ..Rules::default() });
        assert_ne!(ask(s.port(), key, 1), 200);
    }

    #[test]
    fn adresler_yereldir() {
        assert!(all().iter().all(|ip| near(IpAddr::V4(*ip)) && !ip.is_loopback()));
        assert!(computer().is_none_or(|n| !n.contains(['.', ' ', '\n'])));
    }
}
