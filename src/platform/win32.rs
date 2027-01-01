//! The only module in this crate that names a Win32 symbol or contains an `unsafe` block.
//!
//! Everything above this boundary takes and returns plain Rust types. `TargetWindow` is an
//! opaque newtype so no other module can dereference a raw handle.

use std::mem::size_of;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_DWORD,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
                                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW, GetForegroundWindow,
    GetWindowLongPtrW, GetCursorPos, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow,
    KillTimer, LLMHF_INJECTED, LoadIconW, PostMessageW, PostQuitMessage, PostThreadMessageW,
    RegisterClassExW, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos,
    SetWindowsHookExW, ShowWindow, TranslateMessage, TrackPopupMenu, UnhookWindowsHookEx,
    CS_CLASSDC, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE,
    HC_ACTION, HWND_MESSAGE, IDI_APPLICATION, KBDLLHOOKSTRUCT, LWA_ALPHA, MF_STRING, MSG, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNOACTIVATE,
    TPM_RIGHTBUTTON, WH_KEYBOARD_LL, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONUP, WM_QUIT, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
    WINEVENT_OUTOFCONTEXT, WNDCLASSEXW, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_OVERLAPPED,
};

use crate::data::key::{Combo, Key};

/// A window we may inspect and send input to. Opaque outside this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetWindow(pub(crate) isize);

impl TargetWindow {
    fn hwnd(self) -> HWND {
        HWND(self.0 as *mut core::ffi::c_void)
    }
}

pub fn as_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

