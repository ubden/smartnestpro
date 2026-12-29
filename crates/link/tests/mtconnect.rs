//! MTConnect'in açık kaynak aracısıyla deneme. Aracı bu depoda yoktur; `SNP_MTCONNECT` aracı
//! programın yolunu gösterirse çalışır: <https://github.com/mtconnect/cppagent/releases>
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use snp_link::{
    Fault,
    watch::{Reader, Reading, Source, State, Watch, open, test},
};

const DEVICES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<MTConnectDevices xmlns="urn:mtconnect.org:MTConnectDevices:2.0"><Header creationTime="2026-01-01T00:00:00Z" sender="x" instanceId="1" bufferSize="1024" assetBufferSize="8" assetCount="0" version="2.0"/><Devices>
DEVICE(Lazer,l)DEVICE(Plazma,p)</Devices></MTConnectDevices>"#;

const DEVICE: &str = r#"<Device id="?d" name="NAME" uuid="NAME-1"><DataItems><DataItem category="EVENT" id="?a" name="?a" type="AVAILABILITY"/></DataItems><Components>
<Axes id="?x"><Components><Linear id="?x1" name="X"><DataItems><DataItem category="SAMPLE" id="?pos" name="?pos" type="POSITION" subType="ACTUAL" units="MILLIMETER"/></DataItems></Linear></Components></Axes>
<Controller id="?c"><DataItems><DataItem category="EVENT" id="?e" name="?e" type="EMERGENCY_STOP"/></DataItems><Components><Path id="?p"><DataItems>
<DataItem category="EVENT" id="?ex" name="?ex" type="EXECUTION"/><DataItem category="EVENT" id="?pg" name="?pg" type="PROGRAM"/><DataItem category="EVENT" id="?ln" name="?ln" type="LINE_NUMBER" subType="ABSOLUTE"/>
</DataItems></Path></Components></Controller></Components></Device>"#;

struct Agent(Child);

impl Drop for Agent {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn free() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Aracıya olay yollayan taraf; makinenin yerini tutar.
fn tell(s: &mut TcpStream, line: &str) {
    let mut b = [0; 256];
    s.set_nonblocking(true).unwrap();
    if s.read(&mut b).is_ok_and(|n| b[..n].starts_with(b"* PING")) {
        s.set_nonblocking(false).unwrap();
        s.write_all(b"* PONG 10000\n").unwrap();
    }
    s.set_nonblocking(false).unwrap();
    s.write_all(format!("|{line}\n").as_bytes()).unwrap();
}

fn until(w: &mut dyn Watch, good: impl Fn(&Reading) -> bool) -> Reading {
    let from = Instant::now();
    loop {
        let r = w.read().unwrap();
        if good(&r) {
            return r;
        }
        assert!(from.elapsed() < Duration::from_secs(15), "beklenen durum gelmedi: {r:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn the_open_source_agent() {
    let Some(program) = std::env::var_os("SNP_MTCONNECT") else {
        eprintln!("atlandı: SNP_MTCONNECT yok");
        return;
    };
    let dir = std::env::temp_dir().join(format!("snp-mtconnect-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let device = |name: &str, id: &str| DEVICE.replace("NAME", name).replace('?', id);
    fs::write(dir.join("Devices.xml"), DEVICES.replace("DEVICE(Lazer,l)", &device("Lazer", "l")).replace("DEVICE(Plazma,p)", &device("Plazma", "p"))).unwrap();
    let port = free();
    let machine = TcpListener::bind("127.0.0.1:0").unwrap();
    let from = machine.local_addr().unwrap().port();
    let start = || {
        // Küçük tampon: geride kalan okumanın düzelmesi de denensin.
        let config = format!(
            "Devices = Devices.xml\nServerIp = 127.0.0.1\nPort = {port}\nBufferSize = 8\nSchemaVersion = 2.0\nReconnectInterval = 200\nAdapters {{\n Lazer {{\n Device = Lazer\n Host = 127.0.0.1\n Port = {from}\n }}\n}}\nlogger_config {{\n output = file agent.log\n}}\n"
        );
        fs::write(dir.join("agent.cfg"), config).unwrap();
        let c = Command::new(&program)
            .args(["run", "agent.cfg"])
            .current_dir(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let agent = Agent(c);
        let from = Instant::now();
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(from.elapsed() < Duration::from_secs(20), "aracı açılmadı: {}", fs::read_to_string(dir.join("agent.log")).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(100));
        }
        agent
    };
    let agent = start();
    let mut m = machine.accept().unwrap().0;

    let own = Source { kind: Reader::Mtconnect, host: "127.0.0.1".into(), port, ..Default::default() };
    // İki makine var: hangisi olduğu sorulur, tahmin edilmez.
    let (r, devices) = test(&own, "").unwrap();
    assert_eq!((r.state, devices.iter().map(|d| d.id.as_str()).collect::<Vec<_>>()), (State::Unknown, vec!["Lazer", "Plazma"]));
    assert_eq!(open(&Source { device: "Yok".into(), ..own.clone() }, "").unwrap().read().unwrap_err().fault, Fault::Missing);

    let own = Source { device: "Lazer".into(), ..own };
    let mut w = open(&own, "").unwrap();
    w.read().unwrap();
    tell(&mut m, "la|AVAILABLE|le|ARMED|lpg|/isler/N-0001.nc|lln|12|lex|ACTIVE");
    let r = until(&mut *w, |r| r.state == State::Running);
    // Aracı değerleri olağan ayarında büyük harfe çevirir.
    assert_eq!((r.program.as_str(), r.line, r.finished), ("N-0001.NC", Some(12), None));
    tell(&mut m, "lex|FEED_HOLD");
    until(&mut *w, |r| r.state == State::Paused);
    // İki okuma arasında bitti ve hazır oldu; bittiği yine görülür. Konum yayını sonucu değiştirmez.
    tell(&mut m, "lex|ACTIVE");
    for x in 0..4 {
        tell(&mut m, &format!("lpos|{x}"));
    }
    tell(&mut m, "lex|PROGRAM_COMPLETED");
    tell(&mut m, "lex|READY");
    std::thread::sleep(Duration::from_millis(500));
    let r = w.read().unwrap();
    assert_eq!((r.state, r.finished), (State::Idle, Some(true)));

    // Okuma geride kaldı, olaylar tampondan düştü: son durum yine doğrudur, kaçan bitiş uydurulmaz.
    tell(&mut m, "lpg|N-0002.nc|lex|ACTIVE");
    for x in 0..600 {
        tell(&mut m, &format!("lpos|{x}.5"));
    }
    let r = until(&mut *w, |r| r.program == "N-0002.NC");
    assert_eq!((r.state, r.finished), (State::Running, None));

    tell(&mut m, "le|TRIGGERED");
    assert_eq!(until(&mut *w, |r| r.state == State::Fault).fault, "E-Stop");
    // Makineyle aracının arası koptu: "durdu" değil "bilinmiyor".
    drop(m);
    until(&mut *w, |r| r.state == State::Unknown);

    // Aracı kapandı, sonra yeniden açıldı.
    drop(agent);
    assert_eq!(w.read().unwrap_err().fault, Fault::Unreachable);
    let _agent = start();
    machine.set_nonblocking(false).unwrap();
    let mut m = machine.accept().unwrap().0;
    tell(&mut m, "la|AVAILABLE|le|ARMED|lpg|N-0003.nc|lex|ACTIVE");
    assert_eq!(until(&mut *w, |r| r.state == State::Running).program, "N-0003.NC");
    drop(_agent);
    fs::remove_dir_all(&dir).ok();
}
