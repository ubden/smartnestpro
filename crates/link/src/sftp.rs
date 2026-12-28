//! SFTP. Sunucunun kimliği her zaman kullanıcıya gösterilip onaylatılır; sonra değişirse durulur.
use std::{
    future::Future,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use russh::{
    client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse},
    keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key},
};
use russh_sftp::{client::SftpSession, client::error::Error as SftpError, protocol::StatusCode};
use tokio::{io::AsyncWriteExt, runtime::Runtime, time::timeout};

use crate::{
    Link,
    place::{Error, Fault, Found, Place, Result, patience},
};

const CONNECT: Duration = Duration::from_secs(15);

struct Client {
    pin: String,
    stranger: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> std::result::Result<bool, Self::Error> {
        let print = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.fingerprint(HashAlg::Sha256),
            PublicKeyOrCertificate::Certificate(c) => c.public_key().fingerprint(HashAlg::Sha256),
        };
        let print = print.to_string();
        let known = print == self.pin;
        if !known {
            *self.stranger.lock().unwrap_or_else(PoisonError::into_inner) = Some(print);
        }
        Ok(known)
    }
}

pub struct Sftp {
    runtime: Runtime,
    session: Handle<Client>,
    files: SftpSession,
    folder: String,
}

fn late<E>(_: E) -> Error {
    Error::new(Fault::Unreachable, "timeout")
}

fn explain(e: SftpError) -> Error {
    let fault = match &e {
        SftpError::Status(s) => match s.status_code {
            StatusCode::NoSuchFile => Fault::Missing,
            StatusCode::PermissionDenied => Fault::Denied,
            StatusCode::NoConnection | StatusCode::ConnectionLost => Fault::Unreachable,
            // Protokolün bu sürümünde "yer yok" için ayrı kod yok; sunucu yalnız iletisinde söyler.
            _ if ["space", "quota", "full"].iter().any(|w| s.error_message.to_ascii_lowercase().contains(w)) => Fault::Full,
            _ => Fault::Refused,
        },
        _ => Fault::Unreachable,
    };
    Error::new(fault, e)
}

async fn enter(session: &mut Handle<Client>, link: &Link, password: &str) -> Result<()> {
    let bad = |e: russh::Error| Error::new(Fault::Unreachable, e);
    let user = link.user.trim();
    let result = if link.key.trim().is_empty() {
        session.authenticate_password(user, password).await.map_err(bad)?
    } else {
        let key = load_secret_key(Path::new(link.key.trim()), Some(password).filter(|p| !p.is_empty())).map_err(|e| Error::new(Fault::Auth, e))?;
        let hash = session.best_supported_rsa_hash().await.map_err(bad)?.flatten();
        session.authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)).await.map_err(bad)?
    };
    if result.success() {
        return Ok(());
    }
    // Bazı NAS'lar parolayı yalnız soru-yanıt biçiminde alır.
    if let AuthResult::Failure { remaining_methods, .. } = result
        && link.key.trim().is_empty()
        && remaining_methods.contains(&russh::MethodKind::KeyboardInteractive)
    {
        let mut answer = session.authenticate_keyboard_interactive_start(user, None).await.map_err(bad)?;
        for _ in 0..4 {
            match answer {
                KeyboardInteractiveAuthResponse::Success => return Ok(()),
                KeyboardInteractiveAuthResponse::Failure { .. } => break,
                KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                    // Yalnız parola istenir; tek kullanımlık kod gibi ikinci bir soruya yanıt verilmez.
                    let replies = prompts.iter().enumerate().map(|(i, _)| if i == 0 { password.to_owned() } else { String::new() }).collect();
                    answer = session.authenticate_keyboard_interactive_respond(replies).await.map_err(bad)?;
                }
            }
        }
    }
    Err(Error::new(Fault::Auth, user))
}

