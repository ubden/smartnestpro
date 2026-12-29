//! Atölye ekranı: kesim kayıtları, sıra, öğrenen süre, rapor; ve ağdan gelen istekler.
#![allow(deprecated)]
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use rusqlite::Connection;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme, StreamOwned,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::ring,
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use serde_json::{Value, json};
use snp_app::{App, Config, Tools};

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş")
}

struct Shop(App, PathBuf);

impl Shop {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pano-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self::open(dir)
    }

    fn open(dir: PathBuf) -> Self {
        Self(App::new(Config { exe: worker(), tools: Tools::default(), data: dir.join("veri") }).unwrap(), dir)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.0.call(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn fails(&self, name: &str, args: Value) -> String {
        self.0.call(name, args).expect_err(name)["code"].as_str().unwrap_or_default().to_string()
    }

    /// Her biri dört parçalı `sheets` plaka yayımlar; plaka 260 × 400, üstte artık kalır.
    fn released(&self, sheets: u32) -> Value {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60"><g id="kes" fill="none" stroke="red"><path d="M0 0h100v60h-100z"/></g></svg>"#;
        let file = self.1.join("Kapak.svg");
        std::fs::write(&file, svg).unwrap();
        self.call("files.add", json!({ "paths": [file] }));
        self.call("project.set", json!({ "name": "<b>Çöp</b> kovası", "material": "S235", "thickness": 3 }));
        self.call("plates.set", json!({ "plates": [{ "id": 0, "width": 260, "height": 150, "count": null, "cost": 100 }] }));
        let part = self.call("project.get", json!({}))["parts"][0]["id"].clone();
        self.call("part.set", json!({ "ids": [part], "quantity": sheets * 4 }));
        self.call("nest.set", json!({ "nest": { "gap": 5.0, "edge": 5.0, "seconds": 1.0 } }));
        self.call("nest.start", json!({}));
        let t = Instant::now();
        let view = loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                break p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
        };
        let ids: Vec<_> = view["result"]["layout"]["sheets"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
        self.call("sheet.release", json!({ "sheets": ids }))
    }

    fn floor(&self) -> Value {
        self.call("floor.get", json!({}))
    }

    /// Süren kesim `seconds` önce başlamış sayılır.
    fn back(&self, seconds: i64) {
        let db = Connection::open(self.1.join("veri/ayarlar.db")).unwrap();
        db.execute("UPDATE sheet_run SET started = started - ?1 WHERE state <> 'done'", [seconds]).unwrap();
        db.execute("UPDATE stop SET started = started - ?1 WHERE ended IS NULL", [seconds]).unwrap();
    }
}

fn number_of(floor: &Value, i: usize) -> &str {
    floor["machines"][0]["queue"][i]["number"].as_str().unwrap()
}

#[test]
fn a_sheet_is_cut_from_queue_to_stock() {
    let s = Shop::new("akis");
    let view = s.released(3);
    assert_eq!(view["released"].as_array().unwrap().len(), 3, "{}", view["released"]);
    let f = s.floor();
    let m = &f["machines"][0];
    assert_eq!((m["queue"].as_array().unwrap().len(), &m["now"], &m["waiting"], &m["unknown"]), (3, &Value::Null, &json!(3), &json!(0)));
    let (first, second) = (m["queue"][0]["program"].clone(), m["queue"][1]["program"].clone());
    assert!(m["queue"][0]["seconds"].as_f64().unwrap() > 0.0 && m["free"].as_i64().unwrap() > f["at"].as_i64().unwrap());
    assert_eq!((&m["queue"][0]["parts"][0]["quantity"], &m["queue"][0]["picture"]), (&json!(4), &json!(true)));
    // Ekrana fiyat gitmez.
    assert!(!f["machines"].to_string().contains("cost") && !f["machines"].to_string().contains("value"));

    s.call("floor.start", json!({ "program": first, "machine": 1 }));
    // Yinelenen istek ikinci kayıt açmaz; aynı makinede ikinci plaka başlamaz.
    s.call("floor.start", json!({ "program": first, "machine": 1 }));
    assert_eq!(s.fails("floor.start", json!({ "program": second, "machine": 1 })), "RunBusy");
    assert_eq!(s.fails("shop.program.cancel", json!({ "id": first })), "RunLive");
    assert_eq!(s.fails("floor.stop", json!({ "program": first, "reason": "uydurma" })), "BadNumber");
    s.back(100);
    s.call("floor.stop", json!({ "program": first, "reason": "gas", "note": " tüp bitti " }));
    s.back(50);
    let now = s.floor()["machines"][0]["now"].clone();
    assert_eq!((&now["run"]["state"], &now["run"]["stop"]["reason"], &now["run"]["stop"]["note"]), (&json!("paused"), &json!("gas"), &json!("tüp bitti")));
    // Duruşta geçen süre kesim sayılmaz.
    assert!((100..=103).contains(&now["run"]["work"].as_i64().unwrap()), "{now}");
    s.call("floor.stop", json!({ "program": first, "reason": "fault" }));
    s.call("floor.resume", json!({ "program": first }));

    for _ in 0..2 {
        s.call("floor.scrap", json!({ "program": first, "part": 0, "quantity": 1, "reason": "quality" }));
    }
    assert_eq!(s.fails("floor.scrap", json!({ "program": first, "part": 0, "quantity": 5, "reason": "quality" })), "BadNumber");
    let made = s.call("floor.done", json!({ "program": first, "remnants": [], "counted": true }));
    let m = &made["board"]["machines"][0];
    assert_eq!((&m["now"], &m["waiting"], &m["today"], &m["recent"][0]["program"]), (&Value::Null, &json!(2), &json!(1), &first));
    // İkinci "bitti" hata değildir, stok bir kez düşer.
    s.call("floor.done", json!({ "program": first, "remnants": [], "counted": true }));

    // Açık proje de kesildiğini bilir; bozulan parça yeniden kesilecekler arasındadır.
    let view = s.call("project.get", json!({})).clone();
    assert!(view["released"][0]["cut"].is_i64(), "{}", view["released"][0]);
    assert_eq!(view["parts"][0]["released"], 11);
    let r = s.call("floor.report", json!({ "days": 7 }));
    let m = &r["machines"][0];
    assert_eq!((&m["runs"], &m["parts"], &m["scrap"], &m["stop"], &m["oee"]), (&json!(1), &json!(4), &json!(1), &json!("fault"), &Value::Null));
    assert_eq!((&r["stops"][0]["reason"], &r["scraps"][0]["quantity"]), (&json!("fault"), &json!(1)));

    // Kesim kayıtları tablo olarak dosyaya gider; resim, yayımlanan plakanın kendisidir.
    let path = s.1.join("kesim.csv");
    s.call("list.table", json!({ "what": "runs", "format": "csv", "path": path }));
    let text = std::fs::read_to_string(&path).unwrap();
    let line = text.lines().find(|l| l.contains(number_of(&f, 0))).unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("kovası") && text.contains("Bozuk"), "{text}");
    let picture = s.call("floor.picture", json!({ "program": first }))["svg"].as_str().unwrap().to_owned();
    assert!(picture.contains("<svg ") && !picture.contains("<script"), "{picture}");
    assert_eq!(s.call("floor.picture", json!({ "program": 9999 }))["svg"], Value::Null);

    // Geri alınca kaydı ve bozuk adedi de gider.
    s.call("sheet.uncut", json!({ "id": view["released"][0]["id"] }));
    assert_eq!(s.floor()["machines"][0]["waiting"], 3);
    assert_eq!(s.call("project.get", json!({}))["parts"][0]["released"], 12);
    assert_eq!(s.call("floor.report", json!({ "days": 7 }))["machines"], json!([]));

    // Yanlış başlatılan iş sıraya döner.
    s.call("floor.start", json!({ "program": second, "machine": 1 }));
    s.call("floor.drop", json!({ "program": second }));
    assert_eq!(s.floor()["machines"][0]["waiting"], 3);
    // Bilgisayardan "kesildi" denen plakanın süresi ölçü sayılmaz.
    s.call("floor.start", json!({ "program": second, "machine": 1 }));
    s.call("shop.program.cut", json!({ "id": second }));
    let r = s.call("floor.report", json!({ "days": 7 }));
    assert_eq!((&r["machines"][0]["runs"], &r["machines"][0]["counted"]), (&json!(1), &json!(0)));
}

