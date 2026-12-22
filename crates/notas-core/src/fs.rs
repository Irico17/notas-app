//! Disk operations (feature `fs`): the [`Vault`], vault detection and settings files.
//!
//! Safety rules: every write of a whole file is atomic (temp file + rename in the same
//! folder); appends only add bytes at the end; deletes move to `<vault>/.trash/` like
//! Obsidian; paths are vault-relative and can never escape the vault.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::attach::{
    document_link, embed_link, join_within, link_style_from_obsidian, percent_decode, resolve_link,
    LinkStyle, NoteMove,
};
use crate::compose::{append_separator, apply_append, plan_capture, render_template};
use crate::links::{rename_wikilinks, rewrite_link_paths, LinkRename};
use crate::meta::{file_stem, note_meta};
use crate::model::{Capture, Destination, Lang, NoteMeta, VaultInfo, VaultLayout, View, WriteMode};
use crate::paths::{
    join_rel, moment_matches, normalize_rel, parent_rel, sanitize_filename, with_md,
};
use crate::search::search;
use crate::settings::Settings;
use crate::vault::{daily_template_from_obsidian, layout_from_obsidian, parse_obsidian_vaults};

/// Errors of disk operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Underlying I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Empty, absolute or escaping (`..`) vault-relative path.
    #[error("invalid path: {0}")]
    InvalidPath(String),
    /// The file does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// The file appeared while creating it (never overwritten).
    #[error("already exists: {0}")]
    AlreadyExists(String),
}

/// Result of disk operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Legacy inbox names from Captura, kept if present.
const LEGACY_INBOX: [&str; 2] = ["Capturas rapidas.md", "Quick captures.md"];

/// Writes `bytes` to `path` atomically: temp file in the same folder, fsync, rename.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| Error::InvalidPath(path.display().to_string()))?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.notas-tmp", std::process::id()));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(Error::from)
}

/// Like [`atomic_write`] but fails with [`Error::AlreadyExists`] instead of replacing a file.
fn atomic_create(path: &Path, bytes: &[u8]) -> Result<()> {
    if path.exists() {
        return Err(Error::AlreadyExists(path.display().to_string()));
    }
    atomic_write(path, bytes)
}

fn ms(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Splits `name.ext` into a safe stem and a lowercase extension.
fn split_name(name: &str) -> (String, String) {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() && e.len() <= 8 => (s, e),
        _ => (name, ""),
    };
    let ext: String = ext
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    (crate::paths::sanitize_filename(stem), ext)
}

/// An open vault (an Obsidian vault or a plain folder of Markdown files).
#[derive(Debug, Clone)]
pub struct Vault {
    /// Absolute root folder.
    pub root: PathBuf,
    /// Where things go (from `.obsidian/*.json` when present).
    pub layout: VaultLayout,
    /// Language for file names and dates.
    pub lang: Lang,
    /// Daily-note template (vault-relative) from `daily-notes.json`, used when creating one.
    pub daily_template: Option<String>,
    /// How new embeds are written (`useMarkdownLinks` / `newLinkFormat` from `app.json`).
    pub links: LinkStyle,
    /// What was parsed from the notes already read, valid while size and time match.
    cache: MetaCache,
}

type MetaCache = Arc<Mutex<HashMap<String, Cached>>>;

/// What the lists and the review need from one note.
#[derive(Debug)]
struct Cached {
    len: u64,
    mtime: Option<SystemTime>,
    meta: NoteMeta,
    cards: Vec<crate::cards::Card>,
}

/// A `.md` file found by a walk.
struct Found {
    rel: String,
    path: PathBuf,
    len: u64,
    mtime: Option<SystemTime>,
}

/// Everything the main window lists, from one walk of the vault (see [`Vault::overview`]).
#[derive(Debug, Clone, Default)]
pub struct Overview {
    /// Notes of the requested view and query, ordered like [`Vault::list`].
    pub notes: Vec<NoteMeta>,
    /// Every note path, pinned first, then newest first.
    pub paths: Vec<String>,
    /// Notes in the vault.
    pub all: usize,
    /// Notes in the inbox view.
    pub inbox: usize,
    /// Daily notes.
    pub daily: usize,
    /// Pinned notes.
    pub pinned: usize,
}

/// Runs `f` over `items` on a few threads (file reads wait on the disk and the antivirus),
/// keeping the order.
fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8);
    if items.len() < 32 || threads < 2 {
        return items.iter().map(f).collect();
    }
    let size = items.len().div_ceil(threads);
    std::thread::scope(|s| {
        let f = &f;
        let jobs: Vec<_> = items
            .chunks(size)
            .map(|c| s.spawn(move || c.iter().map(f).collect::<Vec<R>>()))
            .collect();
        jobs.into_iter()
            .flat_map(|j| match j.join() {
                Ok(v) => v,
                Err(p) => std::panic::resume_unwind(p),
            })
            .collect()
    })
}