/// Per-monitor v2 awareness. Must run before any window exists, or the process is
/// stuck with the default (system-aware) context and the overlay lands off-centre on
/// any monitor that is not the primary.
pub fn make_process_dpi_aware() {
    // SAFETY: called once at startup before window creation. The API has no preconditions
    // beyond being called on the process's first thread; a failure here is non-fatal (the
    // context may already have been set by the manifest) so we ignore the returned BOOL.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// The window currently receiving keyboard input, if any.
pub fn foreground_window() -> Option<TargetWindow> {
    // SAFETY: GetForegroundWindow has no preconditions and returns NULL when none.
    let h = unsafe { GetForegroundWindow() };
    if h.0.is_null() {
        None
    } else {
        Some(TargetWindow(h.0 as isize))
    }
}

/// Lower-case executable name of the process owning `win` ("brave.exe").
pub fn process_name_of(win: TargetWindow) -> Option<String> {
    // SAFETY: we pass a valid HWND from foreground_window(); pid is written by the callee.
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(win.hwnd(), Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    // SAFETY: PROCESS_QUERY_LIMITED_INFORMATION is the least-privileged access right and is
    // granted across integrity levels, unlike PROCESS_QUERY_INFORMATION. The handle is
    // closed on every path below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let name = read_image_name(handle);
    // SAFETY: handle came from OpenProcess and is used exactly once here.
    unsafe {
        let _ = CloseHandle(handle);
    }
    name
}

fn read_image_name(handle: HANDLE) -> Option<String> {
    const MAX: usize = 4096;
    let mut buf = [0u16; MAX];
    let mut len = MAX as u32;
    // SAFETY: buf is a valid, writable u16 buffer of MAX elements and len carries its
    // capacity on entry, which the callee replaces with the bytes written.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    if ok && len > 0 {
        let wide = &buf[..len as usize];
        let s = String::from_utf16_lossy(wide);
        Some(
            s.rsplit(['\\', '/'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase(),
        )
    } else {
        None
    }
}

/// QueryFullProcessImageNameW's first format: a Win32 path.
const PROCESS_NAME_FORMAT_WIN32: PROCESS_NAME_FORMAT = PROCESS_NAME_FORMAT(0);

/// Physical-pixel rect of `win`, as (x, y, width, height).
pub fn rect_of(win: TargetWindow) -> Option<(i32, i32, i32, i32)> {
    // SAFETY: valid HWND; the callee writes all four RECT fields.
    let mut r = RECT::default();
    unsafe { GetWindowRect(win.hwnd(), &mut r) }.ok()?;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return None; // minimised or off-screen
    }
    Some((r.left, r.top, w, h))
}

/// DPI of the monitor `win` sits on; 96 when unknown.
pub fn dpi_of(win: TargetWindow) -> f32 {
    // SAFETY: valid HWND. Returns 0 on old Windows builds, which we fall back from.
    let d = unsafe { GetDpiForWindow(win.hwnd()) };
    if d == 0 { 96.0 } else { d as f32 }
}

fn monitor_work_area(monitor: HMONITOR) -> Option<(i32, i32, i32, i32)> {
    if monitor.0.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: monitor is a live HMONITOR from MonitorFrom*, and info has cbSize set.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    Some((info.rcWork.left, info.rcWork.top, info.rcWork.right, info.rcWork.bottom))
}

fn monitor_scale(monitor: HMONITOR) -> f32 {
    if monitor.0.is_null() {
        return 1.0;
    }
    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    // SAFETY: monitor is a live HMONITOR and both out-pointers are valid.
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_ok()
        && dpi_x > 0
    {
        dpi_x as f32 / 96.0
    } else {
        1.0
    }
}

/// Work area (`rcWork`, excluding the taskbar) of the monitor `win` sits on.
pub fn work_area_of(win: TargetWindow) -> Option<(i32, i32, i32, i32)> {
    // SAFETY: valid HWND; nearest-monitor fallback handles minimised/off-screen windows.
    let monitor = unsafe { MonitorFromWindow(win.hwnd(), MONITOR_DEFAULTTONEAREST) };
    monitor_work_area(monitor)
}

/// Work area and DPI scale of the monitor under the cursor, used when no target exists.
pub fn cursor_monitor() -> Option<((i32, i32, i32, i32), f32)> {
    let mut pt = POINT::default();
    // SAFETY: pt is a valid writable POINT.
    unsafe { GetCursorPos(&mut pt) }.ok()?;
    // SAFETY: pt came from GetCursorPos; nearest-monitor fallback is always valid.
    let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let area = monitor_work_area(monitor)?;
    Some((area, monitor_scale(monitor)))
}

/// Clamp a panel's top-left corner inside a work area, keeping it fully visible.
/// Oversized panels anchor at the work area's top-left edge instead of panicking.
#[allow(clippy::too_many_arguments)]
pub fn clamp_to_work_area(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    work_left: i32,
    work_top: i32,
    work_right: i32,
    work_bottom: i32,
) -> (i32, i32) {
    let max_x = work_right.saturating_sub(w).max(work_left);
    let max_y = work_bottom.saturating_sub(h).max(work_top);
    (x.clamp(work_left, max_x), y.clamp(work_top, max_y))
}

/// Strip the taskbar and alt-tab presence, and make sure showing the window never takes
/// focus. This is the load-bearing style for the whole product: while the overlay is up,
/// the app the user was working in stays foreground, so injected input lands in it.
///
/// `no_activate` is off only while the user has deliberately clicked into the search field,
/// which is the one moment the overlay is allowed to hold the caret.
///
/// This has to be re-asserted, not set once. winit rebuilds the ex-style from its own flag
/// set on every window-state change (`WindowFlags::apply_diff` in winit 0.30 calls
/// `SetWindowLongW(GWL_EXSTYLE, ...)` with a freshly computed value), so a write made next to
/// `ViewportCommand::Visible` is gone again before the panel is on screen. Measured: after
/// the first show the window came back as `0x00040118` - topmost, but neither no-activate nor
/// tool-window. The caller keeps this true by calling it every frame the overlay is open.
pub fn apply_overlay_exstyle(raw: isize, no_activate: bool) {
    let h = as_hwnd(raw);
    // SAFETY: h is a live window handle supplied by the caller. The style is only written
    // when it differs, and SetWindowPos is told to leave the position, size, z-order and
    // focus alone.
    unsafe {
        let cur = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let keep_off_taskbar = WS_EX_TOOLWINDOW.0 as isize;
        let on_top = WS_EX_TOPMOST.0 as isize;
        let drop_app_window = WS_EX_APPWINDOW.0 as isize;
        let never_activate = WS_EX_NOACTIVATE.0 as isize;
        let want = if no_activate {
            (cur | keep_off_taskbar | on_top | never_activate) & !drop_app_window
        } else {
            (cur | keep_off_taskbar | on_top) & !(drop_app_window | never_activate)
        };
        if want == cur {
            return;
        }
        let _ = SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        // The shell re-reads the tool-window bit on a frame change; without this the panel
        // can still show up in alt-tab until something else touches the window.
        let _ = SetWindowPos(
            h,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Find our own overlay window by its unique title. Used instead of threading a
/// raw-window-handle dependency through the app: the title is set by us at startup and is
/// specific enough that a collision is not a realistic risk.
pub fn find_window_by_title(title: &str) -> Option<isize> {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 buffer that outlives the call, and both
    // PCWSTRs point at it (class NULL means "match any class").
    let h = unsafe { FindWindowW(None, windows::core::PCWSTR(wide.as_ptr())) }.ok()?;
    if h.is_invalid() {
        None
    } else {
        Some(h.0 as isize)
    }
}

/// Reads `AppsUseLightTheme` from the current user's theme key. `None` when unavailable,
/// which lets the caller keep whatever theme it already had.
pub fn apps_use_light_theme() -> Option<bool> {
    let path: Vec<u16> =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
    let name: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut value: u32 = 1;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: path/name are NUL-terminated UTF-16 buffers alive for the call, and we pass
    // the exact byte size of `value` in pcbData, which the callee respects.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(path.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut len),
        )
    };
    if status.is_ok() {
        Some(value != 0)
    } else {
        None
    }
}

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "ShortcutSheet";
/// The command written into the Run key. Quoted so spaces in the path do not split it.
pub fn startup_command(exe: &std::path::Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Make the registry match the setting. Best-effort: a broken key must not stop the app.
pub fn sync_run_on_startup(enabled: bool) {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "run_on_startup: could not resolve current exe");
            return;
        }
    };
    if let Err(e) = sync_run_on_startup_for(enabled, &startup_command(&exe)) {
        tracing::warn!(error = %e, enabled, "run_on_startup: registry sync failed");
    }
}

/// Set whole-window opacity (0.0..=1.0). Ensures WS_EX_LAYERED is present.
pub fn set_window_alpha(raw: isize, alpha: f32) {
    let h = as_hwnd(raw);
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    unsafe {
        let cur = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let want = cur | WS_EX_LAYERED.0 as isize;
        if want != cur {
            let _ = SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        }
        let _ = SetLayeredWindowAttributes(h, windows::Win32::Foundation::COLORREF(0), alpha, LWA_ALPHA);
    }
}

fn sync_run_on_startup_for(enabled: bool, command: &str) -> Result<(), windows::core::Error> {
    let path = wide(RUN_KEY);
    let name = wide(RUN_VALUE);
    let mut key = HKEY::default();
    // SAFETY: path is NUL-terminated UTF-16 and outlives the call; key receives a handle.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(path.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if status.is_err() {
        return Err(windows::core::Error::from_hresult(status.to_hresult()));
    }
    let result = if enabled {
        let value: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = value.len() * std::mem::size_of::<u16>();
        // SAFETY: key is open, name/value are valid UTF-16 buffers, and byte count matches.
        let status = unsafe {
            RegSetValueExW(
                key,
                windows::core::PCWSTR(name.as_ptr()),
                Some(0),
                REG_SZ,
                Some(std::slice::from_raw_parts(value.as_ptr() as *const u8, bytes)),
            )
        };
        if status.is_err() {
            Err(windows::core::Error::from_hresult(status.to_hresult()))
        } else {
            Ok(())
        }
    } else {
        // SAFETY: key is open and name is NUL-terminated.
        let status = unsafe { RegDeleteValueW(key, windows::core::PCWSTR(name.as_ptr())) };
        // Missing value is already the desired state.
        if status.is_err() && status != ERROR_FILE_NOT_FOUND {
            Err(windows::core::Error::from_hresult(status.to_hresult()))
        } else {
            Ok(())
        }
    };
    // SAFETY: key was opened by RegCreateKeyExW.
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

/// Show without activating: the target app keeps the caret.
pub fn show_without_activating(raw: isize) {
    // SAFETY: valid HWND from the caller.
    unsafe {
        let _ = ShowWindow(as_hwnd(raw), SW_SHOWNOACTIVATE);
    }
}

/// Returns true if `hwnd` is still a valid top-level/window handle.
pub fn is_valid_hwnd(raw: isize) -> bool {
    if raw == 0 {
        return false;
    }
    // SAFETY: IsWindow is safe to call with arbitrary HWND values.
    unsafe { IsWindow(Some(as_hwnd(raw))).as_bool() }
}

/// Returns true if the window is currently minimized/iconic.
pub fn is_minimized_hwnd(raw: isize) -> bool {
    if raw == 0 {
        return false;
    }
    // SAFETY: IsIconic is safe with arbitrary HWND; caller still should validate, but
    // we also guard null above.
    unsafe { IsIconic(as_hwnd(raw)).as_bool() }
}

/// Deliberate focus change: used only when the user clicks into the search field.
///
/// Hardens against closed/minimized/elevated/UAC rejections by validating the target and
/// falling back without blocking.
pub fn activate(raw: isize) {
    if !is_valid_hwnd(raw) {
        tracing::debug!(hwnd = raw, "activate skipped: target window is no longer valid");
        return;
    }
    if is_minimized_hwnd(raw) {
        tracing::debug!(hwnd = raw, "activate: target is minimized; attempting SetForegroundWindow anyway");
        // still try; Windows may restore in some cases, but don't hang
    }
    let h = as_hwnd(raw);
    // SAFETY: validated HWND; SetForegroundWindow may fail due to foreground lock rules
    // (including cross-integrity elevation) and returns false on failure.
    let ok = unsafe { SetForegroundWindow(h).as_bool() };
    if !ok {
        tracing::debug!(hwnd = raw, "activate: SetForegroundWindow rejected (likely foreground lock/elevation); continuing without blocking");
    }
}

/// End the run the way Windows intends: WM_CLOSE to our own window, which winit turns into
/// `CloseRequested` and eframe turns into returning from `run_native`.
///
/// `egui::ViewportCommand::Close` does not do this for the root viewport in eframe 0.37 - it
/// records an event inside egui and leaves the window alive. Measured, not guessed: a tray
/// Quit built on that command appeared to do nothing at all.
pub fn request_close(raw: isize) {
    // SAFETY: valid HWND supplied by the caller; WM_CLOSE ignores both extra parameters.
    unsafe {
        let _ = PostMessageW(Some(as_hwnd(raw)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}



/// Best-effort: if a trigger modifier is physically held, synthesize a key-up for it before
/// sending the target chord. This reduces modifier bleed (e.g. holding Ctrl+Shift to summon
/// then pressing Enter on Ctrl+N must not become Ctrl+Shift+N).
fn release_physically_held_trigger_modifiers(before: &[Key]) {
    // Only consider common trigger modifiers.
    let candidates: &[(u32, Key)] = &[
        (0x11, Key::Ctrl),   // VK_CONTROL
        (0x12, Key::Alt),    // VK_MENU
        (0x10, Key::Shift),  // VK_SHIFT
        (0x5B, Key::Win),    // VK_LWIN
        (0x5C, Key::Win),    // VK_RWIN (treat as Win)
    ];
    for (vk, keyk) in candidates {
        // Don't release if the chord itself already includes this modifier key.
        if before.iter().any(|kk| kk.vk() == keyk.vk()) {
            continue;
        }
        // GetAsyncKeyState: high bit set => currently down.
        // SAFETY: GetAsyncKeyState has no preconditions for virtual-key codes.
        let down = unsafe { GetAsyncKeyState(*vk as i32) } & (1i16 << 15) != 0;
        if down {
            let up_evt = key_event(*keyk, true);
            let sent = unsafe { SendInput(&[up_evt], size_of::<INPUT>() as i32) };
            if sent != 1 {
                tracing::debug!(vk = *vk, "modifier release SendInput dropped event");
            }
        }
    }
}

/// Fire a chord into whatever currently holds focus.
pub fn send_combo(combo: &Combo) {
    let keys = &combo.0;
    // Reduce modifier bleed: release any physically held trigger modifiers not part of the chord.
    release_physically_held_trigger_modifiers(keys);
    let mut inputs: Vec<INPUT> = Vec::with_capacity(keys.len() * 2);
    for k in keys {
        inputs.push(key_event(*k, false));
    }
    for k in keys.iter().rev() {
        inputs.push(key_event(*k, true));
    }
    // SAFETY: `inputs` outlives the call, its length is exact, and cbSize matches the
    // INPUT layout this build was compiled against.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        tracing::warn!(expected = inputs.len(), sent, "SendInput dropped events");
    }
}

fn key_event(key: Key, up: bool) -> INPUT {
    let vk = key.vk();
    // SAFETY: MapVirtualKeyW is a pure lookup for any VK value; an unmapped key yields 0,
    // which the OS resolves itself from the VK on the way down.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

// ---------------------------------------------------------------------------
// the keyboard hook
// ---------------------------------------------------------------------------

/// What the hook decides. Rare by design: one event per hold, not per keystroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    Show { target: isize, via: Summon },
    Hide,
}

/// Which of the two trigger modes summoned the sheet, because they end differently.
///
/// Evidence: the target's own `KeyboardShortcut` setting carries both at once - a long-press
/// key with a delay, and a chord that fires instantly (`StaticShortcutKeys: [91, 18]`, i.e.
/// Win+Alt). A hold hides when the key comes up; a chord press has no "comes up" to wait for,
/// so it stays until the user leaves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Summon {
    /// The trigger key was held past the threshold. Released ends the session.
    Hold,
    /// The summon chord completed. No key release ends it.
    Chord,
}

/// The closure the UI hands over: "wake the event loop". Named, because the slot it lives in
/// is hard enough to read with the trait object spelled out inline.
type WakeFn = Box<dyn Fn() + Send + Sync>;

/// A thread-safe "come back and run a frame" for the UI thread.
///
/// The hook and the tray threads are spawned before `eframe::run_native` exists - the first
/// trigger press has to work while the window is still being built - so they cannot hold an
/// `egui::Context`. They hold this instead: an empty slot the first UI frame fills, and a
/// no-op until it is filled. Waking from another thread is what `Context::request_repaint`
/// is for, and eframe forwards it to winit's `EventLoopProxy`; that is the piece that lets
/// an open panel stop repainting to find out whether something happened (BUG-007).
#[derive(Clone, Default)]
pub struct UiWake {
    wake: Arc<Mutex<Option<WakeFn>>>,
}

impl UiWake {
    /// Install the real wake. Idempotent, because the UI calls it every frame and only the
    /// first call has anything to do.
    pub fn attach(&self, wake: impl Fn() + Send + Sync + 'static) {
        let mut slot = self.slot();
        if slot.is_none() {
            *slot = Some(Box::new(wake));
        }
    }

    /// Ask for a frame. Does nothing before the first frame has run, which is the window
    /// where the UI is busy painting frames anyway.
    pub fn wake(&self) {
        let slot = self.slot();
        if let Some(wake) = slot.as_ref() {
            wake();
        }
    }

    /// Poison here means some other thread panicked while holding the slot, not that the wake
    /// is broken - and losing the wake would leave the overlay deaf to the only events it
    /// cannot poll for any more.
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<WakeFn>> {
        self.wake.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// What the hook thread's own message loop listens for. `WM_APP + 2` because the tray thread
/// already claimed `WM_APP + 1` on its queue, and the two are separate queues anyway.
const WM_WAKE_UI: u32 = WM_APP + 2;

/// Hand the wake to this thread's message loop instead of calling the UI from a callback.
///
/// The keyboard callback in particular has no business taking a lock: a low-level hook that
/// outruns LowLevelHooksTimeout is silently uninstalled by Windows, and `egui::Context`
/// is lock-backed. A post to one's own queue is neither, so the callback stays cheap and the
/// loop - which has no deadline - does the wake.
fn wake_our_message_loop() {
    // SAFETY: posting to the current thread's own queue from a callback running on it.
    // The result is ignored on purpose: a full queue already holds an identical wake, and
    // one of them is enough.
    unsafe {
        let _ = PostThreadMessageW(GetCurrentThreadId(), WM_WAKE_UI, WPARAM(0), LPARAM(0));
    }
}

/// What the hook is told to watch for. Plain numbers and flags, so this layer never has to
/// know that a settings file exists.
#[derive(Debug, Clone)]
pub struct HookConfig {
    /// The keys a hold is measured on, canonical order. One key (`Ctrl`) is the stock answer
    /// and a set (`Ctrl+Shift`, or any key the settings file can name) is a legal one.
    /// Empty means the long-press mode is off.
    pub trigger: Vec<u32>,
    /// How long they all have to be held.
    pub hold: Duration,
    /// The instant summon chord. Empty means the instant mode is off.
    pub chord: Vec<u32>,
}

/// How many keys either watched set can hold. The observed configurations top out at three
/// (Win+Alt+`), and a four-key shortcut is the longest chord worth pressing with one hand;
/// a fixed array is what lets the hook proc stay allocation-free.
const MAX_KEYS: usize = 4;

/// State the proc and the 50 ms timer share. Both run on the hook thread, so a
/// thread-local is enough and no lock is needed anywhere on the input path.
struct HoldState {
    /// The keys a hold is measured on, and which of them are down right now.
    trigger: [u32; MAX_KEYS],
    trigger_len: usize,
    trigger_down: [bool; MAX_KEYS],
    /// The summon chord, and which of its keys are down right now.
    chord: [u32; MAX_KEYS],
    chord_len: usize,
    chord_down: [bool; MAX_KEYS],
    /// How long the hold set has to be complete before it counts as a lookup.
    hold: Duration,
    armed: bool,
    held: bool,
    shown: bool,
    since: Instant,
    sink: Sender<HookEvent>,
}

/// Copy a watched set into one of the hook's fixed arrays, saying so out loud when it had to
/// cut one short. Losing the fifth key of a chord the user wrote is better than losing the
/// trigger mode, and a silent truncation is the one thing neither of them deserves.
fn watched(keys: Vec<u32>, what: &str) -> ([u32; MAX_KEYS], usize) {
    let mut buf = [0u32; MAX_KEYS];
    let len = keys.len().min(MAX_KEYS);
    buf[..len].copy_from_slice(&keys[..len]);
    if keys.len() > len {
        tracing::warn!(
            keys = ?keys,
            watched = len,
            "{} is longer than the hook can watch; the extra keys are ignored",
            what
        );
    }
    (buf, len)
}

impl HoldState {
    fn new(cfg: HookConfig, sink: Sender<HookEvent>) -> Self {
        let (trigger, trigger_len) = watched(cfg.trigger, "hold trigger");
        let (chord, chord_len) = watched(cfg.chord, "summon chord");
        Self {
            trigger,
            trigger_len,
            trigger_down: [false; MAX_KEYS],
            chord,
            chord_len,
            chord_down: [false; MAX_KEYS],
            hold: cfg.hold,
            armed: false,
            held: false,
            shown: false,
            since: Instant::now(),
            sink,
        }
    }

    fn chord_complete(&self) -> bool {
        (0..self.chord_len).all(|i| self.chord_down[i])
    }

    /// True once every key of the hold set is down. For the stock single-key trigger this is
    /// the same question the first build asked; for `"ctrl+shift"` it is the new one. An empty
    /// set is never complete, because an empty set is the mode being off.
    fn hold_complete(&self) -> bool {
        self.trigger_len > 0 && (0..self.trigger_len).all(|i| self.trigger_down[i])
    }
}

thread_local! {
    static STATE: RefCell<Option<HoldState>> = const { RefCell::new(None) };
}

/// Runs on the hook thread. Does one thing: poke the state machine. Never allocates,
/// never locks, never touches the UI. A low-level hook that outruns
/// LowLevelHooksTimeout (300 ms by default) is silently uninstalled by Windows, which
/// would look like "it stopped working after a while" in the field.
unsafe extern "system" fn proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: when code is HC_ACTION the system guarantees lparam points at a valid
        // KBDLLHOOKSTRUCT for the duration of the callback.
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        // Our own SendInput arrives here too. Without this filter, firing Ctrl+C would
        // re-arm the hook and pop the overlay over the result.
        let injected = info.flags.0 & LLMHF_INJECTED != 0;
        if !injected {
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    let down = wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN;
                    let up = wparam.0 as u32 == WM_KEYUP || wparam.0 as u32 == WM_SYSKEYUP;
                    if down || up {
                        // Decide, then deliver. Two calls rather than one nested expression,
                        // because the split is the whole testability argument: `evaluate` is the
                        // rule set, `deliver` is the part that needs a real desktop.
                        // The side of the keyboard a modifier came from is not a fact the
                        // settings can express, so it is dropped here rather than in the rules.
                        let request = evaluate(st, generic_vk(info.vkCode), down);
                        deliver(st, request);
                        if request != Request::None {
                            // The UI used to find this out by repainting 55 times a second.
                            // It now asks to be told, so say it here - without a lock, and
                            // without touching anything the timeout budget is meant to protect.
                            wake_our_message_loop();
                        }
                    }
                }
            });
        }
    }
    // SAFETY: forwarding per the documented contract; the None hook handle means "call the
    // next hook in the chain", which is legal for this hook type.
    CallNextHookEx(None, code, wparam, lparam)
}

