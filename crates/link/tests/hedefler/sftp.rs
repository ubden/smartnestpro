use std::{collections::HashMap, sync::Arc};

use russh::{
    Channel, ChannelId,
    keys::{Algorithm, PrivateKey},
    server::{Auth, ChannelOpenHandle, Handler, Msg, Session},
};
use russh_sftp::protocol::{Attrs, Data, ExtendedReply, FileAttributes, Handle, OpenFlags, Packet, SftpHandle, SftpString, Status, StatusCode, Version};
use snp_link::{Fault, Kind, Link, test};

use crate::{PASSWORD, Shared, contract, stranger};

struct Shell {
    state: Shared,
    posix: bool,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

impl Handler for Shell {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == "usta" && password == PASSWORD { Auth::Accept } else { Auth::reject() })
    }

    async fn channel_open_session(&mut self, channel: Channel<Msg>, reply: ChannelOpenHandle, _: &mut Session) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(&mut self, id: ChannelId, name: &str, session: &mut Session) -> Result<(), Self::Error> {
        assert_eq!(name, "sftp");
        session.channel_success(id)?;
        let channel = self.channels.remove(&id).unwrap();
        russh_sftp::server::run(channel.into_stream(), Files { state: self.state.clone(), posix: self.posix }).await;
        Ok(())
    }
}

struct Files {
    state: Shared,
    posix: bool,
}

fn ok(id: u32) -> Status {
    Status { id, status_code: StatusCode::Ok, error_message: "Ok".into(), language_tag: "en".into() }
}

impl Files {
    fn rename(&self, from: &str, to: &str, over: bool) -> Result<(), StatusCode> {
        let mut s = self.state.lock();
        if s.files.contains_key(to) && !over {
            return Err(StatusCode::Failure);
        }
        let b = s.files.remove(from).ok_or(StatusCode::NoSuchFile)?;
        s.files.insert(to.into(), b);
        Ok(())
    }
}

impl russh_sftp::server::Handler for Files {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, StatusCode> {
        let mut v = Version::new();
        if self.posix {
            v.extensions.insert("posix-rename@openssh.com".into(), "1".into());
            v.extensions.insert("statvfs@openssh.com".into(), "2".into());
        }
        Ok(v)
    }

    async fn open(&mut self, id: u32, name: SftpString, flags: OpenFlags, _: FileAttributes) -> Result<Handle, StatusCode> {
        let name = name.to_string();
        let mut s = self.state.lock();
        if flags.contains(OpenFlags::CREATE) {
            s.files.insert(name.clone(), vec![]);
        } else if !s.files.contains_key(&name) {
            return Err(StatusCode::NoSuchFile);
        }
        Ok(Handle { id, handle: SftpString::from(name).into() })
    }

    async fn close(&mut self, id: u32, _: SftpHandle) -> Result<Status, StatusCode> {
        Ok(ok(id))
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, len: u32) -> Result<Data, StatusCode> {
        let s = self.state.lock();
        let b = s.files.get(std::str::from_utf8(handle.as_bytes()).unwrap()).ok_or(StatusCode::NoSuchFile)?;
        let start = (offset as usize).min(b.len());
        let end = (start + len as usize).min(b.len());
        if start == end { Err(StatusCode::Eof) } else { Ok(Data { id, data: b[start..end].into() }) }
    }

