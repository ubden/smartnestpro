//! Atölye ekranının ağ tarafı: sunucuyu açar, sayfayı ve durumu verir, operatörün kayıtlarını alır.
//!
//! Dışarıdan gelen istek yalnız aşağıdaki sabit adreslere ulaşır; hiçbiri dosya yolu almaz.
//! Makineye giden bir istek yoktur: "başladım" ve "bitti" yalnız kayıttır. ERP'nin yerel API'si de
//! aynı kapıdadır; yanıtları [`erp::api`] verir.
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::Result;
use serde_json::{Value, json};
use snp_link::{
    cert::Identity,
    serve::{self, Reply, Request, Rules, Server},
};

use crate::{
    App, arg,
    board::{self, Board},
    erp, floor, kept, lock,
    messages::{Code, fail},
    send,
    settings::Settings,
    told,
};

const COOKIE: &str = "__Host-snp";
const YEAR: u32 = 34_560_000;
const JSON: &str = "application/json; charset=utf-8";
const PAGE: &str = include_str!("panel/page.html");
const SCRIPT: &str = include_str!("panel/page.js");
const STYLE: &str = include_str!("panel/page.css");
const ICON: &str = include_str!("panel/icon.svg");
/// Sayfa yalnız kendi dosyalarını çalıştırır ve yalnız kendi sunucusuyla konuşur.
const POLICY: &str =
    "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
/// Plaka resmi tek başına açılırsa da içinde kod çalışmaz.
const PICTURE: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";
/// Aynı durum bu süre içinde bütün ekranlara bir kez hesaplanır (sn).
const FRESH: i64 = 2;

struct Running {
    server: Server,
    names: Vec<String>,
    /// Kök sertifikanın parmak izi; telefona kuran burada karşılaştırır.
    print: String,
    /// Ağdan en az bir cihaz ulaştı: güvenlik duvarı açık.
    reached: Arc<AtomicBool>,
    uses: Uses,
}

/// Sunucu ne için açık? Atölye ekranı ile ERP'nin yerel API'si aynı kapıyı paylaşır.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Uses {
    board: bool,
    /// Yerel API; `true` ise ağdaki başka bilgisayarlara da.
    rest: Option<bool>,
    port: u16,
    host: String,
}

impl Uses {
    fn of(app: &App, own: &Board) -> Self {
        Self { board: own.on, rest: erp::serves(lock(&app.0.db).sql()), port: own.port, host: own.host.clone() }
    }

    fn any(&self) -> bool {
        self.board || self.rest.is_some()
    }
}

/// Anahtarı doğrulanan ERP'nin iletisi: çizimler içinde olabilir.
const LARGE: usize = 64 << 20;

#[derive(Default)]
pub struct Panel {
    running: Option<Running>,
    fault: Option<anyhow::Error>,
    /// Son deneme ve son adres denetimi.
    tried: i64,
    cache: Arc<Mutex<Option<(u64, i64, String)>>>,
}

pub fn random<const N: usize>() -> [u8; N] {
    serve::random()
}

pub fn walled() -> Option<bool> {
    serve::walled(&std::env::current_exe().ok()?)
}

