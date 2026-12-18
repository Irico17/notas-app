//! GitHub sync of note folders: the scheduler thread and the UI actions around `notas_sync`.
//!
//! The scheduler only decides *when*; the sync itself starts on the UI side (so the open
//! note's pending autosave is flushed first) and runs on a blocking thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dioxus::prelude::*;
use notas_core::SyncTarget;
use notas_sync::ErrorKind;

use crate::actions::{self, blocking, spawn_app};
use crate::bus::{self, AppEvent};
use crate::i18n::{tr, trf};
use crate::state::*;

// ---------------------------------------------------------------------------------------
// paths (string forms; no disk access, safe to call while rendering)

/// Comparable form of a folder path: `/` separators, no trailing `/`, lowercase.
pub fn key(p: &str) -> String {
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// `inner` is `outer` or inside it.
pub fn within(inner: &str, outer: &str) -> bool {
    let (i, o) = (key(inner), key(outer));
    i == o || i.starts_with(&format!("{o}/"))
}

/// The synced folder (settings key) that contains `path`, the deepest one first.
pub fn target_for(state: AppState, path: &Path) -> Option<String> {
    let p = path.to_string_lossy();
    state
        .settings
        .read()
        .sync
        .iter()
        .filter(|t| within(&p, &t.folder))
        .max_by_key(|t| t.folder.len())
        .map(|t| t.folder.clone())
}

/// Absolute path of a vault-relative note of the current vault.
pub fn note_abs(state: AppState, rel: &str) -> Option<PathBuf> {
    state.vault.read().as_ref().map(|v| v.root.join(rel))
}

/// "Ver en GitHub" URL of a note of the current vault, when its folder is synced to GitHub.
pub fn note_web_url(state: AppState, rel: &str) -> Option<String> {
    let abs = note_abs(state, rel)?;
    let folder = target_for(state, &abs)?;
    let map = state.sync.read();
    let st = map.get(&folder)?.status.as_ref()?;
    let (web, branch) = (st.web_url.as_ref()?, st.branch.as_ref()?);
    let abs_s = abs.to_string_lossy().replace('\\', "/");
    let base = folder.replace('\\', "/");
    let inner = abs_s
        .get(base.trim_end_matches('/').len()..)?
        .trim_start_matches('/');
    Some(notas_sync::file_web_url(web, branch, inner))
}

// ---------------------------------------------------------------------------------------
// scheduler

#[derive(Default)]
struct Sched {
    targets: Vec<SyncTarget>,
    /// Last automatic attempt per folder key (ms), successful or not.
    attempts: HashMap<String, i64>,
}

static SCHED: Mutex<Option<Sched>> = Mutex::new(None);

fn with_sched<T>(f: impl FnOnce(&mut Sched) -> T) -> T {
    let mut g = SCHED.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Sched::default))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Gives the scheduler the current targets (called whenever the settings change).
pub fn set_targets(targets: Vec<SyncTarget>) {
    with_sched(|s| s.targets = targets);
}

/// Folders whose interval has passed since their last sync or attempt; marks them attempted.
pub fn take_due() -> Vec<String> {
    let now = now_ms();
    with_sched(|s| {
        let mut due = Vec::new();
        for t in &s.targets {
            if t.interval_min == 0 {
                continue;
            }
            let k = key(&t.folder);
            let last = t.last_sync_ms.max(s.attempts.get(&k).copied().unwrap_or(0));
            if now - last >= i64::from(t.interval_min) * 60_000 {
                due.push(t.folder.clone());
            }
        }
        for f in &due {
            s.attempts.insert(key(f), now);
        }
        due
    })
}

fn take_on_start() -> Vec<String> {
    let now = now_ms();
    with_sched(|s| {
        let due: Vec<String> = s
            .targets
            .iter()
            .filter(|t| t.sync_on_start)
            .map(|t| t.folder.clone())
            .collect();
        for f in &due {
            s.attempts.insert(key(f), now);
        }
        due
    })
}

/// Starts the scheduler thread (once): "sync on start" targets a few seconds after launch,
/// then every interval.
pub fn start_scheduler() {
    let _ = std::thread::Builder::new()
        .name("notas-sync".into())
        .spawn(|| {
            std::thread::sleep(Duration::from_secs(6));
            for f in take_on_start() {
                bus::send(AppEvent::SyncDue(f));
            }
            loop {
                std::thread::sleep(Duration::from_secs(20));
                for f in take_due() {
                    bus::send(AppEvent::SyncDue(f));
                }
            }
        });
}

