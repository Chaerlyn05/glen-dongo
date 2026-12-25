//! PRIVACY GUARANTEE (Virtual Camera / Bongo mode):
//! - ONLY these keyboard keys are recognized: W, A, S, D, Z, X, C, 1, 2, 3, 4, Shift, Alt, Space, Ctrl.
//! - Every other key is immediately collapsed to the generic label `"other"` —
//!   its actual virtual-key code is discarded inside the hook callback and is
//!   NEVER stored, logged, or transmitted.
//! - While Ctrl+Alt+Shift are all held simultaneously, letter/number keys and `"other"`
//!   are suppressed so 3-modifier chords never trigger unintended key lights.
//! - Mouse clicks emit only `"left" | "right" | "middle"` down/up.
//! - Mouse movement emits only a throttled (<= 25 Hz) normalized ratio [-1, 1]
//!   relative to primary screen center (and only when changed) to shift the hand on the mouse.
//! - Zero logging, zero persistence, zero network access.
//!
//! RELIABILITY ARCHITECTURE:
//! - Windows low-level hook callbacks (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`) never call `app.emit()`
//!   synchronously (avoiding `LowLevelHooksTimeout` stalls/unhooks). Events pass via a bounded
//!   lock-free `sync_channel` to a dedicated emitter thread.
//! - A lightweight 30 Hz fallback poller reads:
//!   1. ONLY the 15 allowlisted keys via `GetAsyncKeyState`.
//!   2. A pure boolean presence fold (`any_other_key_down() -> bool`) for all other keys —
//!      returning only whether at least one non-allowlisted key is held down, never identifying,
//!      storing, logging, or transmitting which key it is.
//!   3. 3 mouse buttons (`GetAsyncKeyState`) and normalized cursor delta (`GetCursorPos`).
//!   This keeps both allowlisted keys AND the generic `"other"` signal working reliably even
//!   if Windows silently delays or drops a low-level hook.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

enum HookEvent {
    Key { key: &'static str, down: bool },
    MouseBtn { button: &'static str, down: bool },
    MouseMove { nx: f32, ny: f32 },
    Stop,
}

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static EVENT_TX: OnceLock<SyncSender<HookEvent>> = OnceLock::new();
static STOP_FLAG: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static THREADS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());
static REACT_KEYBOARD: AtomicBool = AtomicBool::new(true);
static REACT_MOUSE: AtomicBool = AtomicBool::new(true);
static PRESSED_MASK: AtomicU16 = AtomicU16::new(0);
static MOUSE_BTN_MASK: AtomicU8 = AtomicU8::new(0);
static LAST_OTHER_MS: AtomicU64 = AtomicU64::new(0);
static LAST_MOVE_MS: AtomicU64 = AtomicU64::new(0);
static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);

// Shared snapshot for the Rust Virtual Camera renderer (zero Tauri IPC!).
pub fn pressed_mask() -> u16 {
    PRESSED_MASK.load(Ordering::Relaxed)
}

pub fn mouse_btn_mask() -> u8 {
    MOUSE_BTN_MASK.load(Ordering::Relaxed)
}

pub fn mouse_norm_xy() -> (f32, f32) {
    let bits = LAST_MOUSE_XY.load(Ordering::Relaxed);
    let nx = f32::from_bits((bits >> 32) as u32);
    let ny = f32::from_bits(bits as u32);
    (nx, ny)
}

static LAST_MOUSE_XY: AtomicU64 = AtomicU64::new(0);

#[inline]
fn store_mouse_xy(nx: f32, ny: f32) {
    let hi = (nx.to_bits() as u64) << 32;
    let lo = ny.to_bits() as u64;
    LAST_MOUSE_XY.store(hi | lo, Ordering::Relaxed);
}

const MIN_PULSE_MS: u64 = 33; // ~30 FPS cap for generic key repeat
const MIN_MOVE_MS: u64 = 40; // ~25 Hz cap for mouse tracking

