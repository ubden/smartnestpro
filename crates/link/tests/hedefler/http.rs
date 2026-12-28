//! Denetleyicilerin kaynak kodundaki davranışı taklit eden sunucular.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
};

use snp_link::{Fault, Kind, Link, send, test};

use crate::{PASSWORD, Shared, contract, stranger, work};

pub struct Request {
    pub method: String,
    /// Çözülmüş yol, sorgusuz.
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, Vec<u8>)>,
    pub body: Vec<u8>,
    /// Gövdenin yalnız bir bölümü geldi, sonra bağlantı kopacak.
    pub cut: bool,
}

impl Request {
    pub fn head(&self, name: &str) -> String {
        String::from_utf8_lossy(self.headers.iter().find(|h| h.0 == name).map_or(b"", |h| &h.1)).into_owned()
    }

    pub fn arg(&self, name: &str) -> String {
        self.query.iter().find(|q| q.0 == name).map(|q| q.1.clone()).unwrap_or_default()
    }
}

fn decode(s: &str) -> String {
    let (b, mut i, mut out) = (s.as_bytes(), 0, vec![]);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn read(s: &mut TcpStream, state: &Shared) -> Option<Request> {
    let mut head = vec![];
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0];
        if s.read(&mut b).ok()? == 0 {
            return None;
        }
        head.push(b[0]);
    }
    let mut lines = head[..head.len() - 4].split(|b| *b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let first = String::from_utf8(lines.next()?.into()).unwrap();
    let mut words = first.split(' ');
    let (method, url) = (words.next()?.to_owned(), words.next()?.to_owned());
    state.lock().log.push(first.clone());
    let headers: Vec<_> = lines
        .map(|l| {
            let i = l.iter().position(|b| *b == b':').unwrap();
            (String::from_utf8(l[..i].into()).unwrap().to_ascii_lowercase(), l[i + 1..].trim_ascii().to_vec())
        })
        .collect();
    let size = headers.iter().find(|h| h.0 == "content-length").map_or(0, |h| String::from_utf8_lossy(&h.1).parse::<usize>().unwrap());
    let cut = state.lock().cut && size > 100_000;
    let mut body = vec![0; if cut { size / 3 } else { size }];
    s.read_exact(&mut body).ok()?;
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let query = query.split('&').filter(|q| !q.is_empty()).map(|q| q.split_once('=').unwrap_or((q, ""))).map(|(k, v)| (decode(k), decode(v))).collect();
    Some(Request { method, path: decode(path), query, headers, body, cut })
}

type Reply = (u16, String, Vec<u8>);

/// `answer`: isteğin yanıtı; `None` bağlantıyı koparır.
pub fn serve(state: &Shared, answer: impl Fn(&Shared, Request) -> Option<Reply> + Send + Sync + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (state, answer) = (state.clone(), Arc::new(answer));
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let (state, answer) = (state.clone(), answer.clone());
            std::thread::spawn(move || {
                while let Some(r) = read(&mut s, &state) {
                    if state.lock().gone {
                        return;
                    }
                    let Some((status, extra, body)) = answer(&state, r) else {
                        state.lock().gone = true;
                        return;
                    };
                    let head = format!("HTTP/1.1 {status} x\r\nContent-Length: {}\r\n{extra}\r\n", body.len());
                    if s.write_all(head.as_bytes()).and_then(|()| s.write_all(&body)).is_err() {
                        return;
                    }
                }
            });
        }
    });
    port
}

fn reply(status: u16) -> Option<Reply> {
    Some((status, String::new(), vec![]))
}

fn json(text: &str) -> Option<Reply> {
    Some((200, "Content-Type: application/json\r\n".into(), text.into()))
}

fn device(kind: Kind, port: u16, path: &str) -> Link {
    Link { kind, host: "127.0.0.1".into(), port, path: path.into(), ..Default::default() }
}

