//! Quick switcher, command palette and templates (Ctrl+O / Ctrl+P / Ctrl+Shift+N).
//!
//! One modal with several modes: notes (fuzzy over titles and paths), `>` app commands,
//! `#` or `/` full-text search, a template picker (new note or insert at the cursor) and
//! the name step of "new note from template". Ranking lives in `notas_core::fuzzy`.

use std::time::Duration;

use dioxus::prelude::*;
use notas_core::{Appearance, Lang, View};

use crate::actions::{self, blocking, spawn_app};
use crate::editor::EdCmd;
use crate::i18n::{tr, trf};
use crate::state::{AppState, Popover, SettingsTab, ToastKind};

/// What a template is picked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateUse {
    NewNote,
    Insert,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Notes; the query prefix switches to commands (`>`) or text search (`#`, `/`).
    Notes,
    Templates(TemplateUse),
    /// Name of the note to create (after picking a template, or none).
    Name {
        template: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// Changes on every open (remounts the component with fresh local state).
    pub id: u64,
    pub mode: Mode,
    /// Initial text of the input.
    pub query: String,
}

/// App commands listed with `>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    NewNote,
    NewFromTemplate,
    InsertTemplate,
    SaveCapture,
    Dictate,
    VoiceNote,
    Draw,
    Review,
    AddToGlossary,
    InsertTable,
    ToggleTask,
    Ai,
    CycleTheme,
    ToggleAppearance,
    Settings,
    TemplateSettings,
    SyncNow,
    SyncSetup,
    Search,
    ToggleSidebar,
    ViewAll,
    ViewInbox,
    ViewDaily,
    ViewPinned,
    TogglePin,
    MoveNote,
    OpenInObsidian,
    Reveal,
    ChooseFolder,
    OpenVault(usize),
}

/// A full-text search result.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub path: String,
    /// 1-based line in the editor (body without frontmatter), when the text matched.
    pub line: Option<usize>,
    pub snippet: String,
    /// Character ranges of `snippet` to highlight.
    pub ranges: Vec<(usize, usize)>,
}

/// A row of the palette.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Note {
        path: String,
        /// Matched char indices of `path`.
        positions: Vec<usize>,
    },
    /// Create a note with this name (vault-relative path allowed).
    Create {
        name: String,
        template: Option<String>,
    },
    Command {
        cmd: Cmd,
        label: String,
        icon: &'static str,
        keys: Option<&'static str>,
        positions: Vec<usize>,
    },
    Hit(SearchHit),
    Template {
        rel: String,
        /// Matched char indices of the template name.
        positions: Vec<usize>,
    },
}

const MAX_NOTES: usize = 60;

fn next_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub fn open(state: AppState, mode: Mode) {
    open_with(state, mode, String::new());
}

pub fn open_with(state: AppState, mode: Mode, query: String) {
    actions::close_popover(state);
    let mut p = state.palette;
    p.set(Some(Palette {
        id: next_id(),
        mode,
        query,
    }));
}

/// Ctrl+O / Ctrl+P: open, or close when already open in that mode.
pub fn toggle(state: AppState, mode: Mode) {
    let same = state
        .palette
        .peek()
        .as_ref()
        .is_some_and(|p| p.mode == mode);
    if same {
        close(state, true);
    } else {
        open(state, mode);
    }
}

/// Closes the palette; `refocus` puts the focus back in the editor.
pub fn close(state: AppState, refocus: bool) {
    let mut p = state.palette;
    if p.peek().is_some() {
        p.set(None);
    }
    if refocus && *state.pane_editor.peek() {
        state.editor().send(EdCmd::Focus);
    }
}

/// Records an opened note (most recent first) for the switcher.
pub fn remember(state: AppState, path: &str) {
    let mut r = state.recent;
    r.with_mut(|list| {
        list.retain(|p| p != path);
        list.insert(0, path.to_string());
        list.truncate(30);
    });
}

/// The text-search term when the query starts with `#` or `/`.
pub fn search_term(query: &str) -> Option<&str> {
    query
        .strip_prefix('#')
        .or_else(|| query.strip_prefix('/'))
        .map(str::trim)
}