#[test]
fn remnants_go_to_stock_and_orders_know_the_scrap() {
    let s = Shop::new("artik");
    let view = s.released(1);
    let p = s.floor()["machines"][0]["queue"][0].clone();
    // 150 yükseklikte artık çıkmaz; kayıt da boş liste verir.
    assert!(p["rests"].is_array());
    let id = view["released"][0]["id"].clone();
    s.call("sheet.unrelease", json!({ "id": id }));
    s.call("plates.set", json!({ "plates": [{ "id": 0, "width": 260, "height": 1000, "count": null, "cost": 100 }] }));
    let view = s.released_again();
    let p = s.floor()["machines"][0]["queue"][0].clone();
    assert!(p["rests"][0]["height"].as_f64().unwrap() > 500.0, "{p}");
    s.call("floor.start", json!({ "program": p["program"], "machine": 1 }));
    assert_eq!(s.fails("floor.done", json!({ "program": p["program"], "remnants": [{ "index": 9 }] })), "NotFound");
    let made = s.call("floor.done", json!({ "program": p["program"], "remnants": [{ "index": 0, "location": " Raf önü ", "shelf": "A3" }] }));
    let rest = &made["made"]["remnants"][0];
    assert!(rest["code"].as_str().is_some_and(|c| !c.is_empty()), "{made}");
    let stock = s.call("shop.stocks", json!({}));
    let kept = stock.as_array().unwrap().iter().find(|x| x["id"] == rest["id"]).unwrap();
    assert_eq!((&kept["location"], &kept["shelf"], &kept["material"], &kept["thickness"]), (&json!("Raf önü"), &json!("A3"), &json!("S235"), &json!(3.0)));
    assert!(kept["cost"].as_f64().unwrap() > 0.0);
    assert_eq!(made["board"]["locations"], json!(["Raf önü"]));
    drop(view);
}