/// FluidNC `WebDAV.cpp`: PUT hedefi hemen "w" ile açar; MOVE hedefin varlığına bakmaz.
fn fluidnc(state: &Shared, r: Request) -> Option<Reply> {
    if r.path == "/login" {
        let body = String::from_utf8(r.body).unwrap();
        let good = body.contains(&format!("PASSWORD={PASSWORD}")) && body.contains("USER=admin") && body.contains("SUBMIT=");
        return if good { Some((200, "Set-Cookie: ESPSESSIONID=abc; path=/\r\n".into(), b"{}".into())) } else { reply(401) };
    }
    assert_eq!(r.head("cookie"), "ESPSESSIONID=abc");
    assert!(!r.head("accept-encoding").contains("gzip"));
    let mut s = state.lock();
    match r.method.as_str() {
        "PROPFIND" => reply(if r.path == "/sd/isler" { 207 } else { 404 }),
        "GET" => match s.files.get(&r.path) {
            Some(b) => Some((200, String::new(), b.clone())),
            None => reply(404),
        },
        "PUT" if s.full => {
            s.files.remove(&r.path);
            reply(507)
        }
        "PUT" => {
            s.files.insert(r.path, r.body);
            if r.cut { None } else { reply(201) }
        }
        "MOVE" => {
            // Başlık çözülmeden okunur ve başındaki "/sd" atılır.
            let to = r.head("destination");
            assert!(to.starts_with("/sd/isler/"), "{to}");
            match s.files.remove(&r.path) {
                Some(b) => {
                    s.files.insert(to, b);
                    reply(201)
                }
                None => reply(404),
            }
        }
        "DELETE" => reply(if s.files.remove(&r.path).is_some() { 204 } else { 404 }),
        _ => reply(400),
    }
}

#[test]
fn fluidnc_webdav() {
    let state = Shared::default();
    let link = Link { user: "admin".into(), ..device(Kind::Fluidnc, serve(&state, fluidnc), "/isler/") };
    contract(&link, &state, |n| format!("/sd/isler/{n}"), "N-0001 çöp.nc");
    stranger(&link, "yanlis-parola", Fault::Auth);
    stranger(&Link { path: "yok".into(), ..link }, PASSWORD, Fault::Missing);
}

/// Giriş istemeyen cihazda parola yazılmaz ve kart yoksa 503 gelir.
#[test]
fn fluidnc_without_card() {
    let state = Shared::default();
    let port = serve(&state, |_, r| {
        assert_ne!(r.path, "/login");
        reply(503)
    });
    stranger(&device(Kind::Fluidnc, port, ""), "", Fault::Missing);
}

