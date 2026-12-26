use crate::state::{AppMode, AppState, chrono_millis};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static IS_RESTARTING: AtomicBool = AtomicBool::new(false);
static RETURN_WINDOW_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Oculta de forma inmediata e incondicional la ventana flotante de retorno y desactiva su Z-order TOPMOST.
pub fn hide_return_window(ret: &tauri::WebviewWindow) {
    RETURN_WINDOW_ACTIVE.store(false, Ordering::SeqCst);
    let _ = ret.set_always_on_top(false);
    #[cfg(windows)]
    if let Ok(hwnd) = ret.hwnd() {
        unsafe {
            SetWindowPos(
                hwnd.0 as HWND,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_HIDEWINDOW,
            );
        }
    }
    let _ = ret.hide();
}

// --- COMANDOS TAURI ---

/// Minimiza la aplicación principal y muestra una pequeña ventana de retorno.
/// También inicia la vigilancia de inactividad para restaurar la app automáticamente.
#[tauri::command]
pub async fn minimize_app(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    store: Option<String>,
    brand: Option<String>,
) -> Result<(), String> {
    let main_window = app
        .get_webview_window("main")
        .ok_or("Main window not found")?;
    let return_window = app
        .get_webview_window("return")
        .ok_or("Return window not found")?;

    // Desactivar temporalmente la vigilancia de foco y pausar el Master Engine mientras esté minimizado
    state.is_restoring_from_idle.store(false, Ordering::SeqCst);
    {
        let mut guard = state.enforce_always_on_top.lock().await;
        *guard = false;
    }
    {
        let mut mode_guard = state.current_mode.lock().await;
        *mode_guard = AppMode::Minimized;
    }

    // 1. Minimizar la ventana principal PRIMERO y notificar al frontend para que "VER DETALLES"
    // nunca se dibuje por encima de Zenit.
    main_window.minimize().map_err(|e| e.to_string())?;
    let _ = app.emit("pause-info-videos", ());

    // 2. Posicionar y mostrar la ventana flotante de retorno SOLO mientras main siga minimizada
    position_return_window(&main_window, &return_window, store, brand).await?;

    // 3. Iniciar el monitor de inactividad en segundo plano (vía Win32 API)
    start_idle_monitor(app.clone(), state.clone()).await;

    // 4. Iniciar el monitor de restauración para detectar clics nativos en la barra de tareas
    start_restore_monitor(app, state).await;

    Ok(())
}

/// Restaura la aplicación al estado de pantalla completa, deteniendo el monitor de inactividad.
#[tauri::command]
pub async fn restore_app(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.is_restoring_from_idle.store(false, Ordering::SeqCst);
    stop_idle_monitor(&state).await;
    stop_restore_monitor(&state).await;
    {
        let mut mode_guard = state.current_mode.lock().await;
        if *mode_guard == AppMode::Minimized {
            *mode_guard = AppMode::InfoView;
            state.last_mode_change_ms.store(chrono_millis() as u64, Ordering::SeqCst);
        }
    }
    restore_app_logic(&app, true).await
}

/// Cierra completamente la aplicación.
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    crate::guardian::ALLOW_CLOSE.store(true, Ordering::SeqCst);
    crate::guardian::stop_keyboard_guardian();
    app.exit(0);
}



/// Reinicia limpiamente la aplicación (protegido contra invocaciones simultáneas/duplicadas).
pub fn do_restart(app: &AppHandle) {
    if IS_RESTARTING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        log::debug!("[Zenit] Reinicio ya en curso. Ignorando invocación duplicada.");
        return;
    }

    log::info!("[Zenit] Reiniciando la aplicación de forma limpia...");
    crate::guardian::ALLOW_CLOSE.store(true, Ordering::SeqCst);
    crate::guardian::stop_keyboard_guardian();

    #[cfg(windows)]
    {
        if let Ok(exe_path) = std::env::current_exe() {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let exe_str = exe_path.to_str().unwrap_or_default();
            if !exe_str.is_empty() {
                let ps_cmd = format!(
                    "Start-Sleep -Milliseconds 400; Start-Process -FilePath '{}'",
                    exe_str.replace('\'', "''")
                );
                let ps_spawned = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .is_ok();

                let relauncher_spawned = if ps_spawned {
                    true
                } else {
                    log::warn!("[Zenit] PowerShell falló al relanzar; usando fallback cmd.exe...");
                    let cmd_str = format!("ping 127.0.0.1 -n 2 >nul & start \"\" \"{}\"", exe_str);
                    std::process::Command::new("cmd")
                        .args(["/C", &cmd_str])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn()
                        .is_ok()
                };

                if relauncher_spawned {
                    unsafe {
                        windows_sys::Win32::System::Threading::ExitProcess(0);
                    }
                }
                log::warn!("[Zenit] Relanzadores externos fallaron; usando app.restart() nativo.");
            }
        }
    }

    app.restart();
}

