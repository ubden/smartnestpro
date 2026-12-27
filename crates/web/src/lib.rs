//! Tarayıcı demosunun WebAssembly girişi. Masaüstüyle aynı `App` bir Web Worker'da çalışır.
//!
//! Aynı modülün üç kopyası vardır: uygulama ([`open`], [`call`], [`tick`]), dosya ve post
//! okuyan yalıtılmış kopya ([`answer`]) ve arama yapan kopya ([`solve`]). Masaüstünde bunlar
//! ayrı süreçlerdir.
#![cfg(target_family = "wasm")]
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use js_sys::{Function, Uint8Array};
use serde_json::{Value, json};
use snp_app::{App, Config, Tools};
use snp_host::{disk, run};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console)]
    fn error(text: &str);
}

struct Page {
    ask: Function,
    start: Function,
    stop: Function,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}
static APP: OnceLock<App> = OnceLock::new();

fn page<T>(f: impl FnOnce(&Page) -> T) -> Option<T> {
    PAGE.with_borrow(|p| p.as_ref().map(f))
}

fn app() -> Result<&'static App, JsValue> {
    APP.get().ok_or_else(|| "uygulama açılmadı".into())
}

fn text(e: &JsValue) -> String {
    e.as_string().or_else(|| e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message()))).unwrap_or_default()
}

/// Panikler tarayıcı konsoluna yazılır; kopya ondan sonra kullanılmaz.
#[wasm_bindgen(start)]
pub fn begin() {
    std::panic::set_hook(Box::new(|p| error(&p.to_string())));
}

/// Uygulamayı açar. `ask(mode, bytes)` yalıtılmış kopyaya sorar, `start(id, mode, request)`
/// aramayı başlatır, `stop(id)` hemen kapatır.
#[wasm_bindgen]
pub fn open(ask: Function, start: Function, stop: Function) -> Result<(), JsValue> {
    PAGE.set(Some(Page { ask, start, stop }));
    run::connect(run::Page {
        ask: |mode, input| {
            let out = page(|p| p.ask.call2(&JsValue::NULL, &mode.into(), &Uint8Array::from(input))).ok_or("sayfa yok")?;
            out.map(|v| Uint8Array::new(&v).to_vec()).map_err(|e| text(&e))
        },
        start: |id, mode, request| drop(page(|p| p.start.call3(&JsValue::NULL, &id.into(), &mode.into(), &request.into()))),
        stop: |id| drop(page(|p| p.stop.call1(&JsValue::NULL, &id.into()))),
    });
    let config = Config { exe: PathBuf::new(), tools: Tools::default(), data: PathBuf::from("/veri") };
    let app = App::new(config).map_err(|e| JsValue::from(format!("{e:#}")))?;
    APP.set(app).map_err(|_| "uygulama zaten açık".into())
}

/// Komut; hata da JSON metnidir ve fırlatılır.
#[wasm_bindgen]
pub fn call(name: &str, args: &str) -> Result<String, JsValue> {
    let args: Value = serde_json::from_str(args).map_err(|e| JsValue::from(json!({ "message": e.to_string() }).to_string()))?;
    app()?.call(name, args).map(|v| v.to_string()).map_err(|e| e.to_string().into())
}

/// Aramadan gelen satır; `None` aramanın kapandığını bildirir.
#[wasm_bindgen]
pub fn line(id: u32, text: Option<String>) {
    run::line(id, text.map_or(run::Line::End, run::Line::Text));
}

/// Süren aramayı ilerletir; `save` ise bekleyen değişikliği kurtarma dosyasına yazar.
/// Kurtarma dosyası yenilendiyse `true`.
#[wasm_bindgen]
pub fn tick(save: bool) -> Result<bool, JsValue> {
    Ok(app()?.tick(save))
}

/// Ayar veritabanının değişiklik sayısı; artınca sayfa [`image`] çıktısını saklar.
#[wasm_bindgen]
pub fn changes() -> Result<f64, JsValue> {
    Ok(app()?.changes() as f64)
}

#[wasm_bindgen]
pub fn image() -> Result<Vec<u8>, JsValue> {
    app()?.image().map_err(|e| format!("{e:#}").into())
}

/// Bellekteki dosyalar: sayfa, seçilen projeyi buraya koyar ve kaydedileni buradan alır.
#[wasm_bindgen]
pub fn put(path: &str, bytes: &[u8]) {
    disk::write(Path::new(path), bytes).ok();
}

#[wasm_bindgen]
pub fn has(path: &str) -> bool {
    disk::is_file(Path::new(path))
}

#[wasm_bindgen]
pub fn take(path: &str) -> Option<Vec<u8>> {
    disk::read(Path::new(path)).ok()
}

/// Yalıtılmış kopya: tek soru, tek yanıt.
#[wasm_bindgen]
pub fn answer(mode: &str, input: &[u8]) -> Vec<u8> {
    snp_app::answer(mode, input)
}

/// Arama yapan kopya: her sonuç `send` ile tek satır JSON olarak gider.
#[wasm_bindgen]
pub fn solve(request: &str, send: &Function) {
    snp_engine::worker::answer(request, &|m| {
        let line = serde_json::to_string(&m).unwrap_or_default();
        send.call1(&JsValue::NULL, &line.into()).ok();
    });
}
