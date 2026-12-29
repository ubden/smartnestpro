//! Faz 3 kapısı: her sektörün örnek işi gerçek motorlarla yerleştirilir ve sonucu elle hesapla denetlenir.
// Kimlikler sayı ve yazı olarak karşılaştırılıyor; `Value == str` başka bir şey sorar.
#![allow(clippy::cmp_owned)]
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use snp_app::{App, Config, Tools, sectors};

fn worker() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let name = format!("sunucu{}", std::env::consts::EXE_SUFFIX);
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("sunucu örneği derlenmemiş")
}

struct Shop(App, PathBuf);

impl Shop {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sektor-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(App::new(Config { exe: worker(), tools: Tools::vendor(), data: dir.join("veri") }).unwrap(), dir)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.0.call(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn view(&self) -> Value {
        self.call("project.get", json!({}))
    }

    /// Ayarların bir bölümünü değiştirir.
    fn settings(&self, change: impl FnOnce(&mut Value)) {
        let mut s = self.call("boot", json!({}))["settings"].clone();
        change(&mut s);
        self.call("settings.set", json!({ "settings": s }));
    }

    fn nest(&self, change: impl FnOnce(&mut Value)) {
        let mut n = self.view()["nest"].clone();
        change(&mut n);
        self.call("nest.set", json!({ "nest": n }));
    }

    fn solve(&self) -> Value {
        self.call("nest.start", json!({}));
        let t = Instant::now();
        loop {
            let p = self.call("nest.poll", json!({ "since": 0 }));
            if p["search"]["running"] == false {
                assert_eq!(p["search"]["failed"], Value::Null, "{}", p["search"]);
                return p["view"].clone();
            }
            assert!(t.elapsed() < Duration::from_secs(120), "{}", p["search"]);
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// Örneği açar, yerleştirir, her parçanın yerleştiğini ve çıktının verildiğini denetler.
    fn sample(&self, id: &str, seconds: f64) -> Value {
        self.call("sample.open", json!({ "sample": id }));
        self.nest(|n| n["seconds"] = seconds.into());
        let v = self.solve();
        let want: u64 = v["parts"].as_array().unwrap().iter().map(|p| p["quantity"].as_u64().unwrap()).sum();
        let m = &v["result"]["metrics"];
        println!(
            "{id}: {}/{want} parça, {} plaka, verim {:.1}, motor {}, kanıt {}",
            m["placed_parts"],
            m["sheets_used"],
            m["utilization"].as_f64().unwrap() * 100.0,
            v["result"]["engine"],
            v["result"]["proof"]
        );
        assert_eq!((m["placed_parts"].as_u64(), v["missing"].as_array().unwrap().len()), (Some(want), 0), "{id}: {}", v["missing"]);
        // DXF çıktısı gerçek eğrilerle son denetimden geçer.
        let out = self.1.join(format!("{id}.dxf"));
        self.call("export", json!({ "format": "dxf", "path": out }));
        assert!(std::fs::metadata(&out).unwrap().len() > 1000);
        v
    }

    fn part<'a>(&self, v: &'a Value, code: &str) -> &'a Value {
        v["parts"].as_array().unwrap().iter().find(|p| p["tag"]["code"] == code).unwrap_or_else(|| panic!("{code}"))
    }
}

impl Shop {
    /// Belgeyi üretir; `SNP_BELGE` klasörü verilmişse gözle bakmak için oraya da yazar.
    fn document(&self, name: &str, mut args: Value) -> Vec<Vec<u8>> {
        use base64::Engine as _;
        args["date"] = "2026-12-26".into();
        let out = self.call("export", args);
        let files: Vec<Vec<u8>> =
            out["files"].as_array().unwrap().iter().map(|f| base64::prelude::BASE64_STANDARD.decode(f["data"].as_str().unwrap()).unwrap()).collect();
        if let Some(dir) = std::env::var_os("SNP_BELGE") {
            for (i, f) in files.iter().enumerate() {
                let ext = out["files"][i]["ext"].as_str().unwrap();
                std::fs::write(Path::new(&dir).join(format!("{name}-{i}.{ext}")), f).unwrap();
            }
        }
        files
    }
}

fn close(a: &Value, b: f64) {
    let a = a.as_f64().unwrap_or_else(|| panic!("{a} sayı değil"));
    assert!((a - b).abs() < 1e-6, "{a} ≠ {b}");
}

/// Yarım kuruş yukarı.
fn cents(v: f64) -> f64 {
    (v * 100.0 + 1e-6).round() / 100.0
}

/// Ayar paketleri: her sektörün her makinesi geçerli ayar verir, fiyatlar ve kendi malzemeler kalır.
#[test]
fn ayar_paketleri() {
    let s = Shop::new("ayar");
    let mut own = s.call("boot", json!({}))["settings"].clone();
    own["materials"] =
        json!([{ "name": "Özel alaşım", "density": 8.1 }, { "name": "MDF", "density": 0.75, "prices": [{ "value": 210.0, "per": "m2", "thickness": 18.0 }] }]);
    own["process"]["hourly"] = 900.0.into();
    for k in s.call("sector.list", json!({})).as_array().unwrap() {
        for m in k["machines"].as_array().unwrap() {
            let got = s.call("sector.apply", json!({ "settings": own, "sector": k["id"], "machine": m }));
            s.call("settings.set", json!({ "settings": got }));
            assert_eq!((&got["sector"], &got["machine"], got["process"]["hourly"].as_f64()), (&k["id"], m, Some(900.0)));
            assert!(got["materials"].as_array().unwrap().iter().any(|m| m["name"] == "Özel alaşım"));
        }
    }
    let wood = s.call("sector.apply", json!({ "settings": own, "sector": "wood", "machine": "saw" }));
    assert_eq!((wood["nest"]["method"].as_str(), wood["nest"]["rule"]["rotation"]["kind"].as_str()), (Some("saw"), Some("grain")));
    let mdf = wood["materials"].as_array().unwrap().iter().find(|m| m["name"] == "MDF").unwrap();
    assert_eq!((mdf["prices"][0]["value"].as_f64(), mdf["thicknesses"].as_array().unwrap().len()), (Some(210.0), 7));
    assert_eq!(sectors::ALL.len(), 10);
}

/// Serbest kesim yapan sektörler: gerçek şekil, delik, büküm çizgisi, damar.
#[test]
fn sac_makine_havalandirma_mutfak() {
    let s = Shop::new("sac");
    for id in ["mixed", "metal", "machine", "duct"] {
        let v = s.sample(id, 4.0);
        assert_eq!(v["nest"]["method"], "shape");
        // Çok şekilli iş: her çizim ayrı bir şekildir ve hiçbiri uyarı vermez.
        if id == "mixed" {
            let codes: std::collections::HashSet<_> = v["parts"].as_array().unwrap().iter().map(|p| p["tag"]["code"].as_str().unwrap()).collect();
            assert_eq!(codes.len(), 21);
            assert!(v["files"].as_array().unwrap().iter().all(|f| f["issues"].as_array().is_none_or(Vec::is_empty)), "{}", v["files"]);
        }
    }
    let v = s.sample("kitchen", 4.0);
    // Satine yönü: hiçbir parça çeyrek dönmez.
    for p in v["result"]["layout"]["placements"].as_array().unwrap() {
        let a = p["transform"]["rotation_radians"].as_f64().unwrap();
        assert!(a.sin().abs() < 1e-9 && p["transform"]["mirrored"] != true, "{a}");
    }
}

#[test]
fn tabela_tas_hobi() {
    let s = Shop::new("tabela");
    s.sample("sign", 4.0);
    s.document("tabela-foy", json!({ "format": "report" }));
    s.sample("stone", 5.0);
    let v = s.sample("hobby", 4.0);
    // Aynı yerleşimler tek program sayılır.
    let sheets = v["result"]["layout"]["sheets"].as_array().unwrap().len();
    let programs = v["programs"].as_array().unwrap();
    assert_eq!(programs.iter().map(|p| p.as_array().unwrap().len()).sum::<usize>(), sheets);
}

/// YR-18: çubukta kanıtlı en iyi sonuç; kalan boy önce kullanılır.
#[test]
fn celik_konstruksiyon() {
    let s = Shop::new("celik");
    let v = s.sample("steel", 6.0);
    let r = &v["result"];
    assert_eq!((r["engine"].as_str(), r["proof"]["proven"].as_bool()), (Some("bar"), Some(true)), "{}", r["proof"]);
    // Elle: gereken net boy; her çubukta uç payı 2×10, parçalar arası 3 mm.
    let net: f64 = 8.0 * 2850.0 + 6.0 * 1950.0 + 10.0 * 1240.0 + 8.0 * 480.0;
    assert_eq!(net, 50_740.0);
    let mut bars: BTreeMap<String, (f64, usize)> = BTreeMap::new();
    let long = |id: &Value| v["parts"].as_array().unwrap().iter().find(|p| p["id"].to_string() == id.as_str().unwrap()).unwrap()["size"][0].as_f64().unwrap();
    for p in r["layout"]["placements"].as_array().unwrap() {
        let b = bars.entry(p["sheet_id"].as_str().unwrap().into()).or_default();
        (b.0, b.1) = (b.0 + long(&p["part_id"]), b.1 + 1);
    }
    let plates = v["plates"].as_array().unwrap();
    // Yeniden kullanılacak uçlar elle: boy − (uç payı 10 + parçalar + parça başına 3 mm testere).
    let mut left = vec![];
    for sheet in r["layout"]["sheets"].as_array().unwrap() {
        let stock = plates.iter().find(|p| p["id"].to_string() == sheet["stock_id"].as_str().unwrap()).unwrap()["width"].as_f64().unwrap();
        let (sum, n) = bars[sheet["id"].as_str().unwrap()];
        assert!(sum + 3.0 * (n as f64 - 1.0) + 20.0 <= stock + 1e-6, "{sum} {n} {stock}");
        left.push(stock - 10.0 - sum - 3.0 * n as f64);
    }
    // 6 m'lik çubukların toplamı alt sınırdan küçük olamaz: (50740 − artıktaki en çok 2460) / 5980.
    let long_bars = bars.len() - 1;
    assert!(long_bars >= ((net - 2460.0) / 5980.0).ceil() as usize && long_bars <= 10, "{long_bars}");
    // Testere: kesim sayısı elle — her çubukta uç tıraşı 1 + ucu boşta kalan her parça 1.
    let c = &s.call("cost.get", json!({}))["cost"];
    let pierces: usize = bars.values().map(|b| 1 + b.1).sum();
    assert_eq!(c["pierces"].as_u64(), Some(pierces as u64));
    let least = s.call("boot", json!({}))["settings"]["process"]["remnant"].as_f64().unwrap();
    let kept: f64 = left.iter().filter(|x| **x >= least).sum();
    assert!((c["kept"].as_f64().unwrap() / 60.0 - kept).abs() < 0.05, "{} {kept}", c["kept"]);
    let longest = left.iter().copied().fold(0.0, f64::max);
    assert!((r["metrics"]["rest"][2].as_f64().unwrap() - longest).abs() < 0.05, "{} {longest}", r["metrics"]["rest"]);
    assert!(s.document("celik-plan", json!({ "format": "report" }))[0].starts_with(b"%PDF"));
}

/// YR-17, AH: bilinen dolap; kesim ölçüleri, bant metrajı ve maliyet elle hesapla aynı.
#[test]
fn mobilya_dolap() {
    let s = Shop::new("mobilya");
    s.settings(|x| {
        *x = s.call("sector.apply", json!({ "settings": x, "sector": "wood", "machine": "saw" }));
        for m in x["materials"].as_array_mut().unwrap() {
            let price = match m["name"].as_str().unwrap() {
                "Kenar bandı 0,8×22" => 4.0,
                "Kenar bandı 2×22" => 9.5,
                _ => continue,
            };
            m["prices"] = json!([{ "value": price, "per": "m" }]);
        }
        x["process"]["hourly"] = 1200.0.into();
        x["process"]["operator"] = 300.0.into();
        x["process"]["setup"] = 250.0.into();
        x["process"]["band_spare"] = 0.0.into();
        x["process"]["credit"] = 0.5.into();
        x["quote"] = json!({ "overhead": 10.0, "profit": 25.0, "discount": 5.0, "vat": 20.0 });
    });
    let v = s.sample("wood", 8.0);
    // Kapak 716×597, dört kenarda 2 mm bant: 712×593. Yan 720×560, önde 0,8: 720×559,2.
    for (code, w, h) in [("KP-6", 712.0, 593.0), ("KP-4", 712.0, 393.0), ("YN", 720.0, 559.2), ("RF-8", 762.0, 539.2), ("KS-6", 564.0, 100.0)] {
        let p = s.part(&v, code);
        close(&p["cut_size"][0], w);
        close(&p["cut_size"][1], h);
    }
    // Damar: kuşaklar dışında hiçbir parça dönmez.
    let rails: Vec<String> = ["KS-6", "KS-8"].iter().map(|c| s.part(&v, c)["id"].to_string()).collect();
    for p in v["result"]["layout"]["placements"].as_array().unwrap() {
        let a = p["transform"]["rotation_radians"].as_f64().unwrap();
        assert!(a.sin().abs() < 1e-9 || rails.contains(&p["part_id"].as_str().unwrap().to_string()));
    }
    let got = s.call("cost.get", json!({}));
    let (c, q) = (&got["cost"], &got["quoted"]);
    println!("{}", serde_json::to_string_pretty(&c["lines"]).unwrap());
    let line = |id: &str, name: &str| {
        let l = c["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["id"] == id && l["name"].as_str().unwrap().contains(name))
            .unwrap_or_else(|| panic!("{id} {name}"));
        l["amount"].as_f64().unwrap()
    };
    // Bant: 0,8 mm → 10×720 + 3×564 + 2×764 + 3×562 + 2×762; 2 mm → kapakların çevresi.
    let thin = (10.0 * 720.0 + 3.0 * 564.0 + 2.0 * 764.0 + 3.0 * 562.0 + 2.0 * 762.0) / 1000.0;
    let thick = (3.0 * 2.0 * (716.0 + 597.0) + 4.0 * 2.0 * (716.0 + 397.0)) / 1000.0;
    assert!((thin - 13.63_f64).abs() < 1e-9 && (thick - 16.782_f64).abs() < 1e-9);
    // Satır tutarı parça parça yuvarlanan payların toplamıdır.
    let each = |list: &[(f64, f64)], rate: f64| list.iter().map(|(n, mm)| cents(n * mm / 1000.0 * rate)).sum::<f64>();
    close(&json!(line("band", "0,8")), cents(each(&[(10.0, 720.0), (3.0, 564.0), (2.0, 764.0), (3.0, 562.0), (2.0, 762.0)], 4.0)));
    close(&json!(line("band", "2×22")), cents(each(&[(3.0, 2.0 * 1313.0), (4.0, 2.0 * 1113.0)], 9.5)));
    close(&json!(line("extra", "Menteşe")), 14.0 * 25.0);
    // Malzeme: plaka × fiyat; alacak = plaka × 0,5 × artık alanı / plaka alanı.
    let sheets = c["sheets"].as_f64().unwrap();
    close(&json!(line("plate", "Örnek")), sheets * 2500.0);
    close(&c["gross"], sheets * 2800.0 * 2070.0);
    close(&json!(line("credit", "Örnek")), -cents(2500.0 * 0.5 * c["kept"].as_f64().unwrap() / (2800.0 * 2070.0)));
    // Süre: saatlik kalemler aynı süreden; toplam satırların toplamı.
    let hours = c["seconds"].as_f64().unwrap() / 3600.0;
    close(&json!(line("machine", "")), cents(1200.0 * hours));
    close(&json!(line("operator", "")), cents(300.0 * hours));
    let spans: f64 = c["time"].as_array().unwrap().iter().map(|t| t["seconds"].as_f64().unwrap()).sum();
    close(&c["seconds"], spans);
    let sum = |list: &Value, key: &str| cents(list.as_array().unwrap().iter().map(|l| l[key].as_f64().unwrap()).sum());
    close(&c["total"], sum(&c["lines"], "amount"));
    // Parçalara dağıtılan + hazırlık = toplam.
    close(&c["total"], cents(sum(&c["parts"], "total") + 250.0));
    // Teklif: satır = birim × adet, toplam = (ara toplam − %5) + %20.
    for r in q["rows"].as_array().unwrap() {
        close(&r["amount"], cents(r["price"].as_f64().unwrap() * r["count"].as_f64().unwrap()));
    }
    let sub = sum(&q["rows"], "amount");
    close(&q["subtotal"], sub);
    let off = cents(sub * 0.05);
    let vat = cents((sub - off) * 0.2);
    close(&q["discount"], off);
    close(&q["total"], cents(sub - off + vat));
    // Adımlar maliyetten toplama kadar kesintisiz iner.
    close(&q["total"], sum(&q["steps"], "amount"));
    assert_eq!(c["missing"].as_array().unwrap().len(), 0, "{}", c["missing"]);

    // Belgeler: numaralı teklif, kesim sırasıyla birlikte plan, ASME kâğıdında resim.
    s.call("settings.set", {
        let mut x = s.call("boot", json!({}))["settings"].clone();
        x["currency"] = "TRY".into();
        json!({ "settings": x })
    });
    let number = s.call("doc.quote_number", json!({ "date": "2026-12-26" }));
    assert_eq!(number, "T-2026-001");
    assert_eq!(s.call("doc.quote_number", json!({ "date": "2026-12-27" })), "T-2026-002");
    s.call("quote.set", {
        let mut q = s.call("cost.get", json!({}))["quote"].clone();
        q["number"] = number;
        q["date"] = "2026-12-26".into();
        q["items"] = json!([{ "name": "Nakliye", "count": 1.0, "price": 750.0 }]);
        q["delivery"] = "Sipariş onayından sonra 7 iş günü".into();
        q["payment"] = "%50 peşin, kalanı teslimde".into();
        q["conditions"] = "Fiyatlar bildirilen ölçü ve adet içindir.\nMontaj dahil değildir.".into();
        json!({ "quote": q })
    });
    assert!(s.document("dolap-teklif", json!({ "format": "quote" }))[0].starts_with(b"%PDF"));
    assert_eq!(s.document("dolap-teklif-ansi", json!({ "format": "quote", "paper": "ansi_a" })).len(), 1);
    assert_eq!(s.document("dolap-plan", json!({ "format": "report", "merge": true })).len(), 1);
    s.document("dolap-liste", json!({ "format": "list_xlsx" }));
    s.document("dolap-etiket", json!({ "format": "labels" }));
    let id = s.part(&v, "KP-6")["id"].clone();
    for paper in ["ansi_a", "ansi_b", "a3"] {
        let sheet = s.call("doc.drawing", json!({ "part": id, "date": "2026-12-26" }))["sheet"].clone();
        s.call("doc.drawing.save", json!({ "part": id, "sheet": { "paper": paper, "landscape": true, "projection": sheet["projection"] } }));
        s.document(&format!("kapak-{paper}"), json!({ "format": "drawings", "parts": [id] }));
    }
}

/// YR-19: tek yönlü kumaşta 180° dönüş hiç çıkmaz; desende eşlenen noktalar yineleme üstünde.
#[test]
fn tekstil_ekose() {
    let s = Shop::new("tekstil");
    let v = s.sample("textile", 8.0);
    s.document("tekstil-foy", json!({ "format": "report" }));
    let back = s.part(&v, "G-1");
    // Yarım arka 765×270 kattan açılır, her yana 10 mm pay eklenir.
    assert!((back["cut_size"][1].as_f64().unwrap() - 560.0).abs() < 0.2, "{}", back["cut_size"]);
    let r = &v["result"];
    let mut matched = 0;
    for p in r["layout"]["placements"].as_array().unwrap() {
        let t = &p["transform"];
        let a = t["rotation_radians"].as_f64().unwrap();
        assert!((a.cos() - 1.0).abs() < 1e-12 && t["mirrored"] != true, "{t}");
        let used = r["parts"].as_array().unwrap().iter().find(|u| u["id"].to_string() == p["part_id"].as_str().unwrap()).unwrap();
        if let Some(q) = used["point"].as_array() {
            for i in 0..2 {
                let at = (q[i].as_f64().unwrap() + t["translation"][i].as_f64().unwrap()).rem_euclid(80.0);
                assert!(at.min(80.0 - at) < 1e-3, "desen kaymış: {at}");
            }
            matched += 1;
        }
    }
    assert_eq!(matched, 12);
    // Topta yalnız kullanılan boy ödenir.
    let c = &s.call("cost.get", json!({}))["cost"];
    let long = c["gross"].as_f64().unwrap() / 1500.0;
    close(&c["plates"], cents(3000.0 * long / 10_000.0));
    assert!(long < 4500.0, "{long}");
    // Ekrandaki, ücreti alınan ve stoğa kalan boy aynı yerden bölünür.
    assert!((r["metrics"]["rest"][0].as_f64().unwrap() - long).abs() < 0.05, "{} {long}", r["metrics"]["rest"]);
    let rest = s.call("sheet.remnants", json!({ "sheet": r["layout"]["sheets"][0]["id"] }))[0].clone();
    assert!((rest["rest"]["at"][0].as_f64().unwrap() - long).abs() < 0.05, "{rest} {long}");
    // Kullanılan boyun bedeli ile kalan topun değeri, topun fiyatını verir.
    assert!((c["plates"].as_f64().unwrap() + rest["value"].as_f64().unwrap() - 3000.0).abs() < 0.02, "{rest} {}", c["plates"]);
}

/// Deri: 1. kalite isteyen parça düşük kaliteli bölgeye girmez.
#[test]
fn deri_kalite() {
    let s = Shop::new("deri");
    let v = s.sample("leather", 8.0);
    s.document("deri-foy", json!({ "format": "report" }));
    let r = &v["result"];
    let zone: Vec<Vec<[f64; 2]>> = v["plates"][0]["zones"].as_array().unwrap().iter().map(|z| serde_json::from_value(z["shape"].clone()).unwrap()).collect();
    let keys: Vec<_> = r["parts"].as_array().unwrap().iter().map(|u| u["shape"].clone()).collect();
    let shapes = s.call("shapes", json!({ "keys": keys }));
    let inside = |p: [f64; 2], ring: &[[f64; 2]]| {
        (0..ring.len())
            .filter(|i| {
                let (a, b) = (ring[*i], ring[(i + 1) % ring.len()]);
                (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            })
            .count()
            % 2
            == 1
    };
    let mut firsts = 0;
    for p in r["layout"]["placements"].as_array().unwrap() {
        let used = r["parts"].as_array().unwrap().iter().find(|u| u["id"].to_string() == p["part_id"].as_str().unwrap()).unwrap();
        if used["grade"] != 1 {
            continue;
        }
        firsts += 1;
        let t = &p["transform"];
        let (a, x, y) = (t["rotation_radians"].as_f64().unwrap(), t["translation"][0].as_f64().unwrap(), t["translation"][1].as_f64().unwrap());
        let outer: Vec<f64> = serde_json::from_value(shapes[used["shape"].as_str().unwrap()]["near"]["outer"].clone()).unwrap();
        for q in outer.chunks(2) {
            let at = [a.cos() * q[0] - a.sin() * q[1] + x, a.sin() * q[0] + a.cos() * q[1] + y];
            assert!(zone.iter().all(|z| !inside(at, z)), "{at:?}");
        }
    }
    assert_eq!(firsts, 32);
}

/// Birkaç parça seçiliyken yapılan değişiklik her parçanın kendi değerine uygulanır.
#[test]
fn secili_parcalarin_islemi() {
    let s = Shop::new("islem");
    let v = s.call("sample.open", json!({ "sample": "wood" }));
    let ids: Vec<&Value> = v["parts"].as_array().unwrap().iter().take(2).map(|p| &p["id"]).collect();
    let of = |v: &Value, i: usize| v["parts"][i]["finish"].clone();
    let v2 = s.call("part.set", json!({ "ids": ids, "finish": [{ "allow": [1.0, 2.0] }, { "allow": [3.0, 2.0] }] }));
    assert_eq!((of(&v2, 0)["allow"].clone(), of(&v2, 1)["allow"].clone()), (json!([1.0, 2.0]), json!([3.0, 2.0])));
    assert_eq!(of(&v2, 0)["bands"], of(&v, 0)["bands"]);
    let v3 = s.call("part.set", json!({ "ids": ids, "finish": { "seam": 5.0 } }));
    assert_eq!((of(&v3, 0)["seam"].clone(), of(&v3, 1)["seam"].clone()), (json!(5.0), json!(5.0)));
    assert_eq!(of(&v3, 1)["allow"], json!([3.0, 2.0]));
}

/// Bütün örnekler ve belgeler Almanca açılır; Türkçe ad veya başlık kalmaz.
#[test]
fn german_samples_and_documents() {
    let s = Shop::new("almanca");
    s.settings(|v| v["language"] = "de".into());
    let list = s.call("sector.list", json!({}));
    let first = s.call("boot", json!({}))["settings"].clone();
    for (lang, copper) in [("tr", "Bakır"), ("en", "Copper"), ("de", "Kupfer")] {
        for k in list.as_array().unwrap() {
            let mut own = first.clone();
            own["language"] = lang.into();
            own["materials"].as_array_mut().unwrap().push(json!({ "name": "Özel çelik", "density": 8.1 }));
            let got = s.call("sector.apply", json!({ "settings": own, "sector": k["id"], "machine": k["machines"][0] }));
            let names: Vec<_> = got["materials"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
            let foreign = |n: &&&str| {
                lang != "tr" && ["Çelik", "sac", "Paslanmaz", "Alüminyum", "Sunta", "köpük", "panel"].iter().any(|w| n.contains(w) && **n != "Composite panel")
            };
            assert!(names.contains(&"Özel çelik") && names.contains(&copper) && names.iter().find(foreign).is_none(), "{lang} {}: {names:?}", k["id"]);
            assert_eq!(names.iter().collect::<std::collections::HashSet<_>>().len(), names.len(), "{lang}: {names:?}");
        }
    }
    for id in list.as_array().unwrap().iter().flat_map(|k| k["samples"].as_array().unwrap().clone()) {
        s.call("sample.open", json!({ "sample": id }));
        let v = s.view();
        assert!(v["name"].as_str().unwrap().starts_with("Beispiel: "), "{}", v["name"]);
        for name in v["parts"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).chain([v["material"].as_str().unwrap()]) {
            assert!(!name.contains(['ş', 'ğ', 'ı', 'İ', 'ç', 'Ş', 'Ç']), "{id}: {name}");
        }
    }
    let v = s.sample("metal", 3.0);
    assert_eq!(s.part(&v, "FL-260")["name"], "Flansch");
    let csv = s.document("almanca-liste", json!({ "format": "list_csv" }));
    let csv = String::from_utf8(csv[0].clone()).unwrap();
    assert!(csv.contains("Teilenummer;Name") && !csv.contains("Parça"), "{csv}");
    for format in ["report", "list_pdf", "drawings", "labels", "quote"] {
        assert!(!s.document(&format!("almanca-{format}"), json!({ "format": format }))[0].is_empty());
    }
}
