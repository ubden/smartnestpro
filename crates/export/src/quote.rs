//! Teklif sayfası: firma, müşteri, kalemler, toplamlar, koşullar ve imza yeri. Tutarlar hazır
//! yazı olarak gelir; burada hesap yapılmaz.
use crate::{
    frame::Paper,
    page::{BLACK, GRAY, Page, Text, WHITE, pen, wrap},
    report::Job,
    table::date,
};

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub code: String,
    pub name: String,
    pub count: String,
    pub price: String,
    pub amount: String,
}

#[derive(Clone, Debug, Default)]
pub struct Offer {
    pub number: String,
    pub date: String,
    /// Geçerliliğin son günü.
    pub until: String,
    /// Müşterinin adı; altında iletişim satırları.
    pub customer: String,
    pub address: Vec<String>,
    /// İlgili kişi.
    pub contact: String,
    pub rows: Vec<Entry>,
    /// (ad, tutar); sonuncusu genel toplamdır.
    pub totals: Vec<(String, String)>,
    pub delivery: String,
    pub payment: String,
    pub conditions: String,
}

const X: [f64; 2] = [18.0, 12.0];

pub fn quote(o: &Offer, job: &Job) -> Vec<Page> {
    let l = |tr, en, de| job.lang.of(tr, en, de);
    let paper = if job.paper.ansi() { Paper::AnsiA } else { Paper::A4 };
    let [h, w] = paper.size();
    let (x0, x1, bottom) = (X[0], w - X[1], h - 16.0);
    let accent = job.brand.accent.unwrap_or(BLACK);
    // Sütunlar: no, parça no, ad, adet, birim fiyat, tutar.
    let money = |v: &dyn Fn(&Entry) -> &str| o.rows.iter().map(|r| crate::page::width(v(r), 3.1, false)).fold(18.0, f64::max) + 4.0;
    let (amount, price, count) = (money(&|r| &r.amount), money(&|r| &r.price), money(&|r| &r.count).min(24.0));
    let code = if o.rows.iter().any(|r| !r.code.is_empty()) { 26.0 } else { 0.0 };
    let name = x1 - x0 - 9.0 - code - count - price - amount;
    let mut pages: Vec<Page> = vec![];
    let mut y = f64::INFINITY;
    let head = |p: &mut Page, first: bool, n: usize| -> f64 {
        let mut left = x0;
        if let Some(logo) = &job.brand.logo {
            let size = logo.inside(42.0, 18.0);
            p.image([x0, 12.0 + (18.0 - size[1]) / 2.0], size, logo);
            left += size[0] + 4.0;
        }
        p.text(Text::new(left, 19.0, 5.0, &job.brand.company).bold(true).within(w * 0.62 - left));
        for (i, line) in wrap(&job.brand.contact, 2.6, false, w * 0.6 - left).iter().take(3).enumerate() {
            p.text(Text::new(left, 23.6 + 3.4 * i as f64, 2.6, line).color(GRAY));
        }
        p.text(Text::new(x1, 20.0, 8.0, l("TEKLİF", "QUOTATION", "ANGEBOT")).bold(true).right());
        p.text(Text::new(x1, 25.5, 3.4, &o.number).bold(true).right());
        if n > 0 {
            p.text(Text::new(x1, 30.0, 2.6, format!("{} {}", l("Sayfa", "Page", "Seite"), n + 1)).color(GRAY).right());
        }
        p.rect(x0, 34.0, x1 - x0, 1.0, Some(accent), None);
        if !first {
            return 42.0;
        }
        // Müşteri solda, tarih bilgileri sağda.
        p.text(Text::new(x0, 42.0, 2.6, l("Müşteri", "Customer", "Kunde")).color(GRAY));
        p.text(Text::new(x0, 47.0, 4.0, &o.customer).bold(true).within(95.0));
        let mut at = 51.5;
        for line in o.address.iter().filter(|s| !s.is_empty()).flat_map(|s| wrap(s, 2.8, false, 95.0)).take(5) {
            p.text(Text::new(x0, at, 2.8, line));
            at += 3.8;
        }
        let facts = [
            (l("Tarih", "Date", "Datum"), date(&o.date, job.lang)),
            (l("Geçerlilik", "Valid until", "Gültig bis"), date(&o.until, job.lang)),
            (l("Konu", "Subject", "Betreff"), job.project.clone()),
            (
                l("Malzeme", "Material", "Material"),
                [job.material(), if job.thickness > 0.0 { format!("{} mm", job.n(job.thickness, 2)) } else { String::new() }]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
            ),
            (l("İlgili", "Contact", "Ansprechpartner"), o.contact.clone()),
        ];
        let mut right = 42.0;
        for (name, value) in facts.iter().filter(|f| !f.1.is_empty()) {
            p.text(Text::new(x1 - 70.0, right, 2.6, name).color(GRAY));
            p.text(Text::new(x1, right, 3.1, value).bold(true).right().within(50.0));
            right += 5.0;
        }
        at.max(right) + 5.0
    };
    let table_head = |p: &mut Page, y: f64| {
        p.rect(x0, y, x1 - x0, 7.0, Some([236, 239, 243]), None);
        let at = y + 4.7;
        p.text(Text::new(x0 + 7.0, at, 2.6, l("No", "No.", "Nr.")).bold(true).right());
        if code > 0.0 {
            p.text(Text::new(x0 + 9.0, at, 2.6, l("Parça no", "Part no.", "Teile-Nr.")).bold(true));
        }
        p.text(Text::new(x0 + 9.0 + code, at, 2.6, l("Açıklama", "Description", "Beschreibung")).bold(true));
        p.text(Text::new(x1 - amount - price - 1.0, at, 2.6, l("Adet", "Qty", "Menge")).bold(true).right());
        p.text(Text::new(x1 - amount - 1.0, at, 2.6, l("Birim fiyat", "Unit price", "Stückpreis")).bold(true).right());
        p.text(Text::new(x1 - 1.0, at, 2.6, l("Tutar", "Amount", "Betrag")).bold(true).right());
        y + 7.0
    };
    let open = |pages: &mut Vec<Page>, table: bool| {
        let mut p = Page::new(w, h);
        let mut y = head(&mut p, pages.is_empty(), pages.len());
        if table {
            y = table_head(&mut p, y);
        }
        pages.push(p);
        y
    };
    for (i, r) in o.rows.iter().enumerate() {
        let lines = wrap(&r.name, 3.1, false, name - 3.0);
        let tall = 4.0 * lines.len().max(1) as f64 + 2.4;
        if y + tall > bottom {
            y = open(&mut pages, true);
        }
        let Some(p) = pages.last_mut() else { continue };
        let at = y + 4.4;
        p.text(Text::new(x0 + 7.0, at, 3.1, (i + 1).to_string()).right());
        p.text(Text::new(x0 + 9.0, at, 3.1, &r.code).within((code - 2.0).max(1.0)));
        for (k, line) in lines.iter().enumerate() {
            p.text(Text::new(x0 + 9.0 + code, at + 4.0 * k as f64, 3.1, line));
        }
        p.text(Text::new(x1 - amount - price - 1.0, at, 3.1, &r.count).right());
        p.text(Text::new(x1 - amount - 1.0, at, 3.1, &r.price).right());
        p.text(Text::new(x1 - 1.0, at, 3.1, &r.amount).right());
        y += tall;
        p.line([x0, y], [x1, y], pen(0.1).color([200; 3]));
    }
    if pages.is_empty() {
        y = open(&mut pages, true);
    }
    // Toplamlar bölünmez.
    let need = 5.6 * o.totals.len() as f64 + 8.0;
    if y + need > bottom {
        y = open(&mut pages, false);
    }
    y += 3.0;
    for (i, (name, value)) in o.totals.iter().enumerate() {
        let Some(p) = pages.last_mut() else { continue };
        let last = i + 1 == o.totals.len();
        if last {
            p.rect(x1 - 82.0, y, 82.0, 7.6, Some(accent), None);
        }
        let (at, size, color) = if last { (y + 5.2, 3.8, WHITE) } else { (y + 4.0, 3.1, BLACK) };
        p.text(Text::new(x1 - 80.0, at, size, name).bold(last).color(color));
        p.text(Text::new(x1 - 2.0, at, size, value).bold(true).right().color(color));
        y += 5.6;
    }
    y += 9.0;
    let blocks = [
        (l("Teslim", "Delivery", "Lieferung"), &o.delivery),
        (l("Ödeme", "Payment", "Zahlung"), &o.payment),
        (l("Koşullar", "Terms", "Bedingungen"), &o.conditions),
    ];
    for (name, text) in blocks.into_iter().filter(|b| !b.1.trim().is_empty()) {
        for (i, line) in text.lines().flat_map(|t| if t.trim().is_empty() { vec![String::new()] } else { wrap(t, 2.9, false, x1 - x0 - 26.0) }).enumerate() {
            if y + 5.0 > bottom {
                y = open(&mut pages, false);
            }
            let Some(p) = pages.last_mut() else { continue };
            if i == 0 {
                p.text(Text::new(x0, y, 2.9, name).bold(true));
            }
            p.text(Text::new(x0 + 26.0, y, 2.9, line));
            y += 4.1;
        }
        y += 1.6;
    }
    // İmza yerleri: teklifi veren ve onaylayan müşteri.
    if y + 26.0 > bottom {
        y = open(&mut pages, false);
    }
    let count = pages.len();
    if let Some(p) = pages.last_mut() {
        let y = (y + 4.0).max(bottom - 24.0);
        for (x, name, who) in [
            (x0, l("Teklifi veren", "Issued by", "Angebot erstellt von"), job.brand.company.as_str()),
            (
                x1 - 80.0,
                l("Sipariş onayı: ad, tarih, imza", "Order approval: name, date, signature", "Auftragsbestätigung: Name, Datum, Unterschrift"),
                o.customer.as_str(),
            ),
        ] {
            p.rect(x, y, 80.0, 22.0, None, Some(pen(0.18)));
            p.text(Text::new(x + 1.5, y + 3.6, 2.4, name).color(GRAY));
            p.text(Text::new(x + 1.5, y + 20.0, 2.6, who).within(77.0));
        }
    }
    for (i, p) in pages.iter_mut().enumerate() {
        p.text(Text::new(x0, h - 8.0, 2.5, &job.brand.legal).color(GRAY).within((x1 - x0) * 0.85));
        p.text(Text::new(x1, h - 8.0, 2.5, format!("{} / {count}", i + 1)).color(GRAY).right());
    }
    pages
}
