//! Alışveriş klasöründeki tablo (CSV, XLSX): sipariş satırları veya plaka stoğu.
//!
//! İlk satır sütun adlarıdır. İngilizce adlar biçimin kendisidir, Türkçe ve Almanca karşılıkları da
//! okunur. Tahmin edilmez: tanınmayan sütun atlanır, zorunlu sütun yoksa ileti geri çevrilir.
use anyhow::{Result, ensure};
use snp_import::table::{self, date, fold, number};
use snp_link::erp::{
    Message,
    doc::{Customer, Drawing, Line, Material, Order, Part, SCHEMA, Sheet, State},
};

use super::bad;
use crate::messages::{Code, fail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Order,
    Line,
    Customer,
    Due,
    Part,
    Name,
    Revision,
    Quantity,
    Done,
    Material,
    Grade,
    Thickness,
    Drawing,
    Next,
    Note,
    State,
    Sheet,
    Count,
    Unit,
    Width,
    Height,
    Heat,
    Cost,
    Location,
}

use Column as C;

/// Sadeleştirilmiş adlar ([`fold`]): küçük harf, aksansız.
const NAMES: &[(C, &[&str])] = &[
    (C::Order, &["order", "siparis", "siparis no", "is emri", "is emri no", "auftrag", "auftragsnummer", "auftrag nr"]),
    (C::Line, &["line", "satir", "satir no", "kalem", "position", "pos"]),
    (C::Customer, &["customer", "musteri", "kunde"]),
    (C::Due, &["due", "due date", "termin", "teslim tarihi", "liefertermin", "liefertermin datum"]),
    (C::Part, &["part", "parca", "parca kodu", "stok kodu", "teil", "teilenummer", "artikelnummer"]),
    (C::Name, &["name", "ad", "parca adi", "bezeichnung", "benennung"]),
    (C::Revision, &["revision", "rev", "revizyon"]),
    (C::Quantity, &["quantity", "qty", "adet", "miktar", "menge", "stuckzahl"]),
    (C::Done, &["done", "uretilen", "gefertigt"]),
    (C::Material, &["material", "malzeme", "malzeme kodu", "werkstoff"]),
    (C::Grade, &["grade", "kalite", "gute"]),
    (C::Thickness, &["thickness", "kalinlik", "dicke"]),
    (C::Drawing, &["drawing", "file", "cizim", "dosya", "zeichnung", "datei"]),
    (C::Next, &["next", "next operation", "sonraki islem", "nachster arbeitsgang"]),
    (C::Note, &["note", "not", "aciklama", "bemerkung"]),
    (C::State, &["state", "status", "durum"]),
    (C::Sheet, &["sheet", "plaka", "plaka kodu", "platte", "tafel"]),
    (C::Count, &["count", "stock", "stok", "stok adedi", "bestand"]),
    (C::Unit, &["unit", "birim", "einheit"]),
    (C::Width, &["width", "en", "genislik", "breite"]),
    (C::Height, &["height", "length", "boy", "uzunluk", "lange", "hohe"]),
    (C::Heat, &["heat", "batch", "dokum", "dokum no", "parti", "charge", "schmelze"]),
    (C::Cost, &["cost", "price", "fiyat", "preis"]),
    (C::Location, &["location", "konum", "raf", "lagerort", "lagerplatz"]),
];

