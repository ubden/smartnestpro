//! Dunnock'un C arayüzü (`include/dunnock.h`, ABI 6).
//!
//! Kitaplık yalnız çözüm sürecinde yüklenir: içinde bir hata olursa uygulama değil o
//! süreç kapanır.
use std::path::Path;

use anyhow::Result;
#[cfg(not(target_family = "wasm"))]
use {
    anyhow::{Context, bail, ensure},
    libloading::{Library, Symbol},
    std::ffi::{CStr, c_char},
};

/// Alt süreci normalin bir altındaki önceliğe alır. Windows dışında etkisizdir.
pub fn lower_priority(child: &std::process::Child) {
    #[cfg(windows)]
    {
        use std::{ffi::c_void, os::windows::io::AsRawHandle};
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetPriorityClass(process: *mut c_void, class: u32) -> i32;
        }
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
        // SAFETY: tutamaç `child` yaşadıkça geçerlidir. Başarısızlık zararsızdır: öncelik normal kalır.
        unsafe { SetPriorityClass(child.as_raw_handle(), BELOW_NORMAL_PRIORITY_CLASS) };
    }
    #[cfg(not(windows))]
    let _ = child;
}

/// Tarayıcıda yerel kitaplık yüklenemez; çağıran, kitaplık yokmuş gibi davranır.
#[cfg(target_family = "wasm")]
pub struct Dunnock;

#[cfg(target_family = "wasm")]
impl Dunnock {
    pub fn load(_: &Path) -> Result<Self> {
        anyhow::bail!("tarayıcıda yerel kitaplık yüklenemez")
    }

    pub fn compute(&self, _: &[u8]) -> Result<String> {
        anyhow::bail!("tarayıcıda yerel kitaplık yüklenemez")
    }
}

#[cfg(not(target_family = "wasm"))]
type Compute = unsafe extern "C" fn(*const u8, i64, *mut *mut c_char) -> i32;
#[cfg(not(target_family = "wasm"))]
type Free = unsafe extern "C" fn(*mut c_char);
#[cfg(not(target_family = "wasm"))]
type Version = unsafe extern "C" fn() -> i32;

pub const ABI: i32 = 6;

#[cfg(not(target_family = "wasm"))]
pub struct Dunnock(Library);

#[cfg(not(target_family = "wasm"))]
impl Dunnock {
    /// `path` uygulamanın kendi kaynak klasöründeki tam yol olmalıdır.
    pub fn load(path: &Path) -> Result<Self> {
        ensure!(path.is_absolute(), "kitaplık yolu tam olmalı");
        // SAFETY: uygulamayla gelen, özeti bilinen kitaplık; yüklenirken yan etkisi yok.
        let lib = unsafe { Library::new(path) }.with_context(|| format!("{} yüklenemedi", path.display()))?;
        // SAFETY: imza dunnock.h ile aynı; parametresiz, sabit döndürür.
        let version = unsafe {
            let f: Symbol<Version> = lib.get(b"dunnock_abi_version\0")?;
            f()
        };
        ensure!(version == ABI, "Dunnock ABI {version}, beklenen {ABI}");
        Ok(Self(lib))
    }

    /// `docs/input-format.md` biçimindeki arabelleği çözer, JSON döndürür.
    pub fn compute(&self, input: &[u8]) -> Result<String> {
        let mut out: *mut c_char = std::ptr::null_mut();
        // SAFETY: imzalar dunnock.h ile aynı. `input` çağrı boyunca yaşar ve boyu doğrudur.
        // Durum 0 ise `out` sıfırla biten UTF-8 metindir; kopyalanıp bir kez geri verilir.
        unsafe {
            let compute: Symbol<Compute> = self.0.get(b"dunnock_compute\0")?;
            let free: Symbol<Free> = self.0.get(b"dunnock_free\0")?;
            match compute(input.as_ptr(), i64::try_from(input.len())?, &mut out) {
                0 if !out.is_null() => {
                    let text = CStr::from_ptr(out).to_string_lossy().into_owned();
                    free(out);
                    Ok(text)
                }
                1 => bail!("Dunnock girdiyi kabul etmedi"),
                2 => bail!("Dunnock ayarları kabul etmedi"),
                3 => bail!("Dunnock plaka ölçüsünü kabul etmedi"),
                n => bail!("Dunnock iç hatası ({n})"),
            }
        }
    }
}