// ---------------------------------------------------------------------------------------
// status

/// Re-reads the status of a synced folder (no network).
pub fn refresh_status(state: AppState, folder: String) {
    spawn_app(async move {
        let f = folder.clone();
        let Some(st) = blocking(move || notas_sync::status(Path::new(&f))).await else {
            return;
        };
        let mut m = state.sync;
        m.with_mut(|m| m.entry(folder).or_default().status = Some(st));
    });
}

/// Status of every synced folder (at startup and when the list of targets changes).
pub fn refresh_all(state: AppState) {
    let folders: Vec<String> = state
        .settings
        .peek()
        .sync
        .iter()
        .map(|t| t.folder.clone())
        .collect();
    let mut m = state.sync;
    m.with_mut(|m| m.retain(|k, _| folders.contains(k)));
    for f in folders {
        refresh_status(state, f);
    }
}

/// What the sidebar shows for a folder (a vault): the worst state of the synced folders in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indicator {
    Off,
    Synced,
    Syncing,
    Pending,
    Error,
}

pub fn indicator(state: AppState, folder: &str) -> Indicator {
    let settings = state.settings.read();
    let map = state.sync.read();
    let mut out = Indicator::Off;
    for t in settings
        .sync
        .iter()
        .filter(|t| within(&t.folder, folder) || within(folder, &t.folder))
    {
        let fs = map.get(&t.folder).cloned().unwrap_or_default();
        let ind = if fs.running {
            Indicator::Syncing
        } else if fs.error.is_some() {
            Indicator::Error
        } else if fs
            .status
            .as_ref()
            .is_some_and(|s| s.dirty_files > 0 || s.ahead > 0 || s.behind > 0)
        {
            Indicator::Pending
        } else {
            Indicator::Synced
        };
        let rank = |i: Indicator| match i {
            Indicator::Off => 0,
            Indicator::Synced => 1,
            Indicator::Pending => 2,
            Indicator::Error => 3,
            Indicator::Syncing => 4,
        };
        if rank(ind) > rank(out) {
            out = ind;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// sync

fn folder_name(folder: &str) -> String {
    Path::new(folder)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.to_string())
}

/// Syncs one target. `manual`: started by the user (errors always shown); automatic runs
/// only toast an error the first time it appears.
pub fn run_sync(state: AppState, folder: String, manual: bool) {
    if state.sync.peek().get(&folder).is_some_and(|f| f.running) {
        return;
    }
    let mut m = state.sync;
    m.with_mut(|m| m.entry(folder.clone()).or_default().running = true);
    spawn_app(async move {
        // The open note's pending edits go into this sync.
        actions::flush_autosave(state).await;
        let f = folder.clone();
        let res = blocking(move || {
            let p = Path::new(&f);
            let r = notas_sync::sync(p);
            (r, notas_sync::status(p))
        })
        .await;
        let Some((res, st)) = res else {
            m.with_mut(|m| m.entry(folder.clone()).or_default().running = false);
            return;
        };
        let lang = state.lang();
        let prev_err = state
            .sync
            .peek()
            .get(&folder)
            .and_then(|f| f.error.as_ref().map(|e| e.0.clone()));
        match res {
            Ok(rep) => {
                log::info!(
                    "sync {folder}: committed={} pulled={} pushed={} conflicts={}",
                    rep.committed,
                    rep.pulled,
                    rep.pushed,
                    rep.conflicts.len()
                );
                m.with_mut(|m| {
                    let e = m.entry(folder.clone()).or_default();
                    e.running = false;
                    e.status = Some(st);
                    e.error = None;
                    e.conflicts = rep.conflicts.clone();
                });
                let now = now_ms();
                state.update_settings(|s| {
                    if s.sync_target(&folder).is_some() {
                        s.upsert_sync_target(&folder, |t| t.last_sync_ms = now);
                    }
                });
                if !rep.conflicts.is_empty() {
                    let names: Vec<&str> = rep
                        .conflicts
                        .iter()
                        .map(|c| c.rsplit('/').next().unwrap_or(c))
                        .collect();
                    actions::toast_full(
                        state,
                        ToastKind::Info,
                        trf(lang, "sync_conflicts", &[&names.join(", ")]),
                        Vec::new(),
                        true,
                    );
                }
                if rep.pulled > 0 || !rep.conflicts.is_empty() {
                    actions::poll_disk(state).await;
                    actions::reload(state);
                }
            }
            Err(e) => {
                log::warn!("sync {folder}: {:?} {}", e.kind, e.detail);
                if e.kind == ErrorKind::Busy {
                    m.with_mut(|m| m.entry(folder.clone()).or_default().running = false);
                    return;
                }
                let text = e.message(lang);
                let show = manual || prev_err.as_ref() != Some(&e.kind);
                m.with_mut(|m| {
                    let x = m.entry(folder.clone()).or_default();
                    x.running = false;
                    x.status = Some(st);
                    x.error = Some((e.kind.clone(), text.clone()));
                });
                if show {
                    actions::toast(
                        state,
                        ToastKind::Error,
                        trf(lang, "sync_failed", &[&folder_name(&folder), &text]),
                        None,
                    );
                }
            }
        }
        if let Some(sheet) = state.sync_sheet.peek().as_ref() {
            if key(&sheet.folder.to_string_lossy()) == key(&folder) {
                load_sheet_status(state);
            }
        }
    });
}

/// Syncs every target now (tray).
pub fn sync_all(state: AppState) {
    let folders: Vec<String> = state
        .settings
        .peek()
        .sync
        .iter()
        .map(|t| t.folder.clone())
        .collect();
    for f in folders {
        run_sync(state, f, true);
    }
}

/// Window focused: run what is overdue.
pub fn on_focus(state: AppState) {
    for f in take_due() {
        run_sync(state, f, false);
    }
}

// ---------------------------------------------------------------------------------------
// account

pub fn load_account(state: AppState) {
    spawn_app(async move {
        let acc = blocking(|| {
            notas_sync::forget_gh_cache();
            let gh = notas_sync::gh_available();
            SyncAccount {
                git: notas_sync::git_available(),
                gh,
                gh_user: if gh { notas_sync::gh_user() } else { None },
                token: notas_sync::has_github_token(),
            }
        })
        .await;
        if let Some(a) = acc {
            let mut s = state.sync_account;
            s.set(Some(a));
        }
    });
}

// ---------------------------------------------------------------------------------------
// the sheet

/// Opens the sheet for `folder` (inside `vault`).
pub fn open_sheet(state: AppState, vault: PathBuf, folder: PathBuf) {
    actions::close_popover(state);
    let mut s = state.sync_sheet;
    s.set(Some(SyncSheet {
        vault,
        folder,
        status: None,
        busy: Some(SheetBusy::Status),
        error: None,
        repos: None,
        obsidian: None,
    }));
    let mut so = state.settings_open;
    so.set(None);
    load_sheet_status(state);
    load_account(state);
}

/// Opens the sheet for a vault: its synced folder when it has exactly one, else the vault.
pub fn open_for_vault(state: AppState, vault: PathBuf) {
    let v = vault.to_string_lossy().into_owned();
    let inside: Vec<String> = state
        .settings
        .peek()
        .sync
        .iter()
        .filter(|t| within(&t.folder, &v))
        .map(|t| t.folder.clone())
        .collect();
    let folder = match inside.as_slice() {
        [one] => PathBuf::from(one),
        _ => vault.clone(),
    };
    open_sheet(state, vault, folder);
}

/// Opens the sheet for the folder of a note of the current vault.
pub fn open_for_note(state: AppState, rel: String) {
    let Some(vault) = state.vault.peek().as_ref().map(|v| v.root.clone()) else {
        return;
    };
    let abs = vault.join(&rel);
    let folder = target_for(state, &abs)
        .map(PathBuf::from)
        .or_else(|| abs.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| vault.clone());
    open_sheet(state, vault, folder);
}

pub fn close_sheet(state: AppState) {
    let mut s = state.sync_sheet;
    s.set(None);
}

fn sheet_folder(state: AppState) -> Option<PathBuf> {
    state.sync_sheet.peek().as_ref().map(|s| s.folder.clone())
}

/// Updates the sheet if it still shows `folder`.
fn with_sheet(state: AppState, folder: &Path, f: impl FnOnce(&mut SyncSheet)) {
    let mut s = state.sync_sheet;
    s.with_mut(|s| {
        if let Some(sh) = s.as_mut() {
            if sh.folder == folder {
                f(sh);
            }
        }
    });
}

pub fn load_sheet_status(state: AppState) {
    let Some(folder) = sheet_folder(state) else {
        return;
    };
    spawn_app(async move {
        let f = folder.clone();
        let res = blocking(move || {
            let st = notas_sync::status(&f);
            let app = crate::obsidian::detect();
            let id = notas_core::obsidian_vault_id(&f);
            (st, (app, id))
        })
        .await;
        let (st, obs) = match res {
            Some((st, obs)) => (Some(st), Some(obs)),
            None => (None, None),
        };
        with_sheet(state, &folder, |sh| {
            sh.status = st;
            sh.obsidian = obs;
            if sh.busy == Some(SheetBusy::Status) {
                sh.busy = None;
            }
        });
    });
}

/// Picks another folder inside the vault.
pub fn pick_subfolder(state: AppState) {
    let Some((vault, folder)) = state
        .sync_sheet
        .peek()
        .as_ref()
        .map(|s| (s.vault.clone(), s.folder.clone()))
    else {
        return;
    };
    spawn_app(async move {
        let picked = rfd::AsyncFileDialog::new()
            .set_title(tr(state.lang(), "sync_pick_title"))
            .set_directory(&folder)
            .pick_folder()
            .await;
        let Some(h) = picked else { return };
        let p = h.path().to_path_buf();
        if !within(&p.to_string_lossy(), &vault.to_string_lossy()) {
            actions::toast(
                state,
                ToastKind::Error,
                tr(state.lang(), "sync_pick_outside"),
                None,
            );
            return;
        }
        let mut s = state.sync_sheet;
        s.with_mut(|s| {
            if let Some(sh) = s.as_mut() {
                sh.folder = p;
                sh.status = None;
                sh.error = None;
                sh.busy = Some(SheetBusy::Status);
            }
        });
        load_sheet_status(state);
    });
}

/// Registers a freshly connected folder in the settings and refreshes everything.
fn adopt(state: AppState, folder: &Path) {
    let f = folder.to_string_lossy().into_owned();
    let now = now_ms();
    state.update_settings(|s| s.upsert_sync_target(&f, |t| t.last_sync_ms = now));
    let mut m = state.sync;
    m.with_mut(|m| {
        let e = m.entry(f.clone()).or_default();
        e.error = None;
        e.running = false;
    });
    refresh_status(state, f);
    load_sheet_status(state);
    actions::reload(state);
}

fn sheet_error(state: AppState, folder: &Path, e: notas_sync::Error) {
    log::warn!("sync sheet {}: {:?} {}", folder.display(), e.kind, e.detail);
    let text = e.message(state.lang());
    with_sheet(state, folder, |sh| {
        sh.busy = None;
        sh.error = Some((e.kind, text));
    });
}

pub fn create_repo(state: AppState, name: String, private: bool, description: String) {
    let Some(folder) = sheet_folder(state) else {
        return;
    };
    with_sheet(state, &folder, |sh| {
        sh.busy = Some(SheetBusy::Create);
        sh.error = None;
    });
    spawn_app(async move {
        actions::flush_autosave(state).await;
        let f = folder.clone();
        let res =
            blocking(move || notas_sync::create_github_repo(&f, &name, private, &description))
                .await;
        match res {
            Some(Ok(url)) => {
                with_sheet(state, &folder, |sh| sh.busy = None);
                adopt(state, &folder);
                actions::toast(
                    state,
                    ToastKind::Success,
                    trf(state.lang(), "sync_created", &[&url]),
                    None,
                );
            }
            Some(Err(e)) => sheet_error(state, &folder, e),
            None => with_sheet(state, &folder, |sh| sh.busy = None),
        }
    });
}

pub fn connect_repo(state: AppState, remote: String) {
    let Some(folder) = sheet_folder(state) else {
        return;
    };
    with_sheet(state, &folder, |sh| {
        sh.busy = Some(SheetBusy::Connect);
        sh.error = None;
    });
    spawn_app(async move {
        actions::flush_autosave(state).await;
        let f = folder.clone();
        let res = blocking(move || notas_sync::connect(&f, &remote)).await;
        match res {
            Some(Ok(rep)) => {
                with_sheet(state, &folder, |sh| sh.busy = None);
                adopt(state, &folder);
                let lang = state.lang();
                let text = if rep.conflicts.is_empty() {
                    tr(lang, "sync_connected").to_string()
                } else {
                    trf(lang, "sync_conflicts", &[&rep.conflicts.join(", ")])
                };
                actions::toast(state, ToastKind::Success, text, None);
                actions::poll_disk(state).await;
            }
            Some(Err(e)) => sheet_error(state, &folder, e),
            None => with_sheet(state, &folder, |sh| sh.busy = None),
        }
    });
}

pub fn disconnect(state: AppState) {
    let Some(folder) = sheet_folder(state) else {
        return;
    };
    with_sheet(state, &folder, |sh| {
        sh.busy = Some(SheetBusy::Disconnect);
        sh.error = None;
    });
    spawn_app(async move {
        let f = folder.clone();
        let res = blocking(move || notas_sync::disconnect(&f, false)).await;
        match res {
            Some(Ok(())) => {
                let fs = folder.to_string_lossy().into_owned();
                state.update_settings(|s| s.remove_sync_target(&fs));
                refresh_all(state);
                with_sheet(state, &folder, |sh| sh.busy = None);
                load_sheet_status(state);
                actions::toast(
                    state,
                    ToastKind::Info,
                    tr(state.lang(), "sync_disconnected"),
                    None,
                );
            }
            Some(Err(e)) => sheet_error(state, &folder, e),
            None => with_sheet(state, &folder, |sh| sh.busy = None),
        }
    });
}

/// "Sincronizar ahora" in the sheet: also adopts a repository the user already had.
pub fn sync_sheet_folder(state: AppState) {
    let Some(folder) = sheet_folder(state) else {
        return;
    };
    let f = folder.to_string_lossy().into_owned();
    let key_f = match state.settings.peek().sync_target(&f) {
        Some(t) => t.folder.clone(),
        None => {
            state.update_settings(|s| s.upsert_sync_target(&f, |_| {}));
            f
        }
    };
    with_sheet(state, &folder, |sh| sh.error = None);
    run_sync(state, key_f, true);
}

/// Loads the account's repositories for the "Conectar" list.
pub fn load_repos(state: AppState) {
    let Some(folder) = sheet_folder(state) else {
        return;
    };
    spawn_app(async move {
        let res = blocking(|| notas_sync::repo_list(100)).await;
        let lang = state.lang();
        with_sheet(state, &folder, |sh| {
            sh.repos = res.map(|r| r.map_err(|e| e.message(lang)));
        });
    });
}

/// "Abrir en Obsidian" / "Registrar en Obsidian" in the sheet of a connected folder.
pub fn sheet_obsidian(state: AppState) {
    let Some((folder, obs)) = state
        .sync_sheet
        .peek()
        .as_ref()
        .map(|s| (s.folder.clone(), s.obsidian.clone()))
    else {
        return;
    };
    if let Some((_, Some(id))) = &obs {
        crate::obsidian::open(&folder, Some(id), false);
        return;
    }
    spawn_app(async move {
        let f = folder.clone();
        let res = blocking(move || crate::obsidian::register(&f)).await;
        let lang = state.lang();
        match res {
            Some(Ok(r)) => {
                let key = if r.while_running {
                    "obsidian_registered_running"
                } else {
                    "obsidian_registered"
                };
                actions::toast(state, ToastKind::Success, tr(lang, key), None);
                refresh_vault_list(state);
                load_sheet_status(state);
            }
            Some(Err(e)) => actions::toast(
                state,
                ToastKind::Error,
                trf(lang, "obsidian_register_failed", &[&e]),
                None,
            ),
            None => {}
        }
    });
}

/// Re-reads Obsidian's vault list for the sidebar.
pub fn refresh_vault_list(state: AppState) {
    spawn_app(async move {
        if let Some(v) = blocking(notas_core::detect_vaults).await {
            let mut s = state.vaults;
            s.set(v);
        }
    });
}

// ---------------------------------------------------------------------------------------
// clone ("Clonar desde GitHub")

/// The running clone (one at a time): its cancel flag and progress.
static CLONE_CTL: Mutex<Option<Arc<notas_sync::CloneControl>>> = Mutex::new(None);

/// Folder new clones go into by default: the parent of the default notes folder (Documents).
pub fn default_clone_parent() -> PathBuf {
    let own = notas_core::default_notes_dir();
    own.parent().map(Path::to_path_buf).unwrap_or(own)
}

/// Opens the clone sheet (from the sidebar, the welcome card or Settings › Sincronización).
pub fn open_clone(state: AppState) {
    actions::close_popover(state);
    let mut so = state.settings_open;
    so.set(None);
    let mut ss = state.sync_sheet;
    ss.set(None);
    let mut o = state.side_open;
    o.set(false);
    let mut c = state.clone_sheet;
    if c.peek().as_ref().is_some_and(|c| c.running) {
        return;
    }
    c.set(Some(CloneSheet {
        remote: String::new(),
        parent: default_clone_parent().to_string_lossy().into_owned(),
        name: String::new(),
        name_edited: false,
        as_obsidian: false,
        open_obsidian: false,
        interval: 15,
        open_here: true,
        running: false,
        progress: None,
        error: None,
        repos: None,
        filter: String::new(),
        obsidian: None,
    }));
    load_account(state);
    spawn_app(async move {
        if let Some(app) = blocking(crate::obsidian::detect).await {
            let mut c = state.clone_sheet;
            c.with_mut(|c| {
                if let Some(c) = c.as_mut() {
                    c.obsidian = Some(app);
                }
            });
        }
    });
}

pub fn close_clone(state: AppState) {
    let mut c = state.clone_sheet;
    if c.peek().as_ref().is_some_and(|c| c.running) {
        return;
    }
    c.set(None);
}

/// Edits the clone sheet.
pub fn edit_clone(state: AppState, f: impl FnOnce(&mut CloneSheet)) {
    let mut c = state.clone_sheet;
    c.with_mut(|c| {
        if let Some(c) = c.as_mut() {
            f(c);
        }
    });
}

/// Sets the repository; the folder name follows it until the user types one.
pub fn set_clone_remote(state: AppState, remote: String) {
    edit_clone(state, |c| {
        if !c.name_edited {
            c.name = notas_sync::repo_folder_name(&remote);
        }
        c.remote = remote;
        c.error = None;
    });
}

pub fn clone_pick_parent(state: AppState) {
    let start = state
        .clone_sheet
        .peek()
        .as_ref()
        .map(|c| PathBuf::from(&c.parent))
        .filter(|p| p.is_dir())
        .unwrap_or_else(default_clone_parent);
    spawn_app(async move {
        let picked = rfd::AsyncFileDialog::new()
            .set_title(tr(state.lang(), "clone_pick_title"))
            .set_directory(&start)
            .pick_folder()
            .await;
        if let Some(h) = picked {
            let p = h.path().to_string_lossy().into_owned();
            edit_clone(state, |c| {
                c.parent = p;
                c.error = None;
            });
        }
    });
}

pub fn clone_load_repos(state: AppState) {
    spawn_app(async move {
        let res = blocking(|| notas_sync::repo_list(100)).await;
        let lang = state.lang();
        edit_clone(state, |c| {
            c.repos = res.map(|r| r.map_err(|e| e.message(lang)))
        });
    });
}

pub fn cancel_clone() {
    if let Some(c) = CLONE_CTL.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        c.cancel();
    }
}

/// What the clone task hands back to the UI.
struct Cloned {
    folder: PathBuf,
    notes: usize,
    obsidian: Option<Result<crate::obsidian::Registered, String>>,
}

pub fn start_clone(state: AppState) {
    let Some(sheet) = state.clone_sheet.peek().clone() else {
        return;
    };
    if sheet.running {
        return;
    }
    let ctl = Arc::new(notas_sync::CloneControl::new());
    *CLONE_CTL.lock().unwrap_or_else(|e| e.into_inner()) = Some(ctl.clone());
    edit_clone(state, |c| {
        c.running = true;
        c.error = None;
        c.progress = None;
    });
    // Progress poller.
    let poll = ctl.clone();
    spawn_app(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let running = state.clone_sheet.peek().as_ref().is_some_and(|c| c.running);
            if !running {
                break;
            }
            let p = poll.progress();
            if state
                .clone_sheet
                .peek()
                .as_ref()
                .is_some_and(|c| c.progress != p)
            {
                edit_clone(state, |c| c.progress = p);
            }
        }
    });
    let as_obsidian = sheet.as_obsidian && sheet.obsidian.is_some_and(|o| o.installed);
    let lang = state.lang();
    spawn_app(async move {
        let (remote, parent, name) = (
            sheet.remote.clone(),
            sheet.parent.clone(),
            sheet.name.clone(),
        );
        let res = blocking(move || -> Result<Cloned, notas_sync::Error> {
            let folder =
                notas_sync::clone_repo_with(&remote, Path::new(parent.trim()), &name, &ctl)?;
            let obsidian = as_obsidian.then(|| crate::obsidian::register(&folder));
            let notes = notas_core::Vault::open(&folder, lang)
                .and_then(|v| v.note_paths())
                .map(|p| p.len())
                .unwrap_or(0);
            Ok(Cloned {
                folder,
                notes,
                obsidian,
            })
        })
        .await;
        *CLONE_CTL.lock().unwrap_or_else(|e| e.into_inner()) = None;
        match res {
            Some(Ok(done)) => finish_clone(state, &sheet, done),
            Some(Err(e)) => {
                log::warn!("clone {}: {:?} {}", sheet.remote, e.kind, e.detail);
                let text = e.message(state.lang());
                edit_clone(state, |c| {
                    c.running = false;
                    c.progress = None;
                    c.error = (e.kind != ErrorKind::Cancelled).then_some((e.kind, text));
                });
            }
            None => edit_clone(state, |c| c.running = false),
        }
    });
}

