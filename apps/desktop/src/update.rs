//! Update notices: asks GitHub (one request) whether a newer release exists, tells the user
//! and, on Windows, downloads and verifies the installer.
//!
//! Privacy: the only network traffic is `GET /repos/Irico17/notas-app/releases/latest` (at
//! most every 24 h and only when enabled) plus, when the user asks for it, the installer and
//! `SHA256SUMS.txt` of that release. Nothing about the user or the notes is sent. Errors
//! (offline, rate limit, bad JSON) are silent for the background check.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use dioxus::prelude::*;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::actions::{self, blocking, spawn_app};
use crate::bus::{self, AppEvent};
use crate::state::*;

const API_URL: &str = "https://api.github.com/repos/Irico17/notas-app/releases/latest";
const TRUSTED_PREFIX: &str = "https://github.com/Irico17/notas-app/";
const SUMS_NAME: &str = "SHA256SUMS.txt";
const DAY_MS: i64 = 24 * 3600 * 1000;
const MAX_JSON: u64 = 1 << 20;
const MAX_INSTALLER: u64 = 600 * 1024 * 1024;

// ---------------------------------------------------------------------------------------
// versions

/// `major.minor.patch` with an optional pre-release marker (`1.2.3-beta.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    core: (u64, u64, u64),
    pre: bool,
}

impl Version {
    /// Parses `1.2.3`, `v1.2.3`, `1.2` (missing parts are 0), `1.2.3-rc.1`, `1.2.3+build`.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let s = s.split('+').next()?;
        let (num, pre) = match s.split_once('-') {
            Some((n, _)) => (n, true),
            None => (s, false),
        };
        let mut it = num.split('.');
        let mut part = |required: bool| -> Option<u64> {
            match it.next() {
                Some(p) => p.parse().ok(),
                None => (!required).then_some(0),
            }
        };
        let core = (part(true)?, part(false)?, part(false)?);
        if it.next().is_some() {
            return None;
        }
        Some(Version { core, pre })
    }

    pub fn is_prerelease(&self) -> bool {
        self.pre
    }

    /// `self` is a newer release than `other` (a pre-release is older than its release).
    pub fn newer_than(&self, other: &Version) -> bool {
        (self.core, !self.pre) > (other.core, !other.pre)
    }
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

// ---------------------------------------------------------------------------------------
// release info

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// Without the leading `v`.
    pub version: String,
    /// Release page (opened in the browser).
    pub html_url: String,
    /// Windows installer, when the release has one for this platform.
    pub installer: Option<Asset>,
    pub sums_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Running the latest release (its version).
    UpToDate(String),
    Available(Release),
}

fn override_url() -> Option<String> {
    std::env::var("NOTAS_UPDATE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Links from the API are only followed when they point to the project (or when testing
/// against a local `NOTAS_UPDATE_URL`).
fn trusted(url: &str) -> bool {
    url.starts_with(TRUSTED_PREFIX) || override_url().is_some_and(|_| url.starts_with("http"))
}

/// Picks the installer of this platform among the release assets.
fn pick_installer(assets: &[Value], windows: bool) -> Option<Asset> {
    if !windows {
        return None;
    }
    assets.iter().find_map(|a| {
        let name = a.get("name")?.as_str()?;
        let url = a.get("browser_download_url")?.as_str()?;
        (name.starts_with("notas_") && name.ends_with("_x64-setup.exe") && trusted(url)).then(
            || Asset {
                name: name.to_string(),
                url: url.to_string(),
                size: a.get("size").and_then(Value::as_u64).unwrap_or(0),
            },
        )
    })
}

/// Reads the `releases/latest` JSON and compares it with `current`.
/// `Ok(None)`: nothing to offer (draft / pre-release / unparsable tag are ignored as errors).
pub fn parse_release(json: &str, current: &str, windows: bool) -> Result<Outcome, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("bad JSON: {e}"))?;
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    if flag("draft") || flag("prerelease") {
        return Ok(Outcome::UpToDate(current.to_string()));
    }
    let tag = v
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("no tag_name")?;
    let latest = Version::parse(tag).ok_or("unparsable tag")?;
    let mine = Version::parse(current).ok_or("unparsable current version")?;
    if latest.is_prerelease() || !latest.newer_than(&mine) {
        return Ok(Outcome::UpToDate(current.to_string()));
    }
    let version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let html_url = v
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| trusted(u))
        .map(str::to_string)
        .unwrap_or_else(|| format!("{TRUSTED_PREFIX}releases/tag/v{version}"));
    let assets = v
        .get("assets")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let sums_url = assets.iter().find_map(|a| {
        let url = a.get("browser_download_url")?.as_str()?;
        (a.get("name")?.as_str()? == SUMS_NAME && trusted(url)).then(|| url.to_string())
    });
    Ok(Outcome::Available(Release {
        version,
        html_url,
        installer: pick_installer(assets, windows),
        sums_url,
    }))
}

