//! Shelly akım ölçer. Sorulanlar `/shelly` ve durum adresi (`/status` veya `/rpc/Shelly.GetStatus`);
//! röleyi açıp kapatan adresler bu dosyada geçmez.
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{Device, Reading, Source, State, Watch};
use crate::{
    http::{Answer, Web},
    place::{Error, Fault, Result},
};

pub struct Shelly {
    web: Web,
    /// Birinci kuşak cihazın adresleri ve birimi başkadır.
    old: bool,
    password: String,
    channel: String,
    watts: f64,
    /// Sunucunun sorusu ve onu kaç kez yanıtladığımız.
    ask: Option<(String, String)>,
    count: u32,
}

/// Bir ölçüm kanalı: adı, gücü (W), sayacı (Wh).
type Meter = (String, f64, Option<f64>);

fn hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `realm="…"` gibi başlık alanı.
fn field(header: &str, name: &str) -> Option<String> {
    header.split(',').find_map(|p| {
        let (k, v) = p.trim().trim_start_matches("Digest").trim().split_once('=')?;
        (k.trim() == name).then(|| v.trim().trim_matches('"').to_owned())
    })
}

/// İkinci kuşak ve sonrası: her bileşen kendi adıyla.
fn new_meters(j: &Value) -> Vec<Meter> {
    let mut out = vec![];
    for (key, v) in j.as_object().into_iter().flatten() {
        let Some((kind, id)) = key.split_once(':') else { continue };
        let (watts, energy) = match kind {
            "em" => (&v["total_act_power"], &j[format!("emdata:{id}")]["total_act"]),
            "em1" => (&v["act_power"], &j[format!("em1data:{id}")]["total_act_energy"]),
            _ => (&v["apower"], &v["aenergy"]["total"]),
        };
        if let Some(w) = watts.as_f64() {
            out.push((key.clone(), w, energy.as_f64()));
        }
    }
    // Üç fazın toplamı, tek fazdan ve rölelerden önce.
    let rank = |k: &str| ["em:", "pm1:", "switch:", "em1:"].iter().position(|p| k.starts_with(p)).unwrap_or(9);
    out.sort_by(|a, b| (rank(&a.0), &a.0).cmp(&(rank(&b.0), &b.0)));
    out
}

/// Birinci kuşak: rölelerin sayacı watt-dakika, üç fazlı ölçerinki watt-saattir.
fn old_meters(j: &Value) -> Vec<Meter> {
    let list = |key: &str, name: &str, unit: f64| -> Vec<Meter> {
        let rows = j[key].as_array().cloned().unwrap_or_default();
        rows.iter().enumerate().filter_map(|(i, m)| Some((format!("{name}:{i}"), m["power"].as_f64()?, m["total"].as_f64().map(|t| t / unit)))).collect()
    };
    let phases = list("emeters", "emeter", 1.0);
    let mut out = vec![];
    if phases.len() > 1 {
        out.push(("emeter:all".into(), phases.iter().map(|m| m.1).sum(), phases.iter().map(|m| m.2).sum()));
    }
    out.extend(phases);
    out.extend(list("meters", "meter", 60.0));
    out
}

impl Shelly {
    pub fn open(source: &Source, password: &str) -> Result<Self> {
        let web = Web::new(source.base(source.port())?).brief();
        let j = web.get("/shelly")?.ok()?.json();
        let old = j["gen"].is_null();
        if old && j["type"].as_str().is_none() || !old && j["id"].as_str().is_none() {
            return Err(Error::new(Fault::Refused, "Shelly?"));
        }
        Ok(Self { web, old, password: password.into(), channel: source.device.trim().into(), watts: source.watts, ask: None, count: 0 })
    }

