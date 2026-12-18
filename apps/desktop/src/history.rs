//! "Historial de versiones": commits of the open note (notas-sync, read-only), a diff of a
//! version against the current text, restoring it as a normal (undoable) edit.

use std::path::PathBuf;

use dioxus::prelude::*;

use crate::actions::{self, blocking, spawn_app, toast};
use crate::editor::EdCmd;
use crate::i18n::{tr, trf};
use crate::shell::ShellCmd;
use crate::state::{AppState, ToastKind};

/// What the history sheet shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Versions {
    Loading,
    /// The note is not inside a git repository.
    NotRepo,
    Error(String),
    List(Vec<notas_sync::Commit>),
}

/// The open history sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct HistorySheet {
    /// Vault-relative path of the note.
    pub note: String,
    /// Folder of the note (git runs there).
    pub dir: PathBuf,
    pub versions: Versions,
    /// Selected commit (index in the list).
    pub selected: Option<usize>,
    /// Contents of the selected version (`None` while loading).
    pub content: Option<Result<String, String>>,
}

pub static HISTORY: GlobalSignal<Option<HistorySheet>> = Signal::global(|| None);

/// Opens the sheet for the open note and loads its commits.
pub fn open(state: AppState) {
    actions::close_popover(state);
    let Some(note) = state.selected.peek().clone() else {
        return;
    };
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let abs = vault.root.join(&note);
    let Some(dir) = abs.parent().map(PathBuf::from) else {
        return;
    };
    let file = abs
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    *HISTORY.write() = Some(HistorySheet {
        note: note.clone(),
        dir: dir.clone(),
        versions: Versions::Loading,
        selected: None,
        content: None,
    });
    let lang = state.lang();
    spawn_app(async move {
        let d = dir.clone();
        let res = blocking(move || {
            if !notas_sync::git_available() || notas_sync::repo_root(&d).is_none() {
                return Versions::NotRepo;
            }
            match notas_sync::file_history(&d, &file) {
                Ok(list) => Versions::List(list),
                Err(e) => Versions::Error(e.message(lang)),
            }
        })
        .await
        .unwrap_or(Versions::Error(String::new()));
        let first = matches!(&res, Versions::List(l) if !l.is_empty());
        let mut h = HISTORY.write();
        if let Some(sh) = h.as_mut().filter(|s| s.note == note) {
            sh.versions = res;
        } else {
            return;
        }
        drop(h);
        if first {
            select(state, 0);
        }
    });
}

pub fn close() {
    *HISTORY.write() = None;
}

/// Shows version `i`: loads its contents.
pub fn select(state: AppState, i: usize) {
    let (dir, commit, note) = {
        let mut h = HISTORY.write();
        let Some(sh) = h.as_mut() else { return };
        let Versions::List(list) = &sh.versions else {
            return;
        };
        let Some(c) = list.get(i).cloned() else {
            return;
        };
        sh.selected = Some(i);
        sh.content = None;
        (sh.dir.clone(), c, sh.note.clone())
    };
    let lang = state.lang();
    spawn_app(async move {
        let id = commit.id.clone();
        let res = blocking(move || {
            notas_sync::file_at(&dir, &commit.id, &commit.path).map_err(|e| e.message(lang))
        })
        .await
        .unwrap_or_else(|| Err(String::new()));
        let mut h = HISTORY.write();
        if let Some(sh) = h.as_mut() {
            let same = sh.note == note
                && matches!(&sh.versions, Versions::List(l) if sh.selected.and_then(|s| l.get(s)).is_some_and(|c| c.id == id));
            if same {
                sh.content = Some(res);
            }
        }
    });
}

/// The selected version's text, when loaded.
fn selected_text() -> Option<(String, notas_sync::Commit)> {
    let h = HISTORY.read();
    let sh = h.as_ref()?;
    let Versions::List(list) = &sh.versions else {
        return None;
    };
    let c = list.get(sh.selected?)?.clone();
    match &sh.content {
        Some(Ok(t)) => Some((t.clone(), c)),
        _ => None,
    }
}

/// The open note as it would be written now (frontmatter + editor text).
pub fn current_text(state: AppState) -> String {
    notas_core::join_front_block(&state.front.read(), &state.doc.read())
}

/// Writes the selected version into the note as a normal edit: undoable in the editor, saved
/// by the autosave. Git history is never touched.
pub fn restore(state: AppState) {
    let Some((text, commit)) = selected_text() else {
        return;
    };
    let note = HISTORY.peek().as_ref().map(|s| s.note.clone());
    if note.is_none() || note != *state.selected.peek() {
        return;
    }
    let text = text.replace("\r\n", "\n");
    let (front, body) = notas_core::split_front_block(&text);
    let front_changed = *state.front.peek() != front;
    if front_changed {
        let mut fr = state.front;
        fr.set(front.to_string());
        let mut tags = state.tags;
        tags.set(notas_core::frontmatter_tags(&text));
    }
    state.editor().send(EdCmd::ReplaceDoc(body.to_string()));
    if front_changed {
        actions::schedule_autosave(state);
    }
    close();
    let lang = state.lang();
    toast(
        state,
        ToastKind::Success,
        trf(
            lang,
            "history_restored",
            &[&stamp(lang, commit.time_ms), &crate::ui::mod_key("Z")],
        ),
        None,
    );
}

/// "18/12/26 14:05" (local time) of a commit.
fn stamp(lang: notas_core::Lang, ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| {
            format!(
                "{} {}",
                crate::i18n::short_date(lang, t.date_naive()),
                t.format("%H:%M")
            )
        })
        .unwrap_or_default()
}

/// Copies the selected version to the clipboard.
pub fn copy(state: AppState) {
    if let Some((text, _)) = selected_text() {
        state.shell().send(ShellCmd::Copy(text));
        toast(
            state,
            ToastKind::Info,
            tr(state.lang(), "history_copied"),
            None,
        );
    }
}

/// From the "not a repository" hint: the GitHub sync sheet for the note's folder.
pub fn open_sync(state: AppState) {
    let note = HISTORY.peek().as_ref().map(|s| s.note.clone());
    close();
    if let Some(n) = note {
        crate::sync::open_for_note(state, n);
    }
}
