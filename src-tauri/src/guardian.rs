use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId,
    SetThreadPriority, TerminateProcess, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use std::sync::atomic::{AtomicU32, AtomicIsize, AtomicBool, Ordering};
use std::sync::Mutex;
use std::ptr;
use log::{info, error, debug};
use tauri::{AppHandle, Emitter};

static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);
static GUARDIAN_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static ZENIT_PID: AtomicU32 = AtomicU32::new(0);
static OLD_MAIN_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static APP_HANDLE: Mutex<Option<AppHandle>> = Mutex::new(None);

const WM_APP_EMERGENCY_EXIT: u32 = WM_APP + 1;
const WM_APP_EMERGENCY_RESTART: u32 = WM_APP + 2;

pub fn set_app_handle(handle: AppHandle) {
    if let Ok(mut guard) = APP_HANDLE.lock() {
        *guard = Some(handle);
    }
}

const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMSUSPEND: u32 = 0x0004;
const PBT_APMRESUMEAUTOMATIC: u32 = 0x0012;
const PBT_APMRESUMESUSPEND: u32 = 0x0007;
const SC_KEYMENU: u32 = 0xF100;

pub fn protect_main_window_proc(hwnd_ptr: HWND) {
    if OLD_MAIN_WNDPROC.load(Ordering::SeqCst) != 0 {
        return;
    }
    unsafe {
        let old = SetWindowLongPtrW(hwnd_ptr, GWLP_WNDPROC, main_wndproc_subclass as *const () as isize);
        OLD_MAIN_WNDPROC.store(old, Ordering::SeqCst);
        info!("[Guardian] Subclase de ventana WndProc instalada para proteger WM_CLOSE, SC_KEYMENU y vigilar eventos de energía.");
    }
}

pub static ALLOW_CLOSE: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn main_wndproc_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let old_proc = OLD_MAIN_WNDPROC.load(Ordering::Relaxed);

    if ALLOW_CLOSE.load(Ordering::Relaxed) {
        let old_proc_fn: WNDPROC = std::mem::transmute(old_proc);
        return CallWindowProcW(old_proc_fn, hwnd, msg, wparam, lparam);
    }

    if msg == WM_POWERBROADCAST {
        let event_type = wparam as u32;
        if event_type == PBT_APMSUSPEND {
            info!("[Guardian Power] Sistema entrando en suspensión por energía (PBT_APMSUSPEND).");
        } else if event_type == PBT_APMRESUMEAUTOMATIC || event_type == PBT_APMRESUMESUSPEND {
            info!("[Guardian Power] Sistema despertando de suspensión. Re-activando estado de ejecución y emitiendo evento de restauración...");
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
            if let Ok(guard) = APP_HANDLE.lock() {
                if let Some(ref handle) = *guard {
                    let _ = handle.emit("app-system-power-resume", ());
                }
            }
        }
    }

    if msg == WM_CLOSE {
        info!("[Guardian] Interceptado WM_CLOSE en WndProc nativo. Cancelando cierre para proteger libmpv.");
        return 0;
    }

    if msg == WM_SYSCOMMAND {
        let cmd = (wparam & 0xFFF0) as u32;
        if cmd == SC_CLOSE || cmd == SC_KEYMENU {
            info!("[Guardian] Interceptado SC_KEYMENU / SC_CLOSE en WndProc nativo. Cancelando menú nativo de Windows para proteger libmpv.");
            return 0;
        }
    }

    if msg == WM_INITMENUPOPUP || msg == WM_CONTEXTMENU {
        info!("[Guardian] Interceptado WM_INITMENUPOPUP / WM_CONTEXTMENU. Cancelando menú nativo.");
        return 0;
    }

    let old_proc_fn: WNDPROC = std::mem::transmute(old_proc);
    CallWindowProcW(old_proc_fn, hwnd, msg, wparam, lparam)
}

// RegisterHotKey IDs
const HOTKEY_ID_Z: i32 = 1001;
const HOTKEY_ID_R: i32 = 1002;
const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_NOREPEAT: u32 = 0x4000;
const WM_HOTKEY: u32 = 0x0312;

