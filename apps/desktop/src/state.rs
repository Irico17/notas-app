//! UI state: one `Copy` struct of signals shared through the context.

use std::sync::Arc;
use std::time::Instant;

use dioxus::prelude::*;
use notas_core::{Destination, Lang, NoteMeta, Settings, Theme, VaultInfo, View};

/// Counts shown in the sidebar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    pub inbox: usize,
    pub daily: usize,
    pub pinned: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// Action button of a toast.
#[derive(Debug, Clone, PartialEq)]
pub enum ToastAction {
    /// Restore a trashed note: (path inside `.trash/`, original vault-relative path).
    UndoTrash(String, String),
    /// Put a moved note back: (current path, previous path).
    UndoMove(String, String),
    /// Open a just-saved note.
    Open(String),
    /// The open note changed on disk: overwrite it with the editor's text.
    KeepMine(String),
    /// The open note changed on disk: load the disk version into the editor.
    LoadDisk(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub text: String,
    pub actions: Vec<(String, ToastAction)>,
    /// Stays until an action or the close button.
    pub sticky: bool,
}

/// Open popover (only one at a time).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Popover {
    #[default]
    None,
    /// Destination menu (compose) — `true` shows the "append to" note picker.
    Dest(bool),
    /// Note menu (editing an existing note).
    NoteMenu,
    /// Notes that use the open document.
    DocNotes,
    /// Folder picker for the open note, or for a note of the list at (x, y).
    Folder(Option<(String, f64, f64)>),
    /// AI actions; `Some(kind)` shows the text prompt for Ask / Translate.
    Ai(Option<AiPrompt>),
    /// Context menu of a list item at (x, y).
    Item(String, f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiPrompt {
    Ask,
    Translate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SaveState {
    /// Nothing pending.
    #[default]
    Saved,
    /// Changes waiting for the autosave timer or being written.
    Saving,
    /// Last write failed.
    Error,
    /// The file changed on disk while there were unsaved edits: waiting for the user.
    Conflict,
}

/// Live dictation state.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Dictation {
    #[default]
    Idle,
    /// Opening the microphone.
    Starting(u64),
    /// Listening since `Instant`.
    Recording { id: u64, since: Instant },
    /// Waiting for the last final / the audio.
    Stopping(u64),
}

impl Dictation {
    pub fn id(&self) -> Option<u64> {
        match self {
            Dictation::Idle => None,
            Dictation::Starting(id) | Dictation::Stopping(id) | Dictation::Recording { id, .. } => {
                Some(*id)
            }
        }
    }
    pub fn active(&self) -> bool {
        !matches!(self, Dictation::Idle)
    }
}

/// Model download card state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelUi {
    /// Card visible over the editor.
    pub card: bool,
    pub downloading: bool,
    pub done: u64,
    pub total: u64,
    pub error: Option<String>,
    /// Start dictation when the download finishes.
    pub then_dictate: bool,
}

/// AI request/result state.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum AiUi {
    #[default]
    Idle,
    Running {
        id: u64,
        label: String,
    },
    Result {
        label: String,
        text: String,
        title_tags: bool,
        on_selection: bool,
    },
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Appearance,
    Notes,
    Voice,
    Ai,
    Sync,
    About,
}

/// Sync state of one synced folder (key: the folder as stored in the settings).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FolderSync {
    /// Last status read (no network).
    pub status: Option<notas_sync::SyncStatus>,
    /// A sync is running.
    pub running: bool,
    /// Last sync error (kind and localized message), cleared by a successful sync.
    pub error: Option<(notas_sync::ErrorKind, String)>,
    /// Conflict copies written by the last sync.
    pub conflicts: Vec<String>,
}

/// What the "Sincronizar con GitHub" sheet is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetBusy {
    Status,
    Create,
    Connect,
    Disconnect,
}

/// The GitHub account the sync can use.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyncAccount {
    pub git: bool,
    /// GitHub CLI installed and logged in.
    pub gh: bool,
    pub gh_user: Option<String>,
    /// A token is stored in the keyring.
    pub token: bool,
}

