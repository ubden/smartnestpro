//! ERP bağlantıları sahte sunucularla: okuma, yazma, geri alma; yarıda kesilen her istekten sonra
//! aynı sonuca varma.
use std::collections::BTreeMap;

use serde_json::{Value, json};
use snp_link::{
    Fault,
    erp::{
        self, Event, Kind, Known, Report, Sent, Setup, Steps, Why,
        doc::{Attached, Cut, Program, Rest, State, Used},
    },
};

mod sahte;
use sahte::{Erp, Server, erpnext::Erpnext, fulcrum, fulcrum::Fulcrum, odoo::Odoo};

type Done = BTreeMap<String, Value>;

fn cut(order: &str, line: &str, part: &str, material: &str, good: u32, scrap: u32, share: f64) -> Cut {
    Cut {
        order: order.into(),
        line: line.into(),
        part: part.into(),
        number: order.into(),
        code: part.into(),
        name: part.into(),
        good,
        scrap,
        reason: if scrap > 0 { "quality".into() } else { String::new() },
        area: 6000.0,
        share,
        material: material.into(),
    }
}

/// 260 × 150 × 3 mm S235: 0,039 m², 0,9185 kg.
fn report(id: &str, sheet: &str, parts: Vec<Cut>) -> Report {
    Report {
        schema: erp::doc::SCHEMA.into(),
        id: id.into(),
        kind: Event::Cut,
        program: Program {
            number: "N-0001".into(),
            project: "Kapak & <kova>".into(),
            started: "2026-12-29T07:00:00Z".into(),
            ended: "2026-12-29T07:10:00Z".into(),
            seconds: Some(600.0),
            ..Default::default()
        },
        sheet: Used {
            id: sheet.into(),
            code: "SAC-3".into(),
            heat: "H-771".into(),
            width: 260.0,
            height: 150.0,
            sheets: 1.0,
            m2: 0.039,
            kg: 0.9,
            ..Default::default()
        },
        parts,
        report: Some(Attached { name: format!("cut-N-0001-{id}.pdf"), bytes: b"%PDF-1.7".to_vec(), ..Default::default() }),
        ..Default::default()
    }
}

/// Programın yaptığı gibi: hata olursa kaydedilen adımlarla yeniden dener.
fn send(setup: &Setup, secret: &str, r: &Report, before: &Done) -> (Sent, Done) {
    let mut done = Done::new();
    for _ in 0..4 {
        let mut kept = done.clone();
        let mut keep = |d: &Done| kept.clone_from(d);
        let mut steps = Steps::new(false, done, before.clone(), &mut keep);
        let got = erp::open(setup, secret).unwrap().send(r, &mut steps);
        let after = steps.done;
        assert!(after.is_empty() || after == kept, "kaydedilmeyen adım");
        done = after;
        match got {
            Ok(s) => return (s, done),
            Err(e) => assert_eq!(e.fault, Fault::Unreachable, "{e:?}"),
        }
    }
    panic!("bitmedi");
}

/// Kesim ve ardından geri alma; her isteğin yanıtı bir kez kaybolur, sonuç hep aynı kalır.
fn survives<E: Erp>(setup: &Setup, secret: &str, r: &Report, fresh: impl Fn() -> E, state: impl Fn(&E) -> Value) -> (Value, Sent, Value, Sent) {
    let undo = Report { id: format!("{}-u", r.id), kind: Event::Undone, of: r.id.clone(), report: None, ..r.clone() };
    let at = |url: &str| Setup { url: url.into(), ..setup.clone() };
    let base = Server::start(fresh());
    let own = at(&base.url);
    let (sent, done) = send(&own, secret, r, &Done::new());
    let after = state(&base.erp);
    let first = base.log().len();
    // Biten ileti yeniden gelirse hiçbir şey değişmez.
    let mut keep = |_: &Done| {};
    let again = erp::open(&own, secret).unwrap().send(r, &mut Steps::new(false, done.clone(), Done::new(), &mut keep)).unwrap();
    assert_eq!((state(&base.erp), again.names.len()), (after.clone(), sent.names.len()));
    base.log();
    let (back, _) = send(&own, secret, &undo, &done);
    let (end, second) = (state(&base.erp), base.log().len());

    let mut n = 0;
    for (count, first_part) in [(first, true), (second, false)] {
        for i in 0..count {
            for late in [false, true] {
                let s = Server::start(fresh());
                let own = at(&s.url);
                if first_part {
                    s.cut(i, late);
                }
                let (a, done) = send(&own, secret, r, &Done::new());
                assert_eq!((&a, state(&s.erp)), (&sent, after.clone()), "kesim, istek {i}, sonra: {late}");
                if first_part {
                    assert!(s.was_cut());
                } else {
                    s.cut(i, late);
                    let (b, _) = send(&own, secret, &undo, &done);
                    assert!(s.was_cut());
                    assert_eq!((&b, state(&s.erp)), (&back, end.clone()), "geri alma, istek {i}, sonra: {late}");
                }
                s.log();
                n += 1;
            }
        }
    }
    assert!(n >= 8, "{n}");
    (after, sent, end, back)
}

