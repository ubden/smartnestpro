//! Kesim tablolarını başka programlardan alma: SheetCam `.tools`, Fusion `.json` ve
//! QtPlasmaC malzeme dosyası. Alan eşlemesi LinuxCNC'nin `qtplasmac-materials.py`
//! dosyasından (GPL-2.0-veya-sonrası); bütün değerler mm ve saniyeye çevrilir.
use std::collections::BTreeMap;

use anyhow::{Context as _, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Tablonun bir satırı.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub number: u32,
    pub name: String,
    /// Adından okunabildiyse (mm).
    pub thickness: f64,
    pub kerf: f64,
    /// mm/dk
    pub speed: f64,
    pub pierce: f64,
    pub pierce_height: f64,
    pub cut_height: f64,
    pub amps: f64,
    pub volts: f64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Table {
    pub rows: Vec<Row>,
    /// Dosyanın değerleri inç miydi?
    pub inch: bool,
    pub source: &'static str,
}

pub fn import(data: &[u8]) -> anyhow::Result<Table> {
    let text = String::from_utf8_lossy(data);
    let text = text.trim_start_matches('\u{feff}');
    let mut t = if text.trim_start().starts_with('{') {
        fusion(text)?
    } else if text.contains("[MATERIAL_NUMBER_") {
        qtplasmac(text)
    } else if text.contains("[Tool") {
        sheetcam(text)
    } else {
        bail!("bilinmeyen kesim tablosu")
    };
    let fine = |v: f64| if v.is_finite() && v > 0.0 { v } else { 0.0 };
    for r in &mut t.rows {
        for v in [&mut r.kerf, &mut r.speed, &mut r.pierce, &mut r.pierce_height, &mut r.cut_height, &mut r.amps, &mut r.volts, &mut r.thickness] {
            *v = fine(*v);
        }
        if r.thickness == 0.0 {
            r.thickness = thickness(&r.name).unwrap_or(0.0);
        }
    }
    t.rows.retain(|r| r.speed > 0.0);
    if t.rows.is_empty() {
        bail!("tabloda kesim hızı olan satır yok");
    }
    Ok(t)
}

/// `[başlık]` ve `ad = değer` satırları.
fn sections(text: &str) -> Vec<(String, BTreeMap<String, String>)> {
    let mut out: Vec<(String, BTreeMap<String, String>)> = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push((name.to_string(), BTreeMap::new()));
        } else if let (Some((k, v)), Some(last)) = (line.split_once('='), out.last_mut()) {
            last.1.insert(k.trim().replace('\\', "").to_lowercase(), v.trim().to_string());
        }
    }
    out
}

fn number(m: &BTreeMap<String, String>, keys: &[&str]) -> f64 {
    keys.iter().filter_map(|k| m.get(*k)).filter_map(|v| v.replace(',', ".").parse::<f64>().ok()).find(|v| *v != 0.0).unwrap_or(0.0)
}

/// SheetCam değerleri her zaman mm tutar.
fn sheetcam(text: &str) -> Table {
    let mut rows = vec![];
    for (head, m) in sections(text) {
        // Alt bölümler (özel alanlar) takımın kendisi değildir.
        if !head.starts_with("Tool") || head.contains("Custom") || !m.values().any(|v| v.contains("PlasmaTool")) {
            continue;
        }
        rows.push(Row {
            number: number(&m, &["tool number"]) as u32,
            name: m.get("name").cloned().unwrap_or_default(),
            thickness: number(&m, &["material thickness"]),
            kerf: number(&m, &["kerf width"]),
            speed: number(&m, &["feed rate"]),
            pierce: number(&m, &["pierce delay"]),
            pierce_height: number(&m, &["pierce height"]),
            cut_height: number(&m, &["cut height"]),
            amps: number(&m, &["cut current", "preset current"]),
            volts: number(&m, &["cut voltage", "preset volts"]),
        });
    }
    Table { rows, inch: false, source: "SheetCam" }
}

/// QtPlasmaC dosyası makinenin birimindedir ve birimi yazmaz: kesme yüksekliği inçte 0,5'ten
/// küçük, mm'de büyüktür.
fn qtplasmac(text: &str) -> Table {
    let list: Vec<_> = sections(text).into_iter().filter_map(|(h, m)| Some((h.strip_prefix("MATERIAL_NUMBER_")?.parse::<u32>().ok()?, m))).collect();
    let mut heights: Vec<f64> = list.iter().map(|(_, m)| number(m, &["cut_height"])).filter(|v| *v > 0.0).collect();
    heights.sort_by(f64::total_cmp);
    let inch = heights.get(heights.len() / 2).is_some_and(|h| *h < 0.5);
    let k = if inch { 25.4 } else { 1.0 };
    let row = |(n, m): &(u32, BTreeMap<String, String>)| Row {
        number: *n,
        name: m.get("name").cloned().unwrap_or_default(),
        thickness: number(m, &["thickness"]) * k,
        kerf: number(m, &["kerf_width"]) * k,
        speed: number(m, &["cut_speed"]) * k,
        pierce: number(m, &["pierce_delay"]),
        pierce_height: number(m, &["pierce_height"]) * k,
        cut_height: number(m, &["cut_height"]) * k,
        amps: number(m, &["cut_amps"]),
        volts: number(m, &["cut_volts"]),
    };
    Table { rows: list.iter().map(row).collect(), inch, source: "QtPlasmaC" }
}

