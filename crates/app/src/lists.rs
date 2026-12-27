//! Atölye listeleri dosyaya: stok, siparişler, malzeme özeti, fire (`list.table`) ve
//! artık etiketi veya föyü (`list.remnants`).
use std::collections::BTreeMap;

use anyhow::{Result, anyhow};
use serde_json::Value;
use snp_export::{
    report::RemnantInfo,
    table::{Cell, Column, Kind, Table},
};

use crate::{App, arg, docs, lock, plan::density, settings::Settings, shop};

/// Sütun: (Türkçe, İngilizce, tür, toplanır mı).
type Head = (&'static str, &'static str, Kind, bool);

fn table(tr: bool, title: (&str, &str), heads: &[Head], rows: Vec<Vec<Cell>>) -> Table {
    let of = |a: &str, b: &str| if tr { a.to_owned() } else { b.to_owned() };
    let columns = heads
        .iter()
        .map(|(a, b, kind, sum)| {
            let c = Column::new(of(a, b), *kind);
            if *sum { c.sum() } else { c }
        })
        .collect();
    Table { title: of(title.0, title.1), columns, rows }.without_empty()
}

fn n(v: impl Into<f64>) -> Cell {
    Cell::Number(v.into())
}

fn some(v: f64) -> Cell {
    if v == 0.0 { Cell::Empty } else { Cell::Number(v) }
}

const T: Kind = Kind::Text;
const I: Kind = Kind::Integer;

pub fn run(app: &App, name: &str, a: &Value) -> Result<Value> {
    // Çıktıyı yazan kod ayarları kendisi okur; veritabanı kilidi ondan önce bırakılır.
    match name {
        "list.table" => {
            let t = {
                let db = lock(&app.0.db);
                let settings: Settings = db.get("settings");
                build(db.sql(), &arg::<String>(a, "what")?, &settings)?
            };
            docs::table(app, &t, a)
        }
        "list.remnants" => {
            let ids: Vec<i64> = arg(a, "ids")?;
            let all = {
                let db = lock(&app.0.db);
                let settings: Settings = db.get("settings");
                let stocks = shop::stocks(db.sql())?;
                stocks.into_iter().filter(|s| ids.contains(&s.id)).map(|s| info(s, &settings)).collect::<Vec<_>>()
            };
            docs::remnants(app, &all, a)
        }
        _ => Err(anyhow!("bilinmeyen komut: {name}")),
    }
}

fn info(s: shop::Stock, settings: &Settings) -> RemnantInfo {
    let kilos = s.area() * s.thickness * density(settings, &s.material) / 1e6;
    RemnantInfo {
        area: s.area(),
        weight: (kilos > 0.0).then_some(kilos),
        value: s.cost.map_or_else(String::new, |c| format!("{c:.2} {}", settings.currency)),
        location: [s.location.as_str(), s.shelf.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" / "),
        date: s.created.chars().take(10).collect(),
        usable: [0.0; 2],
        code: s.code,
        parent: s.parent,
        material: s.material,
        grade: s.grade,
        thickness: s.thickness,
        heat: s.heat,
        outline: s.outline,
        width: s.width,
        height: s.height,
    }
}