const BIT_SHIFT: u16 = 1 << 12;
const BIT_CTRL: u16 = 1 << 13;
const BIT_ALT: u16 = 1 << 14;
const BIT_OTHER: u16 = 1 << 15;
const MOD3_MASK: u16 = BIT_SHIFT | BIT_CTRL | BIT_ALT;

// Allowlisted keys ONLY (15 keys + 1 "other" bit = exact u16 mask).
pub const ALLOWED_KEYS: [(&str, u16, i32); 15] = [
    ("W", 1 << 0, 0x57),
    ("A", 1 << 1, 0x41),
    ("S", 1 << 2, 0x53),
    ("D", 1 << 3, 0x44),
    ("X", 1 << 4, 0x58),
    ("C", 1 << 5, 0x43),
    ("Z", 1 << 6, 0x5A),
    ("1", 1 << 7, 0x31),
    ("2", 1 << 8, 0x32),
    ("3", 1 << 9, 0x33),
    ("4", 1 << 10, 0x34),
    ("Space", 1 << 11, 0x20),
    ("Shift", BIT_SHIFT, 0x10),
    ("Ctrl", BIT_CTRL, 0x11),
    ("Alt", BIT_ALT, 0x12),
];

const MOUSE_BTNS: [(&str, u8, i32); 3] = [
    ("left", 1 << 0, 0x01),
    ("right", 1 << 1, 0x02),
    ("middle", 1 << 2, 0x04),
];

#[derive(Clone, Serialize)]
pub struct KeyStatePayload {
    pub key: &'static str,
    pub down: bool,
}

#[derive(Clone, Serialize)]
pub struct MouseStatePayload {
    pub button: &'static str,
    pub down: bool,
}

#[derive(Clone, Serialize)]
pub struct MouseMovePayload {
    pub nx: f32,
    pub ny: f32,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn set_enabled(keyboard: bool, mouse: bool) {
    REACT_KEYBOARD.store(keyboard, Ordering::Relaxed);
    REACT_MOUSE.store(mouse, Ordering::Relaxed);
    if !keyboard {
        let prev = PRESSED_MASK.swap(0, Ordering::Relaxed);
        if prev != 0 {
            for (label, bit, _) in ALLOWED_KEYS {
                if (prev & bit) != 0 {
                    send_hook_event(HookEvent::Key { key: label, down: false });
                }
            }
            if (prev & BIT_OTHER) != 0 {
                send_hook_event(HookEvent::Key { key: "other", down: false });
            }
        }
    }
    if !mouse {
        let prev = MOUSE_BTN_MASK.swap(0, Ordering::Relaxed);
        if prev != 0 {
            for (btn, bit, _) in MOUSE_BTNS {
                if (prev & bit) != 0 {
                    send_hook_event(HookEvent::MouseBtn { button: btn, down: false });
                }
            }
        }
    }
}

pub fn is_hook_active() -> bool {
    HOOK_ACTIVE.load(Ordering::Relaxed)
}

#[inline]
fn send_hook_event(ev: HookEvent) {
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.try_send(ev);
    }
}

#[inline]
fn set_key_bit(label: &'static str, bit: u16, is_down: bool) {
    if is_down {
        let prev = PRESSED_MASK.fetch_or(bit, Ordering::Relaxed);
        if (prev & bit) != 0 {
            return;
        }
    } else {
        let prev = PRESSED_MASK.fetch_and(!bit, Ordering::Relaxed);
        if (prev & bit) == 0 {
            return;
        }
    }
    send_hook_event(HookEvent::Key { key: label, down: is_down });
}

#[inline]
fn set_mouse_btn_bit(button: &'static str, bit: u8, is_down: bool) {
    if is_down {
        let prev = MOUSE_BTN_MASK.fetch_or(bit, Ordering::Relaxed);
        if (prev & bit) != 0 {
            return;
        }
    } else {
        let prev = MOUSE_BTN_MASK.fetch_and(!bit, Ordering::Relaxed);
        if (prev & bit) == 0 {
            return;
        }
    }
    send_hook_event(HookEvent::MouseBtn { button, down: is_down });
}

