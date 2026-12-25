//! Virtual Camera controller: shared-memory frame streamer + official UAC regsvr32 install/uninstall.
//!
//! Shared memory layout MUST match `app/vcam-dll/glen_dongo_vcam.cpp`.
//! Registry entries created by `install`:
//!   - `HKCR\CLSID\{D8C7A1F2-4B6E-4E91-9A3C-7F2B5D8E1A40}`
//!   - `HKCR\CLSID\{860BB310-5D01-11D0-BD3B-00A0C911CE86}\Instance\{D8C7A1F2-4B6E-4E91-9A3C-7F2B5D8E1A40}`
//! Reversed cleanly via `uninstall` (`regsvr32.exe /u`).

use crate::input_hook;
use crate::settings::AppSettings;
use crate::vcam_render::VCamRenderer;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const DEVICE_NAME: &str = "Glen Dongo Virtual Camera";
const CLSID_STR: &str = "{D8C7A1F2-4B6E-4E91-9A3C-7F2B5D8E1A40}";
const SHM_MAGIC: u32 = 0x4744_5643; // "GDVC"
const SHM_VERSION: u32 = 1;
const MAX_W: usize = 1920;
const MAX_H: usize = 1080;
const MAX_PIXELS_BYTES: usize = MAX_W * MAX_H * 3;
const HEADER_SIZE: usize = 40; // packed: 6*u32 (24) + 2*u64 (16) = 40 bytes

#[repr(C, packed)]
struct VCamSharedHeader {
    magic: u32,
    version: u32,
    active: u32,
    width: u32,
    height: u32,
    fps: u32,
    seq: u64,
    heartbeat_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct VcamStatus {
    pub state: &'static str, // "not_installed" | "stopped" | "starting" | "active" | "error"
    pub installed: bool,
    pub device_name: &'static str,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames_sent: u64,
    pub message: String,
    pub dll_path: String,
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP_REQ: AtomicBool = AtomicBool::new(false);
static FRAMES_SENT: AtomicU64 = AtomicU64::new(0);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub fn find_dll_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let next_to_exe = dir.join("glen_dongo_vcam.dll");
            if next_to_exe.exists() {
                return next_to_exe;
            }
            // Fallback for running inside app/src-tauri/target/{debug|release}
            let dev_rel = dir.join("../../../vcam-dll/glen_dongo_vcam.dll");
            if dev_rel.exists() {
                return dev_rel.canonicalize().unwrap_or(dev_rel);
            }
        }
    }
    PathBuf::from("glen_dongo_vcam.dll")
}

#[cfg(windows)]
pub fn is_installed() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ,
    };
    let sub: Vec<u16> = format!("CLSID\\{CLSID_STR}\0").encode_utf16().collect();
    let mut k: HKEY = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CLASSES_ROOT, sub.as_ptr(), 0, KEY_READ, &mut k) == 0 {
            RegCloseKey(k);
            return true;
        }
    }
    false
}

#[cfg(not(windows))]
pub fn is_installed() -> bool {
    false
}

pub fn status(cfg: &AppSettings) -> VcamStatus {
    let installed = is_installed();
    let dll = find_dll_path().to_string_lossy().to_string();
    let err = LAST_ERROR.lock().ok().and_then(|e| e.clone());
    let (state, message) = if let Some(msg) = err {
        ("error", msg)
    } else if RUNNING.load(Ordering::Relaxed) {
        ("active", "Mengirim frame ke Glen Dongo Virtual Camera.".into())
    } else if !installed {
        (
            "not_installed",
            "Kamera virtual belum terpasang. Klik \"Pasang Kamera Virtual\" (prompt UAC resmi Windows).".into(),
        )
    } else {
        ("stopped", "Siap dijalankan. Klik \"Start Virtual Cam\".".into())
    };
    VcamStatus {
        state,
        installed,
        device_name: DEVICE_NAME,
        width: cfg.vcam_width,
        height: cfg.vcam_height,
        fps: cfg.vcam_fps,
        frames_sent: FRAMES_SENT.load(Ordering::Relaxed),
        message,
        dll_path: dll,
    }
}

