//! OS integration: start with the system, opening URLs/folders, dark mode, shortcut strings.

use std::path::Path;
use std::process::Command;
use std::str::FromStr;

use global_hotkey::hotkey::HotKey;

// ---------------------------------------------------------------------------------------
// Global shortcut strings

/// Default shortcut for this OS.
pub fn default_hotkey() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+Alt+N"
    } else {
        "Ctrl+Alt+N"
    }
}

/// The shortcut stored in settings, adapted to the OS (the core default is `Ctrl+Alt+N`).
pub fn effective_hotkey(stored: &str) -> String {
    let s = stored.trim();
    if s.is_empty() || (cfg!(target_os = "macos") && s == "Ctrl+Alt+N") {
        default_hotkey().to_string()
    } else {
        s.to_string()
    }
}

/// Parses `"Ctrl+Alt+N"` style strings. Requires Ctrl, Alt or Cmd plus one key.
pub fn parse_hotkey(s: &str) -> Result<HotKey, &'static str> {
    let parts: Vec<String> = s
        .split('+')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 2 {
        return Err("hotkey_need_modifier");
    }
    let mods = &parts[..parts.len() - 1];
    let has_main = mods.iter().any(|m| {
        matches!(
            m.to_ascii_lowercase().as_str(),
            "ctrl" | "control" | "alt" | "option" | "cmd" | "command" | "super" | "win"
        )
    });
    if !has_main {
        return Err("hotkey_need_modifier");
    }
    let norm: Vec<String> = parts
        .iter()
        .map(|p| match p.to_ascii_lowercase().as_str() {
            "win" => "super".to_string(),
            "option" => "alt".to_string(),
            _ => p.clone(),
        })
        .collect();
    HotKey::from_str(&norm.join("+")).map_err(|_| "hotkey_invalid")
}

/// Builds a display string from a captured key press, e.g. `Ctrl+Alt+N`.
/// `code` is a `KeyboardEvent.code` value (`KeyN`, `Digit1`, `Space`, `F5`...).
pub fn hotkey_from_parts(
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
    code: &str,
) -> Option<String> {
    if matches!(
        code,
        "ControlLeft"
            | "ControlRight"
            | "AltLeft"
            | "AltRight"
            | "ShiftLeft"
            | "ShiftRight"
            | "MetaLeft"
            | "MetaRight"
            | "OSLeft"
            | "OSRight"
            | ""
            | "Unidentified"
    ) {
        return None;
    }
    let key = code
        .strip_prefix("Key")
        .or_else(|| code.strip_prefix("Digit"))
        .unwrap_or(code);
    let mut out = Vec::new();
    if ctrl {
        out.push("Ctrl");
    }
    if meta {
        out.push(if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Win"
        });
    }
    if alt {
        out.push("Alt");
    }
    if shift {
        out.push("Shift");
    }
    out.push(key);
    Some(out.join("+"))
}

// ---------------------------------------------------------------------------------------
// Opening things

