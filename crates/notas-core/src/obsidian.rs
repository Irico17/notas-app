//! Obsidian's global vault list (`obsidian.json`, feature `fs`): find it, read it and add a
//! folder to it so Obsidian shows it as a vault.
//!
//! `obsidian.json` lives in `%APPDATA%\obsidian` (Windows), `~/Library/Application
//! Support/obsidian` (macOS) or `~/.config/obsidian` (Linux), and looks like
//! `{"vaults":{"<16 hex id>":{"path":"C:\\…","ts":1700000000000,"open":true}}, …}`.
//! `$NOTAS_OBSIDIAN_CONFIG` (a file path) overrides it, for tests and manual checks.
//!
//! Obsidian keeps the list in memory while it runs and writes the file back when it changes
//! (opening or closing a vault, quitting), so an entry added while Obsidian is open can be
//! lost; `obsidian://open?path=…` only opens folders that are already in the list (an unknown
//! folder gives "Vault not found"). Callers check whether Obsidian is running first.

use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::fs::{atomic_write, Error, Result};

/// Environment variable that overrides the location of `obsidian.json`.
pub const OBSIDIAN_CONFIG_ENV: &str = "NOTAS_OBSIDIAN_CONFIG";

/// Path of Obsidian's `obsidian.json` (it may not exist yet).
pub fn obsidian_config_path() -> Option<PathBuf> {
    match std::env::var_os(OBSIDIAN_CONFIG_ENV) {
        Some(p) if !p.is_empty() => Some(PathBuf::from(p)),
        _ => dirs::config_dir().map(|c| c.join("obsidian").join("obsidian.json")),
    }
}

/// Comparable form of a vault path: `/` separators, no trailing `/`, case-folded on Windows
/// and macOS (their file systems usually ignore case).
fn path_key(p: &str) -> String {
    let s = p.replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s);
    let s = s.trim_end_matches('/');
    if cfg!(any(windows, target_os = "macos")) {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

/// Absolute form of `path` as Obsidian stores it (native separators, no `\\?\`).
fn stored_path(path: &Path) -> String {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let s = abs.to_string_lossy().into_owned();
    let s = s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s);
    if s.len() > 3 {
        s.trim_end_matches(['/', '\\']).to_string()
    } else {
        s
    }
}

/// Id of the vault at `path` in the `obsidian.json` text, if listed.
pub fn vault_id_in(obsidian_json: &str, path: &str) -> Option<String> {
    let v: Value = serde_json::from_str(obsidian_json).ok()?;
    let key = path_key(path);
    v.get("vaults")?
        .as_object()?
        .iter()
        .find(|(_, e)| e.get("path").and_then(Value::as_str).map(path_key) == Some(key.clone()))
        .map(|(id, _)| id.clone())
}

/// `obsidian.json` text with a vault `{id: {path, ts}}` added; every other key is kept.
/// `None` when `current` is not a JSON object (never overwrite a file we cannot read).
pub fn with_vault(current: Option<&str>, path: &str, id: &str, ts: i64) -> Option<String> {
    let mut root: Value = match current.map(str::trim).filter(|s| !s.is_empty()) {
        Some(text) => serde_json::from_str(text).ok()?,
        None => Value::Object(Map::new()),
    };
    let obj = root.as_object_mut()?;
    let vaults = obj
        .entry("vaults")
        .or_insert_with(|| Value::Object(Map::new()));
    if !vaults.is_object() {
        return None;
    }
    let mut entry = Map::new();
    entry.insert("path".into(), Value::String(path.to_string()));
    entry.insert("ts".into(), Value::from(ts));
    vaults
        .as_object_mut()?
        .insert(id.to_string(), Value::Object(entry));
    serde_json::to_string(&root).ok()
}

/// 16 random hex digits (the id format Obsidian uses).
pub fn new_vault_id() -> String {
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    format!("{:016x}", h.finish())
}

/// Result of [`register_obsidian_vault`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObsidianVault {
    /// Vault id in `obsidian.json`.
    pub id: String,
    /// It was added now (`false`: it was already listed).
    pub added: bool,
}

/// Id of the vault at `path` in Obsidian's list, if listed.
pub fn obsidian_vault_id(path: &Path) -> Option<String> {
    let cfg = obsidian_config_path()?;
    let text = std::fs::read_to_string(cfg).ok()?;
    vault_id_in(&text, &stored_path(path))
}

/// Adds `path` to Obsidian's vault list (see [`register_obsidian_vault_in`]).
pub fn register_obsidian_vault(path: &Path) -> Result<ObsidianVault> {
    let cfg = obsidian_config_path()
        .ok_or_else(|| Error::InvalidPath("obsidian.json: no config folder".into()))?;
    register_obsidian_vault_in(&cfg, path)
}

/// Adds the folder `path` to the vault list in `config` (`obsidian.json`): a new
/// `{id: {path, ts}}` entry, written atomically, everything else kept. Already listed (path
/// compared without case on Windows/macOS) → nothing written. A file that is not valid JSON
/// is never replaced.
pub fn register_obsidian_vault_in(config: &Path, path: &Path) -> Result<ObsidianVault> {
    if !path.is_dir() {
        return Err(Error::NotFound(path.display().to_string()));
    }
    let stored = stored_path(path);
    let current = match std::fs::read_to_string(config) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    if let Some(id) = current.as_deref().and_then(|t| vault_id_in(t, &stored)) {
        return Ok(ObsidianVault { id, added: false });
    }
    let id = new_vault_id();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let text = with_vault(current.as_deref(), &stored, &id, ts)
        .ok_or_else(|| Error::InvalidPath(format!("{}: not valid JSON", config.display())))?;
    atomic_write(config, text.as_bytes())?;
    Ok(ObsidianVault { id, added: true })
}

