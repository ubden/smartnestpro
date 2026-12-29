//! MTConnect aracısı. Standart yalnız okumak içindir; sorulan adresler `/current`, `/sample` ve
//! `/probe`. Olaylar sıra numarasıyla izlenir: iki okuma arasında olup biten "program bitti" kaçmaz.
use std::collections::BTreeMap;

use roxmltree::{Document, Node};

use super::{Device, Reading, Source, State, Watch, leaf};
use crate::{
    http::{Web, encode},
    place::{Error, Fault, Result},
};

/// Yalnız bu olaylar istenir; aracı saniyede yüzlerce konum da yayımlıyor olabilir.
const WANTED: [&str; 6] = ["AVAILABILITY", "EXECUTION", "PROGRAM", "LINE", "LINE_NUMBER", "EMERGENCY_STOP"];

pub struct Agent {
    web: Web,
    device: String,
    /// Aracı yeniden başlarsa değişir; sıra numaraları baştan sayılır.
    instance: String,
    next: u64,
    /// Bir seferde istenecek olay; aracının tamponundan büyüğünü istemek hatadır.
    most: usize,
    seen: Seen,
}

/// Bir olay kaynağının son değeri.
struct Item {
    sequence: u64,
    kind: String,
    sub: String,
    /// Aynı makinede birden çok program yolu olabilir.
    path: String,
    value: String,
}

#[derive(Default)]
struct Seen {
    items: BTreeMap<String, Item>,
    finished: Option<bool>,
}

struct Batch {
    instance: String,
    next: u64,
    size: usize,
    items: Vec<(String, Item)>,
}

/// Aracının kendisi de aygıt olarak listelenir.
fn machine(n: &Node) -> bool {
    n.is_element() && n.attribute("name") != Some("Agent") && !n.attribute("uuid").is_some_and(|u| u.starts_with("agent_"))
}

fn bad(e: impl std::fmt::Display) -> Error {
    Error::new(Fault::Refused, format!("MTConnect: {e}"))
}

/// Yanıttaki hata iletisi: kodu ve yazısı.
fn refused(d: &Document) -> Option<(String, String)> {
    let root = d.root_element();
    if root.tag_name().name() != "MTConnectError" {
        return None;
    }
    let e = root.descendants().find(|n| n.attribute("errorCode").is_some());
    // 2.6'dan sonra hata adı etiketin kendisi de olabilir.
    let text = root.descendants().filter_map(|n| n.text()).map(str::trim).find(|t| !t.is_empty()).unwrap_or_default();
    Some((e.and_then(|n| n.attribute("errorCode")).unwrap_or_default().to_owned(), text.to_owned()))
}

fn batch(d: &Document, device: &str) -> Result<Batch> {
    let root = d.root_element();
    if root.tag_name().name() != "MTConnectStreams" {
        return Err(bad(root.tag_name().name()));
    }
    let header = root.children().find(|n| n.tag_name().name() == "Header").ok_or_else(|| bad("Header"))?;
    let next = header.attribute("nextSequence").and_then(|v| v.parse().ok()).ok_or_else(|| bad("nextSequence"))?;
    let streams: Vec<_> = d.descendants().filter(|n| n.tag_name().name() == "DeviceStream" && machine(n)).collect();
    let own = if device.is_empty() {
        if streams.len() > 1 {
            // Hangisi olduğu tahmin edilmez.
            return Err(Error::new(Fault::Missing, streams.iter().filter_map(|n| n.attribute("name")).collect::<Vec<_>>().join(", ")));
        }
        streams.first()
    } else {
        streams.iter().find(|n| n.attribute("name") == Some(device) || n.attribute("uuid") == Some(device))
    };
    let mut items = vec![];
    for part in own.iter().flat_map(|s| s.children()).filter(|n| n.tag_name().name() == "ComponentStream") {
        let path = part.attribute("componentId").unwrap_or_default();
        for n in part.children().flat_map(|g| g.children()).filter(Node::is_element) {
            let (Some(id), Some(sequence)) = (n.attribute("dataItemId"), n.attribute("sequence").and_then(|v| v.parse().ok())) else { continue };
            items.push((
                id.to_owned(),
                Item {
                    sequence,
                    kind: n.tag_name().name().to_owned(),
                    sub: n.attribute("subType").unwrap_or_default().to_owned(),
                    path: path.to_owned(),
                    value: n.text().unwrap_or_default().trim().to_owned(),
                },
            ));
        }
    }
    items.sort_by_key(|x| x.1.sequence);
    let size = header.attribute("bufferSize").and_then(|v| v.parse().ok()).unwrap_or(100);
    Ok(Batch { instance: header.attribute("instanceId").unwrap_or_default().to_owned(), next, size, items })
}

