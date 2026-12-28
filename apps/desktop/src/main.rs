//! Masaüstü kabuğu: pencere, dosya iletişim kutuları ve `call` köprüsü. İş mantığı `snp-app` içindedir.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod update;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Value, json};
use snp_app::{App, Config, Tools};
use tauri::{Emitter, Manager, State, async_runtime::spawn_blocking};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// Çift tıklanarak açılan proje; arayüz hazır olunca bir kez okur.
struct Startup(Mutex<Option<PathBuf>>);

#[tauri::command]
async fn call(app: State<'_, App>, name: String, args: Value) -> Result<Value, Value> {
    let app = app.inner().clone();
    spawn_blocking(move || app.call(&name, args)).await.unwrap_or_else(|e| Err(json!({ "message": e.to_string() })))
}

#[tauri::command]
fn startup(file: State<Startup>) -> Option<PathBuf> {
    file.0.lock().ok()?.take()
}

/// Arayüzün açabileceği adresler; başka hiçbir adres açılmaz.
const LINKS: [&str; 5] =
    ["https://www.ubden.com", "https://github.com/ubden/smartnestpro", "mailto:support@ubden.com", "https://www.gnu.org/licenses/", "https://signpath.org"];

fn allowed(url: &str) -> bool {
    let plain = url.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~:/#@".contains(&b));
    plain && LINKS.iter().any(|l| url.strip_prefix(l).is_some_and(|rest| rest.is_empty() || l.ends_with('/') || rest.starts_with(['/', '#'])))
}

#[tauri::command]
fn link(url: String) -> bool {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    allowed(&url) && std::process::Command::new(program).arg(url).spawn().is_ok()
}

/// Bulunan son sürüm; kurulum yalnız buradan başlar, adres arayüzden gelmez.
#[derive(Default)]
struct Found(Mutex<Option<update::File>>);

#[tauri::command]
async fn update_check(found: State<'_, Found>) -> Result<Option<update::Release>, update::Failed> {
    if update::from_store() {
        return Ok(None);
    }
    let r = spawn_blocking(update::latest).await.unwrap_or(Ok(None))?;
    if let Ok(mut f) = found.0.lock() {
        *f = r.as_ref().filter(|r| r.newer).and_then(|r| r.file.clone());
    }
    Ok(r)
}

#[tauri::command]
fn from_store() -> bool {
    update::from_store()
}

/// İndirir, doğrular, kurulumu başlatır ve uygulamayı kapatır.
#[tauri::command]
async fn update_install(app: tauri::AppHandle, found: State<'_, Found>) -> Result<(), update::Failed> {
    let Some(file) = found.0.lock().ok().and_then(|f| f.clone()) else { return Ok(()) };
    let teller = app.clone();
    let done = spawn_blocking(move || {
        let setup = update::fetch(&file, &mut |f| drop(teller.emit("update-progress", f)))?;
        update::install(&setup, &std::env::current_exe().map_err(|e| update::failed("disk", e))?)
    });
    done.await.unwrap_or(Ok(()))?;
    app.exit(0);
    Ok(())
}

fn project_in(args: &[String], folder: &Path) -> Option<PathBuf> {
    args.iter().skip(1).map(|a| folder.join(a)).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("snest")) && p.is_file())
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let tools = Tools::beside(&app.path().resource_dir()?);
    let config = Config { exe: std::env::current_exe()?, tools, data: app.path().app_local_data_dir()? };
    match App::new(config) {
        Ok(core) => {
            app.manage(core);
            let window = tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
            // Pencere küçük ekrana (1366 × 768 gibi) sığmaz; orada tüm ekranı kaplar.
            if let Ok(Some(m)) = window.current_monitor() {
                let screen = m.size().to_logical::<f64>(m.scale_factor());
                if screen.width < 1400.0 || screen.height < 920.0 {
                    window.maximize().ok();
                }
            }
        }
        // Pencere açılamıyorsa bile neden gösterilir.
        Err(e) => {
            let handle = app.handle().clone();
            app.dialog().message(format!("{e:#}")).title("SmartNestPro").kind(MessageDialogKind::Error).show(move |_| handle.exit(1));
        }
    }
    Ok(())
}

fn main() {
    if snp_app::worker() {
        return;
    }
    let folder = std::env::current_dir().unwrap_or_default();
    let first = project_in(&std::env::args().collect::<Vec<_>>(), &folder);
    tauri::Builder::default()
        // Ayarlar ve kurtarma dosyası tek oturuma aittir; ikinci açılış bu pencereyi öne getirir.
        .plugin(tauri_plugin_single_instance::init(|app, args, folder| {
            if let Some(w) = app.get_webview_window("main") {
                w.unminimize().ok();
                w.set_focus().ok();
            }
            if let Some(p) = project_in(&args, Path::new(&folder)) {
                app.emit("open-file", p).ok();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Startup(Mutex::new(first)))
        .manage(Found::default())
        .invoke_handler(tauri::generate_handler![call, startup, link, from_store, update_check, update_install])
        .setup(setup)
        .run(tauri::generate_context!())
        .expect("pencere açılamadı");
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_known_addresses_open() {
        for good in [
            "https://www.ubden.com",
            "https://www.ubden.com/terms-of-use",
            "https://github.com/ubden/smartnestpro/releases/latest",
            "https://github.com/ubden/smartnestpro#readme",
            "mailto:support@ubden.com",
        ] {
            assert!(super::allowed(good), "{good}");
        }
        for bad in [
            "https://www.ubden.com.ornek.net",
            "http://www.ubden.com",
            "https://github.com/ubden/smartnestpro2",
            "file:///C:/Windows",
            "calc.exe",
            "https://www.ubden.com/a b",
            "https://www.ubden.com/?x=%22",
            "",
        ] {
            assert!(!super::allowed(bad), "{bad}");
        }
    }
}