/// The command filter when the query starts with `>`.
pub fn command_term(query: &str) -> Option<&str> {
    query.strip_prefix('>').map(str::trim)
}

/// Splits `folder/sub/Name.md` into (`folder/sub`, `Name`).
pub fn split_path(path: &str) -> (&str, &str) {
    let no_ext = path.strip_suffix(".md").unwrap_or(path);
    match no_ext.rsplit_once('/') {
        Some((f, n)) => (f, n),
        None => ("", no_ext),
    }
}

// ---------------------------------------------------------------------------------------
// items

fn commands(state: AppState) -> Vec<(Cmd, String, &'static str, Option<&'static str>)> {
    let lang = state.lang();
    let t = |k: &str| tr(lang, k).to_string();
    let compose = state.is_compose();
    let selected = state.selected.peek().clone();
    let vault = state.vault.peek().clone();
    let is_obsidian = vault.as_ref().is_some_and(|v| v.is_obsidian());
    let has_sync = !state.settings.peek().sync.is_empty();
    let pinned = selected.as_ref().is_some_and(|p| {
        state
            .vault_key()
            .is_some_and(|k| state.settings.peek().is_pinned(&k, p))
    });
    let mut out = vec![
        (Cmd::NewNote, t("sc_new"), "edit", Some("Ctrl+N")),
        (
            Cmd::NewFromTemplate,
            t("cmd_new_from_template"),
            "template",
            Some("Ctrl+Shift+N"),
        ),
        (
            Cmd::InsertTemplate,
            t("cmd_insert_template"),
            "template",
            None,
        ),
    ];
    if compose {
        out.push((Cmd::SaveCapture, t("sc_save"), "send", Some("Ctrl+Enter")));
    }
    out.extend([
        (
            Cmd::Dictate,
            t("cmd_dictate"),
            "mic",
            Some("Ctrl+Shift+Space"),
        ),
        (
            Cmd::VoiceNote,
            t("cmd_voice_note"),
            "voice-note",
            Some("Ctrl+Shift+R"),
        ),
        (Cmd::Draw, t("cmd_draw"), "draw", Some("Ctrl+Shift+D")),
        (Cmd::Review, t("cmd_review"), "cards", None),
        (
            Cmd::AddToGlossary,
            t("cmd_glossary"),
            "book",
            Some("Ctrl+Shift+G"),
        ),
        (Cmd::InsertTable, t("sc_table"), "table", Some("Ctrl+Alt+T")),
        (Cmd::ToggleTask, t("sc_task"), "check", Some("Ctrl+L")),
        (Cmd::Ai, t("sc_ai"), "spark", Some("Ctrl+J")),
        (
            Cmd::CycleTheme,
            t("sc_theme"),
            "theme",
            Some("Ctrl+Shift+T"),
        ),
        (
            Cmd::ToggleAppearance,
            t(if state.dark() {
                "cmd_light"
            } else {
                "cmd_dark"
            }),
            "contrast",
            None,
        ),
        (Cmd::Settings, t("cmd_settings"), "gear", Some("Ctrl+,")),
        (
            Cmd::TemplateSettings,
            t("cmd_template_settings"),
            "gear",
            None,
        ),
    ]);
    if has_sync {
        out.push((Cmd::SyncNow, t("cmd_sync_now"), "sync", None));
    }
    out.extend([
        (Cmd::SyncSetup, t("cmd_sync_setup"), "cloud", None),
        (Cmd::Search, t("cmd_search_list"), "search", Some("Ctrl+F")),
        (
            Cmd::ToggleSidebar,
            t("sc_sidebar"),
            "sidebar",
            Some("Ctrl+\\"),
        ),
        (
            Cmd::ViewAll,
            trf(lang, "cmd_go_view", &[tr(lang, "view_all")]),
            "notes",
            None,
        ),
        (
            Cmd::ViewInbox,
            trf(lang, "cmd_go_view", &[tr(lang, "view_inbox")]),
            "inbox",
            None,
        ),
        (
            Cmd::ViewDaily,
            trf(lang, "cmd_go_view", &[tr(lang, "view_daily")]),
            "cal",
            None,
        ),
        (
            Cmd::ViewPinned,
            trf(lang, "cmd_go_view", &[tr(lang, "view_pinned")]),
            "pin",
            None,
        ),
    ]);
    if selected.is_some() {
        out.push((
            Cmd::TogglePin,
            t(if pinned { "cmd_unpin" } else { "cmd_pin" }),
            "pin",
            None,
        ));
        out.push((Cmd::MoveNote, t("move_to_dots"), "folder", None));
        out.push((Cmd::Reveal, t("reveal"), "reveal", None));
    }
    if is_obsidian {
        out.push((Cmd::OpenInObsidian, t("open_in_obsidian"), "share", None));
    }
    out.push((Cmd::ChooseFolder, t("cmd_choose_folder"), "folder", None));
    let current = vault
        .as_ref()
        .map(|v| crate::sync::key(&v.root.to_string_lossy()));
    for (i, v) in state.vaults.peek().iter().enumerate() {
        if current.as_deref() == Some(crate::sync::key(&v.path).as_str()) {
            continue;
        }
        out.push((
            Cmd::OpenVault(i),
            trf(lang, "cmd_open_vault", &[&v.name]),
            "folder",
            None,
        ));
    }
    out
}

