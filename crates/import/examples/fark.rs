//! Aynı çizimin iki dosyasını (ör. DWG ve DXF) çizgi çizgi karşılaştırır: en büyük sapma, çizim
//! biriminde. Standart girdide her satır `dosya<TAB>dosya`; her çifte bir JSON satırı.
use std::io::BufRead;

use snp_geom::Point;
use snp_import::{Raw, read};

/// `a`nın köşelerinden `b` çizgisine en büyük uzaklık.
fn away(a: &[Point], b: &[Point]) -> f64 {
    let near = |p: &Point| {
        b.windows(2)
            .map(|w| {
                let (u, v) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [p[0] - w[0][0], p[1] - w[0][1]]);
                let t = ((u[0] * v[0] + u[1] * v[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-300)).clamp(0.0, 1.0);
                (v[0] - t * u[0]).hypot(v[1] - t * u[1])
            })
            .fold(f64::MAX, f64::min)
    };
    a.iter().map(near).fold(0.0, f64::max)
}

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Some((a, b)) = line.split_once('\t') else { continue };
        let open = |p: &str| -> Option<Raw> { std::panic::catch_unwind(|| read(p, &std::fs::read(p).ok()?).ok()).ok()? };
        let (Some(x), Some(y)) = (open(a), open(b)) else {
            println!("{}", serde_json::json!({ "f": a, "err": true }));
            continue;
        };
        // Birebir aynı olmayan çizgiler: sapma, sıra, parça sayıları ve boy.
        let mut other = Vec::new();
        for (i, (p, q)) in x.paths.iter().zip(&y.paths).enumerate() {
            let ring = |p: &snp_geom::Path| {
                let mut r = p.flatten((p.length() * 1e-6).max(1e-4));
                if p.closed {
                    r.push(r[0]);
                }
                r
            };
            let (r, s) = (ring(p), ring(q));
            let d = away(&r, &s).max(away(&s, &r));
            if d > 1e-9 {
                other.push((d, i, [p.curve.segments.len(), q.curve.segments.len()], p.length()));
            }
        }
        println!(
            "{}",
            serde_json::json!({ "f": a, "n": [x.paths.len(), y.paths.len()], "max": other.iter().map(|o| o.0).fold(0.0, f64::max), "other": other })
        );
        if x.paths.len() != y.paths.len() && x.paths.len() < 20 {
            for (n, r) in [(a, &x), (b, &y)] {
                r.paths.iter().for_each(|p| eprintln!("{n}: {:?} {:.3}", p.bounds().map(|v| (v * 100.0).round() / 100.0), p.length()));
            }
        }
    }
}