/// The "Sincronizar con GitHub" sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncSheet {
    /// Vault the folder belongs to (the subfolder picker stays inside it).
    pub vault: std::path::PathBuf,
    /// Folder to sync.
    pub folder: std::path::PathBuf,
    pub status: Option<notas_sync::SyncStatus>,
    pub busy: Option<SheetBusy>,
    pub error: Option<(notas_sync::ErrorKind, String)>,
    /// Repositories of the account (for "Conectar"), once asked.
    pub repos: Option<Result<Vec<notas_sync::RemoteRepo>, String>>,
    /// Obsidian on this computer and the folder's vault id there (read with the status).
    pub obsidian: Option<(crate::obsidian::ObsidianApp, Option<String>)>,
}

/// The "Clonar desde GitHub" sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct CloneSheet {
    /// URL or `owner/repo`.
    pub remote: String,
    /// Folder the clone goes into.
    pub parent: String,
    /// Name of the new folder.
    pub name: String,
    /// The user typed the name (else it follows the repository).
    pub name_edited: bool,
    /// "Bóveda de Obsidian" (else "Solo carpeta de notas").
    pub as_obsidian: bool,
    /// Open it in Obsidian when done.
    pub open_obsidian: bool,
    /// Sync interval in minutes (0 = manual).
    pub interval: u32,
    /// Make it the current vault in Notas.
    pub open_here: bool,
    pub running: bool,
    pub progress: Option<(notas_sync::ClonePhase, u8)>,
    pub error: Option<(notas_sync::ErrorKind, String)>,
    pub repos: Option<Result<Vec<notas_sync::RemoteRepo>, String>>,
    pub filter: String,
    /// Obsidian on this computer (read when the sheet opens).
    pub obsidian: Option<crate::obsidian::ObsidianApp>,
}

/// Result note of a manual update check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateNote {
    UpToDate,
    Failed,
}

/// Update notice state (see `update.rs`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpdateUi {
    pub checking: bool,
    /// A newer release exists.
    pub available: Option<crate::update::Release>,
    /// The banner was closed for this session (the tray item stays).
    pub dismissed: bool,
    /// Installer download in progress (done, total bytes).
    pub download: Option<(u64, u64)>,
    pub error: Option<String>,
    pub note: Option<UpdateNote>,
}