    /// İkinci kuşağın girişi: parola ağa çıkmaz, özeti çıkar (RFC 7616, SHA-256).
    fn proof(&mut self, path: &str) -> Option<String> {
        let (realm, nonce) = self.ask.clone()?;
        self.count += 1;
        let (nc, own) = (format!("{:08x}", self.count), hex(&format!("{nonce}{}{}", self.count, self.password))[..16].to_owned());
        let ha1 = hex(&format!("admin:{realm}:{}", self.password));
        let ha2 = hex(&format!("GET:{path}"));
        let response = hex(&format!("{ha1}:{nonce}:{nc}:{own}:auth:{ha2}"));
        Some(format!(
            r#"Digest username="admin", realm="{realm}", nonce="{nonce}", uri="{path}", algorithm=SHA-256, qop=auth, nc={nc}, cnonce="{own}", response="{response}""#
        ))
    }

    fn send(&mut self, path: &str) -> Result<Answer> {
        let proof = if self.old && !self.password.is_empty() {
            use base64::{Engine, engine::general_purpose::STANDARD};
            Some(format!("Basic {}", STANDARD.encode(format!("admin:{}", self.password))))
        } else {
            self.proof(path)
        };
        let headers: Vec<(&str, &[u8])> = proof.iter().map(|p| ("Authorization", p.as_bytes())).collect();
        self.web.ask("GET", path, &headers, &[])
    }

    fn status(&mut self) -> Result<Vec<Meter>> {
        let path = if self.old { "/status" } else { "/rpc/Shelly.GetStatus" };
        let mut a = self.send(path)?;
        if a.status == 401 && !self.old && !self.password.is_empty() {
            // İlk soru veya süresi dolan soru; yenisiyle bir kez daha.
            let asked = a.challenge.as_deref().and_then(|h| Some((field(h, "realm")?, field(h, "nonce")?)));
            self.ask = Some(asked.ok_or_else(|| Error::new(Fault::Auth, "Shelly"))?);
            self.count = 0;
            a = self.send(path)?;
        }
        let j = a.ok()?.json();
        Ok(if self.old { old_meters(&j) } else { new_meters(&j) })
    }
}

impl Watch for Shelly {
    fn read(&mut self) -> Result<Reading> {
        let list = self.status()?;
        let own = if self.channel.is_empty() { list.first() } else { list.iter().find(|m| m.0 == self.channel) };
        let (_, watts, energy) = own.ok_or_else(|| Error::new(Fault::Missing, if self.channel.is_empty() { "W" } else { &self.channel }))?;
        let state = if self.watts <= 0.0 {
            State::Unknown
        } else if watts.abs() >= self.watts {
            State::Running
        } else {
            State::Idle
        };
        Ok(Reading { state, watts: Some(watts.abs()), energy: *energy, ..Reading::default() })
    }

    fn devices(&mut self) -> Result<Vec<Device>> {
        // Üç fazın toplamı başta gelir ve seçilmezse o okunur; kullanıcıya sormaya gerek yoktur.
        let list = self.status()?;
        Ok(list.into_iter().map(|m| Device { id: m.0.clone(), name: format!("{} ({:.0} W)", m.0, m.1.abs()) }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn meters_of_both_generations() {
        let j = json!({ "switch:0": { "output": true, "apower": 812.4, "aenergy": { "total": 1234.5 } }, "em:0": { "total_act_power": 5200.0 }, "emdata:0": { "total_act": 99000.0 }, "sys": { "mac": "x" }, "wifi": {} });
        assert_eq!(new_meters(&j), [("em:0".into(), 5200.0, Some(99000.0)), ("switch:0".into(), 812.4, Some(1234.5))]);
        let j = json!({ "meters": [{ "power": 60.0, "total": 600 }] });
        assert_eq!(old_meters(&j), [("meter:0".into(), 60.0, Some(10.0))]);
        let j = json!({ "emeters": [{ "power": 100.0, "total": 10.0 }, { "power": 200.0, "total": 20.0 }, { "power": 300.0, "total": 30.0 }] });
        assert_eq!(old_meters(&j)[0], ("emeter:all".into(), 600.0, Some(60.0)));
    }

    #[test]
    fn challenge_fields() {
        let h = r#"Digest qop="auth", realm="shellypro3em-1", nonce="60dc2f", algorithm=SHA-256"#;
        assert_eq!((field(h, "realm").unwrap(), field(h, "nonce").unwrap()), ("shellypro3em-1".into(), "60dc2f".into()));
    }
}
