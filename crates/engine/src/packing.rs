//! PackingSolver ile giyotin arama. Ayrı bir programdır (`vendor/packingsolver`); iş ve sonuçlar
//! standart girdi ve çıktıdan satır satır geçer.
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    Job, Layout, Placement, Sheet, SolveOptions, Terms,
    saw::{First, Kind, kinds},
};

/// Bu işi anlayabilir mi? Grup, dolgu ve sabit parça kurallarını kendi aramamız çözer.
pub fn supports(job: &Job, terms: &Terms) -> bool {
    terms.saw.is_some() && terms.groups.is_empty() && terms.fillers.is_empty() && terms.open.is_empty() && job.stocks.iter().all(|s| s.outline.is_empty())
}

/// Çözücü tam sayılarla çalışır: ölçüler binde bir milimetrede yuvarlanıp ortak bölene bölünür.
/// Parça yukarı, plaka aşağı yuvarlanır.
struct Unit(i64);

impl Unit {
    fn up(v: f64) -> i64 {
        (v * 1000.0 - 1e-3).ceil() as i64
    }
    fn down(v: f64) -> i64 {
        (v * 1000.0 + 1e-3).floor() as i64
    }
    fn mm(&self, v: i64) -> f64 {
        (v * self.0) as f64 / 1000.0
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

struct Bin {
    /// İş içindeki sırası ve kullanılabilir alanın köşesi.
    stock: usize,
    low: [f64; 2],
}

fn instance(job: &Job, terms: &Terms, kinds: &[Kind]) -> Result<(Value, Unit, Vec<Bin>)> {
    let saw = terms.saw.context("testere kuralı yok")?;
    let kerf = Unit::up(job.clearance);
    let gap = terms.defect_gap(job);
    let total: u32 = kinds.iter().map(|k| k.count).sum();
    let mut bins = vec![];
    let mut raw = vec![];
    for (i, s) in job.stocks.iter().enumerate().filter(|(_, s)| s.count != Some(0)) {
        let (m, e) = (s.margins, job.edge_clearance);
        let low = [m.left + e, m.bottom + e];
        let size = [Unit::down(s.width - m.right - e - low[0]), Unit::down(s.height - m.top - e - low[1])];
        if size[0] <= 0 || size[1] <= 0 {
            continue;
        }
        let mut defects = vec![];
        for d in &s.defects {
            let b = d.outer.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
            let from = [0, 1].map(|k| Unit::down(b[k] - gap - low[k]).clamp(0, size[k]));
            let to = [0, 1].map(|k| Unit::up(b[k + 2] + gap - low[k]).clamp(0, size[k]));
            if to[0] > from[0] && to[1] > from[1] {
                defects.push([from[0], from[1], to[0], to[1]]);
            }
        }
        bins.push(Bin { stock: i, low });
        raw.push((size, defects, s.width * s.height * terms.price(&s.id), s.count.unwrap_or(total).min(total)));
    }
    ensure!(!bins.is_empty(), "uygun plaka yok");
    let mut unit = kerf;
    raw.iter().for_each(|b| unit = gcd(gcd(unit, b.0[0]), b.0[1]));
    let sizes: Vec<_> = kinds.iter().map(|k| k.ways.first().map(|w| [Unit::up(w.0[0]), Unit::up(w.0[1])])).collect();
    sizes.iter().flatten().for_each(|s| unit = gcd(gcd(unit, s[0]), s[1]));
    // Kusur kutuları ve en küçük şerit ortak böleni küçültmesin; dışa doğru yuvarlanırlar.
    let u = unit.max(1);
    let area: f64 = kinds.iter().map(|k| k.ways.first().map_or(0.0, |w| w.0[0] * w.0[1]) * f64::from(k.count)).sum();
    let room: f64 = raw.iter().map(|b| b.0[0] as f64 * b.0[1] as f64 / 1e6 * f64::from(b.3)).sum();
    // Malzeme açıkça yetmiyorsa "en çok değer" sorusu sorulur; yetiyorsa hepsini en az plakaya.
    let short = area > room * 0.98;
    let mean = raw.iter().map(|b| b.2).sum::<f64>() / raw.len() as f64;
    let item = |k: &Kind, s: &[i64; 2]| {
        let mut v = json!({ "width": s[0] / u, "height": s[1] / u, "oriented": k.ways.len() < 2, "copies": k.count });
        if short {
            v["profit"] = json!(k.worth());
        }
        v
    };
    let mut items: Vec<Value> = kinds.iter().zip(&sizes).filter_map(|(k, s)| Some(item(k, s.as_ref()?))).collect();
    ensure!(items.len() == kinds.len(), "bir parçanın açısı giyotine uygun değil");
    if !terms.stacks.is_empty() {
        // Yığın içindeki sıra, listedeki sıradır.
        let last = terms.stacks.values().map(|s| s.0).max().unwrap_or(0);
        for (i, k) in kinds.iter().enumerate() {
            items[i]["stack_id"] = json!(terms.stacks.get(&k.id).map_or(last + 1 + i as u32, |s| s.0));
        }
    }
    let bin_types: Vec<Value> = raw
        .iter()
        .map(|(size, defects, cost, copies)| {
            json!({
                "width": size[0] / u, "height": size[1] / u, "copies": copies, "cost": (cost / mean * 1e4).max(1.0).round(),
                "defects": defects.iter().map(|d| json!({
                    "x": d[0] / u, "y": d[1] / u, "width": (d[2] + u - 1) / u - d[0] / u, "height": (d[3] + u - 1) / u - d[1] / u,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let objective = match (short, bin_types.len()) {
        (true, _) => "knapsack",
        (_, 1) => "bin-packing-with-leftovers",
        _ => "variable-sized-bin-packing",
    };
    let value = json!({
        "objective": objective,
        "number_of_stages": if saw.stages == 0 { json!("unlimited") } else { json!(saw.stages) },
        "cut_type": "non-exact",
        "first_stage_orientation": match saw.first { First::Any => "any", First::Length => "horizontal", First::Width => "vertical" },
        "minimum_distance_1_cuts": (Unit::up(saw.strip) + u - 1) / u,
        "cut_through_defects": true,
        "cut_thickness": kerf / u,
        "bin_types": bin_types,
        "item_types": items,
    });
    Ok((value, Unit(u), bins))
}

#[derive(Deserialize)]
struct Line {
    found: Option<String>,
    #[serde(default)]
    bins: Vec<usize>,
    #[serde(default)]
    done: bool,
    error: Option<String>,
}

fn read(job: &Job, kinds: &[Kind], unit: &Unit, bins: &[Bin], csv: &str, types: &[usize]) -> Result<Layout> {
    let mut layout = Layout { version: 1, units: job.units, sheets: vec![], placements: vec![] };
    let mut copies = vec![0u32; kinds.len()];
    // (tekrar, parçalar: tür, yön, köşe)
    type Placed = (usize, usize, [f64; 2]);
    let mut plates: Vec<(u32, Vec<Placed>)> = types.iter().map(|_| (1, vec![])).collect();
    let rows: Vec<Vec<i64>> = csv.lines().skip(1).map(|r| r.split(',').map(|v| v.parse().unwrap_or(-1)).collect()).collect();
    // Bölünen panelin satırında da parça numarası yazabilir; parça yalnız bölünmeyen yapraktır.
    let split: std::collections::HashSet<i64> = rows.iter().filter_map(|r| r.get(9).copied()).collect();
    for f in &rows {
        let [plate, times, node, x, y, w, _, kind, _, _] = f[..] else { bail!("sertifika satırı bozuk") };
        let own = plates.get_mut(plate as usize).context("sertifikada bilinmeyen plaka")?;
        own.0 = times as u32;
        if kind < 0 || split.contains(&node) {
            continue;
        }
        let k = kinds.get(kind as usize).context("sertifikada bilinmeyen parça")?;
        let way = usize::from(k.ways.len() > 1 && Unit::up(k.ways[0].0[0]) != w * unit.0);
        own.1.push((kind as usize, way, [unit.mm(x), unit.mm(y)]));
    }
    for (plate, kind) in plates.into_iter().zip(types) {
        let bin = bins.get(*kind).context("sertifikada bilinmeyen plaka türü")?;
        for _ in 0..plate.0 {
            let id = format!("s{}", layout.sheets.len() + 1);
            for (i, way, low) in &plate.1 {
                let transform = kinds[*i].place(*way, [low[0] + bin.low[0], low[1] + bin.low[1]]);
                layout.placements.push(Placement { part_id: kinds[*i].id.clone(), copy_index: copies[*i], sheet_id: id.clone(), transform });
                copies[*i] += 1;
            }
            layout.sheets.push(Sheet { id, stock_id: job.stocks[bin.stock].id.clone() });
        }
    }
    Ok(layout)
}

pub fn solve(exe: &Path, job: &Job, terms: &Terms, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
    let kinds = kinds(job, terms);
    let (instance, unit, bins) = instance(job, terms, &kinds)?;
    let mode = if options.repeatable { "not-anytime-sequential" } else { "anytime" };
    let mut request = json!({ "instance": instance, "seconds": options.seconds, "mode": mode }).to_string();
    request.push('\n');
    let mut c = Command::new(exe);
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_4000); // CREATE_NO_WINDOW, düşük öncelik: bütün çekirdekleri kullanır
    }
    let mut child = c.spawn().context("giyotin çözücüsü başlatılamadı")?;
    // Girdi açık kaldıkça çözücü çalışır; bu süreç ölürse kapanır ve çözücü de çıkar.
    let mut input = child.stdin.take().context("süreç girdisi yok")?;
    input.write_all(request.as_bytes()).and_then(|()| input.flush())?;
    let out = child.stdout.take().context("süreç çıktısı yok")?;
    let mut end = Err(anyhow::anyhow!("giyotin çözücüsü beklenmedik biçimde kapandı"));
    for line in BufReader::new(out).lines().map_while(Result::ok) {
        let Ok(line) = serde_json::from_str::<Line>(&line) else { continue };
        if let Some(csv) = &line.found {
            found(read(job, &kinds, &unit, &bins, csv, &line.bins)?);
        }
        if line.done {
            end = Ok(());
        }
        if let Some(e) = line.error {
            end = Err(anyhow::anyhow!("giyotin çözücüsü: {e}"));
        }
    }
    drop(input);
    child.wait().ok();
    end
}
