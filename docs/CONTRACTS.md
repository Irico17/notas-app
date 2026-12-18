# Contracts between crates (v0.1)

Each crate may add more, but **it must not change** these names or signatures without updating this file.

## notas-core (shared; `#![no_std]` is not required, but WITHOUT IO unless `feature = "fs"`)

```rust
// model
pub enum Destination { NewNote, Daily, Inbox, Append { path: String } }   // serde: "new" | "daily" | "inbox" | {"append": "..."}
pub struct Capture { pub title: Option<String>, pub body: String, pub tags: Vec<String>, pub at: chrono::NaiveDateTime }
pub struct VaultLayout {             // where each thing goes inside the vault (relative paths, with `/`)
    pub notes_folder: String,        // "" = root
    pub inbox_file: String,          // "Bandeja.md"
    pub daily_folder: String,        // from .obsidian/daily-notes.json
    pub daily_format: String,        // moment format, default "YYYY-MM-DD"
    pub attachments_folder: String,  // from .obsidian/app.json (attachmentFolderPath)
}
pub enum WriteMode { Create, Append }
pub struct WritePlan { pub path: String, pub mode: WriteMode, pub content: String }
pub struct NoteMeta { pub path: String, pub title: String, pub preview: String, pub modified_ms: i64,
                      pub tags: Vec<String>, pub has_audio: bool, pub has_image: bool,
                      pub tasks_open: u32, pub tasks_done: u32, pub pinned: bool }
pub enum View { All, Inbox, Daily, Pinned }
pub enum Lang { Es, En }

// pure functions (also exported to WASM)
pub fn plan_capture(layout: &VaultLayout, dest: &Destination, cap: &Capture, lang: Lang, exists: &dyn Fn(&str) -> bool) -> WritePlan;
pub fn daily_note_path(layout: &VaultLayout, date: chrono::NaiveDate) -> String;
pub fn format_moment(fmt: &str, dt: chrono::NaiveDateTime) -> String;      // YYYY YY MM M DD D HH H mm ss dddd ddd MMMM MMM, [literal]
pub fn sanitize_filename(s: &str) -> String;
pub fn note_meta(path: &str, content: &str, modified_ms: i64) -> NoteMeta;
pub fn search(notes: &[NoteMeta], bodies: &dyn Fn(&str) -> Option<String>, query: &str) -> Vec<usize>; // indices ordered by relevance
pub fn layout_from_obsidian(daily_notes_json: Option<&str>, app_json: Option<&str>, lang: Lang) -> VaultLayout;
pub fn parse_obsidian_vaults(obsidian_json: &str) -> Vec<VaultInfo>;    // VaultInfo { path, name, open }
// feature "fs", module obsidian (v0.3)
pub fn obsidian_config_path() -> Option<PathBuf>;                     // $NOTAS_OBSIDIAN_CONFIG or <config>/obsidian/obsidian.json
pub fn obsidian_vault_id(path: &Path) -> Option<String>;
pub fn register_obsidian_vault(path: &Path) -> Result<ObsidianVault { id, added }>;   // keeps other keys, atomic, skips if listed
pub fn register_obsidian_vault_in(config: &Path, path: &Path) -> Result<ObsidianVault>;
pub fn ensure_obsidian_folder(path: &Path) -> Result<bool>;             // .obsidian/app.json = {} only when .obsidian/ is missing
pub fn obsidian_vault_uri(id_or_name: &str) -> String; pub fn obsidian_path_uri(path: &Path) -> String;

// feature "fs"
pub struct Vault { pub root: PathBuf, pub layout: VaultLayout, pub lang: Lang }
impl Vault {
    pub fn open(root: impl Into<PathBuf>, lang: Lang) -> Result<Vault>;          // reads .obsidian/*.json if present
    pub fn save(&self, dest: &Destination, cap: &Capture) -> Result<String>;    // returns the written relative path
    pub fn list(&self, view: View, query: &str, pins: &[String]) -> Result<Vec<NoteMeta>>;   // newest first, pins first
    pub fn read(&self, rel: &str) -> Result<String>;
    pub fn write(&self, rel: &str, content: &str) -> Result<()>;                // atomic (tmp + rename)
    pub fn trash(&self, rel: &str) -> Result<String>;                           // to .trash/ in the vault (like Obsidian); returns the path inside .trash/
    pub fn restore(&self, trash_rel: &str, original_rel: &str) -> Result<String>; // back from .trash/ (free name if taken); returns the restored path
    pub fn rename(&self, from: &str, to: &str) -> Result<String>;               // sanitized, ` 2` if taken, case-only in place; rewrites [[links]] vault-wide
    pub fn save_attachment(&self, note_rel: &str, name: &str, bytes: &[u8]) -> Result<String>; // dedupe by hash; returns the name for ![[...]]
    pub fn attachment_path(&self, name: &str) -> Option<PathBuf>;
}
pub fn detect_vaults() -> Vec<VaultInfo>;          // obsidian_config_path(): %APPDATA%/obsidian/obsidian.json, ~/Library/Application Support/obsidian/obsidian.json
pub fn default_notes_dir() -> PathBuf;             // Documents/Notas (when there is no Obsidian); $NOTAS_NOTES_DIR overrides
pub struct Settings { ... serde, Default }         // see settings.rs; load/save in config_dir()/notas/settings.json
pub fn config_dir() -> PathBuf;
```