/// The virtual-key code a watched key is written as, whatever side of the keyboard it came
/// from.
///
/// `Key::vk` names the generic code (`VK_CONTROL`), which is what `SendInput` wants and what a
/// settings file means by `"ctrl"`. A low-level hook reports the *specific* code for a left or
/// right modifier (`VK_LCONTROL`, `VK_RMENU`), so without this the right-hand Ctrl, Alt and
/// Shift - and the right-hand Windows key - were invisible to both trigger modes. Every other
/// key arrives already matching what a user would type.
pub fn generic_vk(vk: u32) -> u32 {
    match vk {
        0xA0 | 0xA1 => 0x10, // VK_LSHIFT, VK_RSHIFT -> VK_SHIFT
        0xA2 | 0xA3 => 0x11, // VK_LCONTROL, VK_RCONTROL -> VK_CONTROL
        0xA4 | 0xA5 => 0x12, // VK_LMENU, VK_RMENU -> VK_MENU
        0x5C => 0x5B,        // VK_RWIN -> VK_LWIN
        other => other,
    }
}

/// One transition of the trigger state machine, with the clock and the foreground window
/// kept out of it: this is the half the tests drive.
///
/// Two modes run through the same key stream, which is why the order here matters:
///
/// 1. A completed summon chord wins immediately, even mid-hold. Win+Alt is a chord that can
///    contain the long-press key (Ctrl is the stock trigger *and* the stock chord), and a
///    summon the hold logic swallowed would look like a hotkey that does not work.
/// 2. The hold set arms or ends a hold. Every key in it has to be down; one of them coming up
///    is the user letting go.
/// 3. Anything else that goes down while a hold is armed cancels it.
fn evaluate(st: &mut HoldState, vk: u32, down: bool) -> Request {
    let chord_index = (0..st.chord_len).find(|i| st.chord[*i] == vk);
    // Only the transition into down can complete a chord: a held key autorepeats, and a
    // repeat that re-summoned the sheet would fight the user's own keystrokes.
    let was_down = chord_index.map(|i| st.chord_down[i]).unwrap_or(false);
    if let Some(i) = chord_index {
        st.chord_down[i] = down;
    }

    if down && !was_down && chord_index.is_some() && st.chord_len > 1 && st.chord_complete() {
        // The hold that may be running is not a lookup any more; this was a summon.
        st.armed = false;
        return Request::Show(Summon::Chord);
    }

    let trigger_index = (0..st.trigger_len).find(|i| st.trigger[*i] == vk);
    if let Some(i) = trigger_index {
        st.trigger_down[i] = down;
    }

    if trigger_index.is_some() {
        if down {
            // The clock starts when the *set* is complete, and a repeat of any key already
            // down is not a fresh hold. Half a two-key trigger is not a hold either.
            if !st.held && st.hold_complete() {
                st.held = true;
                st.armed = true;
                st.since = Instant::now();
            }
        } else {
            st.held = false;
            st.armed = false;
            if st.shown {
                st.shown = false;
                return Request::Hide;
            }
        }
        return Request::None;
    }
    if down && st.armed {
        // Any other key while the trigger is held is a real shortcut being typed, not a
        // lookup. Without this rule every Ctrl+C pops the overlay over the user's work.
        // The keys of the hold set are exempt above: they are the trigger, not an interruption.
        st.armed = false;
    }
    Request::None
}

