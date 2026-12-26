mod commands;
mod guardian;
mod setup;
mod state;

use std::fs;
use std::sync::Arc;
use tauri::{Emitter, Manager};
use tauri_plugin_store::StoreExt;
use tokio::sync::Mutex;

use crate::commands::{system, vault, window};
use crate::setup::run_system_setup;
use crate::state::AppState;
/// Punto de entrada principal de la aplicación Tauri.
/// Configura plugins, estado global, handlers de comandos y eventos de ventana.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Habilitar aceleración por hardware segura (respetando GPU blocklist) y límites holgados de memoria/caché en WebView2 para operación 24/7
    #[cfg(windows)]
    std::env::set_var(
        "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
        "--enable-gpu-rasterization --disable-features=UseHardwareOverlay --disable-background-timer-throttling --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --aggressive-cache-discard --disk-cache-size=10485760 --media-cache-size=67108864 --js-flags=--max-old-space-size=512"
    );

    tauri::Builder::default()
        // Configuración de Logs: Guarda logs en archivo y los muestra en consola/webview
        .plugin(
            tauri_plugin_log::Builder::default()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: Some("zenit".to_string()),
                    }),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Webview),
                ])
                .level(log::LevelFilter::Info)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .max_file_size(1_000_000) // 1MB
                .build(),
        )
        // Inicialización de Plugins estándar de Tauri
        .plugin(tauri_plugin_dialog::init()) // Diálogos nativos
        .plugin(tauri_plugin_store::Builder::new().build()) // Persistencia de datos simple
        .plugin(tauri_plugin_notification::init()) // Notificaciones de sistema
        .plugin(tauri_plugin_prevent_default::init()) // Previene shortcuts de navegador (F5, etc.)
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        )) // Inicio automático con el SO
        // Manejo de Instancia Única: Si se intenta abrir otra vez, enfoca la ventana existente
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_libmpv::init())
        // Configuración Inicial (Setup)
        .setup(|app| {
            // Configurar el directorio DLL para incluir el subdirectorio \lib\
            // Esto permite que libmpv-wrapper.dll encuentre libmpv-2.dll y las dependencias de VC++ sin problemas.
            #[cfg(windows)]
            {
                use std::os::windows::ffi::OsStrExt;

                let clean_res_dir = crate::state::get_resource_dir(app.handle());
                let lib_dir = crate::state::get_lib_dir(app.handle());

                // Desbloqueo nativo síncrono de Zone.Identifier (SmartScreen) antes de cargar libmpv o videos.
                // Es instantáneo (<1ms), no lanza PowerShell y evita race conditions al iniciar libmpv.
                if lib_dir.exists() {
                    log::info!("[Setup] Registrando directorio DLL libmpv: {:?}", lib_dir);
                    unblock_zone_identifier_recursive(&lib_dir);
                    let mut path_utf16: Vec<u16> = lib_dir.as_os_str().encode_wide().collect();
                    path_utf16.push(0); // Null terminator
                    unsafe {
                        windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW(
                            path_utf16.as_ptr(),
                        );
                    }
                } else {
                    log::warn!("[Setup] Directorio libmpv no encontrado en {:?}", lib_dir);
                }
                let videos_dir = clean_res_dir.join("videos");
                if videos_dir.exists() {
                    unblock_zone_identifier_recursive(&videos_dir);
                }
            }

            // 0. Bloqueo Nativo (Hard Block): Informa a Windows que la pantalla y el sistema DEBEN estar activos
            #[cfg(windows)]
            unsafe {
                use windows_sys::Win32::System::Power::{
                    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
                };
                SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
            }

            // 1. Gestionar el Estado Global de la aplicación
            app.manage(AppState {
                maximize_timer: Arc::new(Mutex::new(None)), // Timer para auto-restaurar tras inactividad
                restore_timer: Arc::new(Mutex::new(None)),  // Timer para vigilar la restauración
                enforce_always_on_top: Arc::new(Mutex::new(true)), // Flag para vigilancia de foco
                current_mode: Arc::new(Mutex::new(crate::state::AppMode::InfoView)),
                is_restoring_from_idle: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                last_mode_change_ms: Arc::new(std::sync::atomic::AtomicU64::new(
                    crate::state::chrono_millis() as u64,
                )),
            });

            // 2. Ejecutar configuración del sistema (Energía, Registro, etc.)
            run_system_setup();



            // 3. Iniciar el "Guardián" de teclado (Bloqueo de shortcuts de sistema)
            guardian::start_keyboard_guardian();

            #[cfg(desktop)]
            let _ = app
                .handle()
                .plugin(tauri_plugin_window_state::Builder::default().build());

            // 4. Asegurar directorios de datos y videos personalizados
            let user_data = app.path().app_data_dir().unwrap_or_default();
            let _ = fs::create_dir_all(&user_data);
            let _ = fs::create_dir_all(user_data.join("custom-videos"));

            // Limpiar caché de WebView (Evita acumulación de basura en el kiosk)
            #[cfg(not(debug_assertions))]
            crate::setup::cleanup_cache(&user_data);

            // 5. Migración de datos (config.json antiguo a store.json moderno)
            let config_path = user_data.join("config.json");
            if config_path.exists() {
                if let Ok(data) = fs::read_to_string(&config_path) {
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&data) {
                        if let Ok(store) = app.store("store.json") {
                            store.set("specs", value);
                            let _ = store.save();
                            let backup_path = user_data.join("config.json.bak");
                            if backup_path.exists() {
                                let _ = fs::remove_file(&backup_path);
                            }
                            let _ = fs::rename(&config_path, &backup_path);
                            log::info!("[Zenit] Migración config.json → store.json completada");
                        }
                    }
                }
            }

            // 6. Habilitar el inicio automático (Autostart)
            {
                use tauri_plugin_autostart::ManagerExt;
                let _ = app.autolaunch().enable();
            }

            // 7. Limpiar archivos huérfanos de videos borrados
            vault::cleanup_orphan_videos(app.handle());

            // 8. Registrar handle global para el guardián de energía
            guardian::set_app_handle(app.handle().clone());

            // 9. Bucle de vigilancia activa de energía: refresca SetThreadExecutionState cada 30 segundos
            #[cfg(windows)]
            tauri::async_runtime::spawn(async move {
                use windows_sys::Win32::System::Power::{
                    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
                };
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    unsafe {
                        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
                    }
                }
            });

            // 10. Forzar que la ventana principal se ubique en la pantalla principal del sistema antes de mostrarse
            if let Some(main_window) = app.get_webview_window("main") {
                if let Ok(hwnd) = main_window.hwnd() {
                    guardian::protect_main_window_proc(hwnd.0 as _);
                }
                if let Ok(Some(primary_monitor)) = main_window.primary_monitor() {
                    let pos = primary_monitor.position();
                    let _ = main_window.set_fullscreen(false);
                    let _ = main_window.set_position(*pos);
                    let _ = main_window.set_fullscreen(true);
                }
            }

            // 11. Watchdog de Responsividad de Frontend (Heartbeat JS con escalamiento seguro)
            let app_handle_hb = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                const STALE_RELOAD_SECS: u64 = 25;
                const RELOAD_GRACE_SECS: u64 = 35;
                let mut reload_attempted_at: Option<std::time::Instant> = None;

                tokio::time::sleep(tokio::time::Duration::from_secs(20)).await;
                loop {
                    tokio::time::sleep(tokio::time::Duration::from_secs(10)).await;
                    let last_hb = system::get_last_heartbeat();
                    if last_hb == 0 {
                        continue;
                    }
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    let stale_secs = now.saturating_sub(last_hb);

                    if stale_secs <= STALE_RELOAD_SECS {
                        reload_attempted_at = None;
                        continue;
                    }

                    match reload_attempted_at {
                        None => {
                            reload_attempted_at = Some(std::time::Instant::now());
                            log::error!(
                                "[Heartbeat Watchdog] Frontend sin latidos por {}s (UI congelada). Solicitando recarga de ventana...",
                                stale_secs
                            );
                            if let Some(main_win) = app_handle_hb.get_webview_window("main") {
                                let _ = main_win.eval("window.location.reload()");
                            }
                        }
                        Some(tried_at) if tried_at.elapsed().as_secs() >= RELOAD_GRACE_SECS => {
                            log::error!(
                                "[Heartbeat Watchdog] WebView2 no respondió {}s después de reload() (stale {}s). Escalando a reinicio completo...",
                                tried_at.elapsed().as_secs(),
                                stale_secs
                            );
                            window::do_restart(&app_handle_hb);
                            break;
                        }
                        Some(_) => {
                            // Esperar dentro del periodo de gracia a que termine la recarga sin provocar bucle
                        }
                    }
                }
            });

            // 12. Motor Principal de Estado e Inactividad (Rust Master Engine) + Reciclaje Preventivo 24h
            let app_handle_state = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                const IDLE_LIMIT_MS: u64 = 90_000;
                const ACTIVITY_THRESHOLD_MS: u64 = 3_000;
                const PREVENTIVE_RECYCLE_SECS: u64 = 24 * 60 * 60; // 24 horas
                let app_start_time = std::time::Instant::now();
                let mut last_mode_change = std::time::Instant::now();
                let mut info_view_start = std::time::Instant::now();
                let mut prev_mode = crate::state::AppMode::InfoView;

                tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                loop {
                    tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
                    let idle_time = window::get_system_idle_time();
                    let state = app_handle_state.state::<AppState>();
                    let mut guard = state.current_mode.lock().await;

                    // Si el modo cambió desde el exterior (ej. Vue finalizó playlist y llamó a set_app_mode)
                    if prev_mode != *guard {
                        if *guard == crate::state::AppMode::InfoView {
                            info_view_start = std::time::Instant::now();
                            log::info!("[Rust Master Engine] Estado cambiado exteriormente a InfoView. Reiniciado contador de 90s.");
                        }
                        last_mode_change = std::time::Instant::now();
                        prev_mode = *guard;
                    }

                    match *guard {
                        crate::state::AppMode::InfoView => {
                            let info_view_duration_ms = info_view_start.elapsed().as_millis() as u64;
                            if idle_time >= IDLE_LIMIT_MS && info_view_duration_ms >= IDLE_LIMIT_MS {
                                // Reciclaje preventivo silencioso tras 24h continuas de operación sin nadie interactuando:
                                // libera fragmentación acumulada en WebView2 / drivers GPU antes del siguiente ciclo.
                                if app_start_time.elapsed().as_secs() >= PREVENTIVE_RECYCLE_SECS {
                                    log::info!("[Rust Master Engine] 24h continuas cumplidas en estado inactivo. Ejecutando reciclaje preventivo limpio...");
                                    drop(guard);
                                    window::do_restart(&app_handle_state);
                                    break;
                                }

                                *guard = crate::state::AppMode::InactivityVideo;
                                prev_mode = crate::state::AppMode::InactivityVideo;
                                drop(guard);

                                // Bajar el Menú Inicio / overlays de Windows si quedaron abiertos y enfocar Zenit
                                // SIN emitir play-info-videos, y sellar el margen de gracia DESPUÉS del VK_ESCAPE.
                                window::dismiss_start_menu_and_focus_main(&app_handle_state).await;

                                last_mode_change = std::time::Instant::now();
                                state.last_mode_change_ms.store(
                                    crate::state::chrono_millis() as u64,
                                    std::sync::atomic::Ordering::SeqCst,
                                );
                                log::info!("[Rust Master Engine] 90s de InfoView e inactividad OS cumplidos. Transicionando a InactivityVideo");
                                let _ = app_handle_state.emit("app-mode-changed", crate::state::AppMode::InactivityVideo);
                            }
                        }
                        crate::state::AppMode::InactivityVideo => {
                            // Margen de gracia de 5 segundos tras la transición para ignorar eventos sintéticos residuales (ej. ESC para cerrar Menú Inicio)
                            if last_mode_change.elapsed().as_secs() >= 5 {
                                if idle_time < ACTIVITY_THRESHOLD_MS {
                                    *guard = crate::state::AppMode::InfoView;
                                    prev_mode = crate::state::AppMode::InfoView;
                                    last_mode_change = std::time::Instant::now();
                                    info_view_start = std::time::Instant::now();
                                    state.last_mode_change_ms.store(
                                        crate::state::chrono_millis() as u64,
                                        std::sync::atomic::Ordering::SeqCst,
                                    );
                                    log::info!("[Rust Master Engine] Actividad OS detectada (<3s). Transicionando a InfoView");
                                    let _ = app_handle_state.emit("app-mode-changed", crate::state::AppMode::InfoView);
                                } else if last_mode_change.elapsed().as_secs() >= 300 {
                                    // Guardián Auto-Sanable (Self-Healing Watchdog): Límite máximo de 300s (5 min) en modo video
                                    *guard = crate::state::AppMode::InfoView;
                                    prev_mode = crate::state::AppMode::InfoView;
                                    last_mode_change = std::time::Instant::now();
                                    info_view_start = std::time::Instant::now();
                                    state.last_mode_change_ms.store(
                                        crate::state::chrono_millis() as u64,
                                        std::sync::atomic::Ordering::SeqCst,
                                    );
                                    log::warn!("[Rust Master Engine Watchdog] InactivityVideo superó el límite máximo de 300s. Ejecutando Auto-Sanación a InfoView...");
                                    let _ = app_handle_state.emit("app-mode-changed", crate::state::AppMode::InfoView);
                                }
                            }
                        }
                        crate::state::AppMode::ModalOpen => {
                            if idle_time >= IDLE_LIMIT_MS {
                                *guard = crate::state::AppMode::InactivityVideo;
                                prev_mode = crate::state::AppMode::InactivityVideo;
                                drop(guard);

                                // Bajar el Menú Inicio / overlays si quedaron abiertos con un modal antes de arrancar video
                                window::dismiss_start_menu_and_focus_main(&app_handle_state).await;

                                last_mode_change = std::time::Instant::now();
                                state.last_mode_change_ms.store(
                                    crate::state::chrono_millis() as u64,
                                    std::sync::atomic::Ordering::SeqCst,
                                );
                                log::info!("[Rust Master Engine] 90s de inactividad detectados con modal abierto. Transicionando a InactivityVideo y cerrando modales");
                                // Emitir app-mode-changed ANTES de close-all-modals para que Vue ya tenga isVideoMode=true
                                // al cerrar el modal y nunca dispare resumeInfoVideos() ni setAppMode('infoView') por error.
                                let _ = app_handle_state.emit("app-mode-changed", crate::state::AppMode::InactivityVideo);
                                let _ = app_handle_state.emit("close-all-modals", ());
                            }
                        }
                        crate::state::AppMode::FirstStart | crate::state::AppMode::Minimized => {
                            // FirstStart nunca se autocierra por inactividad.
                            // Minimized delega el monitoreo de inactividad a window.rs (start_idle_monitor).
                        }
                    }
                }
            });

            Ok(())
        })
        // Registro de Comandos (IPC) disponibles para el Frontend (Vue)
        .invoke_handler(tauri::generate_handler![
            system::get_system_specs,
            system::get_video_path,
            system::log_frontend_debug,
            system::set_max_brightness,
            system::infer_processor_info,
            system::open_url,
            system::get_memory_status,
            system::trim_memory,
            system::frontend_heartbeat,
            system::set_app_mode,
            system::get_app_mode,
            system::notify_user_activity,
            system::notify_playlist_finished,
            vault::select_video,
            vault::save_custom_video,
            vault::list_custom_videos,
            vault::delete_custom_video,
            vault::rename_custom_video,
            vault::check_file_exists,
            window::minimize_app,
            window::restore_app,
            window::quit_app,
            window::restart_app,
            window::set_always_on_top,
            window::close_splashscreen,
        ])
        // Manejo de eventos de ventana
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if window.label() == "main" || window.label() == "return" {
                        api.prevent_close();
                    }
                }
                // Detectar cuando la escala (DPI) del monitor cambia
                tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    let handle = window.app_handle().clone();
                    tauri::async_runtime::spawn(async move {
                        // Esperar un momento a que Windows estabilice el cambio de DPI
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;

                        if let Some(ret_win) = handle.get_webview_window("return") {
                            if let Ok(Some(monitor)) = ret_win.primary_monitor() {
                                let (window_size, window_pos) =
                                    window::compute_return_window_rect(&monitor);
                                let _ = ret_win.set_size(window_size);
                                let _ = ret_win.set_position(window_pos);

                                // Forzar un refresco visual
                                let _ = ret_win.request_user_attention(None);
                            }
                        }
                    });
                }
                // Detectar cuando el foco de la ventana cambia (Windows nativo)
                tauri::WindowEvent::Focused(focused) => {
                    if window.label() == "main" {
                        if *focused {
                            // Si la ventana principal está minimizada, ignorar el evento de foco
                            if window.is_minimized().unwrap_or(false) {
                                return;
                            }
                            // Salvaguarda absoluta y detección de restauración nativa (barra de tareas):
                            // Si la ventana de retorno estaba visible, significa que la app principal
                            // fue des-minimizada nativamente por el usuario.
                            if let Some(ret_win) = window.app_handle().get_webview_window("return")
                            {
                                let is_idle_restore = window
                                    .app_handle()
                                    .state::<AppState>()
                                    .is_restoring_from_idle
                                    .load(std::sync::atomic::Ordering::SeqCst);
                                if ret_win.is_visible().unwrap_or(false) && !is_idle_restore {
                                    window::hide_return_window(&ret_win);
                                    let _ = window.emit("play-info-videos", ());

                                    // Detener el monitor de inactividad y retornar modo a InfoView
                                    let handle = window.app_handle().clone();
                                    tauri::async_runtime::spawn(async move {
                                        let state = handle.state::<AppState>();
                                        let mut timer_guard = state.maximize_timer.lock().await;
                                        if let Some(h) = timer_guard.take() {
                                            h.abort();
                                        }
                                        let mut mode_guard = state.current_mode.lock().await;
                                        if *mode_guard == crate::state::AppMode::Minimized {
                                            *mode_guard = crate::state::AppMode::InfoView;
                                        }
                                    });
                                } else {
                                    window::hide_return_window(&ret_win);
                                }
                            }
                            // Re-activar la vigilancia de foco al recuperar el foco de la ventana principal
                            // SOLO si no estamos en un modal abierto (para permitir que los selectores de archivos queden al frente)
                            let handle = window.app_handle().clone();
                            tauri::async_runtime::spawn(async move {
                                let state = handle.state::<AppState>();
                                let mode = *state.current_mode.lock().await;
                                if mode != crate::state::AppMode::ModalOpen
                                    && mode != crate::state::AppMode::FirstStart
                                {
                                    let mut guard = state.enforce_always_on_top.lock().await;
                                    *guard = true;
                                }
                            });
                        } else {
                            // Vigilancia reactiva de foco: Si pierde el foco y el modo Kiosk está activo, reclamarlo al instante.
                            // SOLO en pantalla única — en multi-monitor (ZenBook Duo) el usuario puede interactuar
                            // con la segunda pantalla y los videos deben seguir reproduciéndose sin interrupción.
                            let handle = window.app_handle().clone();
                            let state = handle.state::<AppState>();
                            let enforce_flag = Arc::clone(&state.enforce_always_on_top);
                            let mode_flag = Arc::clone(&state.current_mode);
                            let window_clone = window.clone();

                            tauri::async_runtime::spawn(async move {
                                let mode = {
                                    let guard = mode_flag.lock().await;
                                    *guard
                                };
                                if mode == crate::state::AppMode::ModalOpen
                                    || mode == crate::state::AppMode::FirstStart
                                    || mode == crate::state::AppMode::Minimized
                                {
                                    return;
                                }

                                let should_enforce = {
                                    let guard = enforce_flag.lock().await;
                                    *guard
                                };

                                let is_minimized = window_clone.is_minimized().unwrap_or(false);
                                let is_visible = window_clone.is_visible().unwrap_or(true);

                                if should_enforce && !is_minimized && is_visible {
                                    // Usar GetSystemMetrics (SM_CMONITORS) de forma no bloqueante
                                    // para evitar deadlocks/congelamientos del hilo principal en cambios de pantalla.
                                    if get_monitor_count() <= 1 {
                                        // Retardo de 50ms para permitir que el SO complete la transición de foco
                                        // y evitar colisiones de navegación por teclado en el Menú Inicio / Shell
                                        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

                                        // Re-validar estado tras los 50ms: no robar foco si se abrió un modal, diálogo o se minimizó
                                        let mode_after = { *mode_flag.lock().await };
                                        let enforce_after = { *enforce_flag.lock().await };
                                        if enforce_after
                                            && mode_after != crate::state::AppMode::ModalOpen
                                            && mode_after != crate::state::AppMode::FirstStart
                                            && mode_after != crate::state::AppMode::Minimized
                                            && !window_clone.is_minimized().unwrap_or(false)
                                            && window_clone.is_visible().unwrap_or(true)
                                        {
                                            if let Ok(hwnd) = window_clone.hwnd() {
                                                window::force_foreground_window(
                                                    hwnd.0 as windows_sys::Win32::Foundation::HWND,
                                                );
                                            }
                                            let _ = window_clone.set_focus();
                                        }
                                    }
                                }
                                // Los videos NO se pausan al perder el foco.
                                // Solo se pausan explícitamente vía minimize_app (botón "Prueba esta PC").
                            });
                        }
                    }
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("Error al iniciar Zenit");

    // Limpieza al cerrar: desinstalar el hook de teclado
    guardian::stop_keyboard_guardian();
}

/// Elimina de forma nativa y síncrona el flujo NTFS `:Zone.Identifier` (Mark of the Web / SmartScreen)
/// en todos los archivos de un directorio recursivamente. Ignora silenciosamente errores de permiso o inexistencia.
#[cfg(windows)]
fn unblock_zone_identifier_recursive(dir: &std::path::Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                unblock_zone_identifier_recursive(&path);
            } else if path.is_file() {
                let ads_path = format!("{}:Zone.Identifier", path.to_string_lossy());
                let _ = fs::remove_file(&ads_path);
            }
        }
    }
}

#[cfg(windows)]
fn get_monitor_count() -> i32 {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows_sys::Win32::UI::WindowsAndMessaging::SM_CMONITORS,
        )
    }
}

#[cfg(not(windows))]
fn get_monitor_count() -> i32 {
    1
}