/// Opens a URL (http, obsidian://) with the default handler.
pub fn open_url(url: &str) {
    let res = if cfg!(target_os = "windows") {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        no_window(&mut c);
        c.spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = res {
        log::error!("opening {url}: {e}");
    }
}

/// Opens a document in the program the system has for it. Only known document types: a vault
/// can come from someone else, so anything that could run is shown in its folder instead.
pub fn open_document(path: &Path) {
    if crate::docs::DocKind::of_file(&path.to_string_lossy()).is_some() {
        open_url(&path.to_string_lossy());
    } else {
        reveal(path);
    }
}

/// Shows a file in the system file manager.
pub fn reveal(path: &Path) {
    let res = if cfg!(target_os = "windows") {
        let mut c = Command::new("explorer");
        c.arg(format!("/select,{}", path.display()));
        c.spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg("-R").arg(path).spawn()
    } else {
        Command::new("xdg-open")
            .arg(path.parent().unwrap_or(path))
            .spawn()
    };
    if let Err(e) = res {
        log::error!("revealing {}: {e}", path.display());
    }
}

#[cfg(windows)]
fn no_window(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn no_window(_: &mut Command) {}

/// Percent-encodes a URI component.
pub fn uri_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `obsidian://open?vault=<name>&file=<path>`.
pub fn obsidian_url(vault_name: &str, rel: &str) -> String {
    let file = rel.strip_suffix(".md").unwrap_or(rel);
    format!(
        "obsidian://open?vault={}&file={}",
        uri_encode(vault_name),
        uri_encode(file)
    )
}

// ---------------------------------------------------------------------------------------
// Window focus

/// Moves / shrinks the window at startup so that all of it is visible: a saved or default size
/// can be taller than the screen, leaving the toolbar under the taskbar.
pub fn fit_to_screen(w: &dioxus::desktop::tao::window::Window) {
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        if !w.is_maximized() && !w.is_minimized() {
            win::fit_to_work_area(w.hwnd() as _);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = w;
    }
}

/// Start and length of a window side that fits in `lo..hi`. The invisible resize border may
/// stick out (`slack`), as Windows itself does when snapping.
#[cfg_attr(not(windows), allow(dead_code))]
fn fit_span(start: i32, len: i32, lo: i32, hi: i32, slack: i32) -> (i32, i32) {
    let (lo, hi) = (lo - slack, hi + slack);
    let len = len.min(hi - lo);
    (start.clamp(lo, hi - len), len)
}

/// Brings the window in front of every other app and gives it the keyboard. Windows only
/// lets the foreground app do that, so (like the old Captura app) the input queue of the
/// current foreground window is attached briefly, and an Alt tap is sent as a last resort.
pub fn force_foreground(w: &dioxus::desktop::tao::window::Window) {
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        win::force_foreground(w.hwnd() as _);
    }
    #[cfg(not(windows))]
    {
        let _ = w;
    }
}

/// Whether the window is the OS foreground window.
pub fn is_foreground(w: &dioxus::desktop::tao::window::Window) -> bool {
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        win::is_foreground(w.hwnd() as _)
    }
    #[cfg(not(windows))]
    {
        w.is_focused()
    }
}

/// Lowers the priority of the calling thread (background warm-up work).
pub fn lower_thread_priority() {
    #[cfg(windows)]
    win::lower_thread_priority();
}

/// Asks the web view to give memory back while the window is hidden (`true`), or to work
/// normally (`false`).
pub fn webview_memory(low: bool) {
    #[cfg(windows)]
    {
        use dioxus::desktop::wry::{MemoryUsageLevel, WebViewExtWindows};
        let level = if low {
            MemoryUsageLevel::Low
        } else {
            MemoryUsageLevel::Normal
        };
        if let Err(e) = dioxus::desktop::window()
            .webview
            .set_memory_usage_level(level)
        {
            log::debug!("web view memory level: {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = low;
}

// ---------------------------------------------------------------------------------------
// Dark mode

/// Whether the OS uses a dark app theme right now (best effort).
pub fn system_prefers_dark() -> bool {
    #[cfg(windows)]
    {
        win::apps_use_dark()
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .to_ascii_lowercase()
                    .contains("dark")
            })
            .unwrap_or(false)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

// ---------------------------------------------------------------------------------------
// Start with the system

/// Enables or disables launching at login (hidden, in the tray).
pub fn set_autostart(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        win::set_run_key(on, &exe)
    }
    #[cfg(target_os = "macos")]
    {
        mac::set_launch_agent(on, &exe)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (on, exe);
        Err("unsupported".into())
    }
}

/// What to do at startup with the login entry that the user turned on.
#[derive(Debug, PartialEq, Eq)]
enum AutostartCheck {
    /// It starts this program (or another copy that still exists): nothing is written.
    Keep,
    /// It points to a program that is gone, because Notas moved: update it.
    Moved,
    /// Someone removed it (the user, Windows or an antivirus): respect that.
    Removed,
}

fn check_entry(entry: Option<&Path>, exe: &Path, exists: impl Fn(&Path) -> bool) -> AutostartCheck {
    match entry {
        None => AutostartCheck::Removed,
        Some(p) if p == exe || exists(p) => AutostartCheck::Keep,
        Some(_) => AutostartCheck::Moved,
    }
}

/// Checks the login entry at startup and returns whether Notas still starts with the system.
/// It only writes when Notas moved, and never puts back an entry that was removed: only the
/// switch in Settings creates it.
pub fn verify_autostart() -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let entry = win::run_key_exe()?;
    #[cfg(target_os = "macos")]
    let entry = mac::launch_agent_exe()?;
    #[cfg(not(any(windows, target_os = "macos")))]
    let entry: Option<std::path::PathBuf> = None;
    match check_entry(entry.as_deref(), &exe, Path::exists) {
        AutostartCheck::Keep => Ok(true),
        AutostartCheck::Moved => set_autostart(true).map(|()| true),
        AutostartCheck::Removed => Ok(false),
    }
}

/// Program in a Windows `Run` command (`"C:\…\notas.exe" --hidden`).
#[cfg(any(windows, test))]
fn exe_of_command(cmd: &str) -> &str {
    match cmd.trim().strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => cmd.trim().trim_end_matches("--hidden").trim_end(),
    }
}