/// Deneme kipi: ERP'de hiçbir şey değişmez, adımlar görünür.
fn dry<E: Erp>(setup: &Setup, secret: &str, r: &Report, erp: E, state: impl Fn(&E) -> Value) -> Vec<String> {
    let s = Server::start(erp);
    let before = state(&s.erp);
    let mut keep = |_: &Done| panic!("denemede adım kaydedilmez");
    let mut steps = Steps::new(true, Done::new(), Done::new(), &mut keep);
    erp::open(&Setup { url: s.url.clone(), ..setup.clone() }, secret).unwrap().send(r, &mut steps).unwrap();
    assert_eq!(state(&s.erp), before);
    s.log();
    steps.log.iter().map(|x| x.key.clone()).collect()
}

// ---------------------------------------------------------------- ERPNext

fn erpnext() -> Setup {
    Setup { kind: Kind::Erpnext, user: sahte::erpnext::KEY.into(), group: "Sac".into(), stock: true, zone: 10_800, ..Default::default() }
}

fn erpnext_shop() -> Erpnext {
    let e = Erpnext::sample();
    e.order("MFG-WO-2026-00001", "KAPAK", 10.0, "SAC-3", 0.2);
    e.order("MFG-WO-2026-00002", "FLANS", 4.0, "SAC-3", 0.1);
    e.attach("Item", "KAPAK", "kapak.pdf", b"pdf");
    e.attach("Item", "KAPAK", "kapak.dxf", b"kapak-dxf");
    e.attach("Work Order", "MFG-WO-2026-00002", "ozel.svg", b"ozel-svg");
    e
}

fn erpnext_cut() -> Report {
    let mut parts = vec![cut("MFG-WO-2026-00001", "1", "KAPAK", "SAC-3", 3, 1, 0.75), cut("MFG-WO-2026-00002", "1", "FLANS", "SAC-3", 2, 0, 0.25)];
    parts.push(cut("", "", "", "", 1, 0, 0.0));
    report("u1", "SAC-3|Depo - A|H-771", parts)
}

