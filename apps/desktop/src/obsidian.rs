//! Obsidian on this computer: installed? running? and opening / registering vaults.
//!
//! The vault list itself (`obsidian.json`) is handled by `notas_core::obsidian`. Obsidian keeps
//! that list in memory while it runs and writes it back later, and `obsidian://open?path=…`
//! does not open folders it does not know ("Vault not found"), so:
//! - Obsidian closed: the folder is added to `obsidian.json` and opened with
//!   `obsidian://open?vault=<id>` (Obsidian reads the file when it starts).
//! - Obsidian open: the entry is written anyway (kept if Obsidian does not rewrite the file
//!   before it quits) and "open" shows Obsidian's vault manager (`obsidian://choose-vault`),
//!   where *Open folder as vault* adds it for sure; the UI says so.
//!
//! `NOTAS_OBSIDIAN_INSTALLED=0|1` forces the "installed" answer (tests, screenshots).

use std::path::{Path, PathBuf};

use crate::system;

/// What Notas knows about Obsidian right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ObsidianApp {
    pub installed: bool,
    pub running: bool,
}

/// Installed + running (spawns nothing on Windows; a `pgrep` on macOS). Blocking, cheap.
pub fn detect() -> ObsidianApp {
    let installed = installed();
    ObsidianApp {
        installed,
        running: installed && running(),
    }
}

/// Obsidian is installed (the app, or at least its `obsidian://` handler).
pub fn installed() -> bool {
    match std::env::var("NOTAS_OBSIDIAN_INSTALLED").as_deref() {
        Ok("0") => return false,
        Ok("1") => return true,
        _ => {}
    }
    candidates().iter().any(|p| p.exists()) || has_uri_handler()
}

fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if cfg!(windows) {
        for (var, rel) in [
            ("LOCALAPPDATA", r"Programs\Obsidian\Obsidian.exe"),
            ("LOCALAPPDATA", r"Obsidian\Obsidian.exe"),
            ("ProgramFiles", r"Obsidian\Obsidian.exe"),
            ("ProgramW6432", r"Obsidian\Obsidian.exe"),
        ] {
            if let Some(b) = std::env::var_os(var) {
                v.push(PathBuf::from(b).join(rel));
            }
        }
    } else if cfg!(target_os = "macos") {
        v.push(PathBuf::from("/Applications/Obsidian.app"));
        if let Some(h) = dirs::home_dir() {
            v.push(h.join("Applications/Obsidian.app"));
        }
    } else {
        for p in [
            "/usr/bin/obsidian",
            "/usr/local/bin/obsidian",
            "/opt/Obsidian/obsidian",
            "/snap/bin/obsidian",
            "/var/lib/flatpak/app/md.obsidian.Obsidian",
        ] {
            v.push(PathBuf::from(p));
        }
        if let Some(h) = dirs::home_dir() {
            v.push(h.join(".local/share/flatpak/app/md.obsidian.Obsidian"));
            v.push(h.join("Applications/Obsidian.AppImage"));
        }
    }
    v
}

#[cfg(windows)]
fn has_uri_handler() -> bool {
    win::uri_handler_registered()
}
#[cfg(not(windows))]
fn has_uri_handler() -> bool {
    false
}

/// An Obsidian process is running.
pub fn running() -> bool {
    #[cfg(windows)]
    {
        win::process_running("obsidian.exe")
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("pgrep")
            .args(["-x", "Obsidian"])
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::fs::read_dir("/proc").is_ok_and(|rd| {
            rd.flatten().any(|e| {
                std::fs::read_to_string(e.path().join("comm"))
                    .is_ok_and(|c| c.trim().eq_ignore_ascii_case("obsidian"))
            })
        })
    }
}

/// Outcome of [`register`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registered {
    /// Vault id in `obsidian.json`.
    pub id: String,
    /// Obsidian was running when it was written (it may not see it until reopened).
    pub while_running: bool,
}

/// Makes `folder` an Obsidian vault: `.obsidian/` marker when missing, then an entry in
/// `obsidian.json` (kept if already there). Blocking.
pub fn register(folder: &Path) -> Result<Registered, String> {
    notas_core::ensure_obsidian_folder(folder).map_err(|e| e.to_string())?;
    let r = notas_core::register_obsidian_vault(folder).map_err(|e| e.to_string())?;
    log::info!(
        "obsidian: {} {} as {}",
        if r.added { "registered" } else { "already had" },
        folder.display(),
        r.id
    );
    Ok(Registered {
        id: r.id,
        while_running: r.added && running(),
    })
}

/// Opens `folder` in Obsidian: its vault when listed (and Obsidian could have read it),
/// else Obsidian's vault manager.
pub fn open(folder: &Path, id: Option<&str>, while_running: bool) {
    let url = match id {
        Some(id) if !while_running => notas_core::obsidian_vault_uri(id),
        Some(_) => "obsidian://choose-vault".to_string(),
        None => notas_core::obsidian_path_uri(folder),
    };
    system::open_url(&url);
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_REG_SZ};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn uri_handler_registered() -> bool {
        let key = wide(r"obsidian\shell\open\command");
        let mut size: u32 = 0;
        // SAFETY: size query only (null data buffer), valid NUL-terminated key.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CLASSES_ROOT,
                key.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        rc == 0 && size > 2
    }

    pub fn process_running(exe: &str) -> bool {
        // SAFETY: standard ToolHelp walk; the snapshot handle is closed before returning and
        // `dwSize` is set as the API requires.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return false;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = false;
            let mut ok = Process32FirstW(snap, &mut e) != 0;
            while ok {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(&e.szExeFile[..len]);
                if name.eq_ignore_ascii_case(exe) {
                    found = true;
                    break;
                }
                ok = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
            found
        }
    }
}
