//! Durum okuyan bağdaştırıcılar. Sahte makineler gelen her isteği yazar; sonda yalnız izin verilen
//! soruların sorulduğuna bakılır.
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpListener},
    sync::{Arc, Mutex},
};

use serde_json::json;
use sha2::{Digest, Sha256};
use snp_link::{
    Fault,
    watch::{Reader, Reading, Source, State, open, test},
};

use crate::{PASSWORD, Shared, http::serve, work};

fn source(kind: Reader, port: u16) -> Source {
    Source { kind, host: "127.0.0.1".into(), port, ..Default::default() }
}

fn seen(r: &Reading) -> (State, &str, Option<f64>, Option<bool>) {
    (r.state, r.program.as_str(), r.percent, r.finished)
}

/// Metin konuşan sahte makine; `answer` gelen baytlara yanıt verir, `None` bağlantıyı koparır.
fn talk(answer: impl Fn(&[u8]) -> Option<String> + Send + Sync + 'static) -> (u16, Arc<Mutex<Vec<u8>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (log, answer) = (Arc::new(Mutex::new(vec![])), Arc::new(answer));
    let own = log.clone();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let (log, answer) = (own.clone(), answer.clone());
            std::thread::spawn(move || {
                let mut b = [0; 256];
                while let Ok(n) = s.read(&mut b) {
                    if n == 0 {
                        return;
                    }
                    log.lock().unwrap().extend_from_slice(&b[..n]);
                    match answer(&b[..n]) {
                        Some(text) => s.write_all(text.as_bytes()).unwrap(),
                        None => return s.shutdown(Shutdown::Both).unwrap(),
                    }
                }
            });
        }
    });
    (port, log)
}

#[test]
fn fluidnc_is_asked_one_byte() {
    let web = Shared::default();
    let page = serve(&web, |_, r| {
        let real = r.path == "/did_restart";
        Some((if real { 503 } else { 404 }, String::new(), if real { b"<h3>GCode Program has been stopped</h3>".to_vec() } else { vec![] }))
    });
    let line = Arc::new(Mutex::new(Some("<Idle|MPos:0.000,0.000,0.000|FS:0,0>".to_owned())));
    let now = line.clone();
    let (port, log) = talk(move |_| now.lock().unwrap().clone().map(|l| format!("[MSG:INFO: merhaba]\r\n{l}\r\nok\r\n")));
    let set = |s: &str| *line.lock().unwrap() = Some(s.into());

    let own = Source { web: page, ..source(Reader::Fluidnc, port) };
    let mut w = open(&own, "").unwrap();
    assert_eq!(seen(&w.read().unwrap()), (State::Idle, "", None, None));
    set("<Run|MPos:1.000,0.000,0.000|FS:900,1000|SD:12.50,/sd/isler/N-0001.nc>");
    assert_eq!(seen(&w.read().unwrap()), (State::Running, "N-0001.nc", Some(12.5), None));
    set("<Hold:0|MPos:1.000,0.000,0.000|FS:0,0|SD:12.50,/sd/isler/N-0001.nc>");
    assert_eq!(w.read().unwrap().state, State::Paused);
    set("<Run|MPos:1.000,0.000,0.000|FS:900,1000|SD:99.80,/sd/isler/N-0001.nc>");
    w.read().unwrap();
    // Dosya okundu, son hareketler sürüyor.
    set("<Run|MPos:1.000,0.000,0.000|FS:900,1000>");
    assert_eq!(seen(&w.read().unwrap()), (State::Running, "N-0001.nc", Some(99.8), None));
    set("<Idle|MPos:0.000,0.000,0.000|FS:0,0>");
    assert_eq!(seen(&w.read().unwrap()), (State::Idle, "N-0001.nc", None, Some(true)));

    // Kopan bağlantı hatadır; "durdu" gibi görünmez.
    *line.lock().unwrap() = None;
    assert_eq!(w.read().unwrap_err().fault, Fault::Unreachable);
    assert!(log.lock().unwrap().iter().all(|b| *b == b'?'), "{:?}", log.lock().unwrap());
    assert_eq!(web.lock().log, ["GET /did_restart HTTP/1.1"]);
}

