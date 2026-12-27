//! Çekirdeğin dışarıdan istediği üç şey: saat, dosya ve ayrı süreç. Masaüstünde bunlar işletim
//! sisteminindir. Tarayıcıda dosyalar sekmenin belleğinde, süreçler Web Worker'dadır; uygulamanın
//! geri kalanı hangisinde çalıştığını bilmez.
pub mod disk;
pub mod run;

pub use web_time::{Instant, SystemTime, UNIX_EPOCH};

/// Tarayıcıda mı çalışıyoruz?
pub const WEB: bool = cfg!(target_family = "wasm");

/// Süreç numarası; tarayıcıda süreç yoktur.
pub fn pid() -> u32 {
    if WEB { 0 } else { std::process::id() }
}

/// Aynı anda çalıştırılabilecek iş sayısı.
pub fn cores() -> usize {
    if WEB { 1 } else { std::thread::available_parallelism().map_or(2, |n| n.get()) }
}