### notas-core: clarifications and additions (implemented)

- `format_moment` / `daily_note_path` use **English** names (moment's default locale). `plan_capture` uses `lang` through `format_moment_lang` / `daily_note_path_lang`.
- `VaultInfo { path, name, open, ts }` (`ts` added). `Vault` has an extra `pub daily_template: Option<String>` field.
- `config_dir()` returns `<OS config>/notas`. Settings live in `config_dir()/settings.json` (`Settings::path/load/save/load_from/save_to`). The settings enums are `UiLang`, `Theme`, `Appearance` and `AiProvider`, and the structs are `VoiceSettings`, `AiSettings` and `WindowSettings`.
- `WriteMode::Append`: `content` is only the block. The writer must put `append_separator(existing)` in front of it, or use `apply_append(existing, block)`.
- Inbox: `Vault::open` uses an existing `Bandeja.md` / `Inbox.md` (root, then the notes folder) whatever the UI language, then a legacy Captura inbox; the language default only when none exists. `Vault::apply_overrides(inbox_file, new_note_folder)` applies the user's overrides (empty = keep).
- Links (v0.2): `Vault::rename` rewrites only exact `[[Name]]`, `[[Name|alias]]`, `[[Name#h]]`, `[[folder/Name]]` (± `.md`, case-insensitive, embeds too), skipping code; bare names only when unambiguous. Pure helper: `rename_wikilinks(content, &LinkRename { old_rel, new_rel, old_bare_unique, new_bare_unique }) -> Option<String>`. Each file is rewritten atomically, non-UTF-8 files are never touched.
- Note helpers (v0.2, pure, lossless on CRLF/BOM): `split_front_block(content) -> (&str front_block, &str body)` / `join_front_block(front, body)`, `set_frontmatter_tags(content, &[String]) -> String` (keeps other properties; empty list removes the key, and an emptied frontmatter), `frontmatter_tags`, `frontmatter_created -> Option<NaiveDateTime>`, `block_times(body) -> Vec<(line0, "HH:mm")>` (`## HH:mm` / `## YYYY-MM-DD HH:mm` headings outside code).
- `Vault::scan_stamp(skip: Option<&str>) -> u64`: fingerprint of the `.md` files (path, size, mtime) to notice external changes.
- Settings (v0.2): desktop preferences live in `Settings` too — `after_save: AfterSave` (`"stay" | "hide"`), `inbox_file`, `new_note_folder`, `side_collapsed`, `voice.keep_audio`, `voice.bridge_enabled` (default `true`), `check_updates` (default `true`), `last_update_check_ms`, `skipped_update` (desktop update notice, see `apps/desktop/src/update.rs`). Every settings object keeps unknown keys in `extra` (`#[serde(flatten)]`) and writes them back. `Settings::load_from` migrates a sibling `desktop.json` (v0.1) once, for keys `settings.json` lacks, then renames it to `desktop.json.migrated`.
- Attachments (v0.3, `attach.rs`, pure): `pasted_image_name(lang, at, ext)` → `Pegado YYYYMMDDHHmmss.png` / `Pasted image …`; `LinkStyle { markdown, format: LinkFormat::{Shortest, Relative, Absolute} }` from `link_style_from_obsidian(app_json)` (`useMarkdownLinks`, `newLinkFormat`); `embed_link(style, note_rel, att_rel, name_unique)`; `resolve_link(files, link, note_rel)` (Obsidian order: relative to the note, vault path, path suffix with the note's folder first, else shortest path; never outside the vault); `join_within`, `percent_decode`, `encode_link_path`. `Vault.links: LinkStyle`; without `attachmentFolderPath` an existing `Adjuntos/` (or `Attachments/`) folder is used. `Vault::save_attachment_link(note_rel, name, bytes) -> (rel, embed)`, `Vault::embed_path(note_rel, link) -> Option<PathBuf>` (regular files inside the vault only, symlinks out refused), `MAX_ATTACHMENT_BYTES` (64 MiB served to the editor).
- Diff (v0.3, `diff.rs`): `line_diff(old, new) -> Vec<DiffLine { kind: DiffKind::{Same, Added, Removed}, text }>` (CRLF = LF; LCS, falls back to replace-all past 4M cells).
- Quick switcher (v0.3, pure): `fuzzy_match(query, text) -> Option<FuzzyMatch { score, positions }>` (tiers prefix > word start > substring > subsequence, case/accent-insensitive, positions = char indices), `fuzzy_match_words`, `rank_labels(&[&str], query) -> Vec<(usize, FuzzyMatch)>`, `rank_paths(&[String], query, recent) -> Vec<PathHit { index, score, positions }>` (title before folder, recent boost, ties keep input order). Full text: `find_in_text(text, query, max) -> Vec<TextHit { line, snippet, ranges }>`.
- Templates (v0.3, pure): `render_template_with(template, title, at, lang, &TemplateConfig)` — Obsidian core variables `{{title}} {{date}} {{time}} {{date:FMT}} {{time:FMT}}`, case-insensitive, offsets `{{date+1d}}` (`y Q M w d h m s`); `render_template` = it with the defaults. `templates_config_from_obsidian(templates.json) -> TemplateConfig { folder, date_format, time_format }`, `is_templates_folder_name`, `detect_templates_folder(&[folders])`, `template_for_folder(&map, note_rel)` (longest folder prefix, `""` = whole vault), `template_name`. Fs: `Vault::{template_config, folders(depth), templates_folder(override), list_templates(folder), create_note(rel, content)}` (`create_note` picks a free name). Settings: `templates_folder` (`""` = auto), `folder_templates: BTreeMap<folder, template>`.
- Extra: `format_moment_lang`, `daily_note_path_lang`, `moment_matches`, `normalize_rel`, `normalize_tags`, `append_block`, `render_template`, `daily_template_from_obsidian`, `split_frontmatter`/`parse_frontmatter`, `clean_inline`, `fold`, `Lang::from_locale`, `VaultLayout::for_lang`, `Vault::{resolve, note_paths, attachments_dir, is_obsidian}`, `atomic_write`, `Error`/`Result`.

## notas-voice (desktop)

```rust
pub enum VoiceEvent { Level(f32), SpeechStart, Partial(String), Final(String), Error(String), Stopped }
pub struct ModelStatus { pub ready: bool, pub total_bytes: u64, pub present_bytes: u64 }
pub fn models_dir() -> PathBuf;                                   // <data_dir>/notas/models
pub fn model_status(dir: &Path) -> ModelStatus;
pub fn download_models(dir: &Path, progress: &mut dyn FnMut(u64, u64), cancel: &AtomicBool) -> Result<()>;
pub fn input_devices() -> Vec<String>;
pub struct LiveOptions { pub device: Option<String>, pub keep_audio: bool }
pub struct LiveSession;
impl LiveSession {
    pub fn start(dir: &Path, opts: LiveOptions, on_event: Box<dyn Fn(VoiceEvent) + Send + Sync>) -> Result<LiveSession>;
    pub fn stop(self) -> Option<Vec<u8>>;   // WAV 16 kHz mono when keep_audio = true
}
// additions (notas-voice v0.1): Result = anyhow::Result
pub fn ensure_runtime(dir: &Path) -> Result<PathBuf>;            // downloads ONNX Runtime 1.31.1 into dir if not found
pub fn runtime_path(dir: &Path) -> Option<PathBuf>;               // exe dir → dir → ORT_DYLIB_PATH
pub fn preload(dir: &Path) -> Result<()>;                         // load/cache Parakeet (blocking ~1-3 s)
pub fn transcribe_wav(dir: &Path, wav_bytes: &[u8]) -> Result<String>;   // any WAV, blocking
pub fn transcribe_samples(dir: &Path, samples_16k_mono: &[f32]) -> Result<String>;
// Event semantics: every SpeechStart is followed by exactly one Final (possibly ""); Partial replaces
// the previous partial; SpeechStart/Partial/Final come from one thread in order; Level ~20/s from
// another; Stopped is the last event. Level = RMS mapped -60..0 dBFS → 0..1.
```

## notas-ai (desktop)

```rust
pub enum Provider { Off, ClaudeCode, Api { model: String } }    // the key lives in keyring, never in the JSON
pub enum Action { Improve, Fix, Summarize, Tasks, Format, Translate(String), Continue, TitleTags, Ask(String) }
pub fn run(provider: &Provider, action: &Action, text: &str, lang: &str) -> Result<String>;   // blocking
pub fn test(provider: &Provider) -> Result<String>;
pub fn claude_code_available() -> bool;
pub fn set_api_key(key: &str) -> Result<()>; pub fn has_api_key() -> bool; pub fn delete_api_key() -> Result<()>;
```

## notas-sync (desktop)

Drives the system `git` CLI (and `gh` when logged in); blocking calls, run them off the UI thread.
Every git process: no console window (`CREATE_NO_WINDOW`), timeout (60 s local, 180 s network, 30 min clone),
`GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`, `LC_ALL=C` (stderr is classified into kinds).

```rust
pub fn git_available() -> bool;
pub fn gh_available() -> bool;                 // gh installed + logged in to github.com (local check, cached 60 s; forget_gh_cache())
pub fn gh_user() -> Option<String>;
pub struct SyncStatus { pub is_repo: bool, pub root: Option<PathBuf>, pub branch: Option<String>, pub remote_url: Option<String>,
                        pub web_url: Option<String> /* https://github.com/owner/repo */, pub ahead: u32, pub behind: u32,
                        pub dirty_files: u32, pub last_commit: Option<LastCommit { id, summary, time_ms }>,
                        pub last_sync: Option<i64> /* ms, from .git/notas-sync.json */, pub nested_in: Option<PathBuf> }
pub fn status(folder: &Path) -> SyncStatus;    // no network, never fails
pub fn create_github_repo(folder: &Path, name: &str, private: bool, description: &str) -> Result<String /* web url */>;
pub fn connect(folder: &Path, remote_url_or_owner_repo: &str) -> Result<SyncReport>;
pub struct SyncReport { pub committed: bool, pub pulled: u32, pub pushed: bool, pub conflicts: Vec<String> /* copies, folder-relative */ }
pub fn sync(folder: &Path) -> Result<SyncReport>;
pub fn disconnect(folder: &Path, remove_git: bool) -> Result<()>;   // removes our state file; .git only when remove_git
pub fn clone_repo(remote_url_or_owner_repo: &str, parent: &Path, folder_name: &str) -> Result<PathBuf>;
pub fn clone_repo_with(remote: &str, parent: &Path, folder_name: &str, ctl: &CloneControl) -> Result<PathBuf>;
pub struct CloneControl;  // new(), cancel(), is_cancelled(), progress() -> Option<(ClonePhase, u8 /* % */)>
pub enum ClonePhase { Preparing, Receiving, Resolving, CheckingOut }
// helpers: repo_folder_name(remote), valid_folder_name(name), parse_progress(git_line)
pub fn repo_list(limit: u32) -> Result<Vec<RemoteRepo { name_with_owner, private, updated_at }>>;  // gh, else REST + token
pub fn set_github_token(t: &str) -> Result<String /* login */>; pub fn has_github_token() -> bool;
pub fn delete_github_token() -> Result<()>; pub fn token_user() -> Option<String>;   // keyring "notas-app" / "github-token"
pub fn set_lang(Lang);                         // Display of errors, commit messages, conflict file names
pub struct Error { pub kind: ErrorKind, pub detail: String }  // Error::message(lang) = friendly text
pub enum ErrorKind { GitMissing, GhMissing, NotFolder, NotRepo, Nested(PathBuf), NestedBelow(PathBuf), NoRemote,
                     RemoteExists(String), Detached, InProgress, Busy, Auth, Offline, Timeout, RepoNotFound,
                     NameTaken, BadRemote, BadToken, BadName, TargetNotEmpty(PathBuf), BadFolderName, Cancelled, Other }
// helpers: web_url(remote), normalize_remote(input), file_web_url(web, branch, rel), suggest_repo_name(folder),
// valid_repo_name(name), ensure_gitignore(folder), repo_below(folder), same_path, path_within, is_busy(folder), GITIGNORE
```

- History (read-only, never rewrites history): `repo_root(path) -> Option<PathBuf>`;
  `file_history(folder, rel) -> Result<Vec<Commit { id, short, author, time_ms, summary, path }>>`
  (`git log --follow`, `rel` relative to `folder`, newest first, at most `HISTORY_LIMIT` = 300,
  empty when never committed; `Commit::path` is root-relative, the name at that commit);
  `file_at(folder, rev, path) -> Result<String>` (`git cat-file blob rev:path`, `rev` must be hex).
- One operation per folder at a time (`ErrorKind::Busy`). A folder must be the repository root:
  inside another repo → `Nested(root)`, containing one → `NestedBelow(path)`.
- Sync = `add -A` → commit (if changes) → `fetch` → merge `origin/<branch>` → `push` (retries on a
  rejected push). Conflicts: local version in place, remote one beside it as
  `<name> (conflicto YYYY-MM-DD HHmm).<ext>`, merge committed and pushed. Never rebases, never
  deletes data; detached HEAD / merge or rebase in progress are errors.
- `clone_repo`: target `parent/folder_name` must not exist or be empty (`TargetNotEmpty`), `parent`
  must exist (`NotFolder`) and not be inside a repo (`Nested`); `git clone --progress` with the
  GitHub auth environment, 30-minute timeout, cancellable (`Cancelled`); any failure removes the
  folder (or empties it when it existed). Writes `.git/notas-sync.json` on success.
- `connect` initialises the repo if needed (rolled back if the connection fails), merges unrelated
  histories, and renames a fresh local branch to the remote's default branch.
- The token is never passed in argv or remote URLs: only `GIT_CONFIG_COUNT/KEY/VALUE` →
  `http.https://github.com/.extraheader`. With `gh` logged in, `gh auth git-credential` is used as
  the credential helper for github.com (same mechanism, environment only).
- notas-core `Settings.sync: Vec<SyncTarget { folder, interval_min (0 = manual), sync_on_start,
  last_sync_ms }>` with `sync_target`, `upsert_sync_target`, `remove_sync_target`.

## editor/ → `window.NotasEditor` (JS, used from Rust with `document::eval`)

```js
NotasEditor.mount(elementId, { value, placeholder, lang, readOnly })   // one instance per id
NotasEditor.get(id) / set(id, value) / focus(id) / insert(id, text)
NotasEditor.ghost(id, text)          // partial dictation in gray at the cursor; "" clears it
NotasEditor.commit(id, text)         // inserts the final text where the ghost was
NotasEditor.addMedia(id, name, url)  // inserts ![[name]] and renders it (url = data: or file)
NotasEditor.onChange(id, cb)         // cb(value) on each change (the host debounces)
NotasEditor.onPaste(id, cb)          // cb({name, dataUrl}) for pasted images
NotasEditor.selection(id)            // selected text or ""
NotasEditor.replaceSelection(id, text)
NotasEditor.reload(id, value)        // like set, but keeps the cursor/scroll (file changed on disk)
NotasEditor.lineTops(id, [lines])    // px top of each 1-based line, relative to the editor's top edge as shown now
NotasEditor.onGeometry(id, cb)       // cb() when line positions may have moved (edit, scroll, resize, reload)
NotasEditor.setMargin(id, hostId, [[line, label], ...])  // Bitácora time margin drawn in #hostId, follows scroll
NotasEditor.gotoLine(id, line)       // selects a 1-based line and centers it (quick switcher text search)
```
