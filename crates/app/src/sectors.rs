//! Sektör paketleri: her sektörün başlangıç ayarları, malzemeleri ve denenmiş bir örnek işi.
//! Değerler başlangıçtır; fiyat verilmez, örnek işlerdeki tutarlar örnek olduğunu adında söyler.
use std::f64::consts::TAU;

use anyhow::{Result, ensure};
use serde::Serialize;
use snp_engine::{Repeat, Saw, Weave};
use snp_geom::Point;
use snp_import::shape::Recipe;

use crate::{
    files,
    finish::{Band, Extra, Finish},
    intake,
    messages::{Code, fail},
    project::{self, Method, Nest, Part, Plate, Project, Rotation, Rule, Zone},
    settings::{Kind, Material, Process, Settings, starters},
};
use snp_export::frame::Lang;

#[derive(Clone, Debug, Serialize)]
pub struct Sector {
    pub id: &'static str,
    pub machines: &'static [&'static str],
    /// Hazır örnek işler; ilki sektörün örneğidir.
    pub samples: &'static [&'static str],
    #[serde(skip)]
    rotation: Rotation,
    #[serde(skip)]
    plate: [f64; 2],
    #[serde(skip)]
    materials: &'static [&'static str],
    #[serde(skip)]
    paper: &'static str,
}

const fn sector(
    id: &'static str,
    machines: &'static [&'static str],
    samples: &'static [&'static str],
    rotation: Rotation,
    plate: [f64; 2],
    materials: &'static [&'static str],
    paper: &'static str,
) -> Sector {
    Sector { id, machines, samples, rotation, plate, materials, paper }
}

pub const ALL: [Sector; 10] = {
    use Rotation::{Fixed, Free, Grain};
    const STEEL: &[&str] = &["s235", "s355", "dkp", "galv", "304", "al5754"];
    [
        sector("metal", &["laser", "plasma", "waterjet", "router", "shear"], &["mixed", "metal"], Free, [3000.0, 1500.0], STEEL, "a4"),
        sector("steel", &["bandsaw", "plasma", "laser"], &["steel"], Free, [6000.0, 60.0], &["box", "angle", "tube", "s235", "s355"], "a3"),
        sector("machine", &["laser", "plasma", "waterjet"], &["machine"], Free, [3000.0, 1500.0], &["s355", "s235", "304", "al5754", "brass"], "a3"),
        sector("duct", &["plasma", "laser", "shear"], &["duct"], Free, [2500.0, 1250.0], &["galv", "304", "al1050"], "a4"),
        sector("kitchen", &["laser", "shear"], &["kitchen"], Grain, [3000.0, 1500.0], &["304", "316", "430"], "a4"),
        sector("sign", &["laser", "router", "knife"], &["sign"], Free, [3050.0, 2050.0], &["acrylic", "pvc", "pc", "al1050", "vinyl"], "a4"),
        sector(
            "wood",
            &["saw", "router", "laser"],
            &["wood"],
            Grain,
            [2800.0, 2070.0],
            &["mel", "mdf", "ply", "beech", "oak", "band08", "band2", "hinge"],
            "a4",
        ),
        sector("stone", &["waterjet", "bridge"], &["stone"], Free, [2900.0, 1700.0], &["granite", "marble", "glass", "porcelain"], "a4"),
        sector("textile", &["knife", "laser"], &["textile", "leather"], Fixed, [10_000.0, 1500.0], &["cotton", "check", "leather", "felt", "rubber"], "a4"),
        sector("hobby", &["laser", "router", "knife"], &["hobby"], Free, [600.0, 400.0], &["ply", "mdf", "acrylic", "card"], "a4"),
    ]
};