/// Returns `true` if `vk` is in the non-allowlisted keyboard scan set for generic `"other"`
/// presence polling. Explicitly excludes mouse buttons, allowlisted keys (incl. L/R variants),
/// and reserved/undefined/IME/packet ranges so only physical non-allowlisted keys contribute.
#[inline]
fn is_other_candidate(vk: i32) -> bool {
    matches!(
        vk,
        0x08..=0x09 // Backspace, Tab
            | 0x0C..=0x0D // Clear, Enter
            | 0x13..=0x14 // Pause, CapsLock (skips Alt=0x12, Shift=0x10, Ctrl=0x11)
            | 0x1B // Esc
            | 0x21..=0x2F // PageUp..Help (skips Space=0x20)
            | 0x30 // 0
            | 0x35..=0x39 // 5..9 (skips 1..4 = 0x31..=0x34)
            | 0x42 // B (skips A=0x41, C=0x43)
            | 0x45..=0x52 // E..R (skips D=0x44)
            | 0x54..=0x56 // T..V (skips S=0x53)
            | 0x59 // Y (generic other)
            | 0x5B..=0x5D // Win, Apps (skips W=0x57, X=0x58, Z=0x5A)
            | 0x60..=0x87 // Numpad, F1..F24
            | 0x90..=0x91 // NumLock, ScrollLock (MSB only)
            | 0xBA..=0xC0 // OEM punctuation ; = , - . / `
            | 0xDB..=0xDF // OEM punctuation [ \ ] '
            | 0xE2 // OEM angle/backslash
    )
}

#[cfg(windows)]
#[inline]
fn any_other_key_down() -> bool {
    // Pure boolean fold: individual key identity never escapes this function.
    let mut pressed = false;
    unsafe {
        for vk in 0x08..=0xE2 {
            if is_other_candidate(vk) {
                pressed |= (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk)
                    as u16
                    & 0x8000)
                    != 0;
                if pressed {
                    return true;
                }
            }
        }
    }
    false
}

/// Maps ONLY the explicitly allowed gaming/modifier keys.
/// Every other vkCode collapses immediately to `("other", BIT_OTHER)`.
#[inline]
fn classify_key(vk_code: u32) -> (&'static str, u16) {
    match vk_code {
        0x57 => ("W", 1 << 0),
        0x41 => ("A", 1 << 1),
        0x53 => ("S", 1 << 2),
        0x44 => ("D", 1 << 3),
        0x58 => ("X", 1 << 4),
        0x43 => ("C", 1 << 5),
        0x5A => ("Z", 1 << 6),
        0x31 => ("1", 1 << 7),
        0x32 => ("2", 1 << 8),
        0x33 => ("3", 1 << 9),
        0x34 => ("4", 1 << 10),
        0x20 => ("Space", 1 << 11),
        0x10 | 0xA0 | 0xA1 => ("Shift", BIT_SHIFT),
        0x11 | 0xA2 | 0xA3 => ("Ctrl", BIT_CTRL),
        0x12 | 0xA4 | 0xA5 => ("Alt", BIT_ALT),
        _ => ("other", BIT_OTHER),
    }
}

#[inline]
fn is_suppressed_by_mod3(bit: u16, mask: u16) -> bool {
    // When Ctrl+Alt+Shift are all held, suppress non-modifier keys so 3-mod shortcuts never mis-trigger.
    (mask & MOD3_MASK) == MOD3_MASK && (bit & MOD3_MASK) == 0
}

