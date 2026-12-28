//! Atölye bağlantıları: makineler listesi, eski veritabanının taşınması, saklanan dosyalar.
use std::{
    path::{Path, PathBuf},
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

struct Shop(App, PathBuf);

impl Shop {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("baglanti-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(open(&dir), dir)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.0.call(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn fails(&self, name: &str, args: Value) -> String {
        self.0.call(name, args).expect_err(name)["code"].as_str().unwrap_or_default().to_string()
    }

    fn settings(&self) -> Value {
        self.call("boot", json!({}))["settings"].clone()
    }

    fn sector(&self, sector: &str, machine: &str) {
        let s = self.call("sector.apply", json!({ "settings": self.settings(), "sector": sector, "machine": machine }));
        self.call("settings.set", json!({ "settings": s }));
    }

    fn machine(&self, value: Value) -> i64 {
        let all = self.call("machine.set", json!({ "machine": value }));
        all["machines"].as_array().unwrap().last().unwrap()["id"].as_i64().unwrap()
    }

    /// Adedi `count` olan 100 × 60 parça, 260 × 150 plakalarda; bütün plakalar yayımlanır.
    fn released(&self, count: u32) -> Value {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60"><g id="kes" fill="none" stroke="red"><path d="M0 0h100v60h-100z"/></g></svg>"#;
        let file = self.1.join(format!("Kapak {count} adet.svg"));
        std::fs::write(&file, svg).unwrap();
        self.call("files.add", json!({ "paths": [file] }));
        self.call("project.set", json!({ "name": "Çöp kovası", "material": "S235", "thickness": 3 }));
        self.call("plates.set", json!({ "plates": [{ "id": 0, "width": 260, "height": 150, "count": null }] }));
        self.call("nest.set", json!({ "nest": { "gap": 5.0, "edge": 5.0, "seconds": 1.0 } }));
        self.call("nest.start", json!({}));
        let t = Instant::now();
        let view = loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                assert_eq!(p["search"]["failed"], Value::Null, "{}", p["search"]);
                break p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
        };
        let sheets: Vec<_> = view["result"]["layout"]["sheets"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
        self.call("sheet.release", json!({ "sheets": sheets }))
    }

    fn files(&self, program: i64) -> Vec<Value> {
        self.call("shop.program.files", json!({ "id": program })).as_array().unwrap().clone()
    }

    fn program(&self, id: i64) -> Value {
        self.call("shop.programs", json!({})).as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone()
    }
}

#[test]
fn old_database_moves_to_the_first_machine_and_is_kept() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("baglanti-tasima");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("veri")).unwrap();
    let path = dir.join("veri/ayarlar.db");
    let old = Connection::open(&path).unwrap();
    old.pragma_update(None, "journal_mode", "WAL").unwrap();
    old.execute_batch(
        "CREATE TABLE setting(key TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;
         CREATE TABLE recent(path TEXT PRIMARY KEY, name TEXT NOT NULL, opened INTEGER NOT NULL) STRICT;",
    )
    .unwrap();
    old.execute_batch(snp_app::shop::SCHEMA).unwrap();
    let settings = json!({ "ready": true, "machine": "plasma", "cam": { "post": "qtplasmac", "kerf": 1.7 }, "process": { "speed": 4321.0 } });
    old.execute("INSERT INTO setting VALUES ('settings', ?1)", [settings.to_string()]).unwrap();
    old.execute("INSERT INTO customer(json) VALUES (?1)", [json!({ "name": "Örnek Ltd." }).to_string()]).unwrap();
    // Eski program açıkken kapanmamış olabilir: WAL dosyasındaki kayıt da yedeğe girmeli.
    let app = open(&dir);
    drop(old);
    let list = app.call("machine.list", json!({})).unwrap();
    assert_eq!(list["active"], 1);
    let m = &list["machines"][0];
    assert_eq!((&m["kind"], &m["post"], &m["name"]), (&json!("plasma"), &json!("qtplasmac"), &json!("")));
    assert_eq!(list["settings"]["process"]["speed"], 4321.0);
    assert_eq!(app.call("shop.customers", json!({})).unwrap()[0]["name"], "Örnek Ltd.");
    // Yedek eski sürümün açacağı hâldedir ve bütün kayıtları taşır.
    let copy = Connection::open(dir.join("veri/ayarlar.yedek-2.db")).unwrap();
    assert_eq!(copy.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 2);
    assert_eq!(copy.query_row("SELECT count(*) FROM customer", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    drop((app, copy));
    // İkinci açılış yeniden yedek almaz, listeyi bozmaz.
    std::fs::remove_file(dir.join("veri/ayarlar.yedek-2.db")).unwrap();
    let app = open(&dir);
    assert_eq!(app.call("machine.list", json!({})).unwrap()["machines"].as_array().unwrap().len(), 1);
    assert!(!dir.join("veri/ayarlar.yedek-2.db").exists());
}

#[test]
fn each_machine_keeps_its_own_values() {
    let s = Shop::new("makineler");
    s.sector("metal", "laser");
    let mut laser = s.settings();
    laser["cam"]["kerf"] = 0.2.into();
    laser["process"]["speed"] = 5000.into();
    s.call("settings.set", json!({ "settings": laser }));
    let router = s.machine(json!({ "id": 0, "kind": "router", "name": "  Küçük CNC ", "output": "nc", "naming": { "pattern": "{no}", "max": 8 } }));
    let all = s.call("machine.list", json!({}));
    assert_eq!((&all["active"], &all["machines"][1]["name"], &all["machines"][1]["kind"]), (&json!(1), &json!("Küçük CNC"), &json!("router")));
    assert_eq!(s.settings()["machine"], "laser", "yeni makine seçilmez");

    let used = s.call("machine.use", json!({ "id": router }));
    assert_eq!((&used["active"], &used["settings"]["machine"]), (&json!(router), &json!("router")));
    assert_eq!(used["settings"]["cam"]["kerf"], Value::Null, "lazerin kerf'i frezeye geçmez");
    assert_eq!(used["settings"]["nest"]["gap"], 10.0);
    let mut mine = s.settings();
    mine["process"]["speed"] = 1234.into();
    s.call("settings.set", json!({ "settings": mine }));

    let back = s.call("machine.use", json!({ "id": 1 }))["settings"].clone();
    assert_eq!((&back["machine"], &back["cam"]["kerf"], &back["process"]["speed"]), (&json!("laser"), &json!(0.2), &json!(5000.0)));
    assert_eq!(s.call("machine.use", json!({ "id": router }))["settings"]["process"]["speed"], 1234.0);

    assert_eq!(s.fails("machine.remove", json!({ "id": router })), "MachineActive");
    s.call("machine.use", json!({ "id": 1 }));
    assert_eq!(s.call("machine.remove", json!({ "id": router }))["machines"].as_array().unwrap().len(), 1);
    assert_eq!(s.fails("machine.use", json!({ "id": router })), "NotFound");
    assert_eq!(s.fails("machine.set", json!({ "machine": { "id": 0, "kind": "uzay" } })), "NotFound");
    assert_eq!(s.fails("machine.set", json!({ "machine": { "id": 1, "naming": { "max": 3 } } })), "BadNumber");
}

/// İkinci lazer ilkinin hızıyla başlar ama onun onayını ve deneme kaydını taşımaz.
#[test]
fn second_machine_of_a_kind_starts_untried() {
    let s = Shop::new("ikinci");
    s.sector("metal", "laser");
    let mut v = s.settings();
    v["cam"]["approved"] = json!(["laser:grbl:1"]);
    v["process"]["speed"] = 7777.into();
    s.call("settings.set", json!({ "settings": v }));
    let id = s.machine(json!({ "id": 0, "kind": "laser" }));
    let new = s.call("machine.use", json!({ "id": id }))["settings"].clone();
    assert_eq!((&new["process"]["speed"], &new["cam"]["approved"]), (&json!(7777.0), &json!([])));
}

#[test]
fn released_files_are_kept_with_the_program() {
    let s = Shop::new("dosyalar");
    s.sector("metal", "laser");
    let v = s.released(6);
    let ids: Vec<i64> = v["released"].as_array().unwrap().iter().map(|r| r["program"].as_i64().unwrap()).collect();
    assert!(ids.len() >= 2, "{}", v["released"]);
    let of = |id: i64, kind: &str, machine: i64| s.files(id).into_iter().find(|f| f["kind"] == kind && f["machine"] == machine);
    for id in &ids {
        assert!(of(*id, "dxf", 0).unwrap()["size"].as_i64().unwrap() > 1000);
        assert!(of(*id, "svg", 0).is_some());
        // Makine DXF okuyorsa onun dosyası plaka kenarı olmadan ayrıca durur.
        let own = of(*id, "dxf", 1).unwrap();
        assert_ne!(own["sha"], of(*id, "dxf", 0).unwrap()["sha"]);
        assert_eq!(own["revision"], 1);
    }
    // Yayım geri alınınca dosyaları da gider; öbür programınkiler kalır.
    let first = &v["released"][0];
    s.call("sheet.unrelease", json!({ "id": first["id"] }));
    let db = Connection::open(s.1.join("veri/ayarlar.db")).unwrap();
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count(&format!("SELECT count(*) FROM program_file WHERE program = {}", ids[0])), 0);
    assert_eq!(count("SELECT count(*) FROM blob WHERE sha NOT IN (SELECT sha FROM program_file)"), 0);
    assert_eq!(s.files(ids[1]).len(), 3);
}