impl Vault {
    /// Opens (creating the folder if missing) a vault, reading `.obsidian/daily-notes.json`
    /// and `.obsidian/app.json` if present.
    ///
    /// Inbox: an existing `Bandeja.md` or `Inbox.md` (root first, then the notes folder) is
    /// used whatever the language, then a legacy Captura inbox (`Capturas rapidas.md`,
    /// `Quick captures.md`); only when none exists the language default is used.
    pub fn open(root: impl Into<PathBuf>, lang: Lang) -> Result<Vault> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        let obs = root.join(".obsidian");
        let daily = fs::read_to_string(obs.join("daily-notes.json")).ok();
        let app = fs::read_to_string(obs.join("app.json")).ok();
        let mut layout = layout_from_obsidian(daily.as_deref(), app.as_deref(), lang);
        if !attachment_folder_set(app.as_deref()) {
            // No Obsidian setting: an existing "Adjuntos" / "Attachments" folder, else the root.
            if let Some(dir) = DEFAULT_ATTACHMENT_DIRS
                .iter()
                .find(|d| root.join(d).is_dir())
            {
                layout.attachments_folder = (*dir).to_string();
            }
        }
        let other = match lang {
            Lang::Es => Lang::En,
            Lang::En => Lang::Es,
        };
        let names = [lang.inbox_file(), other.inbox_file()]
            .into_iter()
            .chain(LEGACY_INBOX);
        let folders = [String::new(), layout.notes_folder.clone()];
        let existing = names
            .flat_map(|n| folders.iter().map(move |f| join_rel(f, n)))
            .find(|rel| root.join(rel).is_file());
        if let Some(rel) = existing {
            layout.inbox_file = rel;
        }
        Ok(Vault {
            links: link_style_from_obsidian(app.as_deref()),
            daily_template: daily_template_from_obsidian(daily.as_deref()),
            root,
            layout,
            lang,
            cache: MetaCache::default(),
        })
    }

    /// Applies the user's overrides (empty = keep the detected value): the inbox file and
    /// the folder for new notes, both vault-relative.
    pub fn apply_overrides(&mut self, inbox_file: &str, new_note_folder: &str) {
        let inbox = normalize_rel(inbox_file.trim());
        if !inbox.is_empty() {
            self.layout.inbox_file = with_md(&inbox);
        }
        let folder = normalize_rel(new_note_folder.trim());
        if !folder.is_empty() {
            self.layout.notes_folder = folder;
        }
    }

    /// Whether the folder is an Obsidian vault (has `.obsidian/`).
    pub fn is_obsidian(&self) -> bool {
        self.root.join(".obsidian").is_dir()
    }

    /// Absolute path of a vault-relative path; rejects empty, absolute, `..` and `:` paths.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf> {
        let clean = rel.replace('\\', "/");
        let p = Path::new(&clean);
        let ok = !clean.trim().is_empty()
            && !clean.contains(':')
            && p.components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if !ok {
            return Err(Error::InvalidPath(rel.to_string()));
        }
        Ok(self.root.join(p))
    }

    /// Saves a capture and returns the vault-relative path written.
    pub fn save(&self, dest: &Destination, cap: &Capture) -> Result<String> {
        let exists = |rel: &str| self.resolve(rel).map(|p| p.exists()).unwrap_or(false);
        let plan = plan_capture(&self.layout, dest, cap, self.lang, &exists);
        let path = self.resolve(&plan.path)?;
        match plan.mode {
            WriteMode::Create => {
                let mut content = plan.content;
                if *dest == Destination::Daily {
                    let template = self
                        .daily_template
                        .as_deref()
                        .and_then(|t| self.resolve(t).ok())
                        .and_then(|t| fs::read_to_string(t).ok());
                    if let Some(t) = template {
                        let rendered = render_template(
                            &t.replace("\r\n", "\n"),
                            file_stem(&plan.path),
                            cap.at,
                            self.lang,
                        );
                        content = apply_append(&rendered, &content);
                    }
                }
                atomic_create(&path, content.as_bytes())?;
            }
            WriteMode::Append => {
                let existing = fs::read(&path)?;
                let sep = append_separator(&String::from_utf8_lossy(&existing));
                let mut f = fs::OpenOptions::new().append(true).open(&path)?;
                f.write_all(format!("{sep}{}", plan.content).as_bytes())?;
                f.sync_all()?;
            }
        }
        Ok(plan.path)
    }

    /// Vault-relative paths of every `.md` file (hidden folders like `.obsidian`, `.trash`,
    /// `.git` are skipped), sorted case-insensitively.
    pub fn note_paths(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        walk(&self.root, "", &mut |rel, _| {
            if rel.to_ascii_lowercase().ends_with(".md") {
                out.push(rel.to_string());
            }
        })?;
        out.sort_by_key(|p| p.to_lowercase());
        Ok(out)
    }

    /// Template settings from `.obsidian/templates.json` (defaults when missing).
    pub fn template_config(&self) -> crate::templates::TemplateConfig {
        let json = fs::read_to_string(self.root.join(".obsidian").join("templates.json")).ok();
        crate::templates::templates_config_from_obsidian(json.as_deref())
    }

    /// Vault-relative folders (hidden ones skipped) up to `depth` levels, sorted.
    pub fn folders(&self, depth: usize) -> Vec<String> {
        fn go(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
            if depth == 0 {
                return;
            }
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let rel = join_rel(prefix, &name);
                go(&e.path(), &rel, depth - 1, out);
                out.push(rel);
            }
        }
        let mut out = Vec::new();
        go(&self.root, "", depth, &mut out);
        out.sort_by_key(|p| p.to_lowercase());
        out
    }

    /// The templates folder: `override_folder` if set, else Obsidian's `templates.json`
    /// folder, else a folder named like `Plantillas` / `Templates` (up to 3 levels deep).
    /// Only existing folders are returned.
    pub fn templates_folder(&self, override_folder: &str) -> Option<String> {
        let exists = |rel: &str| self.resolve(rel).is_ok_and(|p| p.is_dir());
        let o = normalize_rel(override_folder.trim());
        if !o.is_empty() {
            return exists(&o).then_some(o);
        }
        if let Some(f) = self.template_config().folder.filter(|f| exists(f)) {
            return Some(f);
        }
        crate::templates::detect_templates_folder(&self.folders(3))
    }

    /// Templates (vault-relative `.md` paths) inside `folder`, sorted by name.
    pub fn list_templates(&self, folder: &str) -> Vec<String> {
        let folder = normalize_rel(folder);
        let Ok(dir) = self.resolve(&folder) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let _ = walk(&dir, &folder, &mut |rel, _| {
            if rel.to_ascii_lowercase().ends_with(".md") {
                out.push(rel.to_string());
            }
        });
        out.sort_by_key(|p| p.to_lowercase());
        out
    }

    /// Creates a note at the first free variant of `rel` (`name 2.md`...), creating parent
    /// folders. Returns the path written.
    pub fn create_note(&self, rel: &str, content: &str) -> Result<String> {
        let rel = self.free_rel(&with_md(&normalize_rel(rel)), None)?;
        atomic_create(&self.resolve(&rel)?, content.as_bytes())?;
        Ok(rel)
    }

    /// A cheap fingerprint of the notes on disk (paths, sizes and modification times of every
    /// `.md`, hidden folders skipped). It changes when a note is added, removed, renamed or
    /// edited by any program. `skip` leaves one note out (e.g. the one open in the editor).
    pub fn scan_stamp(&self, skip: Option<&str>) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for f in self.found().unwrap_or_default() {
            if skip == Some(f.rel.as_str()) {
                continue;
            }
            f.rel.hash(&mut h);
            f.len.hash(&mut h);
            f.mtime.hash(&mut h);
        }
        h.finish()
    }

    fn in_view(&self, rel: &str, view: View, pins: &[String]) -> bool {
        match view {
            View::All => true,
            View::Pinned => pins.iter().any(|p| p == rel),
            View::Inbox => rel.eq_ignore_ascii_case(&normalize_rel(&self.layout.inbox_file)),
            View::Daily => {
                let folder = normalize_rel(&self.layout.daily_folder);
                let inner = if folder.is_empty() {
                    Some(rel)
                } else {
                    rel.strip_prefix(folder.as_str())
                        .and_then(|r| r.strip_prefix('/'))
                };
                let fmt = if self.layout.daily_format.trim().is_empty() {
                    "YYYY-MM-DD"
                } else {
                    &self.layout.daily_format
                };
                inner.is_some_and(|r| moment_matches(fmt, &r[..r.len() - 3]))
            }
        }
    }

    /// Every `.md` file with its size and time, taken from the directory listing (no file is
    /// opened, which on Windows costs an antivirus scan each).
    fn found(&self) -> Result<Vec<Found>> {
        let mut out = Vec::new();
        walk_entries(&self.root, "", &mut |rel, entry| {
            if !rel.to_ascii_lowercase().ends_with(".md") {
                return;
            }
            let Ok(meta) = entry.metadata() else { return };
            out.push(Found {
                rel: rel.to_string(),
                path: entry.path(),
                len: meta.len(),
                mtime: meta.modified().ok(),
            });
        })?;
        Ok(out)
    }

    /// Metadata of `files`, reading only the ones that changed since the last time.
    fn metas(&self, files: &[Found], pins: &[String]) -> Vec<NoteMeta> {
        let known: Vec<Option<NoteMeta>> = {
            let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            files
                .iter()
                .map(|f| {
                    cache
                        .get(&f.rel)
                        .filter(|c| c.len == f.len && c.mtime == f.mtime)
                        .map(|c| c.meta.clone())
                })
                .collect()
        };
        let missing: Vec<&Found> = files
            .iter()
            .zip(&known)
            .filter(|(_, k)| k.is_none())
            .map(|(f, _)| f)
            .collect();
        let read = parallel(&missing, |f| {
            let bytes = fs::read(&f.path).ok()?;
            let text = String::from_utf8_lossy(&bytes);
            Some((
                note_meta(&f.rel, &text, f.mtime.map_or(0, ms)),
                crate::cards::cards(&text),
            ))
        });
        let read: Vec<Option<NoteMeta>> = {
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            missing
                .iter()
                .zip(read)
                .map(|(f, r)| {
                    let (meta, cards) = r?;
                    let c = Cached {
                        len: f.len,
                        mtime: f.mtime,
                        meta: meta.clone(),
                        cards,
                    };
                    cache.insert(f.rel.clone(), c);
                    Some(meta)
                })
                .collect()
        };
        let mut read = read.into_iter();
        known
            .into_iter()
            .filter_map(|k| k.or_else(|| read.next().flatten()))
            .map(|mut m| {
                m.pinned = pins.contains(&m.path);
                m
            })
            .collect()
    }

    /// Orders `metas` (see [`Vault::list`]); a query reads the notes' text.
    fn order(&self, mut metas: Vec<NoteMeta>, query: &str) -> Vec<NoteMeta> {
        metas.sort_by(|a, b| {
            b.modified_ms
                .cmp(&a.modified_ms)
                .then_with(|| a.path.cmp(&b.path))
        });
        if query.trim().is_empty() {
            metas.sort_by_key(|m| !m.pinned); // stable: keeps newest first inside each group
            return metas;
        }
        let bodies: HashMap<String, String> = parallel(&metas, |m| {
            let bytes = fs::read(self.root.join(&m.path)).unwrap_or_default();
            (m.path.clone(), String::from_utf8_lossy(&bytes).into_owned())
        })
        .into_iter()
        .collect();
        let order = search(&metas, &|p| bodies.get(p).cloned(), query);
        let mut slots: Vec<Option<NoteMeta>> = metas.into_iter().map(Some).collect();
        order.into_iter().filter_map(|i| slots[i].take()).collect()
    }

    /// Notes of a view. Without a query: pinned first (newest first), then newest first.
    /// With a query: ordered by [`search`] relevance (ties newest first).
    pub fn list(&self, view: View, query: &str, pins: &[String]) -> Result<Vec<NoteMeta>> {
        let mut files = self.found()?;
        files.retain(|f| self.in_view(&f.rel, view, pins));
        Ok(self.order(self.metas(&files, pins), query))
    }

    /// The list of a view plus the counts and paths of the whole vault, in one walk.
    pub fn overview(&self, view: View, query: &str, pins: &[String]) -> Result<Overview> {
        let files = self.found()?;
        {
            // Forget deleted and renamed notes.
            let live: std::collections::HashSet<&str> =
                files.iter().map(|f| f.rel.as_str()).collect();
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            cache.retain(|k, _| live.contains(k.as_str()));
        }
        let all = self.order(self.metas(&files, pins), "");
        let count = |v: View| {
            all.iter()
                .filter(|m| self.in_view(&m.path, v, pins))
                .count()
        };
        let (inbox, daily, pinned) = (count(View::Inbox), count(View::Daily), count(View::Pinned));
        let paths = all.iter().map(|m| m.path.clone()).collect();
        let total = all.len();
        let mut notes = all;
        notes.retain(|m| self.in_view(&m.path, view, pins));
        if !query.trim().is_empty() {
            notes = self.order(notes, query);
        }
        Ok(Overview {
            notes,
            paths,
            all: total,
            inbox,
            daily,
            pinned,
        })
    }

    /// Study cards (`term::meaning`) of every note outside `skip_folder` (the templates), with
    /// the note each comes from.
    pub fn cards(&self, skip_folder: Option<&str>) -> Result<Vec<(String, crate::cards::Card)>> {
        let mut files = self.found()?;
        if let Some(d) = skip_folder.filter(|d| !d.is_empty()) {
            files.retain(|f| !f.rel.starts_with(&format!("{d}/")));
        }
        self.metas(&files, &[]); // fills the cache with what changed
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        Ok(files
            .into_iter()
            .filter_map(|f| cache.get(&f.rel).map(|c| (f.rel, c.cards.clone())))
            .flat_map(|(rel, cs)| cs.into_iter().map(move |c| (rel.clone(), c)))
            .collect())
    }

    /// Reads a note (or any text file) of the vault.
    pub fn read(&self, rel: &str) -> Result<String> {
        let path = self.resolve(rel)?;
        match fs::read(&path) {
            Ok(b) => Ok(String::from_utf8_lossy(&b).into_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(Error::NotFound(rel.to_string()))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Replaces (or creates) a file atomically, creating parent folders.
    pub fn write(&self, rel: &str, content: &str) -> Result<()> {
        atomic_write(&self.resolve(rel)?, content.as_bytes())
    }

    /// First free variant of `rel`: itself, then `name 2.ext`, `name 3.ext`...
    /// (`except` is treated as free: the file being renamed may keep its own name).
    fn free_rel(&self, rel: &str, except: Option<&Path>) -> Result<String> {
        let (parent, name) = match rel.rsplit_once('/') {
            Some((p, n)) => (p.to_string(), n.to_string()),
            None => (String::new(), rel.to_string()),
        };
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.clone(), String::new()),
        };
        let taken = |r: &str| -> Result<bool> {
            let p = self.resolve(r)?;
            Ok(p.exists() && except.is_none_or(|e| !same_file(&p, e)))
        };
        if !taken(rel)? {
            return Ok(rel.to_string());
        }
        for n in 2..10_000 {
            let cand = join_rel(&parent, &format!("{stem} {n}{ext}"));
            if !taken(&cand)? {
                return Ok(cand);
            }
        }
        Err(Error::AlreadyExists(rel.to_string()))
    }

    /// Moves a file to `<vault>/.trash/` (like Obsidian's "move to vault trash"); a name
    /// already in the trash gets ` 2`, ` 3`... Returns the path inside `.trash/` (for
    /// [`Vault::restore`]).
    pub fn trash(&self, rel: &str) -> Result<String> {
        let src = self.resolve(rel)?;
        if !src.exists() {
            return Err(Error::NotFound(rel.to_string()));
        }
        fs::create_dir_all(self.root.join(".trash"))?;
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let in_trash = self.free_rel(&format!(".trash/{name}"), None)?;
        fs::rename(&src, self.resolve(&in_trash)?)?;
        Ok(in_trash[".trash/".len()..].to_string())
    }

    /// Moves `<vault>/.trash/<trash_rel>` back to `original_rel` (or `name 2.md`... if that
    /// name was taken meanwhile). Returns the restored vault-relative path.
    pub fn restore(&self, trash_rel: &str, original_rel: &str) -> Result<String> {
        let src = self.resolve(&format!(".trash/{}", normalize_rel(trash_rel)))?;
        if normalize_rel(trash_rel).is_empty() || !src.exists() {
            return Err(Error::NotFound(trash_rel.to_string()));
        }
        let target = self.free_rel(&normalize_rel(original_rel), None)?;
        let dest = self.resolve(&target)?;
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::rename(&src, &dest)?;
        Ok(target)
    }

    /// Renames or moves a note. `to` is a vault-relative path; its file name is sanitized
    /// (`.md` kept), and a taken name gets ` 2`, ` 3`... like Obsidian. A case-only change
    /// renames in place. Then every `[[wikilink]]` to the note in the vault is updated (see
    /// [`rename_wikilinks`]; each file rewritten atomically, best effort), and so are Markdown links
    /// to it and the note's own relative links ([`NoteMove`]).
    /// Returns the new vault-relative path.
    pub fn rename(&self, from: &str, to: &str) -> Result<String> {
        self.rename_impl(from, to, true)
    }

    /// Like [`Vault::rename`] without rewriting links in other notes: for a note just created
    /// that nothing links to yet (its name following its first line while it is typed).
    pub fn rename_unlinked(&self, from: &str, to: &str) -> Result<String> {
        self.rename_impl(from, to, false)
    }

    fn rename_impl(&self, from: &str, to: &str, links: bool) -> Result<String> {
        let from = normalize_rel(from);
        let src = self.resolve(&from)?;
        if !src.is_file() {
            return Err(Error::NotFound(from));
        }
        let to = normalize_rel(to);
        let (parent, name) = match to.rsplit_once('/') {
            Some((p, n)) => (p.to_string(), n.to_string()),
            None => (String::new(), to.clone()),
        };
        let is_md = from.to_ascii_lowercase().ends_with(".md");
        let stem = if is_md {
            file_stem(&name)
        } else {
            name.as_str()
        };
        let clean = sanitize_filename(stem);
        if clean.is_empty() {
            return Err(Error::InvalidPath(to));
        }
        let wanted = join_rel(&parent, &if is_md { with_md(&clean) } else { clean });
        self.resolve(&wanted)?;
        if wanted == from {
            return Ok(from);
        }
        let target = self.free_rel(&wanted, Some(&src))?;
        let dest = self.resolve(&target)?;
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut before = Vec::new();
        if is_md && links {
            let _ = walk(&self.root, "", &mut |r, _| before.push(r.to_string()));
        }
        fs::rename(&src, &dest)?;
        if is_md && links {
            self.update_links(&from, &target, &before);
        }
        Ok(target)
    }

    /// Rewrites links to a renamed note in every note of the vault (best effort).
    fn update_links(&self, old_rel: &str, new_rel: &str, before: &[String]) {
        let Ok(paths) = self.note_paths() else { return };
        let stem_count = |stem: &str| {
            paths
                .iter()
                .filter(|p| file_stem(p).eq_ignore_ascii_case(stem))
                .count()
        };
        let r = LinkRename {
            old_rel: old_rel.to_string(),
            new_rel: new_rel.to_string(),
            old_bare_unique: stem_count(file_stem(old_rel)) == 0
                || (file_stem(old_rel).eq_ignore_ascii_case(file_stem(new_rel))
                    && stem_count(file_stem(old_rel)) == 1),
            new_bare_unique: stem_count(file_stem(new_rel)) <= 1,
        };
        let after: Vec<String> = before
            .iter()
            .map(|f| if f == old_rel { new_rel } else { f }.to_string())
            .collect();
        let moved = NoteMove {
            from: old_rel,
            to: new_rel,
            before,
            after: &after,
        };
        for p in &paths {
            let Ok(path) = self.resolve(p) else { continue };
            let Ok(bytes) = fs::read(&path) else { continue };
            let Ok(text) = String::from_utf8(bytes) else {
                continue; // never rewrite files that are not valid UTF-8
            };
            let renamed = rename_wikilinks(&text, &r);
            let current = renamed.as_deref().unwrap_or(&text);
            let new_text =
                rewrite_link_paths(current, |link, wiki| moved.new_link(p, link, wiki)).or(renamed);
            if let Some(new_text) = new_text {
                let _ = atomic_write(&path, new_text.as_bytes());
            }
        }
    }

    /// Vault-relative folder where attachments of `note_rel` go.
    pub fn attachments_dir(&self, note_rel: &str) -> String {
        let a = &self.layout.attachments_folder;
        match a.strip_prefix("./") {
            Some(sub) => join_rel(parent_rel(&normalize_rel(note_rel)), sub),
            None => normalize_rel(a),
        }
    }

    /// Saves an attachment for `note_rel` in the attachments folder and returns the file name
    /// to use in `![[...]]`. Identical bytes already in that folder are reused (no copy);
    /// a different file with the same name gets ` 2`, ` 3`...
    pub fn save_attachment(&self, note_rel: &str, name: &str, bytes: &[u8]) -> Result<String> {
        let dir_rel = self.attachments_dir(note_rel);
        let dir = if dir_rel.is_empty() {
            self.root.clone()
        } else {
            self.resolve(&dir_rel)?
        };
        fs::create_dir_all(&dir)?;
        let (stem, ext) = split_name(name);
        let stem = if stem.is_empty() {
            match self.lang {
                Lang::Es => "Adjunto".to_string(),
                Lang::En => "Attachment".to_string(),
            }
        } else {
            stem
        };
        let file = |n: u32| {
            let suffix = if n > 1 {
                format!(" {n}")
            } else {
                String::new()
            };
            if ext.is_empty() {
                format!("{stem}{suffix}")
            } else {
                format!("{stem}{suffix}.{ext}")
            }
        };
        let same = |p: &Path| {
            fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
                && fs::read(p).is_ok_and(|b| b == bytes)
        };
        // Same name first, then any identical file in the folder.
        if same(&dir.join(file(1))) {
            return Ok(file(1));
        }
        for entry in fs::read_dir(&dir)?.flatten() {
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().into_owned();
            if !fname.starts_with('.') && !fname.to_ascii_lowercase().ends_with(".md") && same(&p) {
                return Ok(fname);
            }
        }
        let n = (1..).find(|&n| !dir.join(file(n)).exists()).unwrap_or(1);
        let target = dir.join(file(n));
        atomic_create(&target, bytes)?;
        Ok(file(n))
    }

    /// Finds the file behind an embed name (`foto.png`, `foto.png|200`, `img/foto.png`):
    /// attachments folder, then the root, then anywhere in the vault (hidden folders skipped).
    pub fn attachment_path(&self, name: &str) -> Option<PathBuf> {
        let name = name.split(['|', '#']).next().unwrap_or_default().trim();
        if name.is_empty() {
            return None;
        }
        let mut candidates = Vec::new();
        if !self.layout.attachments_folder.starts_with("./") {
            candidates.push(join_rel(&self.layout.attachments_folder, name));
        }
        candidates.push(normalize_rel(name));
        for rel in candidates {
            if let Ok(p) = self.resolve(&rel) {
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        let wanted = name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(name)
            .to_lowercase();
        let mut found = None;
        let _ = walk(&self.root, "", &mut |rel, path| {
            if found.is_none()
                && rel
                    .rsplit('/')
                    .next()
                    .is_some_and(|f| f.to_lowercase() == wanted)
            {
                found = Some(path.to_path_buf());
            }
        });
        found
    }
}

/// Folders used for attachments when `.obsidian/app.json` does not say (first that exists).
const DEFAULT_ATTACHMENT_DIRS: [&str; 2] = ["Adjuntos", "Attachments"];

/// `app.json` sets `attachmentFolderPath`.
fn attachment_folder_set(app_json: Option<&str>) -> bool {
    app_json
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .and_then(|v| v.get("attachmentFolderPath").cloned())
        .is_some_and(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
}

/// Largest attachment served to the editor / read back.
pub const MAX_ATTACHMENT_BYTES: u64 = 64 * 1024 * 1024;

impl Vault {
    /// Saves an attachment for `note_rel` (see [`Vault::save_attachment`]) and returns its
    /// vault-relative path and the embed to insert (`![[name]]` or `![](path)` following
    /// the vault's link style; the name alone only when unique in the vault).
    pub fn save_attachment_link(
        &self,
        note_rel: &str,
        name: &str,
        bytes: &[u8],
    ) -> Result<(String, String)> {
        let saved = self.save_attachment(note_rel, name, bytes)?;
        let rel = join_rel(&self.attachments_dir(note_rel), &saved);
        let link = embed_link(self.links, note_rel, &rel, self.name_is_unique(&rel));
        Ok((rel, link))
    }

    /// The link to place `page` of the document `att_rel`, as text shown as `label`:
    /// `[[informe.pdf#page=5|label]]` (what Obsidian opens too) or its Markdown form.
    pub fn document_link(
        &self,
        note_rel: &str,
        att_rel: &str,
        page: Option<u32>,
        label: &str,
    ) -> String {
        document_link(
            self.links,
            note_rel,
            att_rel,
            self.name_is_unique(att_rel),
            page,
            label,
        )
    }

    /// Notes with a link or an embed that leads to the vault file `att_rel`, sorted by path.
    pub fn notes_using(&self, att_rel: &str) -> Result<Vec<String>> {
        let name = att_rel.rsplit('/').next().unwrap_or(att_rel).to_lowercase();
        let target = self.resolve(att_rel)?;
        let mut out = Vec::new();
        for rel in self.note_paths()? {
            let Ok(text) = self.read(&rel) else { continue };
            let used = text
                .lines()
                .filter(|l| l.contains("](") || l.contains("[["))
                .any(|l| {
                    crate::meta::link_targets(l).iter().any(|t| {
                        let file = crate::attach::percent_decode(t).to_lowercase();
                        file.rsplit(['/', '\\']).next() == Some(name.as_str())
                            && self
                                .embed_path(&rel, t)
                                .is_some_and(|p| same_file(&p, &target))
                    })
                });
            if used {
                out.push(rel);
            }
        }
        Ok(out)
    }

    /// Vault-relative path (`/`) of a file inside the vault.
    pub fn rel_of(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(&self.root).ok()?;
        Some(rel.to_string_lossy().replace('\\', "/"))
    }

    /// No other file of the vault has the name of `rel`.
    fn name_is_unique(&self, rel: &str) -> bool {
        let wanted = rel.rsplit('/').next().unwrap_or(rel).to_lowercase();
        let mut same_name = 0u32;
        let _ = walk(&self.root, "", &mut |r, _| {
            if r.rsplit('/')
                .next()
                .is_some_and(|f| f.to_lowercase() == wanted)
            {
                same_name += 1;
            }
        });
        same_name <= 1
    }

    /// Finds the file an embed of `note_rel` points to (`foto.png`, `foto.png|300`,
    /// `img/foto.png`, `../adj/foto%20b.png`), like Obsidian ([`resolve_link`]). Only regular
    /// files inside the vault (symbolic links leading out of it are refused); hidden folders
    /// are skipped by the vault-wide search.
    pub fn embed_path(&self, note_rel: &str, link: &str) -> Option<PathBuf> {
        let link = link.split(['|', '#']).next().unwrap_or_default().trim();
        let mut link = link.replace('\\', "/");
        if link.contains('%') {
            link = percent_decode(&link);
        }
        if link.is_empty() {
            return None;
        }
        let inside = |p: PathBuf| -> Option<PathBuf> {
            let root = self.root.canonicalize().ok()?;
            let real = p.canonicalize().ok()?;
            (real.starts_with(&root) && real.is_file()).then_some(p)
        };
        // Fast paths: next to the note, vault path, attachments folder.
        let note_dir = parent_rel(&normalize_rel(note_rel)).to_string();
        let mut quick: Vec<String> = Vec::new();
        quick.extend(join_within(&note_dir, &link));
        if !(link.starts_with("./") || link.starts_with("../")) {
            quick.push(normalize_rel(&link));
            quick.extend(join_within(&self.attachments_dir(note_rel), &link));
        }
        for rel in quick {
            if let Ok(p) = self.resolve(&rel) {
                if p.is_file() {
                    return inside(p);
                }
            }
        }
        if link.starts_with("./") || link.starts_with("../") {
            return None;
        }
        let mut files = Vec::new();
        let _ = walk(&self.root, "", &mut |r, _| files.push(r.to_string()));
        let rel = resolve_link(&files, &link, note_rel)?;
        inside(self.resolve(rel).ok()?)
    }
}

/// Whether two paths are the same file (case-insensitive disks: same name ignoring case).
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Recursively visits files under `dir`, skipping names that start with `.`.
fn walk(dir: &Path, prefix: &str, f: &mut dyn FnMut(&str, &Path)) -> Result<()> {
    walk_entries(dir, prefix, &mut |rel, e| f(rel, &e.path()))
}

/// [`walk`] giving the directory entry, whose size and time come with the listing.
fn walk_entries(dir: &Path, prefix: &str, f: &mut dyn FnMut(&str, &fs::DirEntry)) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            let _ = walk_entries(&entry.path(), &rel, f);
        } else if ft.is_file() {
            f(&rel, &entry);
        }
    }
    Ok(())
}