/// Tablo da öbür iletiler gibi [`Message`] olur; kimliği içeriğinin özetidir.
pub fn read(name: &str, bytes: &[u8]) -> Result<Message> {
    let t = table::read(name, bytes, None)
        .map_err(|e| if e.to_string() == "table_empty" { fail(Code::TableEmpty, &[&name]) } else { fail(Code::TableBroken, &[&name]) })?;
    ensure!(!t.cut, fail(Code::ErpValue, &[&"table", &"rows", &t.rows.len()]));
    let filled = |r: &[String]| r.iter().any(|c| !c.trim().is_empty());
    let head = t.rows.iter().position(|r| filled(r)).unwrap_or(0);
    let columns: Vec<Option<C>> = t.rows[head]
        .iter()
        .map(|h| {
            // "Kalınlık (mm)": birim atılır, ölçüler zaten milimetredir.
            let h = fold(h);
            let h = h.strip_suffix(" mm").unwrap_or(&h);
            NAMES.iter().find(|n| n.1.contains(&h)).map(|n| n.0)
        })
        .collect();
    let has = |c: C| columns.contains(&Some(c));
    let orders = has(C::Order);
    let needed: &[(C, &str)] =
        if orders { &[(C::Order, "order"), (C::Part, "part"), (C::Quantity, "quantity")] } else { &[(C::Sheet, "sheet"), (C::Count, "count")] };
    if let Some((_, missing)) = needed.iter().find(|n| !has(n.0)) {
        return Err(fail(Code::ErpColumn, &[missing]));
    }
    let mut m = Message { schema: SCHEMA.into(), id: crate::kept::sha(bytes), ..Default::default() };
    for (i, cells) in t.rows.iter().enumerate().skip(head + 1).filter(|(_, r)| filled(r)) {
        let get = |c: C| columns.iter().position(|x| *x == Some(c)).and_then(|i| cells.get(i)).map(|v| v.trim().to_owned()).unwrap_or_default();
        let wrong = |c: &str, v: &str| fail(Code::ErpCell, &[&(i + 1), &c, &if v.is_empty() { "-" } else { v }]);
        let real = |c: C, name: &str| {
            let v = get(c);
            if v.is_empty() { Ok(0.0) } else { number(&v, t.comma).filter(|n| *n >= 0.0).ok_or_else(|| wrong(name, &v)) }
        };
        let material = || -> Result<Material> {
            let (text, thickness) = (get(C::Material), real(C::Thickness, "thickness")?);
            // Kalınlık da yazılıysa malzeme açıktır; yoksa ERP'nin malzeme kodudur ve eşleme tablosuna bakılır.
            Ok(if thickness > 0.0 && !text.is_empty() {
                Material { material: text, grade: get(C::Grade), thickness, ..Default::default() }
            } else {
                Material { code: text, ..Default::default() }
            })
        };
        if orders {
            let (id, part) = (get(C::Order), get(C::Part));
            ensure!(!id.is_empty(), wrong("order", ""));
            ensure!(!part.is_empty(), wrong("part", ""));
            let state = match fold(&get(C::State)).as_str() {
                "" | "open" | "acik" | "offen" => State::Open,
                "closed" | "kapali" | "tamamlandi" | "geschlossen" | "erledigt" => State::Closed,
                "cancelled" | "canceled" | "iptal" | "storniert" => State::Cancelled,
                other => return Err(wrong("state", other)),
            };
            let due = get(C::Due);
            let due = if due.is_empty() { due } else { date(&due).ok_or_else(|| wrong("due", &due))? };
            let at = m.orders.iter().position(|o| o.id == id).unwrap_or_else(|| {
                m.orders.push(Order { id: id.clone(), number: id.clone(), state, ..Default::default() });
                m.orders.len() - 1
            });
            let o = &mut m.orders[at];
            if o.customer.name.is_empty() {
                o.customer = Customer { id: String::new(), name: get(C::Customer) };
            }
            if o.due.is_empty() {
                o.due = due;
            }
            let quantity = real(C::Quantity, "quantity")?;
            // Aynı parça iki satırdaysa satırlar numarasız da ayrılır; sıra değişmedikçe kimlik de değişmez.
            let line = Some(get(C::Line)).filter(|l| !l.is_empty()).unwrap_or_else(|| match o.lines.iter().filter(|l| l.part == part).count() {
                0 => part.clone(),
                n => format!("{part} #{}", n + 1),
            });
            o.lines.push(Line { id: line, part: part.clone(), quantity, done: real(C::Done, "done")?, note: get(C::Note) });
            if m.parts.iter().all(|p| p.id != part) {
                let file = get(C::Drawing);
                m.parts.push(Part {
                    id: part.clone(),
                    code: part.clone(),
                    name: Some(get(C::Name)).filter(|n| !n.is_empty()).unwrap_or(part),
                    revision: get(C::Revision),
                    next: get(C::Next),
                    material: material()?,
                    drawing: (!file.is_empty()).then(|| Drawing {
                        name: file.rsplit(['/', '\\']).next().unwrap_or_default().into(),
                        file,
                        ..Default::default()
                    }),
                });
            }
        } else {
            let (code, heat) = (get(C::Sheet), get(C::Heat));
            ensure!(!code.is_empty(), wrong("sheet", ""));
            let cost = get(C::Cost);
            m.stock.push(Sheet {
                id: if heat.is_empty() { code.clone() } else { format!("{code}|{heat}") },
                material: match material()? {
                    // Malzemesi yazılmayan plakanın kodu malzeme kodu sayılır.
                    none if none == Material::default() => Material { code: code.clone(), ..none },
                    m => m,
                },
                code,
                heat,
                count: real(C::Count, "count")?,
                unit: get(C::Unit),
                width: real(C::Width, "width")?,
                height: real(C::Height, "height")?,
                cost: if cost.is_empty() { None } else { Some(real(C::Cost, "cost")?) },
                location: get(C::Location),
            });
        }
    }
    m.check().map_err(|b| bad(&b))?;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_in_three_languages() {
        let read = |s: &str| read("is.csv", s.as_bytes()).unwrap();
        let en = read(
            "order,line,part,name,quantity,due,material,thickness,drawing\nJ1,10,P1,Flange,4,2027-02-01,S235,3,flange.dxf\nJ1,20,P2,Plate,2,2027-02-01,S235,3,\n",
        );
        let tr = read(
            "Sipariş No;Satır;Parça Kodu;Parça Adı;Adet;Termin;Malzeme;Kalınlık (mm);Çizim\nJ1;10;P1;Flange;4;01.02.2027;S235;3,0;flange.dxf\nJ1;20;P2;Plate;2;01.02.2027;S235;3,0;\n",
        );
        let de = read(
            "Auftrag;Pos;Teil;Bezeichnung;Menge;Liefertermin;Werkstoff;Dicke;Zeichnung\nJ1;10;P1;Flange;4;01.02.2027;S235;3,0;flange.dxf\nJ1;20;P2;Plate;2;01.02.2027;S235;3,0;\n",
        );
        for m in [&tr, &de] {
            assert_eq!((&m.orders, &m.parts), (&en.orders, &en.parts));
            assert_ne!(m.id, en.id, "içerik farklıysa ileti farklıdır");
        }
        assert_eq!(en.orders[0].lines.len(), 2);
        assert_eq!(en.parts[0].material.thickness, 3.0);
    }

    #[test]
    fn stock_and_mistakes() {
        let m = read("stok.csv", b"sheet;heat;width;height;count;material\nSAC3;H1;3000;1500;5;\nSAC3;H2;3000;1500;2;S235-3\n").unwrap();
        assert_eq!(
            m.stock.iter().map(|s| (s.id.as_str(), s.count, s.material.code.as_str())).collect::<Vec<_>>(),
            [("SAC3|H1", 5.0, "SAC3"), ("SAC3|H2", 2.0, "S235-3")]
        );
        assert!(!m.stock_complete, "listede olmayan plaka tükenmiş sayılmaz");
        let why = |s: &str| read("x.csv", s.as_bytes()).unwrap_err().downcast::<crate::messages::Fail>().unwrap().code;
        assert_eq!(why("order;part\nJ1;P1\n"), Code::ErpColumn);
        assert_eq!(why("order;part;quantity\nJ1;P1;çok\n"), Code::ErpCell);
        assert_eq!(why("order;part;quantity;due\nJ1;P1;2;yarın\n"), Code::ErpCell);
        assert_eq!(why("order;part;quantity\nJ1;P1;1,5\n"), Code::ErpValue);
        assert_eq!(why("order;line;part;quantity\nJ1;1;P1;1\nJ1;1;P2;1\n"), Code::ErpTwice);
    }
}