fn build(db: &rusqlite::Connection, what: &str, settings: &Settings) -> Result<Table> {
    let tr = settings.language != "en";
    let word = |a: &str, b: &str| Cell::from(if tr { a } else { b });
    Ok(match what {
        "stock" => {
            let rows = shop::stocks(db)?
                .into_iter()
                .map(|s| {
                    let area = s.area() / 1e6;
                    vec![
                        s.code.clone().into(),
                        if s.remnant { word("Artık", "Remnant") } else { word("Plaka", "Sheet") },
                        s.name.clone().into(),
                        s.material.clone().into(),
                        s.grade.clone().into(),
                        some(s.thickness),
                        n(s.width),
                        n(s.height),
                        n(s.count),
                        some(s.reserved.into()),
                        some(s.on_order.into()),
                        n(area * f64::from(s.count)),
                        s.cost.into(),
                        s.cost.map(|c| c * f64::from(s.count)).into(),
                        s.unit.clone().into(),
                        s.location.clone().into(),
                        s.shelf.clone().into(),
                        s.heat.clone().into(),
                        s.supplier.clone().into(),
                        s.parent.clone().into(),
                        s.note.clone().into(),
                    ]
                })
                .collect();
            let heads = [
                ("Kod", "Code", T, false),
                ("Tür", "Kind", T, false),
                ("Ad", "Name", T, false),
                ("Malzeme", "Material", T, false),
                ("Kalite", "Grade", T, false),
                ("Kalınlık (mm)", "Thickness (mm)", Kind::Number(2), false),
                ("En (mm)", "Width (mm)", Kind::Number(1), false),
                ("Boy (mm)", "Height (mm)", Kind::Number(1), false),
                ("Adet", "Count", I, true),
                ("Ayrılmış", "Reserved", I, true),
                ("Siparişte", "On order", I, true),
                ("Alan (m²)", "Area (m²)", Kind::Number(3), true),
                ("Birim maliyet", "Unit cost", Kind::Number(2), false),
                ("Tutar", "Value", Kind::Number(2), true),
                ("Birim", "Unit", T, false),
                ("Konum", "Location", T, false),
                ("Raf", "Shelf", T, false),
                ("Döküm no", "Heat no", T, false),
                ("Tedarikçi", "Supplier", T, false),
                ("Ana plaka", "Parent sheet", T, false),
                ("Not", "Note", T, false),
            ];
            table(tr, ("Stok", "Stock"), &heads, rows)
        }
        "orders" => {
            let names: BTreeMap<i64, String> = shop::customers(db)?.into_iter().map(|c| (c.id, c.name)).collect();
            let rows = shop::orders(db)?
                .into_iter()
                .flat_map(|o| {
                    let customer = o.customer.and_then(|c| names.get(&c).cloned()).unwrap_or_default();
                    o.lines
                        .iter()
                        .map(|l| {
                            vec![
                                o.number.clone().into(),
                                customer.clone().into(),
                                o.due.clone().into(),
                                l.code.clone().into(),
                                l.name.clone().into(),
                                n(l.quantity),
                                n(l.cut),
                                n(l.released),
                                n(l.quantity.saturating_sub(l.cut + l.released)),
                                l.note.clone().into(),
                            ]
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            let heads = [
                ("Sipariş", "Order", T, false),
                ("Müşteri", "Customer", T, false),
                ("Termin", "Due", Kind::Date, false),
                ("Parça kodu", "Part code", T, false),
                ("Parça", "Part", T, false),
                ("Adet", "Quantity", I, true),
                ("Kesilen", "Cut", I, true),
                ("Yayımlanan", "Released", I, true),
                ("Kalan", "Remaining", I, true),
                ("Not", "Note", T, false),
            ];
            table(tr, ("Siparişler", "Orders"), &heads, rows)
        }
        "summary" | "waste" => {
            let s = shop::summary(db)?;
            let num = |r: &Value, k: &str, scale: f64| some(r[k].as_f64().unwrap_or_default() / scale);
            let word = |r: &Value, k: &str| Cell::from(r[k].as_str().unwrap_or_default());
            let list = |k: &str| s[k].as_array().cloned().unwrap_or_default();
            if what == "summary" {
                let rows = list("stock")
                    .iter()
                    .map(|r| {
                        let mut out = vec![
                            word(r, "material"),
                            word(r, "grade"),
                            num(r, "thickness", 1.0),
                            num(r, "sheets", 1.0),
                            num(r, "reserved", 1.0),
                            num(r, "sheet_area", 1e6),
                        ];
                        out.extend([num(r, "remnants", 1.0), num(r, "remnant_area", 1e6), num(r, "value", 1.0)]);
                        out
                    })
                    .collect();
                let heads = [
                    ("Malzeme", "Material", T, false),
                    ("Kalite", "Grade", T, false),
                    ("Kalınlık (mm)", "Thickness (mm)", Kind::Number(2), false),
                    ("Tam plaka", "Full sheets", I, true),
                    ("Ayrılmış", "Reserved", I, true),
                    ("Plaka alanı (m²)", "Sheet area (m²)", Kind::Number(3), true),
                    ("Artık", "Remnants", I, true),
                    ("Artık alanı (m²)", "Remnant area (m²)", Kind::Number(3), true),
                    ("Tutar", "Value", Kind::Number(2), true),
                ];
                table(tr, ("Malzeme özeti", "Material summary"), &heads, rows)
            } else {
                let share = |r: &Value, k: &str| n(100.0 * r[k].as_f64().unwrap_or_default() / r["area"].as_f64().unwrap_or(1.0).max(1.0));
                let rows = list("waste")
                    .iter()
                    .map(|r| {
                        let mut out = vec![
                            word(r, "month"),
                            word(r, "material"),
                            num(r, "thickness", 1.0),
                            num(r, "sheets", 1.0),
                            num(r, "area", 1e6),
                            num(r, "placed", 1e6),
                        ];
                        out.extend([share(r, "placed"), num(r, "remnant", 1e6), num(r, "scrap", 1e6), share(r, "scrap"), num(r, "scrap_kg", 1.0)]);
                        out
                    })
                    .collect();
                let heads = [
                    ("Ay", "Month", T, false),
                    ("Malzeme", "Material", T, false),
                    ("Kalınlık (mm)", "Thickness (mm)", Kind::Number(2), false),
                    ("Plaka", "Sheets", I, true),
                    ("Kullanılan (m²)", "Used (m²)", Kind::Number(3), true),
                    ("Parça (m²)", "Parts (m²)", Kind::Number(3), true),
                    ("Parça (%)", "Parts (%)", Kind::Number(1), false),
                    ("Artığa giden (m²)", "To remnants (m²)", Kind::Number(3), true),
                    ("Fire (m²)", "Scrap (m²)", Kind::Number(3), true),
                    ("Fire (%)", "Scrap (%)", Kind::Number(1), false),
                    ("Fire (kg)", "Scrap (kg)", Kind::Number(1), true),
                ];
                table(tr, ("Fire özeti", "Waste summary"), &heads, rows)
            }
        }
        _ => return Err(anyhow!("bilinmeyen liste: {what}")),
    })
}
