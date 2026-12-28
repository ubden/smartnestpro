//! Makinedeki dosya adı: her denetleyicinin harf, uzunluk ve uzantı kuralı ayrıdır.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Case {
    #[default]
    Keep,
    Upper,
    Lower,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Naming {
    /// `{no}`, `{proje}`, `{plaka}`, `{malzeme}`, `{kalinlik}`, `{rev}`; İngilizce adları da geçer.
    pub pattern: String,
    /// Uzantısız adın en çok harfi; 0 sınırsız.
    pub max: usize,
    pub case: Case,
    /// Yalnız İngilizce harf, rakam, `-` ve `_`.
    pub plain: bool,
    /// Boşsa dosyanın kendi uzantısı.
    pub extension: String,
}

impl Default for Naming {
    fn default() -> Self {
        Self { pattern: "{no}".into(), max: 0, case: Case::Keep, plain: true, extension: String::new() }
    }
}

/// Bundan kısa ada program numarası ile revizyon birlikte sığmaz.
pub const SHORTEST: usize = 8;

/// Kalıbın alanları. `number` her adda bulunur: program onunla tanınır.
#[derive(Clone, Debug, Default)]
pub struct Values {
    pub number: String,
    pub project: String,
    pub sheet: String,
    pub material: String,
    pub thickness: String,
    pub revision: u32,
}

/// Türkçe ve Almanca harflerin İngilizce karşılığı; öbürleri alt çizgi olur.
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => out.push(c),
            'ç' => out.push('c'),
            'Ç' => out.push('C'),
            'ğ' => out.push('g'),
            'Ğ' => out.push('G'),
            'ı' => out.push('i'),
            'İ' => out.push('I'),
            'ö' => out.push('o'),
            'Ö' => out.push('O'),
            'ş' => out.push('s'),
            'Ş' => out.push('S'),
            'ü' => out.push('u'),
            'Ü' => out.push('U'),
            'ä' | 'â' | 'à' | 'á' => out.push('a'),
            'Ä' | 'Â' => out.push('A'),
            'î' => out.push('i'),
            'û' => out.push('u'),
            'é' | 'è' | 'ê' => out.push('e'),
            'ß' => out.push_str("ss"),
            '×' => out.push('x'),
            _ if !out.ends_with('_') => out.push('_'),
            _ => {}
        }
    }
    out
}

/// Hiçbir işletim sisteminin dosya adında kabul etmediği işaretler.
fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect()
}