#[test]
fn erpnext_orders_parts_and_stock_come_in() {
    let s = Server::start(erpnext_shop());
    let setup = Setup { url: s.url.clone(), ..erpnext() };
    let mut site = erp::open(&setup, sahte::erpnext::SECRET).unwrap();
    let h = site.hello().unwrap();
    assert_eq!((h.user.as_str(), h.version.as_str(), h.orders, h.sheets), ("lazer@ornek.test", "16.4.0", 2, Some(2)));
    let mut known = Known::default();
    let got = erp::fetch(site.as_mut(), &known).unwrap();
    let m = &got.message;
    let by = |id: &str| m.orders.iter().find(|o| o.id == id).unwrap();
    let (a, b) = (by("MFG-WO-2026-00001"), by("MFG-WO-2026-00002"));
    assert_eq!((a.lines[0].quantity, a.lines[0].part.as_str(), a.due.as_str(), a.customer.name.as_str()), (10.0, "KAPAK", "2027-01-20", "Demir A.Ş."));
    // Emre özel çizim ürünün çizimiyle karışmaz.
    assert_eq!(b.lines[0].part, "FLANS@MFG-WO-2026-00002");
    let part = |id: &str| m.parts.iter().find(|p| p.id == id).unwrap();
    assert_eq!(part("KAPAK").drawing.as_ref().unwrap().bytes.as_deref(), Some(&b"kapak-dxf"[..]));
    assert_eq!(part("FLANS@MFG-WO-2026-00002").drawing.as_ref().unwrap().name, "ozel.svg");
    assert_eq!((part("KAPAK").material.code.as_str(), part("KAPAK").material.name.as_str()), ("SAC-3", "Sac S235 3 mm 260x150"));
    let sheet = m.stock.iter().find(|s| s.heat == "H-771").unwrap();
    assert_eq!((sheet.count, sheet.unit.as_str(), sheet.id.as_str(), m.stock_complete), (100.0, "Kg", "SAC-3|Depo - A|H-771", true));
    s.log();

    // Değişmeyen emir ve çizim yeniden istenmez.
    known.orders = m.orders.iter().map(|o| (o.id.clone(), o.stamp.clone())).collect();
    known.drawings = m.parts.iter().map(|p| (p.id.clone(), p.drawing.as_ref().unwrap().stamp.clone())).collect();
    let again = erp::fetch(site.as_mut(), &known).unwrap().message;
    assert!(again.orders.is_empty() && again.parts.is_empty());
    let log = s.log();
    assert!(log.iter().all(|l| !l.contains("download_file") && !l.contains("Work Order/")), "{log:?}");

    // Değişen emir gelir; tamamlanan ve silinen emir listeden düşer.
    s.erp.edit("Work Order", "MFG-WO-2026-00001", |o| o["qty"] = json!(12.0));
    s.erp.edit("Work Order", "MFG-WO-2026-00002", |o| o["status"] = json!("Completed"));
    known.orders.insert("MFG-WO-2026-00009".into(), "eski".into());
    let m = erp::fetch(site.as_mut(), &known).unwrap().message;
    let states: Vec<_> = m.orders.iter().map(|o| (o.id.as_str(), o.state)).collect();
    assert!(states.contains(&("MFG-WO-2026-00002", State::Closed)) && states.contains(&("MFG-WO-2026-00009", State::Cancelled)), "{states:?}");
    assert_eq!(m.orders.iter().find(|o| o.state == State::Open).unwrap().lines[0].quantity, 12.0);
    assert!(m.parts.iter().all(|p| p.drawing.as_ref().unwrap().bytes.is_none()));

    // Kesimi olmayan emir, işlem seçiliyse gelmez.
    s.erp.edit("Work Order", "MFG-WO-2026-00001", |o| o["operations"] = json!([{ "operation": "Torna" }]));
    let setup = Setup { operation: "Lazer".into(), ..setup };
    assert!(erp::fetch(erp::open(&setup, sahte::erpnext::SECRET).unwrap().as_mut(), &Known::default()).unwrap().message.orders.is_empty());
    let wrong = erp::open(&setup, "yanlış").unwrap().hello().unwrap_err();
    assert_eq!(wrong.fault, Fault::Auth);
}

#[test]
fn erpnext_drafts_survive_lost_answers() {
    let r = erpnext_cut();
    let (after, sent, end, back) = survives(&erpnext(), sahte::erpnext::SECRET, &r, erpnext_shop, Erpnext::state);
    assert!(sent.draft && sent.manual.is_empty() && back.manual.is_empty());
    let list = after["Stock Entry"].as_object().unwrap();
    assert_eq!(list.len(), 2);
    let e = &list["MAT-STE-2026-00001"];
    let row = |e: &Value, i: usize| (e["items"][i]["qty"].as_f64().unwrap(), e["items"][i]["batch_no"].clone());
    // 0,9 kg'ın dörtte üçü bu emrin; bozuk parça fire olarak yazılır.
    assert_eq!((row(e, 0), row(e, 1), &e["process_loss_qty"], &e["docstatus"]), ((0.675, json!("H-771")), (3.0, Value::Null), &json!(1), &json!(0)));
    assert!(e["remarks"].as_str().unwrap().ends_with("SNP:u1"), "{e}");
    assert_eq!(after["File"].as_object().unwrap().len(), 5, "rapor emir başına bir kez");
    // Taslak stoğu değiştirmez; geri alınca taslak silinir.
    assert_eq!(after["Bin"], end["Bin"]);
    assert!(end["Stock Entry"].as_object().unwrap().is_empty());
}