/// What a key transition decided to do. Kept apart from the delivery because `Show` needs a
/// foreground window, which is the one thing a unit test cannot hand it. `Copy` because the
/// hook callback reads it twice: once to deliver, once to decide whether to wake the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    Show(Summon),
    Hide,
    None,
}

/// The half of the decision that talks to Windows and to the UI thread.
fn deliver(st: &mut HoldState, request: Request) {
    match request {
        Request::Show(via) => {
            if let Some(target) = foreground_window() {
                let _ = st.sink.send(HookEvent::Show { target: target.0, via });
            }
        }
        Request::Hide => {
            let _ = st.sink.send(HookEvent::Hide);
        }
        Request::None => {}
    }
}

/// Timer tick: the hook only fires on input, so a user holding the trigger key with no other
/// keystroke would never get the overlay without this. Returns whether it just summoned
/// one, which is the half the caller has to hand to the UI thread.
fn tick(st: &mut HoldState) -> bool {
    if !hold_elapsed(st, Instant::now()) {
        return false;
    }
    let Some(target) = foreground_window() else {
        return false;
    };
    st.shown = true;
    // Whether the UI actually got the event is what the caller needs to know: a closed channel
    // means there is nothing worth waking it for.
    st.sink
        .send(HookEvent::Show { target: target.0, via: Summon::Hold })
        .is_ok()
}

/// The timing rule on its own, with the clock handed in. `tick` is the half that talks to
/// Windows; this is the half that decides, and it is what the hold-threshold tests drive.
fn hold_elapsed(st: &HoldState, now: Instant) -> bool {
    st.armed
        && st.held
        && !st.shown
        && now.saturating_duration_since(st.since) >= st.hold
}