/// Reinicia limpiamente la aplicación.
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    do_restart(&app);
}

/// Cierra la ventana de salpicadura (splashscreen) si está activa.
/// También ubica la ventana principal en el monitor primario del sistema.
#[tauri::command]
pub async fn close_splashscreen(app: AppHandle) -> Result<(), String> {
    // 1. Forzar que la ventana principal se ubique en la pantalla principal del sistema (ej. Zenbook Duo)
    if let Some(main_window) = app.get_webview_window("main") {
        let mut needs_reposition = true;
        if let (Ok(Some(curr)), Ok(Some(prim))) =
            (main_window.current_monitor(), main_window.primary_monitor())
        {
            if curr.position() == prim.position() {
                needs_reposition = false;
            }
        }

        if needs_reposition {
            if let Ok(Some(primary_monitor)) = main_window.primary_monitor() {
                let pos = primary_monitor.position();
                let _ = main_window.set_fullscreen(false);
                let _ = main_window.set_position(*pos);
                let _ = main_window.set_fullscreen(true);
            }
        }
        let _ = main_window.unminimize();
        let _ = main_window.show();
        let _ = main_window.set_focus();
    }

    // 2. Cerrar la ventana de salpicadura
    if let Some(splash) = app.get_webview_window("splashscreen") {
        let _ = splash.close();
    }
    Ok(())
}

/// Activa o desactiva el estado "Siempre al frente" (Always on Top) de la ventana principal.
/// También actualiza el flag de persistencia para evitar que el loop de foco lo revierta.
#[tauri::command]
pub async fn set_always_on_top(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    on_top: bool,
) -> Result<(), String> {
    let main_window = app
        .get_webview_window("main")
        .ok_or("Main window not found")?;

    // Sincronizar el estado de persistencia nativo
    {
        let mut guard = state.enforce_always_on_top.lock().await;
        *guard = on_top;
    }

    main_window
        .set_always_on_top(on_top)
        .map_err(|e| e.to_string())
}

// --- LÓGICA INTERNA (ABSTRACCIÓN) ---

/// Determina si la ventana en primer plano pertenece a un overlay del Shell de Windows
/// (Menú Inicio, Búsqueda, Centro de acciones, Widgets o menú contextual de la barra de tareas),
/// excluyendo ventanas normales de apps o del Explorador de Archivos (`CabinetWClass`).
fn is_windows_shell_overlay_name(exe_name: &str, class_name: &str) -> bool {
    let exe = exe_name.to_ascii_lowercase();
    if matches!(
        exe.as_str(),
        "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "searchapp.exe"
            | "searchui.exe"
            | "shellexperiencehost.exe"
            | "widgets.exe"
    ) {
        return true;
    }

    let is_shell_tray_class = matches!(
        class_name,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "DV2ControlHost"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Xaml_WindowedPopupClass"
            | "#32768"
    );

    if is_shell_tray_class && (exe == "explorer.exe" || exe.is_empty()) {
        return true;
    }

    false
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryFullProcessImageNameW(
        hProcess: HANDLE,
        dwFlags: u32,
        lpExeName: *mut u16,
        lpdwSize: *mut u32,
    ) -> i32;
}