#[test]
fn erpnext_posted_entries_are_cancelled_not_deleted() {
    let setup = Setup { submit: true, ..erpnext() };
    let (after, sent, end, back) = survives(&setup, sahte::erpnext::SECRET, &erpnext_cut(), erpnext_shop, Erpnext::state);
    assert!(!sent.draft && back.manual.is_empty());
    assert_eq!((&after["Work Order"]["MFG-WO-2026-00001"]["produced_qty"], &after["Bin"]["b1"]["actual_qty"]), (&json!(3.0), &json!(99.1)));
    assert_eq!((&end["Work Order"]["MFG-WO-2026-00001"]["produced_qty"], &end["Bin"]["b1"]["actual_qty"]), (&json!(0.0), &json!(100.0)));
    assert!(end["Stock Entry"].as_object().unwrap().values().all(|e| e["docstatus"] == 2));

    // Taslağı ERP'de biri onayladıysa program iptal etmez, elle bitirilmesini ister.
    let s = Server::start(erpnext_shop());
    let own = Setup { url: s.url.clone(), ..erpnext() };
    let (sent, done) = send(&own, sahte::erpnext::SECRET, &erpnext_cut(), &Done::new());
    s.erp.edit("Stock Entry", &sent.names[0], |e| e["docstatus"] = 1.into());
    let known = Known { drafts: [("u1".to_owned(), done.clone())].into(), ..Default::default() };
    assert_eq!(erp::fetch(erp::open(&own, sahte::erpnext::SECRET).unwrap().as_mut(), &known).unwrap().drafts.len(), 1, "öbür taslak duruyor");
    s.erp.edit("Stock Entry", &sent.names[1], |e| e["docstatus"] = 1.into());
    assert!(erp::fetch(erp::open(&own, sahte::erpnext::SECRET).unwrap().as_mut(), &known).unwrap().drafts.is_empty());
    let undo = Report { id: "u2".into(), kind: Event::Undone, of: "u1".into(), report: None, ..erpnext_cut() };
    let (back, _) = send(&own, sahte::erpnext::SECRET, &undo, &done);
    assert_eq!(back.manual.iter().map(|m| m.why).collect::<Vec<_>>(), [Why::Posted, Why::Posted]);
}

#[test]
fn erpnext_job_cards_take_hours_without_overlap() {
    let setup = Setup { operation: "Lazer".into(), ..erpnext() };
    let (after, sent, end, _) = survives(&setup, sahte::erpnext::SECRET, &erpnext_cut(), erpnext_shop, Erpnext::state);
    assert!(sent.draft && after["Stock Entry"].is_null());
    let card = |v: &Value, n: u32| v["Job Card"][format!("PO-JOB-MFG-WO-2026-0000{n}")].clone();
    let (a, b) = (card(&after, 1), card(&after, 2));
    assert_eq!((&a["total_completed_qty"], &a["process_loss_qty"], &b["total_completed_qty"]), (&json!(3.0), &json!(1.0), &json!(2.0)));
    // Ölçülen on dakika iki emre pay edilir; saatler yerel saattir.
    assert_eq!((&a["time_logs"][0]["from_time"], &a["time_logs"][0]["to_time"]), (&json!("2026-12-29 10:00:00"), &json!("2026-12-29 10:07:30")));
    assert_eq!((&b["time_logs"][0]["from_time"], &b["time_logs"][0]["to_time"]), (&json!("2026-12-29 10:07:30"), &json!("2026-12-29 10:10:00")));
    let a = card(&end, 1);
    assert_eq!((&a["total_completed_qty"], &a["process_loss_qty"], &a["remarks"]), (&json!(0.0), &json!(0.0), &json!("")));
}