/// Obsidian vaults from `obsidian.json` (`%APPDATA%\obsidian`, `~/Library/Application
/// Support/obsidian`, `~/.config/obsidian`) whose folder still exists; open first, then recent.
/// `$NOTAS_OBSIDIAN_CONFIG` overrides the file (see [`crate::obsidian::obsidian_config_path`]).
pub fn detect_vaults() -> Vec<VaultInfo> {
    let Some(cfg) = crate::obsidian::obsidian_config_path() else {
        return Vec::new();
    };
    let Ok(json) = fs::read_to_string(cfg) else {
        return Vec::new();
    };
    parse_obsidian_vaults(&json)
        .into_iter()
        .filter(|v| Path::new(&v.path).is_dir())
        .collect()
}

/// Notes folder used when there is no Obsidian: `Documents/Notas` (home if no Documents).
/// `$NOTAS_NOTES_DIR` overrides it (tests, portable use).
pub fn default_notes_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("NOTAS_NOTES_DIR").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Notas")
}

/// App config folder: `<OS config dir>/notas` (`%APPDATA%\notas`,
/// `~/Library/Application Support/notas`, `~/.config/notas`). Holds `settings.json`.
pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("notas")
}

impl Settings {
    /// `config_dir()/settings.json`.
    pub fn path() -> PathBuf {
        config_dir().join("settings.json")
    }

