//! Okuyucunun bağımsız bir okuyucuyla karşılaştırılması için özet: her dosyaya bir JSON satırı.
//! Dosya adları standart girdiden okunur. Uzunluk ve kutu çizim birimindedir.
use std::io::{BufRead, Write};

use snp_import::{Settings, build, guess, read};

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    for path in std::io::stdin().lock().lines().map_while(Result::ok) {
        let t = std::time::Instant::now();
        let run = || -> anyhow::Result<serde_json::Value> {
            let raw = read(&path, &std::fs::read(&path)?)?;
            let len: f64 = raw.paths.iter().map(|p| p.length()).sum();
            let b = snp_geom::bounds(raw.paths.iter().flat_map(|p| p.flatten(0.001 * len.max(1e-6) / 1000.0)));
            let ops = guess(&raw, raw.unit.mm);
            let done = build(&raw, &Settings { scale: raw.unit.mm, ops, chain: Default::default() });
            Ok(serde_json::json!({ "n": raw.paths.len(), "len": len, "b": b, "parts": done.parts.len(), "skipped": raw.skipped,
                "layers": raw.styles.iter().map(|s| (s.layer.as_str(), s.color.as_str(), s.count)).collect::<Vec<_>>(),
                "arcs": done.fixes.iter().filter(|f| f.kind == snp_geom::chain::FixKind::Arc).fold([0, 0], |[a, b], f| if f.undone { [a, b + 1] } else { [a + 1, b] }),
                "w": raw.warnings.iter().map(|w| w.code.clone()).collect::<Vec<_>>() }))
        };
        let mut j = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
            Ok(Ok(j)) => j,
            Ok(Err(e)) => serde_json::json!({ "err": format!("{e:#}").chars().take(200).collect::<String>() }),
            Err(p) => serde_json::json!({ "panic": p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|s| s.to_string())) }),
        };
        j["ms"] = (t.elapsed().as_millis() as u64).into();
        j["f"] = path.into();
        println!("{j}");
        std::io::stdout().flush().ok();
    }
}