#[test]
fn erpnext_whole_number_units_and_refusals() {
    let s = Server::start(Erpnext::sample());
    s.erp.order("WO-1", "KAPAK", 8.0, "SAC-AD", 0.25);
    s.erp.order("WO-2", "FLANS", 4.0, "SAC-AD", 0.25);
    let own = Setup { url: s.url.clone(), ..erpnext() };
    let parts = |a, b| vec![cut("WO-1", "1", "KAPAK", "SAC-AD", a, 0, 0.7), cut("WO-2", "1", "FLANS", "SAC-AD", b, 0, 0.3)];
    // Yarım plaka yazılamaz: plakanın tamamı en çok yer tutan emre düşer, öbüründe malzeme satırı kalmaz.
    let r = report("u1", "SAC-AD|Depo - A|", parts(4, 0));
    let r = Report { parts: r.parts.iter().filter(|c| c.good > 0).cloned().collect(), ..r };
    let (sent, _) = send(&own, sahte::erpnext::SECRET, &r, &Done::new());
    assert_eq!(s.erp.get("Stock Entry", &sent.names[0])["items"][0]["qty"], 1.0);
    // Sağlam parça yoksa üretim hareketi yazılamaz; kullanıcıya bırakılır.
    let r = report("u2", "SAC-AD|Depo - A|", vec![cut("WO-1", "1", "KAPAK", "SAC-AD", 0, 4, 1.0)]);
    let (sent, _) = send(&own, sahte::erpnext::SECRET, &r, &Done::new());
    assert_eq!((sent.names.len(), sent.manual[0].why), (0, Why::NoGood));
    // ERPNext'in kendi açıklaması kullanıcıya ulaşır.
    let r = report("u3", "SAC-AD|Depo - A|", vec![cut("WO-1", "1", "KAPAK", "SAC-AD", 9, 0, 1.0)]);
    let mut keep = |_: &Done| {};
    let e = erp::open(&own, sahte::erpnext::SECRET).unwrap().send(&r, &mut Steps::new(false, Done::new(), Done::new(), &mut keep)).unwrap_err();
    assert_eq!((e.fault, e.detail.as_str()), (Fault::Refused, "Quantity to Manufacture can not be greater"));
}

#[test]
fn erpnext_dry_run_only_reads() {
    let keys = dry(&erpnext(), sahte::erpnext::SECRET, &erpnext_cut(), erpnext_shop(), Erpnext::state);
    assert_eq!(keys, ["entry:MFG-WO-2026-00001", "file:MFG-WO-2026-00001", "entry:MFG-WO-2026-00002", "file:MFG-WO-2026-00002"]);
}

// ---------------------------------------------------------------- Odoo

fn odoo() -> Setup {
    Setup { kind: Kind::Odoo, group: "Hammadde / Sac".into(), stock: true, zone: 10_800, ..Default::default() }
}

fn odoo_shop() -> Odoo {
    let o = Odoo::sample();
    o.order(3, 51, 10.0, 0.2);
    o.order(4, 52, 4.0, 0.1);
    o.attach("product.template", 151, "kapak.dxf", b"kapak-dxf");
    o.attach("mrp.production", 4, "ozel.svg", b"ozel-svg");
    o
}

fn odoo_cut() -> Report {
    report("u1", "41|8|77", vec![cut("3", "1", "51", "41", 3, 1, 0.75), cut("4", "1", "52@4", "41", 2, 0, 0.25)])
}

#[test]
fn odoo_orders_parts_and_stock_come_in() {
    let s = Server::start(odoo_shop());
    let setup = Setup { url: s.url.clone(), ..odoo() };
    let mut site = erp::open(&setup, sahte::odoo::SECRET).unwrap();
    let h = site.hello().unwrap();
    assert_eq!((h.user.as_str(), h.version.as_str(), h.orders, h.sheets), ("lazer@ornek.test", "19.0", 2, Some(1)));
    let got = erp::fetch(site.as_mut(), &Known::default()).unwrap();
    let m = &got.message;
    let by = |id: &str| m.orders.iter().find(|o| o.id == id).unwrap();
    // 21.00 UTC, yerel saatle ertesi gündür.
    assert_eq!((by("3").number.as_str(), by("3").due.as_str(), by("3").customer.name.as_str()), ("WH/MO/00003", "2027-01-20", "Demir A.Ş."));
    assert_eq!((by("3").lines[0].part.as_str(), by("4").lines[0].part.as_str()), ("51", "52@4"));
    let part = |id: &str| m.parts.iter().find(|p| p.id == id).unwrap();
    assert_eq!((part("51").code.as_str(), part("51").drawing.as_ref().unwrap().bytes.as_deref()), ("KAPAK", Some(&b"kapak-dxf"[..])));
    assert_eq!((part("52@4").code.as_str(), part("52@4").material.code.as_str()), ("Flanş", "41"));
    let x = &m.stock[0];
    assert_eq!((m.stock.len(), x.count, x.heat.as_str(), x.unit.as_str(), x.id.as_str()), (1, 100.0, "H-771", "kg", "41|8|77"));

    let known = Known { orders: m.orders.iter().map(|o| (o.id.clone(), o.stamp.clone())).collect(), ..Default::default() };
    assert!(erp::fetch(site.as_mut(), &known).unwrap().message.orders.is_empty());
    s.erp.edit("mrp.production", 3, |o| o["state"] = "cancel".into());
    s.erp.edit("mrp.production", 4, |o| o["state"] = "done".into());
    let m = erp::fetch(site.as_mut(), &known).unwrap().message;
    assert_eq!(m.orders.iter().map(|o| (o.id.as_str(), o.state)).collect::<Vec<_>>(), [("3", State::Cancelled), ("4", State::Closed)]);
    assert_eq!(erp::open(&setup, "yanlış").unwrap().hello().unwrap_err().fault, Fault::Auth);
    let missing = Setup { group: "Yok".into(), ..setup };
    assert_eq!(erp::open(&missing, sahte::odoo::SECRET).unwrap().hello().unwrap_err().fault, Fault::Missing);
}