    /// Loads [`Settings::path`]; see [`Settings::load_from`].
    pub fn load() -> Settings {
        Settings::load_from(&Settings::path())
    }

    /// Loads settings from a file. Missing file → defaults. Unparseable file → defaults, and
    /// the bad file is copied to `settings.json.bak` so nothing is lost.
    ///
    /// A `desktop.json` next to it (desktop preferences of v0.1) is merged in once — only
    /// for keys `settings.json` does not have yet — then renamed to `desktop.json.migrated`.
    pub fn load_from(path: &Path) -> Settings {
        let text = fs::read_to_string(path).ok();
        let mut settings = match text.as_deref().map(serde_json::from_str::<Settings>) {
            None => Settings::default(),
            Some(Ok(s)) => s,
            Some(Err(_)) => {
                let mut bak = path.as_os_str().to_owned();
                bak.push(".bak");
                let _ = fs::copy(path, PathBuf::from(bak));
                Settings::default()
            }
        };
        let legacy = path.with_file_name("desktop.json");
        if let Ok(old) = fs::read_to_string(&legacy) {
            let present: serde_json::Value = text
                .as_deref()
                .and_then(|t| serde_json::from_str(t).ok())
                .unwrap_or_default();
            settings.merge_desktop_json(&old, &present);
            if settings.save_to(path).is_ok() {
                let _ = fs::rename(&legacy, path.with_file_name("desktop.json.migrated"));
            }
        }
        settings
    }