fn material(id: &str, lang: Lang) -> Material {
    const LONG: &[[f64; 2]] = &[[6000.0, 60.0], [12_000.0, 60.0]];
    const METAL: &[[f64; 2]] = &[[2000.0, 1000.0], [2500.0, 1250.0], [3000.0, 1500.0], [6000.0, 1500.0]];
    const PANEL: &[[f64; 2]] = &[[2800.0, 2070.0], [2500.0, 1250.0], [2440.0, 1220.0]];
    const PLASTIC: &[[f64; 2]] = &[[3050.0, 2050.0], [2050.0, 1250.0]];
    const SLAB: &[[f64; 2]] = &[[2900.0, 1700.0]];
    const ROLL: &[[f64; 2]] = &[[10_000.0, 1500.0], [50_000.0, 1500.0]];
    const THIN: &[f64] = &[0.5, 0.8, 1.0, 1.2, 1.5, 2.0, 3.0];
    const THICK: &[f64] = &[2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0];
    use Kind::*;
    let (name, kind, density, grain, thick, sizes): (_, _, _, _, &[f64], &[[f64; 2]]) = match id {
        "s235" => (("Çelik S235JR", "Steel S235JR", "Stahl S235JR"), Sheet, 7.85, false, THICK, METAL),
        "s355" => (("Çelik S355", "Steel S355", "Stahl S355"), Sheet, 7.85, false, THICK, METAL),
        "dkp" => (("DKP sac", "Cold rolled steel", "Stahl DC01, kaltgewalzt"), Sheet, 7.85, false, THIN, METAL),
        "galv" => (("Galvaniz sac", "Galvanised steel", "Stahl, verzinkt"), Sheet, 7.85, false, THIN, METAL),
        "304" => (("Paslanmaz 304", "Stainless 304", "Edelstahl 1.4301 (304)"), Sheet, 7.9, false, THIN, METAL),
        "316" => (("Paslanmaz 316", "Stainless 316", "Edelstahl 1.4401 (316)"), Sheet, 7.98, false, THIN, METAL),
        "430" => (("Paslanmaz 430 satine", "Stainless 430 brushed", "Edelstahl 1.4016 (430), gebürstet"), Sheet, 7.7, true, THIN, METAL),
        "al5754" => (("Alüminyum 5754", "Aluminium 5754", "Aluminium 5754"), Sheet, 2.67, false, THICK, METAL),
        "al1050" => (("Alüminyum 1050", "Aluminium 1050", "Aluminium 1050"), Sheet, 2.71, false, THIN, METAL),
        "brass" => (("Pirinç", "Brass", "Messing"), Sheet, 8.5, false, THIN, METAL),
        "box" => (("Kutu profil 60×60×3", "Square tube 60×60×3", "Vierkantrohr 60×60×3"), Profile, 7.85, false, &[], LONG),
        "angle" => (("Köşebent 50×50×5", "Angle 50×50×5", "Winkelstahl 50×50×5"), Profile, 7.85, false, &[], &[[6000.0, 50.0]]),
        "tube" => (("Boru 48,3×3", "Tube 48.3×3", "Rohr 48,3×3"), Profile, 7.85, false, &[], &[[6000.0, 48.3]]),
        "acrylic" => (("Pleksi", "Acrylic", "Acrylglas"), Sheet, 1.19, false, &[2.0, 3.0, 4.0, 5.0, 8.0, 10.0], PLASTIC),
        "pvc" => (("PVC foam (dekota)", "PVC foam board", "PVC-Hartschaumplatte"), Sheet, 0.55, false, &[3.0, 5.0, 8.0, 10.0], PLASTIC),
        "pc" => (("Polikarbonat", "Polycarbonate", "Polycarbonat"), Sheet, 1.2, false, &[2.0, 3.0, 4.0, 5.0], PLASTIC),
        "vinyl" => (("Kesim folyosu", "Cutting vinyl", "Plotterfolie"), Fabric, 0.0, false, &[], &[[10_000.0, 1220.0], [50_000.0, 1220.0]]),
        "mel" => (("Suntalam desenli", "Melamine board, wood grain", "Spanplatte, Holzdekor"), Sheet, 0.68, true, &[8.0, 18.0], PANEL),
        "mdf" => (("MDF", "MDF", "MDF"), Sheet, 0.75, false, &[3.0, 6.0, 8.0, 12.0, 16.0, 18.0, 25.0], PANEL),
        "ply" => (("Kontrplak", "Plywood", "Sperrholz"), Sheet, 0.65, true, &[3.0, 4.0, 6.0, 9.0, 12.0, 15.0, 18.0], &[[2440.0, 1220.0], [600.0, 400.0]]),
        "beech" => (("Kayın masif", "Beech, solid", "Buche, massiv"), Solid, 0.72, true, &[26.0, 32.0, 52.0], &[]),
        "oak" => (("Meşe masif", "Oak, solid", "Eiche, massiv"), Solid, 0.71, true, &[26.0, 32.0, 52.0], &[]),
        "band08" => (("Kenar bandı 0,8×22", "Edge band 0.8×22", "Kantenband 0,8×22"), Kind::Band, 0.0, false, &[0.8], &[[75_000.0, 22.0]]),
        "band2" => (("Kenar bandı 2×22", "Edge band 2×22", "Kantenband 2×22"), Kind::Band, 0.0, false, &[2.0], &[[75_000.0, 22.0]]),
        "hinge" => (("Menteşe", "Hinge", "Scharnier"), Hardware, 0.0, false, &[], &[]),
        "granite" => (("Granit", "Granite", "Granit"), Sheet, 2.7, false, &[20.0, 30.0], SLAB),
        "marble" => (("Mermer", "Marble", "Marmor"), Sheet, 2.7, true, &[20.0, 30.0], SLAB),
        "glass" => (("Cam", "Glass", "Glas"), Sheet, 2.5, false, &[4.0, 6.0, 8.0, 10.0], &[[3210.0, 2250.0], [6000.0, 3210.0]]),
        "porcelain" => (("Porselen plaka", "Sintered stone", "Keramikplatte"), Sheet, 2.4, false, &[6.0, 12.0], &[[3200.0, 1600.0]]),
        "cotton" => (("Pamuklu kumaş", "Cotton fabric", "Baumwollstoff"), Fabric, 0.0, true, &[], ROLL),
        "check" => (("Ekose kumaş", "Checked fabric", "Karierter Stoff"), Fabric, 0.0, true, &[], ROLL),
        "leather" => (("Deri", "Leather hide", "Lederhaut"), Leather, 0.0, false, &[], &[]),
        "felt" => (("Keçe", "Felt", "Filz"), Fabric, 0.0, false, &[], &[[10_000.0, 1000.0]]),
        "rubber" => (("Conta kauçuğu", "Gasket rubber", "Dichtungsgummi"), Fabric, 1.4, false, &[1.0, 2.0, 3.0, 5.0], &[[10_000.0, 1200.0]]),
        _ => (("Karton", "Cardboard", "Karton"), Sheet, 0.0, false, &[], &[[1000.0, 700.0]]),
    };
    let spare = if kind == Solid { [50.0, 5.0, 5.0] } else { [0.0; 3] };
    Material {
        name: lang.of(name.0, name.1, name.2).into(),
        kind,
        density,
        grain,
        thicknesses: thick.to_vec(),
        sizes: sizes.to_vec(),
        spare,
        ..Default::default()
    }
}