#[test]
fn odoo_quantities_survive_lost_answers() {
    let (after, sent, end, back) = survives(&odoo(), sahte::odoo::SECRET, &odoo_cut(), odoo_shop, Odoo::state);
    assert!(sent.draft && sent.manual.is_empty() && back.manual.is_empty(), "{sent:?} {back:?}");
    let (o, m) = (&after["mrp.production"]["3"], &after["stock.move"]["30"]);
    // Ölçülen tüketim reçetenin hesabının (0,6) yerine geçer.
    assert_eq!(
        (&o["qty_producing"], &m["quantity"], &m["manual_consumption"], &after["stock.move"]["40"]["quantity"]),
        (&json!(3.0), &json!(0.675), &json!(true), &json!(0.225))
    );
    let notes = after["mail.message"].as_object().unwrap();
    assert_eq!((notes.len(), after["ir.attachment"].as_object().unwrap().len()), (2, 4));
    let text = notes["500"]["body"].as_str().unwrap();
    assert!(text.contains("Kapak &amp; &lt;kova&gt;") && text.contains("SNP:u1"), "{text}");
    assert_eq!((&end["mrp.production"]["3"]["qty_producing"], &end["stock.move"]["30"]["quantity"]), (&json!(0.0), &json!(0.0)));
    assert_eq!(end["mail.message"].as_object().unwrap().len(), 4);
}

#[test]
fn odoo_closes_full_orders_only_when_asked() {
    let setup = Setup { submit: true, ..odoo() };
    let full = report("u1", "41|8|77", vec![cut("3", "1", "51", "41", 10, 0, 1.0)]);
    let (after, sent, end, back) = survives(&setup, sahte::odoo::SECRET, &full, odoo_shop, Odoo::state);
    assert!(!sent.draft);
    assert_eq!((&after["mrp.production"]["3"]["state"], &after["stock.quant"]["1"]["quantity"]), (&json!("done"), &json!(99.1)));
    // Kapanmış emir burada geri açılmaz.
    assert_eq!((back.manual[0].why, back.manual.len()), (Why::Posted, 1));
    assert_eq!(end["mrp.production"], after["mrp.production"]);

    // Reçeteden farklı tüketime izin yoksa emri burada kimse kapatmaz.
    let s = Server::start(odoo_shop());
    s.erp.edit("mrp.production", 3, |o| o["consumption"] = json!("strict"));
    let (sent, _) = send(&Setup { url: s.url.clone(), ..setup }, sahte::odoo::SECRET, &full, &Done::new());
    assert_eq!((sent.draft, sent.manual.iter().map(|m| m.why).collect::<Vec<_>>()), (true, vec![Why::Confirm]));
    assert_ne!(s.erp.get("mrp.production", 3)["state"], "done");

    // Odoo başka döküm ayırdıysa söylenir.
    let s = Server::start(odoo_shop());
    s.erp.edit("stock.move.line", 30, |l| l["lot_id"] = json!([78, "H-900"]));
    let (sent, _) = send(&Setup { url: s.url.clone(), ..odoo() }, sahte::odoo::SECRET, &odoo_cut(), &Done::new());
    assert_eq!(sent.manual.iter().map(|m| m.why).collect::<Vec<_>>(), [Why::Lot]);
}

