//! LightBurn projeleri (`.lbrn2`, `.lbrn`). XML'i Nestbolt'un okuyucusu açar; burada şekiller
//! katman ve renkleriyle alınır, kesme/kazıma ayrımı katmanın kipinden gelir.
use std::collections::BTreeMap;

use anyhow::Result;
use nestbolt_core::lightburn::Document;
use snp_geom::Path;

use crate::{Op, Raw, Styles, Text, Unit, UnitSource, Warning, named};

/// LightBurn'ün sabit katman renkleri: C00–C29, T1, T2.
const COLORS: [&str; 32] = [
    "#000000", "#0000ff", "#ff0000", "#00e000", "#d0d000", "#ff8000", "#00e0e0", "#ff00ff", "#b4b4b4", "#0000a0", "#a00000", "#00a000", "#a0a000", "#c08000",
    "#00a0ff", "#a000a0", "#808080", "#7d87b9", "#bb7784", "#4a6fe3", "#d33f6a", "#8cd78c", "#f0b98d", "#f6c4e1", "#fa9ed4", "#500a78", "#b45a00", "#004754",
    "#86fa88", "#ffdb66", "#f36926", "#0c96d9",
];

pub fn read(bytes: &[u8]) -> Result<Raw> {
    let source = String::from_utf8_lossy(bytes);
    let scene = Document::read(&source, 0.01)?.scene;
    let mut styles = Styles::default();
    let (mut paths, mut texts, mut skipped) = (vec![], vec![], BTreeMap::new());
    for shape in &scene.shapes {
        let layer = scene.layers.iter().find(|l| l.index == shape.cut_index && l.image == shape.image_layer);
        if shape.image_layer || !shape.geometry_complete && shape.kind != "Group" {
            *skipped.entry(if shape.image_layer { "IMAGE".into() } else { shape.kind.to_uppercase() }).or_default() += 1;
        }
        if let (true, Some([x0, y0, x1, y1])) = (shape.kind == "Text", shape.bounds_mm) {
            let own = source.get(shape.source_range[0]..shape.source_range[1]).and_then(|s| roxmltree::Document::parse(s).ok());
            if let Some(value) = own.and_then(|d| d.root_element().attribute("Str").map(str::to_owned)) {
                texts.push(Text { value, at: [(x0 + x1) / 2.0, (y0 + y1) / 2.0] });
            }
        }
        for p in &shape.paths {
            let tag = match shape.cut_index {
                i @ (30 | 31) => format!("T{}", i - 29),
                i => format!("C{i:02}"),
            };
            let name = layer.map(|l| l.name.as_str()).filter(|n| !n.is_empty() && *n != tag);
            let color = COLORS.get(shape.cut_index as usize).copied().unwrap_or("#000000");
            let off = shape.cut_index >= 30 || layer.is_some_and(|l| !l.output || l.mode == "Tool");
            let full = name.map_or_else(|| tag.clone(), |n| format!("{tag} {n}"));
            let id = styles.id(&full, color.into(), None, off);
            // Kullanıcının katmana verdiği ad kipten güçlüdür: çizgi kipiyle de kazınır.
            let mode = if layer.is_none_or(|l| l.cuts) { Op::Cut } else { Op::Mark };
            styles.0[id].op = Some(name.and_then(named).unwrap_or(mode));
            paths.push(Path::new(id, p.curve.clone(), p.closed));
        }
    }
    let warnings = vec![Warning::new("lbrn_beta", scene.format_version)];
    Ok(Raw { paths, styles: styles.0, unit: Unit { mm: 1.0, source: UnitSource::File }, texts, skipped, warnings })
}