// ---------------------------------------------------------------------------------------
// network

fn agent(timeout: Duration) -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(timeout)
        .build())
}

fn user_agent() -> String {
    format!("notas-app/{}", current_version())
}

/// One request to GitHub. Blocking.
pub fn check_blocking() -> Result<Outcome, String> {
    let url = override_url().unwrap_or_else(|| API_URL.to_string());
    let resp = agent(Duration::from_secs(10))?
        .get(&url)
        .set("User-Agent", &user_agent())
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| e.to_string())?;
    let mut body = String::new();
    resp.into_reader()
        .take(MAX_JSON)
        .read_to_string(&mut body)
        .map_err(|e| e.to_string())?;
    parse_release(&body, current_version(), cfg!(windows))
}

/// Finds the hash of `name` in a `sha256sum` style file (`<hex>  <name>` / `<hex> *<name>`).
pub fn hash_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, rest) = l.trim().split_once(char::is_whitespace)?;
        let file = rest.trim().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// Downloads the installer of `rel` to a temp folder and verifies its SHA-256 against the
/// release's `SHA256SUMS.txt`. `progress(done, total)`. Blocking.
pub fn download_blocking(
    rel: &Release,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let asset = rel
        .installer
        .as_ref()
        .ok_or("no installer in this release")?;
    let sums_url = rel
        .sums_url
        .as_ref()
        .ok_or("release has no SHA256SUMS.txt")?;
    let agent = agent(Duration::from_secs(30))?;

    let mut sums = String::new();
    agent
        .get(sums_url)
        .set("User-Agent", &user_agent())
        .call()
        .map_err(|e| format!("SHA256SUMS.txt: {e}"))?
        .into_reader()
        .take(MAX_JSON)
        .read_to_string(&mut sums)
        .map_err(|e| e.to_string())?;
    let expected = hash_for(&sums, &asset.name).ok_or("installer not listed in SHA256SUMS.txt")?;

    let dir = std::env::temp_dir().join("notas-update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&asset.name);
    let part = dir.join(format!("{}.part", asset.name));

    let resp = agent
        .get(&asset.url)
        .set("User-Agent", &user_agent())
        .call()
        .map_err(|e| format!("download: {e}"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(asset.size);
    let mut body = resp.into_reader();
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut done = 0u64;
    let mut last = 0u64;
    loop {
        let n = body.read(&mut buf).map_err(|e| format!("download: {e}"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > MAX_INSTALLER || (asset.size > 0 && done > asset.size) {
            let _ = std::fs::remove_file(&part);
            return Err("download larger than expected".into());
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        if done - last >= 256 * 1024 {
            last = done;
            progress(done, total);
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    progress(done, total.max(done));
    if asset.size > 0 && done != asset.size {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "incomplete download ({done} of {} bytes)",
            asset.size
        ));
    }
    let got: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got != expected {
        let _ = std::fs::remove_file(&part);
        return Err("SHA-256 mismatch: the file was discarded".into());
    }
    std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// Debug builds only: `NOTAS_UPDATE_DRY_RUN=1` verifies the download but never launches it.
fn dry_run() -> bool {
    cfg!(debug_assertions) && std::env::var_os("NOTAS_UPDATE_DRY_RUN").is_some()
}

fn launch_installer(path: &std::path::Path) -> Result<(), String> {
    // `explorer` runs the file through the shell (handles elevation prompts and spaces).
    std::process::Command::new("explorer")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------
// UI flow

/// Events from the download thread.
#[derive(Debug)]
pub enum UpdateEvent {
    Progress(u64, u64),
    Downloaded(Result<PathBuf, String>),
    /// Tray: "Hay una actualización".
    Tray,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Background scheduler: first look ~30 s after start, then at most once per 24 h.
pub fn start(state: AppState) {
    spawn_app(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let mut last_attempt: Option<std::time::Instant> = None;
        loop {
            let (on, last) = {
                let s = state.settings.peek();
                (s.check_updates, s.last_update_check_ms)
            };
            let retry_ok = last_attempt.is_none_or(|t| t.elapsed() >= Duration::from_secs(3600));
            if on && retry_ok && now_ms() - last >= DAY_MS {
                last_attempt = Some(std::time::Instant::now());
                check_now(state, false);
            }
            tokio::time::sleep(Duration::from_secs(600)).await;
        }
    });
}

/// Looks for an update. `manual`: the user asked, so show the result either way.
pub fn check_now(state: AppState, manual: bool) {
    if state.update.peek().checking {
        return;
    }
    let mut ui = state.update;
    ui.with_mut(|u| {
        u.checking = true;
        if manual {
            u.note = None;
        }
    });
    spawn_app(async move {
        let res = blocking(check_blocking)
            .await
            .unwrap_or_else(|| Err("check failed".into()));
        let mut ui = state.update;
        ui.with_mut(|u| u.checking = false);
        match res {
            Ok(outcome) => {
                let now = now_ms();
                state.update_settings(|s| s.last_update_check_ms = now);
                match outcome {
                    Outcome::UpToDate(_) => ui.with_mut(|u| {
                        u.available = None;
                        if manual {
                            u.note = Some(UpdateNote::UpToDate);
                        }
                    }),
                    Outcome::Available(rel) => {
                        let skipped = state.settings.peek().skipped_update == rel.version;
                        if manual && skipped {
                            state.update_settings(|s| s.skipped_update.clear());
                        }
                        log::info!("update available: {}", rel.version);
                        if manual || !skipped {
                            ui.with_mut(|u| {
                                if u.available.as_ref().map(|r| &r.version) != Some(&rel.version) {
                                    u.dismissed = false;
                                }
                                u.available = Some(rel);
                            });
                        }
                    }
                }
            }
            Err(e) => {
                log::info!("update check: {e}");
                if manual {
                    ui.with_mut(|u| u.note = Some(UpdateNote::Failed));
                }
            }
        }
    });
}

pub fn open_notes(state: AppState) {
    if let Some(r) = state.update.peek().available.as_ref() {
        crate::system::open_url(&r.html_url);
    }
}

pub fn dismiss(state: AppState) {
    let mut ui = state.update;
    ui.with_mut(|u| u.dismissed = true);
}

pub fn skip(state: AppState) {
    let Some(v) = state
        .update
        .peek()
        .available
        .as_ref()
        .map(|r| r.version.clone())
    else {
        return;
    };
    state.update_settings(|s| s.skipped_update = v);
    let mut ui = state.update;
    ui.with_mut(|u| {
        u.available = None;
        u.download = None;
    });
}

/// "Descargar e instalar": Windows downloads and verifies, other systems open the page.
pub fn install(state: AppState) {
    let Some(rel) = state.update.peek().available.clone() else {
        return;
    };
    if rel.installer.is_none() || rel.sums_url.is_none() || !cfg!(windows) {
        crate::system::open_url(&rel.html_url);
        return;
    }
    if state.update.peek().download.is_some() {
        return;
    }
    let mut ui = state.update;
    ui.with_mut(|u| {
        u.download = Some((0, 0));
        u.error = None;
    });
    let _ = std::thread::Builder::new()
        .name("notas-update".into())
        .spawn(move || {
            let res = download_blocking(&rel, &mut |d, t| {
                bus::send(AppEvent::Update(UpdateEvent::Progress(d, t)));
            });
            bus::send(AppEvent::Update(UpdateEvent::Downloaded(res)));
        });
}

pub fn on_event(state: AppState, ev: UpdateEvent) {
    let mut ui = state.update;
    match ev {
        UpdateEvent::Progress(d, t) => ui.with_mut(|u| {
            if u.download.is_some() {
                u.download = Some((d, t));
            }
        }),
        UpdateEvent::Tray => {
            actions::show_window();
            ui.with_mut(|u| u.dismissed = false);
        }
        UpdateEvent::Downloaded(Err(e)) => {
            log::warn!("update download: {e}");
            ui.with_mut(|u| {
                u.download = None;
                u.error = Some(e);
            });
        }
        UpdateEvent::Downloaded(Ok(path)) => {
            if dry_run() {
                log::info!("update verified (dry run): {}", path.display());
                ui.with_mut(|u| u.download = None);
                actions::toast(
                    state,
                    ToastKind::Success,
                    format!("Dry run: {}", path.display()),
                    None,
                );
                return;
            }
            match launch_installer(&path) {
                Ok(()) => {
                    log::info!("installer launched: {}", path.display());
                    actions::quit(state);
                }
                Err(e) => ui.with_mut(|u| {
                    u.download = None;
                    u.error = Some(e);
                }),
            }
        }
    }
}

/// "12/18/2026 14:05" style local time of the last successful check.
pub fn last_checked(ms: i64) -> Option<String> {
    if ms <= 0 {
        return None;
    }
    let t = chrono::DateTime::from_timestamp_millis(ms)?.with_timezone(&chrono::Local);
    Some(t.format("%Y-%m-%d %H:%M").to_string())
}

/// Label used by the tray (kept here so the tray stays dumb).
pub fn tray_label(lang: notas_core::Lang, version: &str) -> String {
    crate::i18n::trf(lang, "tray_update", &[version])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn semver_compare() {
        assert!(v("0.2.1").newer_than(&v("0.2.0")));
        assert!(v("v1.0.0").newer_than(&v("0.9.9")));
        assert!(v("0.10.0").newer_than(&v("0.9.0")));
        assert!(!v("0.2.0").newer_than(&v("0.2.0")));
        assert!(!v("0.1.9").newer_than(&v("0.2.0")));
        assert!(v("1.0.0").newer_than(&v("1.0.0-rc.1")));
        assert!(!v("1.0.0-rc.1").newer_than(&v("1.0.0")));
        assert!(v("1.2").newer_than(&v("1.1.9")));
        assert!(v("1.0.0+b5").core == (1, 0, 0));
        assert!(v("2.0.0-beta").is_prerelease());
        assert!(Version::parse("abc").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
        assert!(Version::parse("").is_none());
    }

    const SAMPLE: &str = r#"{"tag_name":"v0.3.0","draft":false,"prerelease":false,
        "html_url":"https://github.com/Irico17/notas-app/releases/tag/v0.3.0",
        "assets":[
          {"name":"Notas_0.3.0_aarch64.dmg","browser_download_url":"https://github.com/Irico17/notas-app/releases/download/v0.3.0/Notas_0.3.0_aarch64.dmg","size":5},
          {"name":"notas_0.3.0_x64-setup.exe","browser_download_url":"https://github.com/Irico17/notas-app/releases/download/v0.3.0/notas_0.3.0_x64-setup.exe","size":1234},
          {"name":"SHA256SUMS.txt","browser_download_url":"https://github.com/Irico17/notas-app/releases/download/v0.3.0/SHA256SUMS.txt","size":300}]}"#;

    #[test]
    fn parses_release() {
        match parse_release(SAMPLE, "0.2.0", true).unwrap() {
            Outcome::Available(r) => {
                assert_eq!(r.version, "0.3.0");
                let a = r.installer.unwrap();
                assert_eq!(
                    (a.name.as_str(), a.size),
                    ("notas_0.3.0_x64-setup.exe", 1234)
                );
                assert!(r.sums_url.unwrap().ends_with("/SHA256SUMS.txt"));
            }
            o => panic!("{o:?}"),
        }
        match parse_release(SAMPLE, "0.2.0", false).unwrap() {
            Outcome::Available(r) => assert!(r.installer.is_none()),
            o => panic!("{o:?}"),
        }
        assert_eq!(
            parse_release(SAMPLE, "0.3.0", true).unwrap(),
            Outcome::UpToDate("0.3.0".into())
        );
        assert!(matches!(
            parse_release(SAMPLE, "0.4.0", true).unwrap(),
            Outcome::UpToDate(_)
        ));
    }

    #[test]
    fn ignores_drafts_prereleases_and_foreign_links() {
        let draft = SAMPLE.replace("\"draft\":false", "\"draft\":true");
        assert!(matches!(
            parse_release(&draft, "0.2.0", true).unwrap(),
            Outcome::UpToDate(_)
        ));
        let pre = SAMPLE.replace("\"prerelease\":false", "\"prerelease\":true");
        assert!(matches!(
            parse_release(&pre, "0.2.0", true).unwrap(),
            Outcome::UpToDate(_)
        ));
        let tag_pre = SAMPLE.replace("v0.3.0\",\"draft", "v0.3.0-rc.1\",\"draft");
        assert!(matches!(
            parse_release(&tag_pre, "0.2.0", true).unwrap(),
            Outcome::UpToDate(_)
        ));
        let evil = SAMPLE.replace("https://github.com/Irico17", "https://evil.example/x");
        match parse_release(&evil, "0.2.0", true).unwrap() {
            Outcome::Available(r) => {
                assert!(r.installer.is_none() && r.sums_url.is_none());
                assert!(r.html_url.starts_with(TRUSTED_PREFIX));
            }
            o => panic!("{o:?}"),
        }
        assert!(parse_release("{}", "0.2.0", true).is_err());
        assert!(parse_release("nope", "0.2.0", true).is_err());
    }

    #[test]
    fn sums_lookup() {
        let h = "a".repeat(64);
        let sums = format!(
            "{h}  notas_0.3.0_x64-setup.exe\n{}  *Other.dmg\n",
            "b".repeat(64)
        );
        assert_eq!(hash_for(&sums, "notas_0.3.0_x64-setup.exe"), Some(h));
        assert_eq!(hash_for(&sums, "Other.dmg"), Some("b".repeat(64)));
        assert_eq!(hash_for(&sums, "missing"), None);
        assert_eq!(hash_for("short  x", "x"), None);
    }

    #[test]
    fn last_checked_format() {
        assert!(last_checked(0).is_none());
        assert!(last_checked(1_800_000_000_000).is_some());
    }

    /// Manual: `cargo test -p notas live_check -- --ignored --nocapture` (uses the real API,
    /// or `NOTAS_UPDATE_URL`; downloads and verifies the installer when an update exists).
    #[test]
    #[ignore]
    fn live_check() {
        match check_blocking().unwrap() {
            Outcome::UpToDate(v) => println!("UP TO DATE ({v})"),
            Outcome::Available(r) => {
                println!("AVAILABLE {r:?}");
                let p = download_blocking(&r, &mut |d, t| println!("progress {d}/{t}")).unwrap();
                println!("VERIFIED {}", p.display());
            }
        }
    }
}
