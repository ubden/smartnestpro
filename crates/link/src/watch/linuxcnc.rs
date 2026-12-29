//! LinuxCNC'nin `linuxcncrsh` kapısı. Yalnız `hello` ve dört `get` gider. Hata ve operatör iletileri
//! sorulmaz: LinuxCNC onları tek kez verir, biz okursak operatörün ekranında görünmezler.
use std::{
    io::{BufRead, BufReader, ErrorKind, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

use super::{Reading, Source, State, Watch, leaf};
use crate::{
    ftp::reach,
    place::{Error, Fault, Result},
};

const WAIT: Duration = Duration::from_secs(5);

pub struct Linuxcnc {
    stream: BufReader<TcpStream>,
    /// En son çalışırken görülen program; bittiğini mi durdurulduğunu mu LinuxCNC söylemez.
    program: String,
}

fn lost(e: impl std::fmt::Display) -> Error {
    Error::new(Fault::Unreachable, e)
}

impl Linuxcnc {
    pub fn open(source: &Source, password: &str) -> Result<Self> {
        let stream = reach(crate::address(&source.host)?, source.port())?;
        stream.set_read_timeout(Some(Duration::from_millis(500))).map_err(lost)?;
        let mut me = Self { stream: BufReader::new(stream), program: String::new() };
        // Parola satırın bir sözcüğüdür; boşluk veya satır sonu başka komuta dönüşürdü.
        let password = if password.is_empty() { "EMC" } else { password };
        if password.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(Error::new(Fault::Auth, "linuxcncrsh"));
        }
        me.say(&format!("hello {password} SmartNestPro 1.1"))?;
        match me.answer("HELLO ")?.split_whitespace().next() {
            Some("ACK") => Ok(me),
            _ => Err(Error::new(Fault::Auth, "linuxcncrsh")),
        }
    }

    fn say(&mut self, line: &str) -> Result<()> {
        self.stream.get_mut().write_all(format!("{line}\r\n").as_bytes()).map_err(lost)
    }

    /// `start` ile başlayan yanıtın kalanı. Sunucu yazdığımızı da geri yollar; o küçük harflidir.
    fn answer(&mut self, start: &str) -> Result<String> {
        let (from, mut line) = (Instant::now(), vec![]);
        while from.elapsed() < WAIT {
            match self.stream.read_until(b'\n', &mut line) {
                Ok(0) => return Err(lost(std::io::Error::from(ErrorKind::UnexpectedEof))),
                Ok(_) if line.len() > 1 << 16 => return Err(Error::new(Fault::Refused, "linuxcncrsh")),
                Ok(_) => {
                    let text = String::from_utf8_lossy(&line).trim().to_owned();
                    if let Some(rest) = text.strip_prefix(start) {
                        return Ok(rest.trim().to_owned());
                    }
                    line.clear();
                }
                // Yarım gelen satır `line` içinde bekler.
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(e) => return Err(lost(e)),
            }
        }
        Err(lost(std::io::Error::from(ErrorKind::TimedOut)))
    }

    fn get(&mut self, what: &str) -> Result<String> {
        self.say(&format!("get {what}"))?;
        self.answer(&format!("{} ", what.to_uppercase()))
    }
}

impl Watch for Linuxcnc {
    fn read(&mut self) -> Result<Reading> {
        let stop = self.get("estop")?;
        let status = self.get("program_status")?;
        let name = self.get("program")?;
        let line = self.get("program_line")?;
        let state = match status.as_str() {
            _ if stop == "ON" => State::Fault,
            "RUNNING" => State::Running,
            "PAUSED" => State::Paused,
            "IDLE" => State::Idle,
            _ => State::Unknown,
        };
        let name = if name == "NONE" { String::new() } else { leaf(&name).to_owned() };
        if matches!(state, State::Running | State::Paused) {
            self.program.clone_from(&name);
        }
        Ok(Reading {
            state,
            program: name,
            line: line.parse().ok().filter(|_| matches!(state, State::Running | State::Paused)),
            fault: if state == State::Fault { "E-Stop".into() } else { String::new() },
            ..Reading::default()
        })
    }
}
