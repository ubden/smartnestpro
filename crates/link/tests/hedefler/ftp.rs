use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
};

use rustls::{ServerConfig, ServerConnection, StreamOwned, pki_types::PrivateKeyDer};
use snp_link::{Fault, Kind, Link, test};

use crate::{PASSWORD, Shared, contract, stranger};

trait Wire: Read + Write + Send {}
impl<T: Read + Write + Send> Wire for T {}

struct Server {
    state: Shared,
    tls: Option<Arc<ServerConfig>>,
    implicit: bool,
}

fn certificate() -> Arc<ServerConfig> {
    let made = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let key = PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap();
    Arc::new(config.with_no_client_auth().with_single_cert(vec![made.cert.der().clone()], key).unwrap())
}

fn wrap(tls: Option<&Arc<ServerConfig>>, s: TcpStream) -> Box<dyn Wire> {
    match tls {
        Some(c) => Box::new(StreamOwned::new(ServerConnection::new(c.clone()).unwrap(), s)),
        None => Box::new(s),
    }
}

impl Server {
    fn start(self, kind: Kind) -> Link {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let me = Arc::new(self);
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let me = me.clone();
                if !me.state.lock().gone {
                    std::thread::spawn(move || me.serve(s).ok());
                }
            }
        });
        Link { kind, host: "127.0.0.1".into(), port, user: "usta".into(), path: "/isler".into(), ..Default::default() }
    }

    fn serve(&self, socket: TcpStream) -> io::Result<()> {
        let raw = socket.try_clone()?;
        let mut c = wrap(self.tls.as_ref().filter(|_| self.implicit), socket);
        let mut secure = self.implicit;
        let mut private = false;
        let (mut data, mut from): (Option<TcpListener>, String) = (None, String::new());
        let mut folder = String::new();
        c.write_all(b"220 hazir\r\n")?;
        loop {
            let mut line = vec![];
            while !line.ends_with(b"\n") {
                let mut b = [0];
                if c.read(&mut b)? == 0 {
                    return Ok(());
                }
                line.push(b[0]);
            }
            let line = String::from_utf8(line).unwrap().trim_end().to_owned();
            let (word, rest) = line.split_once(' ').unwrap_or((&line, ""));
            self.state.lock().log.push(word.to_owned());
            let path = format!("{folder}/{rest}");
            let mut open = || -> io::Result<Box<dyn Wire>> {
                let s = data.take().unwrap().accept()?.0;
                Ok(wrap(self.tls.as_ref().filter(|_| private), s))
            };
            match word {
                "AUTH" if self.tls.is_some() => {
                    c.write_all(b"234 tls\r\n")?;
                    c = wrap(self.tls.as_ref(), raw.try_clone()?);
                    secure = true;
                }
                "PBSZ" => c.write_all(b"200 0\r\n")?,
                "PROT" => {
                    private = rest == "P";
                    c.write_all(b"200 P\r\n")?;
                }
                "USER" => {
                    // Parola açık kanaldan istenmez.
                    assert!(secure || self.tls.is_none(), "parola şifrelenmeden gidiyor");
                    c.write_all(b"331 parola\r\n")?;
                }
                "PASS" if rest == PASSWORD => c.write_all(b"230 girdi\r\n")?,
                "PASS" => c.write_all(b"530 yanlis\r\n")?,
                "TYPE" => c.write_all(b"200 tamam\r\n")?,
                "CWD" if rest == "/isler" => {
                    folder = rest.into();
                    c.write_all(b"250 tamam\r\n")?;
                }
                "CWD" => c.write_all(b"550 klasor yok\r\n")?,
                "PASV" => {
                    let l = TcpListener::bind("127.0.0.1:0")?;
                    let p = l.local_addr()?.port();
                    // Yönlendirici arkasındaki sunucu gibi yanlış adres bildirir.
                    c.write_all(format!("227 (10,99,99,99,{},{})\r\n", p >> 8, p & 255).as_bytes())?;
                    data = Some(l);
                }
                "RETR" => {
                    let file = self.state.lock().files.get(&path).cloned();
                    match file {
                        Some(b) => {
                            c.write_all(b"150 geliyor\r\n")?;
                            open()?.write_all(&b)?;
                            c.write_all(b"226 bitti\r\n")?;
                        }
                        None => c.write_all(b"550 dosya yok\r\n")?,
                    }
                }
                "SIZE" => {
                    let size = self.state.lock().files.get(&path).map(Vec::len);
                    c.write_all(size.map_or("550 yok\r\n".into(), |n| format!("213 {n}\r\n")).as_bytes())?;
                }
                "NLST" => {
                    let names: String = self.state.names().iter().map(|n| format!("{n}\r\n")).collect();
                    c.write_all(b"150 geliyor\r\n")?;
                    open()?.write_all(names.as_bytes())?;
                    c.write_all(b"226 bitti\r\n")?;
                }
                "STOR" => {
                    c.write_all(b"150 bekliyorum\r\n")?;
                    let mut s = open()?;
                    let mut all = vec![];
                    if self.state.lock().cut {
                        let mut half = vec![0; 40_000];
                        s.read_exact(&mut half)?;
                        let mut state = self.state.lock();
                        state.files.insert(path, half);
                        state.gone = true;
                        return Ok(());
                    }
                    s.read_to_end(&mut all)?;
                    if self.state.lock().full {
                        c.write_all(b"552 yer yok\r\n")?;
                        continue;
                    }
                    self.state.lock().files.insert(path, all);
                    c.write_all(b"226 bitti\r\n")?;
                }
                "RNFR" => {
                    from = path;
                    c.write_all(b"350 yeni ad\r\n")?;
                }
                "RNTO" => {
                    let mut s = self.state.lock();
                    // Windows'un FTP sunucusu gibi: var olanın üstüne adlandırmaz.
                    if s.files.contains_key(&path) {
                        c.write_all(b"550 zaten var\r\n")?;
                    } else if let Some(b) = s.files.remove(&from) {
                        s.files.insert(path, b);
                        c.write_all(b"250 tamam\r\n")?;
                    } else {
                        c.write_all(b"550 yok\r\n")?;
                    }
                }
                "DELE" => {
                    let gone = self.state.lock().files.remove(&path).is_some();
                    c.write_all(if gone { b"250 silindi\r\n" } else { b"550 yok....\r\n" })?;
                }
                "QUIT" => {
                    c.write_all(b"221 gule gule\r\n")?;
                    return Ok(());
                }
                _ => c.write_all(b"502 bilmiyorum\r\n")?,
            }
        }
    }
}