#[test]
fn sheet_cut_while_the_project_is_closed_is_known_when_it_opens() {
    let s = Shop::new("esitle");
    s.sector("metal", "laser");
    let v = s.released(6);
    let path = s.1.join("iş.snest");
    s.call("project.save", json!({ "path": path }));
    let program = v["released"][0]["program"].as_i64().unwrap();
    s.call("project.new", json!({}));
    s.call("shop.program.cut", json!({ "id": program }));
    assert_eq!(s.program(program)["state"], "cut");

    let v = s.call("project.open", json!({ "path": path }));
    let sheet = v["released"][0].clone();
    assert_eq!((&sheet["cut"], &v["dirty"]), (&json!(program), &json!(false)));
    assert_eq!(s.fails("sheet.unrelease", json!({ "id": sheet["id"] })), "SheetLocked");
    // Geri alma da iki yönde yürür: önce proje açıkken Stok sayfasından, sonra projeden.
    s.call("shop.program.uncut", json!({ "id": program }));
    assert_eq!(s.call("project.get", json!({}))["released"][0]["cut"], Value::Null);
    s.call("sheet.cut", json!({ "id": sheet["id"], "remnants": [] }));
    assert_eq!(s.program(program)["state"], "cut");
    s.call("project.new", json!({}));
    s.call("shop.program.uncut", json!({ "id": program }));
    let v = s.call("project.open", json!({ "path": path }));
    assert_eq!(v["released"][0]["cut"], Value::Null, "dosyada kesilmiş, atölyede geri alınmış");
    s.call("sheet.unrelease", json!({ "id": sheet["id"] }));
}