#[cfg(windows)]
fn run_regsvr32_uac(dll: &PathBuf, unregister: bool) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    if !dll.exists() {
        return Err(format!(
            "File DLL tidak ditemukan: {}. Pastikan glen_dongo_vcam.dll ada di sebelah glen-dongo.exe.",
            dll.display()
        ));
    }

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let exe: Vec<u16> = "regsvr32.exe\0".encode_utf16().collect();
    let args_str = if unregister {
        format!("/s /u \"{}\"\0", dll.display())
    } else {
        format!("/s \"{}\"\0", dll.display())
    };
    let args: Vec<u16> = args_str.encode_utf16().collect();

    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = exe.as_ptr();
    info.lpParameters = args.as_ptr();
    info.nShow = SW_HIDE;

    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        return Err("Prompt UAC dibatalkan atau ditolak oleh pengguna.".into());
    }
    if !info.hProcess.is_null() {
        unsafe {
            WaitForSingleObject(info.hProcess, INFINITE);
            CloseHandle(info.hProcess);
        }
    }
    Ok(())
}

pub fn install(app: &AppHandle, cfg: &AppSettings) -> VcamStatus {
    if let Ok(mut e) = LAST_ERROR.lock() {
        *e = None;
    }
    let dll = find_dll_path();
    #[cfg(windows)]
    {
        if let Err(err) = run_regsvr32_uac(&dll, false) {
            if let Ok(mut e) = LAST_ERROR.lock() {
                *e = Some(err);
            }
        } else if !is_installed() {
            if let Ok(mut e) = LAST_ERROR.lock() {
                *e = Some("Pendaftaran selesai tetapi kunci registry tidak terdeteksi. Coba jalankan ulang sebagai Administrator.".into());
            }
        }
    }
    let st = status(cfg);
    let _ = app.emit("vcam-status", &st);
    st
}

pub fn uninstall(app: &AppHandle, cfg: &AppSettings) -> VcamStatus {
    stop();
    if let Ok(mut e) = LAST_ERROR.lock() {
        *e = None;
    }
    let dll = find_dll_path();
    #[cfg(windows)]
    {
        if let Err(err) = run_regsvr32_uac(&dll, true) {
            if let Ok(mut e) = LAST_ERROR.lock() {
                *e = Some(err);
            }
        }
    }
    let st = status(cfg);
    let _ = app.emit("vcam-status", &st);
    st
}

#[cfg(windows)]
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(u_period: u32) -> u32;
    fn timeEndPeriod(u_period: u32) -> u32;
}