    /// Takes the v0.1 `desktop.json` preferences that `present` (the raw settings JSON)
    /// does not set yet.
    fn merge_desktop_json(&mut self, desktop_json: &str, present: &serde_json::Value) {
        let Ok(serde_json::Value::Object(old)) = serde_json::from_str(desktop_json) else {
            return;
        };
        let has = |k: &str| present.get(k).is_some();
        let has_voice = |k: &str| present.get("voice").and_then(|v| v.get(k)).is_some();
        let str_of = |k: &str| old.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let bool_of = |k: &str| old.get(k).and_then(serde_json::Value::as_bool);
        if !has("after_save") {
            if let Some(v) = old
                .get("after_save")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
            {
                self.after_save = v;
            }
        }
        if !has("inbox_file") {
            if let Some(v) = str_of("inbox_file") {
                self.inbox_file = v;
            }
        }
        if !has("new_note_folder") {
            if let Some(v) = str_of("notes_folder") {
                self.new_note_folder = v;
            }
        }
        if !has("side_collapsed") {
            if let Some(v) = bool_of("side_collapsed") {
                self.side_collapsed = v;
            }
        }
        if !has_voice("keep_audio") {
            if let Some(v) = bool_of("keep_audio") {
                self.voice.keep_audio = v;
            }
        }
        if !has_voice("bridge_enabled") {
            if let Some(v) = bool_of("bridge_enabled") {
                self.voice.bridge_enabled = v;
            }
        }
    }

    /// Saves to [`Settings::path`] atomically.
    pub fn save(&self) -> Result<()> {
        self.save_to(&Settings::path())
    }

    /// Saves to a file atomically (creating folders).
    pub fn save_to(&self, path: &Path) -> Result<()> {
        atomic_write(path, self.to_json().as_bytes())
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(h: u32, m: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 17)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    fn cap(title: Option<&str>, body: &str, h: u32, m: u32) -> Capture {
        Capture {
            title: title.map(Into::into),
            body: body.into(),
            tags: vec![],
            at: at(h, m),
        }
    }

    fn set_mtime(path: &Path, secs: u64) {
        let f = fs::File::options().write(true).open(path).unwrap();
        f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn plain_folder_new_note_inbox_daily_append() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path().join("Notas"), Lang::Es).unwrap();
        assert!(!v.is_obsidian());
        let p = v
            .save(&Destination::NewNote, &cap(Some("Hola"), "mundo", 10, 0))
            .unwrap();
        assert_eq!(p, "Hola.md");
        let p2 = v
            .save(&Destination::NewNote, &cap(Some("hola"), "otra", 10, 1))
            .unwrap();
        // On case-insensitive disks (Windows, macOS) "Hola.md" == "hola.md".
        let expected = if cfg!(any(windows, target_os = "macos")) {
            "hola 2.md"
        } else {
            "hola.md"
        };
        assert_eq!(p2, expected);
        assert!(v.read("Hola.md").unwrap().ends_with("\nmundo\n"));

        assert_eq!(
            v.save(&Destination::Inbox, &cap(None, "uno", 9, 5))
                .unwrap(),
            "Bandeja.md"
        );
        v.save(&Destination::Inbox, &cap(Some("T"), "dos", 9, 6))
            .unwrap();
        assert_eq!(
            v.read("Bandeja.md").unwrap(),
            "## 2026-12-17 09:05\n\nuno\n\n## 2026-12-17 09:06 · T\n\ndos\n"
        );

        assert_eq!(
            v.save(&Destination::Daily, &cap(None, "d", 8, 0)).unwrap(),
            "2026-12-17.md"
        );

        // Append never touches existing bytes, even without a trailing newline.
        v.write("Proyecto.md", "# Proyecto\r\nsin salto").unwrap();
        v.save(
            &Destination::Append {
                path: "Proyecto".into(),
            },
            &cap(None, "nuevo", 11, 0),
        )
        .unwrap();
        assert_eq!(
            v.read("Proyecto.md").unwrap(),
            "# Proyecto\r\nsin salto\n\n## 2026-12-17 11:00\n\nnuevo\n"
        );
        assert!(
            matches!(v.save(&Destination::Append { path: "..".into() }, &cap(None, "x", 1, 1)), Ok(p) if p == "Bandeja.md")
        );
    }