/// The rows for the current mode and query. `templates` and `hits` come from the
/// component's async loaders (`None` while loading).
pub fn items(
    state: AppState,
    mode: &Mode,
    query: &str,
    templates: Option<&[String]>,
    hits: Option<&[SearchHit]>,
) -> Vec<Item> {
    match mode {
        Mode::Name { template } => vec![Item::Create {
            name: query.trim().to_string(),
            template: template.clone(),
        }],
        Mode::Templates(_) => {
            let Some(list) = templates else {
                return Vec::new();
            };
            let names: Vec<&str> = list.iter().map(|r| notas_core::template_name(r)).collect();
            notas_core::rank_labels(&names, query.trim())
                .into_iter()
                .map(|(i, m)| Item::Template {
                    rel: list[i].clone(),
                    positions: m.positions,
                })
                .collect()
        }
        Mode::Notes => {
            if let Some(q) = command_term(query) {
                let cmds = commands(state);
                let labels: Vec<&str> = cmds.iter().map(|c| c.1.as_str()).collect();
                return notas_core::rank_labels(&labels, q)
                    .into_iter()
                    .map(|(i, m)| {
                        let (cmd, label, icon, keys) = cmds[i].clone();
                        Item::Command {
                            cmd,
                            label,
                            icon,
                            keys,
                            positions: m.positions,
                        }
                    })
                    .collect();
            }
            if search_term(query).is_some() {
                return hits
                    .map(|h| h.iter().cloned().map(Item::Hit).collect())
                    .unwrap_or_default();
            }
            let paths = state.all_paths.peek().clone();
            let recent = state.recent.peek().clone();
            let q = query.trim();
            let mut out: Vec<Item> = notas_core::rank_paths(&paths, q, &recent)
                .into_iter()
                .take(MAX_NOTES)
                .map(|h| Item::Note {
                    path: paths[h.index].clone(),
                    positions: h.positions,
                })
                .collect();
            if !q.is_empty() && !exact_exists(&paths, q) {
                out.push(Item::Create {
                    name: q.to_string(),
                    template: None,
                });
            }
            out
        }
    }
}

fn exact_exists(paths: &[String], name: &str) -> bool {
    let want = notas_core::fold(name.trim().trim_end_matches(".md"));
    paths.iter().any(|p| {
        let no_ext = p.strip_suffix(".md").unwrap_or(p);
        notas_core::fold(no_ext) == want || notas_core::fold(split_path(p).1) == want
    })
}

// ---------------------------------------------------------------------------------------
// loaders