impl Seen {
    fn take(&mut self, list: Vec<(String, Item)>) {
        for (id, item) in list {
            if item.kind == "Execution" {
                match item.value.as_str() {
                    "ACTIVE" => self.finished = None,
                    "PROGRAM_COMPLETED" => self.finished = Some(true),
                    // Operatör durdurdu; kaldığı yerden süremez.
                    "STOPPED" => self.finished = Some(false),
                    _ => {}
                }
            }
            self.items.insert(id, item);
        }
    }

    fn all<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Item> {
        self.items.values().filter(move |i| i.kind == kind && i.value != "UNAVAILABLE" && !i.value.is_empty())
    }

    fn reading(&self) -> Reading {
        // Program yollarından biri çalışıyorsa makine çalışıyordur.
        let rank = |v: &str| match v {
            // `WAIT`: yan işlem (masa değişimi gibi) sürüyor, bitince kendi devam eder.
            "ACTIVE" | "WAIT" => (3, State::Running),
            "INTERRUPTED" | "FEED_HOLD" | "PROGRAM_STOPPED" | "OPTIONAL_STOP" | "PROGRAM_OPTIONAL_STOP" => (2, State::Paused),
            "READY" | "STOPPED" | "PROGRAM_COMPLETED" => (1, State::Idle),
            _ => (0, State::Unknown),
        };
        let lead = self.all("Execution").max_by_key(|i| (rank(&i.value).0, std::cmp::Reverse(&i.path)));
        let mut state = lead.map_or(State::Unknown, |i| rank(&i.value).1);
        if self.items.values().any(|i| i.kind == "Availability" && i.value == "UNAVAILABLE") {
            state = State::Unknown;
        } else if self.all("EmergencyStop").any(|i| i.value == "TRIGGERED") {
            state = State::Fault;
        }
        let path = lead.map(|i| i.path.as_str());
        let near = |kind: &'static str| {
            let order = |i: &&Item| {
                let sub = match i.sub.as_str() {
                    "MAIN" => 0,
                    "" => 1,
                    "ACTIVE" | "ABSOLUTE" => 2,
                    _ => 3,
                };
                (Some(i.path.as_str()) != path, sub)
            };
            self.all(kind).min_by_key(order)
        };
        let line = near("LineNumber").or_else(|| near("Line")).and_then(|i| i.value.trim_start_matches(['N', 'n']).parse().ok());
        Reading {
            state,
            program: near("Program").map(|i| leaf(&i.value).to_owned()).unwrap_or_default(),
            line,
            finished: self.finished.filter(|_| state == State::Idle),
            fault: if state == State::Fault { "E-Stop".into() } else { String::new() },
            ..Reading::default()
        }
    }
}

impl Agent {
    pub fn open(source: &Source) -> Result<Self> {
        let mut web = Web::new(source.base(source.port())?).brief();
        // Yeni aracılar tarayıcıya süslü sayfa verir; bize asıl belge gerekir.
        web.header("Accept", "application/xml, text/xml".into());
        Ok(Self { web, device: source.device.trim().to_owned(), instance: String::new(), next: 0, most: 100, seen: Seen::default() })
    }

    /// `query` boş veya `from=…&count=…`.
    fn ask(&self, what: &str, query: &str) -> Result<std::result::Result<Batch, (String, String)>> {
        let wanted = WANTED.map(|t| format!("@type='{t}'")).join(" or ");
        let place = if self.device.is_empty() { String::new() } else { format!("/{}", encode(&self.device)) };
        let and = if query.is_empty() { "" } else { "&" };
        let a = self.web.get(&format!("{place}/{what}?path={}{and}{query}", encode(&format!("//DataItem[{wanted}]"))))?;
        let text = String::from_utf8_lossy(&a.body).into_owned();
        // Hata belgesi eski aracıda 200, yenisinde 4xx ile gelir.
        let Ok(d) = Document::parse(text.trim_start_matches('\u{feff}')) else { return Err(a.ok().err().unwrap_or_else(|| bad("XML"))) };
        match refused(&d) {
            Some(e) => Ok(Err(e)),
            None => batch(&d, &self.device).map(Ok),
        }
    }

    fn whole(&mut self) -> Result<()> {
        let b = self.ask("current", "")?.map_err(|(code, text)| {
            Error::new(
                if code == "NO_DEVICE" || !self.device.is_empty() && text.contains(&self.device) { Fault::Missing } else { Fault::Refused },
                format!("{code} {text}"),
            )
        })?;
        // Yeniden okurken daha önce görülen "bitti" geçerli kalır; kaçan arada ne olduğu bilinmez.
        let known = self.instance == b.instance && !self.instance.is_empty();
        let old = std::mem::take(&mut self.seen);
        self.seen.finished = old.finished.filter(|_| known);
        (self.instance, self.next, self.most) = (b.instance, b.next, b.size.clamp(1, 500));
        self.seen.take(b.items);
        Ok(())
    }
}