fn fusion(text: &str) -> anyhow::Result<Table> {
    let all: Value = serde_json::from_str(text).context("JSON")?;
    let list = all["data"].as_array().context("data listesi yok")?;
    fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        match v {
            Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find(x, key))),
            Value::Array(a) => a.iter().find_map(|x| find(x, key)),
            _ => None,
        }
    }
    let mut inches = 0;
    let mut rows = vec![];
    for t in list {
        // Kerf'i (CW) olmayan takım kesim kafası değildir.
        let Some(kerf) = t["geometry"]["CW"].as_f64() else { continue };
        let inch = t["unit"].as_str().is_some_and(|u| u.starts_with("inch"));
        inches += usize::from(inch);
        let k = if inch { 25.4 } else { 1.0 };
        let num = |key: &str| find(t, key).and_then(Value::as_f64).unwrap_or(0.0);
        rows.push(Row {
            number: t["post-process"]["number"].as_u64().unwrap_or(0) as u32,
            name: t["description"].as_str().unwrap_or_default().to_string(),
            kerf: kerf * k,
            speed: num("v_f") * k,
            ..Row::default()
        });
    }
    Ok(Table { inch: inches * 2 > rows.len(), rows, source: "Fusion" })
}

/// Addaki "6 mm", "6mm", "1/4 in", "0.25\"" gibi kalınlık.
fn thickness(name: &str) -> Option<f64> {
    let low = name.to_lowercase().replace(',', ".");
    let units = [("mm", 1.0), ("inch", 25.4), ("in", 25.4), ("\"", 25.4)];
    let mut found: Vec<(usize, f64)> = vec![];
    for (unit, k) in units {
        for (i, _) in low.match_indices(unit) {
            let before = low[..i].trim_end();
            // Birimden sonra harf gelmemeli ("minimum" gibi sözcükler).
            if low[i + unit.len()..].starts_with(|c: char| c.is_alphabetic()) {
                continue;
            }
            let from =
                before.rfind(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '/'))).map_or(0, |p| p + before[p..].chars().next().map_or(1, char::len_utf8));
            let text = &before[from..];
            let v = match text.split_once('/') {
                Some((a, b)) => a.parse::<f64>().ok().zip(b.parse::<f64>().ok()).map(|(a, b)| a / b),
                None => text.parse().ok(),
            };
            found.extend(v.filter(|v| v.is_finite() && *v > 0.0).map(|v| (i, v * k)));
        }
    }
    found.into_iter().min_by_key(|f| f.0).map(|f| (f.1 * 1000.0).round() / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheetcam_yalniz_plazma_takimlari() {
        let t = import(
            br"[Tools]
Version=2
[Tool0]
Type=PlasmaTool
Tool\ number=3
Name=Mild Steel 6mm 45A
Kerf\ width=1.5
Pierce\ height=3.8
Pierce\ delay=0.5
Cut\ height=1.5
Feed\ rate=1650
Cut\ current=0
Preset\ current=45
Preset\ volts=126
[Tool0/Custom]
Name=yok
[Tool1]
Type=JetCutter
Name=Laser
Feed\ rate=100
",
        )
        .unwrap();
        assert_eq!((t.source, t.inch), ("SheetCam", false));
        let want = Row {
            number: 3,
            name: "Mild Steel 6mm 45A".into(),
            thickness: 6.0,
            kerf: 1.5,
            speed: 1650.0,
            pierce: 0.5,
            pierce_height: 3.8,
            cut_height: 1.5,
            amps: 45.0,
            volts: 126.0,
        };
        assert_eq!(t.rows, [want]);
    }

    #[test]
    fn qtplasmac_birimi_kesme_yuksekliginden() {
        let file = |k: f64| {
            format!(
                "#plasmac material file\n[MATERIAL_NUMBER_0]\nNAME = Default\nKERF_WIDTH = {}\nPIERCE_HEIGHT = {}\nPIERCE_DELAY = 0.2\nCUT_HEIGHT = {}\nCUT_SPEED = {}\nCUT_AMPS = 45\nCUT_VOLTS = 122\n[MATERIAL_NUMBER_12]\nNAME = 1/4 in Alum\nCUT_HEIGHT = {}\nCUT_SPEED = {}\nTHICKNESS = 0\n",
                1.2 / k,
                3.0 / k,
                1.5 / k,
                2540.0 / k,
                1.6 / k,
                3000.0 / k
            )
        };
        for (k, inch) in [(1.0, false), (25.4, true)] {
            let t = import(file(k).as_bytes()).unwrap();
            assert_eq!((t.source, t.inch, t.rows.len()), ("QtPlasmaC", inch, 2));
            let r = &t.rows[0];
            assert!((r.kerf - 1.2).abs() < 1e-9 && (r.speed - 2540.0).abs() < 1e-6 && (r.cut_height - 1.5).abs() < 1e-9);
            assert_eq!((t.rows[1].number, t.rows[1].thickness), (12, 6.35));
        }
    }

    #[test]
    fn fusion_takim_kitapligi() {
        let t = import(br#"{"data":[{"description":"3 mm Steel","unit":"inches","geometry":{"CW":0.05},"post-process":{"number":4},"start-values":{"presets":[{"v_f":100}]}},{"description":"end mill","geometry":{"DC":6}}]}"#).unwrap();
        assert_eq!((t.rows.len(), t.rows[0].number, t.rows[0].thickness, t.inch), (1, 4, 3.0, true));
        assert!((t.rows[0].kerf - 1.27).abs() < 1e-9 && (t.rows[0].speed - 2540.0).abs() < 1e-9);
    }

    #[test]
    fn bozuk_tablo_hata_verir() {
        for x in ["", "merhaba", "{", "{\"data\":[]}", "[MATERIAL_NUMBER_x]\nCUT_SPEED = 5", "[Tool0]\nType=PlasmaTool\nName=x"] {
            assert!(import(x.as_bytes()).is_err(), "{x}");
        }
    }
}