pub fn start_keyboard_guardian() {
    // Si el hook ya está activo, evitar doble registro
    if HOOK_HANDLE.load(Ordering::SeqCst) != 0 {
        debug!("[Guardian] El hook ya está activo. Omitiendo registro duplicado.");
        return;
    }

    unsafe {
        ZENIT_PID.store(GetCurrentProcessId(), Ordering::SeqCst);
    }

    std::thread::spawn(|| {
        unsafe {
            // Elevar la prioridad del hilo al nivel MÁXIMO para evitar lag o micro-congelamientos
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);

            // Almacenar el ID del hilo para poder enviar WM_QUIT o atajos de emergencia desde el hook sin locks
            GUARDIAN_THREAD_ID.store(
                GetCurrentThreadId(),
                Ordering::SeqCst,
            );

            let h_instance = GetModuleHandleW(ptr::null());
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), h_instance, 0);

            if hook != 0 {
                HOOK_HANDLE.store(hook, Ordering::SeqCst);
                info!("[Guardian] Hook de teclado WH_KEYBOARD_LL registrado exitosamente (stateless/lock-free).");
            } else {
                error!("[Guardian] Error {}: fallo al registrar hook de teclado.", GetLastError());
            }

            // Registrar HotKeys de Emergencia Nivel Kernel (Inmunidad contra desenganche por timeout)
            let mod_flags = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
            UnregisterHotKey(0, HOTKEY_ID_Z);
            UnregisterHotKey(0, HOTKEY_ID_R);

            if RegisterHotKey(0, HOTKEY_ID_Z, mod_flags, VK_Z as u32) != 0 {
                info!("[Guardian Kernel] RegisterHotKey para Ctrl+Alt+Shift+Z registrado exitosamente.");
            } else {
                let err = GetLastError();
                if err == 1409 {
                    debug!("[Guardian Kernel] RegisterHotKey Z ya registrado.");
                } else {
                    error!("[Guardian Kernel] Error al registrar RegisterHotKey Z: {}", err);
                }
            }

            if RegisterHotKey(0, HOTKEY_ID_R, mod_flags, 0x52) != 0 { // 0x52 = VK_R
                info!("[Guardian Kernel] RegisterHotKey para Ctrl+Alt+Shift+R registrado exitosamente.");
            } else {
                let err = GetLastError();
                if err == 1409 {
                    debug!("[Guardian Kernel] RegisterHotKey R ya registrado.");
                } else {
                    error!("[Guardian Kernel] Error al registrar RegisterHotKey R: {}", err);
                }
            }

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) != 0 {
                if msg.message == WM_HOTKEY {
                    let hotkey_id = msg.wParam as i32;
                    if hotkey_id == HOTKEY_ID_Z {
                        info!("[Guardian Kernel HotKey] Atajo de emergencia Ctrl+Alt+Shift+Z recibido vía Kernel WM_HOTKEY. Terminando proceso inmediatamente...");
                        TerminateProcess(GetCurrentProcess(), 0);
                    } else if hotkey_id == HOTKEY_ID_R {
                        info!("[Guardian Kernel HotKey] Atajo de reinicio Ctrl+Alt+Shift+R recibido vía Kernel WM_HOTKEY. Reiniciando aplicación...");
                        if let Ok(guard) = APP_HANDLE.lock() {
                            if let Some(ref handle) = *guard {
                                crate::commands::window::do_restart(handle);
                            }
                        }
                    }
                } else if msg.message == WM_APP_EMERGENCY_EXIT {
                    info!("[Guardian Hook Backup] Atajo de emergencia Ctrl+Alt+Shift+Z recibido. Terminando proceso inmediatamente...");
                    TerminateProcess(GetCurrentProcess(), 0);
                } else if msg.message == WM_APP_EMERGENCY_RESTART {
                    info!("[Guardian Hook Backup] Atajo de reinicio Ctrl+Alt+Shift+R recibido. Reiniciando aplicación...");
                    if let Ok(guard) = APP_HANDLE.lock() {
                        if let Some(ref handle) = *guard {
                            crate::commands::window::do_restart(handle);
                        }
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            // Limpieza al salir del loop
            UnregisterHotKey(0, HOTKEY_ID_Z);
            UnregisterHotKey(0, HOTKEY_ID_R);
        }
    });
}