/// `con.nc` gibi adları Windows aygıt sayar.
fn reserved(s: &str) -> bool {
    let s = s.to_ascii_uppercase();
    matches!(s.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (s.len() == 4 && (s.starts_with("COM") || s.starts_with("LPT")) && s.as_bytes()[3].is_ascii_digit())
}

impl Naming {
    fn letters(&self, s: &str) -> String {
        let s = if self.plain { plain(s) } else { clean(s) };
        match self.case {
            Case::Keep => s,
            Case::Upper => s.to_uppercase(),
            Case::Lower => s.to_lowercase(),
        }
    }

    fn fill(&self, v: &Values, most: usize) -> String {
        let cut = |s: &str| s.trim().chars().take(most).collect::<String>().trim_end().to_owned();
        let (mut out, mut rest) = (String::new(), self.pattern.trim());
        let (mut number, mut revision) = (false, false);
        while let Some((i, j)) = rest.find('{').and_then(|i| rest[i..].find('}').map(|j| (i, i + j))) {
            out += &rest[..i];
            match rest[i + 1..j].trim() {
                "no" | "number" | "nummer" => {
                    out += &v.number;
                    number = true;
                }
                "proje" | "project" | "projekt" => out += &cut(&v.project),
                "plaka" | "sheet" | "platte" => out += &cut(&v.sheet),
                "malzeme" | "material" => out += &cut(&v.material),
                "kalinlik" | "thickness" | "dicke" => out += &v.thickness,
                "rev" => {
                    out += &v.revision.to_string();
                    revision = true;
                }
                _ => out += &rest[i..=j],
            }
            rest = &rest[j + 1..];
        }
        out += rest;
        if !number {
            out = if out.trim().is_empty() { v.number.clone() } else { format!("{}-{}", v.number, out) };
        }
        if v.revision > 1 && !revision {
            out += &format!("-r{}", v.revision);
        }
        let out = self.letters(&out);
        out.trim_matches([' ', '.', '_', '-']).to_owned()
    }

    /// Uzantısıyla dosya adı. Sınıra sığmazsa önce proje, plaka ve malzeme adları kısalır;
    /// program numarası ile revizyon hiçbir zaman kesilmez.
    pub fn name(&self, v: &Values, extension: &str) -> String {
        let most = if self.max == 0 { 120 } else { self.max.max(SHORTEST) };
        let fits = |s: &String| s.chars().count() <= most;
        let mut name = (1..=40).rev().map(|n| self.fill(v, n)).find(fits).unwrap_or_else(|| {
            let bare: String = v.number.chars().filter(char::is_ascii_alphanumeric).collect();
            let short = self.letters(&if v.revision > 1 { format!("{bare}r{}", v.revision) } else { bare });
            let extra = short.chars().count().saturating_sub(most);
            short.chars().skip(extra).collect()
        });
        if name.is_empty() || reserved(&name) {
            name = format!("P{name}");
        }
        let own = self.extension.trim().trim_start_matches('.');
        let extension = self.letters(if own.is_empty() { extension } else { own });
        if extension.is_empty() { name } else { format!("{name}.{extension}") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Values {
        Values {
            number: "N-0042".into(),
            project: "Şanlıurfa çöp kovası / üst".into(),
            sheet: "Plaka 1500×3000".into(),
            material: "S235".into(),
            thickness: "1.5".into(),
            revision: 1,
        }
    }

    fn rule(pattern: &str, max: usize) -> Naming {
        Naming { pattern: pattern.into(), max, ..Default::default() }
    }

    #[test]
    fn turkish_letters_become_plain() {
        assert_eq!(rule("{no}-{proje}", 0).name(&values(), "nc"), "N-0042-Sanliurfa_cop_kovasi_ust.nc");
        let own = Naming { plain: false, ..rule("{no} {proje}", 0) };
        assert_eq!(own.name(&values(), "dxf"), "N-0042 Şanlıurfa çöp kovası - üst.dxf");
    }

    #[test]
    fn number_and_revision_survive_every_limit() {
        for max in 8..60 {
            for revision in [1, 2, 12] {
                for number in ["N-0042", "N-12345"] {
                    let v = Values { revision, number: number.into(), ..values() };
                    let name = rule("{proje}_{malzeme}_{kalinlik}_{no}", max).name(&v, "nc");
                    let stem = name.strip_suffix(".nc").unwrap();
                    assert!(stem.chars().count() <= max, "{name} {max}");
                    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
                    assert!(stem.contains(&digits), "{name}");
                    assert!(revision == 1 || stem.contains(&format!("r{revision}")), "{name}");
                }
            }
        }
    }

    #[test]
    fn number_is_added_when_the_pattern_forgets_it() {
        assert_eq!(rule("{malzeme}", 0).name(&values(), "nc"), "N-0042-S235.nc");
        assert_eq!(rule("", 0).name(&values(), "nc"), "N-0042.nc");
        assert_eq!(rule("{bilinmeyen}", 0).name(&values(), "nc"), "N-0042-_bilinmeyen.nc");
    }

    #[test]
    fn case_extension_and_reserved_names() {
        let n = Naming { case: Case::Upper, extension: ".tap".into(), ..rule("{no}_{proje}", 20) };
        assert_eq!(n.name(&values(), "nc"), "N-0042_SANLIURFA_COP.TAP");
        let v = Values { number: "CON".into(), ..Default::default() };
        assert_eq!(rule("{no}", 0).name(&v, "nc"), "PCON.nc");
        let v = Values { number: "../../x".into(), ..Default::default() };
        assert!(!rule("{no}", 0).name(&v, "nc").contains(['/', '\\']));
        let n = Naming { plain: false, ..rule("{no}", 0) };
        assert!(!n.name(&v, "nc").contains(['/', '\\']));
    }

    #[test]
    fn revision_place_can_be_chosen() {
        let v = Values { revision: 3, ..values() };
        assert_eq!(rule("{no}_R{rev}", 0).name(&v, "nc"), "N-0042_R3.nc");
        assert_eq!(rule("{no}", 0).name(&v, "nc"), "N-0042-r3.nc");
    }
}