/// Makinenin başlangıç değerleri: parça boşluğu, kenar payı ve süre modeli.
fn machine(id: &str) -> (f64, f64, Process) {
    let base = Process::default();
    // hız, delme, boşta hız, ivme, kafa, yükleme
    let p = |speed, pierce, rapid, accel, head, load| Process { speed, pierce, rapid, accel, head, load, ..base.clone() };
    match id {
        "plasma" => (10.0, 15.0, p(2500.0, 1.0, 15_000.0, 1000.0, 1.5, 90.0)),
        "waterjet" => (5.0, 10.0, p(300.0, 5.0, 10_000.0, 500.0, 1.0, 120.0)),
        "router" => (10.0, 10.0, p(4000.0, 1.5, 15_000.0, 1000.0, 1.5, 90.0)),
        "knife" => (3.0, 5.0, p(20_000.0, 0.2, 40_000.0, 4000.0, 0.2, 60.0)),
        // Testerede "boşluk" bıçak payı, "delme" bir kesimin hazırlığıdır.
        "saw" => (4.0, 10.0, p(15_000.0, 12.0, 30_000.0, 1000.0, 0.0, 60.0)),
        "bridge" => (4.0, 20.0, p(2000.0, 20.0, 15_000.0, 500.0, 0.0, 180.0)),
        "shear" => (0.0, 0.0, p(60_000.0, 8.0, 30_000.0, 0.0, 0.0, 60.0)),
        "bandsaw" => (3.0, 10.0, p(100.0, 30.0, 10_000.0, 0.0, 0.0, 60.0)),
        _ => (5.0, 10.0, p(3000.0, 0.8, 60_000.0, 5000.0, 0.3, 60.0)),
    }
}

pub(crate) fn method(sector: &str, machine: &str) -> Method {
    match (sector, machine) {
        (_, "saw" | "shear" | "bridge") => Method::Saw,
        (_, "bandsaw") => Method::Bar,
        ("textile", _) => Method::Roll,
        _ => Method::Shape,
    }
}

/// Yeni bir makinenin başlangıcı: türün hızı, boşluğu ve kesim yöntemi. Fiyatlar aynı kalır.
pub fn start(mut s: Settings, tool: &str) -> Result<Settings> {
    ensure!(ALL.iter().any(|k| k.machines.contains(&tool)), fail(Code::NotFound, &[]));
    let same = s.machine == tool;
    s.switch(tool);
    // Aynı türden ikinci makine, ilkinin ayarlarıyla başlar.
    if !same {
        let (gap, edge, p) = machine(tool);
        s.nest = Nest { gap, edge, method: method(&s.sector, tool), ..s.nest };
        s.process =
            Process { speed: p.speed, pierce: p.pierce, rapid: p.rapid, accel: p.accel, head: p.head, load: p.load, mark: p.mark.max(p.speed), ..s.process };
    }
    Ok(s)
}

/// Ayarları sektörün ve makinenin başlangıç değerlerine getirir. Kullanıcının fiyatları,
/// kesim tablosu ve kendi eklediği malzemeler korunur.
pub fn apply(mut s: Settings, id: &str, tool: &str) -> Result<Settings> {
    let k = ALL.into_iter().find(|k| k.id == id).ok_or_else(|| fail(Code::NotFound, &[]))?;
    let tool = if k.machines.contains(&tool) { tool } else { k.machines[0] };
    let (gap, edge, p) = machine(tool);
    let method = method(id, tool);
    let quarter = method == Method::Saw && k.rotation == Rotation::Free;
    s.nest = Nest {
        gap,
        edge,
        method,
        rule: Rule { rotation: if quarter { Rotation::Quarter } else { k.rotation.clone() }, mirror: false },
        seconds: s.nest.seconds,
        ..Nest::default()
    };
    s.switch(tool);
    let old = std::mem::take(&mut s.process);
    s.process = Process { speed: p.speed, pierce: p.pierce, rapid: p.rapid, accel: p.accel, head: p.head, load: p.load, mark: p.mark.max(p.speed), ..old };
    s.plates = vec![Plate { id: 1, width: k.plate[0], height: k.plate[1], ..Default::default() }];
    s.paper = k.paper.into();
    let mut list: Vec<Material> = k.materials.iter().map(|m| material(m, s.lang())).collect();
    // Dokunulmamış başlangıç malzemeleri seçilen dile geçer; kullanıcının değiştirdiği olduğu gibi kalır.
    let (first, local) = (starters(Lang::Tr), starters(s.lang()));
    for old in std::mem::take(&mut s.materials) {
        let old = first.iter().position(|m| *m == old).map_or(old, |i| local[i].clone());
        match list.iter_mut().find(|m| m.name == old.name) {
            Some(m) => (m.prices, m.scrap) = (old.prices, old.scrap),
            None => list.push(old),
        }
    }
    s.materials = list;
    s.sector = id.into();
    Ok(s)
}

// ——— örnek işler

/// Türkçe, İngilizce ve Almanca ad.
type Name<'a> = (&'a str, &'a str, &'a str);

struct Draft {
    p: Project,
    lang: Lang,
}

/// y ekseni yukarı bakan çizim: kesim çizgileri ve işaret çizgileri.
fn svg(w: f64, h: f64, cut: &str, mark: &str) -> Vec<u8> {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><g transform="translate(0 {h}) scale(1 -1)" fill="none"><g id="kes" stroke="#ff0000"><path d="{cut}"/></g><g id="isaret" stroke="#0000ff"><path d="{mark}"/></g></g></svg>"##
    )
    .into_bytes()
}

fn circle(x: f64, y: f64, r: f64) -> String {
    format!("M{} {y}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 {} 0z", x - r, 2.0 * r, -2.0 * r)
}

impl Draft {
    fn l(&self, tr: &str, en: &str, de: &str) -> String {
        self.lang.of(tr, en, de).into()
    }

    /// Projenin malzemesi: listedeki kalemin ilk ölçüsü değil, işin kendi plakası kullanılır.
    fn new(lang: Lang, name: Name, id: &str, thickness: f64, tool: &str, nest: Nest) -> Self {
        let m = material(id, lang);
        let (gap, edge, _) = machine(tool);
        let name = lang.of(name.0, name.1, name.2).to_owned();
        let p = Project {
            uid: project::uid(),
            name,
            material: m.name,
            thickness,
            density: m.density,
            nest: Nest { gap, edge, seconds: 15.0, ..nest },
            ..Default::default()
        };
        Self { p, lang }
    }

    fn plate(&mut self, plate: Plate) {
        let id = self.p.id();
        self.p.plates.push(Plate { id, ..plate });
    }