impl Shop {
    fn released_again(&self) -> Value {
        self.call("nest.start", json!({}));
        let t = Instant::now();
        let view = loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                break p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
        };
        self.call("sheet.release", json!({ "sheets": [view["result"]["layout"]["sheets"][0]["id"]] }))
    }
}

#[test]
fn measured_time_teaches_the_machine() {
    let s = Shop::new("sure");
    s.released(4);
    let queue = s.floor()["machines"][0]["queue"].clone();
    let expected = queue[0]["seconds"].as_f64().unwrap();
    for (i, p) in queue.as_array().unwrap().iter().take(3).enumerate() {
        s.call("floor.start", json!({ "program": p["program"], "machine": 1 }));
        s.back((expected * 2.0).round() as i64);
        s.call("floor.done", json!({ "program": p["program"], "remnants": [] }));
        let learn = s.call("floor.report", json!({ "days": 7 }))["learn"].clone();
        assert_eq!(learn.as_array().unwrap().len(), usize::from(i == 2), "{learn}");
    }
    let r = s.call("floor.report", json!({ "days": 7 }));
    let l = &r["learn"][0];
    assert_eq!((&l["runs"], &l["now"], &l["material"]), (&json!(3), &json!(1.0), &json!("S235")));
    assert!((1.8..2.4).contains(&r["machines"][0]["ratio"].as_f64().unwrap()), "{r}");
    let after = s.call("floor.learn", json!({ "machine": 1, "material": "S235", "thickness": 3, "factor": l["factor"], "days": 7 }));
    assert_eq!(after["learn"], json!([]));
    // Sıradaki plakanın süresi hemen değişir.
    let new = s.floor()["machines"][0]["queue"][0]["seconds"].as_f64().unwrap();
    assert!((new / expected - l["factor"].as_f64().unwrap()).abs() < 1e-6, "{new} {expected}");

    // Vardiya girilmeden OEE yok; girilince çarpanlarıyla gelir.
    assert_eq!(r["machines"][0]["oee"], Value::Null);
    let set = s.floor()["board"]["set"].clone();
    let shift = |days: [bool; 7]| json!({ "start": 0, "end": 0, "rest": 0, "days": days });
    let with = |shift: Value| {
        let mut b = set.clone();
        b["shift"] = shift;
        json!({ "board": b })
    };
    assert_eq!(s.fails("board.set", with(shift([false; 7]))), "BoardShift");
    s.call("board.set", with(shift([true; 7])));
    let oee = s.call("floor.report", json!({ "days": 7 }))["machines"][0]["oee"].clone();
    let (total, product) = (oee["total"].as_f64().unwrap(), ["available", "pace", "good"].iter().map(|k| oee[k].as_f64().unwrap()).product::<f64>());
    assert!(total > 0.0 && total <= 1.0 && (total - product).abs() < 1e-9 && oee["good"] == 1.0, "{oee}");
}