/// Aynı kapıyı kullanan başka denetleyiciye bağlanmak bile süren kesimi bitirebilir.
#[test]
fn a_stranger_is_not_connected_to() {
    let web = Shared::default();
    let page = serve(&web, |_, _| Some((404, String::new(), b"Not found".to_vec())));
    let telnet = TcpListener::bind("127.0.0.1:0").unwrap();
    telnet.set_nonblocking(true).unwrap();
    let own = Source { web: page, ..source(Reader::Fluidnc, telnet.local_addr().unwrap().port()) };
    let e = open(&own, "").err().unwrap();
    assert_eq!(e.fault, Fault::Refused);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(telnet.accept().is_err(), "tanınmayan cihazın telnet kapısına bağlanıldı");
}

#[test]
fn duet_model_is_read() {
    let state = Shared::default();
    let now = Arc::new(Mutex::new(
        json!({ "state": { "status": "idle" }, "job": { "file": { "fileName": null, "size": 0 }, "filePosition": null, "lastFileName": null } }),
    ));
    let model = now.clone();
    let port = serve(&state, move |_, r| {
        let say = |v: serde_json::Value| Some((200, String::new(), v.to_string().into_bytes()));
        match r.path.as_str() {
            "/rr_connect" => say(json!({ "err": i32::from(r.arg("password") != PASSWORD), "sessionKey": 77 })),
            "/rr_model" if r.head("x-session-key") == "77" => {
                say(json!({ "key": r.arg("key"), "flags": r.arg("flags"), "result": model.lock().unwrap()[r.arg("key").as_str()] }))
            }
            "/rr_disconnect" => say(json!({ "err": 0 })),
            _ => Some((401, String::new(), vec![])),
        }
    });
    let own = source(Reader::Duet, port);
    assert_eq!(open(&own, "yanlis").err().unwrap().fault, Fault::Auth);
    let mut w = open(&own, PASSWORD).unwrap();
    assert_eq!(w.read().unwrap().state, State::Idle);
    let job = |status: &str, at: u64| {
        *now.lock().unwrap() =
            json!({ "state": { "status": status }, "job": { "file": { "fileName": "0:/gcodes/N-0001.nc", "size": 1000 }, "filePosition": at } });
    };
    job("processing", 420);
    assert_eq!(seen(&w.read().unwrap()), (State::Running, "N-0001.nc", Some(42.0), None));
    // Sonuna yaklaşmışken iptal edildi.
    job("processing", 999);
    w.read().unwrap();
    job("cancelling", 999);
    assert_eq!(w.read().unwrap().finished, None);
    let idle = json!({ "state": { "status": "idle" }, "job": { "file": { "fileName": null, "size": 0 }, "filePosition": null, "lastFileName": "0:/gcodes/N-0001.nc" } });
    *now.lock().unwrap() = idle.clone();
    assert_eq!(w.read().unwrap().finished, None);
    job("processing", 1000);
    w.read().unwrap();
    *now.lock().unwrap() = idle;
    assert_eq!(seen(&w.read().unwrap()), (State::Idle, "N-0001.nc", None, Some(true)));
    drop(w);
    let s = state.lock();
    assert!(s.log.iter().all(|l| ["GET /rr_connect?", "GET /rr_model?key=", "GET /rr_disconnect "].iter().any(|p| l.starts_with(p))), "{:?}", s.log);
    assert!(s.log.last().unwrap().contains("rr_disconnect"));
}