fn emit_key_event(vk_code: u32, is_down: bool) {
    let (label, bit) = classify_key(vk_code);
    if is_down && is_suppressed_by_mod3(bit, PRESSED_MASK.load(Ordering::Relaxed)) {
        return;
    }
    if label == "other" {
        if is_down {
            let t = now_ms();
            let prev = LAST_OTHER_MS.load(Ordering::Relaxed);
            if t.saturating_sub(prev) < MIN_PULSE_MS {
                return;
            }
            if LAST_OTHER_MS
                .compare_exchange(prev, t, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
            {
                return;
            }
            PRESSED_MASK.fetch_or(bit, Ordering::Relaxed);
            send_hook_event(HookEvent::Key { key: "other", down: true });
        } else if (PRESSED_MASK.fetch_and(!bit, Ordering::Relaxed) & bit) != 0 {
            send_hook_event(HookEvent::Key { key: "other", down: false });
        }
        return;
    }

    set_key_bit(label, bit, is_down);
}

#[cfg(windows)]
mod win_hook {
    use super::*;
    use std::ptr;
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
        SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT,
        MSLLHOOKSTRUCT, MSG, SM_CXSCREEN, SM_CYSCREEN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
        WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
        WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    #[inline]
    fn normalize_and_emit_move(x: i32, y: i32) {
        let t = now_ms();
        let prev = LAST_MOVE_MS.load(Ordering::Relaxed);
        if t.saturating_sub(prev) < MIN_MOVE_MS {
            return;
        }
        if LAST_MOVE_MS
            .compare_exchange(prev, t, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as f32;
        let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as f32;
        let nx = ((x as f32 / sw) * 2.0 - 1.0).clamp(-1.0, 1.0);
        let ny = ((y as f32 / sh) * 2.0 - 1.0).clamp(-1.0, 1.0);
        store_mouse_xy(nx, ny);
        send_hook_event(HookEvent::MouseMove { nx, ny });
    }

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && REACT_KEYBOARD.load(Ordering::Relaxed) && lparam != 0 {
            let msg = wparam as u32;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN || msg == WM_KEYUP || msg == WM_SYSKEYUP {
                let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
                let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                emit_key_event(kb.vkCode, is_down);
            }
        }
        CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && REACT_MOUSE.load(Ordering::Relaxed) && lparam != 0 {
            let msg = wparam as u32;
            match msg {
                WM_LBUTTONDOWN | WM_LBUTTONUP => {
                    set_mouse_btn_bit("left", 1 << 0, msg == WM_LBUTTONDOWN);
                }
                WM_RBUTTONDOWN | WM_RBUTTONUP => {
                    set_mouse_btn_bit("right", 1 << 1, msg == WM_RBUTTONDOWN);
                }
                WM_MBUTTONDOWN | WM_MBUTTONUP => {
                    set_mouse_btn_bit("middle", 1 << 2, msg == WM_MBUTTONDOWN);
                }
                WM_MOUSEMOVE => {
                    let ms = &*(lparam as *const MSLLHOOKSTRUCT);
                    normalize_and_emit_move(ms.pt.x, ms.pt.y);
                }
                _ => {}
            }
        }
        CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
    }

    pub fn spawn_hook_thread() {
        // Low-level hook thread: handles instant edge transitions + generic "other" key pulse.
        if let Ok(jh) = std::thread::Builder::new()
            .name("glen-dongo-input-hook".into())
            .spawn(|| unsafe {
                use windows_sys::Win32::System::Threading::GetCurrentThreadId;
                HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::Relaxed);
                let hmod = GetModuleHandleW(ptr::null());
                let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0);
                let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
                HOOK_ACTIVE.store(true, Ordering::Relaxed);
                if kb.is_null() && ms.is_null() {
                    HOOK_THREAD_ID.store(0, Ordering::Relaxed);
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while !STOP_FLAG.load(Ordering::Relaxed)
                    && GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0
                {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if !kb.is_null() {
                    UnhookWindowsHookEx(kb);
                }
                if !ms.is_null() {
                    UnhookWindowsHookEx(ms);
                }
                HOOK_THREAD_ID.store(0, Ordering::Relaxed);
                HOOK_ACTIVE.store(false, Ordering::Relaxed);
            })
        {
            if let Ok(mut list) = THREADS.lock() {
                list.push(jh);
            }
        }

        // Lightweight 30 Hz fallback poller (ONLY allowlisted keys, generic boolean fold, 3 mouse buttons, & normalized cursor delta).
        // Zero IPC when idle; exits promptly when STOP_FLAG is set.
        if let Ok(jh) = std::thread::Builder::new()
            .name("glen-dongo-input-poll".into())
            .spawn(|| unsafe {
                let mut last_nx: f32 = f32::NAN;
                let mut last_ny: f32 = f32::NAN;
                while !STOP_FLAG.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(33));
                    if STOP_FLAG.load(Ordering::Relaxed) {
                        break;
                    }

                    if REACT_KEYBOARD.load(Ordering::Relaxed) {
                        let shift_down = (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0;
                        let ctrl_down = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0;
                        let alt_down = (GetAsyncKeyState(0x12) as u16 & 0x8000) != 0;
                        let mod3_active = shift_down && ctrl_down && alt_down;

                        for (label, bit, vk) in ALLOWED_KEYS {
                            let is_mod = (bit & MOD3_MASK) != 0;
                            let down = if !is_mod && mod3_active {
                                false
                            } else {
                                (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
                            };
                            set_key_bit(label, bit, down);
                        }
                        // Pure boolean presence fold for non-allowlisted keys ("other")
                        let other_down = if mod3_active {
                            false
                        } else {
                            any_other_key_down()
                        };
                        set_key_bit("other", BIT_OTHER, other_down);
                    }

                    if REACT_MOUSE.load(Ordering::Relaxed) {
                        for (btn, bit, vk) in MOUSE_BTNS {
                            let down = (GetAsyncKeyState(vk) as u16 & 0x8000) != 0;
                            set_mouse_btn_bit(btn, bit, down);
                        }
                        let mut pt = POINT { x: 0, y: 0 };
                        if GetCursorPos(&mut pt) != 0 {
                            let sw = GetSystemMetrics(SM_CXSCREEN).max(1) as f32;
                            let sh = GetSystemMetrics(SM_CYSCREEN).max(1) as f32;
                            let nx = ((pt.x as f32 / sw) * 2.0 - 1.0).clamp(-1.0, 1.0);
                            let ny = ((pt.y as f32 / sh) * 2.0 - 1.0).clamp(-1.0, 1.0);
                            let moved = last_nx.is_nan()
                                || (nx - last_nx).abs() >= 0.01
                                || (ny - last_ny).abs() >= 0.01;
                            if moved {
                                last_nx = nx;
                                last_ny = ny;
                                store_mouse_xy(nx, ny);
                                send_hook_event(HookEvent::MouseMove { nx, ny });
                            }
                        }
                    }
                }
            })
        {
            if let Ok(mut list) = THREADS.lock() {
                list.push(jh);
            }
        }
    }

    pub fn post_quit_to_hook_thread() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        let tid = HOOK_THREAD_ID.load(Ordering::Relaxed);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
        }
    }
}

