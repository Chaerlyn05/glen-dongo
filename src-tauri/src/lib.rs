mod acc_sprites;
mod input_hook;
mod settings;
mod vcam;
mod vcam_render;

use serde::Serialize;
use settings::{load_settings, save_settings_to_disk, AppSettings};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

static EXITING: AtomicBool = AtomicBool::new(false);

pub struct AppState {
    pub settings: Arc<Mutex<AppSettings>>,
}

#[derive(Serialize)]
pub struct RuntimeStatus {
    pub hook_active: bool,
    pub settings_path: String,
}

#[cfg(windows)]
fn acquire_single_instance() -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    let name: Vec<u16> = "Local\\GlenDongoCompanionSingleInstance\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Glen Dongo\0".encode_utf16().collect();
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if h.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let existing = FindWindowW(std::ptr::null(), title.as_ptr());
            if !existing.is_null() {
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            windows_sys::Win32::Foundation::CloseHandle(h);
            return None;
        }
        Some(h)
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn shutdown_and_exit(app: &AppHandle) {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    vcam::stop();
    input_hook::stop();
    let _ = app.remove_tray_by_id("glen-dongo-tray");
    for (_label, win) in app.webview_windows() {
        let _ = win.destroy();
    }
    app.exit(0);
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> AppSettings {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<AppState>,
    mut new_settings: AppSettings,
) -> Result<AppSettings, String> {
    new_settings.sanitize();
    save_settings_to_disk(&new_settings)?;
    if let Ok(mut cfg) = state.settings.lock() {
        *cfg = new_settings.clone();
    }
    input_hook::set_enabled(new_settings.react_keyboard, new_settings.react_mouse);
    let _ = app.emit("settings-updated", new_settings.clone());
    Ok(new_settings)
}

#[tauri::command]
fn reset_settings(app: AppHandle, state: State<AppState>) -> Result<AppSettings, String> {
    let defaults = AppSettings::default();
    save_settings(app, state, defaults)
}

#[tauri::command]
fn get_runtime_status() -> RuntimeStatus {
    RuntimeStatus {
        hook_active: input_hook::is_hook_active(),
        settings_path: settings::settings_path().to_string_lossy().to_string(),
    }
}

#[tauri::command]
fn hide_main_to_tray(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn get_vcam_status(state: State<AppState>) -> vcam::VcamStatus {
    let cfg = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    vcam::status(&cfg)
}

#[tauri::command]
fn install_vcam(app: AppHandle, state: State<AppState>) -> vcam::VcamStatus {
    let cfg = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    vcam::install(&app, &cfg)
}

#[tauri::command]
fn uninstall_vcam(app: AppHandle, state: State<AppState>) -> vcam::VcamStatus {
    let cfg = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    vcam::uninstall(&app, &cfg)
}

#[tauri::command]
fn start_vcam(app: AppHandle, state: State<AppState>) -> vcam::VcamStatus {
    vcam::start(&app, state.settings.clone())
}

#[tauri::command]
fn stop_vcam(app: AppHandle, state: State<AppState>) -> vcam::VcamStatus {
    vcam::stop();
    let cfg = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let st = vcam::status(&cfg);
    let _ = app.emit("vcam-status", &st);
    st
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[tauri::command]
fn pick_accessory_png() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = concat!(
            "Add-Type -AssemblyName System.Windows.Forms;",
            "$d = New-Object System.Windows.Forms.OpenFileDialog;",
            "$d.Title = 'Pilih Aksesoris PNG Transparan';",
            "$d.Filter = 'PNG Images (*.png)|*.png';",
            "if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Write($d.FileName) }"
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[tauri::command]
fn read_accessory_data_url(path: String) -> Result<String, String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("File gambar tidak ditemukan.".into());
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "png" {
        return Err("Hanya file PNG transparan yang didukung.".into());
    }
    let bytes = std::fs::read(p).map_err(|e| format!("Gagal membaca file: {e}"))?;
    if bytes.len() > 5 * 1024 * 1024 {
        return Err("Ukuran PNG maksimal 5 MB.".into());
    }
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("Format file bukan PNG yang valid.".into());
    }
    Ok(format!("data:image/png;base64,{}", encode_base64(&bytes)))
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_i = MenuItem::with_id(app, "show", "Buka Glen Dongo", true, None::<&str>)?;
    let vcam_i = MenuItem::with_id(app, "vcam", "Start / Stop Virtual Camera", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&show_i, &vcam_i, &sep, &quit_i])?;

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("default app icon missing");

    TrayIconBuilder::with_id("glen-dongo-tray")
        .icon(icon)
        .tooltip("Glen Dongo — Virtual Camera")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "vcam" => {
                let _ = app.emit("tray-toggle-vcam", ());
            }
            "quit" => shutdown_and_exit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[tauri::command]
fn open_settings_folder() -> Result<(), String> {
    let path = settings::settings_path();
    let dir = path
        .parent()
        .ok_or_else(|| "Folder pengaturan tidak ditemukan.".to_string())?;
    if !dir.exists() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("explorer.exe")
            .arg(dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    let _instance_mutex = match acquire_single_instance() {
        Some(h) => h,
        None => return,
    };

    let initial = load_settings();

    let app = tauri::Builder::default()
        .manage(AppState {
            settings: Arc::new(Mutex::new(initial.clone())),
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            reset_settings,
            get_runtime_status,
            hide_main_to_tray,
            get_vcam_status,
            install_vcam,
            uninstall_vcam,
            start_vcam,
            stop_vcam,
            pick_accessory_png,
            read_accessory_data_url,
            open_settings_folder,
        ])
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if EXITING.load(Ordering::SeqCst) {
                        return;
                    }
                    let close_to_tray = window
                        .app_handle()
                        .state::<AppState>()
                        .settings
                        .lock()
                        .map(|s| s.close_to_tray)
                        .unwrap_or(false);
                    if close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        api.prevent_close();
                        shutdown_and_exit(window.app_handle());
                    }
                }
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let _ = setup_tray(&handle);
            input_hook::start(handle, initial.react_keyboard, initial.react_mouse);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Glen Dongo");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
            if !EXITING.load(Ordering::SeqCst) {
                vcam::stop();
                input_hook::stop();
            }
        }
    });

    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::Foundation::CloseHandle(_instance_mutex);
    }
}