impl Sftp {
    pub fn open(link: &Link, password: &str) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let stranger = Arc::default();
        let handler = Client { pin: link.pin.trim().to_owned(), stranger: Arc::clone(&stranger) };
        let (session, files) = runtime.block_on(async {
            let mut config = client::Config::default();
            config.keepalive_interval = Some(Duration::from_secs(20));
            let address = (link.host()?.to_owned(), link.port());
            let mut session = timeout(CONNECT, client::connect(Arc::new(config), address, handler)).await.map_err(late)?.map_err(|e| {
                let stranger: &Mutex<Option<String>> = &stranger;
                match stranger.lock().unwrap_or_else(PoisonError::into_inner).take() {
                    Some(print) => Error::new(Fault::Untrusted, print),
                    None => Error::new(Fault::Unreachable, e),
                }
            })?;
            timeout(CONNECT, enter(&mut session, link, password)).await.map_err(late)??;
            let refused = |e: russh::Error| Error::new(Fault::Refused, e);
            let files = timeout(CONNECT, async {
                let channel = session.channel_open_session().await.map_err(refused)?;
                channel.request_subsystem(true, "sftp").await.map_err(refused)?;
                SftpSession::new(channel.into_stream()).await.map_err(explain)
            });
            let files = files.await.map_err(late)??;
            files.set_timeout(60);
            Ok::<_, Error>((session, files))
        })?;
        let folder = link.path.trim().trim_end_matches('/').to_owned();
        let folder = if folder.is_empty() && link.path.trim().starts_with('/') { "/".into() } else { folder };
        let me = Self { runtime, session, files, folder };
        let place = if me.folder.is_empty() { ".".to_owned() } else { me.folder.clone() };
        me.run(0, me.files.metadata(place)).map(|_| me)
    }

    fn run<T>(&self, size: usize, f: impl Future<Output = std::result::Result<T, SftpError>>) -> Result<T> {
        self.runtime.block_on(async { timeout(patience(size), f).await }).map_err(late)?.map_err(explain)
    }

    /// Yazarken gelen hatada sunucunun yanıt kodu kaybolur, OpenSSH de dolu diskte yalnız "Failure"
    /// der: bağlantı sürüyor mu ve yer var mı diye ayrıca sorulur.
    fn why(&self, e: Error, size: usize) -> Error {
        let place = if self.folder.is_empty() { "." } else { &self.folder };
        if e.fault != Fault::Unreachable || self.run(0, self.files.metadata(place)).is_err() {
            return e;
        }
        let free = self.run(0, self.files.fs_info(place)).ok().flatten().map(|s| s.blocks_avail.saturating_mul(s.fragment_size));
        let told = ["space", "quota", "full"].iter().any(|w| e.detail.to_ascii_lowercase().contains(w));
        Error { fault: if told || free.is_some_and(|f| f < size as u64) { Fault::Full } else { Fault::Refused }, ..e }
    }

    fn at(&self, name: &str) -> String {
        match self.folder.as_str() {
            "" => name.to_owned(),
            "/" => format!("/{name}"),
            f => format!("{f}/{name}"),
        }
    }
}

impl Place for Sftp {
    fn read(&mut self, name: &str) -> Result<Found> {
        let path = self.at(name);
        match self.run(usize::pow(10, 7), self.files.read(path.clone())) {
            Ok(b) => Ok(Found::Bytes(b)),
            Err(e) if e.fault == Fault::Missing => Ok(Found::No),
            Err(e) if e.fault == Fault::Unreachable => Err(e),
            Err(e) => match self.run(0, self.files.metadata(path)) {
                Ok(m) => Ok(Found::Unread(m.size)),
                Err(m) if m.fault == Fault::Missing => Ok(Found::No),
                Err(_) => Err(e),
            },
        }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let mut file = self.run(0, self.files.create(self.at(name)))?;
        let done = self.run(bytes.len(), async {
            file.write_all(bytes).await?;
            file.shutdown().await?;
            Ok(())
        });
        done.map_err(|e| self.why(e, bytes.len()))
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        self.run(0, self.files.rename(self.at(from), self.at(to)))
    }

    fn replace(&mut self, from: &str, to: &str) -> Result<()> {
        if self.run(0, self.files.posix_rename(self.at(from), self.at(to))).unwrap_or(false) {
            return Ok(());
        }
        let old = self.at(&crate::place::temporary(to, "BAK"));
        let (from, to) = (self.at(from), self.at(to));
        self.run(0, self.files.remove_file(old.clone())).ok();
        self.run(0, self.files.rename(to.clone(), old.clone()))?;
        if let Err(e) = self.run(0, self.files.rename(from, to.clone())) {
            self.run(0, self.files.rename(old, to)).ok();
            return Err(e);
        }
        self.run(0, self.files.remove_file(old)).ok();
        Ok(())
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        self.run(0, self.files.remove_file(self.at(name)))
    }
}

impl Drop for Sftp {
    fn drop(&mut self) {
        let end = self.session.disconnect(russh::Disconnect::ByApplication, "", "");
        self.runtime.block_on(async { timeout(Duration::from_secs(2), end).await }).ok();
    }
}