/// Bu bilgisayarın çağrılabileceği adlar, tercih edilen başta.
fn names(own: &Board) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let computer = serve::computer();
    let found = serve::all().into_iter().map(|ip| ip.to_string());
    let list = Some(own.host.clone()).filter(|h| !h.is_empty()).into_iter().chain(found);
    let list = list.chain(computer.iter().map(|c| format!("{c}.local"))).chain(computer.clone()).chain(["127.0.0.1".into(), "localhost".into()]);
    for n in list {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

pub fn start(app: &App, own: &Board) -> Result<()> {
    let uses = Uses::of(app, own);
    if !uses.any() {
        return Ok(());
    }
    let names = names(own);
    let (mut identity, mut secret) = {
        let db = lock(&app.0.db);
        (db.get::<Identity>("board.identity"), db.get::<String>("board.secret"))
    };
    let old = identity.clone();
    let keys = snp_link::vault::get(&secret);
    let refused = |e: snp_link::Error| fail(Code::BoardFailed, &[&e]);
    let (pair, fresh) = identity.fit(&names, keys.as_deref(), floor::clock().max(0) as u64).map_err(refused)?;
    let print = snp_link::print(&pair.root);
    let reached = Arc::new(AtomicBool::new(false));
    let (weak, seen) = (Arc::downgrade(&app.0), reached.clone());
    let rules = match uses.rest {
        // Bu bilgisayardaki ERP şifresiz de bağlanabilir; istek makineden dışarı çıkmaz.
        Some(network) => Rules { own: !own.on && !network, plain: true, body: LARGE, whole: Duration::from_secs(60) },
        None => Rules::default(),
    };
    let gate = {
        let weak = weak.clone();
        move |r: &Request| erp::api::own(&r.path) && weak.upgrade().is_some_and(|inner| erp::api::owner(&App(inner), r).is_some())
    };
    let own_uses = uses.clone();
    let server = serve::open(own.port, &names, pair, &rules, gate, move |r| {
        if !r.peer.is_loopback() {
            seen.store(true, Ordering::Release);
        }
        weak.upgrade().map_or_else(|| Reply::new(503, JSON, "{}".as_bytes()), |inner| answer(&App(inner), &own_uses, r))
    });
    let server = server.map_err(|e| fail(Code::BoardPort, &[&own.port, &e]))?;
    {
        let db = lock(&app.0.db);
        if let Some(keys) = fresh {
            if secret.is_empty() {
                secret = format!("ekran-{}", send::random());
                db.set("board.secret", &secret)?;
            }
            snp_link::vault::set(&secret, &keys);
        }
        if identity != old {
            db.set("board.identity", &identity)?;
        }
    }
    let mut panel = lock(&app.0.board.panel);
    (panel.running, panel.fault, panel.tried) = (Some(Running { server, names, print, reached, uses }), None, floor::clock());
    Ok(())
}

pub fn stop(app: &App) {
    let old = lock(&app.0.board.panel).running.take();
    // Kapanış son bağlantıyı bekleyebilir; kilit tutulmaz.
    drop(old);
}

/// Yerel API açıldı, kapandı veya ağa açıldı: sunucu yeni hâliyle yeniden başlar.
pub fn refresh(app: &App) -> Result<()> {
    let own: Board = lock(&app.0.db).get("board");
    let uses = Uses::of(app, &own);
    let now = lock(&app.0.board.panel).running.as_ref().map(|r| r.uses.clone());
    if now.as_ref() == Some(&uses) || now.is_none() && !uses.any() {
        return Ok(());
    }
    stop(app);
    let done = start(app, &own);
    app.0.board.changed();
    done
}

/// Yerel API'nin adresleri; kapalıysa neden açılamadığı.
pub fn rest(app: &App) -> Value {
    let language = lock(&app.0.db).get::<Settings>("settings").language;
    let p = lock(&app.0.board.panel);
    match p.running.as_ref().and_then(|r| Some((r, r.uses.rest?))) {
        Some((r, network)) => json!({ "running": true, "links": erp::api::links(&r.names, r.server.port(), network), "print": r.print }),
        None => json!({ "running": false, "fault": p.fault.as_ref().map(|e| told(e, &language)["message"].clone()) }),
    }
}

/// Program açılınca ve hatadan sonra yeniden başlatır; bilgisayarın adresi değiştiyse yenisini duyurur.
pub fn keep(app: &App, t: i64) {
    let (running, names, tried) = {
        let p = lock(&app.0.board.panel);
        (p.running.is_some(), p.running.as_ref().map(|r| r.names.clone()).unwrap_or_default(), p.tried)
    };
    if (t - tried).abs() < 30 && tried != 0 {
        return;
    }
    lock(&app.0.board.panel).tried = t;
    let own: Board = lock(&app.0.db).get("board");
    if !Uses::of(app, &own).any() || running && serve::addresses().iter().all(|ip| names.contains(&ip.to_string())) {
        return;
    }
    stop(app);
    if let Err(e) = start(app, &own) {
        lock(&app.0.board.panel).fault = Some(e);
    }
    app.0.board.changed();
}

pub fn status(app: &App) -> Value {
    let language = lock(&app.0.db).get::<Settings>("settings").language;
    let p = lock(&app.0.board.panel);
    let Some(r) = p.running.as_ref().filter(|r| r.uses.board) else {
        return json!({ "running": false, "fault": p.fault.as_ref().map(|e| told(e, &language)["message"].clone()) });
    };
    let port = r.server.port();
    let link = |n: &String| if port == 443 { format!("https://{n}/") } else { format!("https://{n}:{port}/") };
    let network = r.names.iter().any(|n| n.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| !ip.is_loopback()));
    json!({
        "running": true, "link": link(&r.names[0]), "links": r.names.iter().map(link).collect::<Vec<_>>(), "print": r.print,
        "reached": r.reached.load(Ordering::Acquire), "network": network,
    })
}

pub(crate) fn made(status: u16, v: &Value) -> Reply {
    Reply::new(status, JSON, v.to_string().into_bytes()).with("Cache-Control", "no-store")
}