#[test]
fn masso_status_is_read() {
    let state = Shared::default();
    let port = serve(&state, |_, r| {
        assert_eq!(r.head("authorization"), "Bearer anahtar");
        let v = match r.path.as_str() {
            "/v1/machines" => json!([{ "id": "m1", "name": "Router", "connection": "connected" }, { "id": "m2", "name": "Plazma", "connection": "offline" }]),
            "/v1/machines/m1/status" => {
                json!({ "id": "m1", "connection": "connected", "state": "running", "busy": "none", "waiting": null, "alarm": null, "job": { "file": "N-0001.nc", "percent": 42, "runTimeSec": 372 } })
            }
            "/v1/machines/m2/status" => json!({ "id": "m2", "connection": "offline", "state": "unknown", "busy": "none" }),
            _ => return Some((404, String::new(), br#"{"error":"machine_not_found","message":""}"#.to_vec())),
        };
        Some((200, String::new(), v.to_string().into_bytes()))
    });
    let dir = work().join("masso-izle");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("api.json"), format!(r#"{{ "port": {port}, "token": "anahtar" }}"#)).unwrap();
    let own = |id: &str| Source { kind: Reader::Masso, path: dir.to_string_lossy().into_owned(), device: id.into(), ..Default::default() };
    // Hangi makine olduğu seçilmeden durum söylenmez.
    let (r, devices) = test(&own(""), "").unwrap();
    assert_eq!((r.state, devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>()), (State::Unknown, vec!["Router", "Plazma"]));
    assert_eq!(seen(&test(&own("m1"), "").unwrap().0), (State::Running, "N-0001.nc", Some(42.0), None));
    assert_eq!(test(&own("m2"), "").unwrap().0.state, State::Unknown);
    assert_eq!(test(&own("m3"), "").unwrap_err().fault, Fault::Missing);
    assert!(state.lock().log.iter().all(|l| l.starts_with("GET /v1/machines")), "{:?}", state.lock().log);
    fs::remove_dir_all(&dir).unwrap();
}

/// `emcrsh.cc` gibi: komutu yankılar, ad ve değerleri büyük harfle söyler.
fn linuxcnc(state: Arc<Mutex<(&'static str, &'static str)>>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(vec![]));
    let own = log.clone();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut linked = false;
            for line in BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok) {
                own.lock().unwrap().push(line.clone());
                let (status, stop) = *state.lock().unwrap();
                let words: Vec<_> = line.split_whitespace().collect();
                if linked && words[0] != "hello" {
                    write!(s, "{line}\r\n").unwrap();
                }
                let reply = match words[..] {
                    ["hello", password, _, _] => {
                        linked = password == PASSWORD;
                        if linked { "HELLO ACK EMCNETSVR 1.1".to_owned() } else { "HELLO NAK".into() }
                    }
                    ["get", "program_status"] => format!("PROGRAM_STATUS {status}"),
                    ["get", "program"] => "PROGRAM /home/cnc/isler/N-0001.ngc".into(),
                    ["get", "program_line"] => "PROGRAM_LINE 88".into(),
                    ["get", "estop"] => format!("ESTOP {stop}"),
                    _ => format!("{} NAK", line.to_uppercase()),
                };
                write!(s, "{reply}\r\n").unwrap();
            }
        }
    });
    (port, log)
}

#[test]
fn linuxcnc_is_only_asked() {
    let state = Arc::new(Mutex::new(("RUNNING", "OFF")));
    let (port, log) = linuxcnc(state.clone());
    let own = source(Reader::Linuxcnc, port);
    let e = open(&own, "yanlis").err().unwrap();
    assert_eq!(e.fault, Fault::Auth);
    // Satır sonu taşıyan "parola" ikinci bir komut olurdu.
    assert_eq!(open(&own, "EMC\r\nset mode auto").err().unwrap().fault, Fault::Auth);
    let mut w = open(&own, PASSWORD).unwrap();
    let r = w.read().unwrap();
    assert_eq!((seen(&r), r.line), ((State::Running, "N-0001.ngc", None, None), Some(88)));
    *state.lock().unwrap() = ("PAUSED", "OFF");
    assert_eq!(w.read().unwrap().state, State::Paused);
    // Bittiği mi durdurulduğu mu bilinmez; bitti denmez.
    *state.lock().unwrap() = ("IDLE", "OFF");
    assert_eq!(seen(&w.read().unwrap()), (State::Idle, "N-0001.ngc", None, None));
    *state.lock().unwrap() = ("IDLE", "ON");
    assert_eq!(w.read().unwrap().state, State::Fault);
    let allowed = ["get estop", "get program_status", "get program", "get program_line"];
    for l in log.lock().unwrap().iter() {
        assert!(allowed.contains(&l.as_str()) || l.starts_with("hello "), "{l}");
    }
}