    #[test]
    fn obsidian_layout_template_and_legacy_inbox() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(".obsidian")).unwrap();
        fs::write(
            root.join(".obsidian/daily-notes.json"),
            r#"{"folder":"Diario","format":"YYYY/YYYY-MM-DD dddd","template":"Plantillas/Dia"}"#,
        )
        .unwrap();
        fs::write(root.join(".obsidian/app.json"), r#"{"newFileLocation":"folder","newFileFolderPath":"Notas","attachmentFolderPath":"./adj"}"#).unwrap();
        fs::create_dir_all(root.join("Plantillas")).unwrap();
        fs::write(
            root.join("Plantillas/Dia.md"),
            "# {{title}}\r\n{{date:D [de] MMMM}}\r\n",
        )
        .unwrap();
        fs::write(root.join("Capturas rapidas.md"), "viejo\n").unwrap();

        let v = Vault::open(root, Lang::Es).unwrap();
        assert!(v.is_obsidian());
        assert_eq!(v.layout.inbox_file, "Capturas rapidas.md");
        assert_eq!(
            v.save(&Destination::NewNote, &cap(None, "Idea suelta", 7, 0))
                .unwrap(),
            "Notas/Idea suelta.md"
        );
        let d = v
            .save(&Destination::Daily, &cap(None, "hoy", 7, 30))
            .unwrap();
        assert_eq!(d, "Diario/2026/2026-12-17 jueves.md");
        assert_eq!(
            v.read(&d).unwrap(),
            "# 2026-12-17 jueves\n17 de diciembre\n\n## 07:30\n\nhoy\n"
        );
        v.save(&Destination::Inbox, &cap(None, "nuevo", 7, 31))
            .unwrap();
        assert!(v
            .read("Capturas rapidas.md")
            .unwrap()
            .starts_with("viejo\n\n## "));
        assert_eq!(v.attachments_dir("Notas/Idea suelta.md"), "Notas/adj");
    }

    #[test]
    fn attachments_dedupe() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::En).unwrap();
        let a = v
            .save_attachment("n.md", "Pasted image.PNG", b"AAA")
            .unwrap();
        assert_eq!(a, "Pasted image.png");
        assert_eq!(
            v.save_attachment("n.md", "Pasted image.png", b"AAA")
                .unwrap(),
            "Pasted image.png"
        );
        assert_eq!(
            v.save_attachment("n.md", "other.png", b"AAA").unwrap(),
            "Pasted image.png"
        );
        assert_eq!(
            v.save_attachment("n.md", "Pasted image.png", b"BBB")
                .unwrap(),
            "Pasted image 2.png"
        );
        assert_eq!(
            v.save_attachment("n.md", "../evil:/x?.png", b"C").unwrap(),
            "x.png"
        );
        assert_eq!(v.save_attachment("n.md", "", b"D").unwrap(), "Attachment");
        assert_eq!(
            fs::read(dir.path().join("Pasted image 2.png")).unwrap(),
            b"BBB"
        );
        assert_eq!(
            v.attachment_path("Pasted image 2.png|300").unwrap(),
            dir.path().join("Pasted image 2.png")
        );
        fs::create_dir_all(dir.path().join("deep/er")).unwrap();
        fs::write(dir.path().join("deep/er/voz.webm"), b"x").unwrap();
        assert_eq!(
            v.attachment_path("voz.webm").unwrap(),
            dir.path().join("deep/er").join("voz.webm")
        );
        assert!(v.attachment_path("missing.png").is_none());
    }

    #[test]
    fn attachment_links_and_embeds() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // No Obsidian setting + an "Adjuntos" folder: pasted images go there.
        fs::create_dir_all(root.join("Adjuntos")).unwrap();
        let v = Vault::open(root, Lang::Es).unwrap();
        assert_eq!(v.attachments_dir("Notas/a.md"), "Adjuntos");
        let (rel, link) = v
            .save_attachment_link("Notas/a.md", "Pegado 20261218143005.png", b"PNG1")
            .unwrap();
        assert_eq!(rel, "Adjuntos/Pegado 20261218143005.png");
        assert_eq!(link, "![[Pegado 20261218143005.png]]");
        // Same name elsewhere in the vault: the link carries the path.
        fs::create_dir_all(root.join("Otro")).unwrap();
        fs::write(root.join("Otro/foto.png"), b"X").unwrap();
        let (_, link) = v
            .save_attachment_link("Notas/a.md", "foto.png", b"Y")
            .unwrap();
        assert_eq!(link, "![[Adjuntos/foto.png]]");
        // Embeds resolve like Obsidian: next to the note, then shortest path.
        assert_eq!(
            v.embed_path("Otro/n.md", "foto.png").unwrap(),
            root.join("Otro/foto.png")
        );
        assert_eq!(
            v.embed_path("Notas/a.md", "foto.png|200").unwrap(),
            root.join("Adjuntos").join("foto.png")
        );
        assert_eq!(
            v.embed_path("Notas/a.md", "../Adjuntos/Pegado%2020261218143005.png")
                .unwrap(),
            root.join("Adjuntos/Pegado 20261218143005.png")
        );
        assert!(v.embed_path("a.md", "../../secret.png").is_none());
        assert!(v.embed_path("a.md", "C:/Windows/win.ini").is_none());
        assert!(v.embed_path("a.md", "nada.png").is_none());

        // Obsidian settings: markdown links, relative format, "./img" next to the note.
        let dir2 = tempfile::tempdir().unwrap();
        let r2 = dir2.path();
        fs::create_dir_all(r2.join(".obsidian")).unwrap();
        fs::create_dir_all(r2.join("Adjuntos")).unwrap();
        fs::write(
            r2.join(".obsidian/app.json"),
            r#"{"attachmentFolderPath":"./img","useMarkdownLinks":true,"newLinkFormat":"relative"}"#,
        )
        .unwrap();
        let v2 = Vault::open(r2, Lang::En).unwrap();
        let (rel, link) = v2
            .save_attachment_link("P/n.md", "Pasted image 1.png", b"Z")
            .unwrap();
        assert_eq!(rel, "P/img/Pasted image 1.png");
        assert_eq!(link, "![](img/Pasted%20image%201.png)");
        assert_eq!(
            v2.embed_path("P/n.md", "img/Pasted%20image%201.png")
                .unwrap(),
            r2.join("P/img/Pasted image 1.png")
        );
    }

    #[test]
    fn trash_like_obsidian() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::Es).unwrap();
        v.write("a/Nota.md", "1").unwrap();
        assert_eq!(v.trash("a/Nota.md").unwrap(), "Nota.md");
        v.write("b/Nota.md", "2").unwrap();
        assert_eq!(v.trash("b/Nota.md").unwrap(), "Nota 2.md");
        assert_eq!(
            fs::read_to_string(dir.path().join(".trash/Nota.md")).unwrap(),
            "1"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join(".trash/Nota 2.md")).unwrap(),
            "2"
        );
        assert!(matches!(v.trash("a/Nota.md"), Err(Error::NotFound(_))));
        // Trashed notes are not listed.
        assert!(v.list(View::All, "", &[]).unwrap().is_empty());

        // Restore: back to the original place, or a free name if it was taken meanwhile.
        assert_eq!(v.restore("Nota 2.md", "b/Nota.md").unwrap(), "b/Nota.md");
        assert_eq!(v.read("b/Nota.md").unwrap(), "2");
        v.write("a/Nota.md", "nuevo").unwrap();
        assert_eq!(v.restore("Nota.md", "a/Nota.md").unwrap(), "a/Nota 2.md");
        assert_eq!(v.read("a/Nota 2.md").unwrap(), "1");
        assert!(matches!(
            v.restore("Nota.md", "x.md"),
            Err(Error::NotFound(_))
        ));
        assert!(v.restore("../x.md", "x.md").is_err());
        assert!(v.restore("", "x.md").is_err());
    }

    #[test]
    fn rename_unlinked_leaves_other_notes() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::Es).unwrap();
        v.write("Reuni.md", "Reunión de equipo\n").unwrap();
        v.write("Otra.md", "[[Reuni]]\n").unwrap();
        v.write("Reunión de equipo.md", "x").unwrap();
        let new = v.rename_unlinked("Reuni.md", "Reunión de equipo").unwrap();
        assert_eq!(new, "Reunión de equipo 2.md");
        assert_eq!(v.read(&new).unwrap(), "Reunión de equipo\n");
        assert_eq!(v.read("Otra.md").unwrap(), "[[Reuni]]\n");
    }

    #[test]
    fn moving_keeps_every_link_working() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::Es).unwrap();
        fs::create_dir_all(dir.path().join("Inbox/img")).unwrap();
        fs::write(dir.path().join("Inbox/img/a b.png"), "x").unwrap();
        fs::write(dir.path().join("guia.pdf"), "x").unwrap();
        v.write(
            "Inbox/Otra.md",
            "[r](Redes.md) [[Redes]] [[Inbox/Redes|x]]\n",
        )
        .unwrap();
        v.write("Raiz.md", "[r](Inbox/Redes.md#IP) [z](Inbox/Otra.md)\n")
            .unwrap();
        let src = "![](img/a%20b.png) ![[img/a b.png|200]] ![[guia.pdf#page=2]] [o](Otra.md) \
                   [[Otra]] [y](#Redes) [w](https://x.com/Otra.md) [n](nada.md) ![](../guia.pdf)\n";
        v.write("Inbox/Redes.md", src).unwrap();

        let new = v.rename("Inbox/Redes.md", "10 Notas/Red/Redes.md").unwrap();
        assert_eq!(new, "10 Notas/Red/Redes.md");
        assert_eq!(
            v.read(&new).unwrap(),
            "![](../../Inbox/img/a%20b.png) ![[img/a b.png|200]] ![[guia.pdf#page=2]] \
             [o](../../Inbox/Otra.md) [[Otra]] [y](#Redes) [w](https://x.com/Otra.md) [n](nada.md) \
             ![](../../guia.pdf)\n"
        );
        assert_eq!(
            v.read("Inbox/Otra.md").unwrap(),
            "[r](../10%20Notas/Red/Redes.md) [[Redes]] [[10 Notas/Red/Redes|x]]\n"
        );
        assert_eq!(
            v.read("Raiz.md").unwrap(),
            "[r](10%20Notas/Red/Redes.md#IP) [z](Inbox/Otra.md)\n"
        );
        // Undoing it leaves working links too.
        assert_eq!(v.rename(&new, "Inbox/Redes.md").unwrap(), "Inbox/Redes.md");
        assert!(v.read("Inbox/Redes.md").unwrap().contains("[o](Otra.md)"));
        assert_eq!(
            v.read("Raiz.md").unwrap(),
            "[r](Inbox/Redes.md#IP) [z](Inbox/Otra.md)\n"
        );
    }

    #[test]
    fn rename_updates_links() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::Es).unwrap();
        v.write("Redes.md", "# Redes\n").unwrap();
        v.write(
            "Diario/Hoy.md",
            "Ver [[Redes]] y [[Redes#IP|ip]].\n`[[Redes]]`\n",
        )
        .unwrap();
        v.write("Otra.md", "[[Redes.md]] [[Redesx]]\n").unwrap();
        v.write("Ocupado.md", "x").unwrap();

        let new = v.rename("Redes.md", "Subnetting: IPv4?").unwrap();
        assert_eq!(new, "Subnetting IPv4.md");
        assert!(!dir.path().join("Redes.md").exists());
        assert_eq!(v.read(&new).unwrap(), "# Redes\n");
        assert_eq!(
            v.read("Diario/Hoy.md").unwrap(),
            "Ver [[Subnetting IPv4]] y [[Subnetting IPv4#IP|ip]].\n`[[Redes]]`\n"
        );
        assert_eq!(
            v.read("Otra.md").unwrap(),
            "[[Subnetting IPv4.md]] [[Redesx]]\n"
        );

        // Taken name → suffix; moving into a folder; case-only change in place.
        assert_eq!(v.rename(&new, "Ocupado").unwrap(), "Ocupado 2.md");
        assert_eq!(
            v.read("Diario/Hoy.md")
                .unwrap()
                .matches("[[Ocupado 2")
                .count(),
            2
        );
        assert_eq!(
            v.rename("Ocupado 2.md", "Temas/Redes.md").unwrap(),
            "Temas/Redes.md"
        );
        assert!(v.read("Diario/Hoy.md").unwrap().contains("[[Redes#IP|ip]]"));
        assert_eq!(
            v.rename("Temas/Redes.md", "Temas/redes").unwrap(),
            "Temas/redes.md"
        );
        assert_eq!(
            v.rename("Temas/redes.md", "Temas/redes.md").unwrap(),
            "Temas/redes.md"
        );
        let names: Vec<String> = fs::read_dir(dir.path().join("Temas"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["redes.md"]);

        assert!(matches!(v.rename("nope.md", "x"), Err(Error::NotFound(_))));
        assert!(matches!(
            v.rename("Otra.md", "///"),
            Err(Error::InvalidPath(_))
        ));
        // `..` never escapes the vault.
        let p = v.rename("Otra.md", "../x").unwrap();
        assert!(!p.contains("..") && dir.path().join(&p).is_file(), "{p}");
    }

    #[test]
    fn overview_matches_list_and_follows_changes() {
        let dir = std::env::temp_dir().join(format!("notas-overview-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let v = Vault::open(&dir, Lang::Es).unwrap();
        for i in 0..60 {
            v.write(&format!("c{}/n{i}.md", i % 3), &format!("texto {i}"))
                .unwrap();
        }
        let pins = vec!["c1/n1.md".to_string()];
        let o = v.overview(View::All, "", &pins).unwrap();
        assert_eq!(o.notes, v.list(View::All, "", &pins).unwrap());
        assert_eq!((o.all, o.pinned, o.paths.len()), (60, 1, 60));
        assert_eq!(o.paths[0], "c1/n1.md");
        // Edited, deleted and pinned notes show up at once (nothing stale from the cache).
        v.write("c0/n0.md", "otra cosa distinta").unwrap();
        fs::remove_file(dir.join("c2/n2.md")).unwrap();
        let o = v.overview(View::All, "distinta", &[]).unwrap();
        assert_eq!((o.all, o.pinned, o.notes.len()), (59, 0, 1));
        assert_eq!(o.notes[0].preview, "otra cosa distinta");
        v.write("Plantillas/p.md", "a::b").unwrap();
        v.write("g.md", "IDS::detecta").unwrap();
        let cards = v.cards(Some("Plantillas")).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].0, "g.md");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_stamp_sees_changes() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::Es).unwrap();
        v.write("a.md", "1").unwrap();
        let s1 = v.scan_stamp(None);
        assert_eq!(s1, v.scan_stamp(None));
        v.write("img.png", "x").unwrap();
        v.write(".obsidian/w.md", "x").unwrap();
        assert_eq!(s1, v.scan_stamp(None), "only notes count");
        v.write("b.md", "2").unwrap();
        let s2 = v.scan_stamp(None);
        assert_ne!(s1, s2);
        v.write("a.md", "11").unwrap();
        assert_ne!(s2, v.scan_stamp(None));
        let skip = v.scan_stamp(Some("a.md"));
        v.write("a.md", "111").unwrap();
        assert_eq!(skip, v.scan_stamp(Some("a.md")));
    }

    #[test]
    fn inbox_detection_and_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // Nothing yet: language default.
        assert_eq!(
            Vault::open(root, Lang::En).unwrap().layout.inbox_file,
            "Inbox.md"
        );
        // An existing Spanish inbox wins even with an English UI.
        fs::write(root.join("Bandeja.md"), "x").unwrap();
        assert_eq!(
            Vault::open(root, Lang::En).unwrap().layout.inbox_file,
            "Bandeja.md"
        );
        fs::write(root.join("Inbox.md"), "x").unwrap();
        assert_eq!(
            Vault::open(root, Lang::En).unwrap().layout.inbox_file,
            "Inbox.md"
        );
        assert_eq!(
            Vault::open(root, Lang::Es).unwrap().layout.inbox_file,
            "Bandeja.md"
        );

        let mut v = Vault::open(root, Lang::Es).unwrap();
        v.apply_overrides("  Cosas/Ideas ", "Notas\\Nuevas/");
        assert_eq!(v.layout.inbox_file, "Cosas/Ideas.md");
        assert_eq!(v.layout.notes_folder, "Notas/Nuevas");
        v.apply_overrides("", "");
        assert_eq!(v.layout.inbox_file, "Cosas/Ideas.md");
    }

    #[test]
    fn desktop_json_is_migrated_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"theme":"ficha","inbox_file":"Ya.md","mine":1}"#).unwrap();
        fs::write(
            dir.path().join("desktop.json"),
            r#"{"after_save":"hide","inbox_file":"Viejo.md","notes_folder":"N","bridge_enabled":false,"keep_audio":true,"side_collapsed":true}"#,
        )
        .unwrap();
        let s = Settings::load_from(&path);
        assert_eq!(s.theme, crate::Theme::Ficha);
        assert_eq!(s.after_save, crate::AfterSave::Hide);
        assert_eq!(s.inbox_file, "Ya.md", "settings.json wins");
        assert_eq!(s.new_note_folder, "N");
        assert!(!s.voice.bridge_enabled && s.voice.keep_audio && s.side_collapsed);
        assert!(!dir.path().join("desktop.json").exists());
        assert!(dir.path().join("desktop.json.migrated").exists());
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"mine\": 1") && saved.contains("\"new_note_folder\": \"N\""));
        assert_eq!(Settings::load_from(&path), s);
    }

    #[test]
    fn paths_cannot_escape() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path().join("v"), Lang::Es).unwrap();
        for bad in ["../x.md", "a/../../x.md", "", "/abs.md", "C:\\x.md"] {
            assert!(
                matches!(v.write(bad, "x"), Err(Error::InvalidPath(_))),
                "{bad}"
            );
        }
        assert!(matches!(v.read("nope.md"), Err(Error::NotFound(_))));
        v.write("sub\\dir\\x.md", "ok").unwrap();
        assert_eq!(v.read("sub/dir/x.md").unwrap(), "ok");
        v.write("sub/dir/x.md", "replaced").unwrap();
        assert_eq!(v.read("sub/dir/x.md").unwrap(), "replaced");
        let leftovers: Vec<_> = fs::read_dir(dir.path().join("v/sub/dir"))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(leftovers.len(), 1, "no temp files left");
    }

    #[test]
    fn list_views_pins_and_search() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(".obsidian")).unwrap();
        fs::write(
            root.join(".obsidian/daily-notes.json"),
            r#"{"folder":"Diario"}"#,
        )
        .unwrap();
        let v = Vault::open(root, Lang::Es).unwrap();
        let files = [
            ("Bandeja.md", "## 2026\n\nalgo de redes", 100),
            ("Diario/2026-12-17.md", "## 10:00\n\nhoy", 300),
            ("Diario/plantilla.md", "no es diario", 50),
            ("Redes.md", "# Redes\n- [ ] subnetting #clase", 200),
            ("Vieja.md", "nada aquí", 10),
            (".obsidian/x.md", "oculta", 999),
        ];
        for (rel, body, t) in files {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, body).unwrap();
            set_mtime(&p, t);
        }
        let paths = |l: Vec<NoteMeta>| l.into_iter().map(|m| m.path).collect::<Vec<_>>();
        let pins = vec!["Vieja.md".to_string()];
        assert_eq!(
            paths(v.list(View::All, "", &pins).unwrap()),
            [
                "Vieja.md",
                "Diario/2026-12-17.md",
                "Redes.md",
                "Bandeja.md",
                "Diario/plantilla.md"
            ]
        );
        let all = v.list(View::All, "", &pins).unwrap();
        assert!(all[0].pinned && !all[1].pinned);
        assert_eq!(all[0].modified_ms, 10_000);
        let redes = all.iter().find(|m| m.path == "Redes.md").unwrap();
        assert_eq!(
            (redes.title.as_str(), redes.tasks_open, redes.tags.clone()),
            ("Redes", 1, vec!["clase".to_string()])
        );
        assert_eq!(
            paths(v.list(View::Inbox, "", &pins).unwrap()),
            ["Bandeja.md"]
        );
        assert_eq!(
            paths(v.list(View::Daily, "", &pins).unwrap()),
            ["Diario/2026-12-17.md"]
        );
        assert_eq!(
            paths(v.list(View::Pinned, "", &pins).unwrap()),
            ["Vieja.md"]
        );
        assert_eq!(
            paths(v.list(View::All, "REDES", &pins).unwrap()),
            ["Redes.md", "Bandeja.md"]
        );
        assert_eq!(
            paths(v.list(View::All, "aqui", &pins).unwrap()),
            ["Vieja.md"]
        );
        assert_eq!(
            paths(v.list(View::Inbox, "hoy", &pins).unwrap()),
            Vec::<String>::new()
        );
        assert_eq!(v.note_paths().unwrap().len(), 5);
    }

    #[test]
    fn settings_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cfg/notas/settings.json");
        assert_eq!(Settings::load_from(&path), Settings::default());
        let mut s = Settings::default();
        s.vault = Some("C:\\Vault".into());
        s.set_pinned("C:\\Vault", "a.md", true);
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), s);
        fs::write(&path, "{ broken").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        assert_eq!(
            fs::read_to_string(dir.path().join("cfg/notas/settings.json.bak")).unwrap(),
            "{ broken"
        );
        assert!(config_dir().ends_with("notas"));
        assert!(default_notes_dir().ends_with("Notas"));
    }
    #[test]
    fn templates_folder_and_create() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::Es).unwrap();
        assert_eq!(v.templates_folder(""), None);
        fs::create_dir_all(dir.path().join("Recursos/99-Plantillas/Sub")).unwrap();
        fs::write(
            dir.path().join("Recursos/99-Plantillas/Diaria.md"),
            "# {{title}}",
        )
        .unwrap();
        fs::write(dir.path().join("Recursos/99-Plantillas/Sub/Clase.md"), "x").unwrap();
        fs::write(dir.path().join("Recursos/99-Plantillas/foto.png"), "x").unwrap();
        assert_eq!(
            v.templates_folder("").as_deref(),
            Some("Recursos/99-Plantillas")
        );
        assert_eq!(
            v.list_templates("Recursos/99-Plantillas"),
            [
                "Recursos/99-Plantillas/Diaria.md",
                "Recursos/99-Plantillas/Sub/Clase.md"
            ]
        );
        // Obsidian's setting wins over the name; a missing folder is ignored.
        fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
        fs::create_dir_all(dir.path().join("Modelos")).unwrap();
        fs::write(
            dir.path().join(".obsidian/templates.json"),
            r#"{"folder":"Modelos","dateFormat":"DD-MM"}"#,
        )
        .unwrap();
        assert_eq!(v.templates_folder("").as_deref(), Some("Modelos"));
        assert_eq!(v.template_config().date_format, "DD-MM");
        fs::write(
            dir.path().join(".obsidian/templates.json"),
            r#"{"folder":"Nope"}"#,
        )
        .unwrap();
        assert_eq!(
            v.templates_folder("").as_deref(),
            Some("Recursos/99-Plantillas")
        );
        // The user's override wins, only if it exists.
        assert_eq!(v.templates_folder("Modelos/").as_deref(), Some("Modelos"));
        assert_eq!(v.templates_folder("Falta"), None);
        assert!(v.list_templates("Falta").is_empty());

        let a = v.create_note("Clase/Nueva", "hola").unwrap();
        assert_eq!(a, "Clase/Nueva.md");
        let b = v.create_note("Clase/Nueva.md", "otra").unwrap();
        assert_eq!(b, "Clase/Nueva 2.md");
        assert_eq!(v.read(&a).unwrap(), "hola");
        // `..` never leaves the vault.
        assert_eq!(v.create_note("../fuera", "x").unwrap(), "fuera.md");
    }

    #[test]
    fn documents_link_to_a_page_and_know_their_notes() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path(), Lang::Es).unwrap();
        let (rel, link) = v
            .save_attachment_link("a.md", "Guía de red.pdf", b"%PDF")
            .unwrap();
        assert_eq!(link, "![[Guía de red.pdf]]");
        assert_eq!(
            v.document_link("a.md", &rel, Some(5), "Guía [1] | p. 5"),
            "[[Guía de red.pdf#page=5|Guía 1  p. 5]]"
        );
        v.create_note("a.md", "Texto\n![[Guía de red.pdf]]\n")
            .unwrap();
        v.create_note("b.md", "Ver [p. 5](Gu%C3%ADa%20de%20red.pdf#page=5)\n")
            .unwrap();
        v.create_note("c.md", "Ver [[guía de red.PDF#page=2|esto]]\n")
            .unwrap();
        v.create_note("d.md", "Guía de red.pdf sin enlace, [[Otra.pdf]]\n")
            .unwrap();
        let used = v.notes_using(&rel).unwrap();
        assert!(used.contains(&"a.md".to_string()), "{used:?}");
        assert!(used.contains(&"c.md".to_string()), "{used:?}");
        assert!(!used.contains(&"d.md".to_string()), "{used:?}");
    }
}