fn finish_clone(state: AppState, sheet: &CloneSheet, done: Cloned) {
    let lang = state.lang();
    let f = done.folder.to_string_lossy().into_owned();
    let now = now_ms();
    let interval = sheet.interval;
    state.update_settings(|s| {
        s.upsert_sync_target(&f, |t| {
            t.interval_min = interval;
            t.sync_on_start = true;
            t.last_sync_ms = now;
        })
    });
    refresh_status(state, f.clone());
    let mut c = state.clone_sheet;
    c.set(None);
    let mut fr = state.first_run;
    fr.set(false);
    if sheet.open_here {
        actions::open_vault(state, done.folder.clone());
    }
    let mut text = trf(lang, "clone_done", &[&done.notes.to_string()]);
    let mut kind = ToastKind::Success;
    match &done.obsidian {
        Some(Ok(r)) => {
            refresh_vault_list(state);
            if r.while_running {
                text = format!("{text} {}", tr(lang, "obsidian_registered_running"));
            }
            if sheet.open_obsidian {
                crate::obsidian::open(&done.folder, Some(&r.id), r.while_running);
            }
        }
        Some(Err(e)) => {
            kind = ToastKind::Error;
            text = format!("{text} {}", trf(lang, "obsidian_register_failed", &[e]));
        }
        None => {}
    }
    log::info!("cloned {} into {f} ({} notes)", sheet.remote, done.notes);
    actions::toast(state, kind, text, None);
}