fn at(name: &str) -> String {
    format!("/isler/{name}")
}

#[test]
fn plain_ftp() {
    let state = Shared::default();
    let link = Server { state: state.clone(), tls: None, implicit: false }.start(Kind::Ftp);
    contract(&link, &state, at, "N-0001 çöp.nc");
    stranger(&link, "yanlis-parola", Fault::Auth);
    stranger(&Link { path: "/yok".into(), ..link.clone() }, PASSWORD, Fault::Missing);
    // Şifre istenen bağlantı sunucu bilmiyor diye şifresize dönmez.
    stranger(&Link { kind: Kind::Ftps, ..link }, PASSWORD, Fault::Insecure);
}

#[test]
fn secure_ftp_asks_for_the_certificate_once() {
    for (kind, implicit) in [(Kind::Ftps, false), (Kind::FtpsImplicit, true)] {
        let state = Shared::default();
        let link = Server { state: state.clone(), tls: Some(certificate()), implicit }.start(kind);
        let e = test(&link, PASSWORD).unwrap_err();
        assert_eq!(e.fault, Fault::Untrusted, "{e}");
        assert!(e.detail.starts_with("SHA256:") && e.detail.len() == 7 + 32 * 3 - 1, "{}", e.detail);
        assert!(!state.lock().log.iter().any(|w| w == "PASS"), "parola onaysız sunucuya gitti");
        let known = Link { pin: e.detail, ..link };
        contract(&known, &state, at, "N-0001.nc");
        let other = Server { state: Shared::default(), tls: Some(certificate()), implicit }.start(kind);
        stranger(&Link { port: other.port, ..known }, PASSWORD, Fault::Untrusted);
    }
}
