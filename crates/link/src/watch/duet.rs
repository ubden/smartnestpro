//! Duet (RepRapFirmware 3). Sorulanlar `rr_connect`, `rr_model` ve `rr_disconnect`.
use serde_json::Value;

use super::{Ending, Reading, Source, State, Watch, leaf};
use crate::{
    http::{Web, encode},
    place::{Error, Fault, Result},
};

pub struct Duet {
    web: Web,
    ending: Ending,
}

impl Duet {
    pub fn open(source: &Source, password: &str) -> Result<Self> {
        let mut web = Web::new(source.base(source.port())?).brief();
        crate::http::greet(&mut web, password)?;
        Ok(Self { web, ending: Ending::default() })
    }

    fn model(&self, key: &str) -> Result<Value> {
        Ok(self.web.get(&format!("/rr_model?key={}&flags=d99vn", encode(key)))?.ok()?.json()["result"].take())
    }
}

fn reading(status: &str, job: &Value) -> Reading {
    let file = &job["file"];
    let program = leaf(file["fileName"].as_str().unwrap_or_default()).to_owned();
    let has = !program.is_empty();
    let state = match status {
        "processing" | "resuming" => State::Running,
        "changingTool" | "busy" if has => State::Running,
        "pausing" | "paused" => State::Paused,
        "idle" | "busy" | "changingTool" | "off" | "simulating" | "cancelling" => State::Idle,
        "halted" => State::Fault,
        _ => State::Unknown,
    };
    let at = |v: &Value| v.as_f64().filter(|v| *v > 0.0);
    Reading {
        state,
        program,
        percent: at(&file["size"]).filter(|_| has).map(|size| (job["filePosition"].as_f64().unwrap_or(0.0) / size * 100.0).clamp(0.0, 100.0)),
        ..Reading::default()
    }
}

impl Watch for Duet {
    fn read(&mut self) -> Result<Reading> {
        let state = self.model("state")?;
        let status = state["status"].as_str().ok_or_else(|| Error::new(Fault::Refused, "rr_model"))?;
        let r = self.ending.step(reading(status, &self.model("job")?));
        // İptal edilen iş sonuna yaklaşmış olsa da bitmiş sayılmaz.
        if status == "cancelling" {
            self.ending = Ending::default();
            return Ok(Reading { finished: None, ..r });
        }
        Ok(r)
    }
}

impl Drop for Duet {
    fn drop(&mut self) {
        self.web.get("/rr_disconnect").ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn model_becomes_a_state() {
        let job = json!({ "file": { "fileName": "0:/gcodes/N-0001.nc", "size": 2000 }, "filePosition": 500 });
        let r = reading("processing", &job);
        assert_eq!((r.state, r.program.as_str(), r.percent), (State::Running, "N-0001.nc", Some(25.0)));
        assert_eq!(reading("busy", &job).state, State::Running);
        // İş yokken "meşgul" elle verilen bir harekettir.
        assert_eq!(reading("busy", &json!({ "file": { "fileName": null, "size": 0 }, "filePosition": null })).state, State::Idle);
        assert_eq!(reading("halted", &Value::Null).state, State::Fault);
        assert_eq!(reading("updating", &Value::Null).state, State::Unknown);
    }
}