#[test]
fn odoo_does_not_repeat_what_it_cannot_check() {
    // Yanıt kayboldu ve biri aynı anda adedi değiştirdi: ne olduğu bilinemez, kendiliğinden yinelenmez.
    let s = Server::start(odoo_shop());
    let own = Setup { url: s.url.clone(), ..odoo() };
    let r = report("u1", "41|8|77", vec![cut("3", "1", "51", "41", 3, 0, 1.0)]);
    let mut done = Done::new();
    let go = |done: &mut Done| {
        let mut keep = |_: &Done| {};
        let mut steps = Steps::new(false, std::mem::take(done), Done::new(), &mut keep);
        let got = erp::open(&own, sahte::odoo::SECRET).unwrap().send(&r, &mut steps);
        *done = steps.done;
        got
    };
    s.cut(2, true);
    assert_eq!(go(&mut done).unwrap_err().fault, Fault::Unreachable);
    assert!(s.was_cut());
    s.erp.edit("mrp.production", 3, |o| o["qty_producing"] = json!(5.0));
    assert_eq!(go(&mut done).unwrap_err().fault, Fault::Unsure);
    assert_eq!(go(&mut done).unwrap_err().fault, Fault::Unsure);
    assert_eq!(s.erp.get("mrp.production", 3)["qty_producing"], 5.0);
    // Kullanıcı "yeniden gönder" derse işaret kalkar ve o günkü sayının üstüne eklenir.
    done.retain(|k, _| !k.starts_with('~'));
    go(&mut done).unwrap();
    assert_eq!(s.erp.get("mrp.production", 3)["qty_producing"], 8.0);
}

#[test]
fn odoo_dry_run_only_reads() {
    let keys = dry(&odoo(), sahte::odoo::SECRET, &odoo_cut(), odoo_shop(), Odoo::state);
    assert_eq!(keys, ["qty:3", "material:3:41", "note:3", "qty:4", "material:4:41", "note:4"]);
}

// ---------------------------------------------------------------- Fulcrum

fn fulcrum_setup() -> Setup {
    Setup { kind: Kind::Fulcrum, stock: true, ..Default::default() }
}

fn fulcrum_shop() -> Fulcrum {
    let f = Fulcrum::sample();
    f.order(1, "KAPAK", 10.0);
    f.order(2, "FLANS", 4.0);
    sahte::lock(&f.drawings).insert("cizim-KAPAK".into(), b"kapak".to_vec());
    f
}

fn fulcrum_cut(id: &str, kind: Event) -> Report {
    let of = |n: u32, item: &str, good, scrap, share| {
        let job = fulcrum::job(n);
        let (op, make) = fulcrum::op(&job);
        cut(&job, &format!("{make}/{op}"), &format!("{:0>24}", item.to_lowercase()), "", good, scrap, share)
    };
    let mut r = report(id, "", vec![of(1, "KAPAK", 3, 1, 0.75), of(2, "FLANS", 2, 0, 0.25)]);
    r.sheet.id = "aaaaaaaaaaaaaaaaaaaaaa01|bbbbbbbbbbbbbbbbbbbbbb01|cccccccccccccccccccccc01".into();
    r.kind = kind;
    r.nest = vec![Report { nest: vec![], report: None, ..r.clone() }];
    r.remnants = vec![Rest { code: "R-1".into(), width: 260.0, height: 60.0, ..Default::default() }];
    r
}

#[test]
fn fulcrum_jobs_parts_and_stock_come_in() {
    let s = Server::start(fulcrum_shop());
    let setup = Setup { url: s.url.clone(), ..fulcrum_setup() };
    let mut site = erp::open(&setup, fulcrum::SECRET).unwrap();
    let h = site.hello().unwrap();
    assert_eq!((h.orders, h.sheets), (2, Some(1)));
    let got = erp::fetch(site.as_mut(), &Known::default()).unwrap();
    let m = &got.message;
    assert_eq!((m.orders.len(), m.orders[0].number.as_str(), m.orders[0].lines[0].quantity), (2, "Job 1", 10.0));
    let p = m.parts.iter().find(|p| p.code == "KAPAK").unwrap();
    assert_eq!((p.revision.as_str(), p.material.material.as_str(), p.material.thickness), ("A", "S235", 3.0));
    assert_eq!(p.drawing.as_ref().unwrap().bytes.as_deref(), Some(&b"kapak"[..]));
    // Çizimi indirilemeyen parça öbürlerini durdurmaz.
    assert_eq!((got.lost.len(), got.lost[0].0.as_str()), (1, "FLANS"));
    let x = &m.stock[0];
    assert_eq!((x.width, x.height, x.material.thickness, x.count), (260.0, 150.0, 3.0, 9.0));

    // Yerleştirilip listeden düşen iş izlenmeye devam eder; silinen iş vazgeçilmiştir.
    let known = Known {
        orders: m.orders.iter().map(|o| (o.id.clone(), o.stamp.clone())).chain([(fulcrum::job(7), String::new())]).collect(),
        lines: m.orders.iter().map(|o| (o.id.clone(), o.lines.iter().map(|l| l.id.clone()).collect())).collect(),
        ..Default::default()
    };
    sahte::lock(&s.erp.book).jobs.get_mut(&fulcrum::job(1)).unwrap().status = "inProgress";
    let again = erp::fetch(site.as_mut(), &known).unwrap().message;
    let of = |n| again.orders.iter().find(|o| o.id == fulcrum::job(n)).unwrap();
    assert_eq!((of(1).state, of(7).state, &of(1).stamp), (State::Open, State::Cancelled, &m.orders[0].stamp));
    s.log();
}