#[test]
fn work_is_shared_between_machines() {
    let s = Shop::new("dagitma");
    let all = s.call("machine.set", json!({ "machine": { "name": "Yavaş lazer", "kind": "laser" } }));
    let id = all["machines"].as_array().unwrap().last().unwrap()["id"].as_i64().unwrap();
    s.call("machine.use", json!({ "id": id }));
    let mut own = s.call("boot", json!({}))["settings"].clone();
    own["process"]["speed"] = json!(500.0);
    s.call("settings.set", json!({ "settings": own }));
    s.call("machine.use", json!({ "id": 1 }));
    s.released(3);
    let c = s.call("floor.compare", json!({}));
    let rows = c["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[1]["seconds"].as_f64().unwrap() > rows[0]["seconds"].as_f64().unwrap(), "{c}");
    assert!(rows.iter().all(|r| r["suits"] == true && r["cost"].as_f64().unwrap() > 0.0 && r["sheets"] == 3), "{c}");

    let queue = s.floor()["machines"][0]["queue"].clone();
    let ids: Vec<i64> = queue.as_array().unwrap().iter().map(|q| q["program"].as_i64().unwrap()).collect();
    let order = |f: &Value, m: usize| f["machines"][m]["queue"].as_array().unwrap().iter().map(|q| q["program"].as_i64().unwrap()).collect::<Vec<_>>();
    let f = s.call("floor.move", json!({ "program": ids[2], "machine": 1, "place": 0 }));
    assert_eq!(order(&f, 0), [ids[2], ids[0], ids[1]]);
    let f = s.call("floor.move", json!({ "program": ids[0], "machine": id, "place": null }));
    assert_eq!((order(&f, 0), order(&f, 1)), (vec![ids[2], ids[1]], vec![ids[0]]));
    // Süre o makinenin hızıyla hesaplanır.
    assert!(f["machines"][1]["queue"][0]["seconds"].as_f64().unwrap() > f["machines"][0]["queue"][0]["seconds"].as_f64().unwrap());
    let f = s.call("floor.sort", json!({ "machine": 1 }));
    assert_eq!(order(&f, 0), [ids[1], ids[2]]);
    // Kesim sürerken makine silinemez; bitince sırası seçili makineye kalır.
    s.call("floor.start", json!({ "program": ids[0], "machine": id }));
    assert_eq!(s.fails("machine.remove", json!({ "id": id })), "RunLive");
    s.call("floor.drop", json!({ "program": ids[0] }));
    s.call("machine.remove", json!({ "id": id }));
    assert_eq!(order(&s.floor(), 0).len(), 3);
}

// ---------------------------------------------------------------- ağ

/// Hangi sertifikanın geldiğini gösterir, denetlemez; telefonda "yine de devam et" demek gibi.
#[derive(Debug, Default)]
struct Any(Mutex<Vec<u8>>);

impl ServerCertVerifier for Any {
    fn verify_server_cert(
        &self,
        _: &CertificateDer,
        rest: &[CertificateDer],
        _: &ServerName,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        *self.0.lock().unwrap() = rest.first().map(|c| c.to_vec()).unwrap_or_default();
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        ring::default_provider().signature_verification_algorithms.supported_schemes()
    }
}

struct Phone {
    port: u16,
    config: Arc<ClientConfig>,
    cookie: String,
}

struct Got {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Got {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

fn insecure(any: Arc<Any>) -> Arc<ClientConfig> {
    let b = ClientConfig::builder_with_provider(Arc::new(ring::default_provider())).with_safe_default_protocol_versions().unwrap();
    Arc::new(b.dangerous().with_custom_certificate_verifier(any).with_no_client_auth())
}

impl Phone {
    fn new(port: u16) -> Self {
        Self { port, config: insecure(Arc::default()), cookie: String::new() }
    }

    /// İsteği olduğu gibi gönderir.
    fn raw(&self, text: &str) -> Got {
        let tcp = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let mut s = StreamOwned::new(ClientConnection::new(self.config.clone(), ServerName::try_from("127.0.0.1").unwrap()).unwrap(), tcp);
        s.write_all(text.as_bytes()).unwrap();
        let mut all = vec![];
        s.read_to_end(&mut all).ok();
        let end = all.windows(4).position(|w| w == b"\r\n\r\n").map_or(all.len(), |i| i + 4);
        let head = String::from_utf8_lossy(&all[..end]).into_owned();
        Got { status: head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0), head, body: all[end..].to_vec() }
    }

    fn send(&self, method: &str, path: &str, more: &str, body: &str) -> Got {
        let cookie = if self.cookie.is_empty() { String::new() } else { format!("Cookie: a=b; __Host-snp={}\r\n", self.cookie) };
        self.raw(&format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n{more}{cookie}Content-Length: {}\r\n\r\n{body}",
            self.port,
            body.len()
        ))
    }

    fn get(&self, path: &str) -> Got {
        self.send("GET", path, "X-Snp: tr\r\n", "")
    }

    fn post(&self, path: &str, body: Value) -> Got {
        self.send("POST", path, &format!("X-Snp: tr\r\nOrigin: https://127.0.0.1:{}\r\n", self.port), &body.to_string())
    }

    /// Bilgisayardan kod alır, telefondan girer, bilgisayardan onaylar.
    fn join(&mut self, s: &Shop, role: &str) {
        let b = s.call("board.pair", json!({ "role": role }))["board"].clone();
        let code = b["pair"]["code"].as_str().unwrap().to_lowercase();
        assert!(b["pair"]["link"].as_str().unwrap().contains(&format!(":{}/#e=", self.port)));
        assert!(b["pair"]["qr"]["path"].as_str().unwrap().starts_with('M'));
        let a = self.post("/api/pair", json!({ "code": code, "name": "Lazer <i>tableti</i>\n" }));
        assert_eq!(a.status, 200);
        let a = a.json();
        // Onaydan önce hiçbir şey görünmez.
        assert_eq!(self.post("/api/wait", json!({ "ask": a["ask"] })).json()["state"], "wait");
        assert_eq!(self.get("/api/state").status, 401);
        let asks = s.floor()["board"]["asks"].clone();
        assert_eq!((&asks[0]["number"], &asks[0]["name"], &asks[0]["role"]), (&a["number"], &json!("Lazer <i>tableti</i>"), &json!(role)));
        s.call("board.answer", json!({ "ask": asks[0]["id"], "yes": true }));
        let r = self.post("/api/wait", json!({ "ask": a["ask"] }));
        assert_eq!(r.json()["state"], "yes");
        let set = r.head.lines().find(|l| l.starts_with("Set-Cookie: ")).unwrap().to_owned();
        for part in ["Secure", "HttpOnly", "SameSite=Strict", "Path=/"] {
            assert!(set.contains(part), "{set}");
        }
        self.cookie = set.split("__Host-snp=").nth(1).unwrap().split(';').next().unwrap().to_owned();
        assert_eq!(self.cookie.len(), 64);
        // Anahtar bir kez verilir.
        assert_eq!(self.post("/api/wait", json!({ "ask": a["ask"] })).json()["state"], "gone");
    }
}

/// Boş bir kapıda açılmış sunucu.
fn serving(name: &str) -> (Shop, u16) {
    let s = Shop::new(name);
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut set = s.floor()["board"]["set"].clone();
    assert_eq!(set["on"], false, "kapalı gelmeli");
    (set["on"], set["port"]) = (json!(true), json!(port));
    let b = s.call("board.set", json!({ "board": set }))["board"].clone();
    assert_eq!(b["status"]["running"], true);
    (s, port)
}

#[test]
fn strangers_see_nothing() {
    let (s, port) = serving("yabanci");
    s.released(1);
    let phone = Phone::new(port);
    // Sayfa açılır, içinde atölyeye ait bilgi yoktur.
    let page = phone.get("/");
    assert_eq!(page.status, 200);
    assert!(page.head.contains("script-src 'self'") && page.head.contains("frame-ancestors 'none'") && !page.head.contains("unsafe"), "{}", page.head);
    assert!(!String::from_utf8_lossy(&page.body).contains("kovas"));
    for path in ["/page.js", "/page.css", "/icon.svg"] {
        assert_eq!(phone.get(path).status, 200, "{path}");
    }
    // Onaysız cihaz.
    for path in ["/api/state", "/api/picture/1"] {
        assert_eq!(phone.get(path).status, 401, "{path}");
    }
    for (path, body) in [("/api/do", json!({ "what": "start", "program": 1, "machine": 1 })), ("/api/leave", json!({}))] {
        assert_eq!(phone.post(path, body).status, 401, "{path}");
    }
    let guess = Phone { cookie: "0".repeat(64), ..Phone::new(port) };
    assert_eq!(guess.get("/api/state").status, 401);
    // Dosya yolu diye bir şey yoktur.
    for path in [
        "/../ayarlar.db",
        "/..%2f..%2fayarlar.db",
        "/veri/ayarlar.db",
        "/C:/Windows/win.ini",
        "//etc/passwd",
        "/page.js/",
        "/.git/config",
        "/%00",
        "/index.html",
    ] {
        assert_eq!(phone.get(path).status, 404, "{path}");
    }
    // Başka ad, başka kapı, adsız veya iki adlı istek.
    let host = |h: &str| phone.raw(&format!("GET / HTTP/1.1\r\n{h}Connection: close\r\n\r\n")).status;
    assert_eq!(host(&format!("Host: kotu.example:{port}\r\n")), 421);
    assert_eq!(host("Host: 127.0.0.1\r\n"), 421);
    assert_eq!(host(""), 421);
    assert_eq!(host(&format!("Host: 127.0.0.1:{port}\r\nHost: 127.0.0.1:{port}\r\n")), 400);
    assert_eq!(host(&format!("Host: LOCALHOST:{port}\r\n")), 200);
    // Bozuk ve aşırı istekler.
    assert_eq!(phone.raw("saçma\r\n\r\n").status, 400);
    let own = format!("Host: 127.0.0.1:{port}\r\nX-Snp: tr\r\n");
    assert_eq!(phone.raw(&format!("POST /api/pair HTTP/1.1\r\n{own}Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n")).status, 411);
    assert_eq!(phone.raw(&format!("POST /api/pair HTTP/1.1\r\n{own}Content-Length: 99999999\r\n\r\n")).status, 413);
    assert_eq!(phone.raw(&format!("POST /api/pair HTTP/1.1\r\n{own}Content-Length: -1\r\n\r\n")).status, 400);
    assert_eq!(phone.raw(&format!("GET / HTTP/1.1\r\n{own}X-Uzun: {}\r\n\r\n", "a".repeat(20_000))).status, 431);
    assert_eq!(phone.post("/api/pair", json!("yalnız yazı")).status, 403);

    // `http://` yazan doğru adrese yönlenir, içerik almaz.
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    tcp.write_all(b"GET /api/state HTTP/1.1\r\nHost: kotu.example\r\n\r\n").unwrap();
    let mut text = String::new();
    tcp.read_to_string(&mut text).unwrap();
    assert!(text.starts_with("HTTP/1.1 307") && text.contains("Location: https://") && !text.contains("kotu"), "{text}");
}

#[test]
fn codes_cannot_be_guessed_or_reused() {
    let (s, port) = serving("kod");
    let phone = Phone::new(port);
    let open = || s.call("board.pair", json!({ "role": "operator" }))["board"]["pair"]["code"].as_str().unwrap().to_owned();
    let ask = |code: &str| phone.post("/api/pair", json!({ "code": code, "name": "x" }));
    let code = open();
    for _ in 0..10 {
        assert_eq!(ask("ZZZZ-ZZZZ").status, 403);
    }
    assert_eq!(ask(&code).status, 403, "on yanlıştan sonra doğru kod da geçmemeli");
    assert_eq!(s.floor()["board"]["pair"], Value::Null);
    // Tire ve boşluk fark etmez; aynı kod ikinci cihaza açılmaz.
    let code = open();
    let first = ask(&code.replace('-', " ").to_lowercase());
    assert_eq!((first.status, ask(&code).status), (200, 403));
    // Reddedilen cihaz anahtar alamaz.
    let id = s.floor()["board"]["asks"][0]["id"].clone();
    s.call("board.answer", json!({ "ask": id, "yes": false }));
    let no = phone.post("/api/wait", json!({ "ask": first.json()["ask"] }));
    assert_eq!(no.json()["state"], "no");
    assert!(!no.head.contains("Set-Cookie"));
    assert_eq!(s.floor()["board"]["devices"], json!([]));
    assert_eq!(s.fails("board.answer", json!({ "ask": id, "yes": true })), "PairGone");
}

#[test]
fn roles_are_kept_on_the_computer() {
    let (s, port) = serving("rol");
    s.released(2);
    let mut phone = Phone::new(port);
    phone.join(&s, "viewer");
    let got = phone.get("/api/state");
    assert!(got.head.contains("no-store"));
    let state = got.json();
    assert_eq!((&state["operator"], &state["floor"]["machines"][0]["waiting"]), (&json!(false), &json!(2)));
    // Onaylı cihaz bile fiyat, ayar ve başka cihazları görmez.
    let text = state.to_string();
    for word in ["cost", "hourly", "\"board\"", "devices", "customer", "secret"] {
        assert!(!text.contains(word), "{word}");
    }
    let program = state["floor"]["machines"][0]["queue"][0]["program"].as_i64().unwrap();
    let start = json!({ "what": "start", "program": program, "machine": 1 });
    assert_eq!(phone.post("/api/do", start.clone()).status, 403);

    // Plaka resmi: proje adındaki etiket yazı olarak kalır, içinde kod çalışamaz.
    let picture = phone.get(&format!("/api/picture/{program}"));
    assert_eq!(picture.status, 200);
    assert!(picture.head.contains("Content-Type: image/svg+xml") && picture.head.contains("sandbox") && picture.head.contains("nosniff"), "{}", picture.head);
    assert!(String::from_utf8_lossy(&picture.body).contains("<svg") && !String::from_utf8_lossy(&picture.body).contains("<b>"));
    for path in ["/api/picture/999", "/api/picture/../1", "/api/picture/1%2f..", "/api/picture/", "/api/picture/-1"] {
        assert_eq!(phone.get(path).status, 404, "{path}");
    }

    // Rol bilgisayardan değişir, telefon yeniden bağlanmaz.
    let d = s.floor()["board"]["devices"][0].clone();
    assert_eq!(d["role"], "viewer");
    s.call("board.device", json!({ "id": d["id"], "name": "Lazer", "role": "operator" }));
    // Başka sitenin açtırdığı istek: özel başlık yok, köken başka veya tarayıcı söylüyor.
    let body = start.to_string();
    for more in ["", "X-Snp: tr\r\nOrigin: https://kotu.example\r\n", "X-Snp: tr\r\nSec-Fetch-Site: cross-site\r\n", "X-Snp: tr\r\nOrigin: null\r\n"] {
        assert_eq!(phone.send("POST", "/api/do", more, &body).status, 403, "{more}");
    }
    let r = phone.post("/api/do", start);
    assert_eq!(r.status, 200, "{}", r.json());
    assert_eq!(r.json()["now"]["floor"]["machines"][0]["now"]["program"], program);
    // Hata telefonun dilinde döner.
    let bad = phone.send("POST", "/api/do", "X-Snp: de\r\n", &json!({ "what": "start", "program": program + 1, "machine": 1 }).to_string());
    assert_eq!(bad.status, 409);
    assert!(bad.json()["message"].as_str().unwrap().contains("geschnitten"), "{}", bad.json());
    // Bilgisayara ait komutlara telefondan ulaşılamaz.
    for what in ["move", "sort", "set", "learn", "floor.move", "../shop.stock.remove"] {
        assert_eq!(phone.post("/api/do", json!({ "what": what, "program": program, "machine": 1, "place": 0 })).status, 409, "{what}");
    }
    let done = phone.post("/api/do", json!({ "what": "done", "program": program, "remnants": [] }));
    assert_eq!(done.status, 200, "{}", done.json());
    // Açık proje birkaç saniye içinde eşitlenir.
    let t = Instant::now();
    while !s.call("project.get", json!({}))["released"][0]["cut"].is_i64() {
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(100));
    }

    // Geri alınan anahtar o anda biter.
    s.call("board.remove", json!({ "id": d["id"] }));
    assert_eq!((phone.get("/api/state").status, phone.get(&format!("/api/picture/{program}")).status), (401, 401));
}

