//! Tekrar eden plaka: aynı yerleşimi birden çok kez kesmek program ve ayar sayısını azaltır.
use std::collections::HashMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::{Job, Layout, Part, Placement, Sheet, SolveOptions, Stock, Terms, better, check};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    Off,
    /// Plaka sayısı artmadan farklı yerleşim sayısı azaltılır.
    Auto,
    /// Üst üste kesilen kat sayısı: her yerleşim bu kadar kez kesilir, artan adetler ayrı plakaya gider.
    Times(u32),
}

/// Birbirinin aynısı olan plakalar; her kümenin ilk elemanı listede önce gelendir.
pub fn programs(layout: &Layout) -> Vec<Vec<usize>> {
    type Mark = (String, i64, i64, i64, bool);
    let mut on: HashMap<&str, Vec<Mark>> = HashMap::new();
    let whole = |v: f64| (v * 1e4).round() as i64;
    for p in &layout.placements {
        let t = &p.transform;
        let turn = whole(t.rotation_radians.to_degrees().rem_euclid(360.0)) % 3_600_000;
        on.entry(&p.sheet_id).or_default().push((p.part_id.clone(), whole(t.translation[0]), whole(t.translation[1]), turn, t.mirrored));
    }
    let mut out: Vec<Vec<usize>> = vec![];
    let mut seen: HashMap<(&str, Vec<Mark>), usize> = HashMap::new();
    for (i, s) in layout.sheets.iter().enumerate() {
        let mut marks = on.remove(s.id.as_str()).unwrap_or_default();
        marks.sort_unstable();
        let k = *seen.entry((&s.stock_id, marks)).or_insert_with(|| {
            out.push(vec![]);
            out.len() - 1
        });
        out[k].push(i);
    }
    out
}

type Run<'a> = dyn FnMut(&Job, &Terms, SolveOptions, &mut dyn FnMut(Layout)) -> Result<()> + 'a;

/// Yerleşimi `n` kez yineler.
fn copied(l: &Layout, n: u32) -> Layout {
    let mut count: HashMap<&str, u32> = HashMap::new();
    l.placements.iter().for_each(|p| *count.entry(&p.part_id).or_default() += 1);
    let mut out = Layout { version: 1, units: l.units, sheets: vec![], placements: vec![] };
    for s in &l.sheets {
        for k in 0..n {
            let id = format!("s{}", out.sheets.len() + 1);
            for p in l.placements.iter().filter(|p| p.sheet_id == s.id) {
                out.placements.push(Placement { copy_index: p.copy_index + k * count[p.part_id.as_str()], sheet_id: id.clone(), ..p.clone() });
            }
            out.sheets.push(Sheet { id, stock_id: s.stock_id.clone() });
        }
    }
    out
}

fn joined(a: &Layout, b: Layout) -> Layout {
    let mut out = a.clone();
    let mut count: HashMap<String, u32> = HashMap::new();
    a.placements.iter().for_each(|p| *count.entry(p.part_id.clone()).or_default() += 1);
    let names: HashMap<String, String> = b.sheets.iter().enumerate().map(|(i, s)| (s.id.clone(), format!("s{}", a.sheets.len() + i + 1))).collect();
    out.sheets.extend(b.sheets.into_iter().map(|s| Sheet { id: names[&s.id].clone(), ..s }));
    for p in b.placements {
        let copy_index = p.copy_index + count.get(&p.part_id).copied().unwrap_or(0);
        out.placements.push(Placement { copy_index, sheet_id: names[&p.sheet_id].clone(), ..p });
    }
    out
}

