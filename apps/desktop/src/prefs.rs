//! Paths of the app's own files. Every preference lives in `notas_core::Settings`
//! (`settings.json`); the v0.1 `desktop.json` is migrated into it by `Settings::load_from`.

use std::path::PathBuf;

use notas_core::Settings;

/// Config folder: `$NOTAS_CONFIG_DIR` when set (tests, portable use), else
/// `notas_core::config_dir()`.
pub fn config_dir() -> PathBuf {
    match std::env::var_os("NOTAS_CONFIG_DIR") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => notas_core::config_dir(),
    }
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn load_settings() -> Settings {
    Settings::load_from(&settings_path())
}

pub fn save_settings(s: &Settings) {
    if let Err(e) = s.save_to(&settings_path()) {
        log::error!("saving settings: {e}");
    }
}