/// grblHAL `http_upload.c` ve `fs_handlers.c`: dosya adı başlığın son değeridir, klasörün
/// listesi her yanıtta gelir, yarım kalan yükleme silinir.
fn grblhal(state: &Shared, r: Request) -> Option<Reply> {
    let list = |s: &crate::State, folder: &str| {
        let files: Vec<_> = s
            .files
            .iter()
            .filter_map(|(k, v)| Some(format!("{{\"name\":\"{}\",\"size\":\"{}\"}}", k.strip_prefix(&format!("/sd{folder}"))?, v.len())))
            .collect();
        json(&format!("{{\"files\":[{}],\"path\":\"{folder}\",\"status\":\"ok\"}}", files.join(",")))
    };
    if r.path == "/login" {
        let body = String::from_utf8(r.body.clone()).unwrap();
        assert!(r.head("content-type").starts_with("multipart/form-data; boundary="));
        let good = body.contains(&format!("name=\"PASSWORD\"\r\n\r\n{PASSWORD}\r\n")) && body.contains("name=\"USER\"\r\n\r\nadmin\r\n");
        return if good { Some((200, "Set-Cookie: SESSIONID=1; path=/\r\n".into(), b"{}".into())) } else { reply(401) };
    }
    if let Some(p) = r.path.strip_prefix("/sd/") {
        return match state.lock().files.get(&format!("/sd/{p}")) {
            Some(b) => Some((200, String::new(), b.clone())),
            None => reply(404),
        };
    }
    assert_eq!(r.path, "/upload");
    let mut s = state.lock();
    if r.method == "GET" {
        let folder = r.arg("path");
        if folder != "/isler/" {
            return json("{\"status\":\"No SD card\"}");
        }
        if r.arg("action") == "delete" {
            s.files.remove(&format!("/sd{folder}{}", r.arg("filename")));
        }
        return list(&s, &folder);
    }
    if r.cut {
        return None;
    }
    let kind = r.head("content-type");
    let border = format!("--{}", kind.split_once("boundary=").unwrap().1);
    let (mut size, mut file) = (None, None);
    let mut rest = r.body.as_slice();
    let seek = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).position(|w| w == needle);
    while let Some(i) = seek(rest, border.as_bytes()) {
        rest = &rest[i + border.len()..];
        if rest.starts_with(b"--") {
            break;
        }
        let head = String::from_utf8(rest[2..seek(rest, b"\r\n\r\n").unwrap()].into()).unwrap();
        let data = &rest[seek(rest, b"\r\n\r\n").unwrap() + 4..];
        let data = &data[..seek(data, format!("\r\n{border}").as_bytes()).unwrap()];
        let line = head.lines().next().unwrap();
        if line.contains("name=\"path\"") {
            assert_eq!(data, b"/isler/");
        } else if let Some(i) = line.find("filename=\"") {
            let name = &line[i + 10..line.len() - 1];
            assert!(head.lines().nth(1).unwrap().starts_with("Content-Type:"));
            file = Some((format!("/sd{name}"), data.to_vec()));
        } else {
            size = Some(String::from_utf8(data.into()).unwrap().parse::<usize>().unwrap());
        }
    }
    let (name, data) = file.unwrap();
    assert_eq!(size, Some(data.len()));
    if s.full {
        s.files.remove(&name)
    } else {
        s.files.insert(name, data)
    };
    list(&s, "/isler/")
}

#[test]
fn grblhal_upload() {
    let state = Shared::default();
    let link = Link { user: "admin".into(), ..device(Kind::Grblhal, serve(&state, grblhal), "isler") };
    // Cihaz "yer yok" demez; dosya listede olmadığı için anlaşılır.
    let full = |link: &Link| {
        state.lock().full = true;
        let e = send(link, PASSWORD, "a.nc", b"G21\n", false, &work()).unwrap_err();
        state.lock().full = false;
        e.fault
    };
    assert_eq!(full(&link), Fault::Damaged);
    stranger(&link, "yanlis-parola", Fault::Auth);
    stranger(&Link { path: "yok".into(), ..link.clone() }, PASSWORD, Fault::Missing);
    let e = send(&link, PASSWORD, "a\".nc", b"x", false, &work()).unwrap_err();
    assert_eq!(e.fault, Fault::Address);
    device_contract(&link, &state);
}

/// Ortak sözleşmenin grblHAL'e uyan bölümü: yeniden adlandırma ve "yer yok" yanıtı yoktur.
fn device_contract(link: &Link, state: &Shared) {
    let long: Vec<u8> = (0..300_000_u32).map(|i| b'A' + (i % 23) as u8).collect();
    let put = |name: &str, b: &[u8], over| send(link, PASSWORD, name, b, over, &work());
    test(link, PASSWORD).unwrap();
    assert!(state.names().is_empty());
    assert!(put("N-0001.nc", &long, false).unwrap().checked);
    assert!(put("N-0001.nc", &long, false).unwrap().same);
    assert_eq!(put("n-0001.NC", b"x", false).unwrap_err().fault, Fault::Exists);
    put("N-0001.nc", b"yeni", true).unwrap();
    assert_eq!(state.lock().files["/sd/isler/N-0001.nc"], b"yeni");
    state.lock().cut = true;
    assert_eq!(put("N-0002.nc", &long, false).unwrap_err().fault, Fault::Unreachable);
    assert_eq!(state.names(), ["/sd/isler/N-0001.nc"]);
    assert!(state.lock().log.iter().all(|l| !l.contains("/command")));
}