// ---------------------------------------------------------------- gönderme

impl Shop {
    /// Klasöre DXF alan makine 1; klasörün yolu döner.
    fn folder(&self) -> PathBuf {
        let dir = self.1.join("makine klasörü");
        std::fs::create_dir_all(&dir).unwrap();
        self.link(json!({ "kind": "folder", "path": dir }));
        dir
    }

    fn link(&self, link: Value) -> Value {
        self.call("machine.set", json!({ "machine": { "id": 1, "name": "Lazer", "kind": "laser", "link": link } }))
    }

    fn sent(&self) -> Vec<Value> {
        self.call("send.idle", json!({ "wait": 30_000 }))["deliveries"].as_array().unwrap().clone()
    }

    fn programs(view: &Value) -> Vec<i64> {
        view["released"].as_array().unwrap().iter().map(|r| r["program"].as_i64().unwrap()).collect()
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

#[test]
fn released_program_reaches_the_machine_folder_once() {
    let s = Shop::new("gonder");
    s.sector("metal", "laser");
    let ids = Shop::programs(&s.released(6));
    assert_eq!(s.fails("send.start", json!({ "programs": ids, "machine": 1 })), "LinkNone");
    let dir = s.folder();
    let look = s.call("send.preview", json!({ "programs": ids, "machine": 1 }));
    assert_eq!((look.as_array().unwrap().len(), &look[0]["sent"], &look[0]["error"]), (ids.len(), &Value::Null, &Value::Null));
    assert!(names(&dir).is_empty(), "önizleme göndermez");

    s.call("send.start", json!({ "programs": ids, "machine": 1 }));
    let all = s.sent();
    assert!(all.iter().all(|d| d["state"] == "sent" && d["checked"] == true && d["same"] == false && d["revision"] == 1), "{all:?}");
    let wanted: Vec<_> = look.as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(names(&dir), wanted);
    let text = std::fs::read_to_string(dir.join(&wanted[0])).unwrap();
    assert!(text.contains("CUT") && !text.contains("SHEET"), "makineye plaka kenarı gitmez");
    // Gönderildi, ama kesilmedi.
    assert_eq!(s.program(ids[0])["state"], "released");

    // Aynısı yeniden istenirse yazılmaz ve söylenir.
    let again = s.call("send.preview", json!({ "programs": [ids[0]], "machine": 1 }));
    assert!(again[0]["sent"].is_string());
    s.call("send.start", json!({ "programs": [ids[0]], "machine": 1 }));
    assert_eq!(s.sent()[0]["same"], true);
    assert_eq!(s.call("send.check", json!({ "id": s.sent()[0]["id"] })), "same");

    // Makinede elle değiştirilen dosyaya dokunulmaz.
    let file = dir.join(&wanted[0]);
    std::fs::write(&file, "operatör değiştirdi").unwrap();
    assert_eq!(s.call("send.check", json!({ "id": s.sent()[0]["id"] })), "different");
    s.call("send.start", json!({ "programs": [ids[0]], "machine": 1 }));
    let stuck = s.sent()[0].clone();
    assert_eq!((&stuck["state"], &stuck["fault"], &stuck["ours"]), (&json!("failed"), &json!("exists"), &Value::Null));
    assert!(stuck["message"].as_str().unwrap().contains(&wanted[0]), "{}", stuck["message"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "operatör değiştirdi");
    assert_eq!(s.fails("send.retry", json!({ "id": stuck["id"], "name": "../kaçak.dxf" })), "FileName");
    s.call("send.retry", json!({ "id": stuck["id"], "name": "başka.dxf" }));
    assert_eq!(s.sent()[0]["state"], "sent");
    s.call("send.start", json!({ "programs": [ids[0]], "machine": 1 }));
    s.call("send.retry", json!({ "id": s.sent()[0]["id"], "overwrite": true }));
    assert_eq!(s.sent()[0]["state"], "sent");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(s.call("send.check", json!({ "id": s.sent()[0]["id"] })), "missing");
}

#[test]
fn new_revision_gets_its_own_name_and_the_old_one_is_reported() {
    let s = Shop::new("revizyon");
    s.sector("metal", "laser");
    let v = s.released(2);
    let id = Shop::programs(&v)[0];
    let dir = s.folder();
    s.call("send.start", json!({ "programs": [id], "machine": 1 }));
    let first = s.sent()[0]["name"].as_str().unwrap().to_owned();
    // Makine artık eski biçimi istiyor: içerik değişir.
    let link = json!({ "kind": "folder", "path": dir });
    s.call("machine.set", json!({ "machine": { "id": 1, "name": "Lazer", "kind": "laser", "link": link, "dxf": { "r12": true, "sheet_outline": false } } }));
    let look = s.call("send.preview", json!({ "programs": [id], "machine": 1 }))[0].clone();
    assert_eq!((&look["revision"], &look["old"]), (&json!(2), &json!([first])));
    s.call("send.start", json!({ "programs": [id], "machine": 1 }));
    let all = s.sent();
    assert_ne!(all[0]["name"], first.as_str());
    assert_eq!((&all[0]["old"], &all[1]["old"]), (&json!(false), &json!(true)));
    assert_eq!(names(&dir).len(), 2);
    // Yayım geri alınınca makinede kalan dosya bildirilir.
    s.call("sheet.unrelease", json!({ "id": v["released"][0]["id"] }));
    assert_eq!(s.sent()[0]["gone"], true);
}

#[test]
fn waiting_file_survives_a_restart_and_goes_when_the_link_works() {
    let s = Shop::new("bekleyen");
    s.sector("metal", "laser");
    let id = Shop::programs(&s.released(2))[0];
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let set = s.call(
        "machine.set",
        json!({ "machine": { "id": 1, "name": "Lazer", "kind": "laser", "link": { "kind": "ftp", "host": "127.0.0.1", "port": port, "user": "usta" } }, "password": "cok-gizli-parola" }),
    );
    let link = set["machines"][0]["link"].clone();
    assert!(link["secret"].as_str().unwrap().len() == 16 && set["forgets"] == true, "testte kasa yok: {set}");
    s.call("send.start", json!({ "programs": [id], "machine": 1 }));
    let d = s.sent()[0].clone();
    assert_eq!((&d["state"], &d["fault"], &d["tries"]), (&json!("waiting"), &json!("unreachable"), &json!(1)));
    assert_eq!(s.call("link.test", json!({ "link": link, "name": "Lazer" }))["fault"], "unreachable");
    // Bekleyeni olan makine silinmez; seçim başka makineye geçse de.
    let other = s.machine(json!({ "id": 0, "kind": "laser" }));
    s.call("machine.use", json!({ "id": other }));
    assert_eq!(s.fails("machine.remove", json!({ "id": 1 })), "InUse");

    let Shop(app, dir) = s;
    drop(app);
    for f in std::fs::read_dir(dir.join("veri")).unwrap() {
        let bytes = std::fs::read(f.unwrap().path()).unwrap_or_default();
        assert!(!bytes.windows(9).any(|w| w == b"cok-gizli"), "parola dosyaya yazılmış");
    }
    let s = Shop(open(&dir), dir);
    assert_eq!(s.sent()[0]["state"], "waiting");
    // Adres değişince eski parola yeni adrese gitmez.
    let moved = s.link(json!({ "kind": "ftp", "host": "localhost", "port": port, "user": "usta", "secret": link["secret"] }));
    assert_eq!(moved["machines"][0]["link"]["secret"], "");
    let to = s.folder();
    let t = Instant::now();
    while s.sent()[0]["state"] != "sent" {
        assert!(t.elapsed() < Duration::from_secs(20), "{:?}", s.sent());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(names(&to).len(), 1);
    s.call("machine.remove", json!({ "id": 1 }));
    assert_eq!(s.sent()[0]["place_name"], "Lazer", "silinen makinenin geçmişi okunur");
}

/// Süren denemenin sonucu, o sırada düzeltilen bağlantıyı ve yeni adı ezmez.
#[test]
fn link_fixed_during_an_attempt_is_used_at_once() {
    let s = Shop::new("yaris");
    s.sector("metal", "laser");
    let id = Shop::programs(&s.released(2))[0];
    // Bağlantıyı kabul edip hiç konuşmayan sunucu: deneme, biz bırakana kadar sürer.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    s.link(json!({ "kind": "ftp", "host": "127.0.0.1", "port": silent.local_addr().unwrap().port(), "user": "usta" }));
    s.call("send.start", json!({ "programs": [id], "machine": 1 }));
    let (held, _) = silent.accept().unwrap();
    s.call("send.retry", json!({ "id": 1, "name": "YENI.dxf" }));
    let to = s.folder();
    drop((held, silent));
    let all = s.sent();
    assert_eq!((&all[0]["state"], &all[0]["name"]), (&json!("sent"), &json!("YENI.dxf")), "{all:?}");
    assert_eq!(names(&to), ["YENI.dxf"]);
}

#[test]
fn code_is_sent_only_after_the_first_use_warning() {
    let s = Shop::new("kod");
    s.sector("metal", "plasma");
    let mut v = s.settings();
    v["cam"]["post"] = "linuxcnc".into();
    v["cam"]["kerf"] = 1.5.into();
    s.call("settings.set", json!({ "settings": v }));
    let id = Shop::programs(&s.released(2))[0];
    let dir = s.1.join("plazma");
    std::fs::create_dir_all(&dir).unwrap();
    s.call("machine.set", json!({ "machine": { "id": 1, "name": "Plazma", "output": "nc", "link": { "kind": "folder", "path": dir }, "naming": { "max": 8, "case": "upper", "extension": "tap" } } }));
    let look = s.call("send.preview", json!({ "programs": [id], "machine": 1 }))[0].clone();
    assert_eq!(look["error"]["code"], "CamFirst", "{look}");
    assert_eq!(s.fails("send.start", json!({ "programs": [id], "machine": 1 })), "CamFirst");
    s.call("send.start", json!({ "programs": [id], "machine": 1, "accept": true }));
    let d = s.sent()[0].clone();
    assert_eq!((&d["state"], &d["what"]), (&json!("sent"), &json!("nc")), "{d}");
    let name = names(&dir)[0].clone();
    assert!(name.ends_with(".TAP") && name.len() <= 12, "{name}");
    assert!(std::fs::read_to_string(dir.join(name)).unwrap().contains("G21"));
}

// ---------------------------------------------------------------- ortak paketi

fn unzip(bytes: Vec<u8>, password: Option<&str>) -> std::collections::BTreeMap<String, Vec<u8>> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = match password {
                Some(p) => zip.by_index_decrypt(i, p.as_bytes()).unwrap(),
                None => zip.by_index(i).unwrap(),
            };
            let mut b = vec![];
            f.read_to_end(&mut b).unwrap();
            (f.name().unwrap().into_owned(), b)
        })
        .collect()
}

#[test]
fn partner_package_opens_without_the_program() {
    let s = Shop::new("paket");
    s.sector("metal", "laser");
    let v = s.released(6);
    let part = v["parts"][0]["id"].clone();
    s.call("part.set", json!({ "ids": [part], "tag": { "code": "K-100", "revision": "B", "customer": "Gizli Müşteri A.Ş.", "order": "<b>S-1</b>" } }));
    let dir = s.1.join("ortak");
    std::fs::create_dir_all(&dir).unwrap();
    let target = json!({ "id": 0, "name": "Kaya Büküm", "use": "partner", "link": { "kind": "folder", "path": dir }, "mail": "ortak@example.com", "sign": true, "contents": { "labels": true, "parts": true } });
    let id = s.call("target.set", json!({ "target": target }))["id"].clone();
    let ask = json!({ "target": id, "date": "2026-12-28", "number": "" });
    s.call("send.package", ask.clone());
    let d = s.sent()[0].clone();
    assert_eq!((&d["state"], &d["what"], &d["revision"]), (&json!("sent"), &json!("package"), &json!(1)), "{d}");
    let files = unzip(std::fs::read(dir.join(d["name"].as_str().unwrap())).unwrap(), None);
    let list: Vec<_> = files.keys().cloned().collect();
    for start in ["ONCE-BUNU-AC.html", "SHA256SUMS", "SHA256SUMS.sig", "dxf/", "labels/", "manifest.json", "parts/", "pdf/", "signing-key.pub"] {
        assert!(list.iter().any(|n| n.starts_with(start)), "{start}: {list:?}");
    }
    assert!(list.iter().all(|n| n.is_ascii()) && files.contains_key("parts/Cop_kovasi-K-100.dxf") && files.contains_key("pdf/Cop_kovasi.pdf"), "{list:?}");
    assert_eq!(d["name"], "Cop_kovasi-r1.zip");
    let sums = String::from_utf8(files["SHA256SUMS"].clone()).unwrap();
    assert_eq!(sums.lines().count(), files.len() - 3);
    for line in sums.lines() {
        let (sum, name) = line.split_once("  ").unwrap();
        use sha2::Digest;
        let got: String = sha2::Sha256::digest(&files[name]).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(sum, got, "{name}");
    }
    let m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    assert_eq!((&m["units"], &m["thickness"], &m["replaces"], &m["parts"][0]["quantity"]), (&json!("mm"), &json!(3.0), &Value::Null, &json!(6)));
    let html = String::from_utf8(files["ONCE-BUNU-AC.html"].clone()).unwrap();
    assert!(html.contains("Çöp kovası") && html.contains("&lt;b&gt;S-1&lt;/b&gt;") && !html.contains("<b>S-1"));
    assert!(!html.contains("http://") || html.matches("http://").count() == html.matches("http://www.w3.org/2000/svg").count(), "dış adres yok");
    assert!(files.values().all(|b| !String::from_utf8_lossy(b).contains("Gizli Müşteri")), "müşteri adı istenmeden girmez");
    std::fs::write(s.1.join("goster.html"), &html).unwrap();
    // İmzayı OpenSSH'ın kendi aracı da doğrular.
    let work = s.1.join("acik");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("SHA256SUMS.sig"), &files["SHA256SUMS.sig"]).unwrap();
    std::fs::write(work.join("SHA256SUMS"), &files["SHA256SUMS"]).unwrap();
    let input = std::fs::File::open(work.join("SHA256SUMS")).unwrap();
    match std::process::Command::new("ssh-keygen")
        .args(["-Y", "check-novalidate", "-n", "smartnestpro", "-s"])
        .arg(work.join("SHA256SUMS.sig"))
        .stdin(input)
        .output()
    {
        Ok(o) => assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => eprintln!("ssh-keygen yok, atlandı: {e}"),
    }