impl Watch for Agent {
    fn read(&mut self) -> Result<Reading> {
        if self.instance.is_empty() {
            self.whole()?;
            return Ok(self.seen.reading());
        }
        // Birikmiş olay çoksa sonuna kadar okunur; bozuk aracıda sonsuza dek değil.
        for _ in 0..20 {
            match self.ask("sample", &format!("from={}&count={}", self.next, self.most))? {
                Ok(b) if b.instance == self.instance && b.next >= self.next => {
                    let more = b.items.len() >= self.most;
                    self.next = b.next;
                    self.seen.take(b.items);
                    if !more {
                        break;
                    }
                }
                // Aracı yeniden başladı veya olaylar tampondan düştü.
                _ => {
                    self.whole()?;
                    break;
                }
            }
        }
        Ok(self.seen.reading())
    }

    fn devices(&mut self) -> Result<Vec<Device>> {
        let a = self.web.get("/probe")?.ok()?;
        let text = String::from_utf8_lossy(&a.body).into_owned();
        let d = Document::parse(text.trim_start_matches('\u{feff}')).map_err(bad)?;
        let list = d.descendants().filter(|n| n.tag_name().name() == "Device" && machine(n));
        Ok(list
            .filter_map(|n| {
                let name = n.attribute("name").or(n.attribute("uuid"))?.to_owned();
                Some(Device { id: name.clone(), name })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(instance: &str, next: u64, rows: &[(u64, &str, &str, &str, &str)]) -> String {
        let rows: String =
            rows.iter().map(|(s, id, tag, sub, v)| format!(r#"<{tag} dataItemId="{id}" sequence="{s}" subType="{sub}" timestamp="x">{v}</{tag}>"#)).collect();
        format!(
            r#"<MTConnectStreams xmlns="urn:mtconnect.org:MTConnectStreams:2.0"><Header instanceId="{instance}" nextSequence="{next}"/><Streams>
            <DeviceStream name="Agent" uuid="agent_1"><ComponentStream componentId="a"><Events><Availability dataItemId="x" sequence="1">AVAILABLE</Availability></Events></ComponentStream></DeviceStream>
            <DeviceStream name="Lazer" uuid="L1"><ComponentStream componentId="p"><Events>{rows}</Events></ComponentStream></DeviceStream></Streams></MTConnectStreams>"#
        )
    }

    fn read(s: &mut Seen, xml: &str) -> Reading {
        let d = Document::parse(xml).unwrap();
        s.take(batch(&d, "").unwrap().items);
        s.reading()
    }

    #[test]
    fn events_become_a_state() {
        let mut s = Seen::default();
        let r = read(
            &mut s,
            &doc(
                "1",
                9,
                &[
                    (5, "av", "Availability", "", "AVAILABLE"),
                    (6, "ex", "Execution", "", "ACTIVE"),
                    (7, "pg", "Program", "MAIN", "//CNC_MEM/N-0001.nc"),
                    (8, "ln", "Line", "", "N120"),
                ],
            ),
        );
        assert_eq!((r.state, r.program.as_str(), r.line, r.finished), (State::Running, "N-0001.nc", Some(120), None));
        // İki okuma arasında bitti ve hazır oldu: bittiği yine bilinir. Olaylar karışık sırada gelebilir.
        let r = read(&mut s, &doc("1", 12, &[(11, "ex", "Execution", "", "READY"), (10, "ex", "Execution", "", "PROGRAM_COMPLETED")]));
        assert_eq!((r.state, r.finished), (State::Idle, Some(true)));
        let r = read(&mut s, &doc("1", 14, &[(12, "ex", "Execution", "", "ACTIVE"), (13, "ex", "Execution", "", "STOPPED")]));
        assert_eq!((r.state, r.finished), (State::Idle, Some(false)));
        let r = read(&mut s, &doc("1", 15, &[(14, "ex", "Execution", "", "FEED_HOLD")]));
        assert_eq!(r.state, State::Paused);
        let r = read(&mut s, &doc("1", 16, &[(15, "es", "EmergencyStop", "", "TRIGGERED")]));
        assert_eq!((r.state, r.fault.as_str()), (State::Fault, "E-Stop"));
        // Aracı makineye ulaşamıyor: "durdu" değil "bilinmiyor".
        let r = read(&mut s, &doc("1", 17, &[(16, "av", "Availability", "", "UNAVAILABLE")]));
        assert_eq!((r.state, r.finished), (State::Unknown, None));
    }

    #[test]
    fn several_machines_are_not_guessed() {
        let xml = r#"<MTConnectStreams><Header instanceId="1" nextSequence="2"/><Streams><DeviceStream name="A" uuid="1"/><DeviceStream name="B" uuid="2"/></Streams></MTConnectStreams>"#;
        let d = Document::parse(xml).unwrap();
        let e = batch(&d, "").err().unwrap();
        assert_eq!((e.fault, e.detail.as_str()), (Fault::Missing, "A, B"));
        assert!(batch(&d, "B").is_ok());
    }
}