/// RepRapFirmware `HttpResponder.cpp`: özet tutmazsa yükleme atılır.
fn duet(state: &Shared, r: Request) -> Option<Reply> {
    if r.path == "/rr_connect" {
        let good = r.arg("password") == PASSWORD && r.arg("sessionKey") == "yes";
        return json(if good { "{\"err\":0,\"sessionTimeout\":8000,\"apiLevel\":2,\"sessionKey\":4242}" } else { "{\"err\":1}" });
    }
    if r.head("x-session-key") != "4242" {
        return reply(401);
    }
    let mut s = state.lock();
    let err = |n: u8| json(&format!("{{\"err\":{n}}}"));
    match r.path.as_str() {
        "/rr_disconnect" => err(0),
        "/rr_filelist" => {
            if r.arg("dir") == "0:/gcodes" {
                json("{\"dir\":\"0:/gcodes\",\"first\":0,\"files\":[],\"next\":0}")
            } else {
                json("{\"err\":2}")
            }
        }
        "/rr_download" => match s.files.get(&r.arg("name")) {
            Some(b) => Some((200, String::new(), b.clone())),
            None => reply(404),
        },
        "/rr_upload" => {
            assert_eq!(r.method, "POST");
            if r.cut {
                return None;
            }
            assert_eq!(r.arg("crc32").len(), 8.min(r.arg("crc32").len()));
            if s.full {
                return err(1);
            }
            s.files.insert(r.arg("name"), r.body);
            err(0)
        }
        "/rr_move" => {
            let to = r.arg("new");
            if s.files.contains_key(&to) && r.arg("deleteexisting") != "yes" {
                return err(1);
            }
            match s.files.remove(&r.arg("old")) {
                Some(b) => {
                    s.files.insert(to, b);
                    err(0)
                }
                None => err(1),
            }
        }
        "/rr_delete" => err(u8::from(s.files.remove(&r.arg("name")).is_none())),
        p => panic!("beklenmeyen adres: {p}"),
    }
}

#[test]
fn duet_upload() {
    let state = Shared::default();
    let link = device(Kind::Duet, serve(&state, duet), "");
    contract(&link, &state, |n| format!("0:/gcodes/{n}"), "N-0001 çöp.nc");
    stranger(&link, "yanlis-parola", Fault::Auth);
    stranger(&Link { path: "yok".into(), ..link }, PASSWORD, Fault::Missing);
}

/// Cihaz bizi başka adrese yollayamaz; parola oraya gitmez.
#[test]
fn redirects_are_not_followed() {
    let other = Shared::default();
    let away = serve(&other, |_, _| reply(200));
    let state = Shared::default();
    let port = serve(&state, move |_, _| Some((302, format!("Location: http://127.0.0.1:{away}/x\r\n"), vec![])));
    for kind in [Kind::Fluidnc, Kind::Grblhal, Kind::Duet] {
        assert!(test(&Link { user: "admin".into(), ..device(kind, port, "") }, PASSWORD).is_err());
    }
    assert!(other.lock().log.is_empty());
}

/// Etiket yazıcısı: baytlar olduğu gibi gider.
#[test]
fn raw_printer() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let link = device(Kind::Raw, listener.local_addr().unwrap().port(), "");
    let got = std::thread::spawn(move || {
        let mut all = vec![];
        listener.accept().unwrap().0.read_to_end(&mut all).unwrap();
        all
    });
    send(&link, "", "etiket.zpl", b"^XA^FDDeneme^FS^XZ", false, &work()).unwrap();
    assert_eq!(got.join().unwrap(), b"^XA^FDDeneme^FS^XZ");
}
