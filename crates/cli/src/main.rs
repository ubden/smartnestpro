//! Komut satırı: uygulamayla aynı çekirdek, aynı denetimler.
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use snp_app::{App, Config, Tools};

const HELP: &str = "snp <dosya veya klasör / file or folder>... [seçenekler / options]

  --plaka, --plate 3000x1500[x2]   plaka ölçüsü (mm) ve stok / sheet size (mm) and count
  --ara, --gap 5                   parçalar arası boşluk / gap between parts (mm)
  --kenar, --edge 10               kenar payı / edge margin (mm)
  --sure, --time 20                arama süresi / search time (s)
  --donus, --rotation serbest      serbest | 90 | 180 | sabit  /  free | 90 | 180 | fixed
  --ayni, --repeatable             her çalıştırmada aynı sonuç / same result every run
  --cikti, --output yol            .dxf .svg .pdf .snest
  --surum, --version

Sonuç özeti JSON olarak yazılır. Bütün parçalar yerleşmezse çıkış kodu 2 olur.
The summary is written as JSON. The exit code is 2 when some parts do not fit.";

fn number(s: &str) -> Result<f64> {
    s.replace(',', ".").parse().map_err(|_| anyhow!("sayı değil: {s}"))
}

fn run() -> Result<i32> {
    let mut args = std::env::args().skip(1);
    let (mut paths, mut plates, mut outputs, mut nest) = (vec![], vec![], vec![], json!({}));
    while let Some(a) = args.next() {
        let mut value = || args.next().with_context(|| format!("{a} için değer eksik"));
        match a.as_str() {
            "--plaka" | "--plate" => {
                let v = value()?;
                let p = v.split(['x', 'X', '×']).map(number).collect::<Result<Vec<_>>>()?;
                let (&[w, h] | &[w, h, _]) = p.as_slice() else { bail!("plaka ölçüsü anlaşılmadı: {v}") };
                plates.push(json!({ "id": plates.len() + 1, "name": "", "width": w, "height": h, "count": p.get(2).map(|n| *n as u32) }));
            }
            "--ara" | "--gap" => nest["gap"] = json!(number(&value()?)?),
            "--kenar" | "--edge" => nest["edge"] = json!(number(&value()?)?),
            "--sure" | "--time" => nest["seconds"] = json!(number(&value()?)?),
            "--ayni" | "--repeatable" => nest["repeatable"] = json!(true),
            "--donus" | "--rotation" => {
                let kind = match value()?.as_str() {
                    "serbest" | "free" => "free",
                    "90" => "quarter",
                    "180" => "grain",
                    "sabit" | "fixed" => "fixed",
                    v => bail!("dönüş anlaşılmadı: {v}"),
                };
                nest["rule"] = json!({ "rotation": { "kind": kind }, "mirror": false });
            }
            "--cikti" | "--output" => outputs.push(PathBuf::from(value()?)),
            "-V" | "--surum" | "--version" => {
                println!("SmartNestPro {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "-h" | "--help" | "--yardim" => {
                println!("{HELP}");
                return Ok(0);
            }
            _ if a.starts_with("--") => bail!("bilinmeyen seçenek: {a}"),
            _ => paths.push(a),
        }
    }
    if paths.is_empty() {
        bail!("{HELP}");
    }
    let format = |p: &Path| match p.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("dxf") => Ok("dxf"),
        Some("svg") => Ok("svg"),
        Some("pdf") => Ok("report"),
        Some("snest") => Ok("snest"),
        _ => Err(anyhow!("çıktı uzantısı .dxf, .svg, .pdf veya .snest olmalı: {}", p.display())),
    };
    outputs.iter().try_for_each(|p| format(p).map(drop))?;

    let exe = std::env::current_exe()?;
    let own = exe.parent().map(Tools::beside).unwrap_or_default();
    let vendor = Tools::vendor();
    let tools = Tools { dunnock: own.dunnock.or(vendor.dunnock), saw: own.saw.or(vendor.saw) };
    let data = std::env::temp_dir().join(format!("snp-{}", std::process::id()));
    let app = App::new(Config { exe, tools, data: data.clone() })?;
    let result = work(&app, &paths, plates, &nest, &outputs, format);
    app.close();
    drop(app);
    std::fs::remove_dir_all(data).ok();
    result
}

fn work(app: &App, paths: &[String], plates: Vec<Value>, nest: &Value, outputs: &[PathBuf], format: impl Fn(&Path) -> Result<&'static str>) -> Result<i32> {
    let call = |name: &str, args: Value| app.call(name, args).map_err(|e| anyhow!("{}", e["message"].as_str().unwrap_or("hata")));
    let added = call("files.add", json!({ "paths": paths }))?;
    for e in added["errors"].as_array().into_iter().flatten() {
        eprintln!("{}: {}", e["name"].as_str().unwrap_or("?"), e["message"].as_str().unwrap_or("?"));
    }
    let mut settings = added["view"]["nest"].clone();
    for (k, v) in nest.as_object().into_iter().flatten() {
        settings[k] = v.clone();
    }
    call("nest.set", json!({ "nest": settings }))?;
    if !plates.is_empty() {
        call("plates.set", json!({ "plates": plates }))?;
    }
    for f in added["view"]["files"].as_array().into_iter().flatten() {
        eprintln!("{}: {:.1} × {:.1} mm", f["name"].as_str().unwrap_or("?"), f["size"][0].as_f64().unwrap_or(0.0), f["size"][1].as_f64().unwrap_or(0.0));
    }
    call("nest.start", json!({}))?;
    let view = loop {
        std::thread::sleep(Duration::from_millis(50));
        let v = call("project.get", json!({}))?;
        if v["running"] != true {
            break v;
        }
    };
    let metrics = &view["result"]["metrics"];
    if !metrics.is_object() {
        let last = call("nest.poll", json!({ "since": 0 }))?;
        bail!("{}", last["search"]["failed"].as_str().unwrap_or("yerleşim bulunamadı"));
    }
    let date = "";
    for path in outputs {
        match format(path)? {
            "snest" => call("project.save", json!({ "path": path }))?,
            f => call("export", json!({ "format": f, "path": path, "date": date }))?,
        };
    }
    let mut summary = metrics.clone();
    summary["engine"] = view["result"]["engine"].clone();
    summary["engines"] = call("boot", json!({}))?["engines"].clone();
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(if metrics["placed_parts"] == metrics["requested_parts"] { 0 } else { 2 })
}

fn main() {
    if snp_app::worker() {
        return;
    }
    std::process::exit(run().unwrap_or_else(|e| {
        eprintln!("{e:#}");
        1
    }));
}
