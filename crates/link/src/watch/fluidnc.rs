//! FluidNC. Telnet'ten yalnız `?` baytı gider: GRBL'in "neredesin" sorusu, satır değildir ve makine
//! çalışırken de sorulabilir. Yanıtı `<Run|MPos:…|SD:45.20,/sd/N-0001.nc>` biçimindedir.
//!
//! Telnet açılmadan önce cihazın FluidNC olduğu, hiçbir şey yapmayan sabit bir sayfasından anlaşılır.
//! Aynı kapıyı kullanan grblHAL'e bağlanmak süren kesimi bitirirdi.
use std::{
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

use super::{Ending, Reading, Source, State, Watch, leaf};
use crate::{
    ftp::reach,
    http::Web,
    place::{Error, Fault, Result},
};

const WAIT: Duration = Duration::from_secs(4);

pub struct Fluidnc {
    stream: TcpStream,
    rest: Vec<u8>,
    ending: Ending,
}

/// `<…>` satırını okur; başka satırsa yok.
fn parse(line: &str) -> Option<Reading> {
    let body = line.trim().strip_prefix('<')?.strip_suffix('>')?;
    let mut parts = body.split('|');
    let word = parts.next()?;
    let mut r = Reading {
        state: match word.split(':').next()? {
            "Run" => State::Running,
            // Elle oynatma ve sıfıra gitme program değildir.
            "Idle" | "Sleep" | "Jog" | "Home" | "Check" => State::Idle,
            "Hold" | "Door" | "Tool" => State::Paused,
            "Alarm" | "Critical" | "Fault" => State::Fault,
            _ => State::Unknown,
        },
        ..Reading::default()
    };
    if r.state == State::Fault {
        r.fault = word.to_owned();
    }
    for p in parts {
        match p.split_once(':') {
            Some(("SD", v)) => {
                let (percent, name) = v.split_once(',').unwrap_or((v, ""));
                r.percent = percent.trim().parse().ok().filter(|p| (0.0..=100.0).contains(p));
                r.program = leaf(name).to_owned();
            }
            Some(("Ln", v)) => r.line = v.trim().parse().ok(),
            _ => {}
        }
    }
    Some(r)
}

impl Fluidnc {
    pub fn open(source: &Source) -> Result<Self> {
        let web = Web::new(source.base(if source.web == 0 { 80 } else { source.web })?).brief();
        // Sayfa hiçbir şey başlatmaz; adı öyle olsa da yalnız bir yazı döndürür. Başka cihazda yoktur.
        if !String::from_utf8_lossy(&web.get("/did_restart")?.body).contains("GCode Program has been stopped") {
            return Err(Error::new(Fault::Refused, "FluidNC?"));
        }
        let stream = reach(crate::address(&source.host)?, source.port())?;
        stream.set_read_timeout(Some(Duration::from_millis(500))).map_err(|e| Error::new(Fault::Unreachable, e))?;
        Ok(Self { stream, rest: vec![], ending: Ending::default() })
    }

    /// Gelen baytlardaki son durum satırı; yarım satır sonraki okumaya kalır.
    fn last(&mut self) -> Option<Reading> {
        let end = self.rest.iter().rposition(|b| *b == b'\n')?;
        let lines: Vec<u8> = self.rest.drain(..=end).collect();
        // 0x80'den büyükler telnet pazarlığıdır.
        let text: String = lines.iter().filter(|b| b.is_ascii()).map(|b| char::from(*b)).collect();
        text.lines().rev().find_map(parse)
    }
}

impl Watch for Fluidnc {
    fn read(&mut self) -> Result<Reading> {
        let lost = |e: std::io::Error| Error::new(Fault::Unreachable, e);
        self.rest.clear();
        self.stream.write_all(b"?").map_err(lost)?;
        let (start, mut buffer) = (Instant::now(), [0; 2048]);
        while start.elapsed() < WAIT {
            match self.stream.read(&mut buffer) {
                Ok(0) => return Err(lost(ErrorKind::UnexpectedEof.into())),
                Ok(n) => {
                    self.rest.extend_from_slice(&buffer[..n]);
                    if self.rest.len() > 1 << 20 {
                        return Err(Error::new(Fault::Refused, "FluidNC"));
                    }
                    if let Some(r) = self.last() {
                        return Ok(self.ending.step(r));
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(e) => return Err(lost(e)),
            }
        }
        Err(lost(ErrorKind::TimedOut.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines() {
        let r = parse("<Run|MPos:10.000,20.500,0.000|FS:1500,1000|Ln:88|SD:45.20,/sd/isler/N-0001.nc>\r").unwrap();
        assert_eq!((r.state, r.program.as_str(), r.percent, r.line), (State::Running, "N-0001.nc", Some(45.2), Some(88)));
        let state = |s: &str| parse(s).unwrap().state;
        assert_eq!(state("<Hold:0|MPos:0,0,0>"), State::Paused);
        assert_eq!(state("<Door:1|MPos:0,0,0>"), State::Paused);
        assert_eq!(state("<Jog|MPos:0,0,0>"), State::Idle);
        assert_eq!(state("<Baska|MPos:0,0,0>"), State::Unknown);
        assert_eq!(parse("<Alarm|MPos:0,0,0>").unwrap().fault, "Alarm");
        assert_eq!(parse("ok"), None);
        assert_eq!(parse("[MSG:INFO: SD:1]"), None);
    }
}
