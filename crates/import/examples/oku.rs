//! Dosyaları okur, parçaları ve uyarıları yazar: `cargo run -p snp-import --example oku -- <dosya>...`
use snp_import::{Settings, build, guess, read};

fn main() -> anyhow::Result<()> {
    for path in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let raw = read(&path, &std::fs::read(&path)?)?;
        let read_ms = t.elapsed().as_millis();
        let ops = guess(&raw, raw.unit.mm);
        println!("\n== {path}\nbirim {} mm ({:?}); {} çizgi", raw.unit.mm, raw.unit.source, raw.paths.len());
        for (s, o) in raw.styles.iter().zip(&ops) {
            println!("  {} {} aci {:?}: {} nesne -> {o:?}", s.layer, s.color, s.aci, s.count);
        }
        let b = build(&raw, &Settings { scale: raw.unit.mm, ops, chain: Default::default() });
        println!("ölçü {:.2} x {:.2} mm; okuma {read_ms} ms, toplam {} ms", b.size[0], b.size[1], t.elapsed().as_millis());
        for p in &b.parts {
            let n: usize = p.shape.nesting()?.iter().map(|p| p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>()).sum();
            println!(
                "  {:.2} x {:.2}  delik {}  çizgi {}  köprü {}  adet {}  köşe {n}",
                p.shape.size[0],
                p.shape.size[1],
                p.shape.holes.len(),
                p.shape.lines.len(),
                p.shape.paths().map(|p| p.bridges.len()).sum::<usize>(),
                p.at.len()
            );
        }
        if let Ok(out) = std::env::var("SVG") {
            let mut svg = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-5 -5 {} {}'><rect x='-5' y='-5' width='100%' height='100%' fill='#fff'/>",
                b.size[0] + 10.0,
                b.size[1] + 10.0
            );
            let (x0, y0) = b.parts.iter().flat_map(|p| &p.at).fold((f64::MAX, f64::MAX), |m, a| (m.0.min(a[0]), m.1.min(a[1])));
            for (i, p) in b.parts.iter().enumerate() {
                for at in &p.at {
                    for (k, path) in p.shape.paths().enumerate() {
                        let d: Vec<String> =
                            path.flatten(0.02).iter().map(|q| format!("{:.3} {:.3}", q[0] + at[0] - x0, b.size[1] - (q[1] + at[1] - y0))).collect();
                        let hue = i * 47 % 360;
                        let style = if k == 0 {
                            format!("fill='hsl({hue} 80% 85%)' stroke='hsl({hue} 90% 35%)'")
                        } else if k <= p.shape.holes.len() {
                            "fill='#fff' stroke='#c00'".into()
                        } else {
                            "fill='none' stroke='#000'".into()
                        };
                        svg += &format!("<path {style} stroke-width='{}' d='M{}{}'/>", b.size[0] / 1500.0, d.join("L"), if path.closed { "Z" } else { "" });
                    }
                }
            }
            std::fs::write(out, svg + "</svg>")?;
        }
        let mut kinds = std::collections::BTreeMap::<String, usize>::new();
        b.fixes.iter().for_each(|f| *kinds.entry(format!("{:?}", f.kind)).or_default() += 1);
        println!("onarım {kinds:?}\nuyarı {:?}", b.warnings);
    }
    Ok(())
}
