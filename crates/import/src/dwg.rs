//! DWG okuma (R12–2018+). Nesneler DXF ile aynı yoldan ([`crate::dxf::convert`]) geçer.
use std::io::Cursor;

use acadrust::DwgReader;
use anyhow::{Context, Result, ensure};

use crate::{Raw, Warning, dxf};

pub fn read(bytes: &[u8]) -> Result<Raw> {
    ensure!(bytes.starts_with(b"AC"), "DWG değil; DXF olarak yeniden kaydet");
    let mut warnings = vec![Warning::new("dwg_beta", version(bytes))];
    let open = || DwgReader::from_stream(Cursor::new(bytes.to_vec()));
    let (doc, stats) = match open().read_with_stats() {
        Ok(r) => (r.document, r.stats),
        Err(e) => {
            warnings.push(Warning::new("recovered", e.to_string().chars().take(160).collect::<String>()));
            let r = open().recover().context("DWG okunamadı; DXF olarak yeniden kaydet")?;
            (r.document, r.stats)
        }
    };
    // DWG'de bağımsız sayım yapılamaz; okuyucunun atladığını kendi söylediği kayıtlar bildirilir.
    if stats.skipped_source_records > 0 {
        warnings.push(Warning::new("dwg_skipped", stats.skipped_source_records));
    }
    let hint = dxf::Scan { count: None, measurement: None };
    let mut raw = dxf::convert(&doc, &hint, warnings)?;
    // Hasarlı dosyadan hiçbir şey çıkmadıysa boş çizim gibi gösterilmez.
    let nothing = raw.paths.is_empty() && raw.skipped.is_empty() && raw.warnings.len() > 1;
    ensure!(!nothing, "DWG'den çizgi okunamadı; DXF olarak yeniden kaydet");
    raw.warnings.dedup();
    Ok(raw)
}

/// Dosyanın AutoCAD sürümü: `AC1032` → `2018`.
fn version(bytes: &[u8]) -> String {
    let code = String::from_utf8_lossy(&bytes[..bytes.len().min(6)]).into_owned();
    let name = match code.as_str() {
        "AC1009" => "R12",
        "AC1012" => "R13",
        "AC1014" => "R14",
        "AC1015" => "2000",
        "AC1018" => "2004",
        "AC1021" => "2007",
        "AC1024" => "2010",
        "AC1027" => "2013",
        "AC1032" => "2018",
        _ => return code,
    };
    name.into()
}
