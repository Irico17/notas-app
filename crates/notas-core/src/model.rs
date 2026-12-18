//! Plain data types shared by every module (and by the desktop app and the plugin).

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// Where a capture goes.
///
/// Serialized as `"new"`, `"daily"`, `"inbox"` or `{"append": "path/to/note.md"}`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "DestinationRepr", into = "DestinationRepr")]
pub enum Destination {
    /// A new file named after the title (or the first line).
    #[default]
    NewNote,
    /// Appended to today's daily note (created if missing).
    Daily,
    /// Appended to the inbox file (`Bandeja.md` / `Inbox.md`).
    Inbox,
    /// Appended to an existing note (vault-relative path, `/` separators).
    Append {
        /// Vault-relative path of the target note (`.md` optional).
        path: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum DestinationRepr {
    New,
    Daily,
    Inbox,
    Append(String),
}

impl From<DestinationRepr> for Destination {
    fn from(r: DestinationRepr) -> Self {
        match r {
            DestinationRepr::New => Destination::NewNote,
            DestinationRepr::Daily => Destination::Daily,
            DestinationRepr::Inbox => Destination::Inbox,
            DestinationRepr::Append(path) => Destination::Append { path },
        }
    }
}

impl From<Destination> for DestinationRepr {
    fn from(d: Destination) -> Self {
        match d {
            Destination::NewNote => DestinationRepr::New,
            Destination::Daily => DestinationRepr::Daily,
            Destination::Inbox => DestinationRepr::Inbox,
            Destination::Append { path } => DestinationRepr::Append(path),
        }
    }
}

/// What the user captured.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Capture {
    /// Optional explicit title (used as file name for new notes).
    pub title: Option<String>,
    /// Markdown body as typed (CRLF is normalized when composing).
    pub body: String,
    /// Tags without `#` (a leading `#` is tolerated and stripped).
    pub tags: Vec<String>,
    /// Local time of the capture.
    pub at: NaiveDateTime,
}

impl Capture {
    /// A capture with just a body at the given time.
    pub fn new(body: impl Into<String>, at: NaiveDateTime) -> Self {
        Capture {
            title: None,
            body: body.into(),
            tags: Vec::new(),
            at,
        }
    }
}

/// Where each thing goes inside the vault (vault-relative paths with `/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultLayout {
    /// Folder for new notes; `""` is the vault root.
    pub notes_folder: String,
    /// Inbox file, e.g. `"Bandeja.md"`.
    pub inbox_file: String,
    /// Daily notes folder (from `.obsidian/daily-notes.json`); `""` is the root.
    pub daily_folder: String,
    /// moment.js format of daily note names, default `"YYYY-MM-DD"` (may contain `/`).
    pub daily_format: String,
    /// Attachments folder (Obsidian `attachmentFolderPath`): `""` root, `"./x"` relative to the note.
    pub attachments_folder: String,
}

impl Default for VaultLayout {
    fn default() -> Self {
        VaultLayout::for_lang(Lang::Es)
    }
}

impl VaultLayout {
    /// Default layout for a plain folder (no Obsidian config) in the given language.
    pub fn for_lang(lang: Lang) -> Self {
        VaultLayout {
            notes_folder: String::new(),
            inbox_file: lang.inbox_file().to_string(),
            daily_folder: String::new(),
            daily_format: "YYYY-MM-DD".to_string(),
            attachments_folder: String::new(),
        }
    }
}

/// How a [`WritePlan`] must be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WriteMode {
    /// Create a new file with `content` (the path is guaranteed free by the `exists` callback).
    Create,
    /// Append `content` at the end of the existing file, after
    /// [`append_separator`](crate::append_separator) of the current text.
    Append,
}

/// The result of [`plan_capture`](crate::plan_capture): what to write and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritePlan {
    /// Vault-relative path with `/`.
    pub path: String,
    /// Create or append.
    pub mode: WriteMode,
    /// Full file text (create) or the block to append (append). Always ends with `\n`.
    pub content: String,
}

/// Everything the notes list needs about one note.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteMeta {
    /// Vault-relative path with `/`.
    pub path: String,
    /// Frontmatter `title`, else the first H1, else the file name.
    pub title: String,
    /// First meaningful text without Markdown syntax (≤ 140 chars).
    pub preview: String,
    /// Modification time, ms since the Unix epoch.
    pub modified_ms: i64,
    /// Frontmatter tags then inline `#tags` (no `#`, deduplicated).
    pub tags: Vec<String>,
    /// Embeds an audio file (`![[x.webm]]`, ...).
    pub has_audio: bool,
    /// Embeds an image (`![[x.png]]`, `![](x.png)`, ...).
    pub has_image: bool,
    /// Number of `- [ ]` tasks.
    pub tasks_open: u32,
    /// Number of `- [x]` tasks.
    pub tasks_done: u32,
    /// Set by [`Vault::list`](crate::Vault) from the pins list.
    pub pinned: bool,
}

/// Notes list filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    /// Every note.
    #[default]
    All,
    /// The inbox file (and legacy inbox).
    Inbox,
    /// Daily notes (inside the daily folder, name matching the daily format).
    Daily,
    /// Pinned notes only.
    Pinned,
}

/// Content language (file names, month/day names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    /// Spanish (default).
    #[default]
    Es,
    /// English.
    En,
}

impl Lang {
    /// From a locale tag such as `"es-PE"`, `"en_US.UTF-8"`, `"es"`; anything not Spanish is English.
    pub fn from_locale(tag: &str) -> Lang {
        if tag.trim().to_ascii_lowercase().starts_with("es") {
            Lang::Es
        } else {
            Lang::En
        }
    }

    /// Default inbox file name.
    pub fn inbox_file(self) -> &'static str {
        match self {
            Lang::Es => "Bandeja.md",
            Lang::En => "Inbox.md",
        }
    }

    /// Word used for automatic note names ("Nota 2026-01-02 1030").
    pub fn note_word(self) -> &'static str {
        match self {
            Lang::Es => "Nota",
            Lang::En => "Note",
        }
    }
}

/// An Obsidian vault known to the Obsidian app (from `obsidian.json`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultInfo {
    /// Absolute path as stored by Obsidian.
    pub path: String,
    /// Folder name.
    pub name: String,
    /// Whether Obsidian had it open last time.
    pub open: bool,
    /// Last-opened timestamp (ms) as stored by Obsidian, 0 if unknown.
    pub ts: i64,
}