#[test]
fn fulcrum_nest_and_cut_survive_lost_answers() {
    let (after, sent, _, back) = survives(&fulcrum_setup(), fulcrum::SECRET, &fulcrum_cut("u1", Event::Released), fulcrum_shop, Fulcrum::state);
    assert!(sent.manual.is_empty());
    let orders = after["orders"].as_object().unwrap();
    let nest = &orders.values().next().unwrap()["nest"];
    assert_eq!((orders.len(), &nest["plates"][0]["dimensionX"], &nest["parts"][1]["quantity"]), (1, &json!(260.0), &json!(4)));
    drop(back);

    // Kesim: yerleşimi yazılmış işte.
    let shop = || {
        let f = fulcrum_shop();
        {
            let mut b = sahte::lock(&f.book);
            let jobs: Vec<Value> = [1, 2]
                .iter()
                .map(|n| {
                    let j = fulcrum::job(*n);
                    json!({ "jobId": j, "jobNumber": n, "itemToMakeId": fulcrum::op(&j).1, "jobOperationId": fulcrum::op(&j).0 })
                })
                .collect();
            let id = format!("{:024}", 7000);
            for n in [1, 2] {
                b.jobs.get_mut(&fulcrum::job(n)).unwrap().order = Some(id.clone());
            }
            b.orders.insert(id.clone(), json!({ "id": id, "step": "0000000000000000step0000", "status": "ready", "jobs": jobs, "nest": {} }));
        }
        f
    };
    let (after, sent, end, back) = survives(&fulcrum_setup(), fulcrum::SECRET, &fulcrum_cut("u2", Event::Cut), shop, Fulcrum::state);
    assert_eq!((&after["jobs"][0][1], &after["jobs"][1][1], &after["stock"]), (&json!(3.0), &json!(2.0), &json!(8.0)));
    assert_eq!((after["remnants"].as_object().unwrap().len(), after["files"].as_array().unwrap().len(), sent.manual.len()), (1, 1, 0));
    // Fulcrum'un arayüzünde üretilen adet eksiltilemez.
    assert_eq!((end, back.manual.len(), back.manual[0].why), (after, 2, Why::Undo));
}

#[test]
fn fulcrum_dry_run_only_reads() {
    let keys = dry(&fulcrum_setup(), fulcrum::SECRET, &fulcrum_cut("u1", Event::Released), fulcrum_shop(), Fulcrum::state);
    assert_eq!(keys, ["order", "nest"]);
}

// ---------------------------------------------------------------- ortak

#[test]
fn nothing_goes_to_an_unsafe_address() {
    let open = |url: &str| erp::open(&Setup { url: url.into(), ..erpnext() }, "x").err().map(|e| e.fault);
    assert_eq!(open("http://erp.ornek.com"), Some(Fault::Insecure));
    assert_eq!(open("https://ali:gizli@erp.ornek.com"), Some(Fault::Address));
    assert_eq!(open("ftp://erp"), Some(Fault::Address));
    assert_eq!((open("http://192.168.1.20:8000"), open("erp.ornek.com")), (None, None));
    // Kapalı sunucu geçici bir hatadır, ileti sırada kalır.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let e = erp::open(&Setup { url: format!("http://127.0.0.1:{port}"), ..erpnext() }, "x").unwrap().hello().unwrap_err();
    assert_eq!((e.fault, e.fault.passes()), (Fault::Unreachable, true));
}