    // Yeni paket eskisinin yerine geçtiğini söyler; eski dosya durur.
    s.call("send.package", ask.clone());
    let d2 = s.sent()[0].clone();
    assert_eq!(names(&dir).len(), 2);
    let m2: Value = serde_json::from_slice(&unzip(std::fs::read(dir.join(d2["name"].as_str().unwrap())).unwrap(), None)["manifest.json"]).unwrap();
    assert_eq!((&m2["revision"], &m2["replaces"]), (&json!(2), &json!(1)));
    // Ortağın yanıtı doğru pakete işlenir; eski revizyonu onayladığı anlaşılır.
    let reply =
        json!({ "format": "smartnestpro-yanit", "version": 1, "token": m["token"], "revision": 1, "by": "Veli", "note": "tamam", "at": "2026-12-29 09:00" });
    let r = s.call("send.reply", json!({ "data": reply.to_string() }));
    assert_eq!((&r["delivery"]["reply"]["by"], &r["delivery"]["revision"], &r["newest"]), (&json!("Veli"), &json!(1), &json!(2)));
    assert_eq!(s.fails("send.reply", json!({ "data": "{}" })), "ReplyUnknown");

    // Parolalı ZIP ve e-posta taslağı.
    let mut t = target;
    (t["id"], t["sign"]) = (id.clone(), false.into());
    s.call("target.set", json!({ "target": t, "zip_password": "zip-parolası" }));
    let mut mail = ask;
    (mail["mail"], mail["show"]) = (true.into(), false.into());
    s.call("send.package", mail);
    let d = s.sent()[0].clone();
    assert_eq!((&d["draft"], &d["revision"]), (&json!(true), &json!(3)));
    let eml = std::fs::read_to_string(s.1.join("veri/posta").join(&names(&s.1.join("veri/posta"))[0])).unwrap();
    assert!(eml.contains("X-Unsent: 1\r\n") && eml.contains("To: ortak@example.com\r\n") && eml.is_ascii());
    assert!(!eml.contains("zip-parolas"));
    use base64::Engine;
    let coded: String = eml.rsplit("\r\n\r\n").next().unwrap().split("\r\n--").next().unwrap().replace("\r\n", "");
    let zip = base64::engine::general_purpose::STANDARD.decode(coded).unwrap();
    assert!(zip::ZipArchive::new(std::io::Cursor::new(zip.clone())).unwrap().by_index(0).is_err(), "parolasız açılmaz");
    assert!(unzip(zip, Some("zip-parolası")).contains_key("manifest.json"));