    /// Örnek fiyatlı sınırsız stok.
    fn stock(&mut self, width: f64, height: f64, cost: f64) {
        let name = self.l("Örnek fiyat", "Example price", "Beispielpreis");
        self.plate(Plate { name, width, height, cost: Some(cost), ..Default::default() });
    }

    fn tagged(&mut self, i: usize, quantity: u32, code: &str) -> &mut Part {
        let part = &mut self.p.parts[i];
        part.quantity = quantity;
        part.tag.code = code.into();
        part
    }

    fn recipe(&mut self, name: Name, quantity: u32, code: &str, recipe: &Recipe) -> Result<&mut Part> {
        let name = self.l(name.0, name.1, name.2);
        let i = intake::add_shape(&mut self.p, &name, recipe)?;
        Ok(self.tagged(i, quantity, code))
    }

    fn rect(&mut self, name: Name, quantity: u32, code: &str, width: f64, height: f64) -> Result<&mut Part> {
        self.recipe(name, quantity, code, &Recipe::Rect { width, height, radius: 0.0, hole: 0.0, inset: 0.0 })
    }

    fn draw(&mut self, name: Name, quantity: u32, code: &str, bytes: Vec<u8>) -> Result<&mut Part> {
        let name = self.l(name.0, name.1, name.2);
        let file = format!("{name}.svg");
        let i = files::here(&file, &bytes)?;
        intake::insert(&mut self.p, file, bytes, i, true, false)?;
        let i = self.p.parts.len() - 1;
        self.p.parts[i].name = name;
        Ok(self.tagged(i, quantity, code))
    }

    /// Son parçanın aynalanmış eşi, aynı adetle.
    fn twin(&mut self) {
        let mut t = self.p.parts[self.p.parts.len() - 1].clone();
        t.id = self.p.id();
        t.finish.flip = true;
        t.name = format!("{} ({})", t.name, self.l("ayna", "mirrored", "gespiegelt"));
        self.p.parts.push(t);
    }
}

fn plain(rotation: Rotation) -> Nest {
    Nest { rule: Rule { rotation, mirror: false }, ..Nest::default() }
}

/// Denenmiş örnek iş. `id`, [`Sector::samples`] içindendir.
pub fn sample(id: &str, lang: Lang) -> Result<Project> {
    let mut d = match id {
        "mixed" => mixed(lang),
        "metal" => metal(lang),
        "steel" => steel(lang),
        "machine" => flanges(lang),
        "duct" => duct(lang),
        "kitchen" => kitchen(lang),
        "sign" => sign(lang),
        "wood" => wood(lang),
        "stone" => stone(lang),
        "textile" => textile(lang),
        "leather" => leather(lang),
        "hobby" => hobby(lang),
        _ => Err(fail(Code::NotFound, &[])),
    }?;
    d.p.reshape()?;
    Ok(d.p)
}

/// Yirmi bir değişik şekil. Çizimleri `tools/ornek.mjs` üretir.
fn mixed(lang: Lang) -> Result<Draft> {
    let mut d = Draft::new(
        lang,
        ("Örnek: süs ve makine parçaları", "Sample: ornaments and machine parts", "Beispiel: Zier- und Maschinenteile"),
        "s235",
        3.0,
        "laser",
        plain(Rotation::Free),
    );
    d.stock(3000.0, 1500.0, 4000.0);
    // Tarayıcıda tek çekirdek çalışır; halkanın içinin dolması orada 15 saniyeyi aşar.
    d.p.nest.seconds = 25.0;
    macro_rules! draw {
        ($($file:literal $names:expr, $quantity:literal, $code:literal;)*) => {
            $(d.draw($names, $quantity, $code, include_bytes!(concat!("ornek/", $file, ".svg")).to_vec())?;)*
        };
    }
    draw! {
        "ic_disli" ("İç dişli halka", "Ring gear", "Innenzahnkranz"), 1, "DH-519";
        "disli" ("Dişli", "Gear", "Zahnrad"), 3, "DS-300";
        "zincir_disli" ("Zincir dişlisi", "Sprocket", "Kettenrad"), 4, "ZD-195";
        "fan" ("Fan çarkı", "Fan wheel", "Lüfterrad"), 3, "FN-335";
        "gitar" ("Gitar", "Guitar", "Gitarre"), 3, "GT-492";
        "kelebek" ("Kelebek", "Butterfly", "Schmetterling"), 3, "KB-340";
        "kar" ("Kar tanesi", "Snowflake", "Schneeflocke"), 3, "KR-360";
        "gunes" ("Güneş", "Sun", "Sonne"), 2, "GN-352";
        "petek" ("Petek panel", "Honeycomb panel", "Wabenplatte"), 1, "PT-294";
        "yaprak" ("Akçaağaç yaprağı", "Maple leaf", "Ahornblatt"), 3, "YP-314";
        "capa" ("Çapa", "Anchor", "Anker"), 2, "CP-300";
        "kanca" ("Kanca", "Hook", "Haken"), 3, "KN-323";
        "balik" ("Balık", "Fish", "Fisch"), 4, "BL-326";
        "kirlangic" ("Kırlangıç", "Swallow", "Schwalbe"), 3, "KG-352";
        "anahtar" ("Anahtar", "Spanner", "Schraubenschlüssel"), 3, "AN-427";
        "simsek" ("Şimşek", "Lightning bolt", "Blitz"), 4, "SM-300";
        "yapboz" ("Yapboz parçası", "Puzzle piece", "Puzzleteil"), 4, "YB-215";
        "hilal" ("Hilal", "Crescent", "Mondsichel"), 3, "HL-252";
        "kalp" ("Kalp", "Heart", "Herz"), 6, "KL-168";
        "yildiz" ("Yıldız", "Star", "Stern"), 16, "YZ-112";
        "damla" ("Damla", "Drop", "Tropfen"), 18, "DM-100";
    }
    Ok(d)
}