pub fn stop_keyboard_guardian() {
    let hook = HOOK_HANDLE.swap(0, Ordering::SeqCst);
    if hook != 0 {
        unsafe {
            UnhookWindowsHookEx(hook);
            UnregisterHotKey(0, HOTKEY_ID_Z);
            UnregisterHotKey(0, HOTKEY_ID_R);
            // Enviar WM_QUIT al hilo del guardian para que salga del loop de GetMessageW limpiamente
            let tid = GUARDIAN_THREAD_ID.swap(0, Ordering::SeqCst);
            if tid != 0 {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
            info!("[Guardian] Hook de teclado y RegisterHotKeys desinstalados.");
        }
    }
}

/// Decisión pura y determinista de bloqueo de atajos en `WM_KEYDOWN` / `WM_SYSKEYDOWN`.
/// Garantías anti-bloqueo de teclado:
/// - Nunca bloquea teclas de escritura normal, ni `AltGr` (teclado español/latinoamericano).
/// - Nunca bloquea `Ctrl+C/V/X` ni `Ctrl+Shift+Esc` (Administrador de Tareas).
/// - Fuera de Zenit ("Prueba esta PC"), solo bloquea `Win+L/I/X` para evitar bloqueo de sesión/configuración.
/// - Dentro de Zenit, bloquea además cierre/menú/DevTools (`Alt+F4`, `Alt+Space`, `F12`, `Ctrl+Shift+I/J/C/K`, etc.).
#[inline]
fn should_block_keydown(
    key: u16,
    is_zenit_fg: bool,
    win: bool,
    ctrl: bool,
    shift: bool,
    alt: bool,
    alt_physical: bool,
    is_altgr: bool,
) -> bool {
    // Nunca bloquear teclas modificadoras en sí mismas (evita desincronizar el estado físico de Windows)
    if matches!(
        key,
        VK_LWIN | VK_RWIN | VK_LCONTROL | VK_RCONTROL | VK_CONTROL | VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LMENU | VK_RMENU | VK_MENU
    ) {
        return false;
    }

    // Permitir siempre AltGr en teclados Español / Latinoamericano (@, \, |, {, }, [, ], ~)
    if is_altgr && !win && !shift {
        return false;
    }

    // Bypass siempre permitido: Administrador de Tareas y Copiar/Pegar/Cortar
    if ctrl && shift && key == VK_ESCAPE {
        return false;
    }
    if ctrl && !shift && !win && !alt && matches!(key, VK_C | VK_V | VK_X) {
        return false;
    }

    // 1. Protección global del SO (aplica incluso en "Prueba esta PC"):
    // Evita bloquear la sesión (Win+L), abrir Configuración (Win+I) o Menú técnico (Win+X)
    if win && matches!(key, VK_L | VK_I | VK_X) {
        return true;
    }

    // 2. Protección específica de la ventana Zenit (solo cuando Zenit está en primer plano):
    // En "Prueba esta PC" el usuario conserva Alt+F4, Alt+Space, F12, Ctrl+Shift+C, etc. en sus apps.
    if !is_zenit_fg {
        return false;
    }

    let is_dev_shortcut = (ctrl && shift && matches!(key, VK_I | VK_J | VK_C | VK_K)) || (key == VK_F12);

    (alt && matches!(key, VK_ESCAPE | VK_F4))
        || (alt_physical && key == VK_SPACE)
        || (ctrl && ((key == VK_ESCAPE && !shift) || (win && key == VK_F4)))
        || (key == VK_APPS)
        || is_dev_shortcut
}

/// Hook de teclado de bajo nivel 100% stateless, lock-free y sin I/O/logging.
/// REGLA DE ORO WIN32: Jamás bloquea `WM_KEYUP`/`WM_SYSKEYUP` ni eventos inyectados (`LLKHF_INJECTED`),
/// evitando permanentemente teclas pegadas o fallos en teclados táctiles de Windows.
unsafe extern "system" fn low_level_keyboard_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    let current_hook = HOOK_HANDLE.load(Ordering::Relaxed);

    if n_code < 0 || n_code != HC_ACTION as i32 {
        return CallNextHookEx(current_hook, n_code, w_param, l_param);
    }

    let event = w_param as u32;
    let is_down = event == WM_KEYDOWN || event == WM_SYSKEYDOWN;

    // NUNCA bloquear WM_KEYUP / WM_SYSKEYUP: suprimir un KEYUP deja teclas pegadas en Windows
    if !is_down {
        return CallNextHookEx(current_hook, n_code, w_param, l_param);
    }

    let kbd_struct = *(l_param as *const KBDLLHOOKSTRUCT);

    // Permitir siempre teclas inyectadas sintéticamente (teclado táctil de Windows, IME, nuestro VK_ESCAPE para Menú Inicio)
    if (kbd_struct.flags & LLKHF_INJECTED) != 0 {
        return CallNextHookEx(current_hook, n_code, w_param, l_param);
    }

    let key = kbd_struct.vkCode as u16;
    let is_sys = event == WM_SYSKEYDOWN;

    // Leer únicamente el estado físico real del kernel (sin AtomicBool con estado que puedan quedar pegados)
    let lwin = GetAsyncKeyState(VK_LWIN as i32) < 0;
    let rwin = GetAsyncKeyState(VK_RWIN as i32) < 0;
    let lctrl = GetAsyncKeyState(VK_LCONTROL as i32) < 0;
    let rctrl = GetAsyncKeyState(VK_RCONTROL as i32) < 0;
    let lshift = GetAsyncKeyState(VK_LSHIFT as i32) < 0;
    let rshift = GetAsyncKeyState(VK_RSHIFT as i32) < 0;
    let lalt = GetAsyncKeyState(VK_LMENU as i32) < 0;
    let ralt = GetAsyncKeyState(VK_RMENU as i32) < 0;

    let win = lwin || rwin;
    let ctrl = lctrl || rctrl;
    let shift = lshift || rshift;
    let alt_physical = ((kbd_struct.flags & LLKHF_ALTDOWN) != 0) || is_sys;
    let alt = alt_physical || lalt || ralt;
    let is_altgr = lctrl && ralt && !rctrl && !lalt;

    // 0. Respaldo lock-free de Atajos de Emergencia (Ctrl+Alt+Shift+Z / R) vía PostThreadMessageW
    if ctrl && alt && shift {
        if key == VK_Z {
            let tid = GUARDIAN_THREAD_ID.load(Ordering::Relaxed);
            if tid != 0 {
                PostThreadMessageW(tid, WM_APP_EMERGENCY_EXIT, 0, 0);
            }
            return 1;
        }
        if key == 0x52 { // VK_R
            let tid = GUARDIAN_THREAD_ID.load(Ordering::Relaxed);
            if tid != 0 {
                PostThreadMessageW(tid, WM_APP_EMERGENCY_RESTART, 0, 0);
            }
            return 1;
        }
    }

    // Determinar sin locks si la ventana activa pertenece al proceso Zenit
    let fg_hwnd = GetForegroundWindow();
    let mut fg_pid: u32 = 0;
    if fg_hwnd != 0 {
        GetWindowThreadProcessId(fg_hwnd, &mut fg_pid);
    }
    let zenit_pid = ZENIT_PID.load(Ordering::Relaxed);
    let is_zenit_fg = zenit_pid != 0 && fg_pid == zenit_pid;

    if should_block_keydown(key, is_zenit_fg, win, ctrl, shift, alt, alt_physical, is_altgr) {
        return 1;
    }

    CallNextHookEx(current_hook, n_code, w_param, l_param)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normal_typing_never_blocked() {
        let letters = [VK_L, VK_I, VK_X, VK_C, VK_J, VK_K, VK_Z, 0x52, VK_SPACE, VK_RETURN, VK_BACK];
        for &k in &letters {
            assert!(!should_block_keydown(k, true, false, false, false, false, false, false));
            assert!(!should_block_keydown(k, false, false, false, false, false, false, false));
            // Shift + letra (mayúsculas) jamás debe bloquearse
            assert!(!should_block_keydown(k, true, false, false, true, false, false, false));
            assert!(!should_block_keydown(k, false, false, false, true, false, false, false));
        }
    }

    #[test]
    fn test_altgr_spanish_keyboard_never_blocked() {
        // AltGr = LCTRL + RALT simultáneos (para @, \, |, {, }, [, ], ~)
        for &k in &[VK_Q, VK_2, VK_E, VK_L, VK_I, VK_X, VK_C, VK_J, VK_K, VK_SPACE] {
            assert!(!should_block_keydown(k, true, false, true, false, true, true, true));
            assert!(!should_block_keydown(k, false, false, true, false, true, true, true));
        }
    }

    #[test]
    fn test_kiosk_blocks_in_zenit_and_freed_in_try_pc() {
        // Win+L / Win+I / Win+X bloqueados siempre (en Zenit y en Prueba esta PC)
        for &k in &[VK_L, VK_I, VK_X] {
            assert!(should_block_keydown(k, true, true, false, false, false, false, false));
            assert!(should_block_keydown(k, false, true, false, false, false, false, false));
        }

        // Alt+F4, Alt+Space, F12, Ctrl+Shift+I/C bloqueados en Zenit pero libres en "Prueba esta PC"
        assert!(should_block_keydown(VK_F4, true, false, false, false, true, true, false));
        assert!(!should_block_keydown(VK_F4, false, false, false, false, true, true, false));

        assert!(should_block_keydown(VK_SPACE, true, false, false, false, true, true, false));
        assert!(!should_block_keydown(VK_SPACE, false, false, false, false, true, true, false));

        assert!(should_block_keydown(VK_F12, true, false, false, false, false, false, false));
        assert!(!should_block_keydown(VK_F12, false, false, false, false, false, false, false));

        assert!(should_block_keydown(VK_C, true, false, true, true, false, false, false));
        assert!(!should_block_keydown(VK_C, false, false, true, true, false, false, false));

        // Copy/Paste/Cut y Task Manager siempre permitidos
        assert!(!should_block_keydown(VK_C, true, false, true, false, false, false, false));
        assert!(!should_block_keydown(VK_V, true, false, true, false, false, false, false));
        assert!(!should_block_keydown(VK_X, true, false, true, false, false, false, false));
        assert!(!should_block_keydown(VK_ESCAPE, true, false, true, true, false, false, false));
    }
}

