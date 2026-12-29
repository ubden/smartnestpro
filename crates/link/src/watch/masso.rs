//! MASSO, aynı bilgisayardaki MASSO Link üzerinden. Sorulanlar `/machines` ve `/machines/{id}/status`.
use serde_json::Value;

use super::{Device, Ending, Reading, Source, State, Watch, leaf};
use crate::{Kind, Link, masso, place::Result};

pub struct Masso {
    link: Link,
    ending: Ending,
}

impl Masso {
    pub fn open(source: &Source) -> Result<Self> {
        let link = Link { kind: Kind::Masso, path: source.path.clone(), machine: source.device.clone(), ..Link::default() };
        Ok(Self { link, ending: Ending::default() })
    }
}

fn reading(j: &Value) -> Reading {
    // Makine MASSO Link'e bağlı değilse son durumu eskidir.
    if j["connection"] != "connected" {
        return Reading::default();
    }
    let state = match j["state"].as_str().unwrap_or_default() {
        "running" => State::Running,
        "waiting" => State::Paused,
        "alarm" => State::Fault,
        "ready" => State::Idle,
        _ => State::Unknown,
    };
    Reading {
        state,
        program: leaf(j["job"]["file"].as_str().unwrap_or_default()).to_owned(),
        percent: j["job"]["percent"].as_f64().filter(|p| (0.0..=100.0).contains(p)),
        fault: j["alarm"]["text"].as_str().unwrap_or_default().chars().take(200).collect(),
        ..Reading::default()
    }
}

impl Watch for Masso {
    fn read(&mut self) -> Result<Reading> {
        // Kapı ve anahtar MASSO Link her açıldığında değişir; dosyası her seferinde yeniden okunur.
        Ok(self.ending.step(reading(&masso::status(&self.link)?)))
    }

    fn devices(&mut self) -> Result<Vec<Device>> {
        Ok(masso::machines(&self.link)?.into_iter().map(|m| Device { id: m.id, name: m.name }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_becomes_a_state() {
        let r = reading(
            &json!({ "connection": "connected", "state": "running", "alarm": null, "job": { "file": "Plate 4 holes.nc", "percent": 42, "runTimeSec": 372 } }),
        );
        assert_eq!((r.state, r.program.as_str(), r.percent), (State::Running, "Plate 4 holes.nc", Some(42.0)));
        assert_eq!(reading(&json!({ "connection": "offline", "state": "running" })).state, State::Unknown);
        let r = reading(&json!({ "connection": "connected", "state": "alarm", "alarm": { "code": 3, "text": "Z motor alarm" } }));
        assert_eq!((r.state, r.fault.as_str()), (State::Fault, "Z motor alarm"));
        assert_eq!(reading(&json!({ "connection": "connected", "state": "waiting", "waiting": { "reason": "tool_change" } })).state, State::Paused);
    }
}