pub fn start(app: AppHandle, keyboard: bool, mouse: bool) {
    STOP_FLAG.store(false, Ordering::Relaxed);
    set_enabled(keyboard, mouse);
    let _ = APP_HANDLE.set(app.clone());
    let (tx, rx) = mpsc::sync_channel::<HookEvent>(64);
    let _ = EVENT_TX.set(tx);
    // Dedicated emitter thread keeps WH_KEYBOARD_LL / WH_MOUSE_LL callbacks lock-free & instant.
    if let Ok(jh) = std::thread::Builder::new()
        .name("glen-dongo-event-emitter".into())
        .spawn(move || {
            for ev in rx {
                if STOP_FLAG.load(Ordering::Relaxed) {
                    break;
                }
                match ev {
                    HookEvent::Key { key, down } => {
                        let _ = app.emit("key-state", KeyStatePayload { key, down });
                    }
                    HookEvent::MouseBtn { button, down } => {
                        let _ = app.emit("mouse-state", MouseStatePayload { button, down });
                    }
                    HookEvent::MouseMove { nx, ny } => {
                        let _ = app.emit("mouse-move", MouseMovePayload { nx, ny });
                    }
                    HookEvent::Stop => break,
                }
            }
        })
    {
        if let Ok(mut list) = THREADS.lock() {
            list.push(jh);
        }
    }
    #[cfg(windows)]
    win_hook::spawn_hook_thread();
}