    async fn write(&mut self, id: u32, handle: SftpHandle, offset: u64, data: Vec<u8>) -> Result<Status, StatusCode> {
        let mut s = self.state.lock();
        if s.gone {
            return Err(StatusCode::ConnectionLost);
        }
        if s.full {
            // OpenSSH nedenini söylemez.
            let why = if self.posix { "Failure" } else { "No space left on device" };
            return Ok(Status { id, status_code: StatusCode::Failure, error_message: why.into(), language_tag: "en".into() });
        }
        let cut = s.cut;
        let b = s.files.get_mut(std::str::from_utf8(handle.as_bytes()).unwrap()).ok_or(StatusCode::NoSuchFile)?;
        b.resize(b.len().max(offset as usize + data.len()), 0);
        b[offset as usize..offset as usize + data.len()].copy_from_slice(&data);
        if cut && b.len() > 100_000 {
            s.gone = true;
            return Err(StatusCode::ConnectionLost);
        }
        Ok(ok(id))
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, StatusCode> {
        self.stat(id, String::from_utf8(handle.as_bytes().into()).unwrap()).await
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, StatusCode> {
        let path = path.to_string();
        if self.state.lock().gone {
            return Err(StatusCode::ConnectionLost);
        }
        if path == "/isler" {
            return Ok(Attrs { id, attrs: FileAttributes::default() });
        }
        let size = self.state.lock().files.get(&path).map(|b| b.len() as u64).ok_or(StatusCode::NoSuchFile)?;
        Ok(Attrs { id, attrs: FileAttributes { size: Some(size), ..Default::default() } })
    }

    async fn remove(&mut self, id: u32, name: SftpString) -> Result<Status, StatusCode> {
        let mut s = self.state.lock();
        if s.gone {
            return Err(StatusCode::ConnectionLost);
        }
        s.files.remove(&name.to_string()).map(|_| ok(id)).ok_or(StatusCode::NoSuchFile)
    }

    async fn rename(&mut self, id: u32, from: SftpString, to: SftpString) -> Result<Status, StatusCode> {
        Self::rename(self, &from.to_string(), &to.to_string(), false).map(|()| ok(id))
    }

    async fn extended(&mut self, id: u32, request: String, data: Vec<u8>) -> Result<Packet, StatusCode> {
        if request == "statvfs@openssh.com" {
            let free = if self.state.lock().full { 1 } else { 1_000_000 };
            let data = [4096_u64, 4096, 1_000_000, free, free, 0, 0, 0, 0, 0, 255].iter().flat_map(|n| n.to_be_bytes()).collect();
            return Ok(Packet::ExtendedReply(ExtendedReply { id, data }));
        }
        if request != "posix-rename@openssh.com" {
            return Err(StatusCode::OpUnsupported);
        }
        let mut rest = data.as_slice();
        let mut text = || {
            let (n, r) = rest.split_at(4);
            let (t, r) = r.split_at(u32::from_be_bytes(n.try_into().unwrap()) as usize);
            rest = r;
            String::from_utf8(t.into()).unwrap()
        };
        let (from, to) = (text(), text());
        Self::rename(self, &from, &to, true).map(|()| Packet::Status(ok(id)))
    }
}

fn start(state: &Shared, posix: bool) -> Link {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let state = state.clone();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(async move {
            let mut config = russh::server::Config::default();
            config.auth_rejection_time = std::time::Duration::ZERO;
            config.keys = vec![PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap()];
            let config = Arc::new(config);
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            while let Ok((s, _)) = listener.accept().await {
                if state.lock().gone {
                    continue;
                }
                let shell = Shell { state: state.clone(), posix, channels: HashMap::new() };
                let config = config.clone();
                tokio::spawn(async move {
                    if let Ok(session) = russh::server::run_stream(config, s, shell).await {
                        session.await.ok();
                    }
                });
            }
        });
    });
    Link { kind: Kind::Sftp, host: "127.0.0.1".into(), port, user: "usta".into(), path: "/isler/".into(), ..Default::default() }
}

#[test]
fn sftp() {
    for posix in [false, true] {
        let state = Shared::default();
        let link = start(&state, posix);
        let e = test(&link, PASSWORD).unwrap_err();
        assert_eq!(e.fault, Fault::Untrusted, "{e}");
        assert!(e.detail.starts_with("SHA256:"), "{}", e.detail);
        let link = Link { pin: e.detail, ..link };
        contract(&link, &state, |n| format!("/isler/{n}"), "N-0001 çöp.nc");
        stranger(&link, "yanlis-parola", Fault::Auth);
        stranger(&Link { path: "/yok".into(), ..link.clone() }, PASSWORD, Fault::Missing);
        let other = start(&Shared::default(), posix);
        stranger(&Link { port: other.port, ..link }, PASSWORD, Fault::Untrusted);
    }
}
