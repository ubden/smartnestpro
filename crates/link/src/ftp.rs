//! FTP ve şifreli hâlleri. Şifresiz FTP parolayı açık gönderir; arayüz bunu söyler.
use std::{
    io::{ErrorKind, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    time::Duration,
};

use suppaftp::{FtpError, ImplFtpStream, Mode, RustlsConnector, RustlsFtpStream, Status, types::FileType};

use crate::{
    Kind, Link,
    place::{Error, Fault, Found, Place, Result},
    tls::Trust,
};

const CONNECT: Duration = Duration::from_secs(10);
const WAIT: Duration = Duration::from_secs(45);

pub struct Ftp(RustlsFtpStream);

pub(crate) fn reach(host: &str, port: u16) -> Result<TcpStream> {
    let all = (host, port).to_socket_addrs().map_err(|e| Error::new(Fault::Unreachable, e))?;
    let mut last = Error::new(Fault::Unreachable, host);
    for a in all {
        match tcp(a) {
            Ok(s) => return Ok(s),
            Err(e) => last = Error::new(Fault::Unreachable, e),
        }
    }
    Err(last)
}

fn tcp(a: SocketAddr) -> std::io::Result<TcpStream> {
    let s = TcpStream::connect_timeout(&a, CONNECT)?;
    s.set_read_timeout(Some(WAIT))?;
    s.set_write_timeout(Some(WAIT))?;
    s.set_nodelay(true)?;
    Ok(s)
}

fn explain(e: FtpError) -> Error {
    let fault = match &e {
        FtpError::ConnectionError(_) | FtpError::BadResponse => Fault::Unreachable,
        FtpError::UnexpectedResponse(r) => match r.status {
            Status::NotLoggedIn | Status::InvalidCredentials | Status::LoginNeedAccount => Fault::Auth,
            Status::ExceededStorage | Status::RequestedActionNotTaken | Status::PageTypeUnknown => Fault::Full,
            Status::RequestFileActionIgnored => Fault::Busy,
            Status::NotAvailable | Status::CannotOpenDataConnection | Status::TransferAborted => Fault::Unreachable,
            Status::FileUnavailable | Status::BadFilename => Fault::Denied,
            _ => Fault::Refused,
        },
        _ => Fault::Refused,
    };
    let detail = match &e {
        FtpError::UnexpectedResponse(r) => String::from_utf8_lossy(&r.body).trim().to_owned(),
        e => e.to_string(),
    };
    Error::new(fault, detail)
}

impl Ftp {
    pub fn open(link: &Link, password: &str) -> Result<Self> {
        let host = link.host()?;
        let stream = reach(host, link.port())?;
        let six = stream.peer_addr().is_ok_and(|a| a.is_ipv6());
        let trust = Trust::new(&link.pin);
        let secure = |e: FtpError| match trust.stranger() {
            Some(print) => Error::new(Fault::Untrusted, print),
            None => match explain(e) {
                // "AUTH TLS" tanınmadı: sunucu şifreli bağlantı vermiyor.
                e if e.fault == Fault::Refused => Error { fault: Fault::Insecure, ..e },
                e => e,
            },
        };
        let mut ftp: RustlsFtpStream = match link.kind {
            Kind::FtpsImplicit => ImplFtpStream::connect_secure_implicit_with_stream(stream, RustlsConnector::from(trust.config()?), host).map_err(secure)?,
            Kind::Ftps => {
                let plain = ImplFtpStream::connect_with_stream(stream).map_err(explain)?;
                plain.into_secure(RustlsConnector::from(trust.config()?), host).map_err(secure)?
            }
            _ => ImplFtpStream::connect_with_stream(stream).map_err(explain)?,
        };
        ftp = ftp.passive_stream_builder(|a| tcp(a).map_err(FtpError::ConnectionError));
        ftp.set_mode(if six { Mode::ExtendedPassive } else { Mode::Passive });
        // Yönlendirici arkasındaki sunucu kendi iç adresini bildirebilir.
        ftp.set_passive_nat_workaround(true);
        let user = if link.user.trim().is_empty() { "anonymous" } else { link.user.trim() };
        ftp.login(user, password).map_err(|e| match explain(e) {
            e if e.fault == Fault::Unreachable => e,
            e => Error { fault: Fault::Auth, ..e },
        })?;
        if link.kind == Kind::FtpsImplicit {
            // Baştan şifreli bağlantıda veri kanalının şifresi ayrıca istenir; hep şifreli olan sunucu komutu tanımayabilir.
            for command in ["PBSZ 0", "PROT P"] {
                ftp.custom_command(command, &[Status::CommandOk]).ok();
            }
        }
        ftp.transfer_type(FileType::Binary).map_err(explain)?;
        if !link.path.trim().is_empty() {
            ftp.cwd(link.path.trim()).map_err(|e| match explain(e) {
                e if e.fault == Fault::Denied => Error { fault: Fault::Missing, ..e },
                e => e,
            })?;
        }
        Ok(Self(ftp))
    }

    /// Klasörde bu ad var mı? Sunucular ada yolu da ekleyebilir.
    fn listed(&mut self, name: &str) -> bool {
        let names = self.0.nlst(None).unwrap_or_default();
        names.iter().any(|n| n.trim_end().rsplit(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case(name)))
    }
}

impl Place for Ftp {
    fn read(&mut self, name: &str) -> Result<Found> {
        match self.0.retr_as_stream(name) {
            Ok(mut s) => {
                let mut out = vec![];
                match s.read_to_end(&mut out) {
                    // Birçok sunucu şifreli veri kanalını kapanış iletisi göndermeden kapatır. Dosyanın bütün
                    // geldiğini sunucunun "bitti" yanıtı ve sonraki karşılaştırma gösterir.
                    Err(e) if e.kind() != ErrorKind::UnexpectedEof => return Err(e.into()),
                    _ => s.finish().map_err(explain)?,
                }
                Ok(Found::Bytes(out))
            }
            Err(e) => match explain(e) {
                e if e.fault == Fault::Unreachable => Err(e),
                // Yalnız yazma izni olan klasörde dosya var ama okunamaz.
                _ => match self.0.size(name) {
                    Ok(n) => Ok(Found::Unread(Some(n as u64))),
                    Err(_) if self.listed(name) => Ok(Found::Unread(None)),
                    Err(_) => Ok(Found::No),
                },
            },
        }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let mut s = self.0.put_with_stream(name).map_err(explain)?;
        s.write_all(bytes)?;
        s.finish().map_err(explain)
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        self.0.rename(from, to).map_err(explain)
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        self.0.rm(name).map_err(explain)
    }
}

impl Drop for Ftp {
    fn drop(&mut self) {
        self.0.quit().ok();
    }
}