pub fn start(app: &AppHandle, settings_ref: Arc<Mutex<AppSettings>>) -> VcamStatus {
    let cfg = settings_ref
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    if RUNNING.load(Ordering::Relaxed) {
        return status(&cfg);
    }
    if let Ok(mut e) = LAST_ERROR.lock() {
        *e = None;
    }
    if !is_installed() {
        let st = status(&cfg);
        let _ = app.emit("vcam-status", &st);
        return st;
    }

    let mut starting = status(&cfg);
    starting.state = "starting";
    starting.message = "Menyiapkan shared memory & renderer Virtual Camera…".into();
    let _ = app.emit("vcam-status", &starting);

    STOP_REQ.store(false, Ordering::SeqCst);
    FRAMES_SENT.store(0, Ordering::Relaxed);
    RUNNING.store(true, Ordering::SeqCst);

    let app_c = app.clone();
    let jh = std::thread::Builder::new()
        .name("glen-dongo-vcam-render".into())
        .spawn(move || {
            #[cfg(windows)]
            {
                use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
                use windows_sys::Win32::System::Memory::{
                    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_WRITE,
                    PAGE_READWRITE,
                };
                use windows_sys::Win32::System::SystemInformation::GetTickCount64;

                let name: Vec<u16> = "Local\\GlenDongoVCamFrame\0".encode_utf16().collect();
                let total_bytes = HEADER_SIZE + MAX_PIXELS_BYTES;
                let hmap = unsafe {
                    CreateFileMappingW(
                        INVALID_HANDLE_VALUE,
                        std::ptr::null(),
                        PAGE_READWRITE,
                        0,
                        total_bytes as u32,
                        name.as_ptr(),
                    )
                };
                if hmap.is_null() {
                    if let Ok(mut e) = LAST_ERROR.lock() {
                        *e = Some("Gagal membuat shared memory Virtual Camera.".into());
                    }
                    RUNNING.store(false, Ordering::SeqCst);
                    let cur = settings_ref.lock().map(|s| s.clone()).unwrap_or_default();
                    let _ = app_c.emit("vcam-status", status(&cur));
                    return;
                }
                let view = unsafe { MapViewOfFile(hmap, FILE_MAP_WRITE, 0, 0, total_bytes) };
                if view.Value.is_null() {
                    unsafe { CloseHandle(hmap); }
                    if let Ok(mut e) = LAST_ERROR.lock() {
                        *e = Some("Gagal memetakan shared memory Virtual Camera.".into());
                    }
                    RUNNING.store(false, Ordering::SeqCst);
                    let cur = settings_ref.lock().map(|s| s.clone()).unwrap_or_default();
                    let _ = app_c.emit("vcam-status", status(&cur));
                    return;
                }

                let init_cfg = settings_ref.lock().map(|s| s.clone()).unwrap_or_default();
                let mut renderer = VCamRenderer::new(init_cfg.vcam_width, init_cfg.vcam_height);
                let mut seq: u64 = 0;

                // Notify active
                let _ = app_c.emit("vcam-status", status(&init_cfg));
                unsafe { timeBeginPeriod(1); }

                while !STOP_REQ.load(Ordering::Relaxed) {
                    let t0 = Instant::now();
                    let cur_cfg = settings_ref.lock().map(|s| s.clone()).unwrap_or_default();
                    let fps = cur_cfg.vcam_fps.clamp(15, 60);
                    let frame_dur = Duration::from_micros(1_000_000 / fps as u64);

                    let km = input_hook::pressed_mask();
                    let mb = input_hook::mouse_btn_mask();
                    let (nx, ny) = input_hook::mouse_norm_xy();
                    let rendered = renderer.render_if_changed(&cur_cfg, km, mb, nx, ny);

                    let base = view.Value as *mut u8;
                    let hdr_ptr = base as *mut VCamSharedHeader;
                    unsafe {
                        if rendered {
                            let dst = std::slice::from_raw_parts_mut(
                                base.add(HEADER_SIZE),
                                renderer.bgr24.len().min(MAX_PIXELS_BYTES),
                            );
                            dst.copy_from_slice(&renderer.bgr24[..dst.len()]);
                        }
                        seq += 1;
                        std::ptr::write_unaligned(
                            hdr_ptr,
                            VCamSharedHeader {
                                magic: SHM_MAGIC,
                                version: SHM_VERSION,
                                active: 1,
                                width: cur_cfg.vcam_width,
                                height: cur_cfg.vcam_height,
                                fps,
                                seq,
                                heartbeat_ms: GetTickCount64(),
                            },
                        );
                    }
                    FRAMES_SENT.store(seq, Ordering::Relaxed);

                    let elapsed = t0.elapsed();
                    if elapsed < frame_dur {
                        std::thread::sleep(frame_dur - elapsed);
                    }
                }

                // Clean shutdown: mark inactive before unmapping so client sees clean stop
                unsafe {
                    timeEndPeriod(1);
                    let base = view.Value as *mut u8;
                    let hdr_ptr = base as *mut VCamSharedHeader;
                    std::ptr::write_unaligned(
                        hdr_ptr,
                        VCamSharedHeader {
                            magic: SHM_MAGIC,
                            version: SHM_VERSION,
                            active: 0,
                            width: 0,
                            height: 0,
                            fps: 30,
                            seq: seq + 1,
                            heartbeat_ms: 0,
                        },
                    );
                    UnmapViewOfFile(view);
                    CloseHandle(hmap);
                }
            }
            RUNNING.store(false, Ordering::SeqCst);
        });

    if let Ok(handle) = jh {
        if let Ok(mut w) = WORKER.lock() {
            *w = Some(handle);
        }
    }
    status(&cfg)
}

pub fn stop() {
    STOP_REQ.store(true, Ordering::SeqCst);
    let handle = WORKER.lock().ok().and_then(|mut w| w.take());
    if let Some(jh) = handle {
        let _ = jh.join();
    }
    RUNNING.store(false, Ordering::SeqCst);
}