/// Microphone test in settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MicTest {
    pub running: bool,
    pub level: f32,
    pub text: String,
    pub error: Option<String>,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub editor_co: Coroutine<crate::editor::EdCmd>,
    pub shell_co: Coroutine<crate::shell::ShellCmd>,
    pub hotkey_handle: Signal<Option<dioxus::desktop::ShortcutHandle>>,
    pub settings: Signal<Settings>,
    pub system_dark: Signal<bool>,
    pub system_lang: Signal<Lang>,

    pub vaults: Signal<Vec<VaultInfo>>,
    pub vault: Signal<Option<Arc<notas_core::Vault>>>,
    pub view: Signal<View>,
    pub query_input: Signal<String>,
    pub query: Signal<String>,
    pub notes: Signal<Vec<NoteMeta>>,
    pub all_paths: Signal<Vec<String>>,
    pub counts: Signal<Counts>,
    pub list_loading: Signal<bool>,
    pub reload: Signal<u64>,

    /// Note being edited; `None` = compose mode (new capture).
    pub selected: Signal<Option<String>>,
    /// Current editor text (mirror of CodeMirror).
    pub doc: Signal<String>,
    /// Frontmatter block (`---…---\n`) of the open note, kept out of the editor and written back.
    pub front: Signal<String>,
    pub title: Signal<String>,
    /// Title as loaded (edit mode) to detect renames.
    pub title_orig: Signal<String>,
    pub tags: Signal<Vec<String>>,
    /// Disk state of the open note when loaded / last written (external edit detection).
    pub disk: Signal<Option<crate::disk::DiskStamp>>,
    /// Bumped whenever `disk` is replaced (lets slow checks notice they are stale).
    pub disk_gen: Signal<u64>,
    /// Hash of the disk version already reported as a conflict (one toast per version).
    pub conflict: Signal<Option<u64>>,
    /// `created` time of the open note (first block of the time margin).
    pub created: Signal<Option<chrono::NaiveDateTime>>,
    /// Fingerprint of the vault (without the open note) at the last list reload.
    pub vault_stamp: Signal<Option<(Option<String>, u64)>>,
    pub dest: Signal<Destination>,
    /// Folder chosen for the new note being written: (vault, folder); `None` uses the vault's.
    pub compose_folder: Signal<Option<(String, String)>>,
    /// Compose draft kept while looking at other notes: (text, title, tags).
    pub draft: Signal<Option<(String, String, Vec<String>)>>,
    pub save_state: Signal<SaveState>,
    pub autosave_gen: Signal<u64>,
    pub editor_ready: Signal<bool>,

    pub popover: Signal<Popover>,
    pub settings_open: Signal<Option<SettingsTab>>,
    pub side_open: Signal<bool>,
    pub pane_editor: Signal<bool>,
    pub toasts: Signal<Vec<Toast>>,

    pub dictation: Signal<Dictation>,
    /// The running session is a voice note (audio card + transcription), not plain dictation.
    pub voice_note: Signal<bool>,
    /// The whiteboard is open over the editor.
    pub board_open: Signal<bool>,
    /// The document open beside the note.
    pub doc_view: Signal<Option<crate::docs::DocView>>,
    pub level: Signal<f32>,
    pub elapsed: Signal<u64>,
    pub model: Signal<ModelUi>,
    pub ai: Signal<AiUi>,
    /// (on selection, title+tags, source text) of the last AI request.
    pub ai_ctx: Signal<(bool, bool, String)>,
    pub ai_test: Signal<Option<Result<String, String>>>,
    pub mic_test: Signal<MicTest>,
    pub hotkey_error: Signal<Option<String>>,

    /// Synced folders: settings key → state.
    pub sync: Signal<std::collections::BTreeMap<String, FolderSync>>,
    pub sync_sheet: Signal<Option<SyncSheet>>,
    pub sync_account: Signal<Option<SyncAccount>>,
    pub clone_sheet: Signal<Option<CloneSheet>>,
    /// No vault was configured when the app started (fresh install): show the welcome card.
    pub first_run: Signal<bool>,
    pub update: Signal<UpdateUi>,

    /// Quick switcher / command palette (`None` = closed).
    pub palette: Signal<Option<crate::palette::Palette>>,
    /// Notes opened in this session, most recent first (quick switcher boost).
    pub recent: Signal<Vec<String>>,
}

impl AppState {
    pub fn editor(&self) -> Coroutine<crate::editor::EdCmd> {
        self.editor_co
    }

    pub fn shell(&self) -> Coroutine<crate::shell::ShellCmd> {
        self.shell_co
    }

    pub fn lang(&self) -> Lang {
        let sys = (self.system_lang)();
        match self.settings.read().lang {
            notas_core::UiLang::Es => Lang::Es,
            notas_core::UiLang::En => Lang::En,
            notas_core::UiLang::Auto => sys,
        }
    }

    pub fn dark(&self) -> bool {
        match self.settings.read().appearance {
            notas_core::Appearance::Light => false,
            notas_core::Appearance::Dark => true,
            notas_core::Appearance::System => (self.system_dark)(),
        }
    }

    pub fn theme(&self) -> Theme {
        self.settings.read().theme
    }

    /// Edit settings and persist them.
    pub fn update_settings(&self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.settings;
        let mut w = s.write();
        f(&mut w);
        crate::prefs::save_settings(&w);
    }

    pub fn vault_key(&self) -> Option<String> {
        self.vault
            .read()
            .as_ref()
            .map(|v| v.root.display().to_string())
    }

    pub fn pins(&self) -> Vec<String> {
        match self.vault_key() {
            Some(k) => self.settings.read().pins_for(&k).to_vec(),
            None => Vec::new(),
        }
    }

    pub fn is_compose(&self) -> bool {
        self.selected.read().is_none()
    }
}

pub fn use_app() -> AppState {
    use_context::<AppState>()
}