fn metal(lang: Lang) -> Result<Draft> {
    let mut d =
        Draft::new(lang, ("Örnek: sac atölyesi", "Sample: sheet metal shop", "Beispiel: Blechbearbeitung"), "s235", 3.0, "laser", plain(Rotation::Free));
    d.stock(3000.0, 1500.0, 4000.0);
    let c = circle;
    let l = format!(
        "M20 0h280a20 20 0 0 1 20 20v50a20 20 0 0 1-20 20h-160a50 50 0 0 0-50 50v80a20 20 0 0 1-20 20h-50a20 20 0 0 1-20-20v-200a20 20 0 0 1 20-20z{}{}{}",
        c(45.0, 45.0, 9.0),
        c(275.0, 45.0, 9.0),
        c(45.0, 195.0, 9.0)
    );
    d.draw(("Köşebent", "Bracket", "Winkel"), 14, "BR-110", svg(320.0, 240.0, &l, "M100 30h120"))?;
    d.recipe(("Flanş", "Flange", "Flansch"), 10, "FL-260", &Recipe::Flange { outer: 260.0, inner: 124.0, count: 8, hole: 18.0, circle: 196.0 })?;
    let arm = format!(
        "M55 0a55 55 0 0 1 48 28q107 26 214 0a55 55 0 1 1 0 54q-107-26-214 0a55 55 0 1 1-48-82z{}{}M170 46h80a9 9 0 0 1 0 18h-80a9 9 0 0 1 0-18z",
        c(55.0, 55.0, 24.0),
        c(365.0, 55.0, 24.0)
    );
    d.draw(("Bağlantı kolu", "Link arm", "Verbindungsarm"), 12, "KL-420", svg(420.0, 110.0, &arm, ""))?;
    d.draw(("Takviye", "Gusset", "Knotenblech"), 18, "TK-180", svg(180.0, 180.0, &format!("M0 0h180v40l-140 140h-40z{}", c(50.0, 50.0, 20.0)), ""))?;
    d.recipe(("Pul", "Washer", "Scheibe"), 30, "PL-70", &Recipe::Disc { outer: 70.0, inner: 26.0 })?;
    Ok(d)
}

/// 1D: kutu profil çerçeve; bir de önceden kalan boy var.
fn steel(lang: Lang) -> Result<Draft> {
    let nest = Nest { method: Method::Bar, ..plain(Rotation::Quarter) };
    let mut d = Draft::new(lang, ("Örnek: çelik konstrüksiyon", "Sample: steel structure", "Beispiel: Stahlbau"), "box", 0.0, "bandsaw", nest);
    let rest = d.l("Kalan boy (örnek)", "Leftover (example)", "Reststück (Beispiel)");
    d.plate(Plate { name: rest, width: 2480.0, height: 60.0, count: Some(1), remnant: true, code: "A-0001".into(), cost: Some(200.0), ..Default::default() });
    d.stock(6000.0, 60.0, 600.0);
    for (name, n, code, long) in [
        (("Kolon", "Column", "Stütze"), 8, "K1", 2850.0),
        (("Kiriş", "Beam", "Träger"), 6, "R1", 1950.0),
        (("Çapraz", "Brace", "Strebe"), 10, "C1", 1240.0),
        (("Ayak", "Foot", "Fuß"), 8, "A1", 480.0),
    ] {
        d.rect(name, n, code, long, 60.0)?.tag.next_op = lang.of("Kaynak", "Welding", "Schweißen").into();
    }
    Ok(d)
}

fn flanges(lang: Lang) -> Result<Draft> {
    let mut d =
        Draft::new(lang, ("Örnek: makine imalatı", "Sample: machine building", "Beispiel: Maschinenbau"), "s355", 20.0, "plasma", plain(Rotation::Free));
    d.stock(3000.0, 1500.0, 25_000.0);
    d.recipe(("Kör flanş", "Blind flange", "Blindflansch"), 4, "DN200", &Recipe::Flange { outer: 340.0, inner: 0.0, count: 8, hole: 22.0, circle: 295.0 })?;
    d.recipe(("Boyunlu halka", "Ring", "Ring"), 6, "HL-420", &Recipe::Disc { outer: 420.0, inner: 280.0 })?;
    d.recipe(
        ("Taban plakası", "Base plate", "Grundplatte"),
        6,
        "TP-300",
        &Recipe::Rect { width: 400.0, height: 300.0, radius: 20.0, hole: 26.0, inset: 45.0 },
    )?;
    let lever = format!(
        "M60 0H440A60 60 0 0 1 440 120L300 160V260H200V160L60 120A60 60 0 0 1 60 0z{}{}{}",
        circle(60.0, 60.0, 26.0),
        circle(440.0, 60.0, 26.0),
        circle(250.0, 210.0, 18.0)
    );
    d.draw(("Kumanda levyesi", "Lever", "Hebel"), 8, "KL-500", svg(500.0, 260.0, &lever, ""))?;
    d.recipe(("Ara pul", "Spacer", "Distanzscheibe"), 24, "AP-120", &Recipe::Disc { outer: 120.0, inner: 52.0 })?;
    Ok(d)
}

fn duct(lang: Lang) -> Result<Draft> {
    let mut d = Draft::new(lang, ("Örnek: havalandırma", "Sample: ductwork", "Beispiel: Lüftungsbau"), "galv", 0.8, "plasma", plain(Rotation::Free));
    d.stock(2500.0, 1250.0, 900.0);
    d.recipe(
        ("Düz kanal 300×200", "Straight duct 300×200", "Gerader Kanal 300×200"),
        4,
        "DK-32",
        &Recipe::Duct { width: 300.0, height: 200.0, length: 500.0, seam: 25.0 },
    )?;
    d.recipe(
        ("Düz kanal 200×150", "Straight duct 200×150", "Gerader Kanal 200×150"),
        6,
        "DK-21",
        &Recipe::Duct { width: 200.0, height: 150.0, length: 400.0, seam: 25.0 },
    )?;
    d.recipe(
        ("Kareden daireye geçiş", "Square to round", "Übergang eckig auf rund"),
        3,
        "GP-25",
        &Recipe::Transition { width: 300.0, height: 200.0, diameter: 200.0, length: 250.0 },
    )?;
    d.recipe(("Kör kapak", "End cap", "Enddeckel"), 6, "KK-32", &Recipe::Rect { width: 340.0, height: 240.0, radius: 0.0, hole: 8.0, inset: 12.0 })?;
    Ok(d)
}