/// Spawn the hook thread. Returns the receiving end of its decision stream; the hook stays
/// installed until the thread exits.
///
/// `wake` is how this thread tells the UI that the stream has something in it. Without it the
/// open panel would have to keep repainting to look (BUG-007), and a hidden panel would be
/// stuck polling at 8 Hz forever for a press that may never come.
pub fn spawn_hook(cfg: HookConfig, wake: UiWake) -> std::sync::mpsc::Receiver<HookEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    let log_trigger = cfg.trigger.clone();
    let log_hold = cfg.hold.as_millis();
    let log_chord = cfg.chord.clone();
    std::thread::Builder::new()
        .name("ss-hook".into())
        .spawn(move || {
            STATE.with(|s| *s.borrow_mut() = Some(HoldState::new(cfg, tx)));

            // SAFETY: a thread-local hook (hMod NULL, dwThreadId 0) is valid for
            // WH_KEYBOARD_LL and is removed by UnhookWindowsHookEx below. `proc` matches
            // the HOOKPROC signature.
            let hook = unsafe {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), None, 0)
            };
            let hook = match hook {
                Ok(h) if !h.0.is_null() => h,
                _ => {
                    tracing::error!(err = ?windows::core::Error::from_thread(),
                        "could not install the keyboard hook");
                    STATE.with(|s| *s.borrow_mut() = None);
                    return;
                }
            };
            tracing::info!(
                trigger = ?log_trigger,
                hold_ms = log_hold,
                chord = ?log_chord,
                "global keyboard hook installed"
            );

            // The keyboard hook says nothing about the *mouse*. A click into another window is
            // the other way a session ends - the sheet should not sit on top of somebody
            // else's work - and until now the open panel found that out by asking every frame.
            // This is the same question with an event under it. Out-of-context means the
            // callback is delivered through our own message loop: nothing is injected into
            // another process, and there is no timeout budget to protect here.
            //
            // SAFETY: `foreground_proc` matches WINEVENTPROC, and a NULL module with
            // idProcess = idThread = 0 watches every process on this desktop.
            let watch = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(foreground_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if watch.0.is_null() {
                // Losing this costs one behaviour - the click-away dismissal - not the app.
                tracing::warn!(err = ?windows::core::Error::from_thread(),
                    "could not watch for foreground changes; the sheet will not hide when you click elsewhere");
            } else {
                tracing::debug!("foreground-change watch installed");
            }

            // A thread timer, because GetMessageW would otherwise sleep straight through
            // the hold threshold.
            const TIMER_ID: usize = 0x5501;
            // SAFETY: hwnd NULL makes this a thread timer delivered to this thread's queue.
            unsafe { SetTimer(None, TIMER_ID, 50, None) };

            let mut msg = MSG::default();
            loop {
                // SAFETY: msg is a valid, writable MSG and hWnd NULL means "this thread's
                // messages", which is what a thread timer and hook traffic use.
                let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                if ret.0 <= 0 || msg.message == WM_QUIT {
                    break;
                }
                if msg.message == WM_WAKE_UI {
                    // Something arrived that the UI thread owns: a hook decision, or the
                    // foreground moving elsewhere. This thread only says "come back"; reading
                    // the channel stays the UI's job, because handling it mutates the window.
                    wake.wake();
                    continue;
                }
                if msg.message == WM_TIMER {
                    // The hold threshold can pass with no keystroke at all, and the hook
                    // only fires on input - this timer is what makes a bare hold work.
                    let summoned = STATE.with(|s| {
                        s.borrow_mut()
                            .as_mut()
                            .map(tick)
                            .unwrap_or(false)
                    });
                    if summoned {
                        // Runs here rather than in the callback: a timer message is an ordinary
                        // part of this loop, with no LowLevelHooksTimeout behind it.
                        wake.wake();
                    }
                    continue;
                }
                // SAFETY: msg came from GetMessageW.
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            // SAFETY: hook and watch are the handles returned by the two installs above.
            unsafe {
                let _ = KillTimer(None, TIMER_ID);
                let _ = UnhookWindowsHookEx(hook);
                if !watch.0.is_null() {
                    let _ = UnhookWinEvent(watch);
                }
            }
            STATE.with(|s| *s.borrow_mut() = None);
        })
        .expect("spawn hook thread");
    rx
}

/// Foreground-change callback. Says one thing, cheaply, and hands the work to the loop: the
/// UI is the only place that can decide what a foreground change *means* for an open sheet.
unsafe extern "system" fn foreground_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        wake_our_message_loop();
    }
}

// ---------------------------------------------------------------------------
// the tray icon
// ---------------------------------------------------------------------------

/// What the user picks in the tray menu. The overlay itself needs nothing from the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Quit,
}

/// The icon callback message. `WM_APP` is the range Windows reserves for an app's own use.
const WM_TRAYICON: u32 = WM_APP + 1;
/// The only menu item there is, for now: the product has no settings window yet.
const IDM_QUIT: usize = 0x0a01;
/// Shell_NotifyIconW keys icons by (hWnd, uID); we have one icon.
const TRAY_UID: u32 = 1;

thread_local! {
    static TRAY_SINK: RefCell<Option<Sender<TrayEvent>>> = const { RefCell::new(None) };
    /// And the way to tell the UI thread that the sink has something in it. Without this the
    /// open panel would have to keep repainting to notice a tray click - the one menu item
    /// there is, and the only exit a windowless resident app has (BUG-007).
    static TRAY_WAKE: RefCell<Option<UiWake>> = const { RefCell::new(None) };
}