/// Inspecciona la ventana actualmente en primer plano en Windows.
/// Retorna `(is_zenit_foreground, is_windows_shell_overlay)`.
#[cfg(windows)]
fn inspect_foreground_for_dismiss(main_hwnd: HWND) -> (bool, bool) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let fg = GetForegroundWindow();
        if fg == 0 {
            return (false, false);
        }

        let mut fg_pid: u32 = 0;
        GetWindowThreadProcessId(fg, &mut fg_pid);
        if fg == main_hwnd || (fg_pid != 0 && fg_pid == GetCurrentProcessId()) {
            return (true, false);
        }

        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(fg, class_buf.as_mut_ptr(), class_buf.len() as i32);
        let class_name = if class_len > 0 {
            String::from_utf16_lossy(&class_buf[..class_len as usize])
        } else {
            String::new()
        };

        let mut exe_name = String::new();
        if fg_pid != 0 {
            let h_proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, fg_pid);
            if h_proc != 0 {
                let mut path_buf = [0u16; 512];
                let mut path_len = path_buf.len() as u32;
                if QueryFullProcessImageNameW(h_proc, 0, path_buf.as_mut_ptr(), &mut path_len) != 0
                    && path_len > 0
                {
                    let full = String::from_utf16_lossy(&path_buf[..path_len as usize]);
                    if let Some(base) = full.rsplit(['\\', '/']).next() {
                        exe_name = base.to_string();
                    }
                }
                CloseHandle(h_proc);
            }
        }

        (false, is_windows_shell_overlay_name(&exe_name, &class_name))
    }
}

#[cfg(not(windows))]
fn inspect_foreground_for_dismiss(_main_hwnd: HWND) -> (bool, bool) {
    (true, false)
}

/// Envía `VK_ESCAPE` ANTES de tocar/enfocar Zenit si el Menú Inicio o un overlay del Shell está abierto
/// (en 1 o múltiples monitores), o si Zenit no tiene foco en pantalla única.
/// Espera 70ms para que Windows cierre la banda Z-order de StartMenuExperienceHost antes de reclamar foco.
/// Retorna `true` si se envió `VK_ESCAPE` para bajar un overlay.
async fn dismiss_windows_overlays_before_focus(main_hwnd: HWND) -> bool {
    let (is_zenit_fg, is_shell_overlay) = inspect_foreground_for_dismiss(main_hwnd);
    if is_zenit_fg {
        return false;
    }

    let single_monitor = get_monitor_count() <= 1;
    let should_send_esc = is_shell_overlay || single_monitor;

    if should_send_esc {
        log::info!(
            "[Window] Bajando Menú Inicio/overlay con VK_ESCAPE antes de enfocar Zenit (shell_overlay={}, single_monitor={})",
            is_shell_overlay,
            single_monitor
        );
        unsafe {
            keybd_event(0x1B, 0, 0, 0); // Presionar ESC (VK_ESCAPE = 0x1B)
            keybd_event(0x1B, 0, 0x0002, 0); // Soltar ESC
        }
        // Dar tiempo al Shell de Windows 10/11 para bajar StartMenuExperienceHost antes de enfocar main
        tokio::time::sleep(tokio::time::Duration::from_millis(70)).await;
        return true;
    }

    false
}