fn kitchen(lang: Lang) -> Result<Draft> {
    let mut d =
        Draft::new(lang, ("Örnek: paslanmaz mutfak", "Sample: stainless kitchen", "Beispiel: Edelstahlküche"), "430", 1.5, "laser", plain(Rotation::Grain));
    d.stock(3000.0, 1500.0, 6000.0);
    let top = format!(
        "M0 0h1400v750h-1400z M450 175h440a30 30 0 0 1 30 30v340a30 30 0 0 1-30 30h-440a30 30 0 0 1-30-30v-340a30 30 0 0 1 30-30z{}",
        circle(670.0, 660.0, 17.5)
    );
    d.draw(("Evyeli tezgâh", "Sink top", "Spülenplatte"), 2, "TZ-140", svg(1400.0, 750.0, &top, "M50 0V750M1350 0V750M0 50H1400M0 700H1400"))?;
    d.draw(
        ("Ön panel", "Front panel", "Frontblende"),
        4,
        "OP-140",
        svg(1400.0, 160.0, "M20 0h1360v20h20v120h-20v20h-1360v-20h-20v-120h20z", "M20 20H1380M20 140H1380"),
    )?;
    d.recipe(("Raf", "Shelf", "Fach"), 4, "RF-120", &Recipe::Rect { width: 1200.0, height: 420.0, radius: 0.0, hole: 9.0, inset: 25.0 })?;
    d.draw(
        ("Yan ayak", "Side leg", "Seitenfuß"),
        8,
        "YA-85",
        svg(850.0, 110.0, &format!("M0 0h850v110h-850z{}{}", circle(40.0, 55.0, 5.5), circle(810.0, 55.0, 5.5)), "M0 55H850"),
    )?;
    let door = "M20 0h560v380h-560v-20h-20v-340h20z M240 320h120a10 10 0 0 1 0 20h-120a10 10 0 0 1 0-20z";
    d.draw(("Dolap kapağı", "Cabinet door", "Schranktür"), 6, "KP-60", svg(580.0, 380.0, door, ""))?;
    Ok(d)
}

