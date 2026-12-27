//! Yerleştirme motorlarının ortak arayüzü.
//!
//! Uygulamanın geri kalanı yalnız [`race::Race`] ile konuşur: motorlar ayrı süreçlerde aynı
//! anda çalışır, her sonuç aramadan bağımsız geometri kodu kullanan denetimden ([`check`]) geçer ve
//! en iyisi gösterilir. Geçersiz bir yerleşim çağırana hiç ulaşmaz.

use anyhow::Result;
pub use nestbolt_validator::job::{Job, Layout, Margins, Mode, Part, Placement, Report, Rotations, Sheet, Stock};
pub use nestbolt_validator::{Polygon, RigidTransform, Units};
use serde::{Deserialize, Serialize};

pub mod bar;
pub mod check;
pub mod cloth;
mod dunnock;
mod nestbolt;
pub mod packing;
pub mod pattern;
pub mod place;
pub mod race;
pub mod remnant;
pub mod repeat;
pub mod saw;
mod stage;
pub mod terms;
mod turn;
pub mod worker;

pub use bar::Proof;
pub use check::{check, checked};
pub use cloth::Weave;
pub use dunnock::Dunnock;
pub use nestbolt::Nestbolt;
pub use repeat::{Repeat, programs};
pub use saw::Saw;
pub use terms::{Open, Terms, Zone};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SolveOptions {
    /// Toplam süre bütçesi (saniye), en çok 300.
    pub seconds: f64,
    pub seed: u64,
    /// Süre yerine iş miktarıyla sınırla: aynı girdi ve tohum her çalıştırmada aynı sonucu verir.
    #[serde(default)]
    pub repeatable: bool,
}

/// Doğrulayıcının ölçtüğü sonuç (mm, mm²).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Metrics {
    pub sheets_used: usize,
    pub placed_parts: usize,
    pub requested_parts: usize,
    pub placed_area: f64,
    /// Kullanılan plakaların tam alanı.
    pub full_stock_area: f64,
    /// Son plakanın kullanılmayan ucu düşülmüş alan; sıralama ölçütü.
    pub material_area: f64,
    pub normalized_material: f64,
    pub utilization: f64,
    pub last_sheet_used_height: f64,
    /// Kalanı en büyük plakanın sırası; `last_sheet_used_height` ona aittir.
    #[serde(default)]
    pub last_sheet: usize,
    /// Dolgu dışı yerleşen alan, parça ağırlığıyla; önce bu büyütülür.
    #[serde(default)]
    pub value: f64,
    /// Kullanılan malzeme, plaka maliyetiyle; sonra bu küçültülür.
    #[serde(default)]
    pub cost: f64,
    #[serde(default)]
    pub filler_area: f64,
    /// `last_sheet` üzerinde bütün kalan dikdörtgen: x, y, en, boy.
    #[serde(default)]
    pub rest: Option<[f64; 4]>,
    /// Testere kesimlerinin toplam sayısı.
    #[serde(default)]
    pub cuts: usize,
}

pub trait NestEngine {
    fn name(&self) -> &'static str;

    /// Bu işi çözebilir mi? Çözemediği aşamayı Nestbolt üstlenir.
    fn accepts(&self, _job: &Job) -> bool {
        true
    }

    /// Bütçe bitene kadar arar, buldukça bildirir. İptal yoktur: süreç sonlandırılır.
    fn solve(&self, job: &Job, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()>;
}

/// Önce daha çok (ve öncelikli) yerleşen alan, sonra daha ucuz malzeme (son plakanın kalanı
/// düşülmüş), en son daha çok dolgu.
pub fn better(a: &Metrics, b: &Metrics) -> bool {
    let close = |x: f64, y: f64| (x - y).abs() <= 1e-6 * y.abs().max(1.0);
    if !close(a.value, b.value) {
        return a.value > b.value;
    }
    if (a.cost - b.cost).abs() > 1e-9 * b.cost.max(1.0) {
        return a.cost < b.cost;
    }
    a.filler_area > b.filler_area * (1.0 + 1e-6)
}