/// Program in the LaunchAgent written by `set_launch_agent`.
#[cfg(any(target_os = "macos", test))]
fn exe_of_plist(plist: &str) -> Option<String> {
    let args = plist.split_once("<key>ProgramArguments</key>")?.1;
    let exe = args.split_once("<string>")?.1.split_once("</string>")?.0;
    Some(exe.replace("&lt;", "<").replace("&amp;", "&"))
}

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::Threading::{
        AttachThreadInput, GetCurrentThread, GetCurrentThreadId, SetThreadPriority,
        THREAD_PRIORITY_BELOW_NORMAL,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, SetFocus, KEYEVENTF_KEYUP, VK_MENU,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, SetForegroundWindow, SetWindowPos, ShowWindow,
        SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE, SW_SHOW,
    };

    pub fn fit_to_work_area(hwnd: HWND) {
        // SAFETY: plain Win32 calls on our own window handle with valid, sized out-params.
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetWindowRect(hwnd, &mut r) == 0 || GetMonitorInfoW(mon, &mut mi) == 0 {
                return;
            }
            let wa = mi.rcWork;
            let slack = GetSystemMetrics(SM_CXPADDEDBORDER) + GetSystemMetrics(SM_CXSIZEFRAME);
            let (x, cx) = super::fit_span(r.left, r.right - r.left, wa.left, wa.right, slack);
            // The top has no invisible border.
            let (y, cy) = super::fit_span(r.top, r.bottom - r.top, wa.top, wa.bottom, 0);
            if (x, y, cx, cy) != (r.left, r.top, r.right - r.left, r.bottom - r.top) {
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(hwnd, std::ptr::null_mut(), x, y, cx, cy, flags);
            }
        }
    }

    pub fn is_foreground(hwnd: HWND) -> bool {
        // SAFETY: plain Win32 query.
        unsafe { GetForegroundWindow() == hwnd }
    }

    pub fn force_foreground(hwnd: HWND) {
        if hwnd.is_null() {
            return;
        }
        // SAFETY: Win32 calls on our own window handle; thread ids come from the OS and the
        // input queues are detached again before returning.
        unsafe {
            ShowWindow(
                hwnd,
                if IsIconic(hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            if GetForegroundWindow() == hwnd {
                return;
            }
            let fg = GetForegroundWindow();
            let me = GetCurrentThreadId();
            let other = if fg.is_null() {
                0
            } else {
                GetWindowThreadProcessId(fg, std::ptr::null_mut())
            };
            let attached = other != 0 && other != me && AttachThreadInput(me, other, 1) != 0;
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            if attached {
                AttachThreadInput(me, other, 0);
            }
            if GetForegroundWindow() != hwnd {
                // Last resort: an Alt tap makes Windows accept the foreground change.
                keybd_event(VK_MENU as u8, 0, 0, 0);
                keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
                SetForegroundWindow(hwnd);
                BringWindowToTop(hwnd);
            }
        }
    }

    pub fn lower_thread_priority() {
        // SAFETY: pseudo-handle of the calling thread.
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
        RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "Notas";

    /// The program that the `Run` entry starts; `None` when there is no entry.
    pub fn run_key_exe() -> Result<Option<PathBuf>, String> {
        let key = wide(RUN);
        let name = wide(VALUE);
        // A `Run` command has at most 260 characters; more room does no harm.
        let mut buf = [0u16; 2048];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: valid NUL-terminated names; `size` is the size of `buf` in bytes.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        match rc {
            ERROR_SUCCESS => {
                let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
                let cmd = String::from_utf16_lossy(&buf[..len]);
                Ok(Some(PathBuf::from(super::exe_of_command(&cmd))))
            }
            ERROR_FILE_NOT_FOUND => Ok(None),
            _ => Err(format!("registry error {rc}")),
        }
    }

    pub fn set_run_key(on: bool, exe: &Path) -> Result<(), String> {
        let key = wide(RUN);
        let name = wide(VALUE);
        let rc = if on {
            let cmd = wide(&format!("\"{}\" --hidden", exe.display()));
            // SAFETY: all pointers are valid NUL-terminated UTF-16 buffers for the call.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    cmd.as_ptr().cast(),
                    (cmd.len() * 2) as u32,
                )
            }
        } else {
            // SAFETY: as above.
            let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
            if rc == ERROR_FILE_NOT_FOUND {
                ERROR_SUCCESS // already off
            } else {
                rc
            }
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("registry error {rc}"))
        }
    }

    pub fn apps_use_dark() -> bool {
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("AppsUseLightTheme");
        let mut data: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: valid buffers; `data` is a DWORD-sized output.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut data as *mut u32).cast(),
                &mut size,
            )
        };
        rc == ERROR_SUCCESS && data == 0
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::{Path, PathBuf};

    fn plist_path() -> Result<PathBuf, String> {
        let home = dirs::home_dir().ok_or("no home")?;
        Ok(home.join("Library/LaunchAgents/app.notas.desktop.plist"))
    }

    /// The program that the LaunchAgent starts; `None` when there is no agent.
    pub fn launch_agent_exe() -> Result<Option<PathBuf>, String> {
        match std::fs::read_to_string(plist_path()?) {
            Ok(text) => super::exe_of_plist(&text)
                .map(|exe| Some(PathBuf::from(exe)))
                .ok_or_else(|| "unreadable LaunchAgent".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set_launch_agent(on: bool, exe: &Path) -> Result<(), String> {
        let plist = plist_path()?;
        if !on {
            if plist.exists() {
                std::fs::remove_file(&plist).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        if let Some(dir) = plist.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let exe = exe
            .display()
            .to_string()
            .replace('&', "&amp;")
            .replace('<', "&lt;");
        let body = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>app.notas.desktop</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>--hidden</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#
        );
        std::fs::write(&plist, body).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fits_the_screen() {
        // Fits already, sticks out below, taller than the screen, off to the left.
        assert_eq!(fit_span(10, 500, 0, 752, 0), (10, 500));
        assert_eq!(fit_span(100, 700, 0, 752, 0), (52, 700));
        assert_eq!(fit_span(20, 800, 0, 752, 0), (0, 752));
        assert_eq!(fit_span(-60, 900, 0, 1280, 8), (-8, 900));
    }

    #[test]
    fn login_entry_is_only_written_when_notas_moved() {
        let exe = Path::new("/apps/notas");
        let old = Path::new("/old/notas");
        assert_eq!(check_entry(Some(exe), exe, |_| true), AutostartCheck::Keep);
        // Another copy that still exists keeps its entry; one that is gone is updated.
        assert_eq!(check_entry(Some(old), exe, |_| true), AutostartCheck::Keep);
        assert_eq!(
            check_entry(Some(old), exe, |_| false),
            AutostartCheck::Moved
        );
        // Removed by the user or an antivirus: not put back.
        assert_eq!(check_entry(None, exe, |_| true), AutostartCheck::Removed);
    }

    #[test]
    fn login_entry_programs() {
        assert_eq!(
            exe_of_command(r#""C:\Mis apps\notas.exe" --hidden"#),
            r"C:\Mis apps\notas.exe"
        );
        assert_eq!(
            exe_of_command(r"C:\n\notas.exe --hidden"),
            r"C:\n\notas.exe"
        );
        let plist = "<key>Label</key><string>app</string><key>ProgramArguments</key>\
                     <array><string>/A &amp; B/notas</string><string>--hidden</string></array>";
        assert_eq!(exe_of_plist(plist).as_deref(), Some("/A & B/notas"));
        assert_eq!(exe_of_plist("<plist/>"), None);
    }

    #[test]
    fn hotkeys() {
        assert!(parse_hotkey("Ctrl+Alt+N").is_ok());
        assert!(parse_hotkey("Ctrl+Shift+Space").is_ok());
        assert_eq!(parse_hotkey("N").unwrap_err(), "hotkey_need_modifier");
        assert_eq!(parse_hotkey("Shift+N").unwrap_err(), "hotkey_need_modifier");
        assert_eq!(
            hotkey_from_parts(true, true, false, false, "KeyN").as_deref(),
            Some("Ctrl+Alt+N")
        );
        assert_eq!(
            hotkey_from_parts(true, false, false, false, "ControlLeft"),
            None
        );
        assert_eq!(
            obsidian_url("Mi bóveda", "a/b c.md"),
            "obsidian://open?vault=Mi%20b%C3%B3veda&file=a%2Fb%20c"
        );
    }
}
