use std::sync::Arc;
use tokio::sync::Mutex;
use tauri::async_runtime::JoinHandle;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppMode {
    InfoView,
    InactivityVideo,
    ModalOpen,
    FirstStart,
    Minimized,
}

pub struct AppState {
    pub maximize_timer: Arc<Mutex<Option<JoinHandle<()>>>>,
    pub restore_timer: Arc<Mutex<Option<JoinHandle<()>>>>,
    pub enforce_always_on_top: Arc<Mutex<bool>>,
    pub current_mode: Arc<Mutex<AppMode>>,
    pub is_restoring_from_idle: Arc<std::sync::atomic::AtomicBool>,
    pub last_mode_change_ms: Arc<std::sync::atomic::AtomicU64>,
}

/// Devuelve la ruta del directorio userData de la app
pub fn get_user_data_dir(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().expect("No se pudo obtener app_data_dir")
}

/// Elimina el prefijo verbatim `\\?\` de Windows para compatibilidad con Win32 APIs (SetDllDirectoryW, asset protocol, etc.).
pub fn strip_verbatim_prefix(path: &std::path::Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// Devuelve la ruta limpia del directorio de recursos (en debug hace fallback a `src-tauri/resources` si no existe `videos/`).
pub fn get_resource_dir(app: &AppHandle) -> PathBuf {
    let res = strip_verbatim_prefix(&app.path().resource_dir().expect("No se pudo obtener resource_dir"));
    #[cfg(debug_assertions)]
    {
        if !res.join("videos").exists() {
            let dev_res = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources");
            if dev_res.join("videos").exists() {
                return dev_res;
            }
        }
    }
    res
}

/// Devuelve la ruta limpia del directorio `lib/` que contiene `libmpv-wrapper.dll` y `libmpv-2.dll`.
pub fn get_lib_dir(app: &AppHandle) -> PathBuf {
    let res = strip_verbatim_prefix(&app.path().resource_dir().unwrap_or_default());
    let prod_lib = res.join("lib");
    if prod_lib.exists() {
        return prod_lib;
    }
    #[cfg(debug_assertions)]
    {
        let dev_lib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib");
        if dev_lib.exists() {
            return dev_lib;
        }
    }
    prod_lib
}


pub fn chrono_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