pub fn stop() {
    if STOP_FLAG.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.try_send(HookEvent::Stop);
    }
    #[cfg(windows)]
    win_hook::post_quit_to_hook_thread();

    let handles = THREADS
        .lock()
        .map(|mut list| std::mem::take(&mut *list))
        .unwrap_or_default();
    for jh in handles {
        let _ = jh.join();
    }
    HOOK_ACTIVE.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_allowlist_collapses_other_keys() {
        assert_eq!(classify_key(0x57).0, "W");
        assert_eq!(classify_key(0x41).0, "A");
        assert_eq!(classify_key(0x53).0, "S");
        assert_eq!(classify_key(0x44).0, "D");
        assert_eq!(classify_key(0x58).0, "X");
        assert_eq!(classify_key(0x43).0, "C");
        assert_eq!(classify_key(0x5A).0, "Z");
        assert_eq!(classify_key(0x31).0, "1");
        assert_eq!(classify_key(0x32).0, "2");
        assert_eq!(classify_key(0x33).0, "3");
        assert_eq!(classify_key(0x34).0, "4");
        assert_eq!(classify_key(0x20).0, "Space");
        assert_eq!(classify_key(0xA0).0, "Shift");
        assert_eq!(classify_key(0xA1).0, "Shift");
        assert_eq!(classify_key(0xA2).0, "Ctrl");
        assert_eq!(classify_key(0xA3).0, "Ctrl");
        assert_eq!(classify_key(0x12).0, "Alt");
        assert_eq!(classify_key(0xA4).0, "Alt");
        assert_eq!(classify_key(0xA5).0, "Alt");
        // Non-allowlisted keys (including removed Y=0x59!) MUST collapse to "other"
        assert_eq!(classify_key(0x59).0, "other"); // Y
        assert_eq!(classify_key(0x50).0, "other"); // P
        assert_eq!(classify_key(0x45).0, "other"); // E
        assert_eq!(classify_key(0x35).0, "other"); // 5
        assert_eq!(classify_key(0x30).0, "other"); // 0
        assert_eq!(classify_key(0x0D).0, "other"); // Enter
    }

    #[test]
    fn other_candidate_excludes_allowlist_and_mouse() {
        // Allowlisted keys (including C=0x43 & L/R Shift, Ctrl, Alt) MUST never trigger "other"
        for vk in [
            0x57, 0x41, 0x53, 0x44, 0x5A, 0x58, 0x43, 0x31, 0x32, 0x33, 0x34, 0x10, 0xA0, 0xA1,
            0x12, 0xA4, 0xA5, 0x20, 0x11, 0xA2, 0xA3,
        ] {
            assert!(!is_other_candidate(vk), "vk 0x{vk:X} should not be 'other'");
        }
        // Mouse buttons MUST never trigger "other"
        for vk in 0x01..=0x06 {
            assert!(!is_other_candidate(vk), "mouse vk 0x{vk:X} should not be 'other'");
        }
        // Generic keyboard keys (including Y=0x59!) MUST trigger only anonymous "other"
        for vk in [0x59, 0x4B, 0x45, 0x50, 0x30, 0x35, 0x0D, 0x09, 0x1B, 0x70] {
            assert!(is_other_candidate(vk), "vk 0x{vk:X} should trigger 'other'");
        }
    }

    #[test]
    fn mod3_chord_suppresses_non_modifier_keys() {
        assert!(is_suppressed_by_mod3(1 << 0, MOD3_MASK)); // W suppressed
        assert!(is_suppressed_by_mod3(1 << 7, MOD3_MASK)); // 1 suppressed
        assert!(is_suppressed_by_mod3(BIT_OTHER, MOD3_MASK)); // other suppressed
        assert!(!is_suppressed_by_mod3(BIT_CTRL, MOD3_MASK)); // modifiers still allowed
        assert!(!is_suppressed_by_mod3(1 << 0, BIT_SHIFT)); // Shift+W still allowed!
        assert!(!is_suppressed_by_mod3(1 << 7, BIT_ALT)); // Alt+1 still allowed!
    }
}