    // Dosyaya kaydetmek de aynı paketi verir.
    let path = s.1.join("elden.zip");
    s.call("export", json!({ "format": "package", "path": path, "contents": { "pdf": false }, "date": "2026-12-28", "number": "" }));
    assert!(!unzip(std::fs::read(&path).unwrap(), None).keys().any(|n| n.starts_with("pdf/")));
    assert_eq!(s.fails("export", json!({ "format": "package", "contents": { "dxf": false, "pdf": false } })), "PackageEmpty");
}

#[test]
fn labels_go_to_the_network_printer() {
    use std::io::Read;
    let s = Shop::new("yazici");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let printed = std::thread::spawn(move || {
        let mut all = vec![];
        listener.accept().unwrap().0.read_to_end(&mut all).unwrap();
        all
    });
    let id = s
        .call("target.set", json!({ "target": { "id": 0, "name": "Zebra", "use": "printer", "link": { "kind": "raw", "host": "127.0.0.1", "port": port } } }))
        ["id"]
        .clone();
    use base64::Engine;
    let code = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    assert_eq!(s.fails("send.labels", json!({ "target": id, "data": code(b"merhaba") })), "LabelCount");
    s.call("send.labels", json!({ "target": id, "data": code(b"^XA^FDBir^FS^XZ"), "name": "Kapak" }));
    assert_eq!(printed.join().unwrap(), b"^XA^FDBir^FS^XZ");
    assert_eq!(s.sent()[0]["state"], "sent");
    // Yazıcı kapalıyken etiket sonradan kendiliğinden basılmaz.
    s.call("send.labels", json!({ "target": id, "data": code(b"^XA^XZ") }));
    let d = s.sent()[0].clone();
    assert_eq!(d["state"], "failed");
    s.call("send.cancel", json!({ "ids": [d["id"]] }));
    assert_eq!(s.call("target.remove", json!({ "id": id }))["targets"], json!([]));
}