fn sign(lang: Lang) -> Result<Draft> {
    let mut d =
        Draft::new(lang, ("Örnek: tabela harfleri", "Sample: sign letters", "Beispiel: Schilderbuchstaben"), "acrylic", 5.0, "router", plain(Rotation::Free));
    d.stock(3050.0, 2050.0, 5000.0);
    // 400 mm yüksek düz harfler; iç boşluklara küçük parça girebilir.
    let letters = [
        ("A", 340.0, "M0 0h80l28 90h124l28-90h80l-125 400h-90z M130 155h80l-40 135z"),
        ("B", 280.0, "M0 0h165a110 110 0 0 1 60 205a100 100 0 0 1-65 195h-160z M75 70h80a45 45 0 0 1 0 90h-80z M75 230h75a40 40 0 0 1 0 100h-75z"),
        ("O", 400.0, "M0 200a200 200 0 1 0 400 0a200 200 0 1 0-400 0z M80 200a120 120 0 1 0 240 0a120 120 0 1 0-240 0z"),
        ("S", 280.0, "M20 0h150a110 110 0 0 1 0 235h-60a45 45 0 0 0 0 90h150v75h-150a120 120 0 0 1 0-240h60a43 43 0 0 0 0-85h-150z"),
        ("K", 300.0, "M0 0h80v140l45 50l85-190h90l-120 255l110 145h-95l-115-155v155h-80z"),
        ("T", 300.0, "M110 0h80v325h110v75h-300v-75h110z"),
    ];
    for (i, (name, w, path)) in letters.into_iter().enumerate() {
        d.draw((name, name, name), 4, &format!("H-{}", i + 1), svg(w, 400.0, path, ""))?;
    }
    d.recipe(("Montaj pulu", "Mounting disc", "Montagescheibe"), 40, "MP-60", &Recipe::Disc { outer: 60.0, inner: 8.0 })?;
    let star = (0..10)
        .map(|i| (if i % 2 == 0 { 110.0 } else { 45.0 }, TAU * f64::from(i) / 10.0 + TAU / 4.0))
        .map(|(r, a)| [115.0 + r * a.cos(), 100.0 + r * a.sin()]);
    let star: String = star.enumerate().map(|(i, p)| format!("{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, p[0], p[1])).collect();
    d.draw(("Yıldız", "Star", "Stern"), 12, "YZ-22", svg(230.0, 215.0, &format!("{star}z"), ""))?;
    Ok(d)
}

/// Bilinen dolap: 3 adet 600'lük, 2 adet 800'lük alt dolap (yükseklik 720, derinlik 560, levha 18).
fn wood(lang: Lang) -> Result<Draft> {
    let nest = Nest { method: Method::Saw, saw: Saw { stages: 3, ..Default::default() }, ..plain(Rotation::Grain) };
    let mut d = Draft::new(lang, ("Örnek: mutfak alt dolapları", "Sample: kitchen base units", "Beispiel: Küchenunterschränke"), "mel", 18.0, "saw", nest);
    d.stock(2800.0, 2070.0, 2500.0);
    let band = |id: &str, thickness: f64| Some(Band { name: material(id, lang).name, thickness, width: 22.0, deduct: true });
    let (thin, thick) = (band("band08", 0.8), band("band2", 2.0));
    // Ön kenar üsttedir: sol, alt, sağ, üst.
    let front = Finish { bands: [None, None, None, thin.clone()], ..Default::default() };
    let around = Finish { bands: std::array::from_fn(|_| thick.clone()), ..Default::default() };
    for (name, n, code, w, h) in [
        (("Yan", "Side", "Seite"), 10, "YN", 720.0, 560.0),
        (("Alt tabla 600", "Bottom 600", "Boden 600"), 3, "AT-6", 564.0, 560.0),
        (("Alt tabla 800", "Bottom 800", "Boden 800"), 2, "AT-8", 764.0, 560.0),
        (("Raf 600", "Shelf 600", "Fachboden 600"), 3, "RF-6", 562.0, 540.0),
        (("Raf 800", "Shelf 800", "Fachboden 800"), 2, "RF-8", 762.0, 540.0),
    ] {
        d.rect(name, n, code, w, h)?.finish = front.clone();
    }
    // Üst kuşak görünmez: damar kilidi bu parçalarda kalkar.
    for (name, n, code, w) in [(("Kuşak 600", "Rail 600", "Traverse 600"), 6, "KS-6", 564.0), (("Kuşak 800", "Rail 800", "Traverse 800"), 4, "KS-8", 764.0)] {
        d.rect(name, n, code, w, 100.0)?.rule = Some(Rule { rotation: Rotation::Quarter, mirror: false });
    }
    let hinge = Extra { name: material("hinge", lang).name, count: 2.0, price: 25.0 };
    for (name, n, code, h) in [(("Kapak 600", "Door 600", "Tür 600"), 3, "KP-6", 597.0), (("Kapak 400", "Door 400", "Tür 400"), 4, "KP-4", 397.0)] {
        let faces = [d.l("ön", "front", "vorn"), String::new()];
        d.rect(name, n, code, 716.0, h)?.finish = Finish { faces, extras: vec![hinge.clone()], ..around.clone() };
    }
    Ok(d)
}

/// Kenarı düz olmayan ve çatlağı olan granit plaka.
fn stone(lang: Lang) -> Result<Draft> {
    let mut d = Draft::new(
        lang,
        ("Örnek: granit tezgâh", "Sample: granite worktops", "Beispiel: Granit-Arbeitsplatten"),
        "granite",
        30.0,
        "waterjet",
        plain(Rotation::Quarter),
    );
    let name = d.l("Plaka 1 (örnek fiyat)", "Slab 1 (example price)", "Platte 1 (Beispielpreis)");
    d.plate(Plate {
        name,
        width: 2900.0,
        height: 1700.0,
        count: Some(1),
        cost: Some(12_000.0),
        outline: vec![
            [0.0, 40.0],
            [900.0, 0.0],
            [2150.0, 15.0],
            [2870.0, 60.0],
            [2900.0, 820.0],
            [2855.0, 1660.0],
            [1700.0, 1700.0],
            [600.0, 1685.0],
            [30.0, 1640.0],
        ],
        defects: vec![vec![[1960.0, 900.0], [2230.0, 1010.0], [2220.0, 1040.0], [1945.0, 930.0]]],
        ..Default::default()
    });
    d.stock(2900.0, 1700.0, 12_000.0);
    let sink = format!(
        "M0 0h1500v600h-1500z M500 110h460a20 20 0 0 1 20 20v340a20 20 0 0 1-20 20h-460a20 20 0 0 1-20-20v-340a20 20 0 0 1 20-20z{}",
        circle(730.0, 545.0, 17.5)
    );
    d.draw(("Evyeli tezgâh", "Sink worktop", "Arbeitsplatte Spüle"), 2, "TZ-1", svg(1500.0, 600.0, &sink, ""))?;
    let hob = "M0 0h1200v600h-1200z M330 55h540a15 15 0 0 1 15 15v460a15 15 0 0 1-15 15h-540a15 15 0 0 1-15-15v-460a15 15 0 0 1 15-15z";
    d.draw(("Ocaklı tezgâh", "Hob worktop", "Arbeitsplatte Kochfeld"), 2, "TZ-2", svg(1200.0, 600.0, hob, ""))?;
    d.rect(("Süpürgelik", "Upstand", "Wandabschluss"), 6, "SP-1", 1200.0, 60.0)?;
    d.recipe(("Ada köşe tablası", "Corner top", "Eckplatte Insel"), 2, "KT-1", &Recipe::L { width: 700.0, height: 700.0, web: 320.0, flange: 320.0 })?;
    Ok(d)
}

/// Tek yönlü, 80 mm yinelemeli ekose; ön, arka ve cep desende eşlenir.
fn textile(lang: Lang) -> Result<Draft> {
    let nest = Nest { method: Method::Roll, ..plain(Rotation::Fixed) };
    let mut d = Draft::new(lang, ("Örnek: ekose gömlek", "Sample: checked shirt", "Beispiel: kariertes Hemd"), "check", 0.0, "knife", nest);
    let name = d.l("Top (örnek fiyat)", "Roll (example price)", "Rolle (Beispielpreis)");
    d.plate(Plate {
        name,
        width: 10_000.0,
        height: 1500.0,
        count: Some(1),
        cost: Some(3000.0),
        weave: Some(Weave { step: [80.0, 80.0], offset: [0.0, 0.0] }),
        ..Default::default()
    });
    let seam = |point: Option<Point>| Finish { seam: 10.0, point, ..Default::default() };
    // Boy (çözgü) yönü x'tir. Arka yarım çizilir, kat kenarı alttadır.
    let back = svg(765.0, 270.0, "M0 0H745Q750 60 765 85L735 225Q600 205 510 270L0 262Z", "M510 270L500 262");
    d.draw(("Arka", "Back", "Rücken"), 3, "G-1", back)?.finish = Finish { fold: Some(1), ..seam(Some([510.0, 0.0])) };
    let front = svg(765.0, 270.0, "M0 0H660Q745 10 765 95L735 235Q600 200 510 270L0 262Z", "M30 0V255");
    d.draw(("Ön", "Front", "Vorderteil"), 3, "G-2", front)?.finish = seam(Some([510.0, 0.0]));
    d.twin();
    let sleeve = svg(590.0, 460.0, "M0 60L430 0Q560 110 590 230Q560 350 430 460L0 400Z", "M40 65V395");
    d.draw(("Kol", "Sleeve", "Ärmel"), 3, "G-3", sleeve)?.finish = seam(None);
    d.twin();
    d.draw(("Yaka", "Collar", "Kragen"), 6, "G-4", svg(90.0, 440.0, "M0 20Q15 220 0 420L70 440Q90 430 85 410Q95 220 85 30Q90 10 70 0Z", ""))?.finish =
        seam(None);
    d.rect(("Manşet", "Cuff", "Manschette"), 12, "G-5", 70.0, 250.0)?.finish = seam(None);
    d.draw(("Cep", "Pocket", "Tasche"), 3, "G-6", svg(140.0, 120.0, "M20 0H140V120H20L0 60Z", ""))?.finish = seam(Some([140.0, 0.0]));
    Ok(d)
}

/// Dış hattı serbest bir deri: kusur, 2. ve 3. kalite bölgeleri.
fn leather(lang: Lang) -> Result<Draft> {
    let mut d = Draft::new(lang, ("Örnek: ayakkabı sayası", "Sample: shoe uppers", "Beispiel: Schuhschäfte"), "leather", 1.6, "knife", plain(Rotation::Free));
    let around = |c: Point, r: f64, wave: f64, n: u32| -> Vec<Point> {
        let round = |v: f64| (v * 10.0).round() / 10.0;
        let at = |i: u32| TAU * f64::from(i) / f64::from(n);
        (0..n)
            .map(at)
            .map(|a| (a, r * (1.0 + wave * (4.0 * a).cos() + 0.4 * wave * (3.0 * a).sin())))
            .map(|(a, r)| [round(c[0] + r * a.cos()), round(c[1] + 0.8 * r * a.sin())])
            .collect()
    };
    let hide = around([1100.0, 900.0], 960.0, 0.1, 40);
    let b = snp_geom::bounds(hide.iter().copied());
    let hide: Vec<Point> = hide.iter().map(|p| [p[0] - b[0], p[1] - b[1]]).collect();
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let name = d.l("Deri 1 (örnek fiyat)", "Hide 1 (example price)", "Haut 1 (Beispielpreis)");
    let side = |x0: f64, x1: f64| vec![[x0, 0.0], [x1, 0.0], [x1, h], [x0, h]];
    d.plate(Plate {
        name,
        width: w,
        height: h,
        count: Some(2),
        cost: Some(1800.0),
        outline: hide,
        defects: vec![around([1200.0, 700.0], 35.0, 0.2, 10)],
        zones: vec![
            Zone { grade: 3, shape: side(0.0, 260.0) },
            Zone { grade: 3, shape: side(w - 260.0, w) },
            Zone { grade: 2, shape: around([620.0, 1150.0], 180.0, 0.1, 14) },
        ],
        ..Default::default()
    });
    let vamp = svg(236.0, 170.0, "M60 0H176Q236 20 236 85Q230 150 176 170H60Q0 150 0 110Q50 120 70 85Q50 50 0 60Q0 20 60 0Z", "M176 10V160");
    d.draw(("Yüz", "Vamp", "Vorderblatt"), 16, "S-1", vamp)?.finish.grade = Some(1);
    d.twin();
    let quarter = svg(260.0, 110.0, "M0 0H230Q260 30 250 80Q200 110 150 90Q90 70 40 105L0 95Z", "");
    d.draw(("Gamba", "Quarter", "Quartier"), 16, "S-2", quarter)?.finish.grade = Some(2);
    d.twin();
    d.draw(("Dil", "Tongue", "Zunge"), 16, "S-3", svg(130.0, 80.0, "M0 10Q60 0 110 5Q130 40 110 75Q60 80 0 70Z", ""))?.finish.grade = Some(3);
    d.recipe(("Topuk astarı", "Heel lining", "Fersenfutter"), 32, "S-4", &Recipe::Slot { width: 90.0, height: 45.0 })?.finish.grade = Some(3);
    Ok(d)
}

fn hobby(lang: Lang) -> Result<Draft> {
    let nest = Nest { repeat: Repeat::Auto, ..plain(Rotation::Free) };
    let mut d = Draft::new(lang, ("Örnek: hobi lazer", "Sample: hobby laser", "Beispiel: Hobbylaser"), "ply", 3.0, "laser", nest);
    (d.p.nest.gap, d.p.nest.edge) = (2.0, 5.0);
    d.stock(600.0, 400.0, 60.0);
    // Geçmeli kutu: parmaklar 3 mm derin, 20 mm aralıklı.
    let comb = "M0 0h20v3h20v-3h20v3h20v-3h20v3h20v-3h20v80h-140z";
    d.draw(("Kutu yanı", "Box side", "Kistenseite"), 8, "KT-1", svg(140.0, 80.0, comb, "M50 40H90"))?;
    d.draw(("Kutu tabanı", "Box base", "Kistenboden"), 2, "KT-2", svg(140.0, 140.0, "M0 0h20v3h20v-3h20v3h20v-3h20v3h20v-3h20v140h-140z", ""))?;
    d.recipe(("Anahtarlık", "Key tag", "Schlüsselanhänger"), 12, "AN-1", &Recipe::Rect { width: 60.0, height: 28.0, radius: 8.0, hole: 0.0, inset: 0.0 })?;
    let heart = "M45 80Q0 45 0 24A22.5 22.5 0 0 1 45 20A22.5 22.5 0 0 1 90 24Q90 45 45 80Z";
    d.draw(("Kalp", "Heart", "Herz"), 10, "SU-1", svg(90.0, 82.0, heart, ""))?;
    d.recipe(("Bardak altlığı", "Coaster", "Untersetzer"), 6, "BA-9", &Recipe::Disc { outer: 90.0, inner: 0.0 })?;
    Ok(d)
}
