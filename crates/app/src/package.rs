//! Ortağa üretim paketi: çizimler, belgeler, özetler ve program kurmadan açılan tek dosyalık
//! görüntüleyici aynı ZIP'te. Fiyat hiçbir zaman, müşteri adı yalnız istenirse girer.
use std::io::{Cursor, Write};

use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use snp_export::{Options, SheetOut, frame::Lang, table};
use snp_link::{sign, vault};
use zip::{DateTime, ZipWriter, write::SimpleFileOptions};

use crate::{
    App, arg, docs, kept, lock,
    messages::{Code, fail},
    project::Project,
    send::{self, At, Delivery, Place, Reply},
    settings::{Db, Settings},
    shop, targets,
};

const FORMAT: &str = "smartnestpro-paket";
const REPLY: &str = "smartnestpro-yanit";
/// Görüntüleyiciye konan en büyük plaka resmi; daha büyüğü tarayıcıyı yorar, PDF'te vardır.
const PICTURE: usize = 3 << 20;
const MOST: usize = 500 << 20;

/// Pakete ne girer?
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Contents {
    pub dxf: bool,
    pub pdf: bool,
    /// Her parçanın 1:1 DXF'i: ortak yerleşimi kendisi yapacaksa.
    pub parts: bool,
    pub drawings: bool,
    pub labels: bool,
    /// Seçili makinenin kodu; ortağın makinesi başkaysa işe yaramaz.
    pub nc: bool,
    /// Müşteri adları da yazılır.
    pub customers: bool,
}

impl Default for Contents {
    fn default() -> Self {
        Self { dxf: true, pdf: true, parts: false, drawings: false, labels: false, nc: false, customers: false }
    }
}

/// Paketin kimliği.
struct Info {
    token: String,
    revision: u32,
    replaces: Option<u32>,
    created: String,
    password: String,
    sign: bool,
}

fn anonymous(p: &mut Project) {
    p.parts.iter_mut().for_each(|x| x.tag.customer.clear());
    let used = p.released.iter_mut().flat_map(|r| &mut r.parts).chain(p.result.iter_mut().flat_map(|r| &mut r.parts));
    used.for_each(|u| u.tag.customer.clear());
}

/// Paketteki dosya adı: her ZIP açıcıda, her makinede aynı okunsun diye yalnız İngilizce harf.
fn plain(s: &str) -> String {
    snp_link::plain(&docs::safe(s)).trim_matches('_').to_owned()
}