/// "hace 5 min", "hoy, 14:05", "16 dic, 09:30".
pub fn when(lang: notas_core::Lang, ms: i64) -> String {
    use chrono::TimeZone;
    let Some(t) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let now = chrono::Local::now();
    let mins = (now - t).num_minutes();
    if mins < 1 {
        tr(lang, "sync_just_now").to_string()
    } else if mins < 60 {
        trf(lang, "sync_min_ago", &[&mins.to_string()])
    } else if t.date_naive() == now.date_naive() {
        trf(lang, "sync_today_at", &[&t.format("%H:%M").to_string()])
    } else {
        format!(
            "{}, {}",
            crate::i18n::short_date(lang, t.date_naive()),
            t.format("%H:%M")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_matching() {
        assert!(within("C:\\V\\Notas\\a.md", "c:/v/notas"));
        assert!(within("C:/V/Notas", "C:\\V\\Notas\\"));
        assert!(!within("C:/V/Notas2/a.md", "C:/V/Notas"));
        assert_eq!(key("C:\\A\\B\\"), "c:/a/b");
    }

    #[test]
    fn due_targets() {
        let now = now_ms();
        set_targets(vec![
            SyncTarget {
                folder: "C:/due".into(),
                interval_min: 5,
                last_sync_ms: now - 6 * 60_000,
                ..Default::default()
            },
            SyncTarget {
                folder: "C:/fresh".into(),
                interval_min: 5,
                last_sync_ms: now,
                ..Default::default()
            },
            SyncTarget {
                folder: "C:/manual".into(),
                interval_min: 0,
                ..Default::default()
            },
        ]);
        assert_eq!(take_due(), vec!["C:/due".to_string()]);
        // Marked as attempted: not due again right away.
        assert!(take_due().is_empty());
        let start = take_on_start();
        assert_eq!(start.len(), 3);
    }
}