#[test]
fn certificate_belongs_to_this_computer_and_survives_a_restart() {
    let (s, port) = serving("sertifika");
    let status = s.floor()["board"]["status"].clone();
    let any = Arc::new(Any::default());
    let mut phone = Phone { port, config: insecure(any.clone()), cookie: String::new() };
    let root = phone.get("/smartnestpro.cer");
    assert!(root.head.contains("application/x-x509-ca-cert"));
    assert_eq!(*any.0.lock().unwrap(), root.body);
    // Kökü kuran telefon hiçbir uyarı görmez: ad, süre, kullanım ve ad sınırı gerçekten denetlenir.
    let mut store = RootCertStore::empty();
    store.add(CertificateDer::from(root.body)).unwrap();
    let b = ClientConfig::builder_with_provider(Arc::new(ring::default_provider())).with_safe_default_protocol_versions().unwrap();
    phone.config = Arc::new(b.with_root_certificates(store).with_no_client_auth());
    phone.join(&s, "operator");
    assert_eq!(phone.get("/api/state").status, 200);
    assert!(status["print"].as_str().unwrap().starts_with("SHA256:"));

    // Veritabanında ne telefonun anahtarı ne özel anahtar durur.
    let db = Connection::open(s.1.join("veri/ayarlar.db")).unwrap();
    let key: String = db.query_row("SELECT key FROM device", [], |r| r.get(0)).unwrap();
    assert_ne!(key, phone.cookie);
    drop(db);
    let bytes = std::fs::read(s.1.join("veri/ayarlar.db")).unwrap();
    assert!(!bytes.windows(64).any(|w| w == phone.cookie.as_bytes()));

    // Program kapanınca ekran da kapanır; açılınca aynı sertifika ve aynı cihazlarla döner.
    let dir = s.1.clone();
    drop(s);
    let t = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_ok() {
        assert!(t.elapsed() < Duration::from_secs(10), "kapı açık kaldı");
        std::thread::sleep(Duration::from_millis(50));
    }
    let s = Shop::open(dir);
    let t = Instant::now();
    while s.floor()["board"]["status"]["running"] != true {
        assert!(t.elapsed() < Duration::from_secs(20), "{}", s.floor()["board"]["status"]);
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(s.floor()["board"]["status"]["print"], status["print"]);
    assert_eq!(phone.get("/api/state").status, 200);

    // Dolu kapı: hata döner, çalışan ekran yerinde kalır.
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut set = s.floor()["board"]["set"].clone();
    set["port"] = json!(other.local_addr().unwrap().port());
    assert_eq!(s.fails("board.set", json!({ "board": set })), "BoardPort");
    assert_eq!(phone.get("/api/state").status, 200);
    set["on"] = json!(false);
    s.call("board.set", json!({ "board": set }));
    let t = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_ok() {
        assert!(t.elapsed() < Duration::from_secs(5), "kapı açık kaldı");
        std::thread::sleep(Duration::from_millis(20));
    }
}