/// The templates of the vault (`None` = no templates folder).
pub async fn load_templates(state: AppState) -> Option<(String, Vec<String>)> {
    let vault = state.vault.peek().clone()?;
    let over = state.settings.peek().templates_folder.clone();
    blocking(move || {
        let folder = vault.templates_folder(&over)?;
        let list = vault.list_templates(&folder);
        Some((folder, list))
    })
    .await
    .flatten()
}

/// Full-text search over the vault: best notes first, each with its first matching line.
pub async fn search_text(state: AppState, query: String) -> Vec<SearchHit> {
    let Some(vault) = state.vault.peek().clone() else {
        return Vec::new();
    };
    if query.trim().is_empty() {
        return Vec::new();
    }
    let pins = state.pins();
    blocking(move || {
        let Ok(list) = vault.list(View::All, &query, &pins) else {
            return Vec::new();
        };
        list.into_iter()
            .take(40)
            .map(|m| {
                let body = vault.read(&m.path).unwrap_or_default();
                let (_, body) = notas_core::split_front_block(&body);
                match notas_core::find_in_text(body, &query, 1).into_iter().next() {
                    Some(h) => SearchHit {
                        path: m.path,
                        line: Some(h.line + 1),
                        snippet: h.snippet,
                        ranges: h.ranges,
                    },
                    None => SearchHit {
                        path: m.path,
                        line: None,
                        snippet: m.preview,
                        ranges: Vec::new(),
                    },
                }
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------
// actions

/// Runs a row. `create` = Ctrl/Shift+Enter (create a note named like the query).
pub fn activate(state: AppState, mode: &Mode, item: Option<Item>, query: &str, create: bool) {
    let q = query.trim().to_string();
    if create
        && *mode == Mode::Notes
        && command_term(query).is_none()
        && search_term(query).is_none()
    {
        if !q.is_empty() {
            close(state, false);
            create_note(state, q, None);
        }
        return;
    }
    let Some(item) = item else { return };
    match item {
        Item::Note { path, .. } => {
            close(state, false);
            open_at(state, path, None);
        }
        Item::Hit(h) => {
            close(state, false);
            open_at(state, h.path, h.line);
        }
        Item::Create { name, template } => {
            close(state, false);
            create_note(state, name, template);
        }
        Item::Command { cmd, .. } => run(state, cmd),
        Item::Template { rel, .. } => match mode {
            Mode::Templates(TemplateUse::Insert) => {
                close(state, false);
                insert_template(state, rel);
            }
            _ => open(
                state,
                Mode::Name {
                    template: Some(rel),
                },
            ),
        },
    }
}

/// Opens a note and, when given, selects a line once it is loaded.
pub fn open_at(state: AppState, path: String, line: Option<usize>) {
    actions::open_note(state, path.clone());
    spawn_app(async move {
        for _ in 0..80 {
            if state.selected.peek().as_deref() == Some(path.as_str()) {
                match line {
                    Some(l) => state.editor().send(EdCmd::GotoLine(l)),
                    None => state.editor().send(EdCmd::Focus),
                }
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    });
}

/// Vault-relative path for a typed name: `a/b` keeps its folders, a bare name goes to the
/// folder for new notes. Each part is sanitized; empty → "Sin título".
fn note_rel(lang: Lang, notes_folder: &str, name: &str) -> String {
    let parts: Vec<String> = name
        .trim()
        .trim_end_matches(".md")
        .split(['/', '\\'])
        .map(|p| notas_core::sanitize_filename(p.trim()))
        .filter(|p| !p.is_empty() && p != "." && p != "..")
        .collect();
    let (folder, stem) = match parts.split_last() {
        Some((last, dirs)) if !dirs.is_empty() => (dirs.join("/"), last.clone()),
        Some((last, _)) => (notes_folder.to_string(), last.clone()),
        None => (notes_folder.to_string(), tr(lang, "untitled").to_string()),
    };
    notas_core::paths::join_rel(&folder, &format!("{stem}.md"))
}

/// Creates a note from the switcher (opening it instead when that path exists), filling
/// the explicit template or the folder's default one.
pub fn create_note(state: AppState, name: String, template: Option<String>) {
    let Some(vault) = state.vault.peek().clone() else {
        actions::toast(state, ToastKind::Error, tr(state.lang(), "no_vault"), None);
        return;
    };
    let lang = state.lang();
    let rel = note_rel(lang, &vault.layout.notes_folder, &name);
    let existing = state
        .all_paths
        .peek()
        .iter()
        .find(|p| p.to_lowercase() == rel.to_lowercase())
        .cloned();
    if let Some(p) = existing {
        open_at(state, p, None);
        return;
    }
    let template = template.or_else(|| {
        notas_core::template_for_folder(&state.settings.peek().folder_templates, &rel)
            .map(str::to_string)
    });
    spawn_app(async move {
        let r = rel.clone();
        let res = blocking(move || {
            let content = match &template {
                Some(t) => {
                    let text = vault.read(t)?.replace("\r\n", "\n");
                    let title = split_path(&r).1.to_string();
                    notas_core::render_template_with(
                        &text,
                        &title,
                        chrono::Local::now().naive_local(),
                        lang,
                        &vault.template_config(),
                    )
                }
                None => String::new(),
            };
            vault.create_note(&r, &content)
        })
        .await;
        match res {
            Some(Ok(rel)) => {
                log::info!("note created from the switcher: {rel}");
                actions::reload(state);
                open_at(state, rel, None);
            }
            Some(Err(e)) => {
                log::error!("creating {rel}: {e}");
                actions::toast(
                    state,
                    ToastKind::Error,
                    trf(lang, "save_failed", &[&e.to_string()]),
                    None,
                );
            }
            None => {}
        }
    });
}

/// Inserts a rendered template at the cursor. Its frontmatter becomes the note's when the
/// note has none; otherwise only its tags are merged.
pub fn insert_template(state: AppState, rel: String) {
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let lang = state.lang();
    let title = {
        let t = state.title.peek().trim().to_string();
        if t.is_empty() {
            state
                .selected
                .peek()
                .as_deref()
                .map(|p| split_path(p).1.to_string())
                .unwrap_or_default()
        } else {
            t
        }
    };
    spawn_app(async move {
        let r = rel.clone();
        let res = blocking(move || {
            vault.read(&r).map(|text| {
                notas_core::render_template_with(
                    &text.replace("\r\n", "\n"),
                    &title,
                    chrono::Local::now().naive_local(),
                    lang,
                    &vault.template_config(),
                )
            })
        })
        .await;
        let rendered = match res {
            Some(Ok(t)) => t,
            Some(Err(e)) => {
                actions::toast(
                    state,
                    ToastKind::Error,
                    trf(lang, "read_failed", &[&e.to_string()]),
                    None,
                );
                return;
            }
            None => return,
        };
        let (front, body) = notas_core::split_front_block(&rendered);
        let tpl_tags = notas_core::frontmatter_tags(&rendered);
        if !front.is_empty() {
            if !state.is_compose() && state.front.peek().is_empty() {
                let mut f = state.front;
                f.set(front.to_string());
                let mut tg = state.tags;
                tg.set(tpl_tags);
            } else if !tpl_tags.is_empty() {
                let mut tags = state.tags.peek().clone();
                for t in tpl_tags {
                    if !tags.contains(&t) {
                        tags.push(t);
                    }
                }
                actions::set_note_tags(state, tags);
            }
        }
        state.editor().send(EdCmd::Insert(body.to_string()));
    });
}

/// Runs an app command.
pub fn run(state: AppState, cmd: Cmd) {
    match cmd {
        Cmd::NewFromTemplate => return open(state, Mode::Templates(TemplateUse::NewNote)),
        Cmd::InsertTemplate => return open(state, Mode::Templates(TemplateUse::Insert)),
        _ => {}
    }
    close(state, false);
    let focus_editor = || state.editor().send(EdCmd::Focus);
    match cmd {
        Cmd::NewFromTemplate | Cmd::InsertTemplate => {}
        Cmd::NewNote => actions::new_note(state, true),
        Cmd::SaveCapture => actions::save_capture(state),
        Cmd::Dictate => actions::toggle_dictation(state),
        Cmd::VoiceNote => actions::toggle_voice_note(state),
        Cmd::Draw => actions::new_drawing(state),
        Cmd::Review => crate::review::open(state),
        Cmd::AddToGlossary => crate::review::add_word(state),
        Cmd::InsertTable => {
            state.editor().send(EdCmd::InsertTable);
        }
        Cmd::ToggleTask => state.editor().send(EdCmd::ToggleTask),
        Cmd::Ai => {
            let mut p = state.popover;
            p.set(Popover::Ai(None));
        }
        Cmd::CycleTheme => {
            actions::cycle_theme(state);
            focus_editor();
        }
        Cmd::ToggleAppearance => {
            let dark = state.dark();
            state.update_settings(|s| {
                s.appearance = if dark {
                    Appearance::Light
                } else {
                    Appearance::Dark
                }
            });
            focus_editor();
        }
        Cmd::Settings => {
            let mut s = state.settings_open;
            s.set(Some(SettingsTab::General));
        }
        Cmd::TemplateSettings => {
            let mut s = state.settings_open;
            s.set(Some(SettingsTab::Notes));
        }
        Cmd::SyncNow => crate::sync::sync_all(state),
        Cmd::SyncSetup => {
            if let Some(v) = state.vault.peek().as_ref() {
                crate::sync::open_for_vault(state, v.root.clone());
            }
        }
        Cmd::Search => actions::on_key(state, "Mod+F"),
        Cmd::ToggleSidebar => actions::toggle_sidebar(state),
        Cmd::ViewAll => actions::set_view(state, View::All),
        Cmd::ViewInbox => actions::set_view(state, View::Inbox),
        Cmd::ViewDaily => actions::set_view(state, View::Daily),
        Cmd::ViewPinned => actions::set_view(state, View::Pinned),
        Cmd::TogglePin => {
            if let Some(p) = state.selected.peek().clone() {
                actions::toggle_pin(state, p);
            }
        }
        Cmd::MoveNote => {
            let mut p = state.popover;
            p.set(Popover::Folder(None));
        }
        Cmd::Reveal => {
            if let Some(p) = state.selected.peek().clone() {
                actions::reveal_note(state, p);
            }
        }
        Cmd::OpenInObsidian => actions::open_in_obsidian(state, state.selected.peek().clone()),
        Cmd::ChooseFolder => actions::choose_folder(state),
        Cmd::OpenVault(i) => {
            let path = state.vaults.peek().get(i).map(|v| v.path.clone());
            if let Some(p) = path {
                actions::open_vault(state, p.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes() {
        assert_eq!(search_term("#red"), Some("red"));
        assert_eq!(search_term("/ red "), Some("red"));
        assert_eq!(search_term("red"), None);
        assert_eq!(command_term("> tema"), Some("tema"));
        assert_eq!(command_term("tema"), None);
    }

    #[test]
    fn names_to_paths() {
        assert_eq!(note_rel(Lang::Es, "", "Ideas"), "Ideas.md");
        assert_eq!(note_rel(Lang::Es, "Inbox", "Ideas.md"), "Inbox/Ideas.md");
        assert_eq!(
            note_rel(Lang::Es, "Inbox", "Clase/Redes/Tema 1"),
            "Clase/Redes/Tema 1.md"
        );
        assert_eq!(note_rel(Lang::Es, "", "../x"), "x.md");
        assert_eq!(note_rel(Lang::Es, "", "  "), "Sin título.md");
        assert_eq!(note_rel(Lang::En, "N", ""), "N/Untitled.md");
        assert_eq!(split_path("a/b/C.md"), ("a/b", "C"));
        assert_eq!(split_path("C.md"), ("", "C"));
    }

    #[test]
    fn exact_names() {
        let p = vec!["Clase/Redes.md".to_string(), "Plan.md".to_string()];
        assert!(exact_exists(&p, "redes"));
        assert!(exact_exists(&p, "clase/redes"));
        assert!(exact_exists(&p, "PLAN.md"));
        assert!(!exact_exists(&p, "pla"));
    }
}