/// UTF-16 with the terminator, for the handful of strings the shell APIs want.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Copy `s` into a fixed UTF-16 buffer, truncating rather than overflowing it.
fn copy_into_wide(buf: &mut [u16], s: &str) {
    for (slot, unit) in buf.iter_mut().zip(s.encode_utf16()) {
        *slot = unit;
    }
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            // For an unversioned notify icon the shell reports the mouse message in lparam.
            let clicked = lparam.0 as u32;
            if clicked == WM_RBUTTONUP || clicked == WM_LBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            if wparam.0 & 0xFFFF == IDM_QUIT {
                TRAY_SINK.with(|s| {
                    if let Some(tx) = s.borrow().as_ref() {
                        let _ = tx.send(TrayEvent::Quit);
                    }
                });
                // Woken directly rather than through the queue, which this callback is allowed
                // to do: a tray window proc has no timeout budget behind it, and the worst the
                // egui lock can cost here is one frame's worth of waiting.
                TRAY_WAKE.with(|w| {
                    if let Some(wake) = w.borrow().as_ref() {
                        wake.wake();
                    }
                });
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// The menu is built per click rather than cached: it is two calls and the alternative is
/// stale state.
unsafe fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let label = wide("Quit shortcut-sheet");
    if AppendMenuW(menu, MF_STRING, IDM_QUIT, windows::core::PCWSTR(label.as_ptr())).is_err() {
        let _ = DestroyMenu(menu);
        return;
    }
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    // Without this the menu stays open after the click, because the shell only dismisses a
    // popup when its owner window loses activation.
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None);
    let _ = PostMessageW(Some(hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
}

/// Install the tray icon on its own thread with its own message loop, and return the
/// stream of choices. The icon is the app's only presence in the shell: the overlay window
/// is a tool window and never shows in the taskbar.
///
/// `hint` is the tooltip, and the caller owns its wording: it has to name the key the settings
/// chose, which is a question this layer is not allowed to answer.
pub fn spawn_tray(wake: UiWake, hint: String) -> std::sync::mpsc::Receiver<TrayEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("ss-tray".into())
        .spawn(move || {
            TRAY_SINK.with(|s| *s.borrow_mut() = Some(tx));
            TRAY_WAKE.with(|s| *s.borrow_mut() = Some(wake));

            // SAFETY: every call below works on handles created here or on static resources,
            // and the thread owns the window and the icon for its whole life.
            unsafe {
                let hmodule = match GetModuleHandleW(None) {
                    Ok(h) => h,
                    Err(e) => {
                        tracing::error!(err = ?e, "tray: no module handle");
                        return;
                    }
                };
                let hinstance = HINSTANCE(hmodule.0);
                // The system's generic application icon. shortcut-sheet has no logo of its
                // own yet, and inventing one here would pre-empt the branding step.
                let icon = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();

                let class_name = wide("shortcut-sheet-tray");
                let window_name = wide("shortcut-sheet-tray-window");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_CLASSDC,
                    lpfnWndProc: Some(tray_proc),
                    hInstance: hinstance,
                    hIcon: icon,
                    hIconSm: icon,
                    lpszClassName: windows::core::PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                if RegisterClassExW(&wc) == 0 {
                    tracing::error!(err = ?windows::core::Error::from_thread(), "tray: class registration failed");
                    return;
                }

                // A message-only window: it never paints, never appears, and still receives
                // the notify-icon callback.
                let Ok(hwnd) = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    windows::core::PCWSTR(class_name.as_ptr()),
                    windows::core::PCWSTR(window_name.as_ptr()),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    Some(hinstance),
                    None,
                ) else {
                    tracing::error!(err = ?windows::core::Error::from_thread(), "tray: window creation failed");
                    return;
                };

                let mut nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: TRAY_UID,
                    uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
                    uCallbackMessage: WM_TRAYICON,
                    hIcon: icon,
                    ..Default::default()
                };
                copy_into_wide(&mut nid.szTip, &hint);

                // explorer.exe can refuse NIM_ADD in the moment right after it starts, which
                // is exactly when a run-on-startup launch happens. A few tries covers it.
                let mut added = false;
                for attempt in 0..5 {
                    if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                        added = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(200 * (attempt + 1)));
                }
                if !added {
                    tracing::warn!("tray icon could not be installed; the app still runs");
                } else {
                    tracing::info!("tray icon installed");
                }

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                if added {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                }
                let _ = DestroyWindow(hwnd);
            }
        })
        .expect("spawn tray thread");
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Receiver;

    #[test]
    fn the_startup_command_quotes_a_path_with_spaces() {
        let cmd = startup_command(std::path::Path::new(
            r"C:\Program Files\Shortcut Sheet\shortcut-sheet.exe",
        ));
        assert_eq!(cmd, r#""C:\Program Files\Shortcut Sheet\shortcut-sheet.exe""#);
    }

    #[test]
    fn the_startup_command_is_exactly_one_quoted_argument() {
        let cmd = startup_command(std::path::Path::new(r"C:\tools\shortcut-sheet.exe"));
        assert!(cmd.starts_with('"') && cmd.ends_with('"'), "got {cmd}");
        assert_eq!(cmd.matches('"').count(), 2, "no stray quotes: {cmd}");
    }

    #[test]
    fn hwnd_validation_helpers_reject_null_and_invalid_handles() {
        assert!(!is_valid_hwnd(0));
        assert!(!is_minimized_hwnd(0));
        // Arbitrary non-null value is unlikely to be a valid window handle.
        assert!(!is_valid_hwnd(12345));
    }

    #[test]
    fn clamp_respects_taskbar_work_area() {
        // 1920x1080 monitor with a 40 px taskbar: rcWork ends at y = 1040.
        let (x, y) = clamp_to_work_area(1500, 800, 800, 600, 0, 0, 1920, 1040);
        assert_eq!((x, y), (1120, 440));
        assert!(x + 800 <= 1920);
        assert!(y + 600 <= 1040);
        assert_eq!(clamp_to_work_area(100, 100, 800, 600, 0, 0, 1920, 1040), (100, 100));
    }

    #[test]
    fn clamp_handles_negative_secondary_monitor_coordinates() {
        assert_eq!(
            clamp_to_work_area(-2100, -40, 800, 600, -1920, 0, 0, 1040),
            (-1920, 0)
        );
        assert_eq!(
            clamp_to_work_area(-300, 900, 800, 600, -1920, 0, 0, 1040),
            (-800, 440)
        );
    }

    #[test]
    fn clamp_anchors_oversized_panels_without_panicking() {
        assert_eq!(
            clamp_to_work_area(100, 100, 2000, 1200, 0, 0, 1280, 720),
            (0, 0)
        );
        assert_eq!(
            clamp_to_work_area(100, 100, 2000, 1200, -1280, -200, 0, 520),
            (-1280, -200)
        );
    }

    #[test]
    fn generic_vk_normalizes_left_right_modifiers() {
        assert_eq!(generic_vk(0xA2), 0x11); // LCTRL -> CTRL
        assert_eq!(generic_vk(0xA3), 0x11); // RCTRL -> CTRL
        assert_eq!(generic_vk(0xA4), 0x12); // LALT -> ALT
        assert_eq!(generic_vk(0xA5), 0x12); // RALT -> ALT
        assert_eq!(generic_vk(0xA0), 0x10); // LSHIFT -> SHIFT
        assert_eq!(generic_vk(0xA1), 0x10); // RSHIFT -> SHIFT
        assert_eq!(generic_vk(0x5C), 0x5B); // RWIN -> LWIN
        assert_eq!(generic_vk(0x41), 0x41); // 'A' unchanged
    }

    #[test]
    fn key_event_builds_expected_vk_and_flags() {
        let down = key_event(Key::Ctrl, false);
        unsafe {
            assert_eq!(down.r#type, INPUT_KEYBOARD);
            assert_eq!(down.Anonymous.ki.wVk.0, Key::Ctrl.vk());
            assert!(down.Anonymous.ki.dwFlags.0 == 0);
        }
        let up = key_event(Key::Ctrl, true);
        unsafe {
            assert_eq!(up.r#type, INPUT_KEYBOARD);
            assert_eq!(up.Anonymous.ki.wVk.0, Key::Ctrl.vk());
            assert!(up.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP));
        }
    }

    const CTRL: u32 = 0x11;
    const ALT: u32 = 0x12;
    const WIN: u32 = 0x5B;
    const C: u32 = 0x43;
    const SHIFT: u32 = 0x10;
    const F13: u32 = 0x7C;

    /// The hold machine driven by hand. No hook is installed and no window is touched -
    /// `evaluate` and `hold_elapsed` are pure, which is the whole point of splitting them
    /// out of `proc`, `tick` and `deliver`.
    fn build(cfg: HookConfig) -> (HoldState, Receiver<HookEvent>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (HoldState::new(cfg, tx), rx)
    }

    fn machine(hold_ms: u64) -> (HoldState, Receiver<HookEvent>) {
        hold(hold_ms, &[CTRL])
    }

    /// A hold measured on keys the settings named, with no instant chord configured.
    fn hold(hold_ms: u64, trigger: &[u32]) -> (HoldState, Receiver<HookEvent>) {
        build(HookConfig {
            trigger: trigger.to_vec(),
            hold: Duration::from_millis(hold_ms),
            chord: Vec::new(),
        })
    }

    /// Both modes on, which is what the target's setting allows and what the recorded user
    /// eventually had: a hold that can also be interrupted by a chord.
    fn with_chord(hold_ms: u64, chord: &[u32]) -> (HoldState, Receiver<HookEvent>) {
        build(HookConfig {
            trigger: vec![CTRL],
            hold: Duration::from_millis(hold_ms),
            chord: chord.to_vec(),
        })
    }

    /// Instant only - the configuration the recording ends in: `LongPressShortcutEnabled:
    /// false`, `StaticShortcutEnabled: true`, `StaticShortcutKeys: [91, 18]`. The hold mode
    /// being off reaches the hook as an empty key set, which is what `Settings::trigger_keys`
    /// returns for it.
    fn chord_only(chord: &[u32]) -> (HoldState, Receiver<HookEvent>) {
        build(HookConfig {
            trigger: Vec::new(),
            hold: Duration::from_millis(1500),
            chord: chord.to_vec(),
        })
    }

    /// One key going down, as `proc` hands it to the machine.
    fn press(st: &mut HoldState, vk: u32) -> Request {
        evaluate(st, vk, true)
    }

    /// ...and coming up.
    fn release(st: &mut HoldState, vk: u32) -> Request {
        evaluate(st, vk, false)
    }

    /// The timing rule at an offset from the moment the key went down.
    fn ready_at(st: &HoldState, ms: u64) -> bool {
        hold_elapsed(st, st.since + Duration::from_millis(ms))
    }

    fn fired(rx: &Receiver<HookEvent>) -> Vec<HookEvent> {
        rx.try_iter().collect()
    }

    #[test]
    fn a_bare_hold_shows_exactly_at_the_threshold() {
        let (mut st, rx) = machine(900);
        assert_eq!(press(&mut st, CTRL), Request::None);
        assert!(!ready_at(&st, 0), "no popup the instant the key goes down");
        assert!(!ready_at(&st, 899), "and none a millisecond before the threshold");
        assert!(ready_at(&st, 900), "the overlay appears once the hold is long enough");
        assert!(fired(&rx).is_empty(), "showing is the timer's job, not the keypress's");
    }

    #[test]
    fn a_tap_never_shows() {
        // The common case: Ctrl pressed and released on the way to Ctrl+C. F01's edge case
        // "key released before the threshold" - the answer must be no overlay at all.
        let (mut st, rx) = machine(900);
        press(&mut st, CTRL);
        assert_eq!(release(&mut st, CTRL), Request::None, "nothing was shown, so nothing to hide");
        assert!(!ready_at(&st, 5000), "a released hold cannot come back later");
        assert!(fired(&rx).is_empty(), "nothing to hide, so no Hide either");
    }

    #[test]
    fn typing_a_real_shortcut_while_held_disarms_the_hold() {
        // Without this rule every Ctrl+C the user types would pop the sheet over the result.
        let (mut st, rx) = machine(900);
        press(&mut st, CTRL);
        press(&mut st, C);
        assert!(!ready_at(&st, 3000), "an interrupted hold is not a lookup");
        assert_eq!(release(&mut st, CTRL), Request::None);
        assert!(fired(&rx).is_empty());
    }

    #[test]
    fn an_unwatched_key_still_interrupts_a_hold() {
        // The summon chord being off must not turn Win into a key the hold ignores.
        let (mut st, _rx) = machine(900);
        press(&mut st, CTRL);
        assert_eq!(press(&mut st, WIN), Request::None, "no chord is configured, so no summon");
        assert!(!ready_at(&st, 3000), "but it is still an interruption");
    }

    #[test]
    fn key_autorepeat_does_not_re_arm_an_interrupted_hold() {
        // Holding Ctrl+C keeps repeating both VK_KEYDOWNs. The repeat of Ctrl must not
        // restart the timer, or the sheet appears on top of the copy the user just made.
        let (mut st, _rx) = machine(900);
        press(&mut st, CTRL);
        press(&mut st, C);
        press(&mut st, CTRL);
        assert!(!ready_at(&st, 3000));
    }

    #[test]
    fn an_ongoing_hold_survives_key_repeats() {
        let (mut st, _rx) = machine(900);
        press(&mut st, CTRL);
        let since = st.since;
        press(&mut st, CTRL);
        assert_eq!(st.since, since, "a repeat must not reset the hold clock");
        assert!(ready_at(&st, 900));
    }

    #[test]
    fn releasing_after_a_show_hides_once() {
        let (mut st, rx) = machine(900);
        press(&mut st, CTRL);
        st.shown = true; // what `tick` does when it sends Show
        let decided = release(&mut st, CTRL);
        assert_eq!(decided, Request::Hide);
        deliver(&mut st, decided); // the half that also runs in `proc`
        assert_eq!(fired(&rx), vec![HookEvent::Hide]);
        // A stray repeat of the key-up must not send a second Hide. (`fired` drains the
        // queue, so the read above is what empties it.)
        assert_eq!(release(&mut st, CTRL), Request::None, "one hide per hold");
    }

    #[test]
    fn keys_without_the_trigger_do_nothing() {
        let (mut st, rx) = machine(900);
        press(&mut st, C);
        release(&mut st, C);
        assert!(!st.held && !st.armed && !st.shown);
        assert!(fired(&rx).is_empty());
    }

    // -- the instant trigger ---------------------------------------------------------------

    #[test]
    fn half_a_chord_summon_nothing_and_a_whole_chord_summons_at_once() {
        let (mut st, rx) = with_chord(900, &[WIN, ALT]);
        assert_eq!(
            press(&mut st, WIN),
            Request::None,
            "the first key of a chord is not a summon"
        );
        assert_eq!(press(&mut st, ALT), Request::Show(Summon::Chord), "no hold, no delay");
        assert!(fired(&rx).is_empty(), "deciding is not delivering; delivery needs a window");
    }

    #[test]
    fn letting_go_of_a_chord_does_not_hide_the_sheet() {
        // The difference between the two modes, and the reason they cannot share one flag:
        // a hold ends when the key comes up, a chord press has no "comes up" to wait for.
        // The recorded session shows the point - Win+Alt, then a search typed while both keys
        // are long released.
        let (mut st, _rx) = chord_only(&[WIN, ALT]);
        press(&mut st, WIN);
        assert_eq!(press(&mut st, ALT), Request::Show(Summon::Chord));
        assert_eq!(release(&mut st, WIN), Request::None);
        assert_eq!(release(&mut st, ALT), Request::None, "nothing here ends the session");
    }

    #[test]
    fn a_chord_can_be_summoned_again_after_being_let_go() {
        let (mut st, _rx) = chord_only(&[WIN, ALT]);
        press(&mut st, WIN);
        press(&mut st, ALT);
        release(&mut st, ALT);
        release(&mut st, WIN);
        assert_eq!(press(&mut st, WIN), Request::None);
        assert_eq!(press(&mut st, ALT), Request::Show(Summon::Chord), "the hook never latches");
    }

    #[test]
    fn a_repeated_chord_key_does_not_summon_twice() {
        // Autorepeat arrives as another key-down. Re-summoning on it would be harmless to the
        // UI and fatal to a session the user is typing into.
        let (mut st, _rx) = with_chord(900, &[WIN, ALT]);
        press(&mut st, WIN);
        assert_eq!(press(&mut st, ALT), Request::Show(Summon::Chord));
        assert_eq!(press(&mut st, ALT), Request::None, "only the transition into down counts");
        assert_eq!(press(&mut st, WIN), Request::None, "and the other key is already down");
    }

    #[test]
    fn a_chord_that_contains_the_trigger_key_wins_over_the_hold() {
        // Ctrl is the stock long-press key and the stock instant chord. Pressing Ctrl then
        // Alt has to summon, and must not leave a half-hold armed afterwards.
        let (mut st, _rx) = with_chord(900, &[CTRL, ALT]);
        press(&mut st, CTRL);
        assert!(st.armed, "the hold starts as always");
        assert_eq!(press(&mut st, ALT), Request::Show(Summon::Chord));
        assert!(!st.armed, "the gesture was a summon, not a lookup");
        assert!(!ready_at(&st, 60_000), "and there is no hold left to fire later");
    }

    #[test]
    fn switching_the_hold_mode_off_makes_the_trigger_key_an_ordinary_key() {
        let (mut st, _rx) = chord_only(&[WIN, ALT]);
        assert_eq!(press(&mut st, CTRL), Request::None);
        assert!(!st.held && !st.armed, "long-press is off in the settings");
        assert!(!ready_at(&st, 60_000), "so a bare hold never shows the sheet");
    }

    #[test]
    fn an_over_long_chord_is_truncated_rather_than_dropping_the_mode() {
        // The hook may not allocate, so the chord is a fixed array. Five keys is already a
        // chord nobody can hold; watch what fits and say so in the log.
        let (mut st, _rx) = chord_only(&[0x01, 0x02, 0x03, 0x04, 0x05]);
        assert_eq!(st.chord_len, MAX_KEYS, "the hook watches four keys");
        for vk in [0x01u32, 0x02, 0x03] {
            assert_eq!(press(&mut st, vk), Request::None, "three of the four watched keys down");
        }
        assert_eq!(press(&mut st, 0x04), Request::Show(Summon::Chord), "the watched four complete");
        assert_eq!(press(&mut st, 0x05), Request::None, "the fifth key is not watched");
    }

    // -- a hold on any key ---------------------------------------------------------------

    #[test]
    fn a_hold_can_be_measured_on_a_key_that_is_not_a_modifier() {
        // The feature: `"trigger": "f13"` behaves exactly like `"trigger": "ctrl"` did, because
        // the machine never cared which key it was, only how long it stayed down.
        let (mut st, _rx) = hold(900, &[F13]);
        assert_eq!(press(&mut st, F13), Request::None);
        assert!(!ready_at(&st, 899), "not before the threshold");
        assert!(ready_at(&st, 900));
        assert_eq!(release(&mut st, F13), Request::None, "a tap before the delay shows nothing");
    }

    #[test]
    fn a_two_key_hold_arms_only_once_both_keys_are_down() {
        let (mut st, _rx) = hold(900, &[CTRL, SHIFT]);
        press(&mut st, CTRL);
        assert!(!st.armed && !st.held, "half a trigger is not a hold");
        assert!(!ready_at(&st, 60_000), "and it must not fire later either");
        press(&mut st, SHIFT);
        assert!(st.armed && st.held, "the set is complete");
        assert!(ready_at(&st, 900));
    }

    #[test]
    fn the_keys_of_a_hold_never_cancel_it() {
        // The rule that makes a multi-key trigger work: pressing the second key of a
        // `"ctrl+shift"` trigger is the gesture, not an interruption - while any other key is.
        let (mut st, _rx) = hold(900, &[CTRL, SHIFT]);
        press(&mut st, CTRL);
        press(&mut st, SHIFT);
        press(&mut st, CTRL);
        press(&mut st, SHIFT);
        assert!(st.armed, "and neither the repeats nor the order should disarm it");
        assert!(ready_at(&st, 900));
        press(&mut st, C);
        assert!(!ready_at(&st, 60_000), "a real shortcut typed on top of it is still a cancel");
    }

    #[test]
    fn letting_go_of_any_key_of_a_hold_ends_the_session() {
        let (mut st, rx) = hold(900, &[CTRL, SHIFT]);
        press(&mut st, CTRL);
        press(&mut st, SHIFT);
        st.shown = true;
        let decided = release(&mut st, SHIFT);
        assert_eq!(decided, Request::Hide);
        deliver(&mut st, decided); // the half that also runs in `proc`
        assert_eq!(fired(&rx), vec![HookEvent::Hide]);
        assert!(!st.held, "the other key is still down, but the gesture is over");
        assert_eq!(release(&mut st, CTRL), Request::None, "one hide per hold");
    }

    #[test]
    fn pressing_a_hold_set_again_starts_a_fresh_hold() {
        // Let go of one key and press it again while the other is held: that is a new gesture,
        // and the clock belongs to it. Not doing this is how a trigger fires behind the user.
        let (mut st, _rx) = hold(900, &[CTRL, SHIFT]);
        press(&mut st, CTRL);
        press(&mut st, SHIFT);
        let first = st.since;
        release(&mut st, SHIFT);
        assert!(!ready_at(&st, 60_000), "the hold that was broken must not fire later");
        press(&mut st, SHIFT);
        assert!(st.armed, "and the new one is a hold again");
        assert!(st.since >= first, "on its own clock, not the old one");
        assert!(!ready_at(&st, 0), "which has not run out yet");
    }

    #[test]
    fn a_two_key_hold_still_leaves_the_chord_in_charge() {
        // `"trigger": "ctrl+shift"` and `"instant_hotkey": "Ctrl+Shift+P"` can both be written,
        // and the instant one has to win the moment it completes, or the chord reads as dead.
        let (mut st, _rx) = build(HookConfig {
            trigger: vec![CTRL, SHIFT],
            hold: Duration::from_millis(900),
            chord: vec![CTRL, SHIFT, 0x50],
        });
        press(&mut st, CTRL);
        press(&mut st, SHIFT);
        assert!(st.armed, "the hold is running");
        assert_eq!(press(&mut st, 0x50), Request::Show(Summon::Chord));
        assert!(!st.armed, "that was a summon, not a lookup");
    }

    #[test]
    fn either_side_of_a_modifier_counts_as_the_same_key() {
        // The hook reports VK_LCONTROL/VK_RCONTROL, the settings say `"ctrl"`, and SendInput
        // wants VK_CONTROL. Normalising at the door is what makes a right-handed user's
        // trigger work at all.
        assert_eq!(generic_vk(0xA2), CTRL);
        assert_eq!(generic_vk(0xA3), CTRL);
        assert_eq!(generic_vk(0xA0), SHIFT);
        assert_eq!(generic_vk(0xA1), SHIFT);
        assert_eq!(generic_vk(0xA4), ALT);
        assert_eq!(generic_vk(0xA5), ALT);
        assert_eq!(generic_vk(0x5C), WIN);
        // Everything a user can name in a settings file already arrives as itself.
        for pass_through in [CTRL, SHIFT, ALT, WIN, C, F13, 0x14, 0x2C] {
            assert_eq!(generic_vk(pass_through), pass_through, "{pass_through:#x}");
        }
    }

    #[test]
    fn the_chord_is_released_in_the_order_windows_wants() {
        // Firing Ctrl+Shift+Z has to press modifiers first and let go in reverse, or the
        // target app sees Shift+Z with no Ctrl. Order is the whole contract of send_combo.
        let combo = Combo::parse("Shift+Ctrl+Z").unwrap();
        let vks: Vec<u16> = combo.0.iter().map(|k| k.vk()).collect();
        assert_eq!(vks, vec![0x11, 0x10, 0x5A], "modifiers first, canonical order");
    }

    /// The wake is the replacement for the open panel's repaint loop, so its two edges are
    /// worth pinning: it must be harmless before the UI exists, and it must not be replaceable.
    #[test]
    fn the_wake_fires_only_once_the_ui_has_attached() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let wake = UiWake::default();
        // The hook thread can decide to show a sheet before the first frame has ever run.
        // Dropping that wake is correct - the UI is painting frames at that point anyway -
        // but panicking on it would take the desktop's keyboard hook with it.
        wake.wake();

        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        wake.attach(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        wake.wake();
        wake.wake();

        // A second attach must not replace the first: the UI calls this on the frame after
        // the frame that bound it, and a replaced closure would be a leaked context at best.
        wake.attach(|| unreachable!("the first attach is the only one that counts"));
        wake.wake();

        assert_eq!(hits.load(Ordering::SeqCst), 3, "one wake before attach, three after");
    }

    #[test]
    fn a_wake_clone_reaches_the_same_slot_as_its_original() {
        // Both worker threads are handed clones of one wake. If cloning copied the slot, the
        // UI would bind one thread and never hear from the other.
        use std::sync::atomic::{AtomicUsize, Ordering};

        let wake = UiWake::default();
        let twin = wake.clone();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        wake.attach(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        twin.wake();
        assert_eq!(hits.load(Ordering::SeqCst), 1, "the clone woke the attached closure");
    }
}