/// Adetlerin `n`'e bölünen kısmı `n` kez kesilir, kalanı normal yerleşir.
fn stacked(run: &mut Run, job: &Job, terms: &Terms, options: SolveOptions, n: u32, found: &mut dyn FnMut(Layout)) -> Result<()> {
    let parts: Vec<Part> = job.parts.iter().map(|p| Part { quantity: p.quantity / n, ..p.clone() }).filter(|p| p.quantity > 0).collect();
    let stocks: Vec<Stock> = job.stocks.iter().map(|s| Stock { count: s.count.map(|c| c / n), ..s.clone() }).filter(|s| s.count != Some(0)).collect();
    let mut whole = Layout { version: 1, units: job.units, sheets: vec![], placements: vec![] };
    let area = |parts: &[Part]| parts.iter().map(|p| crate::stage::area(&p.geometry) * f64::from(p.quantity)).sum::<f64>();
    let rest: Vec<Part> = job.parts.iter().map(|p| Part { quantity: p.quantity % n, ..p.clone() }).filter(|p| p.quantity > 0).collect();
    let share = area(&parts) / (area(&parts) + area(&rest)).max(1e-9);
    if !parts.is_empty() && !stocks.is_empty() {
        let own = Job { parts, stocks, ..job.clone() };
        let mut best = None;
        run(&own, terms, SolveOptions { seconds: options.seconds * share.clamp(0.3, 1.0), ..options }, &mut |l| {
            if let Ok(m) = check(&own, terms, &l)
                && best.as_ref().is_none_or(|b| better(&m, b))
            {
                best = Some(m);
                whole = copied(&l, n);
                found(whole.clone());
            }
        })?;
    }
    // Katlara bölünemeyen adetler, bir de stok yüzünden açıkta kalanlar.
    let done = |id: &str| whole.placements.iter().filter(|p| p.part_id == id).count() as u32;
    let parts: Vec<Part> = job.parts.iter().map(|p| Part { quantity: p.quantity - done(&p.id), ..p.clone() }).filter(|p| p.quantity > 0).collect();
    let used = |id: &str| whole.sheets.iter().filter(|s| s.stock_id == id).count() as u32;
    let stocks: Vec<Stock> =
        job.stocks.iter().map(|s| Stock { count: s.count.map(|c| c.saturating_sub(used(&s.id))), ..s.clone() }).filter(|s| s.count != Some(0)).collect();
    if parts.is_empty() || stocks.is_empty() {
        return Ok(());
    }
    let own = Job { parts, stocks, ..job.clone() };
    run(&own, terms, SolveOptions { seconds: (options.seconds * (1.0 - share)).max(1.0), ..options }, &mut |l| found(joined(&whole, l)))
}

pub fn solve(run: &mut Run, job: &Job, terms: &Terms, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
    let own = Terms { repeat: Repeat::Off, ..terms.clone() };
    match terms.repeat {
        Repeat::Times(n) if n > 1 && terms.open.is_empty() => stacked(run, job, &own, options, n, found),
        Repeat::Auto if terms.open.is_empty() => {
            let mut sheets = 0;
            let mut best = None;
            run(job, &own, SolveOptions { seconds: options.seconds * 0.4, ..options }, &mut |l| {
                if let Ok(m) = check(job, terms, &l)
                    && best.as_ref().is_none_or(|b| better(&m, b))
                {
                    sheets = l.sheets.len() as u32;
                    best = Some(m);
                    found(l);
                }
            })?;
            // Bütün plakalar aynı olabilir mi? Olmazsa yarısı, üçte biri…
            let mut tries: Vec<u32> = (1..=4).map(|d| sheets / d).chain([sheets.saturating_sub(1)]).filter(|n| *n > 1).collect();
            tries.sort_unstable_by(|a, b| b.cmp(a));
            tries.dedup();
            let seconds = options.seconds * 0.6 / tries.len().max(1) as f64;
            for n in tries {
                // Bir denemenin hatası, bulunmuş sonucu düşürmez.
                stacked(run, job, &own, SolveOptions { seconds: seconds.max(0.5), ..options }, n, found).ok();
            }
            Ok(())
        }
        _ => run(job, &own, options, found),
    }
}