fn make(app: &App, a: &Value, contents: &Contents, info: &Info) -> Result<Vec<u8>> {
    let mut project = app.state().project.clone();
    if !contents.customers {
        anonymous(&mut project);
    }
    let settings: Settings = lock(&app.0.db).get("settings");
    let options: Options = lock(&app.0.db).get::<Option<Options>>("output").unwrap_or_default();
    let job = docs::job(app, &project, a);
    let sheets = docs::chosen(&project, &settings, a)?;
    let lang = job.lang;
    let stem = match plain(&project.name) {
        s if s.is_empty() => lang.of("is", "job", "auftrag").to_owned(),
        s => s,
    };
    // Tek parçanın dosyası da projenin değil parçanın adını taşır.
    let alone = match &project.parts[..] {
        [p] => plain(if p.tag.code.is_empty() { &p.name } else { &p.tag.code }),
        _ => String::new(),
    };

    let mut files: Vec<(String, Vec<u8>)> = vec![];
    // Belgeler çıktı penceresindekiyle aynı yoldan üretilir; denetimleri de aynıdır.
    let mut add = |folder: &str, format: &str, separate: bool| -> Result<()> {
        let mut b = a.clone();
        (b["format"], b["separate"], b["merge"], b["final"]) = (format.into(), separate.into(), true.into(), true.into());
        for gone in ["path", "open", "preview", "parts", "options"] {
            b.as_object_mut().map(|o| o.remove(gone));
        }
        if format == "part_dxf" {
            b["options"] = serde_json::to_value(&options)?;
        }
        let out = docs::export_of(app, &project, &b)?;
        for f in out["files"].as_array().into_iter().flatten() {
            let get = |k: &str| f[k].as_str().unwrap_or_default();
            let suffix = match get("suffix") {
                "" if folder == "parts" => &alone,
                s => s.trim_start_matches('-'),
            };
            let name = [&stem, &plain(suffix)].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("-");
            // Harfler sadeleşince iki parçanın adı aynı olabilir.
            let free = (1..).map(|n| if n == 1 { format!("{folder}/{name}.{}", get("ext")) } else { format!("{folder}/{name}-{n}.{}", get("ext")) });
            let free = free.into_iter().find(|f| files.iter().all(|x| !x.0.eq_ignore_ascii_case(f))).unwrap_or_default();
            files.push((free, BASE64.decode(get("data"))?));
        }
        Ok(())
    };
    if contents.pdf {
        add("pdf", "report", false)?;
    }
    if contents.drawings {
        add("drawings", "drawings", false)?;
    }
    if contents.labels {
        add("labels", "labels", false)?;
    }
    if contents.parts {
        add("parts", "part_dxf", true)?;
    }
    if contents.nc {
        add("nc", "nc", true)?;
    }
    let named = |s: &SheetOut| plain(if s.number.is_empty() { &s.name } else { &s.number });
    let mut shown = vec![];
    for s in &sheets.sheets {
        let file = format!("dxf/{stem}-{}.dxf", named(s));
        if contents.dxf {
            files.push((file.clone(), snp_export::dxf(std::slice::from_ref(s), &options)?));
        }
        let picture = snp_export::svg(s, &Options::default());
        let count = |i: usize| s.items.iter().filter(|x| x.row == i).count();
        let parts: Vec<_> = (0..sheets.rows.len()).map(|i| (i, count(i))).filter(|c| c.1 > 0).collect();
        shown.push((s, contents.dxf.then_some(file), picture, parts));
    }
    ensure!(!files.is_empty(), fail(Code::PackageEmpty, &[]));
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let sum = |i: usize| -> usize { shown.iter().flat_map(|x| x.3.iter().filter(|c| c.0 == i).map(|c| c.1 * x.0.times.max(1))).sum() };
    let parts: Vec<Value> = sheets
        .rows
        .iter()
        .enumerate()
        .filter(|(i, _)| sum(*i) > 0)
        .map(|(i, r)| {
            json!({
                "row": i + 1, "code": r.code, "revision": r.revision, "name": r.name, "customer": r.customer, "order": r.order, "due": r.due,
                "quantity": sum(i), "width": round(r.shape.size[0]), "height": round(r.shape.size[1]), "next": r.next_op,
            })
        })
        .collect();
    let list: Vec<Value> = files.iter().map(|(n, b)| json!({ "name": n, "size": b.len(), "sha256": kept::sha(b) })).collect();
    let manifest = json!({
        "format": FORMAT,
        "version": 1,
        "program": concat!("SmartNestPro ", env!("CARGO_PKG_VERSION")),
        "token": info.token,
        "project": project.name,
        "revision": info.revision,
        "replaces": info.replaces,
        "created": info.created,
        "from": { "company": job.brand.company, "contact": job.brand.contact },
        "units": "mm",
        "material": project.material,
        "grade": project.grade,
        "thickness": project.thickness,
        "sheets": shown.iter().map(|(s, file, _, parts)| json!({
            "number": if s.number.is_empty() { &s.name } else { &s.number }, "released": !s.number.is_empty(), "times": s.times.max(1), "code": s.code, "heat": s.heat,
            "width": round(s.width), "height": round(s.height), "file": file,
            "parts": parts.iter().map(|(i, n)| json!({ "row": i + 1, "count": n })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "parts": parts,
        "files": list,
    });
    // İmza özet listesine atılır; liste bütün dosyaları kapsar.
    let seal = if info.sign { signer(app)? } else { None };
    let pictures: Vec<_> = shown.iter().map(|x| x.2.as_str()).collect();
    let print = seal.as_ref().and_then(|k| Some(sign::sign(k, b"")?.print));
    files.push((
        lang.of("ONCE-BUNU-AC.html", "OPEN-THIS-FIRST.html", "ZUERST-OEFFNEN.html").into(),
        viewer(&manifest, &pictures, print.as_deref(), lang).into_bytes(),
    ));
    files.push(("manifest.json".into(), serde_json::to_vec_pretty(&manifest)?));
    let sums: String = files.iter().map(|(n, b)| format!("{}  {n}\n", kept::sha(b))).collect();
    if let Some(s) = seal.and_then(|k| sign::sign(&k, sums.as_bytes())) {
        files.push(("SHA256SUMS.sig".into(), s.signature.into_bytes()));
        files.push(("signing-key.pub".into(), s.key.into_bytes()));
    }
    files.push(("SHA256SUMS".into(), sums.into_bytes()));
    ensure!(files.iter().map(|f| f.1.len()).sum::<usize>() < MOST, fail(Code::PackageBig, &[]));
    pack(&files, info)
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn pack(files: &[(String, Vec<u8>)], info: &Info) -> Result<Vec<u8>> {
    let n = |r: std::ops::Range<usize>| info.created.get(r).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
    let time = DateTime::from_date_and_time(info.created.get(..4).and_then(|y| y.parse().ok()).unwrap_or(1980), n(5..7), n(8..10), n(11..13), n(14..16), 0);
    let options = SimpleFileOptions::default().last_modified_time(time.unwrap_or_default());
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for (name, bytes) in files {
        #[cfg(not(target_family = "wasm"))]
        if !info.password.is_empty() {
            zip.start_file(name.as_str(), options.with_aes_encryption(zip::AesMode::Aes256, &info.password))?;
            zip.write_all(bytes)?;
            continue;
        }
        zip.start_file(name.as_str(), options)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Firmanın imza anahtarı; ilk kullanımda üretilir, yalnız kasada durur.
fn signer(app: &App) -> Result<Option<String>> {
    let name: String = lock(&app.0.db).get("signing");
    if let Some(key) = vault::get(&name) {
        return Ok(Some(key));
    }
    let key = sign::create();
    let (name, _) = send::hide(&name, Some(&key));
    lock(&app.0.db).set("signing", &name)?;
    Ok(Some(key))
}

// ---------------------------------------------------------------- görüntüleyici

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

const STYLE: &str = "*{box-sizing:border-box}body{font:15px/1.5 system-ui,sans-serif;color:#1c2024;background:#f4f5f7;margin:0}main{max-width:1080px;margin:0 auto;padding:24px 16px 64px}
header{border-bottom:3px solid #d9480f;padding-bottom:12px;margin-bottom:20px}h1{font-size:26px;margin:0;overflow-wrap:anywhere}h2{font-size:18px;margin:32px 0 10px}
.rev{display:inline-block;background:#1c2024;color:#fff;border-radius:4px;padding:2px 10px;font-weight:600}.warn{background:#fff3bf;border-left:4px solid #f08c00;padding:8px 12px;margin:12px 0}
dl{display:grid;grid-template-columns:repeat(auto-fit,minmax(160px,1fr));gap:12px;margin:0}dt{color:#5b6470;font-size:13px}dd{margin:0;font-weight:600;overflow-wrap:anywhere}
.box{background:#fff;border:1px solid #d5d9de;border-radius:6px;padding:14px;margin-bottom:14px}.box h3{margin:0 0 4px;font-size:16px}.box p{margin:0 0 8px}
svg{display:block;width:100%;height:auto;max-height:70vh;background:#fff;overflow:visible}svg path,svg polygon{stroke-width:1.2;vector-effect:non-scaling-stroke}
.wide{overflow-x:auto}table{border-collapse:collapse;width:100%;background:#fff}th,td{border:1px solid #d5d9de;padding:6px 8px;text-align:left}th{background:#eceef1;font-size:13px}td.n{text-align:right;font-variant-numeric:tabular-nums}
code{font:12px ui-monospace,Consolas,monospace;overflow-wrap:anywhere}label{display:block;margin-bottom:10px}input,textarea{display:block;width:100%;font:inherit;padding:8px;border:1px solid #8b949e;border-radius:4px}
button{font:inherit;font-weight:600;background:#d9480f;color:#fff;border:0;border-radius:4px;padding:10px 18px;cursor:pointer}button:hover{background:#bf3f0c}:focus-visible{outline:3px solid #228be6;outline-offset:2px}
@media print{body{background:#fff}form{display:none}.box{break-inside:avoid}}";

/// Yalnız yanıt dosyasını indirir; ağa bağlanmaz, zaten güvenlik kuralı izin vermez.
const SCRIPT: &str = "const d=JSON.parse(document.getElementById('veri').textContent),f=document.querySelector('form');
f.addEventListener('submit',e=>{e.preventDefault();const t=new Date(),p=n=>String(n).padStart(2,'0');
const r={format:d.reply,version:1,token:d.token,project:d.project,revision:d.revision,by:f.by.value.trim(),note:f.note.value.trim(),at:`${t.getFullYear()}-${p(t.getMonth()+1)}-${p(t.getDate())} ${p(t.getHours())}:${p(t.getMinutes())}`};
const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([JSON.stringify(r,null,2)],{type:'application/json'}));a.download=d.file;a.click();document.getElementById('son').hidden=false});";

fn viewer(m: &Value, pictures: &[&str], print: Option<&str>, lang: Lang) -> String {
    let l = |tr: &str, en: &str, de: &str| lang.of(tr, en, de).to_owned();
    let text = |v: &Value| esc(v.as_str().unwrap_or_default());
    let number = |v: &Value, digits: u8| table::number(v.as_f64().unwrap_or(0.0), digits, lang);
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let revision = m["revision"].as_u64().unwrap_or(1);
    let from: Vec<_> = [&m["from"]["company"], &m["from"]["contact"]].into_iter().map(text).filter(|v| !v.is_empty()).collect();
    let from = if from.is_empty() { String::new() } else { format!("<p>{}</p>", from.join(" · ")) };
    let mut b = format!(
        "<header><h1>{}</h1><p><span class=\"rev\">{} {revision}</span> {}</p>{from}</header>",
        text(&m["project"]),
        l("Revizyon", "Revision", "Revision"),
        esc(&table::date(m["created"].as_str().unwrap_or_default().get(..10).unwrap_or_default(), lang)),
    );
    if let Some(old) = m["replaces"].as_u64() {
        let say = l(
            "Bu paket {n}. revizyonun yerine geçer. Eskisini kullanma.",
            "This package replaces revision {n}. Do not use the old one.",
            "Dieses Paket ersetzt Revision {n}. Verwenden Sie die alte nicht mehr.",
        );
        b += &format!("<p class=\"warn\">{}</p>", esc(&say.replace("{n}", &old.to_string())));
    }
    if list(&m["sheets"]).iter().any(|s| s["released"] == false) {
        let say = l(
            "Bu pakette daha yayımlanmamış plaka var; yerleşim değişebilir.",
            "This package holds sheets that are not released yet; the nesting may still change.",
            "Dieses Paket enthält noch nicht freigegebene Platten; das Nesting kann sich noch ändern.",
        );
        b += &format!("<p class=\"warn\">{}</p>", esc(&say));
    }
    let sheets: u64 = list(&m["sheets"]).iter().filter_map(|s| s["times"].as_u64()).sum();
    let pieces: u64 = list(&m["parts"]).iter().filter_map(|p| p["quantity"].as_u64()).sum();
    let material = [m["material"].as_str(), m["grade"].as_str()].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let facts = [
        (l("Malzeme", "Material", "Material"), material),
        (
            l("Kalınlık", "Thickness", "Dicke"),
            if m["thickness"].as_f64().unwrap_or(0.0) > 0.0 { format!("{} mm", number(&m["thickness"], 2)) } else { "-".into() },
        ),
        (l("Plaka", "Sheets", "Platten"), sheets.to_string()),
        (l("Parça adedi", "Pieces", "Teile"), pieces.to_string()),
        (l("Ölçü birimi", "Units", "Maßeinheit"), "mm (1:1)".into()),
    ];
    b += "<dl class=\"box\">";
    facts.iter().for_each(|(k, v)| b += &format!("<div><dt>{}</dt><dd>{}</dd></div>", esc(k), esc(v)));
    b += &format!("</dl><h2>{}</h2>", l("Plakalar", "Sheets", "Platten"));
    for (s, picture) in list(&m["sheets"]).iter().zip(pictures) {
        b += &format!(
            "<section class=\"box\"><h3>{} {}{}</h3><p>{} × {} mm",
            l("Plaka", "Sheet", "Platte"),
            text(&s["number"]),
            match s["times"].as_u64() {
                Some(n) if n > 1 => format!(" · {n}×"),
                _ => String::new(),
            },
            number(&s["width"], 1),
            number(&s["height"], 1)
        );
        for (name, key) in [(l("Plaka kodu", "Sheet code", "Plattencode"), "code"), (l("Döküm no", "Heat no.", "Schmelze-Nr."), "heat")] {
            if s[key].as_str().is_some_and(|v| !v.is_empty()) {
                b += &format!(" · {name}: {}", text(&s[key]));
            }
        }
        if s["file"].is_string() {
            b += &format!(" · <a href=\"{0}\">{0}</a>", text(&s["file"]));
        }
        b += "</p>";
        if picture.len() > PICTURE {
            b += &format!(
                "<p>{}</p>",
                l(
                    "Resim bu sayfa için çok büyük; PDF'e bak.",
                    "The picture is too large for this page; see the PDF.",
                    "Das Bild ist für diese Seite zu groß; siehe PDF."
                )
            );
        } else {
            b += picture.split_once("?>").map_or(picture, |x| x.1);
        }
        b += "</section>";
    }
    let customers = list(&m["parts"]).iter().any(|p| p["customer"].as_str().is_some_and(|c| !c.is_empty()));
    let mut head = vec![l("No", "No.", "Nr."), l("Parça no", "Part number", "Teilenummer"), l("Rev.", "Rev.", "Rev."), l("Ad", "Name", "Name")];
    if customers {
        head.push(l("Müşteri", "Customer", "Kunde"));
    }
    head.extend([
        l("İş emri", "Work order", "Arbeitsauftrag"),
        l("Adet", "Quantity", "Anzahl"),
        l("Ölçü (mm)", "Size (mm)", "Maß (mm)"),
        l("Sonraki işlem", "Next operation", "Nächster Arbeitsgang"),
    ]);
    b += &format!("<h2>{}</h2><div class=\"wide\"><table><tr>", l("Parçalar", "Parts", "Teile"));
    head.iter().for_each(|h| b += &format!("<th>{}</th>", esc(h)));
    b += "</tr>";
    for p in list(&m["parts"]) {
        b += &format!("<tr><td class=\"n\">{}</td><td>{}</td><td>{}</td><td>{}</td>", p["row"], text(&p["code"]), text(&p["revision"]), text(&p["name"]));
        if customers {
            b += &format!("<td>{}</td>", text(&p["customer"]));
        }
        b += &format!(
            "<td>{}</td><td class=\"n\">{}</td><td class=\"n\">{} × {}</td><td>{}</td></tr>",
            text(&p["order"]),
            p["quantity"],
            number(&p["width"], 2),
            number(&p["height"], 2),
            text(&p["next"])
        );
    }
    b += &format!(
        "</table></div><h2>{}</h2><div class=\"wide\"><table><tr><th>{}</th><th>{}</th><th>SHA-256</th></tr>",
        l("Dosyalar", "Files", "Dateien"),
        l("Ad", "Name", "Name"),
        l("Boy (KB)", "Size (KB)", "Größe (KB)")
    );
    for f in list(&m["files"]) {
        let kb = (f["size"].as_f64().unwrap_or(0.0) / 1024.0).ceil();
        b += &format!("<tr><td><a href=\"{0}\">{0}</a></td><td class=\"n\">{kb}</td><td><code>{1}</code></td></tr>", text(&f["name"]), text(&f["sha256"]));
    }
    b += "</table></div>";
    if let Some(print) = print {
        let say = l(
            "Paket imzalı. Anahtarın parmak izini gönderenle bir kez karşılaştır:",
            "This package is signed. Compare the key's fingerprint with the sender once:",
            "Dieses Paket ist signiert. Vergleichen Sie den Fingerabdruck des Schlüssels einmal mit dem Absender:",
        );
        b += &format!(
            "<p>{say} <code>{}</code><br><code>ssh-keygen -Y check-novalidate -n smartnestpro -s SHA256SUMS.sig &lt; SHA256SUMS</code></p>",
            esc(print)
        );
    }
    let safe = plain(m["project"].as_str().unwrap_or_default());
    b += &format!(
        "<h2>{}</h2><form class=\"box\"><p>{}</p><label>{}<input name=\"by\" maxlength=\"80\" required></label><label>{}<textarea name=\"note\" maxlength=\"500\" rows=\"3\"></textarea></label><button>{}</button><p id=\"son\" hidden role=\"status\">{}</p></form>",
        l("Teslim alındı bildirimi", "Confirm receipt", "Empfang bestätigen"),
        esc(&l(
            "Bu sayfa internete bağlanmaz. Düğme küçük bir yanıt dosyası indirir; onu gönderene e-postayla geri yolla.",
            "This page does not connect to the internet. The button downloads a small reply file; send it back to the sender by e-mail.",
            "Diese Seite stellt keine Internetverbindung her. Die Schaltfläche lädt eine kleine Antwortdatei herunter; senden Sie sie per E-Mail an den Absender zurück."
        )),
        l("Adın", "Your name", "Ihr Name"),
        l("Not (isteğe bağlı)", "Note (optional)", "Notiz (optional)"),
        l("Teslim aldım, yanıt dosyasını indir", "Received, download the reply file", "Erhalten, Antwortdatei herunterladen"),
        esc(&l(
            "Yanıt dosyası indirildi. Gönderene geri yolla.",
            "The reply file was downloaded. Send it back to the sender.",
            "Die Antwortdatei wurde heruntergeladen. Senden Sie sie an den Absender zurück."
        )),
    );
    let data = json!({ "reply": REPLY, "token": m["token"], "project": m["project"], "revision": revision, "file": format!("{}-{safe}-r{revision}.json", l("yanit", "reply", "antwort")) });
    let hash = BASE64.encode(Sha256::digest(SCRIPT));
    format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'sha256-{hash}'; base-uri 'none'; form-action 'none'\"><meta name=\"referrer\" content=\"no-referrer\"><meta name=\"viewport\" content=\"width=device-width\"><title>{} · {} {revision}</title><style>{STYLE}</style></head><body><main>{b}</main><script type=\"application/json\" id=\"veri\">{}</script><script>{SCRIPT}</script></body></html>\n",
        lang.code(),
        text(&m["project"]),
        l("Revizyon", "Revision", "Revision"),
        data.to_string().replace('<', "\\u003c"),
    )
}

// ---------------------------------------------------------------- komutlar

/// Bu projenin bu hedefe giden paketlerinin en son revizyonu ve ortağın elindeki.
fn before(db: &Db, uid: &str, place: Option<Place>) -> Result<(u32, Option<u32>)> {
    let all: Vec<_> = send::select(db.sql(), "WHERE json_extract(json, '$.what') = 'package'", [])?
        .into_iter()
        .filter(|d| d.uid == uid && place.is_none_or(|p| p == d.place))
        .collect();
    let sent = all.iter().filter(|d| d.state == "sent").map(|d| d.revision).max();
    Ok((all.iter().map(|d| d.revision).max().unwrap_or(0) + 1, sent))
}

/// Dosyaya kaydedilen paket (`export`, `package`): ortağa USB'yle veya başka yoldan verilir.
pub fn file(app: &App, a: &Value) -> Result<(String, Vec<u8>)> {
    let contents: Contents = arg(a, "contents")?;
    let place = Place { at: At::Target, id: 0 };
    let (uid, name) = {
        let s = app.state();
        (s.project.uid.clone(), docs::safe(&s.project.name))
    };
    let (revision, replaces, created) = {
        let db = lock(&app.0.db);
        let (r, old) = before(&db, &uid, Some(place))?;
        (r, old, shop::now(db.sql())?)
    };
    let info =
        Info { token: token(app)?, revision, replaces, created, password: a["zip_password"].as_str().unwrap_or_default().into(), sign: a["sign"] == true };
    let bytes = make(app, a, &contents, &info)?;
    if docs::real(a) {
        let d = Delivery { place, what: "package".into(), name: format!("{name}-r{revision}.zip"), project: name.clone(), uid, ..record(&info, &bytes) };
        done(&lock(&app.0.db), d)?;
    }
    Ok((format!("-r{revision}"), bytes))
}

fn record(info: &Info, bytes: &[u8]) -> Delivery {
    Delivery {
        sha: kept::sha(bytes),
        token: info.token.clone(),
        revision: info.revision,
        size: bytes.len(),
        created: info.created.clone(),
        ..Default::default()
    }
}

/// Bizim taşımadığımız paket: geçmişte görünür, "gönderildi" sayılmaz.
fn done(db: &Db, mut d: Delivery) -> Result<()> {
    d.draft = true;
    d.done = Some(d.created.clone());
    send::add(db.sql(), &mut d)?;
    send::save(db.sql(), &d, "sent", 0)
}

fn token(app: &App) -> Result<String> {
    // Tarayıcıda da çalışan tek rastgele kaynak veritabanıdır.
    Ok(lock(&app.0.db).sql().query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?)
}

/// `send.package {target, sheets?, date, number, mail?}`: paketi üretir ve sıraya koyar; `mail` ise
/// e-posta taslağı olarak açar.
pub fn send(app: &App, a: &Value) -> Result<()> {
    let id: i64 = arg(a, "target")?;
    let place = Place { at: At::Target, id };
    let (t, uid, project) = {
        let t = targets::get(lock(&app.0.db).sql(), id)?;
        let s = app.state();
        (t, s.project.uid.clone(), s.project.name.clone())
    };
    let mail = a["mail"] == true;
    ensure!(mail || t.link.ready(), fail(Code::LinkNone, &[&t.name]));
    let password = if t.lock.is_empty() { String::new() } else { vault::get(&t.lock).ok_or_else(|| fail(Code::ZipPassword, &[&t.name]))? };
    let (revision, replaces, created) = {
        let db = lock(&app.0.db);
        let (r, old) = before(&db, &uid, Some(place))?;
        (r, old, shop::now(db.sql())?)
    };
    let info = Info { token: token(app)?, revision, replaces, created, password, sign: t.sign };
    let bytes = make(app, a, &t.contents, &info)?;
    let stem = plain(&project);
    let name = format!("{}-r{revision}.zip", if stem.is_empty() { "SmartNestPro" } else { &stem });
    let mut d = Delivery {
        place,
        place_name: t.name.clone(),
        what: "package".into(),
        name: name.clone(),
        project: project.clone(),
        uid: uid.clone(),
        ..record(&info, &bytes)
    };
    if mail {
        let dir = app.0.config.data.join("posta");
        // Önceki taslak posta programında açık olabilir; silinemeyen kalır.
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.eml", name.trim_end_matches(".zip")));
        let lang = lock(&app.0.db).get::<Settings>("settings").lang();
        std::fs::write(&path, draft(&t, &project, &name, revision, !info.password.is_empty(), &bytes, lang))?;
        done(&lock(&app.0.db), d)?;
        if a["show"] != false {
            docs::show(&path)?;
        }
        return Ok(());
    }
    {
        let db = lock(&app.0.db);
        let tx = db.sql().unchecked_transaction()?;
        // Daha gitmemiş eski revizyonun yerine yenisi geçer.
        for old in
            send::select(db.sql(), "WHERE state IN ('waiting', 'failed')", [])?.iter().filter(|o| o.place == place && o.uid == uid && o.what == "package")
        {
            send::save(db.sql(), old, "cancelled", 0)?;
        }
        kept::store(db.sql(), &bytes)?;
        send::add(db.sql(), &mut d)?;
        kept::sweep(db.sql())?;
        tx.commit()?;
    }
    app.dispatch()
}

/// Posta programının "yeni ileti" olarak açtığı dosya. Alıcıyı ve metni kullanıcı görür, kendisi yollar.
fn draft(t: &targets::Target, project: &str, name: &str, revision: u32, locked: bool, zip: &[u8], lang: Lang) -> String {
    let wrap = |b: &[u8]| BASE64.encode(b).as_bytes().chunks(76).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("\r\n");
    let word = |s: &str| {
        // Başlık satırında sözcük başına en çok 75 harf; UTF-8 karakter ortadan bölünmez.
        let mut out = vec![String::new()];
        for c in s.chars().filter(|c| !c.is_control()) {
            if out.last().is_some_and(|l| l.len() + c.len_utf8() > 42) {
                out.push(String::new());
            }
            out.last_mut().expect("en az bir öğe").push(c);
        }
        out.iter().map(|w| format!("=?UTF-8?B?{}?=", BASE64.encode(w))).collect::<Vec<_>>().join("\r\n ")
    };
    let l = |tr: &str, en: &str, de: &str| lang.of(tr, en, de).to_owned();
    let subject = format!("{project} · {} {revision}", l("Revizyon", "Revision", "Revision"));
    let mut body = l(
        "Merhaba,\r\n\r\nÜretim paketi ektedir. ZIP'i klasöre çıkar ve ONCE-BUNU-AC.html dosyasını tarayıcıda aç; program kurman gerekmez. Sayfanın sonundaki düğmeyle teslim aldığını bildirebilirsin.\r\n",
        "Hello,\r\n\r\nThe production package is attached. Extract the ZIP to a folder and open OPEN-THIS-FIRST.html in your browser; no program is needed. The button at the end of the page confirms receipt.\r\n",
        "Guten Tag,\r\n\r\nim Anhang finden Sie das Produktionspaket. Entpacken Sie die ZIP-Datei in einen Ordner und öffnen Sie ZUERST-OEFFNEN.html im Browser; ein Programm ist nicht nötig. Mit der Schaltfläche am Ende der Seite bestätigen Sie den Empfang.\r\n",
    );
    if locked {
        body += &l(
            "\r\nZIP parolalıdır; parolayı ayrıca, başka bir yoldan ileteceğim. Açmak için 7-Zip gibi bir program gerekir.\r\n",
            "\r\nThe ZIP is protected with a password, which I will send separately by another channel. You need a program such as 7-Zip to open it.\r\n",
            "\r\nDie ZIP-Datei ist mit einem Kennwort geschützt, das ich getrennt auf anderem Weg sende. Zum Öffnen brauchen Sie ein Programm wie 7-Zip.\r\n",
        );
    }
    let to: String = t.mail.chars().filter(|c| !c.is_control()).collect();
    let coded: String =
        name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    let line = "=_SmartNestPro_paket";
    format!(
        "To: {to}\r\nSubject: {}\r\nX-Unsent: 1\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"{line}\"\r\n\r\n--{line}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--{line}\r\nContent-Type: application/zip\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename*=UTF-8''{coded}\r\n\r\n{}\r\n--{line}--\r\n",
        word(&subject),
        wrap(body.as_bytes()),
        wrap(zip),
    )
}

/// `send.labels {target, data}`: hazır ZPL ağ yazıcısına gider.
pub fn labels(app: &App, a: &Value) -> Result<()> {
    let id: i64 = arg(a, "target")?;
    let bytes = BASE64.decode(arg::<String>(a, "data")?).unwrap_or_default();
    ensure!(bytes.trim_ascii_start().starts_with(b"^XA"), fail(Code::LabelCount, &[&0]));
    let token = token(app)?;
    {
        let db = lock(&app.0.db);
        let t = targets::get(db.sql(), id)?;
        ensure!(t.link.ready(), fail(Code::LinkNone, &[&t.name]));
        let sha = kept::store(db.sql(), &bytes)?;
        let count = bytes.windows(3).filter(|w| *w == b"^XA").count();
        // Her baskı ayrı iştir: art arda gelen iki baskı birbirinin yerine geçmez.
        let name = format!("{}-{}.zpl", a["name"].as_str().map(docs::safe).filter(|n| !n.is_empty()).unwrap_or_else(|| "etiket".into()), &token[..6]);
        let project = a["name"].as_str().unwrap_or_default().chars().take(80).collect();
        send::add(
            db.sql(),
            &mut Delivery {
                sha,
                place: Place { at: At::Target, id },
                place_name: t.name,
                what: "labels".into(),
                name,
                project,
                revision: count as u32,
                size: bytes.len(),
                ..Default::default()
            },
        )?;
    }
    app.dispatch()
}

/// Ortağın yanıt dosyası: hangi paketi teslim aldığını geçmişe yazar.
pub fn reply(app: &App, data: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(data.trim_start_matches('\u{feff}')).unwrap_or_default();
    let token = v["token"].as_str().unwrap_or_default();
    ensure!(v["format"] == REPLY && token.len() == 32, fail(Code::ReplyUnknown, &[]));
    let db = lock(&app.0.db);
    let mut d = send::select(db.sql(), "WHERE json_extract(json, '$.token') = ?1", [token])?.pop().ok_or_else(|| fail(Code::ReplyUnknown, &[]))?;
    let clean = |k: &str, most: usize| v[k].as_str().unwrap_or_default().chars().filter(|c| !c.is_control() || *c == '\n').take(most).collect::<String>();
    d.reply = Some(Reply { by: clean("by", 80), at: clean("at", 20), note: clean("note", 500) });
    let state = d.state.clone();
    send::save(db.sql(), &d, &state, 0)?;
    // Ortak eski revizyonu onayladıysa yenisi elinde olmayabilir.
    let newest = before(&db, &d.uid, Some(d.place))?.1.unwrap_or(d.revision);
    Ok(json!({ "delivery": d, "newest": newest }))
}