/// Gives a folder Obsidian's vault marker (`.obsidian/app.json` = `{}`) when it has no
/// `.obsidian` folder yet. Never touches an existing one. Returns whether it wrote it.
pub fn ensure_obsidian_folder(path: &Path) -> Result<bool> {
    let dir = path.join(".obsidian");
    if dir.exists() {
        return Ok(false);
    }
    atomic_write(&dir.join("app.json"), b"{}")?;
    Ok(true)
}

fn uri_encode(s: &str) -> String {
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

/// `obsidian://open?vault=<id>`: opens a listed vault (id or name).
pub fn obsidian_vault_uri(id_or_name: &str) -> String {
    format!("obsidian://open?vault={}", uri_encode(id_or_name))
}

/// `obsidian://open?path=<absolute path>`: opens the listed vault that contains `path`.
pub fn obsidian_path_uri(path: &Path) -> String {
    format!("obsidian://open?path={}", uri_encode(&stored_path(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"vaults":{"0123456789abcdef":{"path":"C:\\Users\\a\\Vault","ts":1,"open":true}},"frame":"hidden","updateDisabled":false}"#;

    #[test]
    fn finds_listed_vaults() {
        assert_eq!(
            vault_id_in(SAMPLE, "C:\\Users\\a\\Vault"),
            Some("0123456789abcdef".into())
        );
        if cfg!(windows) {
            assert!(vault_id_in(SAMPLE, "c:/users/A/vault/").is_some());
        }
        assert!(vault_id_in(SAMPLE, "C:\\Users\\a\\Other").is_none());
        assert!(vault_id_in("not json", "x").is_none());
    }

    #[test]
    fn adds_keeping_everything_else() {
        let out = with_vault(Some(SAMPLE), "D:\\Notas", "fedcba9876543210", 5).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["frame"], "hidden");
        assert_eq!(v["updateDisabled"], false);
        assert_eq!(v["vaults"]["0123456789abcdef"]["open"], true);
        assert_eq!(v["vaults"]["fedcba9876543210"]["path"], "D:\\Notas");
        assert_eq!(v["vaults"]["fedcba9876543210"]["ts"], 5);
        // Missing / empty file: a fresh object. Broken file: refused.
        assert!(with_vault(None, "/x", "a", 1)
            .unwrap()
            .contains("\"vaults\""));
        assert!(with_vault(Some("  "), "/x", "a", 1).is_some());
        assert!(with_vault(Some("{broken"), "/x", "a", 1).is_none());
        assert!(with_vault(Some("[]"), "/x", "a", 1).is_none());
        assert!(with_vault(Some(r#"{"vaults":3}"#), "/x", "a", 1).is_none());
    }

    #[test]
    fn ids_look_like_obsidian() {
        let a = new_vault_id();
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, new_vault_id());
    }

    #[test]
    fn register_once_and_keep_unknown_keys() {
        let t = tempfile::tempdir().unwrap();
        let cfg = t.path().join("obsidian").join("obsidian.json");
        let vault = t.path().join("Mi Bóveda");
        std::fs::create_dir_all(&vault).unwrap();
        // No file yet: created.
        let r = register_obsidian_vault_in(&cfg, &vault).unwrap();
        assert!(r.added);
        let text = std::fs::read_to_string(&cfg).unwrap();
        assert_eq!(vault_id_in(&text, &stored_path(&vault)), Some(r.id.clone()));
        // Again: nothing added, same id.
        let r2 = register_obsidian_vault_in(&cfg, &vault).unwrap();
        assert_eq!(
            r2,
            ObsidianVault {
                id: r.id.clone(),
                added: false
            }
        );
        // Other content survives a second vault.
        let mut v: Value = serde_json::from_str(&text).unwrap();
        v["frame"] = "native".into();
        std::fs::write(&cfg, v.to_string()).unwrap();
        let other = t.path().join("Otra");
        std::fs::create_dir_all(&other).unwrap();
        assert!(register_obsidian_vault_in(&cfg, &other).unwrap().added);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(v["frame"], "native");
        assert_eq!(v["vaults"].as_object().unwrap().len(), 2);
        // A broken file is left alone.
        std::fs::write(&cfg, "{oops").unwrap();
        assert!(register_obsidian_vault_in(&cfg, &t.path().join("Otra")).is_err());
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), "{oops");
        // Not a folder.
        assert!(register_obsidian_vault_in(&cfg, &t.path().join("nope")).is_err());
    }

    #[test]
    fn obsidian_marker_only_when_missing() {
        let t = tempfile::tempdir().unwrap();
        assert!(ensure_obsidian_folder(t.path()).unwrap());
        assert_eq!(
            std::fs::read_to_string(t.path().join(".obsidian/app.json")).unwrap(),
            "{}"
        );
        std::fs::write(t.path().join(".obsidian/app.json"), "{\"a\":1}").unwrap();
        assert!(!ensure_obsidian_folder(t.path()).unwrap());
        assert_eq!(
            std::fs::read_to_string(t.path().join(".obsidian/app.json")).unwrap(),
            "{\"a\":1}"
        );
    }

    #[test]
    fn uris() {
        assert_eq!(obsidian_vault_uri("ab cd"), "obsidian://open?vault=ab%20cd");
        let u = obsidian_path_uri(Path::new(if cfg!(windows) { "C:\\A B" } else { "/a b" }));
        assert!(u.starts_with("obsidian://open?path="));
        assert!(u.contains("%20"));
    }
}
