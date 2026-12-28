//! MASSO Link'in belgelenen yerel arayüzü.
use std::{fs, path::PathBuf};

use serde_json::{Value, json};
use snp_link::{Fault, Kind, Link, masso, send, test};

use crate::{
    Shared,
    http::{Request, serve},
    stranger, work,
};

fn answer(state: &Shared, r: Request) -> Option<(u16, String, Vec<u8>)> {
    let say = |status: u16, v: Value| Some((status, String::new(), v.to_string().into_bytes()));
    if r.head("authorization") != "Bearer anahtar" {
        return say(401, json!({ "error": "unauthorized", "message": "" }));
    }
    let mut s = state.lock();
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/v1/machines") => {
            say(200, json!([{ "id": "m1", "name": "Router", "ip": "10.0.0.5", "connection": "connected", "busy": false, "pinSet": true }]))
        }
        ("GET", "/v1/machines/m1/sent") => say(200, s.files.iter().map(|(k, v)| json!({ "file": k, "folder": "/Jobs", "size": v.len() })).collect()),
        ("POST", "/v1/machines/m1/files") => {
            if s.cut {
                return say(503, json!({ "error": "machine_offline", "message": "The machine is not connected" }));
            }
            let body: Value = serde_json::from_slice(&r.body).unwrap();
            assert_eq!(body["folder"], "/Jobs");
            let path = PathBuf::from(body["path"].as_str().unwrap());
            let bytes = fs::read(&path).unwrap();
            s.files.insert(path.file_name().unwrap().to_str().unwrap().into(), bytes);
            say(202, json!({ "id": "t1-AB", "state": "queued", "error": null }))
        }
        ("GET", "/v1/transfers/t1-AB") if s.full => {
            say(200, json!({ "id": "t1-AB", "state": "failed", "error": { "error": "usb_write_error", "message": "dolu" } }))
        }
        ("GET", "/v1/transfers/t1-AB") => {
            let n = s.log.iter().filter(|l| l.contains("/transfers/")).count();
            say(200, json!({ "id": "t1-AB", "state": if n % 2 == 1 { "sending" } else { "done" }, "error": null }))
        }
        _ => say(404, json!({ "error": "not_found", "message": "" })),
    }
}

#[test]
fn masso_link() {
    let state = Shared::default();
    let port = serve(&state, answer);
    let dir = work().join("masso");
    fs::create_dir_all(&dir).unwrap();
    let link = Link { kind: Kind::Masso, path: dir.to_string_lossy().into_owned(), machine: "m1".into(), user: "/Jobs".into(), ..Default::default() };
    // Program kapalıyken dosya yoktur; gönderim bekler.
    stranger(&link, "", Fault::Unreachable);
    fs::write(dir.join("api.json"), format!("{{ \"port\": {port}, \"token\": \"anahtar\", \"api\": \"1.0\" }}")).unwrap();
    test(&link, "").unwrap();
    assert_eq!(masso::machines(&link).unwrap()[0].name, "Router");
    stranger(&Link { machine: "m2".into(), ..link.clone() }, "", Fault::Missing);

    let put = |name: &str, bytes: &[u8], over| send(&link, "", name, bytes, over, &dir);
    let sent = put("N-0001.nc", b"G21\n", false).unwrap();
    assert!(!sent.same && !sent.checked);
    assert_eq!(state.lock().files["N-0001.nc"], b"G21\n");
    assert_eq!(put("N-0001.nc", b"G20\n", false).unwrap_err().fault, Fault::Exists);
    put("N-0001.nc", b"G20\n", true).unwrap();
    state.lock().full = true;
    assert_eq!(put("N-0002.nc", b"G20\n", false).unwrap_err().fault, Fault::Full);
    state.lock().full = false;
    state.lock().cut = true;
    assert_eq!(put("N-0003.nc", b"G20\n", false).unwrap_err().fault, Fault::Unreachable);
    // Geçici kopyalar silinir; yalnız api.json kalır.
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(&dir).unwrap();
}
