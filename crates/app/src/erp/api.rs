//! Yerel API: API'si olmayan veya kendi betiğini yazan ERP buraya bağlanır. Belgesi `docs/ALISVERIS.md`.
//!
//! Yalnız anahtarla açılır; ağdaki başka bilgisayara, bağlantıda ayrıca izin verildiyse yanıt verir.
//! Atölye ekranının sunucusunu paylaşır, ama onun çerezini ve sayfalarını kullanmaz.
use anyhow::Result;
use serde_json::{Value, json};
use snp_link::{
    erp::{Kind, Message, doc::SCHEMA},
    serve::{Reply, Request},
};

use super::{Erp, all, bad, give, take};
use crate::{
    App, kept, lock,
    messages::{Code, fail},
    panel::made,
    shop, told,
};

const ROOT: &str = "/erp/v1/";

/// İstekteki anahtarın bağlantısı. Anahtarın kendisi saklanmaz, özeti karşılaştırılır.
pub fn owner(app: &App, r: &Request) -> Option<Erp> {
    let key = r.header("authorization")?.strip_prefix("Bearer ")?.trim();
    let sha = kept::sha(key.as_bytes());
    let list = all(lock(&app.0.db).sql()).ok()?;
    list.into_iter().find(|e| e.on && e.setup.kind == Kind::Rest && e.key == sha)
}

/// `/erp/` altındaki istek mi?
pub fn own(path: &str) -> bool {
    path == "/erp" || path.starts_with("/erp/")
}

pub fn answer(app: &App, r: &Request) -> Reply {
    let language = match r.header("accept-language").and_then(|l| l.get(..2)) {
        Some(l) if l.eq_ignore_ascii_case("tr") => "tr",
        Some(l) if l.eq_ignore_ascii_case("de") => "de",
        _ => "en",
    };
    let refused = |status: u16, e: &anyhow::Error| made(status, &told(e, language));
    let Some(e) = owner(app, r) else { return refused(401, &fail(Code::ErpKey, &[])).with("WWW-Authenticate", "Bearer") };
    if !e.network && !r.peer.is_loopback() {
        return refused(403, &fail(Code::ErpLocal, &[&e.name]));
    }
    lock(&app.0.erp.looks).entry(e.id).or_default().at = shop::now(lock(&app.0.db).sql()).ok();
    match reply(app, &e, r) {
        Ok(out) => out,
        // Aynı kimlikle başka içerik bir çakışmadır; öbür hatalar iletinin kendisindedir.
        Err(x) => {
            let twice = x.downcast_ref::<crate::Fail>().is_some_and(|f| f.code == Code::ErpRepeated);
            let detail = json!({ "name": "API", "text": told(&x, &super::language(app))["message"] });
            super::log(lock(&app.0.db).sql(), e.id, true, "refused", &detail).ok();
            refused(if twice { 409 } else { 422 }, &x)
        }
    }
}

fn reply(app: &App, e: &Erp, r: &Request) -> Result<Reply> {
    let path = r.path.strip_prefix(ROOT).unwrap_or_default().trim_end_matches('/');
    let ok = |v: &Value| Ok(made(200, v));
    match (r.method.as_str(), path) {
        ("GET", "") => ok(&json!({ "schema": SCHEMA, "program": "SmartNestPro", "version": env!("CARGO_PKG_VERSION"), "connection": e.name })),
        ("POST", "messages") => {
            let m = Message::read(&r.body).map_err(|b| bad(&b))?;
            // Yazan bilgisayarın dosya yolu burada bir şey ifade etmez; çizim iletinin içinde gelir.
            let got = take::apply(app, e, m, Some(&kept::sha(&r.body)), &|file| Err(fail(Code::ErpDrawing, &[&file])))?;
            take::report(app, e.id, &got)?;
            ok(&serde_json::to_value(&got)?)
        }
        ("GET", "messages") => {
            let list = give::ready(lock(&app.0.db).sql(), e)?;
            ok(&json!({ "schema": SCHEMA, "messages": list }))
        }
        ("POST", p) if p.starts_with("messages/") && p.ends_with("/done") => {
            let uid = p.trim_start_matches("messages/").trim_end_matches("/done");
            if give::acknowledge(lock(&app.0.db).sql(), e, uid)? { ok(&json!({ "id": uid })) } else { Ok(made(404, &json!({}))) }
        }
        ("GET", "orders") => ok(&take::state(lock(&app.0.db).sql(), e.id)?),
        (_, "" | "messages" | "orders") => Ok(made(405, &json!({}))),
        _ => Ok(made(404, &json!({}))),
    }
}

/// Bağlantı sayfasında gösterilen adresler.
pub fn links(names: &[String], port: u16, network: bool) -> Vec<String> {
    let own = format!("http://127.0.0.1:{port}{ROOT}");
    let far = names.iter().filter(|n| network && !matches!(n.as_str(), "127.0.0.1" | "localhost")).map(|n| format!("https://{n}:{port}{ROOT}"));
    std::iter::once(own).chain(far).collect()
}