fn answer(app: &App, uses: &Uses, r: &Request) -> Reply {
    if uses.rest.is_some() && erp::api::own(&r.path) {
        return erp::api::answer(app, r);
    }
    // Yalnız yerel API için açık sunucuda atölye ekranı yoktur; şifresiz istek de ona ulaşmaz.
    if !uses.board || !r.secure {
        return made(404, &json!({}));
    }
    let fixed = |kind, body: &'static str| Reply::new(200, kind, body.as_bytes()).with("Cache-Control", "no-cache").with("Content-Security-Policy", POLICY);
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") => {
            let page = fixed("text/html; charset=utf-8", PAGE).with("Permissions-Policy", "camera=(), microphone=(), geolocation=()");
            // Anahtarın ömrü her açılışta uzar; tarayıcılar 400 günden fazlasını kabul etmez.
            match r.cookie(COOKIE).filter(|c| c.len() == 64 && c.bytes().all(|b| b.is_ascii_hexdigit())) {
                Some(c) if who(app, r).is_some() => page.with("Set-Cookie", cookie(c, YEAR)),
                _ => page,
            }
        }
        ("GET", "/page.js") => fixed("text/javascript; charset=utf-8", SCRIPT),
        ("GET", "/page.css") => fixed("text/css; charset=utf-8", STYLE),
        ("GET", "/icon.svg") => fixed("image/svg+xml", ICON),
        // Gizli değildir; telefona kurmak isteğe bağlıdır.
        ("GET", "/smartnestpro.cer") => match lock(&app.0.db).get::<Identity>("board.identity").root() {
            Some(der) => Reply::new(200, "application/x-x509-ca-cert", der).with("Content-Disposition", "attachment; filename=\"smartnestpro.cer\""),
            None => made(404, &json!({})),
        },
        (_, path) if path.starts_with("/api/") => api(app, r).unwrap_or_else(|e| {
            let language = r.header("x-snp").unwrap_or("en");
            made(409, &told(&e, language))
        }),
        _ => made(404, &json!({})),
    }
}

fn cookie(value: &str, age: u32) -> String {
    format!("{COOKIE}={value}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={age}")
}

fn who(app: &App, r: &Request) -> Option<(i64, String, bool)> {
    board::device(lock(&app.0.db).sql(), r.cookie(COOKIE)?).ok()?
}

/// Başka bir sitenin açtırdığı istek mi? Tarayıcı `X-Snp` başlığını başka siteye sormadan ekletmez.
fn foreign(r: &Request) -> bool {
    r.header("x-snp").is_none()
        || r.header("origin").is_some_and(|o| o.to_ascii_lowercase() != format!("https://{}", r.host))
        || r.header("sec-fetch-site").is_some_and(|s| s != "same-origin")
}

fn api(app: &App, r: &Request) -> Result<Reply> {
    let picture = r.path.strip_prefix("/api/picture/").filter(|_| r.method == "GET");
    if picture.is_none() && foreign(r) {
        return Ok(made(403, &json!({})));
    }
    let a = || -> Result<Value> { Ok(serde_json::from_slice(&r.body)?) };
    match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/api/pair") => {
            let a = a()?;
            let name = a["name"].as_str().unwrap_or_default();
            return Ok(match board::ask(app, a["code"].as_str().unwrap_or_default(), name, r.peer.to_string()) {
                Some(v) => made(200, &v),
                None => made(403, &json!({})),
            });
        }
        ("POST", "/api/wait") => {
            let (state, token) = board::wait(app, a()?["ask"].as_str().unwrap_or_default())?;
            let reply = made(200, &json!({ "state": state }));
            return Ok(match token {
                Some(t) => reply.with("Set-Cookie", cookie(&t, YEAR)),
                None => reply,
            });
        }
        _ => {}
    }
    let Some((id, name, operator)) = who(app, r) else { return Ok(made(401, &json!({}))) };
    Ok(match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/api/state") => state(app, &name, operator)?,
        ("GET", _) if picture.is_some() => {
            let svg = picture.and_then(|p| p.parse::<i64>().ok()).map(|p| kept::plain(lock(&app.0.db).sql(), p, "svg")).transpose()?.flatten();
            match svg {
                Some(svg) => Reply::new(200, "image/svg+xml", svg).with("Cache-Control", "private, max-age=86400").with("Content-Security-Policy", PICTURE),
                None => made(404, &json!({})),
            }
        }
        ("POST", "/api/do") if !operator => made(403, &json!({})),
        ("POST", "/api/do") => {
            let a = a()?;
            let made_ = board::act(app, &arg::<String>(&a, "what")?, &a)?;
            let now = state(app, &name, operator)?;
            Reply { body: [format!("{{\"made\":{made_},\"now\":").as_bytes(), &now.body, b"}"].concat().into(), ..now }
        }
        ("POST", "/api/leave") => {
            board::remove(lock(&app.0.db).sql(), id)?;
            app.0.board.changed();
            made(200, &json!({})).with("Set-Cookie", cookie("", 0))
        }
        _ => made(404, &json!({})),
    })
}

/// Pano; on ekran birden sorsa da birkaç saniyede bir kez hesaplanır.
fn state(app: &App, name: &str, operator: bool) -> Result<Reply> {
    let (t, revision) = (floor::clock(), app.0.board.revision());
    let cache = lock(&app.0.board.panel).cache.clone();
    let mut cache = lock(&cache);
    let floor = match &*cache {
        Some((r, at, text)) if *r == revision && (0..FRESH).contains(&(t - at)) => text.clone(),
        _ => {
            let text = floor::view(&lock(&app.0.db), t)?.to_string();
            *cache = Some((revision, t, text.clone()));
            text
        }
    };
    let head = json!({ "name": name, "operator": operator }).to_string();
    let body = format!("{},\"floor\":{floor}}}", &head[..head.len() - 1]);
    Ok(Reply::new(200, JSON, body.into_bytes()).with("Cache-Control", "no-store"))
}
