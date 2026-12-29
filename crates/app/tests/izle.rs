//! Makineden okunan durum, uçtan uca: sahte bir Duet ve Shelly, gerçek program.
#![cfg(not(target_family = "wasm"))]
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use rusqlite::Connection;
use serde_json::{Value, json};
use snp_app::{App, Config, Tools};

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş")
}

fn open(dir: &Path) -> App {
    App::new(Config { exe: worker(), tools: Tools::default(), data: dir.join("veri") }).unwrap()
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("izle-{name}"));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("veri")).unwrap();
    dir
}

struct Shop(App, PathBuf);

impl Shop {
    fn new(name: &str) -> Self {
        let dir = folder(name);
        Self(open(&dir), dir)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.0.call(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn machine(&self) -> Value {
        self.call("floor.get", json!({}))["machines"][0].clone()
    }

    /// Pano istenen hâle gelene kadar bekler.
    fn until(&self, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
        let t = Instant::now();
        loop {
            let m = self.machine();
            if ready(&m) {
                return m;
            }
            assert!(t.elapsed() < Duration::from_secs(40), "{what}: {m:#}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Dört parçalık tek plaka; plaka tam dolar, saklanacak artık kalmaz.
    fn released(&self) -> String {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60"><g id="kes" fill="none" stroke="red"><path d="M0 0h100v60h-100z"/></g></svg>"#;
        let file = self.1.join("Kapak.svg");
        std::fs::write(&file, svg).unwrap();
        self.call("files.add", json!({ "paths": [file] }));
        self.call("project.set", json!({ "name": "Kutu", "material": "S235", "thickness": 3 }));
        self.call("plates.set", json!({ "plates": [{ "id": 0, "width": 225, "height": 145, "count": null }] }));
        let part = self.call("project.get", json!({}))["parts"][0]["id"].clone();
        self.call("part.set", json!({ "ids": [part], "quantity": 4 }));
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
        assert_eq!(ids.len(), 1);
        self.call("sheet.release", json!({ "sheets": ids }));
        let m = self.machine();
        assert_eq!(m["queue"][0]["rests"], json!([]), "bu denemede artık kalmamalı");
        m["queue"][0]["number"].as_str().unwrap().to_owned()
    }
}

/// Sahte Duet ve Shelly; aynı kapıdan ikisi de yanıt verir.
struct Mock {
    port: u16,
    now: Arc<Mutex<Machine>>,
}

#[derive(Default)]
struct Machine {
    model: Value,
    /// Kapalıysa bağlantı yanıtsız kapanır.
    off: bool,
    log: Vec<String>,
}

const PASSWORD: &str = "atolye-parolasi";

impl Mock {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let now = Arc::new(Mutex::new(Machine::default()));
        let own = now.clone();
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let now = own.clone();
                std::thread::spawn(move || {
                    let mut input = BufReader::new(s.try_clone().unwrap());
                    loop {
                        let mut first = String::new();
                        if input.read_line(&mut first).unwrap_or(0) == 0 {
                            return;
                        }
                        let mut line = String::new();
                        while input.read_line(&mut line).unwrap_or(0) > 2 {
                            line.clear();
                        }
                        let mut m = now.lock().unwrap();
                        if m.off {
                            return;
                        }
                        let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                        let own = |key: &str| path.contains(&format!("key={key}&"));
                        let body = match path.split('?').next().unwrap() {
                            "/rr_connect" => json!({ "err": i32::from(!path.contains(&format!("password={PASSWORD}&"))) }),
                            "/rr_model" if own("state") => json!({ "result": m.model["state"] }),
                            "/rr_model" if own("job") => json!({ "result": m.model["job"] }),
                            "/rr_disconnect" => json!({ "err": 0 }),
                            "/shelly" => json!({ "id": "shellypro3em-1", "gen": 2, "auth_en": false }),
                            "/rpc/Shelly.GetStatus" => json!({ "em:0": { "total_act_power": 7200.0 } }),
                            _ => Value::Null,
                        };
                        m.log.push(first.trim().to_owned());
                        drop(m);
                        let body = body.to_string();
                        if write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        let me = Self { port, now };
        me.set("idle", "", 0);
        me
    }

    fn set(&self, status: &str, file: &str, at: u64) {
        let name = if file.is_empty() { Value::Null } else { format!("0:/gcodes/{file}").into() };
        self.now.lock().unwrap().model = json!({ "state": { "status": status }, "job": { "file": { "fileName": name, "size": 1000 }, "filePosition": at } });
    }

    fn source(&self, kind: &str) -> Value {
        json!({ "kind": kind, "host": "127.0.0.1", "port": self.port })
    }

    /// Makineye gidenlerin hepsi soru olmalı.
    fn only_asked(&self) {
        for l in &self.now.lock().unwrap().log {
            let ok = ["/rr_connect?", "/rr_model?key=state&", "/rr_model?key=job&", "/rr_disconnect ", "/shelly ", "/rpc/Shelly.GetStatus ", "/probe "]
                .iter()
                .any(|p| l.starts_with(&format!("GET {p}")));
            assert!(ok, "{l}");
        }
    }
}

#[test]
fn a_cut_is_recorded_from_start_to_stock() {
    let (s, mock) = (Shop::new("kayit"), Mock::new());
    let number = s.released();
    let set = s.call(
        "machine.set",
        json!({ "machine": { "id": 1, "name": "Lazer", "kind": "laser", "follow": true, "watch": mock.source("duet"), "meter": mock.source("shelly") }, "watch_password": PASSWORD }),
    );
    let own = &set["machines"][0];
    assert!(own["watch"]["secret"].as_str().unwrap().len() == 16 && own["meter"]["secret"] == "", "{own}");
    let m = s.until("boşta", |m| m["signal"]["state"] == "idle");
    assert_eq!((&m["now"], &m["signal"]["follow"], &m["signal"]["prompt"], &m["signal"]["error"]), (&Value::Null, &json!(true), &Value::Null, &Value::Null));

    // Başka bir program çalışırken kayıt açılmaz.
    mock.set("processing", "baska.nc", 100);
    let m = s.until("başka program", |m| m["signal"]["state"] == "running");
    assert_eq!((&m["now"], &m["signal"]["program"]), (&Value::Null, &json!("baska.nc")));
    mock.set("idle", "", 0);
    s.until("boşta", |m| m["signal"]["state"] == "idle");

    mock.set("processing", &format!("{}.nc", number.to_lowercase()), 420);
    let m = s.until("kendiliğinden başladı", |m| m["now"]["number"] == number.as_str());
    assert_eq!((&m["now"]["run"]["state"], &m["now"]["run"]["partial"], &m["signal"]["percent"]), (&json!("running"), &json!(false), &json!(42.0)));
    let m = s.until("elektrik", |m| m["now"]["run"]["energy"].as_f64().is_some_and(|e| e > 0.0));
    assert_eq!(m["signal"]["watts"], 7200.0);
    mock.set("processing", &format!("{number}.nc"), 999);
    // Sona geldiği görülmeden biten kesim sorulur; yavaş bilgisayarda sabit süre yetmez.
    s.until("sona geldi", |m| m["signal"]["percent"] == 99.9);
    mock.set("idle", "", 0);
    let m = s.until("kendiliğinden bitti", |m| m["now"].is_null());
    assert_eq!((&m["today"], &m["waiting"], &m["recent"][0]["number"]), (&json!(1), &json!(0), &json!(number)));
    let programs = s.call("shop.programs", json!({}));
    assert_eq!(programs[0]["state"], "cut");

    let r = s.call("floor.report", json!({ "days": 7 }));
    let seen = &r["signals"][0];
    assert!(seen["running"].as_i64().unwrap() > 0 && seen["energy"].as_f64().unwrap() > 0.0, "{seen}");
    mock.only_asked();

    // Parola yalnız kasadadır.
    let all = std::fs::read_dir(s.1.join("veri"))
        .unwrap()
        .flatten()
        .filter(|f| f.path().is_file())
        .flat_map(|f| std::fs::read(f.path()).unwrap_or_default())
        .collect::<Vec<_>>();
    assert!(!all.windows(PASSWORD.len()).any(|w| w == PASSWORD.as_bytes()), "parola veritabanında");
    assert!(!s.call("machine.list", json!({})).to_string().contains(PASSWORD));
}

/// Kendiliğinden kayıt kapalıyken yalnız gösterir ve sorar; bağlantı kopunca "bilinmiyor" yazar.
#[test]
fn it_asks_and_a_lost_connection_is_unknown() {
    let (s, mock) = (Shop::new("sorar"), Mock::new());
    let number = s.released();
    s.call("machine.set", json!({ "machine": { "id": 1, "name": "", "kind": "laser", "watch": mock.source("duet") }, "watch_password": PASSWORD }));
    s.until("boşta", |m| m["signal"]["state"] == "idle");
    mock.set("processing", &format!("{number}.gcode"), 100);
    let m = s.until("başlangıcı sorar", |m| m["signal"]["prompt"]["what"] == "start");
    assert_eq!((&m["now"], &m["signal"]["prompt"]["number"]), (&Value::Null, &json!(number)));
    std::thread::sleep(Duration::from_secs(2));
    let r = s.call("floor.start", json!({ "program": m["signal"]["prompt"]["program"], "machine": 1 }));
    let run = &r["board"]["machines"][0]["now"]["run"];
    // Süre düğmeye basılınca değil, makine başlayınca başlar.
    assert_eq!((&run["started"], &run["partial"]), (&m["signal"]["since"], &json!(false)));

    mock.now.lock().unwrap().off = true;
    let m = s.until("bilinmiyor", |m| m["signal"]["state"] == "unknown");
    assert_eq!((&m["now"]["run"]["state"], &m["now"]["run"]["halted"], &m["signal"]["program"]), (&json!("running"), &Value::Null, &json!("")));
    assert!(m["signal"]["error"].as_str().is_some_and(|e| e.contains("Lazer")), "{}", m["signal"]);
    mock.only_asked();
}

#[test]
fn the_test_button_and_a_removed_machine() {
    let (s, mock) = (Shop::new("dene"), Mock::new());
    mock.set("processing", "N-7.nc", 500);
    let test = |a: Value| s.call("watch.test", a);
    let r = test(json!({ "source": mock.source("duet"), "password": PASSWORD, "machine": 0, "name": "Lazer" }));
    assert_eq!(
        (&r["ok"], &r["reading"]["state"], &r["reading"]["program"], &r["reading"]["percent"]),
        (&json!(true), &json!("running"), &json!("N-7.nc"), &json!(50.0))
    );
    let r = test(json!({ "source": mock.source("duet"), "password": "yanlis", "machine": 0, "name": "Lazer" }));
    assert_eq!((&r["ok"], &r["fault"]), (&json!(false), &json!("auth")));
    assert!(r["message"].as_str().unwrap().contains("Lazer") && !r["message"].as_str().unwrap().contains("yanlis"), "{r}");
    let r = test(json!({ "source": mock.source("shelly"), "machine": 0, "meter": true }));
    assert_eq!((&r["reading"]["watts"], &r["devices"][0]["id"]), (&json!(7200.0), &json!("em:0")), "{r}");
    // Tanınmayan sayfa MTConnect aracısı sanılmaz.
    assert_eq!(test(json!({ "source": mock.source("mtconnect"), "machine": 0 }))["ok"], false);

    // Kayıtlı parola yazılmadan kullanılır, ama adres değişince oraya gönderilmez.
    let new = json!({ "id": 0, "kind": "router", "name": "Küçük CNC", "output": "nc", "watch": mock.source("duet") });
    let all = s.call("machine.set", json!({ "machine": new, "watch_password": PASSWORD }));
    let own = all["machines"].as_array().unwrap().last().unwrap().clone();
    let mut source = own["watch"].clone();
    assert_eq!(test(json!({ "source": source, "machine": own["id"] }))["ok"], true);
    source["host"] = "localhost".into();
    assert_eq!(test(json!({ "source": source, "machine": own["id"] }))["ok"], false);
    let passwords = mock.now.lock().unwrap().log.iter().filter(|l| l.contains(PASSWORD)).count();
    assert!(passwords >= 2);

    // Silinen makine artık aranmaz.
    s.call("machine.remove", json!({ "id": own["id"] }));
    std::thread::sleep(Duration::from_millis(1500));
    let count = mock.now.lock().unwrap().log.len();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(mock.now.lock().unwrap().log.len(), count);
    mock.only_asked();
}

/// Ölçülen elektrik üç kesimde ayardaki güçten ayrılınca düzeltme önerilir ve uygulanınca maliyete girer.
#[test]
fn measured_electricity_corrects_the_cost() {
    let s = Shop::new("guc");
    s.released();
    let program = s.machine()["queue"][0]["program"].clone();
    s.call("floor.start", json!({ "program": program, "machine": 1 }));
    s.call("floor.done", json!({ "program": program, "remnants": [] }));
    let db = Connection::open(s.1.join("veri/ayarlar.db")).unwrap();
    // On dakikalık üç kesim, her biri 1,5 kWh: 9 kW. Birinin sonunda ölçer yirmi saniye susmuş.
    // Sonuncunun yarısı ölçülmüş; o sayılmaz.
    for (energy, metered) in [(1500.0, 600.0), (1500.0, 600.0), (1450.0, 580.0), (90_000.0, 300.0)] {
        db.execute("INSERT INTO program(number, project, state, released, json) SELECT 'K-' || (SELECT count(*) FROM program), project, state, released, json FROM program WHERE id = 1", []).unwrap();
        let copy = "INSERT INTO sheet_run(program, machine, state, started, ended, raw, estimated, counted, energy, metered)
            SELECT ?3, machine, state, ended - 600, ended, 600, 600, 1, ?1, ?2 FROM sheet_run WHERE id = 1";
        db.execute(copy, (energy, metered, db.last_insert_rowid())).unwrap();
    }
    let r = s.call("floor.report", json!({ "days": 7 }));
    let p = &r["power"][0];
    assert_eq!((&p["machine"], &p["runs"], &p["now"], &p["power"]), (&json!(1), &json!(3), &json!(0.0), &json!(9.0)), "{r:#}");
    let r = s.call("floor.power", json!({ "machine": 1, "power": 9.0, "days": 7 }));
    assert_eq!(r["power"], json!([]));
    assert_eq!(s.call("boot", json!({}))["settings"]["process"]["power"], 9.0);
}

/// 1.3'ün veritabanı açılır: eski kesim kayıtları durur, yeni alanlar boş gelir, yedek alınır.
#[test]
fn the_database_of_1_3_is_upgraded() {
    let s = Shop::new("yukselt");
    let number = s.released();
    let program = s.machine()["queue"][0]["program"].clone();
    s.call("floor.start", json!({ "program": program, "machine": 1 }));
    let Shop(app, dir) = s;
    drop(app);
    let path = dir.join("veri/ayarlar.db");
    let db = Connection::open(&path).unwrap();
    let back = ["seen", "halted", "finished", "energy", "metered"].map(|c| format!("ALTER TABLE sheet_run DROP COLUMN {c};")).concat();
    db.execute_batch(&format!("{back} DROP TABLE machine_log; PRAGMA user_version = 5;")).unwrap();
    // Eski kayıtta okuma ayarı da yoktur.
    db.execute("UPDATE machine SET json = json_remove(json, '$.watch', '$.meter', '$.follow')", []).unwrap();
    drop(db);

    let s = Shop(open(&dir), dir);
    let m = s.machine();
    assert_eq!(
        (&m["now"]["number"], &m["now"]["run"]["partial"], &m["now"]["run"]["energy"], &m["signal"]),
        (&json!(number), &json!(false), &Value::Null, &Value::Null)
    );
    let own = &s.call("machine.list", json!({}))["machines"][0];
    assert_eq!((&own["watch"]["kind"], &own["meter"]["kind"], &own["follow"]), (&json!("none"), &json!("none"), &json!(false)));
    let copy = Connection::open(s.1.join("veri/ayarlar.yedek-5.db")).unwrap();
    assert_eq!(copy.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 5);
}