#[test]
fn shelly_of_both_generations() {
    // Yeni kuşak: RFC 7616 girişi. Sorunun süresi okumalar arasında dolar.
    let state = Shared::default();
    let port = serve(&state, |s, r| {
        if r.path == "/shelly" {
            return Some((200, String::new(), br#"{"id":"shellypro3em-1","gen":2,"auth_en":true}"#.to_vec()));
        }
        let (count, head) = (s.lock().log.len(), r.head("authorization"));
        let nonce = if count < 5 { "ilk" } else { "ikinci" };
        let part = |k: &str| head.split(&format!("{k}=")).nth(1).unwrap_or_default().split([',', ' ']).next().unwrap_or_default().trim_matches('"').to_owned();
        let hex = |t: String| Sha256::digest(t.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let (a, b) = (hex(format!("admin:shellypro3em-1:{PASSWORD}")), hex("GET:/rpc/Shelly.GetStatus".into()));
        let good = part("nonce") == nonce && part("response") == hex(format!("{a}:{nonce}:{}:{}:auth:{b}", part("nc"), part("cnonce")));
        if !good {
            let ask = format!("WWW-Authenticate: Digest qop=\"auth\", realm=\"shellypro3em-1\", nonce=\"{nonce}\", algorithm=SHA-256\r\n");
            return Some((401, ask, vec![]));
        }
        let v = json!({ "em:0": { "total_act_power": 5200.5 }, "emdata:0": { "total_act": 1000.0 + count as f64 }, "switch:0": { "apower": 3.0, "aenergy": { "total": 9.0 } } });
        Some((200, String::new(), v.to_string().into_bytes()))
    });
    let own = Source { watts: 1500.0, ..source(Reader::Shelly, port) };
    assert_eq!(test(&own, "yanlis").unwrap_err().fault, Fault::Auth);
    let mut w = open(&own, PASSWORD).unwrap();
    for _ in 0..3 {
        let r = w.read().unwrap();
        assert_eq!((r.state, r.watts, r.program.as_str()), (State::Running, Some(5200.5), ""));
        assert!(r.energy.unwrap() > 1000.0);
    }
    assert_eq!(w.devices().unwrap()[1].id, "switch:0");
    let mut w = open(&Source { device: "switch:0".into(), ..own.clone() }, PASSWORD).unwrap();
    assert_eq!(w.read().unwrap().state, State::Idle);
    // Eşik yoksa yalnız enerji okunur; durum uydurulmaz.
    assert_eq!(open(&Source { watts: 0.0, ..own }, PASSWORD).unwrap().read().unwrap().state, State::Unknown);
    assert!(state.lock().log.iter().all(|l| l == "GET /shelly HTTP/1.1" || l == "GET /rpc/Shelly.GetStatus HTTP/1.1"), "{:?}", state.lock().log);

    let state = Shared::default();
    let port = serve(&state, |_, r| match r.path.as_str() {
        "/shelly" => Some((200, String::new(), br#"{"type":"SHPLG-S","auth":true}"#.to_vec())),
        "/status" if r.head("authorization") == "Basic YWRtaW46ZG9ncnUtcGFyb2xh" => {
            Some((200, String::new(), br#"{"relays":[{"ison":true}],"meters":[{"power":120.0,"total":1200}]}"#.to_vec()))
        }
        _ => Some((401, String::new(), vec![])),
    });
    let r = test(&source(Reader::Shelly, port), PASSWORD).unwrap().0;
    assert_eq!((r.watts, r.energy), (Some(120.0), Some(20.0)));
    assert!(state.lock().log.iter().all(|l| l == "GET /shelly HTTP/1.1" || l == "GET /status HTTP/1.1"));
}

/// Aracının yanıtı: `rows` sıra, tür, değer.
fn streams(instance: u32, next: u64, rows: &[(u64, &str, &str)]) -> Vec<u8> {
    let rows: String = rows.iter().map(|(s, k, v)| format!(r#"<{k} dataItemId="{k}" sequence="{s}" timestamp="x">{v}</{k}>"#)).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><MTConnectStreams xmlns="urn:mtconnect.org:MTConnectStreams:1.3"><Header instanceId="{instance}" nextSequence="{next}"/><Streams><DeviceStream name="Lazer" uuid="L1"><ComponentStream componentId="p"><Events>{rows}</Events></ComponentStream></DeviceStream></Streams></MTConnectStreams>"#
    )
    .into_bytes()
}

#[test]
fn mtconnect_events_are_followed() {
    let state = Shared::default();
    let port = serve(&state, |s, r| {
        let count = s.lock().log.len();
        let xml = |b: Vec<u8>| Some((200, "Content-Type: text/xml\r\n".into(), b));
        let up = [(1, "Availability", "AVAILABLE"), (2, "Execution", "ACTIVE"), (3, "Program", "N-0001")];
        match (count, r.path.as_str(), r.arg("from").as_str()) {
            (1, "/current", "") => xml(streams(7, 10, &up)),
            // İki okuma arasında bitti ve hazır oldu.
            (2, "/sample", "10") => xml(streams(7, 13, &[(11, "Execution", "PROGRAM_COMPLETED"), (12, "Execution", "READY")])),
            (3, "/sample", "13") => xml(streams(7, 13, &[])),
            // Eski aracının hata belgesi: 200 ile gelir.
            (4, "/sample", "13") => {
                xml(br#"<MTConnectError><Header/><Errors><Error errorCode="OUT_OF_RANGE">'from' must be greater than 20</Error></Errors></MTConnectError>"#
                    .to_vec())
            }
            (5, "/current", "") => xml(streams(7, 30, &up)),
            // Aracı yeniden başladı: sıra numaraları baştan.
            (6, "/sample", "30") => xml(streams(8, 5, &[])),
            (7, "/current", "") => xml(streams(8, 5, &[(1, "Availability", "UNAVAILABLE"), (2, "Execution", "UNAVAILABLE")])),
            other => panic!("{other:?}"),
        }
    });
    let mut w = open(&source(Reader::Mtconnect, port), "").unwrap();
    let mut next = || w.read().unwrap();
    assert_eq!(seen(&next()), (State::Running, "N-0001", None, None));
    assert_eq!(seen(&next()), (State::Idle, "N-0001", None, Some(true)));
    assert_eq!(seen(&next()), (State::Idle, "N-0001", None, Some(true)));
    assert_eq!(next().state, State::Running);
    assert_eq!(next().state, State::Unknown);
}

#[test]
fn silent_and_wrong_addresses() {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    for kind in [Reader::Mtconnect, Reader::Fluidnc, Reader::Duet, Reader::Linuxcnc, Reader::Shelly] {
        let own = Source { web: port, ..source(kind, port) };
        assert_eq!(test(&own, "gizli-parola").unwrap_err().fault, Fault::Unreachable, "{kind:?}");
        for host in ["", "a b", "x/../y", "kullanici@sunucu"] {
            assert_eq!(test(&Source { host: host.into(), ..own.clone() }, "gizli-parola").unwrap_err().fault, Fault::Address, "{kind:?} {host}");
        }
    }
    // Başka bir web sayfası makine sanılmaz.
    let page = serve(&Shared::default(), |_, _| Some((200, String::new(), b"<html><body>Yazici</body></html>".to_vec())));
    for kind in [Reader::Mtconnect, Reader::Duet, Reader::Shelly, Reader::Fluidnc] {
        let e = test(&Source { web: page, ..source(kind, page) }, "").unwrap_err();
        assert_eq!(e.fault, Fault::Refused, "{kind:?}: {e}");
    }
}
