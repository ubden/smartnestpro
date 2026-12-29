//! Atölye listeleri dosyaya: stok, siparişler, malzeme özeti, fire (`list.table`) ve
//! artık etiketi veya föyü (`list.remnants`).
use std::collections::BTreeMap;

use anyhow::{Result, anyhow};
use serde_json::Value;
use snp_export::{
    frame::Lang,
    report::RemnantInfo,
    table::{Cell, Column, Kind, Table},
};

use crate::{App, arg, docs, lock, plan::density, settings::Settings, shop};

/// Sütun: (Türkçe, İngilizce, Almanca, tür, toplanır mı).
type Head = (&'static str, &'static str, &'static str, Kind, bool);

fn table(lang: Lang, title: (&str, &str, &str), heads: &[Head], rows: Vec<Vec<Cell>>) -> Table {
    let columns = heads
        .iter()
        .map(|(tr, en, de, kind, sum)| {
            let c = Column::new(lang.of(tr, en, de), *kind);
            if *sum { c.sum() } else { c }
        })
        .collect();
    Table { title: lang.of(title.0, title.1, title.2).to_owned(), columns, rows }.without_empty()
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

/// Atölye kayıtları: bitmiş her kesim bir satır.
fn runs(db: &rusqlite::Connection, lang: Lang) -> Result<Table> {
    let sql = "SELECT p.number, coalesce(json_extract(p.json, '$.project'), ''), coalesce(json_extract(m.json, '$.name'), ''), r.machine,
            strftime('%Y-%m-%d %H:%M', r.started, 'unixepoch', 'localtime'), strftime('%Y-%m-%d %H:%M', r.ended, 'unixepoch', 'localtime'),
            r.ended - r.started - (SELECT total(ended - started) FROM stop WHERE run = r.id), r.estimated, (SELECT total(ended - started) FROM stop WHERE run = r.id),
            r.counted, (SELECT total(quantity) FROM program_part WHERE program = p.id), (SELECT total(quantity) FROM scrap WHERE program = p.id),
            CASE WHEN r.metered > 0 THEN round(r.energy / 1000, 3) END
        FROM sheet_run r JOIN program p ON p.id = r.program LEFT JOIN machine m ON m.id = r.machine WHERE r.state = 'done' ORDER BY r.ended DESC";
    let minutes = |s: f64| some((s / 6.0).round() / 10.0);
    let rows = shop::rows(db, sql, [], |r| {
        let (name, id): (String, i64) = (r.get(2)?, r.get(3)?);
        let counted: bool = r.get(9)?;
        // Süresi ölçü sayılmayan kesimin saatleri de yazılmaz; yanıltır.
        let time = |i: usize| -> rusqlite::Result<Cell> { Ok(if counted { minutes(r.get(i)?) } else { Cell::Empty }) };
        Ok(vec![
            r.get::<_, String>(0)?.into(),
            r.get::<_, String>(1)?.into(),
            if name.is_empty() { id.to_string() } else { name }.into(),
            r.get::<_, String>(4)?.into(),
            r.get::<_, String>(5)?.into(),
            time(6)?,
            minutes(r.get(7)?),
            time(8)?,
            n(r.get::<_, f64>(10)?),
            some(r.get(11)?),
            r.get::<_, Option<f64>>(12)?.into(),
        ])
    })?;
    let heads = [
        ("Program", "Program", "Programm", T, false),
        ("Proje", "Project", "Projekt", T, false),
        ("Makine", "Machine", "Maschine", T, false),
        ("Başladı", "Started", "Begonnen", T, false),
        ("Bitti", "Finished", "Beendet", T, false),
        ("Kesim (dk)", "Cutting (min)", "Zuschnitt (min)", Kind::Number(1), true),
        ("Tahmin (dk)", "Estimate (min)", "Schätzung (min)", Kind::Number(1), true),
        ("Duruş (dk)", "Stopped (min)", "Stillstand (min)", Kind::Number(1), true),
        ("Parça", "Parts", "Teile", I, true),
        ("Bozuk", "Scrap", "Ausschuss", I, true),
        ("Elektrik (kWh)", "Electricity (kWh)", "Strom (kWh)", Kind::Number(3), true),
    ];
    Ok(table(lang, ("Kesim kayıtları", "Cutting records", "Schnittaufzeichnungen"), &heads, rows))
}

fn build(db: &rusqlite::Connection, what: &str, settings: &Settings) -> Result<Table> {
    let lang = settings.lang();
    let word = |tr: &str, en: &str, de: &str| Cell::from(lang.of(tr, en, de));
    Ok(match what {
        "stock" => {
            let rows = shop::stocks(db)?
                .into_iter()
                .map(|s| {
                    let area = s.area() / 1e6;
                    vec![
                        s.code.clone().into(),
                        if s.remnant { word("Artık", "Remnant", "Rest") } else { word("Plaka", "Sheet", "Platte") },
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
                ("Kod", "Code", "Code", T, false),
                ("Tür", "Kind", "Art", T, false),
                ("Ad", "Name", "Name", T, false),
                ("Malzeme", "Material", "Material", T, false),
                ("Kalite", "Grade", "Güte", T, false),
                ("Kalınlık (mm)", "Thickness (mm)", "Dicke (mm)", Kind::Number(2), false),
                ("En (mm)", "Width (mm)", "Breite (mm)", Kind::Number(1), false),
                ("Boy (mm)", "Height (mm)", "Höhe (mm)", Kind::Number(1), false),
                ("Adet", "Count", "Anzahl", I, true),
                ("Ayrılmış", "Reserved", "Reserviert", I, true),
                ("Siparişte", "On order", "Bestellt", I, true),
                ("Alan (m²)", "Area (m²)", "Fläche (m²)", Kind::Number(3), true),
                ("Birim maliyet", "Unit cost", "Stückkosten", Kind::Number(2), false),
                ("Tutar", "Value", "Wert", Kind::Number(2), true),
                ("Birim", "Unit", "Einheit", T, false),
                ("Konum", "Location", "Lagerort", T, false),
                ("Raf", "Shelf", "Fach", T, false),
                ("Döküm no", "Heat no", "Schmelze Nr.", T, false),
                ("Tedarikçi", "Supplier", "Lieferant", T, false),
                ("Ana plaka", "Parent sheet", "Ursprungsplatte", T, false),
                ("Not", "Note", "Notiz", T, false),
            ];
            table(lang, ("Stok", "Stock", "Lager"), &heads, rows)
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
                ("Sipariş", "Order", "Auftrag", T, false),
                ("Müşteri", "Customer", "Kunde", T, false),
                ("Termin", "Due", "Termin", Kind::Date, false),
                ("Parça kodu", "Part code", "Teile-Nr.", T, false),
                ("Parça", "Part", "Teil", T, false),
                ("Adet", "Quantity", "Stückzahl", I, true),
                ("Kesilen", "Cut", "Geschnitten", I, true),
                ("Yayımlanan", "Released", "Freigegeben", I, true),
                ("Kalan", "Remaining", "Offen", I, true),
                ("Not", "Note", "Notiz", T, false),
            ];
            table(lang, ("Siparişler", "Orders", "Aufträge"), &heads, rows)
        }
        "runs" => runs(db, lang)?,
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
                    ("Malzeme", "Material", "Material", T, false),
                    ("Kalite", "Grade", "Güte", T, false),
                    ("Kalınlık (mm)", "Thickness (mm)", "Dicke (mm)", Kind::Number(2), false),
                    ("Tam plaka", "Full sheets", "Ganze Platten", I, true),
                    ("Ayrılmış", "Reserved", "Reserviert", I, true),
                    ("Plaka alanı (m²)", "Sheet area (m²)", "Plattenfläche (m²)", Kind::Number(3), true),
                    ("Artık", "Remnants", "Reste", I, true),
                    ("Artık alanı (m²)", "Remnant area (m²)", "Restfläche (m²)", Kind::Number(3), true),
                    ("Tutar", "Value", "Wert", Kind::Number(2), true),
                ];
                table(lang, ("Malzeme özeti", "Material summary", "Materialübersicht"), &heads, rows)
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
                    ("Ay", "Month", "Monat", T, false),
                    ("Malzeme", "Material", "Material", T, false),
                    ("Kalınlık (mm)", "Thickness (mm)", "Dicke (mm)", Kind::Number(2), false),
                    ("Plaka", "Sheets", "Platten", I, true),
                    ("Kullanılan (m²)", "Used (m²)", "Verbraucht (m²)", Kind::Number(3), true),
                    ("Parça (m²)", "Parts (m²)", "Teile (m²)", Kind::Number(3), true),
                    ("Parça (%)", "Parts (%)", "Teile (%)", Kind::Number(1), false),
                    ("Artığa giden (m²)", "To remnants (m²)", "Zu Resten (m²)", Kind::Number(3), true),
                    ("Fire (m²)", "Scrap (m²)", "Schrott (m²)", Kind::Number(3), true),
                    ("Fire (%)", "Scrap (%)", "Schrott (%)", Kind::Number(1), false),
                    ("Fire (kg)", "Scrap (kg)", "Schrott (kg)", Kind::Number(1), true),
                ];
                table(lang, ("Fire özeti", "Waste summary", "Verschnittübersicht"), &heads, rows)
            }
        }
        _ => return Err(anyhow!("bilinmeyen liste: {what}")),
    })
}
