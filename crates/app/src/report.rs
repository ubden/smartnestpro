//! Kesim kayıtlarından çıkanlar: makine başına çalışma, duruş ve bozulma; ve ölçülen süreden
//! önerilen düzeltme katsayısı.
use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, ensure};
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::{
    board::Board,
    floor::{self, Run},
    machines,
    messages::{Code, fail},
    settings::{Db, Settings},
    shop::{self, ProgramDoc},
};

const DAY: i64 = 86_400;
/// Katsayı en az bu kadar ölçümden önerilir, en çok bu kadarına bakılır.
const LEAST: usize = 3;
const MOST: usize = 20;

/// Bir makinenin dönem toplamları.
#[derive(Default)]
struct Sum {
    runs: usize,
    counted: usize,
    /// Ölçülen kesimlerin çalışma süresi; tahmini olanların süresi ve tahmini.
    work: f64,
    known: f64,
    estimated: f64,
    parts: u32,
    scrap: u32,
    stops: BTreeMap<String, (usize, i64)>,
}

/// Atölyenin son `days` günü.
pub fn of(db: &Db, days: i64, t: i64) -> Result<Value> {
    ensure!((1..=3650).contains(&days), fail(Code::BadNumber, &[&days]));
    let sql = db.sql();
    let (offset, shift) = (floor::offset(sql)?, db.get::<Board>("board").shift);
    let from = ((t + offset).div_euclid(DAY) - days + 1) * DAY - offset;
    let mut sums: BTreeMap<i64, Sum> = BTreeMap::new();
    let docs = docs(sql, from)?;
    let mut stops: HashMap<i64, Vec<(String, i64)>> = HashMap::new();
    let list = "SELECT s.run, s.reason, s.ended - s.started FROM stop s JOIN sheet_run r ON r.id = s.run WHERE r.state = 'done' AND r.ended >= ?1";
    for (run, reason, seconds) in shop::rows(sql, list, [from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        stops.entry(run).or_default().push((reason, seconds));
    }
    let bad: HashMap<i64, u32> =
        shop::rows(sql, "SELECT program, sum(quantity) FROM scrap GROUP BY program", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    for r in floor::runs(sql, "WHERE r.state = 'done' AND r.ended >= ?1", [from])? {
        let s = sums.entry(r.machine).or_default();
        s.runs += 1;
        if let Some(d) = docs.get(&r.program) {
            s.parts += d.parts.iter().map(|p| p.quantity).sum::<u32>();
            s.scrap += bad.get(&r.program).copied().unwrap_or(0);
        }
        if r.counted {
            let work = r.work(t) as f64;
            s.counted += 1;
            s.work += work;
            if r.estimated > 0.0 {
                s.known += work;
                s.estimated += r.estimated;
            }
            for (reason, seconds) in stops.remove(&r.id).unwrap_or_default() {
                let x = s.stops.entry(reason).or_default();
                *x = (x.0 + 1, x.1 + seconds);
            }
        }
    }
    let mut reasons: BTreeMap<String, (usize, i64)> = BTreeMap::new();
    let mut rows = vec![];
    let names: Vec<_> = machines::all(db)?;
    for (id, s) in &sums {
        for (reason, x) in &s.stops {
            let all = reasons.entry(reason.clone()).or_default();
            *all = (all.0 + x.0, all.1 + x.1);
        }
        let m = names.iter().find(|m| m.id == *id);
        // Kayıt tutulmaya başlanmadan önceki günler "makine boş durdu" sayılmaz.
        let first: i64 = sql.query_row("SELECT min(started) FROM sheet_run WHERE machine = ?1", [id], |r| r.get(0))?;
        let first = (first + offset).div_euclid(DAY) * DAY;
        let planned = shift.as_ref().map(|x| x.within((from + offset).max(first), t + offset)).filter(|p| *p > 0.0);
        let good = f64::from(s.parts - s.scrap.min(s.parts)) / f64::from(s.parts.max(1));
        let oee = planned.filter(|_| s.known > 0.0 && s.parts > 0).map(|p| {
            let (available, pace) = ((s.work / p).min(1.0), (s.estimated / s.known).min(1.0));
            json!({ "available": available, "pace": pace, "good": good, "total": available * pace * good })
        });
        rows.push(json!({
            "id": id, "name": m.map(|m| &m.name), "kind": m.map(|m| &m.kind), "runs": s.runs, "counted": s.counted, "work": s.work,
            "stopped": s.stops.values().map(|x| x.1).sum::<i64>(), "stop": s.stops.iter().max_by_key(|x| x.1.1).map(|x| x.0),
            "ratio": (s.estimated > 0.0 && s.known > 0.0).then_some(s.known / s.estimated), "parts": s.parts, "scrap": s.scrap, "planned": planned, "oee": oee,
        }));
    }
    let mut reasons: Vec<_> = reasons.into_iter().collect();
    reasons.sort_by_key(|(_, x)| -x.1);
    let spoiled = "SELECT s.reason, sum(s.quantity) FROM scrap s JOIN sheet_run r ON r.program = s.program WHERE r.state = 'done' AND r.ended >= ?1 GROUP BY s.reason ORDER BY 2 DESC";
    let spoiled = shop::rows(sql, spoiled, [from], |r| Ok(json!({ "reason": r.get::<_, String>(0)?, "quantity": r.get::<_, i64>(1)? })))?;
    Ok(json!({
        "days": days, "shift": shift.is_some(), "machines": rows, "scraps": spoiled, "learn": advice(db, t)?,
        "stops": reasons.into_iter().map(|(reason, (count, seconds))| json!({ "reason": reason, "count": count, "seconds": seconds })).collect::<Vec<_>>(),
    }))
}

/// Bu tarihten sonra biten kesimlerin program bilgileri.
fn docs(sql: &Connection, from: i64) -> Result<HashMap<i64, ProgramDoc>> {
    let list = shop::pick(sql, "WHERE id IN (SELECT program FROM sheet_run WHERE state = 'done' AND ended >= ?1)", [from])?;
    Ok(list.into_iter().map(|p| (p.id, p.doc)).collect())
}

/// Makine, malzeme ve mikron olarak kalınlık.
type Alike = (i64, String, i64);

/// Aynı makinede aynı malzeme ve kalınlıkta ölçülen sürenin hesaplanana oranı.
fn advice(db: &Db, t: i64) -> Result<Vec<Value>> {
    let sql = db.sql();
    let from = t - 365 * DAY;
    let docs = docs(sql, from)?;
    let mut groups: BTreeMap<Alike, Vec<(Run, &ProgramDoc)>> = BTreeMap::new();
    for r in floor::runs(sql, "WHERE r.state = 'done' AND r.counted AND r.raw > 0 AND r.ended >= ?1 ORDER BY r.ended DESC", [from])? {
        let Some(d) = docs.get(&r.program) else { continue };
        let own = groups.entry((r.machine, d.material.trim().to_lowercase(), (d.thickness * 1000.0).round() as i64)).or_default();
        if own.len() < MOST {
            own.push((r, d));
        }
    }
    let mut out = vec![];
    for ((machine, ..), list) in groups {
        let Ok(m) = machines::get(db, machine) else { continue };
        let doc = list[0].1;
        let now = m.process.pace(&doc.material, doc.thickness).factor;
        let pairs: Vec<_> = list.iter().map(|(r, _)| (r.work(t) as f64, r.raw)).collect();
        let Some((factor, count)) = factor(&pairs) else { continue };
        if (factor / now - 1.0).abs() >= 0.03 {
            out.push(json!({ "machine": machine, "name": m.name, "kind": m.kind, "material": doc.material, "thickness": doc.thickness, "runs": count, "now": now, "factor": factor }));
        }
    }
    Ok(out)
}

/// Ölçülen ÷ hesaplanan. Ortancadan çok sapan ölçüm (unutulmuş "bitti" gibi) sayılmaz.
fn factor(pairs: &[(f64, f64)]) -> Option<(f64, usize)> {
    let ratio = |p: &(f64, f64)| p.0 / p.1;
    let mut all: Vec<f64> = pairs.iter().map(ratio).collect();
    all.sort_by(f64::total_cmp);
    let middle = *all.get(all.len() / 2)?;
    let good: Vec<_> = pairs.iter().filter(|p| (0.5..=2.0).contains(&(ratio(p) / middle))).collect();
    let (work, raw) = good.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    let f = (work / raw * 100.0).round() / 100.0;
    (good.len() >= LEAST && (0.05..=20.0).contains(&f)).then_some((f, good.len()))
}

/// Önerilen katsayıyı makinenin kesim tablosuna yazar.
pub fn learn(db: &Db, machine: i64, material: &str, thickness: f64, factor: f64) -> Result<()> {
    ensure!((0.05..=20.0).contains(&factor), fail(Code::BadNumber, &[&factor]));
    if machine == machines::active(db) {
        let mut s: Settings = db.get("settings");
        s.process.learn(material, thickness, factor);
        return db.set("settings", &s);
    }
    machines::change(db, machine, |m| m.process.learn(material, thickness, factor))
}

#[cfg(test)]
mod tests {
    use super::factor;

    #[test]
    fn katsayi_uc_ustunu_saymaz() {
        // Dördüncü kesimde "bitti" ertesi gün denmiş.
        assert_eq!(factor(&[(130.0, 100.0), (260.0, 200.0), (125.0, 100.0), (50_000.0, 100.0)]), Some((1.29, 3)));
        assert_eq!(factor(&[(130.0, 100.0), (260.0, 200.0)]), None);
        assert_eq!(factor(&[]), None);
    }
}