/// Baja el Menú Inicio / overlays de Windows (si quedaron abiertos) y devuelve el foco/TOPMOST a Zenit
/// al entrar en `InactivityVideo` desde `InfoView` o `ModalOpen`, SIN emitir `play-info-videos`.
pub async fn dismiss_start_menu_and_focus_main(app: &AppHandle) {
    let Some(main_window) = app.get_webview_window("main") else {
        return;
    };

    if let Some(return_window) = app.get_webview_window("return") {
        hide_return_window(&return_window);
    }

    let state = app.state::<AppState>();
    {
        let mut guard = state.enforce_always_on_top.lock().await;
        *guard = true;
    }

    let Ok(hwnd) = main_window.hwnd() else {
        return;
    };
    let main_hwnd = hwnd.0 as HWND;

    // 1. Bajar Menú Inicio / overlays ANTES de tocar foco de main
    let dismissed = dismiss_windows_overlays_before_focus(main_hwnd).await;
    let (is_zenit_fg, _) = inspect_foreground_for_dismiss(main_hwnd);

    // 2. Traer Zenit al frente y reforzar TOPMOST si se bajó un overlay o en pantalla única sin foco
    if dismissed || (!is_zenit_fg && get_monitor_count() <= 1) {
        if main_window.is_minimized().unwrap_or(false) {
            let _ = main_window.unminimize();
        }
        let _ = main_window.show();
        let _ = main_window.set_always_on_top(true);
        force_foreground_window(main_hwnd);
        let _ = main_window.set_focus();
        unsafe {
            SetWindowPos(
                main_hwnd,
                -1isize as HWND, // HWND_TOPMOST
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }
}

/// Ejecuta la secuencia de restauración de la ventana principal:
/// Hide Return -> Dismiss Start Menu (ESC antes de restaurar) -> Unminimize -> Show -> Focus -> Force Foreground.
pub async fn restore_app_logic(app: &AppHandle, emit_play_info: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let main_window = app
        .get_webview_window("main")
        .ok_or("Main window not found")?;
    let return_window = app
        .get_webview_window("return")
        .ok_or("Return window not found")?;

    {
        let mut guard = state.enforce_always_on_top.lock().await;
        *guard = true;
    }

    // 1. Ocultar y desactivar TOPMOST de la ventana flotante de retorno INMEDIATAMENTE
    // ANTES de des-minimizar Zenit, garantizando que nunca quede por encima de la aplicación.
    hide_return_window(&return_window);

    // 2. Bajar Menú Inicio / overlays de Windows ANTES de unminimize/show (mientras aún tienen foco)
    let main_hwnd_opt = main_window.hwnd().ok().map(|h| h.0 as HWND);
    let dismissed = if let Some(main_hwnd) = main_hwnd_opt {
        dismiss_windows_overlays_before_focus(main_hwnd).await
    } else {
        false
    };

    // 3. Restaurar y traer la ventana principal al primer plano
    let res_unmin = main_window.unminimize();
    let res_show = main_window.show();

    // En pantalla única, o si acabamos de bajar el Menú Inicio/Shell overlay en multi-monitor,
    // reclamar el foco para Zenit sin perturbar reproductores en pantalla secundaria.
    if get_monitor_count() <= 1 || dismissed {
        if let Some(main_hwnd) = main_hwnd_opt {
            force_foreground_window(main_hwnd);
        }
        let _ = main_window.set_focus();
    }

    // Doble salvaguarda: asegurar que la ventana de retorno siga oculta tras el foco
    hide_return_window(&return_window);

    if emit_play_info {
        // 4. Notificar al frontend para que comience a montar los videos de fondo
        let _ = app.emit("play-info-videos", ());
    }

    res_unmin.map_err(|e| e.to_string())?;
    res_show.map_err(|e| e.to_string())?;

    Ok(())
}

#[link(name = "user32")]
unsafe extern "system" {
    fn AttachThreadInput(idAttach: u32, idAttachTo: u32, fAttach: i32) -> i32;
}

/// Fuerza que una ventana pase al primer plano en Windows sin corromper la cola de entrada del teclado.
/// Usa el hilo UI real propietario de `hwnd` (no el hilo worker de Tokio) y solo desadjunta si `AttachThreadInput` tuvo éxito.
pub fn force_foreground_window(hwnd: HWND) {
    unsafe {
        let foreground_hwnd = GetForegroundWindow();
        let target_thread_id = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        if foreground_hwnd != 0 && foreground_hwnd != hwnd {
            let foreground_thread_id = GetWindowThreadProcessId(foreground_hwnd, std::ptr::null_mut());
            if foreground_thread_id != 0 && target_thread_id != 0 && foreground_thread_id != target_thread_id {
                let attached = AttachThreadInput(target_thread_id, foreground_thread_id, 1) != 0;
                SetForegroundWindow(hwnd);
                BringWindowToTop(hwnd);
                if attached {
                    AttachThreadInput(target_thread_id, foreground_thread_id, 0);
                }
                return;
            }
        }
        SetForegroundWindow(hwnd);
        BringWindowToTop(hwnd);
    }
}

/// Calcula de forma consistente el tamaño y posición lógica de la ventana de retorno
/// manteniendo un tamaño físico constante independiente del DPI y orientación (portrait/landscape).
pub fn compute_return_window_rect(monitor: &tauri::Monitor) -> (LogicalSize<f64>, LogicalPosition<f64>) {
    let scale_factor = monitor.scale_factor();
    let work_area = monitor.work_area();
    let work_area_size = work_area.size.to_logical::<f64>(scale_factor);
    let work_area_pos = work_area.position.to_logical::<f64>(scale_factor);

    let physical_width = monitor.size().width as f64;
    let physical_height = monitor.size().height as f64;

    // Siempre usamos el lado mayor como referencia para que el tamaño del botón
    // sea idéntico tanto en pantallas landscape como portrait (ej. Zenbook Duo vertical).
    let longest_side = physical_width.max(physical_height);
    let scale_base = (longest_side / 1920.0).max(1.0);

    let target_physical_width = 240.0 * scale_base;
    let target_physical_height = 200.0 * scale_base;

    // Dividimos por scale_factor para neutralizar el escalado DPI de Windows
    let width = target_physical_width / scale_factor;
    let height = target_physical_height / scale_factor;
    let window_size = LogicalSize::new(width, height);

    // Posicionar relativo al área de trabajo visible (excluye barra de tareas)
    // Desplazamos levemente hacia arriba (-30.0 px lógicos) para balance óptico
    let x = work_area_pos.x + work_area_size.width - window_size.width - 20.0;
    let y = work_area_pos.y + (work_area_size.height - window_size.height) / 2.0 - 30.0;

    (window_size, LogicalPosition::new(x, y))
}

/// Configura la posición de la ventana de retorno en el lateral derecho (centrado verticalmente) del monitor principal.
async fn position_return_window(
    main: &tauri::WebviewWindow,
    ret: &tauri::WebviewWindow,
    store: Option<String>,
    brand: Option<String>,
) -> Result<(), String> {
    if let Ok(Some(monitor)) = main.primary_monitor() {
        let (window_size, window_pos) = compute_return_window_rect(&monitor);
        let _ = ret.set_size(window_size);
        let _ = ret.set_position(window_pos);
    }

    // Pasar el contexto de la tienda y marca a la ventana de retorno mediante eventos nativos seguros
    #[derive(serde::Serialize, Clone)]
    struct ReturnContext {
        store: String,
        brand: String,
    }

    let _ = ret.emit(
        "set-return-context",
        ReturnContext {
            store: store.unwrap_or_else(|| "none".to_string()),
            brand: brand.unwrap_or_else(|| "".to_string()),
        },
    );

    // Esperar 50ms para que el SO aplique la minimización de main y el WebView aplique el tema de forma invisible
    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

    // Salvaguarda: si Zenit ya fue restaurado durante esos 50ms, NO mostrar "VER DETALLES"
    if !main.is_minimized().unwrap_or(false) {
        hide_return_window(ret);
        return Ok(());
    }

    RETURN_WINDOW_ACTIVE.store(true, Ordering::SeqCst);
    ret.show().map_err(|e| e.to_string())?;
    ret.set_always_on_top(true).map_err(|e| e.to_string())?;
    // Mostrar el botón flotante TOPMOST SIN robar el foco del teclado (SWP_NOACTIVATE)
    // para que el usuario pueda escribir inmediatamente en apps de Windows en "Prueba esta PC".
    if let Ok(hwnd) = ret.hwnd() {
        unsafe {
            SetWindowPos(
                hwnd.0 as HWND,
                -1isize as HWND, // HWND_TOPMOST
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
    }

    // --- Z-Order Restoring Loop ---
    let ret_clone = ret.clone();
    let main_clone = main.clone();
    tauri::async_runtime::spawn(async move {
        // Reforzar TOPMOST ÚNICAMENTE mientras RETURN_WINDOW_ACTIVE siga en true y main siga minimizada.
        while RETURN_WINDOW_ACTIVE.load(Ordering::SeqCst) {
            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

            // Si la ventana principal dejó de estar minimizada o se pidió ocultar retorno, cerrar inmediatamente
            if !RETURN_WINDOW_ACTIVE.load(Ordering::SeqCst)
                || !main_clone.is_minimized().unwrap_or(false)
                || !ret_clone.is_visible().unwrap_or(false)
            {
                hide_return_window(&ret_clone);
                break;
            }

            if let Ok(hwnd) = ret_clone.hwnd() {
                unsafe {
                    SetWindowPos(
                        hwnd.0 as HWND,
                        -1isize as HWND, // HWND_TOPMOST
                        0,
                        0,
                        0,
                        0,
                        // SWP_NOACTIVATE es CRÍTICO para no robar el foco del usuario (ej. escribiendo en otra app)
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    });

    Ok(())
}

/// Inicia un hilo que vigila la inactividad del sistema operativo (mouse/teclado).
/// Si detecta inactividad prolongada mientras la app está minimizada, la restaura automáticamente.
async fn start_idle_monitor(app: AppHandle, state: tauri::State<'_, AppState>) {
    let app_clone = app.clone();
    let state_clone = Arc::clone(&state.maximize_timer);
    let restore_timer_clone = Arc::clone(&state.restore_timer);
    let current_mode_clone = Arc::clone(&state.current_mode);
    let is_restoring_flag = Arc::clone(&state.is_restoring_from_idle);

    let mut timer_guard = state_clone.lock().await;
    if let Some(handle) = timer_guard.take() {
        handle.abort();
    }

    let handle = tauri::async_runtime::spawn(async move {
        const IDLE_LIMIT_MS: u64 = 90_000;
        const POLL_INTERVAL: u64 = 2; // Cada 2 segundos

        // Pequeño margen de seguridad para evitar falsos positivos por latencia en VMs
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(POLL_INTERVAL)).await;
            let idle_time = get_system_idle_time();

            // Si el PC está inactivo por el tiempo límite, restaurar Zenit (Modo Kiosk Activo)
            if idle_time >= IDLE_LIMIT_MS {
                // Marcar restauración automática por inactividad y cancelar el monitor de barra de tareas
                // para evitar que Focused(true) o restore_monitor disparen play-info-videos por error.
                is_restoring_flag.store(true, Ordering::SeqCst);
                {
                    let mut r_guard = restore_timer_clone.lock().await;
                    if let Some(r_handle) = r_guard.take() {
                        r_handle.abort();
                    }
                }
                {
                    let state_inside = app_clone.state::<AppState>();
                    state_inside
                        .last_mode_change_ms
                        .store(chrono_millis() as u64, Ordering::SeqCst);
                    let mut mode_guard = current_mode_clone.lock().await;
                    *mode_guard = AppMode::InactivityVideo;
                }

                // Notificar al frontend ANTES de restaurar para que cambie a modo video mientras está oculto
                let _ = app_clone.emit("trigger-inactivity-video", ());

                // Pequeño margen para que el WebView procese el cambio de estado
                tokio::time::sleep(tokio::time::Duration::from_millis(150)).await;

                let _ = restore_app_logic(&app_clone, false).await;

                // Sellar last_mode_change_ms DESPUÉS de restore_app_logic (y su posible VK_ESCAPE)
                // para que el margen de gracia absorba el ESC sintético sin salir de InactivityVideo.
                app_clone
                    .state::<AppState>()
                    .last_mode_change_ms
                    .store(chrono_millis() as u64, Ordering::SeqCst);

                // Pequeña espera para absorber eventos sintéticos de foco antes de ceder control al Rust Master Engine
                tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
                is_restoring_flag.store(false, Ordering::SeqCst);
                break;
            }
        }
    });

    *timer_guard = Some(handle);
}

/// Detiene el monitor de inactividad actual.
async fn stop_idle_monitor(state: &AppState) {
    let mut timer_guard = state.maximize_timer.lock().await;
    if let Some(handle) = timer_guard.take() {
        handle.abort();
    }
}

/// Detiene el monitor de restauración actual.
async fn stop_restore_monitor(state: &AppState) {
    let mut timer_guard = state.restore_timer.lock().await;
    if let Some(handle) = timer_guard.take() {
        handle.abort();
    }
}

/// Monitorea la ventana principal mientras está minimizada para detectar si el usuario
/// la restaura manualmente haciendo clic en el icono de la barra de tareas.
async fn start_restore_monitor(app: AppHandle, state: tauri::State<'_, AppState>) {
    let app_clone = app.clone();
    let state_clone = Arc::clone(&state.restore_timer);

    let mut timer_guard = state_clone.lock().await;
    if let Some(handle) = timer_guard.take() {
        handle.abort();
    }

    let handle = tauri::async_runtime::spawn(async move {
        let main_window = match app_clone.get_webview_window("main") {
            Some(w) => w,
            None => return,
        };
        let return_window = match app_clone.get_webview_window("return") {
            Some(w) => w,
            None => return,
        };

        // Esperar a que se complete la minimización inicial para evitar falsos positivos
        tokio::time::sleep(tokio::time::Duration::from_millis(800)).await;

        // Bucle de monitoreo mientras la ventana principal esté minimizada
        while main_window.is_minimized().unwrap_or(false) {
            tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
        }

        // Si sale del bucle, la ventana fue des-minimizada.
        // Pequeña espera para dar tiempo al handler de Focused (lib.rs) a procesar primero.
        // Si el Focused handler ya ocultó la ventana de retorno y emitió play-info-videos,
        // esta verificación será false y no se emitirá duplicado.
        tokio::time::sleep(tokio::time::Duration::from_millis(300)).await;

        // Si la ventana de retorno sigue visible, hacemos una restauración y limpieza limpias.
        if return_window.is_visible().unwrap_or(false) {
            log::info!("[Zenit] Restore monitor: La ventana principal fue des-minimizada nativamente. Limpiando overlays.");
            let state_inside = app_clone.state::<AppState>();

            // Detener el monitor de inactividad
            stop_idle_monitor(&state_inside).await;

            // IMPORTANTE: No llamar stop_restore_monitor() aquí porque ese método haría
            // handle.abort() sobre el task actual, cancelándolo en el próximo .await y
            // dejando sin ejecutar hide() y emit("play-info-videos").
            // En cambio, eliminamos nuestro propio handle del registro directamente sin abortarlo.
            {
                let mut timer_guard = state_inside.restore_timer.lock().await;
                timer_guard.take(); // Desregistrar sin abortar — ya estamos ejecutando
            }

            // Asegurar que el comportamiento de quiosco (siempre arriba) y el modo InfoView se reactiven
            {
                let mut guard = state_inside.enforce_always_on_top.lock().await;
                *guard = true;
            }
            {
                let mut mode_guard = state_inside.current_mode.lock().await;
                if *mode_guard == AppMode::Minimized {
                    *mode_guard = AppMode::InfoView;
                    state_inside
                        .last_mode_change_ms
                        .store(chrono_millis() as u64, Ordering::SeqCst);
                }
            }

            let _ = main_window.set_focus();

            // Ocultar la ventana flotante de retorno e ir al fondo
            hide_return_window(&return_window);

            let _ = app_clone.emit("play-info-videos", ());
        }
    });

    *timer_guard = Some(handle);
}

/// Calcula el tiempo en milisegundos desde la última interacción del usuario con el SO.
/// Utiliza GetTickCount64 de Win32 API para prevenir el desbordamiento (rollover) de 49.7 días.
pub fn get_system_idle_time() -> u64 {
    let current_64 = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
    let mut lii = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };

    let last_input_32 = unsafe {
        if GetLastInputInfo(&mut lii) != 0 {
            lii.dwTime
        } else {
            current_64 as u32
        }
    };

    // La resta envuelta en 32 bits (current_32.wrapping_sub(last_input_32)) es matemáticamente
    // exacta para cualquier intervalo de inactividad de hasta 49.7 días continuos.
    let current_32 = current_64 as u32;
    current_32.wrapping_sub(last_input_32) as u64
}

#[cfg(windows)]
pub fn get_monitor_count() -> i32 {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows_sys::Win32::UI::WindowsAndMessaging::SM_CMONITORS,
        )
    }
}

#[cfg(not(windows))]
pub fn get_monitor_count() -> i32 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_windows_shell_overlay_detection() {
        // Overlays del Shell de Windows 10/11 deben detectarse siempre
        assert!(is_windows_shell_overlay_name("StartMenuExperienceHost.exe", "Windows.UI.Core.CoreWindow"));
        assert!(is_windows_shell_overlay_name("startmenuexperiencehost.exe", ""));
        assert!(is_windows_shell_overlay_name("SearchHost.exe", "Windows.UI.Core.CoreWindow"));
        assert!(is_windows_shell_overlay_name("SearchApp.exe", "Windows.UI.Core.CoreWindow"));
        assert!(is_windows_shell_overlay_name("ShellExperienceHost.exe", "Windows.UI.Core.CoreWindow"));
        assert!(is_windows_shell_overlay_name("Widgets.exe", "Windows.UI.Core.CoreWindow"));
        assert!(is_windows_shell_overlay_name("explorer.exe", "Shell_TrayWnd"));
        assert!(is_windows_shell_overlay_name("explorer.exe", "#32768"));

        // Apps normales y ventanas de Explorador de Archivos NO deben confundirse con overlays
        assert!(!is_windows_shell_overlay_name("explorer.exe", "CabinetWClass"));
        assert!(!is_windows_shell_overlay_name("chrome.exe", "Chrome_WidgetWin_1"));
        assert!(!is_windows_shell_overlay_name("vlc.exe", "Qt5QWindowIcon"));
        assert!(!is_windows_shell_overlay_name("zenit.exe", "Window Class"));
    }
}
